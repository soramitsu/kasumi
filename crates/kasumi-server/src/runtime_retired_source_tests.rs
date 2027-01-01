//! Actual encrypted source retirement and cluster registration rejection. The
//! transport has TLS configuration, but this fixture sends consensus in-process.
use super::*;
use crate::runtime_storage_fixtures::LIVENESS;
use kasumi_engine::admission::NodeAdmission;
use kasumi_store::{CustodyStore, test_utils::LocalKeyProvider};
use std::{
    future::Future,
    sync::{Mutex, OnceLock, Weak},
    task::Poll,
};
use tokio::sync::Notify;

#[derive(Debug)]
enum FixtureFailure {
    NodeStartup(kasumi_store::NodeStoreStartFailure),
    Snapshot(kasumi_engine::SnapshotFailure),
    Operation(anyhow::Error),
}
type FixtureResult<T> = std::result::Result<T, FixtureFailure>;
impl std::fmt::Display for FixtureFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NodeStartup(original) => original.fmt(formatter),
            Self::Snapshot(original) => original.fmt(formatter),
            Self::Operation(original) => original.fmt(formatter),
        }
    }
}
impl From<kasumi_store::NodeStoreStartFailure> for FixtureFailure {
    fn from(original: kasumi_store::NodeStoreStartFailure) -> Self {
        Self::NodeStartup(original)
    }
}
impl From<kasumi_engine::SnapshotFailure> for FixtureFailure {
    fn from(original: kasumi_engine::SnapshotFailure) -> Self {
        Self::Snapshot(original)
    }
}
impl From<anyhow::Error> for FixtureFailure {
    fn from(original: anyhow::Error) -> Self {
        Self::Operation(original)
    }
}
macro_rules! ordinary_failure {
    ($($original:ty),+ $(,)?) => {$ (
        impl From<$original> for FixtureFailure {
            fn from(original: $original) -> Self {
                Self::Operation(anyhow::Error::new(original))
            }
        }
    )+};
}
ordinary_failure!(
    std::io::Error,
    kasumi_types::Error,
    kasumi_types::drain::DrainFailure,
    rcgen::Error,
    tokio::time::error::Elapsed,
);

#[derive(Debug)]
struct RetiredFixtureMarker {
    index: usize,
    stage: &'static str,
}
impl std::fmt::Display for RetiredFixtureMarker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "retired-source fixture failure {}/{}",
            self.index, self.stage
        )
    }
}
impl std::error::Error for RetiredFixtureMarker {}
fn marker(
    observation: crate::administration::original_serving_runtime::OriginalRecoveryObservation,
) -> anyhow::Error {
    anyhow::Error::new(RetiredFixtureMarker {
        index: observation.index,
        stage: observation.stage,
    })
}

#[derive(Default)]
struct HeldCore {
    owner: Mutex<Weak<kasumi_engine::RetiredCustody>>,
    context: Mutex<Option<RequestContext>>,
    entered: Notify,
    release: Mutex<Option<std::sync::mpsc::Sender<()>>>,
}
fn held() -> &'static Mutex<BTreeMap<Uuid, Arc<HeldCore>>> {
    static HELD: OnceLock<Mutex<BTreeMap<Uuid, Arc<HeldCore>>>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}
struct ReleaseCore(Uuid, Arc<HeldCore>);
impl ReleaseCore {
    fn release(&self) {
        if let Some(release) = self.1.release.lock().unwrap().take() {
            let _ = release.send(());
        }
    }
}
impl Drop for ReleaseCore {
    fn drop(&mut self) {
        held().lock().unwrap().remove(&self.0);
        self.release();
    }
}
pub(super) async fn after_open(
    id: Uuid,
    custody: &Arc<kasumi_engine::RetiredCustody>,
) -> Result<()> {
    let selected = held().lock().unwrap().get(&id).cloned();
    let Some(selected) = selected else {
        return Ok(());
    };
    *selected.owner.lock().unwrap() = Arc::downgrade(custody);
    custody.response_fence(selected.context.lock().unwrap().as_ref().unwrap())?;
    let (release, released) = std::sync::mpsc::channel();
    *selected.release.lock().unwrap() = Some(release);
    let (entered, entry) = tokio::sync::oneshot::channel();
    custody
        .raft_group()
        .unwrap()
        .raft()
        .external_request(move |_| {
            // Block the actual core while allowing Tokio to hand this worker's
            // local queue to another executor thread. Otherwise the oneshot can
            // wake the opener into this blocked worker's non-stealable LIFO slot,
            // starving the test's own entry acknowledgement until its deadline.
            tokio::task::block_in_place(|| {
                let _ = entered.send(());
                // The guard releases on assertion failure as well as success.
                // This bound only keeps a hung test from holding the core
                // forever; it outlasts every liveness wait made while held.
                released.recv_timeout(4 * LIVENESS).unwrap();
            });
        });
    tokio::time::timeout(LIVENESS, entry)
        .await
        .context("retired core entry acknowledgement timed out")??;
    selected.entered.notify_one();
    Ok(())
}

// OpenRaft also uses election_timeout_min as the vote RPC deadline. The
// embedded 150 ms default can discard every durable vote on a loaded disk.
// Use the replicated server profile for all three voters. Only the original
// source campaigns, so leadership cannot migrate between the check and writes.
fn source_config(id: u64) -> kasumi_raft::Config {
    kasumi_raft::Config {
        enable_elect: id == 1,
        ..kasumi_raft::server_config()
    }
}

#[test]
fn retirement_election_uses_server_timing_and_only_the_source_campaigns() {
    let server = kasumi_raft::server_config();
    for id in 1..=3 {
        let voter = source_config(id).validate().unwrap();
        assert_eq!(voter.election_timeout_min, server.election_timeout_min);
        assert_eq!(voter.election_timeout_max, server.election_timeout_max);
        assert_eq!(voter.heartbeat_interval, server.heartbeat_interval);
        assert!(voter.enable_tick && voter.enable_heartbeat);
        assert_eq!(voter.enable_elect, id == 1);
    }
}

struct Fixture {
    _root: tempfile::TempDir,
    config: RuntimeConfig,
    network: Arc<ClusterNetwork>,
    node: NodeStore,
    custody: Arc<CustodyStore>,
    audit: Arc<SecurityAudit>,
    admission: Arc<NodeAdmission>,
    resident: Arc<kasumi_engine::Database>,
    context: RequestContext,
    group: String,
    expected_fingerprint: String,
}
impl Fixture {
    async fn new() -> FixtureResult<Self> {
        let root = kasumi_store::test_utils::private_tempdir()?;
        let mut config = example_config(
            kasumi_store::DirectoryPolicy::fixture(),
            kasumi_store::FileAllocationPolicy::fixture(),
        )
        .unwrap();
        config.database_id = Uuid::new_v4();
        config.database_path = root.path().join("replica-1/persistent/source.kv");
        let tenant = config.tenants[0].tenant.clone();
        let policy = config.tenants[0].initial_policy.clone();
        let incarnation = Uuid::new_v4().to_string();
        config.tenants[0].incarnation = Some(incarnation.clone());
        let bootstrap = ReplicatedBootstrap {
            genesis: kasumi_engine::ReplicatedGenesis::Application,
            incarnation: incarnation.clone(),
            initial_policy: policy.clone(),
            initial_limits: config.tenants[0].initial_limits.clone(),
            voters: (1..=3)
                .map(|id| {
                    (
                        id,
                        kasumi_engine::ReplicaPlacement {
                            address: format!("https://node-{id}.example:9446"),
                            failure_domain: format!("zone-{id}"),
                        },
                    )
                })
                .collect(),
        };
        let group = format!("{tenant}/{incarnation}");
        let transport = Arc::new(kasumi_raft::InProcessRouter::default());
        let mut replicas = Vec::new();
        for id in 1..=3 {
            let replica_root = root.path().join(format!("replica-{id}"));
            kasumi_store::private_files::create_directory(&replica_root)?;
            let physical =
                crate::runtime_storage_fixtures::physical(&replica_root, Default::default())?;
            let node = physical.create_new(
                replica_root.join("persistent/source.kv"),
                if id == 1 {
                    config.database_id
                } else {
                    Uuid::new_v4()
                },
            )?;
            let stores = TenantStorageSet::initialize_catalogs_fixture(
                node.clone(),
                tenant.clone(),
                Arc::new(LocalKeyProvider::new([31; 32])),
                Arc::new(LocalKeyProvider::new([32; 32])),
            )
            .await?;
            let audit_store = TenantStore::initialize_catalog_fixture(
                node.clone(),
                SECURITY_TENANT.into(),
                Arc::new(LocalKeyProvider::new([33; 32])),
            )
            .await?;
            let admission = physical.admission.clone();
            let audit =
                SecurityAudit::initialize(audit_store, Default::default(), admission.clone())?;
            let database = kasumi_engine::test_utils::open_fixture_replicated(
                id,
                stores.clone(),
                &bootstrap,
                transport.clone(),
                source_config(id),
                audit.clone(),
            )
            .await?;
            transport.register(group.clone(), id, database.raft_group().raft().clone());
            replicas.push((node, stores, audit, admission, database));
        }
        replicas[0]
            .4
            .raft_group()
            .initialize(
                bootstrap
                    .voters
                    .iter()
                    .map(|(id, placement)| (*id, kasumi_raft::BasicNode::new(&placement.address)))
                    .collect(),
            )
            .await?;
        let elected = replicas[0]
            .4
            .raft_group()
            .raft()
            .wait(Some(LIVENESS))
            .current_leader(1, "retirement fixture source leader")
            .await
            .map_err(anyhow::Error::new)?;
        assert_eq!(elected.id, 1);
        assert!(
            elected
                .membership_config
                .voter_ids()
                .eq(bootstrap.voters.keys().copied())
        );
        let expected_fingerprint = persisted_replicated_bootstrap_fingerprint(&replicas[0].1)?;
        let binding = replicas[0]
            .1
            .custody()
            .store()
            .get("engine.deployment", b"mode")?
            .context("fixture deployment binding missing")?;
        assert_eq!(
            retired_custody_bootstrap_fingerprint(replicas[0].1.custody(), &binding)?,
            expected_fingerprint
        );
        let context = RequestContext {
            authorization: kasumi_types::RequestAuthorization::service_identity(),
            principal: "acme-admin".into(),
            tenant,
            scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin]),
            request_id: "retired-source-startup".into(),
        };
        let destination = Arc::new(kasumi_store::FilesystemBackupDestination::new(
            root.path().join("replica-1/persistent/backup"),
            32 << 20,
            replicas[0].0.persistent_disk().clone(),
        )?);
        replicas[0]
            .4
            .install_archive_destination("approved".into(), destination.clone())?;
        let backup = replicas[0]
            .4
            .backup_checkpoint(context.clone(), destination.as_ref(), Uuid::new_v4())
            .await?;
        let retirement = kasumi_types::RetireSourceRequest {
            retirement_id: "registration-rejected".into(),
            expected_source_incarnation: incarnation,
            target_incarnation: Uuid::new_v4().to_string(),
            checkpoint: backup.checkpoint().clone(),
            destination: "approved".into(),
            not_after_ms: u64::MAX,
        };
        // Consensus can accept the retirement fence and still lose its proof
        // release under load: an UnknownOutcome. The same request then reads
        // that exact permanent retirement and verifies its receipt.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
        loop {
            match replicas[0]
                .4
                .retire_source(context.clone(), retirement.clone())
                .await
            {
                Ok(_) => break,
                Err(failure)
                    if failure.operation_error().is_some_and(|error| {
                        matches!(
                            error.code,
                            kasumi_types::ErrorCode::UnknownOutcome
                                | kasumi_types::ErrorCode::Unavailable
                        )
                    }) && tokio::time::Instant::now() < deadline => {}
                Err(failure) => return Err(failure.into()),
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let custody = replicas[0].4.detach_retired_custody().await?;
        for (index, replica) in replicas.iter().enumerate() {
            transport.unregister(&group, index as u64 + 1);
            replica.4.shutdown().await?;
            if index > 0 {
                replica.2.shutdown().await?;
                replica.0.shutdown().await?;
            }
        }
        let (node, _stores, audit, admission, old) = replicas.remove(0);
        drop(old);
        drop(transport);
        for (follower, stores, audit, _, database) in replicas {
            drop((database, audit, stores));
            assert!(follower.retire().is_retired());
        }
        let resident_stores = TenantStorageSet::initialize_catalogs_fixture(
            node.clone(),
            "resident".into(),
            Arc::new(LocalKeyProvider::new([34; 32])),
            Arc::new(LocalKeyProvider::new([35; 32])),
        )
        .await?;
        // Registration borrows a real replicated runtime with the required
        // three-voter bootstrap. This resident serves no consensus requests;
        // its route and access lease only witness isolation during cleanup.
        let resident_bootstrap = ReplicatedBootstrap {
            genesis: kasumi_engine::ReplicatedGenesis::Application,
            incarnation: Uuid::new_v4().to_string(),
            initial_policy: policy,
            initial_limits: config.tenants[0].initial_limits.clone(),
            voters: bootstrap.voters.clone(),
        };
        let resident = kasumi_engine::test_utils::open_fixture_replicated(
            1,
            resident_stores,
            &resident_bootstrap,
            Arc::new(kasumi_raft::InProcessRouter::default()),
            kasumi_raft::server_config(),
            audit.clone(),
        )
        .await?;
        let rcgen::CertifiedKey { cert, signing_key } = crate::tls::fixture_identity()?;
        let identity = kasumi_transport::TlsIdentity::from_pem(
            cert.pem().as_bytes(),
            signing_key.serialize_pem().as_bytes(),
        )?;
        let peers = config
            .replication
            .as_ref()
            .unwrap()
            .peers
            .iter()
            .map(|peer| crate::cluster::PeerConfig {
                node_id: peer.node_id,
                endpoint: peer.endpoint.clone(),
                certificate_pins: BTreeSet::from([if peer.node_id == 1 {
                    identity.certificate_pin()
                } else {
                    [peer.node_id as u8; 32]
                }]),
            })
            .collect();
        let network = ClusterNetwork::new(
            1,
            &identity,
            cert.pem().as_bytes(),
            peers,
            Default::default(),
        )?;
        // A distinct existing route occupies the name. Rejection must leave this
        // borrowed resident alive and registered; it is never a cleanup owner.
        network.register_group(
            group.clone(),
            resident.raft_group().raft().clone(),
            BTreeSet::from([1, 2, 3]),
        )?;
        Ok(Self {
            _root: root,
            config,
            network,
            node,
            custody,
            audit,
            admission,
            resident,
            context,
            group,
            expected_fingerprint,
        })
    }
    async fn close(self) -> Result<kasumi_store::StorageCensusDisposition> {
        self.network.unregister_group(&self.group)?;
        self.resident.shutdown().await?;
        self.audit.shutdown().await?;
        self.node
            .drain_initializers()
            .await
            .map_err(|failure| failure.observation())?;
        self.node.shutdown().await?;
        drop((self.resident, self.audit, self.custody, self.network));
        Ok(self.node.retire().disposition())
    }
}

// A paid original-failure inventory retains the exact closed owner until
// process exit. Exercise that contract in a child so later cluster tests
// inherit neither its file handles nor its process-lifetime reservations.
fn run_retained_case(name: &str) -> Result<bool> {
    const CHILD: &str = "KASUMI_RETIRED_SOURCE_CASE";
    let exact = format!("runtime::retired_source_tests::{name}");
    if let Some(selected) = std::env::var_os(CHILD) {
        assert_eq!(selected, std::ffi::OsStr::new(&exact));
        assert!(std::env::args().any(|arg| arg == "--exact"));
        assert!(std::env::args().any(|arg| arg == exact));
        return Ok(false);
    }
    let output = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", &exact, "--test-threads=1"])
        .env(CHILD, &exact)
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    anyhow::ensure!(
        output.status.success()
            && stdout
                .lines()
                .any(|line| line.starts_with("test result: ok. 1 passed;")),
        "{exact} child exited with {}: {stdout} {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(true)
}

struct Opened(Arc<kasumi_engine::RetiredCustody>);
impl crate::startup_owner::Runtime for Opened {
    fn close(
        &mut self,
    ) -> std::pin::Pin<Box<dyn Future<Output = kasumi_types::drain::DrainResult> + Send + '_>> {
        Box::pin(self.0.shutdown())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[allow(
    clippy::result_large_err,
    reason = "preserve the original native custody error inline without an extra allocation"
)]
async fn retired_custody_route_uses_original_bootstrap_without_application_provider()
-> FixtureResult<()> {
    let _cluster = lifecycle_tests::LIFECYCLE_GATE.lock().await;
    let fixture = Fixture::new().await?;
    fixture.network.unregister_group(&fixture.group)?;
    let inventory = crate::administration::original_serving_runtime::OriginalRecoveries::new(
        &fixture.admission,
        crate::administration::original_serving_runtime::OriginalRecoveryParticipants::configured(
            &fixture.config,
        ),
    )?;
    let index =
        crate::administration::original_serving_runtime::OriginalRecoveries::configured_index(
            &fixture.config,
            &fixture.config.tenants[0].tenant,
        )?;
    let mut claim = inventory.claim(index).await;
    assert!(claim.is_empty());
    let custody = claim
        .run_retired(open_retired_source(
            &fixture.config,
            fixture.custody.clone(),
            Some(&fixture.network),
            fixture.audit.clone(),
            fixture.admission.clone(),
        ))
        .await
        .map_err(marker)?;
    drop(claim);
    assert!(!inventory.retained().await);
    assert_eq!(
        fixture
            .network
            .bootstrap_fingerprint(1, &fixture.group)
            .await?,
        fixture.expected_fingerprint
    );
    custody.shutdown().await?;
    assert!(
        fixture
            .network
            .bootstrap_fingerprint(1, &fixture.group)
            .await
            .is_err(),
        "retired Raft route must close with custody before unregister"
    );
    drop(custody);
    assert_eq!(
        fixture.close().await?,
        kasumi_store::StorageCensusDisposition::Retired
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[allow(
    clippy::result_large_err,
    reason = "preserve the original native custody error inline without an extra allocation"
)]
async fn retired_registration_rejection_retains_new_owner_until_cancelled_waiter_drains()
-> FixtureResult<()> {
    let _cluster = lifecycle_tests::LIFECYCLE_GATE.lock().await;
    if run_retained_case(
        "retired_registration_rejection_retains_new_owner_until_cancelled_waiter_drains",
    )? {
        return Ok(());
    }
    let fixture = Fixture::new().await?;
    let observation = Arc::new(HeldCore::default());
    *observation.context.lock().unwrap() = Some(fixture.context.clone());
    held()
        .lock()
        .unwrap()
        .insert(fixture.config.database_id, observation.clone());
    let release = ReleaseCore(fixture.config.database_id, observation.clone());
    let config = fixture.config.clone();
    let network = fixture.network.clone();
    let store = fixture.custody.clone();
    let audit = fixture.audit.clone();
    let admission = fixture.admission.clone();
    let inventory = crate::administration::original_serving_runtime::OriginalRecoveries::new(
        &admission,
        crate::administration::original_serving_runtime::OriginalRecoveryParticipants::configured(
            &config,
        ),
    )?;
    let observed_inventory = inventory.clone();
    let index =
        crate::administration::original_serving_runtime::OriginalRecoveries::configured_index(
            &config,
            &config.tenants[0].tenant,
        )?;
    let original_address = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let returned_address = original_address.clone();
    let mut opening = Box::pin(crate::startup_owner::open(
        crate::startup_owner::Kind::Data,
        async move {
            let mut claim = inventory.claim(index).await;
            assert!(claim.is_empty());
            let work = async {
                let outcome =
                    open_retired_source(&config, store, Some(&network), audit, admission).await;
                if let Err(original) = &outcome
                    && let Some(ordinary) = original.original().source_error()
                {
                    let outer: &(dyn std::error::Error + Send + Sync + 'static) = ordinary.as_ref();
                    returned_address.store(
                        std::ptr::from_ref(outer).cast::<()>() as usize,
                        std::sync::atomic::Ordering::Relaxed,
                    );
                }
                outcome
            };
            match claim.run_retired(work).await {
                Ok(custody) => Ok(Opened(custody)),
                Err(observation) => {
                    claim
                        .with_failure(|failure| {
                            let original = failure.original().source_error().expect(
                                "actual duplicate route registration returns an ordinary original",
                            );
                            let outer: &(dyn std::error::Error + Send + Sync + 'static) =
                                original.as_ref();
                            assert_eq!(
                                std::ptr::from_ref(outer).cast::<()>() as usize,
                                returned_address.load(std::sync::atomic::Ordering::Relaxed)
                            );
                            assert!(original.to_string().contains("group already registered"));
                        })
                        .unwrap();
                    Err(marker(observation))
                }
            }
        },
    ));
    std::future::poll_fn(|cx| {
        assert!(opening.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    tokio::time::timeout(LIVENESS, observation.entered.notified())
        .await
        .context("retired startup fixture did not acknowledge core entry")?;
    let original_owner = observation.owner.lock().unwrap().as_ptr();
    // The actual duplicate registration has failed once cleanup closes request
    // admission. Its core remains blocked, so no error/RecoveringControl may return.
    tokio::time::timeout(LIVENESS, async {
        loop {
            let custody = observation.owner.lock().unwrap().upgrade().unwrap();
            if custody.response_fence(&fixture.context).is_err() {
                break;
            }
            drop(custody);
            tokio::task::yield_now().await;
        }
    })
    .await
    .context("rejected retired registration did not close request admission")?;
    std::future::poll_fn(|cx| {
        assert!(opening.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    drop(opening);
    let mut drain = Box::pin(NodeRuntime::drain_startups());
    std::future::poll_fn(|cx| {
        assert!(drain.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    drop(drain);
    assert!(observation.owner.lock().unwrap().upgrade().is_some());
    fixture.resident.raft_group().check_access()?;
    assert!(
        fixture
            .network
            .register_group(
                fixture.group.clone(),
                fixture.resident.raft_group().raft().clone(),
                BTreeSet::from([1, 2, 3])
            )
            .unwrap_err()
            .to_string()
            .contains("already registered")
    );
    release.release();
    let error = tokio::time::timeout(LIVENESS, NodeRuntime::drain_startups())
        .await
        .context("retired startup ownership did not drain after core release")?
        .unwrap_err();
    assert!(
        error.downcast_ref::<RetiredFixtureMarker>().is_some(),
        "{error:#}"
    );
    // The paid original-failure inventory deliberately keeps the closed owner
    // and its exact cleanup report. Prove native drain from that report, rather
    // than treating diagnostic facade disposal as the cleanup acknowledgement.
    let retained_owner = observation.owner.lock().unwrap().upgrade().unwrap();
    assert_eq!(Arc::as_ptr(&retained_owner), original_owner);
    assert!(retained_owner.response_fence(&fixture.context).is_err());
    drop(retained_owner);
    assert!(observed_inventory.retained().await);
    observed_inventory
        .with_failure(index, |failure| {
            use crate::administration::original_serving_runtime::CleanupEntry;
            let original = failure
                .retired_source_failure()
                .expect("same retained retired-source carrier");
            assert!(original.cleanup().is_none());
            assert_eq!(
                original.cleanup_observation().entry(),
                CleanupEntry::Returned
            );
            assert_eq!(
                original.cleanup_observation().future_disposal(),
                CleanupEntry::Returned
            );
            assert!(!original.cleanup_observation().unsettled());
            let error = original.original().source_error().unwrap();
            let outer: &(dyn std::error::Error + Send + Sync + 'static) = error.as_ref();
            assert_eq!(
                std::ptr::from_ref(outer).cast::<()>() as usize,
                original_address.load(std::sync::atomic::Ordering::Relaxed)
            );
        })
        .await
        .expect("the failed original remains in its paid seat after join");
    assert!(fixture.custody.store().check_access().is_err());
    fixture.resident.raft_group().check_access()?;
    fixture.audit.store().check_access()?;
    // Strictly reopen the existing encrypted custody after the failed owner's
    // cleanup completed, without reopening or closing the borrowed resident.
    let reopened = CustodyStore::open(
        fixture.node.clone(),
        fixture.context.tenant.clone(),
        Arc::new(LocalKeyProvider::new([32; 32])),
    )
    .await?;
    let recovered =
        kasumi_raft::ControlLog::installed(reopened.clone())?.context("retirement missing")?;
    assert!(recovered.is_retired()?);
    reopened.store().shutdown().await?;
    drop(recovered);
    drop(reopened);
    drop(release);
    assert_eq!(
        fixture.close().await?,
        kasumi_store::StorageCensusDisposition::Retained
    );
    assert!(observed_inventory.retained().await);
    assert_eq!(observation.owner.lock().unwrap().as_ptr(), original_owner);
    assert!(observation.owner.lock().unwrap().upgrade().is_some());
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[allow(
    clippy::result_large_err,
    reason = "preserve the original native custody error inline without an extra allocation"
)]
async fn retired_preparation_panic_drains_only_new_custody_owner() -> FixtureResult<()> {
    let _cluster = lifecycle_tests::LIFECYCLE_GATE.lock().await;
    if run_retained_case("retired_preparation_panic_drains_only_new_custody_owner")? {
        return Ok(());
    }
    let fixture = Fixture::new().await?;
    let fault =
        crate::startup_preparation::install(fixture.config.database_id, "retired-custody-owner");
    let inventory = crate::administration::original_serving_runtime::OriginalRecoveries::new(
        &fixture.admission,
        crate::administration::original_serving_runtime::OriginalRecoveryParticipants::configured(
            &fixture.config,
        ),
    )?;
    let index =
        crate::administration::original_serving_runtime::OriginalRecoveries::configured_index(
            &fixture.config,
            &fixture.config.tenants[0].tenant,
        )?;
    let mut claim = inventory.claim(index).await;
    assert!(claim.is_empty());
    let original_address = std::sync::atomic::AtomicUsize::new(0);
    let work = async {
        let outcome = open_retired_source(
            &fixture.config,
            fixture.custody.clone(),
            Some(&fixture.network),
            fixture.audit.clone(),
            fixture.admission.clone(),
        )
        .await;
        if let Err(original) = &outcome
            && let Some(ordinary) = original.original().source_error()
            && let Some(panic) =
                ordinary.downcast_ref::<crate::startup_preparation::PreparationPanic>()
        {
            original_address.store(
                std::ptr::from_ref(panic) as usize,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        outcome
    };
    let _observation = tokio::time::timeout(LIVENESS, claim.run_retired(work))
        .await?
        .err()
        .context("injected panic unexpectedly succeeded")?;
    claim
        .with_failure(|failure| {
            let original = failure
                .original()
                .source_error()
                .expect("actual preparation panic remains an ordinary original");
            assert_eq!(
                std::ptr::from_ref(
                    original
                        .downcast_ref::<crate::startup_preparation::PreparationPanic>()
                        .unwrap(),
                ) as usize,
                original_address.load(std::sync::atomic::Ordering::Relaxed)
            );
        })
        .unwrap();
    assert!(fixture.custody.store().check_access().is_err());
    fixture.resident.raft_group().check_access()?;
    fixture.audit.store().check_access()?;
    drop(fault);
    drop(claim);
    assert_eq!(
        fixture.close().await?,
        kasumi_store::StorageCensusDisposition::Retained
    );
    assert!(inventory.retained().await);
    inventory
        .with_failure(index, |failure| {
            let owner = failure.retired_source_failure().unwrap();
            assert!(owner.cleanup().is_none());
            assert!(!owner.cleanup_observation().unsettled());
        })
        .await
        .unwrap();
    Ok(())
}
