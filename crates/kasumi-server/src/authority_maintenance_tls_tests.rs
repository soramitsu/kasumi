use super::*;
use kasumi_authority::{
    AuthorityBootstrap, AuthorityInstallation, AuthorityNodeSettings, IndependentAuthority,
};
use kasumi_serving::*;
use kasumi_store::{StorageAccess, TenantStorageSet, test_utils::LocalKeyProvider};
use kasumi_types::{Action, CredentialResource, RequestAuthorization, RequestContext};
use tokio::{net::TcpListener, sync::watch};
use uuid::Uuid;

// Explicit audit fixture: this test isolates real pinned peer transport and
// encrypted authority state, not the independent audit archive implementation.
struct TestAudit;
#[async_trait]
impl RequestAuditSink for TestAudit {
    async fn record(&self, _: RequestAuditEvent) -> kasumi_types::Result<()> {
        Ok(())
    }
}
#[async_trait]
impl crate::tls::TlsHandshakeAudit for TestAudit {
    async fn record(&self, _: &crate::tls::TlsHandshakeEvent) -> Result<()> {
        Ok(())
    }
}
fn certificates() -> (String, Vec<TlsIdentity>) {
    use rcgen::*;
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    let key = KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
    let certificate = params.self_signed(&key).unwrap();
    let issuer = Issuer::new(params, key);
    let identities = (1..=4)
        .map(|_| {
            let mut params = CertificateParams::new(vec!["localhost".into()]).unwrap();
            params.extended_key_usages = vec![
                ExtendedKeyUsagePurpose::ServerAuth,
                ExtendedKeyUsagePurpose::ClientAuth,
            ];
            params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
            let key = KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65).unwrap();
            let certificate = params.signed_by(&key, &issuer).unwrap();
            TlsIdentity::from_pem(certificate.pem().as_bytes(), key.serialize_pem().as_bytes())
                .unwrap()
        })
        .collect();
    (certificate.pem(), identities)
}
/// Fixture budget for re-observing leadership and resolving one maintenance
/// command. Every attempt keeps its production deadline; at load 90-350 on 16
/// cores one leader observation or election alone exceeded the former 15 s wait.
const FIXTURE_WINDOW: Duration = Duration::from_secs(120);

async fn leader(services: &[Arc<IndependentAuthority>]) -> Arc<IndependentAuthority> {
    tokio::time::timeout(FIXTURE_WINDOW, async {
        loop {
            for service in services {
                let metrics = service.raft_group().raft().metrics().borrow().clone();
                if metrics.current_leader == Some(metrics.id)
                    && service.raft_group().linearizable_barrier().await.is_ok()
                {
                    return service.clone();
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
fn context(installation: &AuthorityInstallation) -> RequestContext {
    let clock = kasumi_clock::EpochClock::system().unwrap();
    RequestContext {
        tenant: installation.tenant(),
        principal: "operator".into(),
        request_id: Uuid::new_v4().to_string(),
        scopes: BTreeSet::from([Action::Admin]),
        // Outlives one command's complete fixture window.
        authorization: RequestAuthorization::from_verified_credential(
            clock.now_ms().unwrap() + 3 * FIXTURE_WINDOW.as_millis() as u64,
            &clock.observe().unwrap(),
            CredentialResource::Authority {
                authority_id: installation.manifest.authority_id,
                partition: 0,
            },
        )
        .unwrap(),
    }
}
/// Start one maintenance command and resolve its exact outcome. The command
/// is built once from the current configuration. A leader change or an expired
/// write deadline leaves the outcome unknown; Start compares the whole
/// permanent command before replay, so repeating the same command on whichever
/// member leads resolves it without a second effect.
async fn start(
    services: &[Arc<IndependentAuthority>],
    action: AuthorityMaintenanceAction,
) -> AuthorityMaintenanceStatus {
    let transient = |error: &kasumi_types::Error| {
        matches!(
            error.code,
            kasumi_types::ErrorCode::UnknownOutcome | kasumi_types::ErrorCode::Unavailable
        )
    };
    let deadline = tokio::time::Instant::now() + FIXTURE_WINDOW;
    let ctx = context(services[0].installation());
    let configuration = loop {
        let current = leader(services).await;
        match current
            .maintenance(ctx.clone(), AuthorityMaintenanceRequest::Configuration)
            .await
        {
            Ok((AuthorityMaintenanceResponse::Configuration { configuration }, fence)) => {
                if fence.release().await.is_ok() {
                    break configuration;
                }
            }
            Ok(_) => panic!("configuration expected"),
            Err(error) if transient(&error) => {}
            Err(error) => panic!("maintenance configuration rejected: {error:?}"),
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "maintenance configuration has no answer before the fixture deadline"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let command = AuthorityMaintenanceCommand {
        operation_id: Uuid::new_v4(),
        expected_policy_epoch: configuration.policy_epoch,
        expected_operational_revision: configuration.revision,
        not_after_ms: kasumi_clock::EpochClock::system()
            .unwrap()
            .now_ms()
            .unwrap()
            + 2 * FIXTURE_WINDOW.as_millis() as u64,
        action,
    };
    loop {
        let current = leader(services).await;
        match current
            .maintenance(
                ctx.clone(),
                AuthorityMaintenanceRequest::Start {
                    command: command.clone(),
                },
            )
            .await
        {
            Ok((AuthorityMaintenanceResponse::Operation { status }, fence)) => {
                if fence.release().await.is_ok() {
                    assert_eq!(status.command, command);
                    if crate::observability::test_evidence::enabled() {
                        let (label, target, requested) = match &command.action {
                            AuthorityMaintenanceAction::SetCapacity { .. } => {
                                ("issuer-capacity", None, None)
                            }
                            AuthorityMaintenanceAction::EnrollLearner { node_id, .. } => {
                                ("issuer-enroll", Some(*node_id), None)
                            }
                            AuthorityMaintenanceAction::ReplaceVoters { voters } => {
                                ("issuer-replace", None, Some(voters))
                            }
                            AuthorityMaintenanceAction::RevokeMember { node_id } => {
                                ("issuer-revoke", Some(*node_id), None)
                            }
                            _ => return status,
                        };
                        let observer = leader(services).await;
                        let raft = observer.raft_group().raft().metrics().borrow().clone();
                        crate::observability::test_evidence::native_observation(
                            label,
                            serde_json::json!({
                                "operation_id": command.operation_id, "command_sha256": status.command_sha256,
                                "admitted_revision": status.admitted_revision, "progress_revision":status.progress_revision,
                                "phase":status.phase, "voters_before":configuration.membership.voters,
                                "effective_voters":raft.membership_config.voter_ids().collect::<BTreeSet<_>>(),
                                "leader":raft.current_leader, "observer":raft.id, "term":raft.current_term,
                                "target":target, "requested_voters":requested
                            }),
                        );
                    }
                    return status;
                }
            }
            Ok(_) => panic!("status expected"),
            Err(error) if transient(&error) => {}
            Err(error) => panic!("maintenance start rejected: {error:?}"),
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "maintenance start has no definitive answer before the fixture deadline"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn actual_tls_peer_readiness_enrolls_replaces_and_fences_revoked_member() {
    let dir = kasumi_store::test_utils::private_tempdir().unwrap();
    let (ca, identities) = certificates();
    let mut listeners = Vec::new();
    for _ in 0..4 {
        listeners.push(TcpListener::bind("127.0.0.1:0").await.unwrap());
    }
    let members: BTreeMap<_, _> = listeners
        .iter()
        .enumerate()
        .map(|(i, listener)| {
            (
                i as u64 + 1,
                AuthorityMember {
                    verifier: kasumi_serving::test_utils::fixture_verifier(i as u64 + 1),
                    endpoint: format!(
                        "https://localhost:{}",
                        listener.local_addr().unwrap().port()
                    ),
                    failure_domain: format!("domain-{i}"),
                    certificate_pins: BTreeSet::from([hex::encode(
                        identities[i].certificate_pin(),
                    )]),
                },
            )
        })
        .collect();
    let signer_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519).unwrap();
    let root =
        kasumi_serving::test_utils::FixtureSigningRoot::from_pkcs8(&signer_key.serialize_der())
            .unwrap();
    let installation = AuthorityInstallation {
        partition: 0,
        manifest: AuthorityManifest {
            authority_id: Uuid::new_v4(),
            lifecycle_controls: BTreeMap::new(),
            max_lease_ms: 1000,
            clock_rate_error_ppm: 0,
            partitions: BTreeMap::from([(
                0,
                AuthorityPartition {
                    group: "authority-maintenance".into(),
                    public_key: root.public_key(),
                },
            )]),
        },
    };
    let signing = root.install(installation.manifest.clone(), 0).unwrap();
    let bootstrap = AuthorityBootstrap {
        initial_signer_certificate: signing.signer.certificate().clone(),
        administrators: BTreeSet::from(["operator".into()]),
        capacity: AuthorityCapacity {
            max_tenants: 100,
            max_state_bytes: 4 << 20,
            maintenance_reserve_bytes: 1 << 20,
        },
        membership: AuthorityMembership {
            voters: BTreeSet::from([1, 2, 3]),
            members: members
                .iter()
                .filter(|(id, _)| **id <= 3)
                .map(|(id, m)| (*id, m.clone()))
                .collect(),
        },
    };
    let peers: Vec<_> = members
        .iter()
        .map(|(id, m)| PeerConfig {
            node_id: *id,
            endpoint: m.endpoint.clone(),
            certificate_pins: BTreeSet::from([identities[*id as usize - 1].certificate_pin()]),
        })
        .collect();
    let (shutdown, stopped) = watch::channel(false);
    let mut tasks = Vec::new();
    let mut services = Vec::new();
    let mut networks = Vec::new();
    let mut stores = Vec::new();
    let mut physical_nodes = Vec::new();
    for (i, listener) in listeners.into_iter().enumerate() {
        let id = i as u64 + 1;
        let network = ClusterNetwork::new(
            id,
            &identities[i],
            ca.as_bytes(),
            peers.clone(),
            PeerLimits::default(),
        )
        .unwrap();
        network.install_audit(Arc::new(TestAudit)).unwrap();
        let replica_root = dir.path().join(format!("replica-{id}"));
        kasumi_store::private_files::create_directory(&replica_root).unwrap();
        let physical =
            crate::runtime_storage_fixtures::physical(&replica_root, Default::default()).unwrap();
        let node = physical
            .create_new(
                replica_root.join("persistent/node.kv"),
                kasumi_store::test_utils::NODE_STORE_ID,
            )
            .unwrap();
        physical_nodes.push(node.clone());
        let store = TenantStorageSet::initialize_catalogs(
            node,
            installation.tenant(),
            Arc::new(LocalKeyProvider::new([id as u8; 32])),
            Arc::new(LocalKeyProvider::new([id as u8 + 10; 32])),
            StorageAccess::independent_authority(&installation.manifest, 0).unwrap(),
        )
        .await
        .unwrap();
        IndependentAuthority::initialize_storage(
            &store,
            &installation,
            &bootstrap,
            &members[&id].verifier,
        )
        .unwrap();
        let service = IndependentAuthority::open_existing_replicated(
            store.clone(),
            installation.clone(),
            signing
                .for_verifier(kasumi_serving::test_utils::fixture_verifier(id))
                .unwrap()
                .signer,
            id,
            AuthorityNodeSettings {
                resource_budget_bytes: 64 << 20,
                installed_members: members.clone(),
            },
            network.clone(),
            // The server's own election policy. All four replicas share one
            // test runtime thread; at load 90-350 that thread stalled past a
            // 500-1000 ms election timeout, so leadership churned mid-command.
            kasumi_raft::Config {
                heartbeat_interval: kasumi_raft::server_config().heartbeat_interval,
                election_timeout_min: kasumi_raft::server_config().election_timeout_min,
                election_timeout_max: kasumi_raft::server_config().election_timeout_max,
                ..Default::default()
            },
            crate::authority_runtime::request_budget(&physical.admission).unwrap(),
            physical.admission.snapshot_buffer_owner().unwrap(),
        )
        .await
        .unwrap();
        let access = store.clone();
        network
            .register_group_with_bootstrap(
                "authority-maintenance".into(),
                service.raft_group().raft().clone(),
                BTreeSet::from([1, 2, 3, 4]),
                service.bootstrap_digest().into(),
                Arc::new(move || access.check_access()),
            )
            .unwrap();
        let weak = Arc::downgrade(&service);
        network
            .install_group_peer_fence(
                "authority-maintenance",
                Arc::new(move |peer| {
                    weak.upgrade()
                        .context("authority closed")?
                        .peer_allowed(peer)
                }),
            )
            .unwrap();
        network
            .install_authority_maintenance(Arc::downgrade(&service))
            .unwrap();
        service
            .install_maintenance_transport(network.clone())
            .unwrap();
        tasks.push(tokio::spawn(crate::tls::serve_tls(
            listener,
            network.server_tls(),
            network.router(),
            crate::tls::ListenerLimits::default(),
            Arc::new(TestAudit),
            stopped.clone(),
        )));
        services.push(service);
        networks.push(network);
        stores.push(store);
    }
    services[0].initialize().await.unwrap();
    let current = leader(&services).await;
    assert!(networks[0].authorize("authority-maintenance", 4).is_err());
    assert_eq!(
        start(
            &services,
            AuthorityMaintenanceAction::SetCapacity {
                capacity: AuthorityCapacity {
                    max_tenants: 100,
                    max_state_bytes: 8 << 20,
                    maintenance_reserve_bytes: 1 << 20
                }
            }
        )
        .await
        .phase,
        AuthorityMaintenancePhase::Completed
    );
    assert_eq!(
        start(
            &services,
            AuthorityMaintenanceAction::EnrollLearner {
                node_id: 4,
                member: members[&4].clone()
            }
        )
        .await
        .phase,
        AuthorityMaintenancePhase::Completed
    );
    let removed = services
        .iter()
        .map(|s| s.raft_group().raft().metrics().borrow().id)
        .find(|id| *id <= 3 && *id != current.raft_group().raft().metrics().borrow().id)
        .unwrap();
    let voters = BTreeSet::from([1, 2, 3, 4])
        .difference(&BTreeSet::from([removed]))
        .copied()
        .collect();
    assert_eq!(
        start(
            &services,
            AuthorityMaintenanceAction::ReplaceVoters { voters }
        )
        .await
        .phase,
        AuthorityMaintenancePhase::Completed
    );
    let stopped_member = start(
        &services,
        AuthorityMaintenanceAction::RevokeMember { node_id: removed },
    )
    .await;
    assert_eq!(stopped_member.phase, AuthorityMaintenancePhase::Draining);
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if networks
                .iter()
                .enumerate()
                .filter(|(i, _)| *i as u64 + 1 != removed)
                .all(|(_, n)| n.authorize("authority-maintenance", removed).is_err())
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    // Release the watch read guard before awaiting transport on this runtime.
    let current_id = current.raft_group().raft().metrics().borrow().id;
    assert!(
        networks[removed as usize - 1]
            .bootstrap_fingerprint(current_id, "authority-maintenance")
            .await
            .is_err()
    );
    crate::observability::test_evidence::native_observation(
        "issuer-peer-denial",
        serde_json::json!({
            "removed":removed, "remaining_refusals":networks.iter().enumerate()
                .filter(|(i, network)| *i as u64 + 1 != removed && network.authorize("authority-maintenance", removed).is_err())
                .count()
        }),
    );
    shutdown.send(true).unwrap();
    for task in tasks {
        task.await.unwrap().unwrap();
    }
    for service in services {
        service.shutdown().await.unwrap();
    }
    for store in stores {
        store.shutdown().await.unwrap();
    }
    for node in physical_nodes {
        node.shutdown().await.unwrap();
    }
}

/// A body that records whether it was polled and never finishes.
struct StalledBody(Arc<std::sync::atomic::AtomicBool>);
impl hyper::body::Body for StalledBody {
    type Data = axum::body::Bytes;
    type Error = std::convert::Infallible;
    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<std::result::Result<hyper::body::Frame<Self::Data>, Self::Error>>>
    {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        std::task::Poll::Pending
    }
}

#[tokio::test]
async fn peer_listener_refuses_an_uninstalled_certificate_before_reading_its_body() {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    use tower::ServiceExt;
    let (ca, identities) = certificates();
    let network = ClusterNetwork::new(
        1,
        &identities[0],
        ca.as_bytes(),
        (0..2)
            .map(|index| PeerConfig {
                node_id: index as u64 + 1,
                endpoint: "https://localhost:1".into(),
                certificate_pins: BTreeSet::from([identities[index].certificate_pin()]),
            })
            .collect(),
        PeerLimits::default(),
    )
    .unwrap();
    network.install_audit(Arc::new(TestAudit)).unwrap();
    let polled = Arc::new(AtomicBool::new(false));
    let request = |pin| {
        let mut request = Request::builder()
            .method("POST")
            .uri(RPC_PATH)
            .header("content-type", "application/json")
            .body(axum::body::Body::new(StalledBody(polled.clone())))
            .unwrap();
        request
            .extensions_mut()
            .insert(AuthenticatedTlsPeer::for_test(pin));
        request
    };
    // No client certificate, and a certificate from the same CA that no
    // installed peer uses: refused without reading any of the body.
    for uninstalled in [None, Some(identities[2].certificate_pin())] {
        let response = tokio::time::timeout(
            Duration::from_secs(10),
            network.router().oneshot(request(uninstalled)),
        )
        .await
        .expect("an uninstalled certificate waited for its body")
        .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(!polled.load(SeqCst));
    }
    // An installed peer's request goes on to read its body.
    let installed = tokio::spawn(
        network
            .router()
            .oneshot(request(Some(identities[1].certificate_pin()))),
    );
    tokio::time::timeout(Duration::from_secs(10), async {
        while !polled.load(SeqCst) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("an installed peer's body was never read");
    installed.abort();
}
