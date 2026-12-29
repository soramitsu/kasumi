//! Explicit fixture-only codecs and admission accounting helpers. These are
//! not portable snapshots, storage capabilities, or production restore APIs.
use crate::{Database, ReplicatedBootstrap, SecurityAudit, TenantEngine};
pub use kasumi_store::test_utils::install_fixture_audit_placement;
use kasumi_store::{SnapshotImage, TenantStorageSet};
use kasumi_types::{Error, ErrorCode, Limits, Policy, Result, TenantState};
use std::sync::Arc;

/// Scope automatic campaigns on replicas with the default timers enabled.
/// Followers still vote, persist, replicate and count toward every quorum.
#[must_use]
pub struct FollowerElectionTimers {
    peers: Vec<kasumi_raft::Raft>,
    held_heartbeats: bool,
}

impl FollowerElectionTimers {
    pub fn hold<'a>(replicas: impl IntoIterator<Item = &'a Arc<Database>>, candidate: u64) -> Self {
        let peers = replicas
            .into_iter()
            .map(|db| db.raft_group())
            .filter(|group| group.node_id() != candidate)
            .map(|group| group.raft().clone())
            .collect();
        let timers = Self {
            peers,
            held_heartbeats: false,
        };
        for raft in &timers.peers {
            raft.runtime_config().elect(false);
        }
        timers
    }

    /// Allow the incumbent's lease to expire during a deliberate transfer.
    pub fn pause_heartbeats(&mut self) {
        self.held_heartbeats = true;
        for raft in &self.peers {
            raft.runtime_config().heartbeat(false);
        }
    }
}

impl Drop for FollowerElectionTimers {
    fn drop(&mut self) {
        for raft in &self.peers {
            if self.held_heartbeats {
                raft.runtime_config().heartbeat(true);
            }
            raft.runtime_config().elect(true);
        }
    }
}

/// Read the original terminal observations into the retained fixture stderr.
#[cfg(test)]
pub(crate) fn report_node_opening_failure(error: &kasumi_store::NodeStoreStartFailure) {
    use kasumi_kv::TerminalObservation;
    use std::io::Write as _;
    let kasumi_store::NodeStoreStartFailure::Opening(failure) = error else {
        return;
    };
    let custody = failure.custody();
    let report = custody.opening().report();
    let engine = report.engine();
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(
        stderr,
        "fixture node opening failure: id={:?} startup={:?} child={:?} child_disposition={:?} close_error={:?} engine_phase={:?} engine_opening_phase={:?} engine_settlement={:?} native={:?}",
        failure.opening_id(),
        custody.phase(),
        custody.child_id(),
        custody.child_disposition(),
        failure.close_error(),
        engine.phase(),
        engine.opening_phase(),
        engine.settlement(),
        engine.native_disposition()
    );
    fn observation<E: std::fmt::Debug>(
        stderr: &mut impl std::io::Write,
        name: &str,
        observed: TerminalObservation<'_, E>,
    ) {
        match observed {
            TerminalObservation::NotEntered => {
                let _ = writeln!(stderr, "{name}: NotEntered");
            }
            TerminalObservation::Entered => {
                let _ = writeln!(stderr, "{name}: Entered");
            }
            TerminalObservation::Returned(Ok(())) => {
                let _ = writeln!(stderr, "{name}: Returned(Ok)");
            }
            TerminalObservation::Returned(Err(original)) => {
                let _ = writeln!(stderr, "{name}: Returned(Err({original:#?}))");
            }
            TerminalObservation::Panicked(_) => {
                let _ = writeln!(stderr, "{name}: Panicked (original retained)");
            }
        }
    }
    observation(&mut stderr, "physical acquisition", report.acquisition());
    observation(&mut stderr, "native opening", engine.opening());
    engine.with_partial_close_observation(|observed| {
        observation(&mut stderr, "partial native close", observed);
    });
    observation(&mut stderr, "failed disposal", engine.failed_disposal());
    if let Some(close) = engine.database_close() {
        let _ = writeln!(
            stderr,
            "database close: settlement={:?} native={:?}",
            close.settlement(),
            close.native_disposition()
        );
        observation(&mut stderr, "database shutdown", close.shutdown());
        observation(&mut stderr, "database backend close", close.backend());
        observation(
            &mut stderr,
            "database failed disposal",
            close.failed_disposal(),
        );
    }
}

/// Format a single borrowed observation only after a fixture already failed.
/// None and Busy remain distinct and neither proves successful apply or drain.
/// The closure never waits, retries, clears, or moves an original out of custody.
#[cfg(any(test, feature = "test-utils"))]
pub(crate) fn retained_apply_diagnostic(
    group: &kasumi_raft::RaftGroup,
) -> std::result::Result<Option<String>, kasumi_raft::ReportBusy> {
    use kasumi_raft::{ApplyObservationRef, RetainedApplyReport};
    use std::fmt::Write as _;

    group.try_with_retained_apply_report(|report| match report {
        RetainedApplyReport::Single(error) => format!("single original: {error:#}"),
        RetainedApplyReport::Preparation {
            original,
            publication,
            response,
            violation,
        } => {
            let mut text = format!(
                "original preparation: {original:#}; violation={violation:?}; response_retained={}",
                response.is_some(),
            );
            if let Some(publication) = publication {
                let _ = write!(&mut text, "; original publication: {publication:#}");
            }
            text
        }
        RetainedApplyReport::Ordinary(report) => {
            let mut text = format!(
                "ordinary ordinal={}; violation={:?}; response_retained={}; wake_panic_retained={}; custody_guards={:?}",
                report.ordinal,
                report.violation,
                report.response.is_some(),
                report.wake_panic.is_some(),
                report.custody_guards,
            );
            if let Some(error) = report.single {
                let _ = write!(&mut text, "; prior single: {error:#}");
            }
            for (phase, observation) in [
                ("sink", report.sink),
                ("action", report.action),
                ("backend", report.backend),
                ("finish", report.finish),
                ("cleanup", report.cleanup),
                ("drain", report.drain),
            ] {
                let _ = write!(&mut text, "; {phase}: ");
                match observation {
                    ApplyObservationRef::NotEntered => text.push_str("not entered"),
                    ApplyObservationRef::Running => text.push_str("running"),
                    ApplyObservationRef::Returned => text.push_str("returned"),
                    ApplyObservationRef::CapacityRefused => text.push_str("capacity refused"),
                    ApplyObservationRef::Error(error) => {
                        let _ = write!(&mut text, "original error: {error:#}");
                    }
                    ApplyObservationRef::AdmissionRefused(original) => {
                        let _ = write!(&mut text, "original admission refusal: {original:?}");
                    }
                    ApplyObservationRef::Creation(original) => {
                        let _ = write!(&mut text, "original creation: {original:#}");
                    }
                    ApplyObservationRef::Unwound(_) => text.push_str("original panic retained"),
                    ApplyObservationRef::Refused(reason) => {
                        let _ = write!(&mut text, "refused: {reason:?}");
                    }
                }
            }
            text
        }
    })
}

/// Evaluate against the exact captured fixture generation and its own indexes
/// and limits. This is an unaudited ordered-apply test observation, not a
/// production Database read or an authorization bypass for serving callers.
/// The caller supplies real workspace admission and retains it until its result
/// is destroyed. Neither the raw runtime state nor its index owner is returned.
pub fn fixture_query<W: kasumi_query::QueryWorkspace>(
    generation: &Arc<crate::Generation>,
    request: &kasumi_types::QueryRequest,
    memory: &mut kasumi_query::QueryMemory<W>,
) -> anyhow::Result<kasumi_types::QueryResponse> {
    let source = generation.document_source(&request.collection)?;
    generation
        .indexes
        .execute(&source, request, generation.limits(), memory)
        .map_err(anyhow::Error::from)
}

/// Local fixture sink. Production publication always uses Raft's custody sink.
#[derive(Default)]
pub struct CaptureApplyPublisher {
    pub response: Option<kasumi_raft::AppliedResponse>,
    attempted: bool,
    invalid: bool,
    repeated: bool,
}

impl kasumi_raft::ApplyPublisher for CaptureApplyPublisher {
    fn with_completion(
        &mut self,
        _: &kasumi_raft::CompletionIdentity,
        _: &mut dyn kasumi_raft::CompletionAction,
    ) -> std::result::Result<(), kasumi_raft::CompletionCallError> {
        Err(kasumi_raft::CompletionCallError::Unsupported)
    }

    fn commit_with_selection<'call>(
        &mut self,
        _: kasumi_raft::AppliedResponse,
        _: &[kasumi_store::WriteOp],
        _: &mut dyn kasumi_raft::SelectionPreparer,
        _: kasumi_raft::PublicationChallenge<'call>,
    ) -> std::result::Result<
        kasumi_raft::JointPublicationReceipt<'call>,
        kasumi_raft::PublishCallError,
    > {
        let repeated = self.attempted;
        self.repeated |= repeated;
        self.attempted = true;
        self.invalid = true;
        Err(if repeated {
            kasumi_raft::PublishCallError::Repeated
        } else {
            kasumi_raft::PublishCallError::Failed
        })
    }

    fn commit(
        &mut self,
        response: kasumi_raft::AppliedResponse,
        application_writes: &[kasumi_store::WriteOp],
    ) -> std::result::Result<(), kasumi_raft::PublishCallError> {
        if self.attempted {
            self.invalid = true;
            self.repeated = true;
            return Err(kasumi_raft::PublishCallError::Repeated);
        }
        self.attempted = true;
        if !application_writes.is_empty() {
            self.invalid = true;
            return Err(kasumi_raft::PublishCallError::Failed);
        }
        self.response = Some(response);
        Ok(())
    }
}

impl CaptureApplyPublisher {
    fn finish(self, backend: anyhow::Result<()>) -> anyhow::Result<kasumi_raft::AppliedResponse> {
        backend?;
        anyhow::ensure!(!self.invalid, "invalid fixture publication attempt");
        self.response
            .ok_or_else(|| anyhow::anyhow!("fixture application did not publish"))
    }
}

mod capture_error {
    pub trait Sealed {}
    impl Sealed for anyhow::Error {}
    impl Sealed for kasumi_store::ScratchOperationFailure {}
}

/// The invocation's static error type determines the complete fixture result.
/// A typed creation failure keeps the independent captured response inline.
pub trait TestCaptureError: capture_error::Sealed + Sized {
    type Failure;
    fn finish(
        state: TestCaptureState,
        backend: std::result::Result<(), Self>,
    ) -> std::result::Result<kasumi_raft::AppliedResponse, Self::Failure>;
}

/// Only `capture_application` constructs this original synchronous sink state.
pub struct TestCaptureState(CaptureApplyPublisher);

impl TestCaptureError for anyhow::Error {
    type Failure = anyhow::Error;

    fn finish(
        state: TestCaptureState,
        backend: anyhow::Result<()>,
    ) -> anyhow::Result<kasumi_raft::AppliedResponse> {
        state.0.finish(backend)
    }
}

impl TestCaptureError for kasumi_store::ScratchOperationFailure {
    type Failure = kasumi_raft::TestPublicationFailure;

    fn finish(
        state: TestCaptureState,
        backend: std::result::Result<(), Self>,
    ) -> std::result::Result<kasumi_raft::AppliedResponse, Self::Failure> {
        match backend {
            Ok(()) => state.0.finish(Ok(())).map_err(Into::into),
            Err(Self::Operation(original)) => state.0.finish(Err(original)).map_err(Into::into),
            Err(original) => {
                let capture = kasumi_raft::TestCaptureObservation {
                    attempted: state.0.attempted,
                    invalid: state.0.invalid,
                    repeated: state.0.repeated,
                };
                Err(kasumi_raft::TestPublicationFailure::Preparation {
                    original,
                    publication: None,
                    response: state.0.response,
                    violation: capture
                        .repeated
                        .then_some(kasumi_raft::CompletionViolation::Repeated),
                    capture: Some(capture),
                })
            }
        }
    }
}

/// Run the canonical publication path with a local response-only fixture sink.
pub fn capture_application<E: TestCaptureError>(
    apply: impl FnOnce(&mut dyn kasumi_raft::ApplyPublisher) -> std::result::Result<(), E>,
) -> std::result::Result<kasumi_raft::AppliedResponse, E::Failure> {
    let mut publisher = CaptureApplyPublisher::default();
    let backend = apply(&mut publisher);
    E::finish(TestCaptureState(publisher), backend)
}

#[cfg(test)]
#[path = "capture_application_tests.rs"]
mod capture_application_tests;

// Replay requires an installed tenant audit placement and never selects one.
// These fixture entry points make the explicit local-replica-only opt-in that
// a production installer performs from configuration before bootstrap.
/// Install the local-replica-only placement that a production installer
/// selects from configuration for a production-purpose store (Standalone or
/// Serving) that has no external tenant audit destination.
pub fn install_local_replica_audit_placement(
    store: &kasumi_store::TenantStore,
) -> anyhow::Result<()> {
    let cache = Arc::new(kasumi_store::FilesystemAuditArchive::open(
        store.durable_directory()?.join("tenant-audit-archives"),
        store.persistent_disk().clone(),
    )?);
    store.install_tenant_audit_archive(cache.clone(), cache)?;
    Ok(())
}

pub async fn open_fixture(
    stores: Arc<TenantStorageSet>,
    policy: Policy,
    limits: Limits,
    audit: Arc<SecurityAudit>,
) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
    install_fixture_audit_placement(stores.application())?;
    crate::bootstrap::fixtures::open_fixture(stores, policy, limits, audit).await
}

pub async fn open_fixture_with_incarnation(
    stores: Arc<TenantStorageSet>,
    policy: Policy,
    limits: Limits,
    audit: Arc<SecurityAudit>,
    incarnation: uuid::Uuid,
) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
    install_fixture_audit_placement(stores.application())?;
    crate::bootstrap::fixtures::open_fixture_with_incarnation(
        stores,
        policy,
        limits,
        audit,
        incarnation,
    )
    .await
}

pub async fn open_fixture_replicated(
    node_id: u64,
    stores: Arc<TenantStorageSet>,
    bootstrap: &ReplicatedBootstrap,
    transport: Arc<dyn kasumi_raft::RaftTransport>,
    config: kasumi_raft::Config,
    audit: Arc<SecurityAudit>,
) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
    install_fixture_audit_placement(stores.application())?;
    crate::bootstrap::fixtures::open_fixture_replicated(
        node_id, stores, bootstrap, transport, config, audit,
    )
    .await
}

/// Deterministic clock injection for explicit NodeControl replicated fixtures.
/// This helper is absent from production builds and rejects application stores.
pub async fn open_fixture_replicated_with_epoch_clock(
    node_id: u64,
    stores: Arc<TenantStorageSet>,
    bootstrap: &ReplicatedBootstrap,
    transport: Arc<dyn kasumi_raft::RaftTransport>,
    config: kasumi_raft::Config,
    audit: Arc<SecurityAudit>,
    clock: Arc<kasumi_clock::EpochClock>,
) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
    install_fixture_audit_placement(stores.application())?;
    crate::bootstrap::fixtures::open_fixture_replicated_with_epoch_clock(
        node_id, stores, bootstrap, transport, config, audit, clock,
    )
    .await
}

/// Deliberate Raft fixture for consensus-specific tests, never a standalone
/// application opener. This helper is absent from production builds.
pub async fn open_fixture_single_voter_raft(
    stores: Arc<TenantStorageSet>,
    policy: Policy,
    limits: Limits,
    audit: Arc<SecurityAudit>,
) -> std::result::Result<Arc<Database>, crate::SnapshotFailure> {
    install_fixture_audit_placement(stores.application())?;
    crate::bootstrap::fixtures::open_fixture_single_voter_raft(stores, policy, limits, audit).await
}

/// Preserve an explicit fixture payload cap while admitting the real core and
/// its first runtime facade. An unspecified production-derived cap is unchanged.
pub fn admission_config_with_bookkeeping(
    mut config: crate::admission::AdmissionConfig,
) -> anyhow::Result<crate::admission::AdmissionConfig> {
    if let Some(payload_bytes) = config.max_inflight_bytes {
        config.max_inflight_bytes = Some(
            payload_bytes
                .checked_add(crate::admission::NodeAdmission::required_bookkeeping_bytes(
                    &config,
                )?)
                .ok_or_else(|| anyhow::anyhow!("fixture admission byte cap overflow"))?,
        );
    }
    Ok(config)
}

/// Plan one fresh core/facade and TWO fresh isolated fixture devices: one
/// persistent owner and one scratch owner. The explicit cap is the unchanged
/// operation/resident payload allowance; all eight disk metadata leases and the
/// core/facade bookkeeping are added separately. Do not use this plan for cached
/// owners or a shared physical device, and do not add bookkeeping a second time.
/// RSS limits remain explicit and unchanged; callers must provide real headroom.
pub fn isolated_disk_admission_config(
    mut config: crate::admission::AdmissionConfig,
    persistent: &kasumi_store::NodeDiskConfig,
    scratch: &kasumi_store::ScratchDiskConfig,
) -> anyhow::Result<crate::admission::AdmissionConfig> {
    let payload = config.max_inflight_bytes.ok_or_else(|| {
        anyhow::anyhow!("isolated disk fixture requires an explicit payload byte cap")
    })?;
    let mut total = payload
        .checked_add(crate::admission::NodeAdmission::required_bookkeeping_bytes(
            &config,
        )?)
        .ok_or_else(|| anyhow::anyhow!("isolated disk fixture byte cap overflow"))?;
    total = total
        .checked_add(isolated_disk_metadata_bytes(persistent, scratch)?)
        .ok_or_else(|| anyhow::anyhow!("isolated disk fixture byte cap overflow"))?;
    config.max_inflight_bytes = Some(total);
    Ok(config)
}

/// Metadata for TWO fresh isolated fixture devices only. Add this to an
/// existing canonical total cap without adding core/facade bookkeeping again.
/// All eight separately boxed leases use the actual provider's charge formula.
pub fn isolated_disk_metadata_bytes(
    persistent: &kasumi_store::NodeDiskConfig,
    scratch: &kasumi_store::ScratchDiskConfig,
) -> anyhow::Result<u64> {
    isolated_metadata_bytes(kasumi_store::NodeDisk::memory_requirements(persistent)?)?
        .checked_add(isolated_metadata_bytes(
            kasumi_store::ScratchDisk::memory_requirements(scratch)?,
        )?)
        .ok_or_else(|| anyhow::anyhow!("isolated disk fixture byte cap overflow"))
}

/// Metadata for ONE fresh isolated fixture owner/device. Each of its four
/// actual leases includes the provider allocation fee. This does not admit an
/// unused sibling disk, a runtime facade, or a shared/cached device twice.
pub fn isolated_metadata_bytes(
    required: kasumi_store::DiskMemoryRequirements,
) -> anyhow::Result<u64> {
    let mut total = 0_u64;
    for component in [
        required.owner_bytes,
        required.registry_bytes,
        required.device_bytes,
        required.registration_bytes,
    ] {
        total = total
            .checked_add(
                crate::admission::MemoryCore::required_installed_reservation_bytes(component)?,
            )
            .ok_or_else(|| anyhow::anyhow!("isolated disk fixture byte cap overflow"))?;
    }
    Ok(total)
}

/// Add only newly required physical-owner metadata to the old configured total.
/// Resolving the default uses the canonical detected host/container ceiling;
/// this does not allocate a temporary core, add bookkeeping twice, or raise RSS.
pub fn isolated_disk_config_with_metadata(
    mut config: crate::admission::AdmissionConfig,
    persistent: &kasumi_store::NodeDiskConfig,
    scratch: &kasumi_store::ScratchDiskConfig,
) -> anyhow::Result<crate::admission::AdmissionConfig> {
    config.max_inflight_bytes = Some(
        config
            .resolved_fixture_total_bytes()?
            .checked_add(isolated_disk_metadata_bytes(persistent, scratch)?)
            .ok_or_else(|| anyhow::anyhow!("isolated disk fixture byte cap overflow"))?,
    );
    config.validate()?;
    Ok(config)
}

/// Explicit sibling roots within a private directory retained by the caller.
/// Only fixture directory setup occurs here; no governor or disk is opened.
pub fn fixture_disk_configs(
    root: &std::path::Path,
) -> anyhow::Result<(
    kasumi_store::NodeDiskConfig,
    kasumi_store::ScratchDiskConfig,
)> {
    let persistent = root.join("persistent");
    kasumi_store::private_files::create_directory(&persistent)?;
    Ok((
        kasumi_store::NodeDisk::fixture_config(persistent.join("node.kv"))?,
        kasumi_store::ScratchDiskConfig {
            directory: root.join("scratch"),
            max_bytes: 256 << 30,
            min_free_bytes: 0,
            file_allocation_policy: kasumi_store::FileAllocationPolicy::new(0).unwrap(),
            native_cache_bytes: 8 << 20,
        },
    ))
}

/// Explicit fixture storage scope. The caller retains the enclosing private
/// directories and this scope through all file users and every close/reopen.
/// Disk registries intentionally retain actual owners and their metadata after
/// this value drops; dropping a fixture scope never claims those bytes are free.
pub struct FixtureStorage {
    pub admission: std::sync::Arc<crate::admission::NodeAdmission>,
    pub persistent: std::sync::Arc<kasumi_store::NodeDisk>,
    pub scratch: std::sync::Arc<kasumi_store::ScratchDisk>,
}
impl FixtureStorage {
    /// Create one fresh fixture core/facade and two fresh isolated disk devices.
    /// `config` is the original TOTAL policy, including existing bookkeeping.
    /// Only newly required disk metadata is added. Reopens reuse this scope.
    /// Like the fixture's leases, the core measures sample age in awake time.
    pub fn open(
        persistent: &kasumi_store::NodeDiskConfig,
        scratch: &kasumi_store::ScratchDiskConfig,
        config: crate::admission::AdmissionConfig,
    ) -> anyhow::Result<Self> {
        let config = isolated_disk_config_with_metadata(config, persistent, scratch)?;
        let admission = crate::admission::NodeAdmission::new_fixture(config)?;
        Self::with_admission(persistent, scratch, admission)
    }

    /// Use an explicit already-planned facade. Fixed-memory and shared-process
    /// fixtures account for their actual owners before calling this constructor.
    /// No budget, operation limit, RSS ceiling or facade identity changes here.
    pub fn with_admission(
        persistent: &kasumi_store::NodeDiskConfig,
        scratch: &kasumi_store::ScratchDiskConfig,
        admission: std::sync::Arc<crate::admission::NodeAdmission>,
    ) -> anyhow::Result<Self> {
        use kasumi_store::test_utils::retry_disk_registry;
        let memory = admission.memory().clone();
        let persistent = retry_disk_registry(|| {
            kasumi_store::NodeDisk::open_fixture(
                persistent,
                memory.clone(),
                &kasumi_store::CensusCancellation::default(),
            )
        })?;
        let scratch = retry_disk_registry(|| {
            kasumi_store::ScratchDisk::open_fixture(scratch, memory.clone())
        })?;
        Ok(Self {
            admission,
            persistent,
            scratch,
        })
    }

    #[allow(
        clippy::result_large_err,
        reason = "The fixture returns whole inline admitted native startup custody without an error-path Box."
    )]
    pub fn create_new(
        &self,
        path: impl AsRef<std::path::Path>,
        id: uuid::Uuid,
    ) -> std::result::Result<kasumi_store::NodeStore, kasumi_store::NodeStoreStartFailure> {
        kasumi_store::NodeStore::create_new(
            path,
            id,
            self.persistent.clone(),
            self.scratch.clone(),
            self.persistent.native_storage_config(),
        )
    }

    #[allow(
        clippy::result_large_err,
        reason = "The fixture returns whole inline admitted native startup custody without an error-path Box."
    )]
    pub fn open_existing(
        &self,
        path: impl AsRef<std::path::Path>,
        id: uuid::Uuid,
    ) -> std::result::Result<kasumi_store::NodeStore, kasumi_store::NodeStoreStartFailure> {
        kasumi_store::NodeStore::open_existing(
            path,
            id,
            self.persistent.clone(),
            self.scratch.clone(),
            self.persistent.native_storage_config(),
        )
    }
}

/// One coherent snapshot measures operation and resident payload charges without
/// concealing bookkeeping in the production counters or core accounting tests.
pub fn reserved_payload_bytes(admission: &crate::admission::NodeAdmission) -> u64 {
    let snapshot = admission.snapshot();
    snapshot
        .reserved_bytes
        .checked_sub(snapshot.bookkeeping_bytes)
        .expect("admission bookkeeping exceeds its total charge")
}

/// The same installed native-KV and ordinary-operation protection used by
/// production Raft owners, exposed for a fixture that exercises saturation.
pub const NATIVE_RAFT_HEADROOM_BYTES: u64 =
    crate::audit_maintenance::NodeAuditMaintenance::WORKSPACE_BYTES;

pub fn install_fixture_native_maintenance(
    database: &std::sync::Arc<crate::Database>,
    admission: &std::sync::Arc<crate::admission::NodeAdmission>,
) -> Result<()> {
    database.engine().install_audit_maintenance(admission)
}

pub trait SnapshotFixture {
    fn fixture_snapshot(
        &self,
        disk: &std::sync::Arc<kasumi_store::ScratchDisk>,
    ) -> std::result::Result<SnapshotImage, crate::SnapshotFailure>;
    fn fixture_restore(
        &self,
        candidate: &SnapshotImage,
    ) -> std::result::Result<(), crate::SnapshotFailure>;
}
impl SnapshotFixture for TenantEngine {
    fn fixture_snapshot(
        &self,
        disk: &std::sync::Arc<kasumi_store::ScratchDisk>,
    ) -> std::result::Result<SnapshotImage, crate::SnapshotFailure> {
        self.logical_snapshot(disk).map_err(Into::into)
    }
    fn fixture_restore(
        &self,
        candidate: &SnapshotImage,
    ) -> std::result::Result<(), crate::SnapshotFailure> {
        self.restore_candidate(candidate)
    }
}
pub trait SnapshotFixtureState {
    fn write_fixture(&self, writer: &mut dyn std::io::Write) -> anyhow::Result<()>;
}
impl SnapshotFixtureState for TenantState {
    fn write_fixture(&self, writer: &mut dyn std::io::Write) -> anyhow::Result<()> {
        write_candidate(self, None, None, None, None, None, writer)
    }
}
impl SnapshotFixtureState for crate::Generation {
    fn write_fixture(&self, writer: &mut dyn std::io::Write) -> anyhow::Result<()> {
        crate::snapshot_codec::write_with_resolver(
            &self.state,
            &self.receipts,
            &self.backup_bindings,
            &self.terminals,
            &self.target_resolutions,
            self.document_resolver(),
            writer,
        )
    }
}
#[derive(Clone)]
pub struct SnapshotCandidate(crate::snapshot_codec::Decoded);
impl SnapshotCandidate {
    /// Make a self-consistent alternate one-intent snapshot for substitution tests.
    pub fn alter_single_lifecycle_intent(
        &mut self,
        disk: &Arc<kasumi_store::ScratchDisk>,
        id: uuid::Uuid,
        edit: impl FnOnce(&mut kasumi_types::LifecycleIntent),
    ) -> std::result::Result<(), crate::SnapshotFailure> {
        use anyhow::Context;
        let state = &mut self.0.state;
        let control = Arc::make_mut(
            state
                .lifecycle_control
                .as_mut()
                .context("expected Control")?,
        );
        let head = control
            .intent_head
            .as_ref()
            .context("expected selected lifecycle history")?;
        if head.count != 1 {
            return Err(
                anyhow::anyhow!("substitution fixture needs a single selected intent").into(),
            );
        }
        let source = control.intent_storage().map_err(anyhow::Error::from)?;
        let original = source
            .row(head, 1, control.installation.max_state_bytes)
            .map_err(anyhow::Error::from)?;
        let mut row = *original.row.clone();
        if row.intent.request.command_id != id {
            return Err(anyhow::anyhow!("substitution identity differs").into());
        }
        edit(&mut row.intent);
        let genesis =
            kasumi_types::LifecycleIntentHead::empty(control.installation.root.control_incarnation)
                .map_err(anyhow::Error::from)?;
        let changed = crate::backup_binding::intents::advance(&genesis, &row)?;
        control.intent_head = Some(changed.clone());
        let mut builder = crate::backup_binding::Builder::new(
            disk,
            crate::backup_binding::scratch_limit(
                changed
                    .encoded_bytes
                    .checked_add(state.backup_binding_head.encoded_bytes)
                    .context("fixture scratch overflow")?,
            )?,
            &state.backup_binding_head.origin_incarnation,
        )?;
        for binding in self.0.backup_bindings.records() {
            builder.push(&binding?, state)?;
        }
        builder.push_intent(
            &row,
            state
                .lifecycle_control
                .as_deref()
                .expect("installed Control"),
            state.limits.max_lifecycle_intent_bytes,
        )?;
        self.0.backup_bindings = builder.finish(&state.backup_binding_head)?;
        self.0.backup_bindings.bind_intents(state);
        Ok(())
    }
}
impl std::ops::Deref for SnapshotCandidate {
    type Target = TenantState;
    fn deref(&self) -> &TenantState {
        &self.0.state
    }
}
impl std::ops::DerefMut for SnapshotCandidate {
    fn deref_mut(&mut self) -> &mut TenantState {
        &mut self.0.state
    }
}
impl SnapshotFixtureState for SnapshotCandidate {
    fn write_fixture(&self, writer: &mut dyn std::io::Write) -> anyhow::Result<()> {
        write_candidate(
            &self.0.state,
            Some(&self.0.receipts),
            Some(&self.0.backup_bindings),
            Some(&self.0.terminals),
            Some(&self.0.target_resolutions),
            Some(&self.0.documents),
            writer,
        )
    }
}
pub fn encode_snapshot_candidate(
    disk: &std::sync::Arc<kasumi_store::ScratchDisk>,
    state: &impl SnapshotFixtureState,
    max_bytes: u64,
) -> Result<SnapshotImage> {
    SnapshotImage::capture(disk, max_bytes, |writer| state.write_fixture(writer))
        .map_err(|error| Error::new(ErrorCode::Corruption, error.to_string()))
}
/// Authenticate the complete snapshot framing, digest and EOF before selecting
/// bytes charged by SnapshotAccounting. Staged terminal rows count toward that
/// quota even though their permanent table bodies do not occupy resident state.
/// Ordinary receipt, target-resolution and backup-binding rows retain separate
/// byte budgets. Count canonical frames, not the compact resident estimate.
pub fn snapshot_accounted_bytes(candidate: &SnapshotImage) -> Result<u64> {
    crate::snapshot_codec::inspect(&mut candidate.reader())
        .and_then(|summary| {
            summary
                .kinds
                .iter()
                .enumerate()
                .filter(|(kind, _)| !matches!(*kind, 5 | 22 | 24 | 25))
                .try_fold(64_u64, |total, (_, kind)| {
                    total
                        .checked_add(kind.framed_bytes)
                        .ok_or_else(|| anyhow::anyhow!("accounted snapshot byte overflow"))
                })
        })
        .map_err(|error| Error::new(ErrorCode::Corruption, error.to_string()))
}
pub fn decode_snapshot_candidate(
    candidate: &SnapshotImage,
) -> std::result::Result<SnapshotCandidate, crate::SnapshotFailure> {
    crate::snapshot_codec::read(candidate.disk(), &mut candidate.reader())
        .map(SnapshotCandidate)
        .map_err(Into::into)
}

// Corruption fixtures must be able to encode intentionally inconsistent heads.
// This path is feature gated and never grants publication or a storage capability.
fn write_candidate(
    state: &TenantState,
    receipts: Option<&crate::mutation_receipt::View>,
    backup_bindings: Option<&crate::backup_binding::View>,
    terminals: Option<&crate::staged_terminal::View>,
    target_resolutions: Option<&crate::target_resolution::View>,
    resolver: Option<&dyn kasumi_types::DocumentResolver>,
    writer: &mut dyn std::io::Write,
) -> anyhow::Result<()> {
    let mut encoder = crate::snapshot_codec::Encoder::new(writer)?;
    for kind in 0..21 {
        if kind == 5
            && let Some(receipts) = receipts
        {
            for row in receipts.records() {
                encoder.record(crate::snapshot_codec::Record::Receipt(Box::new(row?)))?;
            }
        }
        for record in crate::snapshot_codec::records_with_resolver(state, kind, None, resolver)? {
            encoder.record(record?)?;
        }
    }
    if let Some(terminals) = terminals {
        for row in terminals.records() {
            encoder.record(crate::snapshot_codec::Record::Terminal(Box::new(row?)))?;
        }
    }
    if let Some(target_resolutions) = target_resolutions {
        for row in target_resolutions.records() {
            encoder.record(crate::snapshot_codec::Record::TargetResolution(Box::new(
                row?,
            )))?;
        }
    }
    for record in crate::snapshot_codec::records_with_resolver(state, 23, None, resolver)? {
        encoder.record(record?)?;
    }
    if let Some(bindings) = backup_bindings {
        for row in bindings.records() {
            encoder.record(crate::snapshot_codec::Record::BackupBinding(Box::new(row?)))?;
        }
    }
    crate::snapshot_codec::write_lifecycle_history(&mut encoder, state)?;
    encoder.finish()
}

/// Lend one document from the exact captured fixture generation. A fixture must
/// carry its source owner just like production; no latest-view fallback exists.
pub fn fixture_document(
    generation: &crate::Generation,
    collection: &str,
    id: &str,
) -> anyhow::Result<kasumi_types::OwnedDocument> {
    let slot = generation
        .state
        .collections
        .get(collection)
        .and_then(|collection| collection.documents.get(id))
        .ok_or_else(|| anyhow::anyhow!("fixture document absent"))?;
    slot.load_owned_at(collection, id, generation.document_resolver())
}

/// The complete descriptor of a fixture's published document, resolving a
/// located slot through the generation's selected primary rows.
pub fn fixture_descriptor(
    generation: &crate::Generation,
    collection: &str,
    id: &str,
) -> anyhow::Result<kasumi_types::StoredDocument> {
    let slot = generation
        .state
        .collections
        .get(collection)
        .and_then(|collection| collection.documents.get(id))
        .ok_or_else(|| anyhow::anyhow!("fixture document absent"))?;
    Ok(slot
        .descriptor(collection, id, generation.document_resolver())?
        .into_owned())
}

#[cfg(test)]
mod physical_fixture_tests {
    use super::*;
    use crate::admission::{AdmissionConfig, NodeAdmission};
    use std::sync::Arc;

    #[tokio::test]
    async fn installed_metadata_preserves_the_exact_original_payload_allowance()
    -> anyhow::Result<()> {
        let directory = kasumi_store::test_utils::private_tempdir()?;
        let (persistent, scratch) = fixture_disk_configs(directory.path())?;
        let payload = 64_u64 << 20;
        let config = AdmissionConfig {
            max_inflight_bytes: Some(payload),
            ..Default::default()
        };
        let config = isolated_disk_admission_config(config, &persistent, &scratch)?;
        let admission = NodeAdmission::with_fixed_memory(config, 2 << 30, 0)?;
        let before = admission.snapshot();
        let metadata = isolated_disk_metadata_bytes(&persistent, &scratch)?;
        let storage = FixtureStorage::with_admission(&persistent, &scratch, admission.clone())?;
        let after = admission.snapshot();
        assert_eq!(
            after.reserved_bytes.checked_sub(before.reserved_bytes),
            Some(metadata)
        );
        assert_eq!(after.live_reservations - before.live_reservations, 8);
        assert_eq!(after.inflight_operations, before.inflight_operations);
        assert_eq!(after.bookkeeping_bytes, before.bookkeeping_bytes);
        let payload_lease = admission.reserve(payload, None)?;
        assert!(admission.reserve(1, None).is_err());
        drop(payload_lease);
        let path = directory.path().join("persistent/node.kv");
        let first = storage
            .create_new(&path, kasumi_store::test_utils::NODE_STORE_ID)
            .unwrap_or_else(|original| std::panic::panic_any(original));
        assert!(Arc::ptr_eq(first.persistent_disk(), &storage.persistent));
        assert!(Arc::ptr_eq(first.scratch_disk(), &storage.scratch));
        first.shutdown().await?;
        assert!(first.retire().is_retired());
        let reopened = storage
            .open_existing(&path, kasumi_store::test_utils::NODE_STORE_ID)
            .unwrap_or_else(|original| std::panic::panic_any(original));
        assert!(Arc::ptr_eq(reopened.persistent_disk(), &storage.persistent));
        assert!(admission.snapshot().reserved_bytes > after.reserved_bytes);
        reopened.shutdown().await?;
        assert!(reopened.retire().is_retired());
        assert_eq!(admission.snapshot().reserved_bytes, after.reserved_bytes);
        admission.drain_snapshot_startups().await?;
        drop(storage);
        // Installed physical owners retain their actual metadata leases after
        // public callers disappear. It is not reusable operation capacity.
        assert_eq!(admission.snapshot().resident_reserved_bytes, metadata);
        Ok(())
    }

    #[test]
    fn configured_total_planning_preserves_existing_bookkeeping_and_limits() -> anyhow::Result<()> {
        let directory = kasumi_store::test_utils::private_tempdir()?;
        let (persistent, scratch) = fixture_disk_configs(directory.path())?;
        let config = admission_config_with_bookkeeping(AdmissionConfig {
            max_inflight_bytes: Some(64 << 20),
            max_inflight_operations: 7,
            ..Default::default()
        })?;
        let old_total = config.max_inflight_bytes.unwrap();
        let planned = isolated_disk_config_with_metadata(config.clone(), &persistent, &scratch)?;
        assert_eq!(
            planned.max_inflight_bytes,
            Some(old_total + isolated_disk_metadata_bytes(&persistent, &scratch)?)
        );
        let mut unchanged = planned;
        unchanged.max_inflight_bytes = config.max_inflight_bytes;
        assert_eq!(unchanged, config);
        Ok(())
    }
}
