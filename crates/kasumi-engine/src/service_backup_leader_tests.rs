// Each voter hosts one replica of the tenant and one of Control, as a
// replicated installation does. The groups elect independent leaders, so the
// tenant leader that takes a backup can hold a Control follower.
struct HostedControl {
    databases: Vec<Arc<Database>>,
    operator: RequestContext,
    group: String,
}
impl HostedControl {
    /// The default fixture budget is sized for one replica on each node. These
    /// nodes also host a Control replica, whose fixed charges would leave too
    /// little for the 128 MiB that verifying a completed backup admits.
    async fn serving_fixture() -> ServingFixture {
        let mut admission = crate::admission::AdmissionConfig::default();
        let one_replica = admission.resolved_fixture_total_bytes().unwrap();
        admission.max_inflight_bytes = Some(one_replica + (64 << 20));
        ServingFixture::with_admission(admission).await
    }

    async fn new(fixture: &ServingFixture) -> Self {
        let mut operator = fixture.context.clone();
        operator.tenant = crate::control::CONTROL_TENANT.into();
        let nodes = (1..=3)
            .map(|id| {
                (
                    id,
                    crate::control::ControlNode {
                        endpoint: format!("https://control-{id}.example"),
                        failure_domain: format!("zone-{id}"),
                        certificate_pins: BTreeSet::from([format!("{id:064x}")]),
                    },
                )
            })
            .collect::<BTreeMap<_, _>>();
        let bootstrap = crate::ReplicatedBootstrap {
            genesis: crate::ReplicatedGenesis::Control(crate::ControlGenesis {
                topology: crate::control::ControlTopology {
                    nodes: nodes.clone(),
                    tenants: BTreeMap::new(),
                },
                lifecycle: crate::ControlLifecycleGenesis::Disabled,
            }),
            incarnation: uuid::Uuid::new_v4().to_string(),
            initial_policy: fixture.bootstrap.initial_policy.clone(),
            initial_limits: Limits::default(),
            voters: nodes
                .into_iter()
                .map(|(id, node)| {
                    (
                        id,
                        crate::ReplicaPlacement {
                            address: node.endpoint,
                            failure_domain: node.failure_domain,
                        },
                    )
                })
                .collect(),
        };
        let group = format!("{}/{}", operator.tenant, bootstrap.incarnation);
        let mut databases = Vec::new();
        for id in 1..=3u64 {
            let index = id as usize - 1;
            let stores = TenantStorageSet::initialize_catalogs(
                fixture.nodes[index].clone(),
                operator.tenant.clone(),
                Arc::new(LocalKeyProvider::new([0x50 + id as u8; 32])),
                Arc::new(LocalKeyProvider::new([0x60 + id as u8; 32])),
                kasumi_store::StorageAccess::node_control(),
            )
            .await
            .unwrap();
            crate::test_utils::install_local_replica_audit_placement(stores.application()).unwrap();
            let database = crate::open_replicated(
                id,
                stores,
                &bootstrap,
                fixture.router.clone(),
                kasumi_raft::server_config(),
                fixture.audits[index].clone(),
            )
            .await
            .unwrap();
            fixture
                .router
                .register(group.clone(), id, database.group.raft().clone());
            databases.push(database);
        }
        crate::initialize_replicated(&databases[0], &bootstrap)
            .await
            .unwrap();
        let hosted = Self {
            databases,
            operator,
            group,
        };
        hosted
            .wait_for("Control bootstrap", || {
                hosted
                    .databases
                    .iter()
                    .any(|db| db.group.metrics().current_leader == Some(db.group.node_id()))
            })
            .await;
        // These tests move Control leadership themselves.
        for database in &hosted.databases {
            database.group.raft().runtime_config().elect(false);
        }
        hosted
    }

    fn on(&self, node: u64) -> &Arc<Database> {
        &self.databases[node as usize - 1]
    }

    fn other_than(node: u64) -> u64 {
        node % 3 + 1
    }

    async fn wait_for(&self, phase: &str, ready: impl Fn() -> bool) {
        if !Self::within(Duration::from_secs(60), ready).await {
            self.timed_out(phase);
        }
    }

    async fn within(limit: Duration, ready: impl Fn() -> bool) -> bool {
        tokio::time::timeout(limit, async {
            while !ready() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .is_ok()
    }

    fn timed_out(&self, phase: &str) -> ! {
        panic!(
            "timed out in {phase}: {:?}",
            self.databases
                .iter()
                .map(|db| db.group.metrics().to_string())
                .collect::<Vec<_>>()
        )
    }

    /// Campaign until `node` leads. A voter refuses another candidate until its
    /// silent leader's lease expires, so one campaign is often not enough. Each
    /// campaign keeps its own time to finish on a loaded host.
    async fn campaign(&self, node: u64) {
        let candidate = self.on(node);
        tokio::time::timeout(Duration::from_secs(120), async {
            while candidate.group.metrics().current_leader != Some(node) {
                candidate.group.raft().trigger().elect().await.unwrap();
                let _ = candidate
                    .group
                    .raft()
                    .wait(Some(Duration::from_secs(2)))
                    .current_leader(node, "chosen Control voter leads")
                    .await;
            }
            while candidate.group.linearizable_barrier().await.is_err() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("chosen Control voter did not win its election");
    }

    /// Make `node` lead while every link of `isolated` stays down.
    async fn elect_without(&self, router: &kasumi_raft::InProcessRouter, isolated: u64, node: u64) {
        // The candidate and the remaining voter must hold the same log, or the
        // voter with the longer one refuses the candidate forever.
        let through = self.on(isolated).group.metrics().last_log_index;
        self.wait_for("Control replication", || {
            self.databases
                .iter()
                .all(|db| db.group.metrics().last_applied.map(|id| id.index) >= through)
        })
        .await;
        router.isolate(&self.group, isolated, true);
        self.campaign(node).await;
    }

    /// Make `node` lead a fully connected Control group. A bootstrap election
    /// that was already under way when these tests took over leadership can still
    /// depose `node`, and then no voter campaigns by itself, so move it again.
    async fn lead(&self, router: &kasumi_raft::InProcessRouter, node: u64) {
        for _ in 0..6 {
            self.move_leadership(router, node).await;
            let agreed = Self::within(Duration::from_secs(10), || {
                self.databases
                    .iter()
                    .all(|db| db.group.metrics().current_leader == Some(node))
            });
            if agreed.await {
                return;
            }
        }
        self.timed_out("Control leadership");
    }

    async fn move_leadership(&self, router: &kasumi_raft::InProcessRouter, node: u64) {
        let current = self
            .databases
            .iter()
            .map(|db| db.group.metrics())
            .find(|metrics| metrics.current_leader == Some(metrics.id))
            .map(|metrics| metrics.id);
        match current {
            Some(current) if current == node => {}
            Some(current) => {
                self.elect_without(router, current, node).await;
                router.isolate(&self.group, current, false);
            }
            None => self.campaign(node).await,
        }
    }

    fn assert_serving(&self, phase: &str) {
        for database in &self.databases {
            assert_eq!(
                database.serving_failure_class(),
                None,
                "{phase} closed Control on voter {}",
                database.group.node_id()
            );
        }
    }

    async fn claimed(&self, leader: u64, session: uuid::Uuid) -> bool {
        let database = self.on(leader);
        database.group.linearizable_barrier().await.unwrap();
        let generation = database.engine.generation().unwrap();
        generation.backup_bindings.get(session).unwrap().is_some()
    }

    async fn shutdown(self) {
        for database in &self.databases {
            database.shutdown().await.unwrap();
        }
    }
}

fn hosted_destination(db: &Arc<Database>) -> Arc<kasumi_store::FilesystemBackupDestination> {
    Arc::new(
        kasumi_store::FilesystemBackupDestination::new(
            db.store.durable_directory().unwrap().join("hosted-backups"),
            32 << 20,
            db.store.persistent_disk().clone(),
        )
        .unwrap(),
    )
}

#[tokio::test]
async fn backup_request_on_a_control_follower_is_refused_and_keeps_control_serving() {
    let mut fixture = HostedControl::serving_fixture().await;
    let db = fixture.leader("hosted backup source").await;
    let source = db.group.node_id();
    let peer = HostedControl::other_than(source);
    let control = HostedControl::new(&fixture).await;
    db.install_backup_control(control.on(source), &control.operator)
        .unwrap();
    let destination = hosted_destination(&db);
    let alias = "hosted";
    db.install_archive_destination(alias.into(), destination.clone())
        .unwrap();
    let actor = &fixture.context;
    let id = uuid::Uuid::new_v4();
    let publish = || db.backup_checkpoint_named(actor.clone(), alias, id);

    control.lead(&fixture.router, peer).await;
    let refused = publish().await.unwrap_err();
    control.assert_serving("a refused backup");
    let refused = refused.operation_error().unwrap();
    assert_eq!(refused.code, ErrorCode::Unavailable, "{refused:?}");
    assert!(
        refused.message.contains(&format!("node {peer}")),
        "the refusal must name the Control leader: {refused:?}"
    );
    // The refusal is definite: neither Control nor the destination has a record.
    assert!(!control.claimed(peer, id).await);
    assert!(
        destination
            .session_get(id, kasumi_store::BackupSessionSlot::Intent, 1 << 20)
            .await
            .unwrap()
            .is_none()
    );

    // The same open Control replica takes the same session once it leads.
    control.lead(&fixture.router, source).await;
    let proof = match publish().await {
        Ok(proof) => proof,
        Err(error)
            if error.operation_error().is_some_and(|cause| {
                cause.code == ErrorCode::UnknownOutcome && !cause.has_physical_source()
            }) =>
        {
            // A proposal that outlived its wait on a loaded host can still
            // apply. Resolve that original session.
            fixture
                .settle_acknowledged(&db, "original hosted backup")
                .await;
            publish().await.expect("resolve the original session")
        }
        Err(error) => panic!("backup publication failed: {error:?}"),
    };

    // A completed session needs no Control write, so any tenant leader still
    // returns its original checkpoint.
    control.lead(&fixture.router, peer).await;
    let again = publish().await.unwrap();
    assert_eq!(again.checkpoint(), proof.checkpoint());
    control.assert_serving("a completed backup");
    control.shutdown().await;
    drop(db);
    fixture.drain().await;
}

#[tokio::test]
async fn control_redirect_after_admission_is_uncertain_and_keeps_control_serving() {
    let mut fixture = HostedControl::serving_fixture().await;
    let db = fixture.leader("redirected backup source").await;
    let source = db.group.node_id();
    let peer = HostedControl::other_than(source);
    let control = HostedControl::new(&fixture).await;
    db.install_backup_control(control.on(source), &control.operator)
        .unwrap();
    let destination = hosted_destination(&db);
    let alias = "redirected";
    db.install_archive_destination(alias.into(), destination.clone())
        .unwrap();
    let actor = &fixture.context;
    let generation = db.engine.generation().unwrap();
    let id = uuid::Uuid::new_v4();
    let intent = BackupSessionIntent {
        session_id: id,
        tenant: actor.tenant.clone(),
        source_incarnation: generation.incarnation().into(),
        revision: generation.state.revision,
        principal: actor.principal.clone(),
        request_id: actor.request_id.clone(),
    };
    let claim = || {
        db.claim_backup_intent(
            actor,
            destination.as_ref(),
            &intent,
            &generation,
            Some(alias),
        )
    };

    // Hold an admitted claim at the proposal gate while its Control leader is
    // cut off and replaced. The old leader still believes that it leads, so it
    // appends the claim, and the new leader's log then discards that entry.
    // OpenRaft reports this as the ordinary redirect.
    control.lead(&fixture.router, source).await;
    let original = control.on(source).clone();
    let gate = original.proposal_gate.lock().await;
    let mut request = Box::pin(claim());
    original
        .proposals
        .wait_for_admission(request.as_mut())
        .await;
    control.elect_without(&fixture.router, source, peer).await;
    let before = original.group.metrics().last_log_index;
    assert_eq!(original.group.metrics().current_leader, Some(source));
    drop(gate);
    control
        .wait_for("superseded Control append", || {
            original.group.metrics().last_log_index > before
        })
        .await;
    fixture.router.isolate(&control.group, source, false);
    let redirected = request.await.unwrap_err();
    control.assert_serving("a redirected claim");
    assert_eq!(
        redirected.code,
        ErrorCode::UnknownOutcome,
        "a redirect does not prove that nothing was written: {redirected:?}"
    );

    // The redirect can arrive during log truncation, before Raft publishes
    // the next metrics. Observe the new leader on the former leader first.
    // Otherwise lead(source) can see stale self-leadership and skip the
    // campaign, with automatic elections disabled in this fixture.
    control
        .wait_for("redirected Control leader", || {
            original.group.metrics().current_leader == Some(peer)
        })
        .await;

    // The caller resolves the uncertain claim by repeating it.
    control.lead(&fixture.router, source).await;
    claim().await.unwrap();
    assert!(control.claimed(source, id).await);

    // Selecting an outcome is the other Control write of a session.
    control.lead(&fixture.router, peer).await;
    let abort = || {
        db.abort_backup_session(
            actor.clone(),
            AbortBackupSession {
                destination: alias.into(),
                session_id: id,
                reason: "abandoned after a redirect".into(),
            },
        )
    };
    let refused = abort().await.unwrap_err();
    control.assert_serving("a refused abort");
    let refused = refused.operation_error().unwrap();
    assert_eq!(refused.code, ErrorCode::Unavailable, "{refused:?}");
    assert!(refused.message.contains(&format!("node {peer}")));
    control.lead(&fixture.router, source).await;
    let aborted = abort().await.unwrap();
    assert!(matches!(
        aborted.outcome,
        Some(BackupSessionOutcome::Aborted { .. })
    ));
    control.assert_serving("an abort");
    drop(generation);
    drop(original);
    control.shutdown().await;
    drop(db);
    fixture.drain().await;
}
