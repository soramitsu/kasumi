//! Actual encrypted graph/materialization tests with a real three-voter issuer.
//! ControlFixture signs explicit input fixtures here; native Control-quorum
//! issuance is covered separately by the server lifecycle end-to-end tests.
use super::super::bootstrap_open_tests::AdmittedFixturePut;
use super::*;
use kasumi_engine::{
    RestoreSource, TargetLifecycleInvocation, TargetMaterializationConfig, TargetOperation,
    TargetOperationScope, TargetReplicaConfig, TargetSigner, materialize_target_replica,
    open_target_replica, resume_target_materialization,
};
use kasumi_store::{FilesystemBackupDestination, StorageAccess, TenantStorageSet, TenantStore};

/// Immediate phase closure can race the final durable application or its
/// acknowledgement. Completion still requires every actual owner to join;
/// preserve the exact access-fenced error rather than assuming a clean exit.
fn is_access_fenced_write(error: &openraft::StorageError<u64>) -> bool {
    if !matches!(error, openraft::StorageError::IO { .. }) {
        return false;
    }
    [
        "tenant is sealed: key-access lease unavailable or expired",
        "domain transaction committed; access expired before acknowledgment; outcome unknown",
        "Sealed: independent serving authority unavailable",
    ]
    .into_iter()
    .any(|message| {
        // The adapter's terminal I/O cause is untyped. Compare the complete
        // Store/Write diagnostic, never an arbitrary matching substring.
        let expected = openraft::StorageError::<u64>::from_io_error(
            openraft::ErrorSubject::Store,
            openraft::ErrorVerb::Write,
            std::io::Error::other(message),
        );
        error.to_string() == expected.to_string()
    })
}

fn is_access_fenced_core(error: &openraft::error::Fatal<u64>) -> bool {
    matches!(error, openraft::error::Fatal::StorageError(storage) if is_access_fenced_write(storage))
}

fn is_access_fenced_replication(
    replication: &openraft::error::ReplicationShutdownError<u64, tokio::task::JoinError>,
) -> bool {
    (1..=4).contains(&replication.target)
        && replication.snapshot.is_none()
        && replication
            .stream
            .as_ref()
            .and_then(|stream| stream.storage_error())
            .is_some_and(|error| is_access_fenced_write(error))
}

fn assert_target_close_outcomes(
    original: kasumi_types::drain::DrainResult,
    repeated: kasumi_types::drain::DrainResult,
) {
    use kasumi_types::drain::DrainCompletion;
    let (failure, repeated) = match (original, repeated) {
        (Ok(()), Ok(())) => return,
        (Err(failure), Err(repeated)) => (failure, repeated),
        outcomes => panic!("target drain changed its original outcome: {outcomes:?}"),
    };
    assert_eq!(
        failure.completion(),
        DrainCompletion::Complete,
        "{failure:?}"
    );
    assert_eq!(
        repeated.completion(),
        DrainCompletion::Complete,
        "{repeated:?}"
    );
    assert_eq!(failure.issues().len(), 1, "{failure:?}");
    assert_eq!(repeated.issues().len(), 1, "{repeated:?}");
    let issue = &failure.issues()[0];
    assert!(kasumi_types::drain::DrainIssueRef::ptr_eq(
        issue,
        &repeated.issues()[0]
    ));
    assert_eq!(issue.component(), "OpenRaft runtime");
    assert_eq!(issue.instance(), 0);
    let runtime = issue
        .error()
        .downcast_ref::<openraft::error::ShutdownError<u64, tokio::task::JoinError>>()
        .expect("original typed OpenRaft shutdown error missing");
    assert!(runtime.core_join_error().is_none(), "{runtime:?}");
    assert!(runtime.ticker().is_none(), "{runtime:?}");
    assert!(runtime.snapshot_builder().is_none(), "{runtime:?}");
    assert!(runtime.auxiliary().is_empty(), "{runtime:?}");
    assert!(runtime.incoming_snapshot().is_none(), "{runtime:?}");
    let mut observed = 0;
    if let Some(core) = runtime.core() {
        assert!(is_access_fenced_core(core), "{core:?}");
        observed += 1;
    }
    if let Some(worker) = runtime.state_machine() {
        let storage = worker
            .storage_error()
            .expect("actual access-fenced state-machine error missing");
        assert!(is_access_fenced_write(storage), "{storage:?}");
        observed += 1;
    }
    // Immediate gate closure also fences an actual replication storage reader.
    // Preserve its exact child identity and original storage cause; a join or
    // snapshot failure cannot pass this classifier.
    for replication in runtime.replications() {
        assert!(is_access_fenced_replication(replication), "{replication:?}");
        observed += 1;
    }
    assert!(
        observed > 0,
        "no original access-fenced child failure: {runtime:?}"
    );
    eprintln!("target owners drained with their original access-fenced outcome: {failure:?}");
}

#[test]
fn target_close_diagnostic_rejects_unrelated_storage_failures() {
    use openraft::{ErrorSubject, ErrorVerb, StorageError};
    let closed = "tenant is sealed: key-access lease unavailable or expired";
    let serving_closed = "Sealed: independent serving authority unavailable";
    let failure = |subject, verb, message: &str| {
        StorageError::<u64>::from_io_error(subject, verb, std::io::Error::other(message))
    };
    assert!(is_access_fenced_write(&failure(
        ErrorSubject::Store,
        ErrorVerb::Write,
        closed,
    )));
    assert!(is_access_fenced_write(&failure(
        ErrorSubject::Store,
        ErrorVerb::Write,
        serving_closed,
    )));
    assert!(!is_access_fenced_write(&failure(
        ErrorSubject::Store,
        ErrorVerb::Read,
        serving_closed,
    )));
    assert!(!is_access_fenced_write(&failure(
        ErrorSubject::Vote,
        ErrorVerb::Write,
        serving_closed,
    )));
    assert!(!is_access_fenced_write(&failure(
        ErrorSubject::Store,
        ErrorVerb::Read,
        closed,
    )));
    assert!(!is_access_fenced_write(&failure(
        ErrorSubject::Vote,
        ErrorVerb::Write,
        closed,
    )));
    assert!(!is_access_fenced_write(&failure(
        ErrorSubject::Store,
        ErrorVerb::Write,
        "injected storage failure",
    )));
    assert!(!is_access_fenced_write(&failure(
        ErrorSubject::Store,
        ErrorVerb::Write,
        &format!("unrelated failure: {closed}"),
    )));
    assert!(!is_access_fenced_write(&failure(
        ErrorSubject::Store,
        ErrorVerb::Write,
        &format!("unrelated failure: {serving_closed}"),
    )));
}

#[test]
fn target_close_core_diagnostic_requires_exact_access_fenced_write() {
    use openraft::{ErrorSubject, ErrorVerb, StorageError, error::Fatal};
    let failure = |subject, verb, message: &str| {
        Fatal::StorageError(StorageError::<u64>::from_io_error(
            subject,
            verb,
            std::io::Error::other(message),
        ))
    };
    let closed = "tenant is sealed: key-access lease unavailable or expired";
    assert!(is_access_fenced_core(&failure(
        ErrorSubject::Store,
        ErrorVerb::Write,
        closed,
    )));
    assert!(!is_access_fenced_core(&failure(
        ErrorSubject::Store,
        ErrorVerb::Read,
        closed,
    )));
    assert!(!is_access_fenced_core(&failure(
        ErrorSubject::Vote,
        ErrorVerb::Write,
        closed,
    )));
    assert!(!is_access_fenced_core(&failure(
        ErrorSubject::Store,
        ErrorVerb::Write,
        "unrelated failure",
    )));
    assert!(!is_access_fenced_core(&Fatal::Panicked));
}

#[test]
fn target_close_replication_diagnostic_preserves_child_failure_boundaries() {
    use openraft::error::{ReplicationShutdownError, ShutdownTaskError};
    let error = || {
        openraft::StorageError::<u64>::from_io_error(
            openraft::ErrorSubject::Store,
            openraft::ErrorVerb::Write,
            std::io::Error::other("tenant is sealed: key-access lease unavailable or expired"),
        )
    };
    let mut replication = ReplicationShutdownError::<u64, tokio::task::JoinError> {
        owner_id: 1,
        target: 3,
        stream: Some(ShutdownTaskError::Storage(Arc::new(error()))),
        snapshot: None,
    };
    assert!(is_access_fenced_replication(&replication));
    replication.snapshot = Some(ShutdownTaskError::Storage(Arc::new(error())));
    assert!(!is_access_fenced_replication(&replication));
    replication.snapshot = None;
    // The first retained OpenRaft replication owner has sequence zero.
    replication.owner_id = 0;
    assert!(is_access_fenced_replication(&replication));
    replication.owner_id = 1;
    replication.target = 5;
    assert!(!is_access_fenced_replication(&replication));
    replication.target = 3;
    replication.stream = None;
    assert!(!is_access_fenced_replication(&replication));
    replication.stream = Some(ShutdownTaskError::Storage(Arc::new(
        openraft::StorageError::<u64>::from_io_error(
            openraft::ErrorSubject::Store,
            openraft::ErrorVerb::Write,
            std::io::Error::other("unrelated replication write failure"),
        ),
    )));
    assert!(!is_access_fenced_replication(&replication));
}

async fn audit(
    node: NodeStore,
    admission: Arc<kasumi_engine::admission::NodeAdmission>,
    existing: bool,
) -> Arc<kasumi_engine::SecurityAudit> {
    let provider = Arc::new(LocalKeyProvider::new([0xa7; 32]));
    let store = if existing {
        TenantStore::open_existing_fixture(node, kasumi_engine::SECURITY_TENANT.into(), provider)
            .await
    } else {
        TenantStore::initialize_catalog_fixture(
            node,
            kasumi_engine::SECURITY_TENANT.into(),
            provider,
        )
        .await
    }
    .unwrap();
    // These stores model distinct processes. Audit and database on each node
    // share one admission governor, rather than the test-process fallback.
    if existing {
        kasumi_engine::SecurityAudit::open(store, Default::default(), admission)
    } else {
        kasumi_engine::SecurityAudit::initialize(store, Default::default(), admission)
    }
    .unwrap()
}
struct MaterialFixture {
    issuer: Fixture,
    control: ControlFixture,
    target: RecoveryTarget,
    source: RestoreSource,
    input: TargetMaterializationInput,
    intent: SignedControlIntent,
    signers: BTreeMap<u64, TargetSigner>,
    physical: BTreeMap<u64, PhysicalFixture>,
    _source_physical: PhysicalFixture,
    target_files: std::sync::Mutex<BTreeSet<u64>>,
    target_nodes: std::sync::Mutex<BTreeMap<u64, NodeStore>>,
    target_start_timeout_ms: u64,
    /// Scratch left to each target start when the source holds bulk documents.
    start_scratch: Option<u64>,
}
/// Together these make one image larger than `BULK_START_SCRATCH`.
const BULK_DOCUMENTS: usize = 32;
const BULK_SCRATCH: u64 = 96 << 20;
const BULK_START_SCRATCH: u64 = 22 << 20;

fn bulk_body(index: usize) -> serde_json::Value {
    let text: String = (0..16)
        .map(|part| format!("b{index:03x}{part:04x}").repeat(6 << 10))
        .collect();
    serde_json::json!({"payload":text})
}
impl MaterialFixture {
    /// Fill the target's scratch disk until less than one image copy is left,
    /// as a node restoring more data than its scratch limit would see.
    fn hold_scratch(
        &self,
        id: u64,
        stores: &TenantStorageSet,
    ) -> Option<kasumi_store::EncryptedSpool> {
        let left = self.start_scratch?;
        let disk = &self.physical[&id].scratch;
        let manifest = stores
            .application()
            .get("engine.bootstrap", b"manifest")
            .unwrap()
            .unwrap();
        let manifest: serde_json::Value = serde_json::from_slice(manifest.as_bytes()).unwrap();
        let sample = disk.snapshot();
        let bytes = sample
            .max_bytes
            .checked_sub(sample.charged_bytes)
            .and_then(|free| free.checked_sub(left))
            .unwrap();
        let mut held = kasumi_store::EncryptedSpool::new(disk, bytes).unwrap();
        held.reserve(bytes).unwrap();
        let image = manifest["bytes"].as_u64().unwrap();
        assert!(!kasumi_store::EncryptedSpool::fits_budget(disk, image).unwrap());
        Some(held)
    }
    fn assert_bulk_documents(&self, database: &kasumi_engine::Database) {
        if self.start_scratch.is_none() {
            return;
        }
        let generation = database.engine().generation().unwrap();
        for index in [0, BULK_DOCUMENTS - 1] {
            let id = format!("bulk-{index:02}");
            let document =
                kasumi_engine::test_utils::fixture_document(&generation, "history", &id).unwrap();
            assert_eq!(document.body, bulk_body(index));
        }
    }
    fn reserve_dispatch(
        &self,
        journal: &Arc<kasumi_engine::TargetJournal>,
        root: &ControlSigningRoot,
        phase: &RecoveryPhaseRecord,
        intent: &LifecycleIntent,
        request: &TargetRuntimeRequest,
    ) -> anyhow::Result<kasumi_engine::InitialDispatchReservation> {
        match journal.reserve_initial_dispatch(root, phase, intent, request) {
            Err(error) if error.is::<kasumi_engine::MissingTargetWriter>() => journal
                .reserve_observed_initial_dispatch(
                    root,
                    phase,
                    intent,
                    request,
                    &self.writer(journal),
                ),
            result => result,
        }
    }
    fn writer(
        &self,
        journal: &Arc<kasumi_engine::TargetJournal>,
    ) -> kasumi_engine::CurrentTargetJournalWriter {
        let read = journal.begin_writer_read().unwrap();
        let observation = TargetWriterObservation {
            challenge: read.challenge().clone(),
            observed_term: 1,
            observed_revision: 1,
            observed_policy_epoch: 1,
            membership_epoch: 1,
            retirements: KeyRetirementState::default(),
        };
        let bytes = serde_json::to_vec(&("kasumi.target-journal-writer.v1", &observation)).unwrap();
        let signature = hex::encode(self.control.key.sign(&bytes).as_ref());
        read.admit(&SignedTargetWriterObservation {
            observation,
            signature,
        })
        .unwrap()
    }
    async fn new() -> Self {
        Self::with_replay_observation(false).await
    }
    async fn with_replay_observation(observe: bool) -> Self {
        Self::with_source(observe, false).await
    }
    async fn with_source(observe: bool, bulk: bool) -> Self {
        let source_physical = PhysicalFixture::new().unwrap();
        let node = source_physical
            .create_new(source_physical.path("source.kv"), Uuid::new_v4())
            .unwrap();
        let source_admission = source_physical.admission.clone();
        let security = audit(node.clone(), source_admission.clone(), false).await;
        let sourcekey = Arc::new(LocalKeyProvider::new([51; 32]));
        let app =
            TenantStore::initialize_catalog_fixture(node.clone(), "city".into(), sourcekey.clone())
                .await
                .unwrap();
        let stores = kasumi_store::test_utils::initialize_custody_fixture(
            app,
            Arc::new(LocalKeyProvider::new([211; 32])),
        )
        .await
        .unwrap();
        let context = RequestContext {
            tenant: "city".into(),
            principal: "source-owner".into(),
            request_id: "backup".into(),
            scopes: BTreeSet::from([Action::Admin, Action::Read, Action::Write]),
            authorization: RequestAuthorization::service_identity(),
        };
        let source_store = stores.application().clone();
        let source_db = kasumi_engine::open_local(
            stores,
            Policy {
                grants: vec![Grant {
                    principal: context.principal.clone(),
                    collection: None,
                    actions: context.scopes.clone(),
                }],
                strict_read_audit: false,
            },
            Limits::default(),
            security.clone(),
        )
        .await
        .unwrap();
        source_db
            .administer(
                context.clone(),
                Operation::CreateCollection(CollectionDefinition {
                    name: "history".into(),
                    schema: serde_json::json!({"type":"object"}),
                    indexes: vec![],
                    write_mode: CollectionWriteMode::AppendOnly,
                    retention_class: CollectionRetentionClass::Operational,
                    strict_read_audit: false,
                }),
            )
            .await
            .unwrap();
        source_db
            .mutate(
                context.clone(),
                MutationBatch {
                    idempotency_key: "original-history".into(),
                    read_set: vec![],
                    operations: vec![Mutation::Put {
                        collection: "history".into(),
                        id: "immutable".into(),
                        expected: Precondition::Absent,
                        body: serde_json::json!({"source":"unchanged"}),
                    }],
                },
            )
            .await
            .unwrap();
        let bulk_documents = if bulk { BULK_DOCUMENTS } else { 0 };
        for index in 0..bulk_documents {
            let id = format!("bulk-{index:02}");
            source_db
                .mutate(
                    context.clone(),
                    MutationBatch {
                        idempotency_key: id.clone(),
                        read_set: vec![],
                        operations: vec![Mutation::Put {
                            collection: "history".into(),
                            id,
                            expected: Precondition::Absent,
                            body: bulk_body(index),
                        }],
                    },
                )
                .await
                .unwrap();
        }
        let destination = Arc::new(
            FilesystemBackupDestination::new(
                source_physical.path("backups"),
                16 << 20,
                source_physical.persistent.clone(),
            )
            .unwrap(),
        );
        let session = Uuid::new_v4();
        let publish =
            || source_db.backup_checkpoint(context.clone(), destination.as_ref(), session);
        let first = match publish().await {
            Ok(proof) => Some(proof),
            Err(failure)
                if failure.operation_error().is_some_and(|error| {
                    error.code == ErrorCode::UnknownOutcome && !error.has_physical_source()
                }) =>
            {
                eprintln!(
                    "uncertain source backup {session}: {failure:?}, admission {:?}",
                    source_admission.snapshot()
                );
                None
            }
            Err(failure) => panic!("source backup {session} failed: {failure:?}"),
        };
        // An expired proposal waiter can leave the completion audit applied.
        // Never replace the session or start over if its intent is absent.
        // The replay cases also exercise this path after a known completion.
        let checkpoint = match first {
            Some(proof) if !observe => proof,
            original => tokio::time::timeout(FIXTURE_OBSERVATION_WINDOW, async {
                while source_db.fixture_running_proposals() != 0 {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                let verified = source_store
                    .verify_backup_session(destination.as_ref(), session)
                    .await
                    .unwrap()
                    .expect("original backup intent missing");
                let intent = verified.intent();
                assert_eq!(intent.session_id, session);
                assert_eq!(intent.tenant, context.tenant);
                assert_eq!(intent.principal, context.principal);
                assert_eq!(intent.request_id, context.request_id);
                drop(verified);
                let proof = publish().await.expect("verify original source backup");
                if let Some(prior) = original {
                    assert_eq!(prior.checkpoint(), proof.checkpoint());
                }
                proof
            })
            .await
            .expect("original source backup did not settle"),
        };
        assert_eq!(checkpoint.backup_id(), session);
        drop(source_store);
        let target = RecoveryTarget {
            incarnation: Uuid::new_v4(),
            nodes: nodes(),
            checkpoint: checkpoint.checkpoint().clone(),
        };
        source_db.shutdown().await.unwrap();
        drop(source_db);
        security.shutdown().await.unwrap();
        drop(security);
        node.shutdown().await.unwrap();
        // Issuer consensus is first needed for enrollment. Keep its three
        // voters out of the independent standalone backup's lifetime.
        let control = ControlFixture::new();
        let mut issuer = control.issuer().await;
        if observe {
            issuer.replayed_unknown_replies = Some(Mutex::default());
        }
        let source_id = Uuid::parse_str(&target.checkpoint.source_incarnation).unwrap();
        super::activation_gate_tests::exact_administrative(
            &issuer,
            issuer.command(AuthorityAction::Enroll {
                incarnation: source_id,
                nodes: nodes(),
            }),
        )
        .await;
        super::activation_gate_tests::exact_administrative(
            &issuer,
            issuer.command(AuthorityAction::PrepareTarget {
                source_incarnation: source_id,
                source_epoch: 1,
                target: target.clone(),
            }),
        )
        .await;
        let input = TargetMaterializationInput {
            destination_alias: "target-backups".into(),
            backup_id: target.checkpoint.backup_id,
            source_purpose_sha256: digest(&kasumi_store::StoragePurpose::LocalFixture).unwrap(),
            target_incarnation: target.incarnation,
            voters: (1..=3)
                .map(|id| {
                    (
                        id,
                        TargetPeer {
                            endpoint: format!("target-{id}"),
                            failure_domain: format!("zone-{id}"),
                        },
                    )
                })
                .collect(),
        };
        let mut intent = control.intent(&issuer, &target, 1_500_000);
        intent.observation.intent.request.phase_input_sha256 = input.digest().unwrap();
        let mut signers = BTreeMap::new();
        for n in nodes() {
            let pkcs8 = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
            let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
            intent
                .observation
                .intent
                .request
                .target_nodes
                .get_mut(&n.node_id)
                .unwrap()
                .attestation_public_key = hex::encode(pair.public_key().as_ref());
            signers.insert(
                n.node_id,
                TargetSigner::from_pkcs8(n, pkcs8.as_ref()).unwrap(),
            );
        }
        intent.observation.intent.request_sha256 =
            digest(&intent.observation.intent.request).unwrap();
        control.sign_intent(&mut intent);
        accepted_on_current_leader(&issuer, request(&intent)).await;
        Self {
            issuer,
            control,
            target,
            source: RestoreSource {
                destination_alias: input.destination_alias.clone(),
                destination,
                keys: sourcekey,
                timeout_ms: 60_000,
            },
            input,
            intent,
            signers,
            target_files: Default::default(),
            target_nodes: Default::default(),
            target_start_timeout_ms: 60_000,
            start_scratch: bulk.then_some(BULK_START_SCRATCH),
            physical: (1..=3)
                .map(|id| {
                    let physical = if bulk {
                        PhysicalFixture::with_scratch_limit(BULK_SCRATCH)
                    } else {
                        PhysicalFixture::new()
                    };
                    (id, physical.unwrap())
                })
                .collect(),
            _source_physical: source_physical,
        }
    }
    async fn phase(
        &self,
        id: u64,
        intent: &SignedControlIntent,
    ) -> (
        Arc<TargetOperationScope>,
        Arc<TenantStorageSet>,
        Arc<kasumi_engine::SecurityAudit>,
    ) {
        let issuer = self.issuer.leader().await;
        let trust = self.issuer.trust_for(id);
        let node_identity = nodes().into_iter().find(|n| n.node_id == id).unwrap();
        let node_store_id = kasumi_store::node_store_ids::target_generation(
            self.control.root.control_incarnation,
            "city",
            self.target.incarnation,
            &node_identity.verifier,
        )
        .unwrap();
        let node_context = AuthenticatedNode::from_verified_transport(
            self.issuer.context(&node_identity.principal),
            node_identity.certificate_sha256.clone(),
        )
        .unwrap();
        let mut serving = ServingBoot::with_test_clock(
            trust.clone(),
            ServingIdentity {
                tenant: "city".into(),
                incarnation: self.target.incarnation,
                authority_epoch: 2,
                node: node_identity.clone(),
            },
            self.issuer.clock.clone(),
        )
        .unwrap();
        if intent.observation.intent.request.phase != LifecyclePhase::Activate {
            serving = serving.for_restore_preparation();
        }
        let attempt = serving.begin_acquisition().unwrap();
        let lease = issuer
            .acquire(
                AuthenticatedNode::from_verified_transport(
                    self.issuer.context(&node_identity.principal),
                    node_identity.certificate_sha256.clone(),
                )
                .unwrap(),
                attempt.request().clone(),
            )
            .await
            .unwrap()
            .0;
        let serving = ServingGate::new(attempt.verify(lease).unwrap()).unwrap();
        let verified = ControlTrust::install(self.control.root.clone())
            .unwrap()
            .verify_intent(intent)
            .unwrap();
        let boot =
            LifecycleBoot::with_clock(trust, node_identity, self.issuer.clock.clone()).unwrap();
        let attempt = boot.begin(&verified).unwrap();
        let lease = issuer
            .acquire_lifecycle(node_context, attempt.request().clone())
            .await
            .unwrap()
            .0;
        let gate = LifecycleGate::with_test_clock(
            super::activation_gate_tests::original_control(
                &self.issuer,
                &self.control,
                intent.observation.intent.original_credential_expires_at_ms,
            ),
            attempt.verify(lease).unwrap(),
            self.issuer.epoch.clone(),
        )
        .unwrap();
        let scope = TargetOperationScope::new(
            TargetLifecycleInvocation::from_verified(gate.clone()).unwrap(),
        )
        .unwrap();
        // Production runner obtains this original operation before providers.
        // The helper's actual opener is under the same opaque gate; each tested
        // materialization still explicitly obtains its registered operation.
        let first_creation = self.target_files.lock().unwrap().insert(id);
        if !first_creation {
            self.shutdown_target_node(id).await;
        }
        let node = {
            let path = self.physical[&id].path(format!("target-{id}.kv"));
            if first_creation {
                self.physical[&id].create_new(path, node_store_id)
            } else {
                self.physical[&id].open_existing(path, node_store_id)
            }
            .unwrap()
        };
        self.target_nodes.lock().unwrap().insert(id, node.clone());
        let security = audit(
            node.clone(),
            self.physical[&id].admission.clone(),
            !first_creation,
        )
        .await;
        let stores = if first_creation {
            TenantStorageSet::initialize_catalogs(
                node,
                "city".into(),
                Arc::new(LocalKeyProvider::new([61; 32])),
                Arc::new(LocalKeyProvider::new([221; 32])),
                StorageAccess::target_phase(serving, gate).unwrap(),
            )
            .await
        } else {
            TenantStorageSet::open_existing(
                node,
                "city".into(),
                Arc::new(LocalKeyProvider::new([61; 32])),
                Arc::new(LocalKeyProvider::new([221; 32])),
                StorageAccess::target_phase(serving, gate).unwrap(),
            )
            .await
        }
        .unwrap();
        // Select the fixture's local-replica-only audit placement before replay,
        // just as the production installer does for this target-purpose store.
        kasumi_engine::test_utils::install_local_replica_audit_placement(stores.application())
            .unwrap();
        (scope, stores, security)
    }
    async fn shutdown_target_node(&self, id: u64) {
        let node = { self.target_nodes.lock().unwrap().remove(&id) };
        if let Some(node) = node {
            node.shutdown().await.unwrap();
        }
    }
    fn config(&self, id: u64) -> TargetMaterializationConfig {
        TargetMaterializationConfig {
            node_id: id,
            incarnation: self.target.incarnation,
            voters: self
                .input
                .voters
                .iter()
                .map(|(id, p)| {
                    (
                        *id,
                        kasumi_engine::ReplicaPlacement {
                            address: p.endpoint.clone(),
                            failure_domain: p.failure_domain.clone(),
                        },
                    )
                })
                .collect(),
            admission: self.physical[&id].admission.clone(),
        }
    }
    async fn close(self) {
        self.issuer.close().await;
    }
}
#[tokio::test]
async fn actual_target_materialization_preserves_image_and_original_operation_fence() {
    let f = MaterialFixture::new().await;
    let (scope, stores, audit) = f.phase(1, &f.intent).await;
    let early =
        kasumi_engine::TargetRequestAdmission::capture(scope.invocation().context().clone(), 1)
            .unwrap();
    // Native request admission precedes remote acquisition. Expiry before
    // acquiring the phase cannot be replaced with a later operation timeout.
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert!(scope.begin_admitted(early).is_err());
    assert!(
        stores
            .application()
            .get("engine.bootstrap", b"manifest")
            .unwrap()
            .is_none()
    );
    let original = scope.invocation().context();
    let mut different =
        super::activation_gate_tests::original_control(&f.issuer, &f.control, 1_500_000);
    different.request_id = original.request_id.clone();
    assert_eq!(different, *original);
    let substituted = kasumi_engine::TargetRequestAdmission::capture(different, 60_000).unwrap();
    assert!(scope.begin_admitted(substituted).is_err());
    let operation = scope.begin_operation(60_000).unwrap();
    let materialized = materialize_target_replica(
        &operation,
        &f.source,
        stores.clone(),
        f.input.clone(),
        f.config(1),
        audit.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        stores
            .custody()
            .store()
            .get("raft.meta", b"node_id")
            .unwrap()
            .as_deref(),
        Some(serde_json::to_vec(&1_u64).unwrap().as_slice())
    );
    assert_eq!(
        stores
            .custody()
            .store()
            .get("raft.meta", b"group")
            .unwrap()
            .as_deref(),
        Some(
            serde_json::to_vec(&format!("city/{}", f.target.incarnation))
                .unwrap()
                .as_slice()
        )
    );
    let proof = f.signers[&1]
        .sign_materialized(&materialized.proof, &operation)
        .await
        .unwrap();
    assert_eq!(
        proof.fact.origin.materialization.request.checkpoint,
        f.target.checkpoint
    );
    assert_eq!(proof.fact.revision_base, f.target.checkpoint.revision + 1);
    drop(operation);
    let followup = super::activation_gate_tests::original_control(&f.issuer, &f.control, 1_500_000);
    let fresh = scope
        .begin_followup(
            kasumi_engine::TargetRequestAdmission::capture(followup.clone(), 60_000).unwrap(),
        )
        .unwrap();
    assert!(
        fresh
            .context()
            .authorization
            .same_live_invocation(&followup.authorization)
    );
    assert!(
        !fresh
            .context()
            .authorization
            .same_live_invocation(&scope.invocation().context().authorization)
    );
    assert!(materialized.proof.release(&fresh).await.is_err());
    assert!(
        f.signers[&1]
            .sign_materialized(&materialized.proof, &fresh)
            .await
            .is_err()
    );
    let retried = materialize_target_replica(
        &fresh,
        &f.source,
        stores.clone(),
        f.input.clone(),
        f.config(1),
        audit.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        f.signers[&1]
            .sign_materialized(&retried.proof, &fresh)
            .await
            .unwrap(),
        proof
    );
    let wrong = TargetSigner::from_pkcs8(
        nodes().first().unwrap().clone(),
        Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
            .unwrap()
            .as_ref(),
    )
    .unwrap();
    assert!(
        wrong
            .sign_materialized(&retried.proof, &fresh)
            .await
            .is_err()
    );
    drop(retried);
    drop(materialized);
    drop(fresh);
    scope.close();
    scope.drain().await;
    stores.shutdown().await.unwrap();
    drop(stores);
    audit.shutdown().await.unwrap();
    drop(audit);
    f.close().await;
}

#[tokio::test]
async fn fresh_materialization_admission_preserves_expired_origin_and_exact_published_image() {
    let mut f = MaterialFixture::new().await;
    // The short original grant is an explicit signed fixture; retained-origin
    // validation by an actual Control quorum is covered in engine/lifecycle.
    f.intent.observation.intent.request.command_id = Uuid::new_v4();
    f.intent
        .observation
        .intent
        .original_credential_expires_at_ms = 1_000_500;
    f.intent.observation.intent.request_sha256 =
        digest(&f.intent.observation.intent.request).unwrap();
    f.control.sign_intent(&mut f.intent);
    accepted_on_current_leader(&f.issuer, request(&f.intent)).await;
    let (scope, stores, audit) = f.phase(1, &f.intent).await;
    let operation = scope.begin_operation(60_000).unwrap();
    let result = materialize_target_replica(
        &operation,
        &f.source,
        stores.clone(),
        f.input.clone(),
        f.config(1),
        audit.clone(),
    )
    .await
    .unwrap();
    let original = f.signers[&1]
        .sign_materialized(&result.proof, &operation)
        .await
        .unwrap();
    let origin = original.fact.origin.clone();
    f.issuer.clock.0.store(600, Ordering::SeqCst);
    assert!(operation.check().is_err());
    assert!(result.proof.release(&operation).await.is_err());
    drop(result);
    drop(operation);
    scope.close();
    scope.drain().await;
    stores.shutdown().await.unwrap();
    drop(stores);
    audit.shutdown().await.unwrap();
    drop(audit);

    let mut resume = f.intent.clone();
    let next = &mut resume.observation.intent;
    next.request.command_id = Uuid::new_v4();
    next.request.phase = LifecyclePhase::ResumeMaterialize;
    next.request.phase_input_sha256 = origin.resume_digest().unwrap();
    next.request.resume_origin = Some(Box::new(origin.clone()));
    next.request_sha256 = digest(&next.request).unwrap();
    next.accepted_at_ms = 1_000_600;
    next.original_credential_expires_at_ms = 1_500_000;
    next.revision += 1;
    resume.observation.observed_revision = next.revision;
    f.control.sign_intent(&mut resume);
    accepted_on_current_leader(&f.issuer, request(&resume)).await;
    let mut materialized = BTreeMap::new();
    for id in 1..=3 {
        let (scope, stores, audit) = f.phase(id, &resume).await;
        let operation = scope.begin_operation(60_000).unwrap();
        assert!(
            materialize_target_replica(
                &operation,
                &f.source,
                stores.clone(),
                f.input.clone(),
                f.config(id),
                audit.clone(),
            )
            .await
            .is_err()
        );
        let result = resume_target_materialization(
            &operation,
            &f.source,
            stores.clone(),
            origin.clone(),
            f.config(id),
            audit.clone(),
        )
        .await
        .unwrap();
        let proof = f.signers[&id]
            .sign_materialized(&result.proof, &operation)
            .await
            .unwrap();
        assert_eq!(proof.fact.origin, origin);
        assert_eq!(proof.fact.bootstrap_sha256, original.fact.bootstrap_sha256);
        assert_eq!(
            proof
                .fact
                .origin
                .materialization
                .original_credential_expires_at_ms,
            1_000_500
        );
        if id == 1 {
            assert_eq!(proof, original);
        }
        materialized.insert(id, proof);
        drop(result);
        drop(operation);
        scope.close();
        scope.drain().await;
        stores.shutdown().await.unwrap();
        drop(stores);
        audit.shutdown().await.unwrap();
    }
    verify_target_materializations(&origin, &materialized).unwrap();
    f.close().await;
}

#[tokio::test]
async fn materialization_rejects_authenticated_backup_purpose_substitution_before_publication() {
    let mut f = MaterialFixture::new().await;
    f.input.source_purpose_sha256 = "fe".repeat(32);
    let intent = &mut f.intent.observation.intent;
    intent.request.command_id = Uuid::new_v4();
    intent.request.phase_input_sha256 = f.input.digest().unwrap();
    intent.request_sha256 = digest(&intent.request).unwrap();
    f.control.sign_intent(&mut f.intent);
    accepted_on_current_leader(&f.issuer, request(&f.intent)).await;
    let (scope, stores, audit) = f.phase(1, &f.intent).await;
    let operation = scope.begin_operation(60_000).unwrap();
    let error = materialize_target_replica(
        &operation,
        &f.source,
        stores.clone(),
        f.input.clone(),
        f.config(1),
        audit.clone(),
    )
    .await
    .err()
    .unwrap();
    assert!(
        format!("{error:#}").contains("source purpose differs from the authenticated backup root"),
        "{error:#}"
    );
    assert!(
        stores
            .application()
            .get("engine.bootstrap", b"manifest")
            .unwrap()
            .is_none()
    );
    assert!(
        stores
            .custody()
            .store()
            .get("raft.meta", b"application_bootstrap_sha256")
            .unwrap()
            .is_none()
    );
    drop(operation);
    scope.close();
    scope.drain().await;
    stores.shutdown().await.unwrap();
    drop(stores);
    audit.shutdown().await.unwrap();
    f.close().await;
}

struct RunningTarget {
    id: u64,
    operation: TargetOperation,
    scope: Arc<TargetOperationScope>,
    stores: Arc<TenantStorageSet>,
    audit: Arc<kasumi_engine::SecurityAudit>,
    owner: kasumi_engine::TargetReplica,
    initial_start: Option<InitialStartFixture>,
}
struct InitialStartFixture {
    journal: Arc<kasumi_engine::TargetJournal>,
    journal_store: Arc<TenantStore>,
    phase: kasumi_types::RecoveryPhaseRecord,
    request: kasumi_types::TargetRuntimeRequest,
    identity: kasumi_types::TargetInitialDispatchIdentity,
}
impl RunningTarget {
    async fn initialize(
        &self,
        control: &SignedControlIntent,
        signer: &TargetSigner,
        f: &MaterialFixture,
    ) -> FixtureResult<(
        kasumi_types::RecoveryPhaseRecord,
        kasumi_types::TargetRuntimeRequest,
    )> {
        use kasumi_types::{RecoveryDispatch, RecoveryEffect, TargetRuntimeStep};
        let start = self
            .initial_start
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("fixture has no original Start owner"))?;
        let mut request = start.request.clone();
        let TargetRuntimeStep::Start(input) = &request.step else {
            unreachable!()
        };
        request.step = TargetRuntimeStep::Initialize(input.quorum().clone());
        let mut phase = start.phase.clone();
        phase.phase_id = Uuid::new_v4();
        phase.previous_phase = Some(start.phase.phase_id);
        phase.sequence += 1;
        phase.prepared_revision += 10;
        phase.input = RecoveryDispatch::Target {
            node_id: self.id,
            request: Box::new(request.clone()),
        };
        phase.input_sha256 = kasumi_types::staged_digest(&phase.input)?.0;
        let marker = phase
            .effect_attempts
            .get_mut(&RecoveryEffect::TargetCommand)
            .unwrap();
        marker.attempt_id = Uuid::new_v4();
        marker.input_sha256 = phase.input_sha256.clone();
        marker.begun_revision = phase.prepared_revision + 1;
        let lease = self.operation.invocation().gate().current()?;
        let control =
            ControlTrust::install(lease.commitment().root.clone())?.verify_intent(control)?;
        let kasumi_engine::InitialDispatchReservation::NewlyAccepted(candidate) = f
            .reserve_dispatch(
                &start.journal,
                &lease.commitment().root,
                &phase,
                &lease.commitment().intent,
                &request,
            )?
        else {
            return Err(anyhow::anyhow!("fixture Initialize candidate already consumed").into());
        };
        let permit = candidate
            .verify_initial_membership(self.id, LifecyclePhase::Initialize)?
            .bind_initialize(&start.journal, &self.operation, &self.owner)?;
        let association = permit.prove(
            &self.owner,
            start.journal.clone(),
            control,
            phase.clone(),
            &self.operation,
        )?;
        let signed = signer.sign_initialization_association(&association, &self.operation)?;
        association.commit(&signed, &self.operation).await?;
        Ok((phase, request))
    }
}
fn initial_complete(input: &TargetQuorumInput) -> kasumi_types::TargetCompletionInput {
    kasumi_types::TargetCompletionInput {
        quorum: input.clone(),
        predecessor: None,
    }
}
impl MaterialFixture {
    async fn initial_start(
        &self,
        id: u64,
        signed: &SignedControlIntent,
        input: &TargetReplicaInput,
    ) -> (
        kasumi_engine::TargetReplicaStartup,
        Option<InitialStartFixture>,
    ) {
        use kasumi_types::{
            RecoveryDispatch, RecoveryEffect, RecoveryEffectAttempt, RecoveryPhase,
            RecoveryPhaseRecord, TargetInitialDispatchIdentity, TargetJournalLimits,
            TargetRuntimeRequest, TargetRuntimeStep, staged_digest,
        };
        if signed.observation.intent.request.phase != LifecyclePhase::Initialize {
            return (kasumi_engine::TargetReplicaStartup::Established, None);
        }
        let node_identity = nodes().into_iter().find(|node| node.node_id == id).unwrap();
        let node = self.target_nodes.lock().unwrap()[&id].clone();
        let store = TenantStore::initialize_catalog(
            node,
            format!(
                "kasumi.target.{}.{id}",
                self.control.root.control_incarnation
            ),
            Arc::new(LocalKeyProvider::new([231; 32])),
            StorageAccess::target_journal(&self.control.root, &node_identity).unwrap(),
        )
        .await
        .unwrap();
        let journal = kasumi_engine::TargetJournal::create_new(
            store.clone(),
            kasumi_engine::TargetJournalInstallation {
                source_key_bindings_sha256: None,
                root: self.control.root.clone(),
                node: node_identity,
                audit_placement_bindings: std::collections::BTreeMap::from([(
                    "city".into(),
                    "ab".repeat(32),
                )]),
            },
            TargetJournalLimits {
                max_metadata_bytes: 4 << 20,
            },
            self.physical[&id].admission.clone(),
        )
        .unwrap();
        let lifecycle = &signed.observation.intent;
        let request = TargetRuntimeRequest {
            tenant: lifecycle.request.tenant.clone(),
            command_id: lifecycle.request.command_id,
            not_after_ms: lifecycle.original_credential_expires_at_ms,
            step: TargetRuntimeStep::Start(input.clone()),
        };
        let dispatch = RecoveryDispatch::Target {
            node_id: id,
            request: Box::new(request.clone()),
        };
        let digest = staged_digest(&dispatch).unwrap().0;
        let attempt_id = Uuid::new_v4();
        let phase = RecoveryPhaseRecord {
            operation_id: Uuid::new_v4(),
            phase_id: Uuid::new_v4(),
            sequence: 1,
            phase: RecoveryPhase::Initialize,
            completion_scope: None,
            previous_phase: None,
            input: dispatch,
            input_sha256: digest.clone(),
            principal: lifecycle.original_principal.clone(),
            admitted_at_ms: lifecycle.accepted_at_ms,
            original_credential_expires_at_ms: lifecycle.original_credential_expires_at_ms,
            prepared_revision: lifecycle.revision,
            effect_attempts: BTreeMap::from([(
                RecoveryEffect::TargetCommand,
                RecoveryEffectAttempt {
                    attempt_id,
                    input_sha256: digest.clone(),
                    admitted_at_ms: lifecycle.accepted_at_ms,
                    begun_revision: lifecycle.revision + 1,
                },
            )]),
            activation_acceptance: None,
            outcome: None,
            resolved_revision: None,
        };
        let identity = TargetInitialDispatchIdentity {
            operation_id: phase.operation_id,
            phase_id: phase.phase_id,
            attempt_id,
            input_sha256: digest,
        };
        let kasumi_engine::InitialDispatchReservation::NewlyAccepted(candidate) = self
            .reserve_dispatch(&journal, &self.control.root, &phase, lifecycle, &request)
            .unwrap()
        else {
            panic!("new fixture Start did not issue candidate")
        };
        let membership = candidate
            .verify_initial_membership(id, LifecyclePhase::Initialize)
            .unwrap();
        (
            kasumi_engine::TargetReplicaStartup::Initial {
                membership,
                journal: journal.clone(),
            },
            Some(InitialStartFixture {
                journal,
                journal_store: store,
                phase,
                request,
                identity,
            }),
        )
    }
    async fn commit_phase(
        &self,
        phase: LifecyclePhase,
        input: &TargetQuorumInput,
    ) -> SignedControlIntent {
        let digest = if phase == LifecyclePhase::Complete {
            initial_complete(input).digest().unwrap()
        } else {
            input.digest().unwrap()
        };
        self.commit_phase_input(phase, digest, 1_500_000).await
    }
    async fn commit_phase_input(
        &self,
        phase: LifecyclePhase,
        input_sha256: String,
        expiry: u64,
    ) -> SignedControlIntent {
        let mut signed = self.intent.clone();
        let intent = &mut signed.observation.intent;
        intent.original_credential_expires_at_ms = expiry;
        intent.request.command_id = Uuid::new_v4();
        intent.request.phase = phase;
        intent.request.phase_input_sha256 = input_sha256;
        intent.request_sha256 = digest(&intent.request).unwrap();
        intent.revision += match phase {
            LifecyclePhase::Initialize => 1,
            _ => 2,
        };
        signed.observation.observed_revision = intent.revision;
        self.control.sign_intent(&mut signed);
        accepted_on_current_leader(&self.issuer, request(&signed)).await;
        signed
    }
    async fn materialize_all(&self) -> TargetQuorumInput {
        let mut materialized = BTreeMap::new();
        let mut origin_sha256 = None;
        for id in 1..=3 {
            let (scope, stores, audit) = self.phase(id, &self.intent).await;
            let operation = scope.begin_operation(60_000).unwrap();
            let result = materialize_target_replica(
                &operation,
                &self.source,
                stores.clone(),
                self.input.clone(),
                self.config(id),
                audit.clone(),
            )
            .await
            .unwrap();
            let signed = self.signers[&id]
                .sign_materialized(&result.proof, &operation)
                .await
                .unwrap();
            origin_sha256 = Some(signed.fact.origin.digest().unwrap());
            materialized.insert(id, signed);
            drop(result);
            drop(operation);
            scope.close();
            scope.drain().await;
            stores.shutdown().await.unwrap();
            drop(stores);
            audit.shutdown().await.unwrap();
        }
        let input = TargetQuorumInput {
            origin_sha256: origin_sha256.unwrap(),
            materialized,
        };
        kasumi_serving::verify_target_materializations(
            &input.materialized[&1].fact.origin,
            &input.materialized,
        )
        .unwrap();
        input
    }
    async fn open_targets(
        &self,
        phase: &SignedControlIntent,
        input: &TargetQuorumInput,
        router: &Arc<InProcessRouter>,
    ) -> Vec<RunningTarget> {
        let input = if phase.observation.intent.request.phase == LifecyclePhase::Complete {
            TargetReplicaInput::Completion(initial_complete(input))
        } else {
            TargetReplicaInput::Quorum(input.clone())
        };
        self.open_targets_input(phase, input, router).await
    }
    async fn open_targets_input(
        &self,
        phase: &SignedControlIntent,
        input: TargetReplicaInput,
        router: &Arc<InProcessRouter>,
    ) -> Vec<RunningTarget> {
        let mut targets = vec![];
        for id in 1..=3 {
            let (scope, stores, audit) = self.phase(id, phase).await;
            let operation = scope.begin_operation(self.target_start_timeout_ms).unwrap();
            let (startup, initial_start) = self.initial_start(id, phase, &input).await;
            let held = self.hold_scratch(id, &stores);
            let owner = open_target_replica(
                &operation,
                stores.clone(),
                input.clone(),
                TargetReplicaConfig {
                    node_id: id,
                    raft: fixture_raft_config(),
                    admission: self.physical[&id].admission.clone(),
                },
                router.clone(),
                audit.clone(),
                startup,
            )
            .await
            .unwrap();
            self.assert_bulk_documents(owner.database());
            drop(held);
            if let Some(start) = &initial_start {
                let verified = ControlTrust::install(self.control.root.clone())
                    .unwrap()
                    .verify_intent(phase)
                    .unwrap();
                start
                    .journal
                    .record_initial_start(
                        &verified,
                        &start.phase,
                        &start.identity,
                        &start.request,
                        &owner,
                    )
                    .unwrap()
                    .check()
                    .unwrap();
            }
            router.register(
                format!("city/{}", self.target.incarnation),
                id,
                owner.database().raft_group().raft().clone(),
            );
            targets.push(RunningTarget {
                id,
                operation,
                scope,
                stores,
                audit,
                owner,
                initial_start,
            });
        }
        targets
    }
    async fn close_targets(&self, targets: Vec<RunningTarget>, router: &InProcessRouter) {
        for mut t in targets {
            router.unregister(&format!("city/{}", self.target.incarnation), t.id);
            let original = t.owner.close().await;
            let repeated = t.owner.close().await;
            assert_target_close_outcomes(original, repeated);
            assert!(t.operation.invocation().gate().check().is_err());
            assert!(t.owner.database().raft_group().check_access().is_err());
            assert!(t.stores.application().check_access().is_err());
            assert!(t.stores.custody().store().check_access().is_err());
            drop(t.owner);
            if let Some(initial) = t.initial_start {
                initial.journal.shutdown().await.unwrap();
            }
            drop(t.operation);
            t.scope.close();
            t.scope.drain().await;
            assert!(t.scope.is_idle());
            t.stores.custody().store().shutdown().await.unwrap();
            drop(t.stores);
            t.audit.shutdown().await.unwrap();
            drop(t.audit);
            self.shutdown_target_node(t.id).await;
        }
    }
}
async fn current_target(targets: &[RunningTarget]) -> usize {
    tokio::time::timeout(FIXTURE_OBSERVATION_WINDOW, async {
        loop {
            for (i, t) in targets.iter().enumerate() {
                let g = t.owner.database().raft_group();
                let m = g.raft().metrics().borrow().clone();
                if m.current_leader == Some(m.id) && g.linearizable_barrier().await.is_ok() {
                    return i;
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap()
}

async fn elect_original_target(targets: &[RunningTarget], target: &RunningTarget) {
    let database = target.owner.database();
    let group = database.raft_group();
    // Forcing a new term every 300 ms can invalidate votes still in flight.
    // Wait for the incumbent to replicate its log to this exact candidate
    // before allowing its heartbeat lease to expire.
    tokio::time::timeout(FIXTURE_OBSERVATION_WINDOW, async {
        let mut peers = None;
        loop {
            target.operation.check().unwrap();
            let metrics = group.raft().metrics().borrow().clone();
            if metrics.current_leader == Some(target.id) {
                if group.linearizable_barrier().await.is_ok() {
                    let after = group.raft().metrics().borrow().clone();
                    if after.current_leader == Some(target.id)
                        && after.current_term == metrics.current_term
                        && targets.iter().all(|t| {
                            let observed = t.owner.database().raft_group().metrics();
                            observed.current_term == after.current_term
                                && observed.current_leader == Some(target.id)
                        })
                    {
                        break;
                    }
                }
            } else if peers.is_none()
                && let Some(leader) = metrics.current_leader
            {
                let incumbent = targets.iter().find(|t| t.id == leader).unwrap();
                let current = incumbent.owner.database().raft_group().metrics();
                if current.current_leader == Some(leader)
                    && current.current_term == metrics.current_term
                    && current.last_log_index.is_some()
                    && current
                        .replication
                        .as_ref()
                        .and_then(|r| r.get(&target.id))
                        .and_then(Option::as_ref)
                        .is_some_and(|matched| Some(matched.index) == current.last_log_index)
                {
                    let mut timers = kasumi_engine::test_utils::FollowerElectionTimers::hold(
                        targets.iter().map(|t| t.owner.database()),
                        target.id,
                    );
                    timers.pause_heartbeats();
                    peers = Some(timers);
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "target {} did not regain fixture leadership: {:?}",
            target.id,
            targets
                .iter()
                .map(|t| t.owner.database().raft_group().metrics().to_string())
                .collect::<Vec<_>>()
        )
    });
    target.operation.check().unwrap();
}

async fn exact_target_completion(
    targets: &[RunningTarget],
    target: &RunningTarget,
    input: &kasumi_types::TargetCompletionInput,
) -> kasumi_engine::VerifiedTargetCompletion {
    loop {
        target.operation.check().unwrap();
        elect_original_target(targets, target).await;
        match target
            .owner
            .database()
            .complete_target(&target.operation, input.clone())
            .await
        {
            Ok(proof) => return proof,
            Err(error)
                if matches!(
                    error.code,
                    ErrorCode::UnknownOutcome | ErrorCode::Unavailable
                ) => {}
            Err(error) => panic!("original target completion rejected: {error:?}"),
        }
        target.operation.check().unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn exact_target_activation(
    targets: &[RunningTarget],
    target: &RunningTarget,
    receipt: &kasumi_serving::SignedAuthorityReceipt,
) -> kasumi_engine::VerifiedTargetActivation {
    let database = target.owner.database();
    loop {
        target.operation.check().unwrap();
        elect_original_target(targets, target).await;
        match database
            .activate_target(&target.operation, receipt.clone())
            .await
        {
            Ok(proof) => {
                assert_eq!(
                    proof.fact().issuer_receipt_sha256,
                    receipt.receipt.digest().unwrap()
                );
                return proof;
            }
            Err(error)
                if matches!(
                    error.code,
                    ErrorCode::UnknownOutcome | ErrorCode::Unavailable
                ) => {}
            Err(error) => panic!("original target activation rejected: {error:?}"),
        }
        // An uncertain acknowledgement is resolved with the same issuer winner,
        // phase and operation. Its original deadline continues to bound retries.
        target.operation.check().unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn exact_target_inspection(
    targets: &[RunningTarget],
    target: &RunningTarget,
    signer: &TargetSigner,
    input: &TargetInspectionInput,
) -> (
    kasumi_engine::VerifiedTargetInspection,
    SignedTargetInspection,
) {
    let database = target.owner.database();
    let group = database.raft_group();
    tokio::time::timeout(FIXTURE_OBSERVATION_WINDOW, async {
        loop {
            target.operation.check().unwrap();
            elect_original_target(targets, target).await;
            let mut observed_term = group.raft().metrics().borrow().current_term;
            let result = async {
                let proof = database
                    .inspect_target(&target.operation, input.clone())
                    .await?;
                observed_term = proof.observation().observed_term;
                let signed = signer.sign_inspection(&proof, &target.operation).await?;
                Ok::<_, Error>((proof, signed))
            }
            .await;
            match result {
                Ok(observation) => return observation,
                Err(error) => {
                    target.operation.check().unwrap();
                    let metrics = group.raft().metrics().borrow().clone();
                    assert!(
                        error.code == ErrorCode::Unauthorized
                            && (metrics.current_leader != Some(target.id)
                                || metrics.current_term != observed_term),
                        "original target inspection rejected without a leader change: {error:?}"
                    );
                }
            }
            // Release fences bind each observation to its actual leader/term.
            // Re-observe under the same operation and exact inspection input;
            // never sign a stale proof or obtain a replacement phase/deadline.
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("original target inspection did not retain leadership through signing")
}

#[tokio::test]
async fn retained_initial_start_requires_the_same_live_prebound_child() {
    let f = MaterialFixture::new().await;
    let input = f.materialize_all().await;
    let signed = f.commit_phase(LifecyclePhase::Initialize, &input).await;
    let control = ControlTrust::install(f.control.root.clone())
        .unwrap()
        .verify_intent(&signed)
        .unwrap();
    let router = Arc::new(InProcessRouter::default());
    let targets = f.open_targets(&signed, &input, &router).await;
    let target = &targets[0];
    let start = target.initial_start.as_ref().unwrap();
    assert!(
        !target
            .owner
            .database()
            .raft_group()
            .raft()
            .is_initialized()
            .await
            .unwrap()
    );
    assert!(
        start
            .journal
            .resolve_initial_membership_history(
                &control,
                &start.phase,
                &start.identity,
                &start.request,
                &target.stores,
            )
            .is_err(),
        "Start acknowledgement is not a committed membership"
    );

    // The original response may be lost. A status read verifies the same
    // retained owner without sending or reserving another Start packet.
    let proof = start
        .journal
        .resolve_initial_start(
            &control,
            &start.phase,
            &start.identity,
            &start.request,
            &target.owner,
        )
        .unwrap();
    assert_eq!(proof.identity(), &start.identity);
    proof.check().unwrap();
    start
        .journal
        .record_initial_start(
            &control,
            &start.phase,
            &start.identity,
            &start.request,
            &target.owner,
        )
        .unwrap()
        .check()
        .unwrap();
    assert!(matches!(
        f.reserve_dispatch(
            &start.journal,
            &f.control.root,
            &start.phase,
            &signed.observation.intent,
            &start.request,
        )
        .unwrap(),
        kasumi_engine::InitialDispatchReservation::ExistingStatusOnly
    ));

    let mut wrong_identity = start.identity.clone();
    wrong_identity.attempt_id = Uuid::new_v4();
    assert!(
        start
            .journal
            .resolve_initial_start(
                &control,
                &start.phase,
                &wrong_identity,
                &start.request,
                &target.owner,
            )
            .is_err()
    );
    assert!(
        start
            .journal
            .resolve_initial_start(
                &control,
                &start.phase,
                &start.identity,
                &start.request,
                &targets[1].owner,
            )
            .is_err(),
        "another actual target child cannot replace the original Start owner"
    );
    let mut initialize = start.request.clone();
    initialize.step = kasumi_types::TargetRuntimeStep::Initialize(input.clone());
    assert!(
        start
            .journal
            .resolve_initial_start(
                &control,
                &start.phase,
                &start.identity,
                &initialize,
                &target.owner,
            )
            .is_err(),
        "Start status cannot resolve the later Initialize dispatch"
    );

    // A later Initialize is a separate accepted packet in the same recovery
    // operation. Its marker and journal key cannot overwrite the Start owner.
    let mut initialize_phase = start.phase.clone();
    initialize_phase.phase_id = Uuid::new_v4();
    initialize_phase.sequence = 4;
    initialize_phase.previous_phase = Some(Uuid::new_v4());
    initialize_phase.prepared_revision += 10;
    initialize_phase.input = kasumi_types::RecoveryDispatch::Target {
        node_id: target.id,
        request: Box::new(initialize.clone()),
    };
    initialize_phase.input_sha256 = kasumi_types::staged_digest(&initialize_phase.input)
        .unwrap()
        .0;
    let marker = initialize_phase
        .effect_attempts
        .get_mut(&kasumi_types::RecoveryEffect::TargetCommand)
        .unwrap();
    marker.attempt_id = Uuid::new_v4();
    marker.input_sha256 = initialize_phase.input_sha256.clone();
    marker.begun_revision = initialize_phase.prepared_revision + 1;
    let kasumi_engine::InitialDispatchReservation::NewlyAccepted(initialize_candidate) = f
        .reserve_dispatch(
            &start.journal,
            &f.control.root,
            &initialize_phase,
            &signed.observation.intent,
            &initialize,
        )
        .unwrap()
    else {
        panic!("distinct Initialize did not retain its own accepted packet")
    };
    assert_eq!(
        initialize_candidate.identity().operation_id,
        start.identity.operation_id
    );
    assert_ne!(
        initialize_candidate.identity().phase_id,
        start.identity.phase_id
    );
    assert_ne!(
        initialize_candidate.identity().attempt_id,
        start.identity.attempt_id
    );
    assert!(
        initialize_candidate
            .verify_initial_membership(target.id, LifecyclePhase::Initialize)
            .unwrap()
            .persist_target_raft_prebind(&start.journal, &target.stores)
            .is_err(),
        "later Initialize cannot replace the original node-local Start prebind"
    );
    start
        .journal
        .resolve_initial_start(
            &control,
            &start.phase,
            &start.identity,
            &start.request,
            &target.owner,
        )
        .unwrap()
        .check()
        .unwrap();

    // A proof already handed to the response path becomes unusable as soon
    // as its exact phase closes, even though permanent journal rows survive.
    target.scope.close();
    assert!(proof.check().is_err());
    assert!(
        start
            .journal
            .resolve_initial_start(
                &control,
                &start.phase,
                &start.identity,
                &start.request,
                &target.owner,
            )
            .is_err()
    );
    assert!(
        start
            .journal
            .record_initial_start(
                &control,
                &start.phase,
                &start.identity,
                &start.request,
                &target.owner,
            )
            .is_err()
    );
    f.close_targets(targets, &router).await;
    f.close().await;
}
#[tokio::test]
async fn initialize_association_reopens_and_requires_exact_start_and_custody_owner() {
    use kasumi_types::{RecoveryEffect, TargetInitialDispatchIdentity, TargetJournalLimits};
    let f = MaterialFixture::new().await;
    let input = f.materialize_all().await;
    let signed = f.commit_phase(LifecyclePhase::Initialize, &input).await;
    let control = ControlTrust::install(f.control.root.clone())
        .unwrap()
        .verify_intent(&signed)
        .unwrap();
    let router = Arc::new(InProcessRouter::default());
    let mut targets = f.open_targets(&signed, &input, &router).await;
    let (phase, request) = targets[0]
        .initialize(&signed, &f.signers[&targets[0].id], &f)
        .await
        .unwrap();
    let identity = TargetInitialDispatchIdentity {
        operation_id: phase.operation_id,
        phase_id: phase.phase_id,
        attempt_id: phase.effect_attempts[&RecoveryEffect::TargetCommand].attempt_id,
        input_sha256: phase.input_sha256.clone(),
    };
    let target = &mut targets[0];
    let start = target.initial_start.take().unwrap();
    start
        .journal
        .record_initial_membership_history(&control, &phase, &identity, &request, &target.stores)
        .unwrap()
        .require_owner(&target.owner)
        .unwrap();
    assert!(matches!(
        f.reserve_dispatch(
            &start.journal,
            &f.control.root,
            &phase,
            &signed.observation.intent,
            &request
        )
        .unwrap(),
        kasumi_engine::InitialDispatchReservation::ExistingStatusOnly
    ));
    let association_key = format!(
        "dispatch-initialize/{}/{}",
        identity.operation_id, identity.phase_id
    );
    let bytes = start
        .journal_store
        .get_bounded("target.journal", association_key.as_bytes(), 256 << 10)
        .unwrap()
        .unwrap();
    let metadata = start
        .journal_store
        .get_bounded("target.journal", b"metadata", 256 << 10)
        .unwrap()
        .unwrap();
    let journal_store = start.journal_store.clone();
    drop(start.journal);
    let reopen = || {
        kasumi_engine::TargetJournal::open_existing(
            journal_store.clone(),
            kasumi_engine::TargetJournalInstallation {
                source_key_bindings_sha256: None,
                root: f.control.root.clone(),
                node: nodes().into_iter().find(|n| n.node_id == 1).unwrap(),
                audit_placement_bindings: std::collections::BTreeMap::from([(
                    "city".into(),
                    "ab".repeat(32),
                )]),
            },
            TargetJournalLimits {
                max_metadata_bytes: 4 << 20,
            },
            f.physical[&1].admission.clone(),
        )
    };
    let journal = reopen().unwrap();
    journal
        .resolve_initial_membership_history(&control, &phase, &identity, &request, &target.stores)
        .unwrap()
        .require_owner(&target.owner)
        .unwrap();
    drop(journal);
    let mut original_attempt = [0; 36];
    let original_attempt = start
        .identity
        .attempt_id
        .hyphenated()
        .encode_lower(&mut original_attempt);
    let mut replacement_attempt = [0; 36];
    let replacement_attempt = Uuid::new_v4()
        .hyphenated()
        .encode_lower(&mut replacement_attempt);
    let substituted = AdmittedFixturePut::replace(
        &journal_store,
        "target.journal",
        association_key.as_bytes(),
        bytes.as_bytes(),
        original_attempt,
        replacement_attempt,
    )
    .unwrap();
    assert_ne!(substituted.value(), bytes.as_bytes());
    journal_store.write_batch(substituted.operations()).unwrap();
    assert!(
        reopen().is_err(),
        "foreign Start cannot survive association reopen"
    );
    let restored_association = AdmittedFixturePut::copy(
        &journal_store,
        "target.journal",
        association_key.as_bytes(),
        bytes.as_bytes(),
    )
    .unwrap();
    journal_store
        .write_batch(restored_association.operations())
        .unwrap();
    let torn = AdmittedFixturePut::replace(
        &journal_store,
        "target.journal",
        b"metadata",
        metadata.as_bytes(),
        "\"dispatch_initializes\":1",
        "\"dispatch_initializes\":0",
    )
    .unwrap();
    assert_ne!(torn.value(), metadata.as_bytes());
    journal_store.write_batch(torn.operations()).unwrap();
    assert!(
        reopen().is_err(),
        "Initialize association count must match retained records"
    );
    let restored_metadata = AdmittedFixturePut::copy(
        &journal_store,
        "target.journal",
        b"metadata",
        metadata.as_bytes(),
    )
    .unwrap();
    journal_store
        .write_batch(restored_metadata.operations())
        .unwrap();
    let journal = reopen().unwrap();
    let custody = target.stores.custody().store();
    let owned = custody
        .get_bounded("target.lifecycle", b"initialize", 256 << 10)
        .unwrap()
        .unwrap();
    // Serialize through the exact existing order by changing only the final
    // enum value in canonical bytes, retaining a valid current-format row.
    let split = owned
        .windows(b"\"initialize_ownership\":".len())
        .position(|part| part == b"\"initialize_ownership\":")
        .unwrap();
    let prepared = AdmittedFixturePut::with_suffix(
        custody,
        "target.lifecycle",
        b"initialize",
        &owned[..split],
        b"\"initialize_ownership\":\"Prepared\"}",
    )
    .unwrap();
    custody.write_batch(prepared.operations()).unwrap();
    assert!(
        journal
            .resolve_initial_membership_history(
                &control,
                &phase,
                &identity,
                &request,
                &target.stores
            )
            .is_err(),
        "journal association and membership cannot replace custody Initialize owner"
    );
    let restored_ownership =
        AdmittedFixturePut::copy(custody, "target.lifecycle", b"initialize", owned.as_bytes())
            .unwrap();
    custody
        .write_batch(restored_ownership.operations())
        .unwrap();
    journal
        .resolve_initial_membership_history(&control, &phase, &identity, &request, &target.stores)
        .unwrap()
        .require_owner(&target.owner)
        .unwrap();
    target.initial_start = Some(InitialStartFixture {
        journal,
        journal_store: start.journal_store,
        phase: start.phase,
        request: start.request,
        identity: start.identity,
    });
    drop(journal_store);
    f.close_targets(targets, &router).await;
    f.close().await;
}
#[tokio::test]
async fn three_actual_materializations_initialize_and_commit_completion_with_restart_proof() {
    let mut f = MaterialFixture::new().await;
    // Capture one bounded setup lifetime for all three encrypted opens and the
    // positive completion/replay checks; explicit expiry fixtures stay shorter.
    f.target_start_timeout_ms = 300_000;
    let input = f.materialize_all().await;
    let initialize = f.commit_phase(LifecyclePhase::Initialize, &input).await;
    let router = Arc::new(InProcessRouter::default());
    let targets = f.open_targets(&initialize, &input, &router).await;
    targets[0]
        .initialize(&initialize, &f.signers[&targets[0].id], &f)
        .await
        .unwrap();
    current_target(&targets).await;
    // Initialization cannot dispatch an ordinary Data command or Complete phase.
    assert!(
        targets[0]
            .owner
            .database()
            .complete_target(&targets[0].operation, initial_complete(&input))
            .await
            .is_err()
    );
    for t in &targets {
        t.owner
            .database()
            .raft_group()
            .linearizable_barrier()
            .await
            .ok();
    }
    f.close_targets(targets, &router).await;
    let complete = f.commit_phase(LifecyclePhase::Complete, &input).await;
    let targets = f.open_targets(&complete, &input, &router).await;
    let index = current_target(&targets).await;
    let selected = &targets[index];
    // Selection is only an observation of leadership. Recover this same phase
    // and operation if leadership changes before its completion is acknowledged.
    let proof = exact_target_completion(&targets, selected, &initial_complete(&input)).await;
    let signed = f.signers[&selected.id]
        .sign_completed(&proof, &selected.operation)
        .await
        .unwrap();
    kasumi_serving::verify_target_completion(&input.materialized[&1].fact.origin, &signed).unwrap();
    let first = signed.observation.fact.clone();
    assert_eq!(
        first.origin.materialization.request.checkpoint,
        f.target.checkpoint
    );
    assert!(first.revision > f.target.checkpoint.revision);
    let again = exact_target_completion(&targets, selected, &initial_complete(&input)).await;
    assert_eq!(again.observation().fact, first);
    drop(again);
    drop(proof);
    f.close_targets(targets, &router).await;
    let targets = f.open_targets(&complete, &input, &router).await;
    let index = current_target(&targets).await;
    let selected = &targets[index];
    let recovered = selected
        .owner
        .database()
        .observe_target_completion(&selected.operation)
        .await
        .unwrap();
    assert_eq!(recovered.observation().fact, first);
    // The completed image survives restart with the source's data at its
    // original version and without a pending-restore marker.
    let generation = selected.owner.database().engine().generation().unwrap();
    assert!(generation.state.pending_restore.is_none());
    let restored =
        kasumi_engine::test_utils::fixture_document(&generation, "history", "immutable").unwrap();
    assert_eq!(restored.body, serde_json::json!({"source":"unchanged"}));
    assert!(restored.version <= f.target.checkpoint.revision);
    drop(restored);
    drop(generation);
    let resigned = f.signers[&selected.id]
        .sign_completed(&recovered, &selected.operation)
        .await
        .unwrap();
    kasumi_serving::verify_target_completion(&input.materialized[&1].fact.origin, &resigned)
        .unwrap();
    let mut substituted = resigned;
    substituted.observation.fact.bootstrap_sha256 = "ab".repeat(32);
    assert!(
        kasumi_serving::verify_target_completion(&input.materialized[&1].fact.origin, &substituted)
            .is_err()
    );
    drop(recovered);
    f.close_targets(targets, &router).await;
    f.close().await;
}

#[path = "target_serving_tests.rs"]
mod serving_tests;

#[tokio::test]
async fn exact_actual_completion_is_required_for_issuer_and_target_activation() {
    let f = MaterialFixture::with_replay_observation(true).await;
    Box::pin(exercise_target_activation(f, false)).await;
}

/// Every replicated start of a restored target, first membership, completion,
/// activation and ordinary serving, reads an image its scratch disk cannot copy.
#[tokio::test]
async fn restored_target_starts_when_its_image_does_not_fit_in_scratch() {
    let f = MaterialFixture::with_source(true, true).await;
    Box::pin(exercise_target_activation(f, false)).await;
}

#[tokio::test]
async fn activated_target_keeps_operational_suspension_and_membership_across_restart() {
    let f = MaterialFixture::with_replay_observation(true).await;
    Box::pin(exercise_target_activation(f, true)).await;
}

async fn exercise_target_activation(mut f: MaterialFixture, maintenance: bool) {
    // This positive integration case opens three encrypted replicas sequentially
    // before activation and restart proof. Bound the original setup operations
    // for that work with the API maximum, so a loaded host's re-elections stay
    // inside one operation; explicit expiry tests retain the shorter default.
    f.target_start_timeout_ms = 600_000;
    let input = f.materialize_all().await;
    let initialize = f.commit_phase(LifecyclePhase::Initialize, &input).await;
    let router = Arc::new(InProcessRouter::default());
    let targets = f.open_targets(&initialize, &input, &router).await;
    targets[0]
        .initialize(&initialize, &f.signers[&targets[0].id], &f)
        .await
        .unwrap();
    current_target(&targets).await;
    f.close_targets(targets, &router).await;
    let complete = f.commit_phase(LifecyclePhase::Complete, &input).await;
    let targets = f.open_targets(&complete, &input, &router).await;
    let index = current_target(&targets).await;
    // Leadership may change after selection. Resolve the same original phase
    // through the existing helper before using its proof for activation.
    let proof = exact_target_completion(&targets, &targets[index], &initial_complete(&input)).await;
    let signed = f.signers[&targets[index].id]
        .sign_completed(&proof, &targets[index].operation)
        .await
        .unwrap();
    drop(proof);
    f.close_targets(targets, &router).await;
    let fence = super::activation_gate_tests::exact_administrative(
        &f.issuer,
        f.issuer.command(AuthorityAction::Fence {
            incarnation: Uuid::parse_str(&f.target.checkpoint.source_incarnation).unwrap(),
            authority_epoch: 1,
        }),
    )
    .await;
    let activation_input = ActivateTargetInput {
        completion_sha256: signed.observation.fact.digest().unwrap(),
        fence_id: fence.command.command_id,
        fence_digest: fence.digest().unwrap(),
        target: f.target.clone(),
    };
    let mut intent = f.intent.clone();
    intent.observation.intent.request.command_id = Uuid::new_v4();
    intent.observation.intent.request.phase = LifecyclePhase::Activate;
    intent.observation.intent.request.phase_input_sha256 = activation_input.digest().unwrap();
    intent.observation.intent.request_sha256 = digest(&intent.observation.intent.request).unwrap();
    intent.observation.intent.revision += 3;
    intent.observation.observed_revision = intent.observation.intent.revision;
    f.control.sign_intent(&mut intent);
    accepted_on_current_leader(&f.issuer, request(&intent)).await;
    let request_ref = request(&intent);
    let command = f.issuer.command(AuthorityAction::ActivateCommitted {
        fence_id: fence.command.command_id,
        fence_digest: fence.digest().unwrap(),
        target: f.target.clone(),
        control: CommittedActivation {
            completion: Box::new(kasumi_types::CommittedCompletion::Original(Box::new(
                signed.clone(),
            ))),
            reference: request_ref.reference(),
            intent_sha256: request_ref.digest().unwrap(),
        },
    });
    // Actual source fencing alone cannot skip the full original lease drain.
    let context = f.issuer.context("operator");
    let mut unknown_replies = Vec::new();
    let deadline = tokio::time::Instant::now() + FIXTURE_OBSERVATION_WINDOW;
    loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "missing original fence drain refusal"
        );
        let issuer = f.issuer.leader().await;
        match issuer.execute(context.clone(), command.clone()).await {
            Err(error)
                if error.code == ErrorCode::Unavailable
                    && error.message
                        == "exact fence drain has not completed; retry the same identity" =>
            {
                break;
            }
            Err(error) if error.code == ErrorCode::UnknownOutcome => {
                if let Some(original) = f.issuer.original_unknown_reply(&issuer).await {
                    unknown_replies.push(original);
                }
            }
            Err(error) if error.code == ErrorCode::Unavailable => {}
            Err(error) => panic!("unexpected pre-drain rejection: {error:?}"),
            Ok(_) => panic!("activation accepted before the original fence drained"),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    f.issuer.clock.0.store(1000, Ordering::SeqCst);
    let mut invalid = command.clone();
    invalid.command_id = Uuid::new_v4();
    if let AuthorityAction::ActivateCommitted { control, .. } = &mut invalid.action {
        let kasumi_types::CommittedCompletion::Original(signed) = control.completion.as_mut()
        else {
            unreachable!()
        };
        signed.signature = "00".repeat(64);
    }
    let denied = super::activation_gate_tests::exact_administrative(&f.issuer, invalid).await;
    assert!(matches!(denied.outcome, AuthorityOutcome::Rejected { .. }));
    let accepted =
        super::activation_gate_tests::exact_administrative(&f.issuer, command.clone()).await;
    assert!(matches!(
        accepted.outcome,
        AuthorityOutcome::Activated { .. }
    ));
    f.issuer
        .record_resolved_replies(unknown_replies, &accepted.command_digest);
    let current = f.issuer.leader().await;
    let accepted_signed = current
        .receipt(f.issuer.context("operator"), "city", command.command_id)
        .await
        .unwrap()
        .0
        .unwrap();
    let trust = f.issuer.trust.clone();
    trust.verify_activation(accepted_signed.clone()).unwrap();
    let targets = f.open_targets(&intent, &input, &router).await;
    let index = current_target(&targets).await;
    let selected = &targets[index];
    assert!(selected.owner.database().check_serving().is_err());
    let phase_control = selected.operation.invocation().context().clone();
    assert!(
        selected
            .owner
            .database()
            .administer(phase_control, Operation::Suspend(false))
            .await
            .is_err()
    );
    // Independent journal reserves activation and permanent stop headroom
    // before the actual local effect. It uses neither source nor target key.
    let journal_path = f.physical[&selected.id].path("activation-journal.kv");
    let journal_installation = kasumi_engine::TargetJournalInstallation {
        source_key_bindings_sha256: None,
        root: f.control.root.clone(),
        node: nodes()
            .into_iter()
            .find(|n| n.node_id == selected.id)
            .unwrap(),
        audit_placement_bindings: std::collections::BTreeMap::from([(
            "city".into(),
            "ab".repeat(32),
        )]),
    };
    let projected_node_id = selected.id;
    let journal_tenant = format!(
        "kasumi.target.{}.{}",
        f.control.root.control_incarnation, selected.id
    );
    let journal_provider = Arc::new(LocalKeyProvider::new([239; 32]));
    let journal_access =
        StorageAccess::target_journal(&journal_installation.root, &journal_installation.node)
            .unwrap();
    let journal_file_id = kasumi_store::node_store_ids::target_journal(
        journal_installation.root.control_incarnation,
        &journal_installation.node.verifier,
    )
    .unwrap();
    let journal_node = f.physical[&projected_node_id]
        .create_new(&journal_path, journal_file_id)
        .unwrap();
    let journal_store = TenantStore::initialize_catalog(
        journal_node.clone(),
        journal_tenant.clone(),
        journal_provider.clone(),
        journal_access.clone(),
    )
    .await
    .unwrap();
    let journal_limits = TargetJournalLimits {
        max_metadata_bytes: 4 << 20,
    };
    let journal = kasumi_engine::TargetJournal::create_new(
        journal_store.clone(),
        journal_installation.clone(),
        journal_limits.clone(),
        f.physical[&projected_node_id].admission.clone(),
    )
    .unwrap();
    assert!(
        journal
            .serving_projection("city", f.target.incarnation)
            .unwrap()
            .is_none()
    );
    journal
        .prepare_observed(
            &selected.operation,
            &activation_input.digest().unwrap(),
            &f.writer(&journal),
        )
        .unwrap();
    if maintenance {
        // Exercise real loss of leadership after the journal binds the
        // original phase. Activation must return to this same physical owner.
        let challenger = &targets[(index + 1) % targets.len()];
        assert_ne!(challenger.id, selected.id);
        elect_original_target(&targets, challenger).await;
    }
    let completed = exact_target_activation(&targets, selected, &accepted_signed).await;
    assert_eq!(
        completed.fact().issuer_receipt_sha256,
        accepted.digest().unwrap()
    );
    let fact = completed.fact().clone();
    let actual_signed_activation = f.signers[&selected.id]
        .sign_activated(&completed, &selected.operation)
        .await
        .unwrap();
    for follower in targets.iter().filter(|target| target.id != selected.id) {
        let mut forged = actual_signed_activation.clone();
        forged.observation.activation.position.command_sha256 = "ff".repeat(32);
        assert!(
            follower
                .owner
                .database()
                .confirm_target_activation(&follower.operation, forged)
                .await
                .is_err()
        );
        let local = tokio::time::timeout(FIXTURE_OBSERVATION_WINDOW, async {
            loop {
                match follower
                    .owner
                    .database()
                    .confirm_target_activation(
                        &follower.operation,
                        actual_signed_activation.clone(),
                    )
                    .await
                {
                    Ok(proof) => break proof,
                    Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
                }
            }
        })
        .await
        .unwrap();
        let signed_local = f.signers[&follower.id]
            .sign_activated(&local, &follower.operation)
            .await
            .unwrap();
        assert_eq!(signed_local.observation.activation, fact);
        assert_eq!(signed_local.observation.observer_node_id, follower.id);
        verify_target_activation(&input.materialized[&1].fact.origin, &signed_local).unwrap();
        if maintenance {
            serving_tests::record_follower_projection(
                &f,
                follower,
                &local,
                &activation_input.digest().unwrap(),
            )
            .await;
        }
        assert!(follower.owner.database().check_serving().is_err());
    }
    // The original leader proof was released before confirming every voter.
    // Bind this voter's local projection to that same signed, persisted fact.
    let local_completed = selected
        .owner
        .database()
        .confirm_target_activation(&selected.operation, actual_signed_activation.clone())
        .await
        .unwrap();
    assert_eq!(local_completed.fact(), completed.fact());
    assert_eq!(local_completed.observation().observer_node_id, selected.id);
    let projected = journal
        .record_activation(
            &selected.operation,
            &local_completed,
            &f.signers[&selected.id],
        )
        .await
        .unwrap();
    let exact_execution = projected.execution().unwrap();
    assert_eq!(exact_execution.activation.as_ref(), Some(completed.fact()));
    let serving_gate = selected
        .stores
        .application()
        .storage_access()
        .serving_gate()
        .unwrap()
        .clone();
    projected.check(&serving_gate).unwrap();
    let replayed = journal
        .record_activation(
            &selected.operation,
            &local_completed,
            &f.signers[&selected.id],
        )
        .await
        .unwrap();
    assert_eq!(replayed.execution().unwrap(), exact_execution);
    drop(replayed);
    drop(projected);
    drop(journal);
    journal_store.shutdown().await.unwrap();
    journal_node.shutdown().await.unwrap();
    drop(journal_store);
    drop(journal_node);
    // Reopen only the separately encrypted journal, independently of all app
    // providers. Exact signatures survive restart; substituted facts fail closed.
    let journal_node = f.physical[&projected_node_id]
        .open_existing(&journal_path, journal_file_id)
        .unwrap();
    let journal_store = TenantStore::open_existing(
        journal_node.clone(),
        journal_tenant.clone(),
        journal_provider.clone(),
        journal_access.clone(),
    )
    .await
    .unwrap();
    let journal = kasumi_engine::TargetJournal::open_existing(
        journal_store.clone(),
        journal_installation.clone(),
        journal_limits.clone(),
        f.physical[&projected_node_id].admission.clone(),
    )
    .unwrap();
    let projection = journal
        .serving_projection("city", f.target.incarnation)
        .unwrap()
        .unwrap();
    projection.check(&serving_gate).unwrap();
    assert_eq!(projection.execution().unwrap(), exact_execution);
    let projection_key = format!("activation/city/{}", f.target.incarnation).into_bytes();
    let exact_bytes = journal_store
        .get("target.journal", &projection_key)
        .unwrap()
        .unwrap();
    let mut substituted: serde_json::Value = serde_json::from_slice(&exact_bytes).unwrap();
    substituted["observation"]["Activated"]["observation"]["activation"]["issuer_receipt_sha256"] =
        serde_json::Value::String("00".repeat(32));
    journal_store
        .write_batch(&[kasumi_store::WriteOp::put(
            "target.journal",
            projection_key.clone(),
            serde_json::to_vec(&substituted).unwrap(),
        )])
        .unwrap();
    assert!(projection.check(&serving_gate).is_err());
    assert!(
        journal
            .serving_projection("city", f.target.incarnation)
            .is_err()
    );
    drop(projection);
    drop(journal);
    assert!(
        kasumi_engine::TargetJournal::open_existing(
            journal_store.clone(),
            journal_installation.clone(),
            journal_limits.clone(),
            f.physical[&projected_node_id].admission.clone()
        )
        .is_err()
    );
    let restored_projection = AdmittedFixturePut::copy(
        &journal_store,
        "target.journal",
        &projection_key,
        exact_bytes.as_bytes(),
    )
    .unwrap();
    journal_store
        .write_batch(restored_projection.operations())
        .unwrap();
    let journal = kasumi_engine::TargetJournal::open_existing(
        journal_store.clone(),
        journal_installation.clone(),
        journal_limits.clone(),
        f.physical[&projected_node_id].admission.clone(),
    )
    .unwrap();
    let projection = journal
        .serving_projection("city", f.target.incarnation)
        .unwrap()
        .unwrap();
    projection.check(&serving_gate).unwrap();
    drop(projection);
    drop(journal);
    journal_store.shutdown().await.unwrap();
    journal_node.shutdown().await.unwrap();
    drop(journal_store);
    // A lifecycle-gated handle never turns into an ordinary data route.
    assert!(selected.owner.database().check_serving().is_err());
    drop(local_completed);
    drop(completed);
    f.close_targets(targets, &router).await;
    let targets = f.open_targets(&intent, &input, &router).await;
    let index = current_target(&targets).await;
    let recovered = targets[index]
        .owner
        .database()
        .observe_target_activation(&targets[index].operation)
        .await
        .unwrap();
    assert_eq!(recovered.fact(), &fact);
    drop(recovered);
    f.close_targets(targets, &router).await;
    // Ordinary startup uses independent journals and fresh Serving leases.
    // The extended case also reopens after ordinary maintenance; no old phase
    // grant becomes data authority and no original activation fact changes.
    serving_tests::exercise_serving(&f, &router, projected_node_id, &fact, maintenance).await;
    drop(current);
    // A later signed receipt resolves the permanent command. Its original
    // abandoned request can still report its own uncertainty at shutdown.
    for service in &f.issuer.services {
        if let Err(failure) = service.shutdown().await {
            let resolved = f
                .issuer
                .replayed_unknown_replies
                .as_ref()
                .unwrap()
                .lock()
                .unwrap();
            assert_eq!(
                failure.completion(),
                kasumi_types::drain::DrainCompletion::Complete,
                "{failure:?}"
            );
            assert!(!failure.issues().is_empty());
            for issue in failure.issues() {
                let (digest, _) = resolved
                    .iter()
                    .find(|(_, original)| {
                        kasumi_types::drain::DrainIssueRef::ptr_eq(original, issue)
                    })
                    .unwrap_or_else(|| panic!("unexpected issuer drain {failure:?}"));
                eprintln!("original issuer drain {issue} after resolving {digest}");
            }
        }
        assert_eq!(service.request_jobs.registered(), 0);
        assert_eq!(
            service.requests.available_permits(),
            AUTHORITY_REQUEST_SLOTS
        );
    }
    f.issuer.close_storage().await;
}
#[tokio::test]
async fn dropping_target_on_non_runtime_thread_retains_shutdown_work_until_real_drain() {
    let f = MaterialFixture::new().await;
    let input = f.materialize_all().await;
    let initialize = f.commit_phase(LifecyclePhase::Initialize, &input).await;
    let router = Arc::new(InProcessRouter::default());
    let mut targets = f.open_targets(&initialize, &input, &router).await;
    let t = targets.remove(0);
    let handle = t.owner.database().raft_group().clone();
    router.unregister(&format!("city/{}", f.target.incarnation), t.id);
    std::thread::spawn(move || drop(t.owner)).join().unwrap();
    drop(t.operation);
    tokio::time::timeout(Duration::from_secs(10), t.scope.drain())
        .await
        .unwrap();
    assert!(handle.check_access().is_err());
    assert!(t.stores.application().check_access().is_err());
    drop(handle);
    drop(t.stores);
    t.audit.shutdown().await.unwrap();
    f.close_targets(targets, &router).await;
    f.close().await;
}

#[tokio::test]
async fn expired_completion_with_missing_journal_recovers_only_exact_inspection_facts() {
    let f = MaterialFixture::new().await;
    let input = f.materialize_all().await;
    let initialize = f.commit_phase(LifecyclePhase::Initialize, &input).await;
    let router = Arc::new(InProcessRouter::default());
    let targets = f.open_targets(&initialize, &input, &router).await;
    targets[0]
        .initialize(&initialize, &f.signers[&targets[0].id], &f)
        .await
        .unwrap();
    current_target(&targets).await;
    f.close_targets(targets, &router).await;
    let complete = f
        .commit_phase_input(
            LifecyclePhase::Complete,
            initial_complete(&input).digest().unwrap(),
            1_000_500,
        )
        .await;
    let targets = f.open_targets(&complete, &input, &router).await;
    let index = current_target(&targets).await;
    // Leadership can change after selection. Recover this original permanent
    // completion phase without replacing its operation or extending its lifetime.
    let proof = exact_target_completion(&targets, &targets[index], &initial_complete(&input)).await;
    let original = proof.observation().fact.clone();
    // Do not sign or publish any completion acknowledgement. Only actual target
    // consensus state survives; no independent journal supplies success.
    drop(proof);
    f.close_targets(targets, &router).await;
    f.issuer.clock.0.store(600, Ordering::SeqCst);
    let issuer = f.issuer.leader().await;
    let node_identity = nodes().first().unwrap().clone();
    let trust = f.issuer.trust.clone();
    let old = ControlTrust::install(f.control.root.clone())
        .unwrap()
        .verify_intent(&complete)
        .unwrap();
    let old_boot =
        LifecycleBoot::with_clock(trust.clone(), node_identity.clone(), f.issuer.clock.clone())
            .unwrap();
    let old_attempt = old_boot.begin(&old).unwrap();
    assert!(
        issuer
            .acquire_lifecycle(
                AuthenticatedNode::from_verified_transport(
                    f.issuer.context(&node_identity.principal),
                    node_identity.certificate_sha256.clone()
                )
                .unwrap(),
                old_attempt.request().clone()
            )
            .await
            .is_err()
    );
    let inspection_input = TargetInspectionInput {
        quorum: input.clone(),
        original_phase: complete.observation.intent.clone(),
        predecessor: None,
    };
    let inspection = f
        .commit_phase_input(
            LifecyclePhase::InspectTarget,
            inspection_input.digest().unwrap(),
            1_500_000,
        )
        .await;
    let targets = f
        .open_targets_input(
            &inspection,
            TargetReplicaInput::Inspection(Box::new(inspection_input.clone())),
            &router,
        )
        .await;
    let index = current_target(&targets).await;
    let selected = &targets[index];
    let db = selected.owner.database();
    assert!(
        selected
            .initialize(&inspection, &f.signers[&selected.id], &f)
            .await
            .is_err()
    );
    assert!(
        db.complete_target(&selected.operation, initial_complete(&input))
            .await
            .is_err()
    );
    assert!(
        db.observe_target_completion(&selected.operation)
            .await
            .is_err()
    );
    assert!(
        db.observe_target_activation(&selected.operation)
            .await
            .is_err()
    );
    assert!(
        db.administer(
            selected.operation.invocation().context().clone(),
            Operation::Suspend(false)
        )
        .await
        .is_err()
    );
    let mut wrong = inspection_input.clone();
    wrong.original_phase.request.command_id = Uuid::new_v4();
    assert!(db.inspect_target(&selected.operation, wrong).await.is_err());
    let mut wrong = inspection_input.clone();
    wrong.quorum.origin_sha256 = "aa".repeat(32);
    assert!(db.inspect_target(&selected.operation, wrong).await.is_err());
    let (observed, signed) = exact_target_inspection(
        &targets,
        selected,
        &f.signers[&selected.id],
        &inspection_input,
    )
    .await;
    assert_eq!(observed.observation().completion, original);
    assert_eq!(
        observed.observation().completion.completion_intent,
        complete.observation.intent
    );
    verify_target_inspection(&inspection_input, &signed).unwrap();
    let mut substitution = signed.clone();
    substitution.observation.completion.admitted_at_ms += 1;
    assert!(verify_target_inspection(&inspection_input, &substitution).is_err());
    // Actual issuer stop prevents fresh acquisition; already captured gates
    // are bounded by the full original lease drain, never immediately renewed.
    let stop = f.control.stop(&inspection);
    accepted_on_current_leader(
        &f.issuer,
        LifecycleAuthorityRequest::StopEpoch(Box::new(stop)),
    )
    .await;
    f.issuer.clock.0.store(1600, Ordering::SeqCst);
    assert!(observed.release(&selected.operation).await.is_err());
    assert!(
        f.signers[&selected.id]
            .sign_inspection(&observed, &selected.operation)
            .await
            .is_err()
    );
    drop(observed);
    f.close_targets(targets, &router).await;
    drop(issuer);
    f.close().await;
}

impl MaterialFixture {
    /// Actual issuer phase without constructing any application provider/store.
    async fn journal_scope(&self, intent: &SignedControlIntent) -> Arc<TargetOperationScope> {
        self.journal_scope_at(intent, 1).await
    }
    async fn journal_scope_at(
        &self,
        intent: &SignedControlIntent,
        id: u64,
    ) -> Arc<TargetOperationScope> {
        let issuer = self.issuer.leader().await;
        let trust = self.issuer.trust_for(id);
        let identity = nodes().into_iter().find(|node| node.node_id == id).unwrap();
        let verified = ControlTrust::install(self.control.root.clone())
            .unwrap()
            .verify_intent(intent)
            .unwrap();
        let boot =
            LifecycleBoot::with_clock(trust, identity.clone(), self.issuer.clock.clone()).unwrap();
        let attempt = boot.begin(&verified).unwrap();
        let grant = issuer
            .acquire_lifecycle(
                AuthenticatedNode::from_verified_transport(
                    self.issuer.context(&identity.principal),
                    identity.certificate_sha256,
                )
                .unwrap(),
                attempt.request().clone(),
            )
            .await
            .unwrap()
            .0;
        let gate = LifecycleGate::with_test_clock(
            super::activation_gate_tests::original_control(
                &self.issuer,
                &self.control,
                intent.observation.intent.original_credential_expires_at_ms,
            ),
            attempt.verify(grant).unwrap(),
            self.issuer.epoch.clone(),
        )
        .unwrap();
        TargetOperationScope::new(TargetLifecycleInvocation::from_verified(gate).unwrap()).unwrap()
    }
}
#[tokio::test]
async fn independent_target_journal_reserves_stop_after_normal_quota_and_recovers_encrypted() {
    use kasumi_engine::{TargetJournal, TargetJournalInstallation};
    let f = MaterialFixture::new().await;
    let installation = TargetJournalInstallation {
        source_key_bindings_sha256: None,
        root: f.control.root.clone(),
        node: nodes().first().unwrap().clone(),
        audit_placement_bindings: std::collections::BTreeMap::from([(
            "city".into(),
            "ab".repeat(32),
        )]),
    };
    let path = f.physical[&1].path("independent-target-journal.kv");
    let file_id = kasumi_store::node_store_ids::target_journal(
        installation.root.control_incarnation,
        &installation.node.verifier,
    )
    .unwrap();
    let node = f.physical[&1].create_new(&path, file_id).unwrap();
    let tenant = format!("kasumi.target.{}.1", f.control.root.control_incarnation);
    let provider = Arc::new(LocalKeyProvider::new([238; 32]));
    let access = StorageAccess::target_journal(&installation.root, &installation.node).unwrap();
    assert!(
        TenantStore::initialize_catalog(
            node.clone(),
            "city".into(),
            provider.clone(),
            access.clone()
        )
        .await
        .is_err()
    );
    let store = TenantStore::initialize_catalog(
        node.clone(),
        tenant.clone(),
        provider.clone(),
        access.clone(),
    )
    .await
    .unwrap();
    let mut limits = TargetJournalLimits {
        max_metadata_bytes: 4 << 20,
    };
    let journal = TargetJournal::create_new(
        store.clone(),
        installation.clone(),
        limits.clone(),
        f.physical[&1].admission.clone(),
    )
    .unwrap();
    let again = TargetJournal::open_existing(
        store.clone(),
        installation.clone(),
        limits.clone(),
        f.physical[&1].admission.clone(),
    )
    .unwrap();
    assert!(Arc::ptr_eq(&journal, &again));
    drop(again);
    let scope = f.journal_scope(&f.intent).await;
    let op = scope.begin_operation(60_000).unwrap();
    let mut jobs = vec![];
    for _ in 0..16 {
        let j = journal.clone();
        let op = op.clone();
        let hash = f.input.digest().unwrap();
        let writer = f.writer(&j);
        jobs.push(tokio::spawn(async move {
            j.prepare_observed(&op, &hash, &writer).unwrap()
        }));
    }
    for job in jobs {
        assert_eq!(job.await.unwrap().intent(), &f.intent.observation.intent);
    }
    // Crash after durable creation intent, before the file exists. Losing the
    // first permit must never turn its original replay into a new creator.
    let file_path = f.physical[&1].path("file-intent-target.kv");
    let creation = journal.reserve_materialization_file(&op).unwrap();
    drop(creation);
    assert!(
        journal
            .reserve_materialization_file(&op)
            .unwrap()
            .open(&file_path, f.physical[&1].scratch.clone())
            .is_err()
    );
    assert!(!file_path.exists());
    // A replacement node, even a canonical Kasumi file, cannot be adopted when
    // its installed UUID differs. The rejected replay must leave its bytes alone.
    let unrelated = f.physical[&1]
        .create_new(&file_path, Uuid::new_v4())
        .unwrap();
    unrelated.shutdown().await.unwrap();
    drop(unrelated);
    let unrelated_image = kasumi_store::test_utils::capture_native_group_image(
        &file_path,
        node.persistent_disk().memory().clone(),
    )
    .unwrap();
    assert!(
        journal
            .reserve_materialization_file(&op)
            .unwrap()
            .open(&file_path, f.physical[&1].scratch.clone())
            .is_err()
    );
    assert_eq!(
        kasumi_store::test_utils::capture_native_group_image(
            &file_path,
            node.persistent_disk().memory().clone(),
        )
        .unwrap(),
        unrelated_image
    );
    assert_eq!(
        journal
            .materialization_file_id("city", f.target.incarnation)
            .unwrap(),
        kasumi_store::node_store_ids::target_generation(
            f.control.root.control_incarnation,
            "city",
            f.target.incarnation,
            &installation.node.verifier
        )
        .unwrap()
    );
    let metadata: serde_json::Value =
        serde_json::from_slice(&store.get("target.journal", b"metadata").unwrap().unwrap())
            .unwrap();
    assert_eq!(metadata["intents"], 1);
    assert_eq!(metadata["generations"], 1);
    // Exhaust the actual charged byte budget, including the already reserved
    // completion/stop/activation records. No lifetime record count is involved.
    limits.max_metadata_bytes = metadata["charged_bytes"].as_u64().unwrap();
    drop(journal);
    let journal = TargetJournal::open_existing(
        store.clone(),
        installation.clone(),
        limits.clone(),
        f.physical[&1].admission.clone(),
    )
    .unwrap();
    let extra = f
        .commit_phase_input(
            LifecyclePhase::Materialize,
            f.input.digest().unwrap(),
            1_500_000,
        )
        .await;
    let extra_scope = f.journal_scope(&extra).await;
    let extra_op = extra_scope.begin_operation(60_000).unwrap();
    assert!(
        journal
            .prepare(&extra_op, &f.input.digest().unwrap())
            .is_err()
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &store.get("target.journal", b"metadata").unwrap().unwrap()
        )
        .unwrap(),
        metadata
    );
    // Operational expansion after owner drain preserves the installation and
    // accepts the exact previously rejected phase under its original deadline.
    drop(journal);
    limits.max_metadata_bytes = limits.max_metadata_bytes.checked_mul(2).unwrap();
    let journal = TargetJournal::open_existing(
        store.clone(),
        installation.clone(),
        limits.clone(),
        f.physical[&1].admission.clone(),
    )
    .unwrap();
    let retained = journal
        .prepare(&extra_op, &f.input.digest().unwrap())
        .unwrap();
    assert_eq!(retained.intent(), &extra.observation.intent);
    let metadata: serde_json::Value =
        serde_json::from_slice(&store.get("target.journal", b"metadata").unwrap().unwrap())
            .unwrap();
    assert_eq!(metadata["intents"], 2);
    assert_eq!(metadata["generations"], 1);
    limits.max_metadata_bytes = metadata["charged_bytes"].as_u64().unwrap();
    drop(journal);
    let journal = TargetJournal::open_existing(
        store.clone(),
        installation.clone(),
        limits.clone(),
        f.physical[&1].admission.clone(),
    )
    .unwrap();
    journal
        .prepare(&extra_op, &f.input.digest().unwrap())
        .unwrap();
    drop(extra_op);
    extra_scope.close();
    extra_scope.drain().await;
    // An independent full issuer stop/drain is required. No local absence or
    // expired preparation can stand in for this authenticated terminal proof.
    let stopped = super::activation_gate_tests::exact_administrative(
        &f.issuer,
        f.issuer.command(AuthorityAction::StopTarget {
            source_incarnation: Uuid::parse_str(&f.target.checkpoint.source_incarnation).unwrap(),
            source_epoch: 1,
            target: f.target.clone(),
        }),
    )
    .await;
    let reference = TargetStopReference {
        tenant: "city".into(),
        command_id: stopped.command.command_id,
        receipt_digest: stopped.digest().unwrap(),
    };
    let issuer = f.issuer.leader().await;
    assert!(
        issuer
            .verify_target_stop(f.issuer.context("operator"), reference.clone())
            .await
            .is_err()
    );
    f.issuer.clock.0.store(1000, Ordering::SeqCst);
    let signed = issuer
        .verify_target_stop(f.issuer.context("operator"), reference.clone())
        .await
        .unwrap()
        .0;
    let trust = f.issuer.trust.clone();
    let proof = trust.verify_target_stop(signed, &reference).unwrap();
    let stop_intent = f
        .commit_phase_input(
            LifecyclePhase::StopLocal,
            digest(&("kasumi.stop-local-target-input.v1", &reference)).unwrap(),
            1_500_000,
        )
        .await;
    let stop_scope = f.journal_scope(&stop_intent).await;
    let stop_op = stop_scope.begin_operation(60_000).unwrap();
    let second_scope = f.journal_scope_at(&stop_intent, 2).await;
    let second_op = second_scope.begin_operation(60_000).unwrap();
    let (fresh, other_store, other_node) =
        serving_tests::journal(&f, 2, &f.physical[&2].path("first-stop-journal.kv"), true).await;
    assert!(
        matches!(fresh.stop(&second_op,&proof),Err(error) if error.is::<kasumi_engine::MissingTargetWriter>())
    );
    fresh
        .stop_observed(&second_op, &proof, &f.writer(&fresh))
        .unwrap();
    fresh.stop(&second_op, &proof).unwrap();
    drop(second_op);
    second_scope.close();
    second_scope.drain().await;
    fresh.shutdown().await.unwrap();
    other_store.shutdown().await.unwrap();
    other_node.shutdown().await.unwrap();
    journal.stop(&stop_op, &proof).unwrap();
    use kasumi_engine::TargetOwnerDrain::*;
    assert!(
        journal
            .record_owner_drain(&op, &proof, ClosingGates)
            .is_err()
    );
    let stop_key = format!("stop/city/{}", f.target.incarnation);
    for stage in [
        ClosingGates,
        GatesClosed,
        DrainingWorkers,
        WorkersDrained,
        DrainingStorage,
        StorageDrained,
    ] {
        journal.record_owner_drain(&stop_op, &proof, stage).unwrap();
        journal
            .record_owner_drain(&stop_op, &proof, ClosingGates)
            .unwrap();
        journal.stop(&stop_op, &proof).unwrap();
        let row: serde_json::Value = serde_json::from_slice(
            &store
                .get("target.journal", stop_key.as_bytes())
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(row["owner_drain"], serde_json::to_value(stage).unwrap());
    }
    assert!(journal.prepare(&op, &f.input.digest().unwrap()).is_err());
    assert!(journal.reserve_materialization_file(&op).is_err());
    let metadata_after: serde_json::Value =
        serde_json::from_slice(&store.get("target.journal", b"metadata").unwrap().unwrap())
            .unwrap();
    assert_eq!(metadata_after, metadata); // reserved stop uses no new capacity
    let terminal = store
        .get("target.journal", stop_key.as_bytes())
        .unwrap()
        .unwrap();
    drop(op);
    scope.close();
    scope.drain().await;
    drop(journal);
    store.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(store);
    drop(node);
    let node = f.physical[&1].open_existing(path, file_id).unwrap();
    let store = TenantStore::open_existing(node.clone(), tenant, provider, access)
        .await
        .unwrap();
    let reopened = TargetJournal::open_existing(
        store.clone(),
        installation.clone(),
        limits.clone(),
        f.physical[&1].admission.clone(),
    )
    .unwrap();
    reopened.stop(&stop_op, &proof).unwrap();
    assert!(
        reopened
            .materialization_file_id("city", f.target.incarnation)
            .is_ok()
    );

    assert_eq!(
        store
            .get("target.journal", stop_key.as_bytes())
            .unwrap()
            .unwrap(),
        terminal
    );
    assert!(!f.physical[&1].path("target-1.kv").exists());
    drop(stop_op);
    stop_scope.close();
    stop_scope.drain().await;
    drop(reopened);
    // Unsupported or missing heads are rejected without a migration, rewrite,
    // or loss of the permanent stop. Large forged counts cannot truncate to u32.
    let mut no_format = metadata.clone();
    no_format.as_object_mut().unwrap().remove("format");
    let mut unsupported = metadata.clone();
    unsupported["format"] = 99.into();
    let mut forged_count = metadata.clone();
    forged_count["intents"] = (u64::from(u32::MAX) + 1).into();
    for head in [no_format, unsupported, forged_count] {
        let bytes = serde_json::to_vec(&head).unwrap();
        store
            .write_batch(&[kasumi_store::WriteOp::put(
                "target.journal",
                b"metadata",
                bytes.clone(),
            )])
            .unwrap();
        assert!(
            TargetJournal::open_existing(
                store.clone(),
                installation.clone(),
                limits.clone(),
                f.physical[&1].admission.clone()
            )
            .is_err()
        );
        assert_eq!(
            store.get("target.journal", b"metadata").unwrap().unwrap(),
            bytes
        );
        assert_eq!(
            store
                .get("target.journal", stop_key.as_bytes())
                .unwrap()
                .unwrap(),
            terminal
        );
    }
    store
        .write_batch(&[kasumi_store::WriteOp::delete("target.journal", b"metadata")])
        .unwrap();
    assert!(
        TargetJournal::open_existing(
            store.clone(),
            installation,
            limits,
            f.physical[&1].admission.clone()
        )
        .is_err()
    );
    assert!(store.get("target.journal", b"metadata").unwrap().is_none());
    assert_eq!(
        store
            .get("target.journal", stop_key.as_bytes())
            .unwrap()
            .unwrap(),
        terminal
    );
    store.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(store);
    drop(issuer);
    f.close().await;
}

#[tokio::test]
async fn followup_request_keeps_both_original_credential_fences_and_cannot_reopen_phase() {
    use kasumi_engine::TargetRequestAdmission;
    let f = MaterialFixture::new().await;
    let scope = f.journal_scope(&f.intent).await;
    let new_context =
        super::activation_gate_tests::original_control(&f.issuer, &f.control, 1_000_005);
    let mut wrong = new_context.clone();
    wrong.principal = "unapproved-actor".into();
    assert!(
        scope
            .begin_followup(TargetRequestAdmission::capture(wrong, 60_000).unwrap())
            .is_err()
    );
    let mut wrong = new_context.clone();
    wrong.scopes.clear();
    assert!(
        scope
            .begin_followup(TargetRequestAdmission::capture(wrong, 60_000).unwrap())
            .is_err()
    );
    let operation = scope
        .begin_followup(TargetRequestAdmission::capture(new_context, 60_000).unwrap())
        .unwrap();
    assert!(operation.check().is_ok());
    f.issuer.clock.0.store(6, Ordering::SeqCst);
    assert!(scope.invocation().check().is_ok());
    assert!(operation.check().is_err());
    let polled = std::sync::atomic::AtomicBool::new(false);
    assert!(
        operation
            .run(async {
                polled.store(true, Ordering::SeqCst);
                Ok::<_, anyhow::Error>(())
            })
            .await
            .is_err()
    );
    assert!(!polled.load(Ordering::SeqCst));
    drop(operation);
    let current = super::activation_gate_tests::original_control(&f.issuer, &f.control, 1_500_000);
    let request = TargetRequestAdmission::capture(current.clone(), 60_000).unwrap();
    assert!(scope.begin_followup(request).is_ok());
    // Nothing observed the phase during this expired interval. A newly live
    // request cannot re-open its old grant or the old response fences.
    f.issuer.clock.0.store(1001, Ordering::SeqCst);
    let late = TargetRequestAdmission::capture(current, 60_000).unwrap();
    assert!(scope.begin_followup(late).is_err());
    f.close().await;
}

#[tokio::test]
async fn target_file_creation_outcome_distinguishes_original_creation_from_strict_replay() {
    use kasumi_engine::{MaterializationNode, TargetJournal, TargetJournalInstallation};
    let f = MaterialFixture::new().await;
    let installation = TargetJournalInstallation {
        source_key_bindings_sha256: None,
        root: f.control.root.clone(),
        node: nodes().first().unwrap().clone(),
        audit_placement_bindings: std::collections::BTreeMap::from([(
            "city".into(),
            "ab".repeat(32),
        )]),
    };
    let journal_path = f.physical[&1].path("creation-outcome-journal.kv");
    let node = f.physical[&1]
        .create_new(
            &journal_path,
            kasumi_store::node_store_ids::target_journal(
                installation.root.control_incarnation,
                &installation.node.verifier,
            )
            .unwrap(),
        )
        .unwrap();
    let store = TenantStore::initialize_catalog(
        node.clone(),
        format!("kasumi.target.{}.1", installation.root.control_incarnation),
        Arc::new(LocalKeyProvider::new([239; 32])),
        StorageAccess::target_journal(&installation.root, &installation.node).unwrap(),
    )
    .await
    .unwrap();
    let journal = TargetJournal::create_new(
        store.clone(),
        installation,
        TargetJournalLimits {
            max_metadata_bytes: 4 << 20,
        },
        f.physical[&1].admission.clone(),
    )
    .unwrap();
    let scope = f.journal_scope(&f.intent).await;
    let operation = scope.begin_operation(60_000).unwrap();
    journal
        .prepare_observed(&operation, &f.input.digest().unwrap(), &f.writer(&journal))
        .unwrap();
    let path = f.physical[&1].path("creation-outcome-target.kv");
    let MaterializationNode::Created(target) = journal
        .reserve_materialization_file(&operation)
        .unwrap()
        .open(&path, f.physical[&1].scratch.clone())
        .unwrap()
    else {
        panic!("original durable file dispatch lost catalog initialization permission")
    };
    target.drain_initializers().await.unwrap();
    target.shutdown().await.unwrap();
    drop(target);
    let before = kasumi_store::test_utils::capture_native_group_image(
        &path,
        node.persistent_disk().memory().clone(),
    )
    .unwrap();
    let MaterializationNode::Existing(target) = journal
        .reserve_materialization_file(&operation)
        .unwrap()
        .open(&path, f.physical[&1].scratch.clone())
        .unwrap()
    else {
        panic!("replay regained original catalog initialization permission")
    };
    assert!(
        TenantStorageSet::open_existing_fixture(
            target.clone(),
            "city".into(),
            Arc::new(LocalKeyProvider::new([52; 32])),
            Arc::new(LocalKeyProvider::new([53; 32])),
        )
        .await
        .is_err()
    );
    target.drain_initializers().await.unwrap();
    target.shutdown().await.unwrap();
    drop(target);
    assert_eq!(
        kasumi_store::test_utils::capture_native_group_image(
            &path,
            node.persistent_disk().memory().clone(),
        )
        .unwrap(),
        before
    );
    // Even absence after an earlier creation cannot turn a replay into a creator.
    std::fs::remove_dir_all(&path).unwrap();
    let memory = node.persistent_disk().memory().clone();
    let registered_before = memory.storage_census().snapshot().databases;
    let missing = journal
        .reserve_materialization_file(&operation)
        .unwrap()
        .open(&path, f.physical[&1].scratch.clone())
        .err()
        .unwrap();
    let kasumi_store::NodeStoreStartFailure::Opening(missing) = missing else {
        panic!("missing enrolled replay must retain its exact opening: {missing:?}");
    };
    let missing_opening_id = missing.opening_id();
    assert_eq!(missing.custody().opening().id(), missing_opening_id);
    assert_eq!(
        missing.custody().phase(),
        kasumi_store::NodeStartupPhase::Failed
    );
    let (original_address, original_allocation, cause_address, expected_step, kind, errno) = {
        let report = missing.custody().opening().report();
        let kasumi_store::TerminalObservation::Returned(Err(original)) = report.acquisition()
        else {
            panic!("missing enrolled replay lost its original acquisition error");
        };
        // The parent walk sees changed directory allocation on some filesystems.
        // Others reach the missing enrolled child's openat. Keep the exact error,
        // step and original allocation through the later custody observation.
        let outer: &(dyn std::error::Error + Send + Sync + 'static) = original.as_ref();
        let cause = outer
            .downcast_ref::<std::io::Error>()
            .expect("missing enrolled replay must retain the original outer filesystem error");
        let expected_step = match cause.kind() {
            std::io::ErrorKind::InvalidData => {
                assert_eq!(cause.raw_os_error(), None);
                kasumi_store::NodeDiskDirectoryOperationStep::Prepared
            }
            std::io::ErrorKind::NotFound => {
                assert!(cause.raw_os_error().is_some());
                kasumi_store::NodeDiskDirectoryOperationStep::OpenChild
            }
            other => panic!("unexpected missing enrolled directory failure {other:?}"),
        };
        assert!(matches!(
            report.opening_outer(),
            kasumi_store::TerminalObservation::NotEntered
        ));
        assert!(matches!(
            report.engine().opening(),
            kasumi_store::TerminalObservation::NotEntered
        ));
        assert!(matches!(
            report.ready_publication(),
            kasumi_store::TerminalObservation::NotEntered
        ));
        (
            std::ptr::from_ref(original) as usize,
            std::ptr::from_ref(outer) as *const () as usize,
            std::ptr::from_ref(cause) as usize,
            expected_step,
            cause.kind(),
            cause.raw_os_error(),
        )
    };
    let physical_failure = node
        .persistent_disk()
        .pending_directory_operation()
        .expect("missing enrolled replay must retain its actual namespace operation");
    assert_eq!(
        physical_failure.kind,
        kasumi_store::NodeDiskDirectoryOperationKind::Open
    );
    assert_eq!(physical_failure.step, expected_step);
    let acquisition_failure = physical_failure
        .failure
        .expect("actual enrolled-directory acquisition failure missing");
    assert_eq!(acquisition_failure.step, physical_failure.step);
    assert_eq!(acquisition_failure.kind, kind);
    assert_eq!(acquisition_failure.errno, errno);
    assert!(physical_failure.close_failure.is_none());
    assert!(physical_failure.uncertain_close_descriptor.is_none());
    assert_eq!(
        node.persistent_disk().snapshot().phase,
        kasumi_store::NodeDiskPhase::Failed
    );
    drop(missing);
    assert!(!path.exists());
    assert_eq!(
        memory.storage_census().snapshot().databases,
        registered_before + 1,
        "failed replay must retain its registered opening after caller loss"
    );
    let retained_missing =
        kasumi_store::RegisteredNodeOpening::retained(memory.clone(), missing_opening_id)
            .expect("exact failed replay opening must survive its caller facade");
    assert_eq!(retained_missing.id(), missing_opening_id);
    {
        let report = retained_missing.report();
        let kasumi_store::TerminalObservation::Returned(Err(original)) = report.acquisition()
        else {
            panic!("retained missing replay lost its original acquisition observation");
        };
        assert_eq!(std::ptr::from_ref(original) as usize, original_address);
        let outer: &(dyn std::error::Error + Send + Sync + 'static) = original.as_ref();
        assert_eq!(
            std::ptr::from_ref(outer) as *const () as usize,
            original_allocation
        );
        let cause = outer
            .downcast_ref::<std::io::Error>()
            .expect("retained missing replay changed its original outer filesystem error");
        assert_eq!(cause.kind(), kind);
        assert_eq!(cause.raw_os_error(), errno);
        assert_eq!(std::ptr::from_ref(cause) as usize, cause_address);
    }
    drop(retained_missing);
    assert_eq!(
        node.persistent_disk().pending_directory_operation(),
        Some(physical_failure)
    );
    assert_eq!(
        node.persistent_disk().snapshot().phase,
        kasumi_store::NodeDiskPhase::Failed
    );
    assert_eq!(
        memory.storage_census().snapshot().databases,
        registered_before + 1,
        "borrowing the original replay report must not retire its failed opening"
    );
    drop(operation);
    scope.close();
    scope.drain().await;
    journal.shutdown().await.unwrap();
    drop(journal);
    store.shutdown().await.unwrap();
    // Removing an enrolled name outside NodeDisk's authorized cleanup path
    // seals the physical owner. Closing the journal database may drain its
    // descriptor, but cannot turn that failed owner into a clean retirement.
    let opening_id = node.registered_opening_id().unwrap();
    let close = node.shutdown().await.unwrap_err();
    assert_eq!(
        close.completion(),
        kasumi_types::drain::DrainCompletion::Retained
    );
    let issue = close
        .issues()
        .iter()
        .find(|issue| issue.component() == "node database")
        .unwrap();
    assert_eq!(
        issue.error().to_string(),
        format!("registered node opening {opening_id:?} close settled DrainedWithFailure")
    );
    let retained = kasumi_store::RegisteredNodeOpening::retained(memory, opening_id).unwrap();
    assert_eq!(
        format!("{:?}", retained.report().engine().settlement()),
        "DrainedWithFailure"
    );
    let repeated = node.shutdown().await.unwrap_err();
    assert!(
        repeated
            .issues()
            .iter()
            .any(|again| kasumi_types::drain::DrainIssueRef::ptr_eq(again, issue))
    );
    drop(node);
    f.issuer.close().await;
}
