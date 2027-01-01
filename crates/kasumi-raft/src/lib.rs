//! Durable byte-command replication. Application outcomes are encoded in response bytes;
//! backend errors are fatal materialization failures, never replica-local rejections.

// Fresh ordinary validation errors convert into the enclosing result type.
// Incoming scratch creation custody never passes through this macro.
macro_rules! ensure_result {
    ($condition:expr, $($message:tt)+) => {
        if !$condition {
            return Err(anyhow::anyhow!($($message)+).into());
        }
    };
    ($condition:expr $(,)?) => {
        if !$condition {
            return Err(anyhow::anyhow!(
                concat!("Condition failed: `", stringify!($condition), "`")
            ).into());
        }
    };
}
pub(crate) use ensure_result;

#[cfg(any(test, feature = "test-utils"))]
pub mod test_utils;

mod selected_application;
pub use selected_application::{
    ApplicationBoundaryRef, ApplicationSelectionMode, PreparedOrdinarySourceEnvelope,
    PreparedSelectionPlan, SelectedApplicationPosition, SelectedAppliedRef, SelectedSnapshotRef,
    SelectionFailure, SelectionReadIdentity, SelectionWorkspace, selected_application_at,
    selected_application_at_planned, selected_application_at_prepared, with_published_snapshot_at,
};

/// Fixed canonical cursor read specification for the test-only primary
/// predecessor check. This provides bounds, not a decoded proof or authority.
#[cfg(any(test, feature = "test-utils"))]
pub const fn primary_applied_cursor_read_spec_for_test() -> (&'static str, &'static [u8], usize) {
    PreparedSelectionPlan::applied_cursor_read_spec()
}

mod apply_completion;
pub use apply_completion::{
    CompletionAction, CompletionActionFailureIdentity, CompletionBinding, CompletionCallError,
    CompletionCustody, CompletionFinalization, CompletionIdentity, CompletionInvocation,
    CompletionSettleError, CompletionVerdict,
};
mod apply_failure;
pub use apply_failure::completion::{
    ApplyObservationRef, CompletionViolation, OrdinaryApplyReport, ReportBusy, RetainedApplyReport,
};
mod accepted_input;
mod replay_input;
pub use accepted_input::{
    AdmittedApplicationInput, ApplicationInputInstall, ApplicationInputLoan,
    ApplicationInputPermit, ApplicationInputRequirements, InputBindingError,
    MutationChangeTreeRetention,
};
mod application_payload;
mod apply_publication;
mod command;
pub use application_payload::{ApplicationPayload, ApplicationProposal};
pub use apply_publication::{
    AppliedInput, ApplyPublisher, JointPublicationReceipt, PublicationChallenge,
    PublicationExpectation, PublicationExpectationError, PublishCallError, SelectionPreparer,
};
#[cfg(any(test, feature = "test-utils"))]
pub use apply_publication::{
    ApplyRefusalStage, TestCaptureObservation, TestPublicationError, TestPublicationFailure,
    TestPublicationState, with_application_publisher_bound_for_test,
    with_application_publisher_bound_observed_for_test, with_application_publisher_for_test,
};
pub mod capacity_refusal;
mod control;
mod entry;
pub use entry::Entry;
mod failure_class;
pub use failure_class::raft_failure_class;
#[cfg(test)]
mod custody_capacity_tests;
mod custody_command;
mod custody_group;
mod custody_machine;
mod custody_records;
mod custody_snapshot_storage;
mod custody_state;
mod custody_tables;
mod domains;
#[cfg(any(test, feature = "test-utils"))]
pub mod historical_test_utils;
mod initialization_association;
#[cfg(any(test, feature = "test-utils"))]
pub use initialization_association::verify_initialization_association_storage_negatives;
pub use initialization_association::{
    CommittedInitializationAssociation, read_initialization_association,
};
mod lifetime;
mod local;
#[cfg(any(test, feature = "test-utils"))]
pub use local::JoinedAppendCounts;
pub mod member_catalog;
mod network;
mod quorum;
mod scratch_failure_inventory;
mod snapshot_buffer;
mod snapshot_codec;
mod snapshot_custody;
mod snapshot_state;
mod startup_owner;
#[cfg(test)]
mod startup_owner_tests;
#[cfg(any(test, feature = "test-utils"))]
pub mod startup_test_utils;
mod storage;
mod timing;
mod write_diagnostics;
mod write_errors;

use anyhow::{Context, Result};
pub use command::{
    MAX_RETIREMENT_SEED_BYTES, RaftCommand, RetirementLogSeed, RetirementReplayState,
};
pub use control::{
    AppliedEntryContext, CommittedRetirementSeed, ControlLog, TARGET_PREBIND_KEY,
    TARGET_PREBIND_NAMESPACE, TargetFirstMembershipHistory, TargetFirstMembershipPrebind,
    initial_storage_identity, read_target_first_membership_history,
    read_target_first_membership_prebind,
};
pub use custody_command::{CustodyCommand, MAX_CUSTODY_COMMAND_BYTES};
pub use custody_group::{CustodyRaftGroup, CustodyView};
use ensure_result as ensure;
use kasumi_store::{ScratchOperationFailure, TenantStorageSet};
use lifetime::StorageDrain;
pub use network::{
    InProcessRouter, RaftTransport, ReadIndexError, ReadIndexResponse, RpcPayloadTooLarge,
    RpcRequest, RpcResponse, dispatch_rpc,
};
#[cfg(any(test, feature = "test-utils"))]
pub use openraft::error::Fatal as RaftFatal;
pub use openraft::{
    BasicNode, Config, LogId, MembershipObserver, RaftMetrics, SnapshotMeta, SnapshotPolicy,
    StoredMembership,
};
pub use snapshot_buffer::{
    ApplicationSourceBinding, ApplicationSourceCustody, LOCAL_SNAPSHOT_BUFFER_CELLS,
    SNAPSHOT_BUFFER_SLOTS, SnapshotBuffer, SnapshotBufferOwner,
};
pub use snapshot_state::RetiredSnapshotState;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
#[cfg(any(test, feature = "test-utils"))]
pub use storage::received_application_snapshot_for_test;
pub use storage::{
    LogStore, StateMachine, recovery_snapshot_backend, recovery_snapshot_backend_while,
    recovery_snapshot_bytes,
};
pub use timing::server_config;
pub use write_errors::{
    LocalAppendCapacityDenied, PostCommitAccessLost, is_application_write_capacity_denied,
    is_application_write_redirect, is_post_commit_access_loss,
};

#[derive(Clone, Debug)]
pub struct RaftLimits {
    pub max_snapshot_bytes: u64,
}
impl Default for RaftLimits {
    fn default() -> Self {
        Self {
            max_snapshot_bytes: 64 << 30,
        }
    }
}

/// Operational settings and capacity for either a serving or custody group.
#[derive(Clone, Debug, Default)]
pub struct RaftGroupConfig {
    pub raft: Config,
    pub limits: RaftLimits,
}

openraft::declare_raft_types!(
    pub TypeConfig:
        D = RaftCommand,
        Entry = Entry<TypeConfig>,
        R = Vec<u8>,
        NodeId = u64,
        Node = BasicNode,
        SnapshotData = SnapshotBuffer,
);

pub type Raft = openraft::Raft<TypeConfig>;

/// Trusted state-machine output. It has no wire deserializer and does not mint
/// a current administrative proof. The adapter validates terminal metadata
/// against the exact committed seed before recording an immutable boundary.
pub struct AppliedResponse {
    pub data: Vec<u8>,
    pub retirement: Option<kasumi_types::RetirementReceipt>,
}
impl AppliedResponse {
    pub fn application(data: Vec<u8>) -> Self {
        Self {
            data,
            retirement: None,
        }
    }
}

type SnapshotWriter = dyn Fn(&mut dyn std::io::Write) -> std::result::Result<(), ScratchOperationFailure>
    + Send
    + Sync;
type CheckpointWrites =
    dyn Fn(&SnapshotRestoreContext) -> Result<Vec<kasumi_store::WriteOp>> + Send + Sync;

enum StreamingCapture {
    Disabled,
    LocalOnly,
    Enabled,
}

/// Immutable logical roots captured at one applied position. Materialization
/// occurs after releasing the applied-state lock and can overlap new commits.
pub struct CapturedSnapshot {
    pub retirement: Option<RetiredSnapshotState>,
    writer: Box<SnapshotWriter>,
    streaming: StreamingCapture,
    checkpoint_writes: Box<CheckpointWrites>,
}
impl CapturedSnapshot {
    pub fn new(
        retirement: Option<RetiredSnapshotState>,
        writer: impl Fn(&mut dyn std::io::Write) -> std::result::Result<(), ScratchOperationFailure>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            retirement,
            writer: Box::new(writer),
            streaming: StreamingCapture::Disabled,
            checkpoint_writes: Box::new(|_| Ok(Vec::new())),
        }
    }
    /// Opt in only for immutable, replayable standalone generations. The
    /// producer may run twice, and its length and both digests must match.
    pub fn with_streaming_local_capture(mut self) -> Self {
        self.streaming = StreamingCapture::LocalOnly;
        self
    }
    /// Permit two identical passes when staging a local or transferable
    /// snapshot. A transferable capture must embed every required dependency.
    pub fn with_streaming_capture(mut self) -> Self {
        self.streaming = StreamingCapture::Enabled;
        self
    }
    fn streams(&self, local: bool) -> bool {
        match self.streaming {
            StreamingCapture::Disabled => false,
            StreamingCapture::LocalOnly => local,
            StreamingCapture::Enabled => true,
        }
    }
    pub fn with_checkpoint_writes(
        mut self,
        writes: impl Fn(&SnapshotRestoreContext) -> Result<Vec<kasumi_store::WriteOp>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.checkpoint_writes = Box::new(writes);
        self
    }
    pub(crate) fn checkpoint_writes(
        &self,
        context: &SnapshotRestoreContext,
    ) -> Result<Vec<kasumi_store::WriteOp>> {
        (self.checkpoint_writes)(context)
    }
    pub fn write(
        &self,
        writer: &mut dyn std::io::Write,
    ) -> std::result::Result<(), ScratchOperationFailure> {
        (self.writer)(writer)
    }
}

/// Only the Raft adapter may call mutation methods after the group starts.
/// Application effects publish through the adapter's synchronous callback;
/// business rejections belong in the committed response bytes.
/// Validated backend state held unpublished while Raft durably installs its
/// encrypted tables and the matching snapshot/applied cursor. The borrowed
/// lifetime keeps the backend's mutation lock and tracked storage owner alive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotRestoreMode {
    Reopen,
    Install,
}
/// Authenticated enclosing position supplied by the Raft adapter. Reopen selects
/// an existing checkpoint namespace; installation prepares a new atomic binding.
pub struct SnapshotRestoreContext {
    pub mode: SnapshotRestoreMode,
    pub backend_sha256: String,
    pub meta: openraft::SnapshotMeta<u64, BasicNode>,
}
impl SnapshotRestoreContext {
    pub fn checkpoint_sha256(&self) -> Result<String> {
        use sha2::Digest;
        ensure!(
            kasumi_types::is_sha256_hex(&self.backend_sha256),
            "invalid backend snapshot digest"
        );
        Ok(hex::encode(sha2::Sha256::digest(serde_json::to_vec(&(
            "kasumi.backend-checkpoint.v1",
            &self.backend_sha256,
            &self.meta.last_log_id,
            &self.meta.last_membership,
        ))?)))
    }
}

pub trait PreparedStateMachineRestore {
    fn retirement(&self) -> Option<RetiredSnapshotState>;
    /// Durably write, in bounded batches before durable publication, every
    /// generation and row the restored state names. No published state may
    /// name them first, so a failure here or before publication leaves the
    /// previous snapshot intact.
    fn stage_application(&self) -> Result<()> {
        Ok(())
    }
    /// Fixed-size writes, including generation selections, that commit with
    /// the custody selection and applied cursor in one paired transaction.
    /// Valid only after `stage_application` succeeds.
    fn application_writes(&self) -> &[kasumi_store::WriteOp];
    /// Called only after durable publication succeeds. A release failure seals
    /// the replica; restart must recover the already committed snapshot exactly.
    fn publish(self: Box<Self>) -> Result<()>;
}

pub trait StateMachineBackend: Send + Sync + 'static {
    /// Prepare under the backend's mutation guard, commit exactly once, then
    /// release the prepared generation only after the callback succeeds. Keep
    /// the guard through that release. Metadata commits an empty response without
    /// retirement; its application writes use the same publication boundary.
    /// Outer errors fence this replica.
    fn apply_with_publisher(
        &self,
        position: &AppliedEntryContext,
        input: AppliedInput<'_>,
        publisher: &mut dyn ApplyPublisher,
    ) -> std::result::Result<(), ScratchOperationFailure>;
    /// Whether [`Self::apply_group_with_publisher`] can apply a standalone
    /// group of ordinary application entries.
    fn supports_group_apply(&self) -> bool {
        false
    }
    /// Apply `inputs`, the commands of consecutive ordinary application
    /// entries at `positions`, exactly as applying them one by one would, and
    /// publish their combined effects with one `commit` at the last position.
    /// Its response is [`encode_group_responses`] of each entry's own response,
    /// in order. Outer errors fence this replica, as one entry's do.
    fn apply_group_with_publisher(
        &self,
        positions: &[AppliedEntryContext],
        inputs: &[&[u8]],
        publisher: &mut dyn ApplyPublisher,
    ) -> std::result::Result<(), ScratchOperationFailure> {
        let _ = (positions, inputs, publisher);
        Err(anyhow::anyhow!("state machine does not apply groups").into())
    }
    fn capture_snapshot(&self) -> std::result::Result<CapturedSnapshot, ScratchOperationFailure>;
    /// The snapshot a standalone (`local-v1`) group stores for its own reopen only.
    /// It may reference immutable dependencies this node already retains instead of
    /// embedding them, so it must never be installed on another replica. Defaults to
    /// the transportable snapshot.
    fn capture_local_snapshot(
        &self,
    ) -> std::result::Result<CapturedSnapshot, ScratchOperationFailure> {
        self.capture_snapshot()
    }
    fn snapshot(
        &self,
        writer: &mut dyn std::io::Write,
    ) -> std::result::Result<Option<RetiredSnapshotState>, ScratchOperationFailure> {
        let captured = self.capture_snapshot()?;
        captured.write(writer)?;
        Ok(captured.retirement)
    }
    /// Validate the complete logical snapshot without modifying published state.
    /// Called before durable installation; malformed snapshots must never replace
    /// the last recoverable durable snapshot.
    fn validate_snapshot(
        &self,
        bytes: &mut dyn std::io::Read,
    ) -> std::result::Result<Option<RetiredSnapshotState>, ScratchOperationFailure>;
    /// Bind a pre-metered original restore to the same immutable bytes.
    fn verify_reopen_image(
        &self,
        _image: Option<&kasumi_store::SnapshotImage>,
    ) -> anyhow::Result<()> {
        Ok(())
    }
    fn prepare_restore<'a>(
        &'a self,
        context: &SnapshotRestoreContext,
        bytes: &mut dyn std::io::Read,
    ) -> std::result::Result<Box<dyn PreparedStateMachineRestore + 'a>, ScratchOperationFailure>;
    /// Install from the verified immutable backend image. The caller owns
    /// its final close. A prepared restore may borrow the backing through
    /// staging, but must release all aliases by successful stage_application
    /// or when dropped, before the caller closes it and publishes.
    fn prepare_restore_image<'a>(
        &'a self,
        context: &SnapshotRestoreContext,
        image: &kasumi_store::SnapshotImage,
    ) -> std::result::Result<Box<dyn PreparedStateMachineRestore + 'a>, ScratchOperationFailure>
    {
        self.prepare_restore(context, &mut image.reader())
    }
    /// Whether this backend's durably selected state always sits exactly at
    /// the custody applied cursor: every effect publishes with that cursor and
    /// every restore selects its generation with it. Reopen then resumes after
    /// the durable cursor and never restores the older published snapshot over
    /// newer selected state. The default rebuilds resident state from the
    /// snapshot and replays the log after the snapshot's position.
    fn resumes_durable_selection(&self) -> bool {
        false
    }
    /// Irreversibly evict resident application material before publishing an
    /// installed closed custody snapshot. This cannot grant data access.
    fn close_application(&self);
}

/// The response of a group apply: each entry's own response, in order, each
/// prefixed by its length as a big-endian `u32`.
pub fn encode_group_responses(responses: &[Vec<u8>]) -> Result<Vec<u8>> {
    let bytes = responses.iter().try_fold(0usize, |bytes, response| {
        bytes.checked_add(4)?.checked_add(response.len())
    });
    let mut encoded = Vec::new();
    encoded.try_reserve_exact(bytes.context("group response size overflow")?)?;
    for response in responses {
        let length = u32::try_from(response.len()).context("group member response too large")?;
        encoded.extend_from_slice(&length.to_be_bytes());
        encoded.extend_from_slice(response);
    }
    Ok(encoded)
}

/// Split a group apply's response into its `count` entry responses.
pub fn decode_group_responses(mut encoded: &[u8], count: usize) -> Result<Vec<Vec<u8>>> {
    let mut responses = Vec::with_capacity(count);
    for _ in 0..count {
        let (length, rest) = encoded
            .split_first_chunk::<4>()
            .context("group response truncated")?;
        let length = usize::try_from(u32::from_be_bytes(*length))?;
        ensure!(rest.len() >= length, "group response truncated");
        let (response, rest) = rest.split_at(length);
        responses.push(response.to_vec());
        encoded = rest;
    }
    ensure!(encoded.is_empty(), "group response has trailing bytes");
    Ok(responses)
}

/// The membership a readiness probe certifies for the local node, in addition
/// to a leader-confirmed observation of an applied, nonjoint configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadinessRole {
    /// The local node votes; `Some` also requires exactly this voter set.
    Voter(Option<BTreeSet<u64>>),
    /// The local node is a Control group voter or learner.
    ControlMember,
}

/// Installed readiness callers still name the expected voter set directly.
/// This maps them to the voter role until they select `ControlMember`.
impl From<Option<BTreeSet<u64>>> for ReadinessRole {
    fn from(expected_voters: Option<BTreeSet<u64>>) -> Self {
        Self::Voter(expected_voters)
    }
}

/// One readiness observation stays below the installed probe's one-second
/// diagnostic timeout, so a lost quorum is reported as unhealthy, not stalled.
const READINESS_OBSERVATION_DEADLINE: Duration = Duration::from_millis(750);

#[derive(Clone)]
pub struct RaftGroup {
    raft: Option<Raft>,
    local: Option<Arc<local::LocalGroup<StateMachine>>>,
    id: u64,
    group: String,
    transport: Option<Arc<dyn RaftTransport>>,
    machine_failed: Arc<AtomicBool>,
    storage_drain: StorageDrain,
    proposal_storage_lease: Weak<lifetime::StorageLease>,
    snapshot_buffers: Arc<SnapshotBufferOwner>,
    shutdown_report: Arc<tokio::sync::Mutex<kasumi_types::drain::DrainReport>>,
    store: Arc<TenantStorageSet>,
    ownership: Arc<AtomicBool>,
}

// NodeStore holds an exclusive OS file lock and returns one TenantStore per tenant.
// Keep this claim alive in the backend too: dropping a public handle does not
// prove that OpenRaft's background tasks have stopped using its durable store.
static LIVE_GROUPS: LazyLock<Mutex<HashMap<usize, Weak<AtomicBool>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct OwnedBackend {
    inner: Arc<dyn StateMachineBackend>,
    _ownership: Arc<AtomicBool>,
}
impl StateMachineBackend for OwnedBackend {
    fn close_application(&self) {
        self.inner.close_application();
    }
    fn apply_with_publisher(
        &self,
        position: &AppliedEntryContext,
        input: AppliedInput<'_>,
        publisher: &mut dyn ApplyPublisher,
    ) -> std::result::Result<(), ScratchOperationFailure> {
        self.inner.apply_with_publisher(position, input, publisher)
    }
    fn supports_group_apply(&self) -> bool {
        self.inner.supports_group_apply()
    }
    fn apply_group_with_publisher(
        &self,
        positions: &[AppliedEntryContext],
        inputs: &[&[u8]],
        publisher: &mut dyn ApplyPublisher,
    ) -> std::result::Result<(), ScratchOperationFailure> {
        self.inner
            .apply_group_with_publisher(positions, inputs, publisher)
    }
    fn capture_snapshot(&self) -> std::result::Result<CapturedSnapshot, ScratchOperationFailure> {
        self.inner.capture_snapshot()
    }
    fn capture_local_snapshot(
        &self,
    ) -> std::result::Result<CapturedSnapshot, ScratchOperationFailure> {
        self.inner.capture_local_snapshot()
    }
    fn validate_snapshot(
        &self,
        bytes: &mut dyn std::io::Read,
    ) -> std::result::Result<Option<RetiredSnapshotState>, ScratchOperationFailure> {
        self.inner.validate_snapshot(bytes)
    }
    fn verify_reopen_image(
        &self,
        image: Option<&kasumi_store::SnapshotImage>,
    ) -> anyhow::Result<()> {
        self.inner.verify_reopen_image(image)
    }
    fn prepare_restore<'a>(
        &'a self,
        context: &SnapshotRestoreContext,
        bytes: &mut dyn std::io::Read,
    ) -> std::result::Result<Box<dyn PreparedStateMachineRestore + 'a>, ScratchOperationFailure>
    {
        self.inner.prepare_restore(context, bytes)
    }
    fn prepare_restore_image<'a>(
        &'a self,
        context: &SnapshotRestoreContext,
        image: &kasumi_store::SnapshotImage,
    ) -> std::result::Result<Box<dyn PreparedStateMachineRestore + 'a>, ScratchOperationFailure>
    {
        self.inner.prepare_restore_image(context, image)
    }
    fn resumes_durable_selection(&self) -> bool {
        self.inner.resumes_durable_selection()
    }
}

fn claim_store(store: &Arc<TenantStorageSet>) -> Result<Arc<AtomicBool>> {
    claim_custody(store.custody())
}

fn claim_custody(store: &kasumi_store::CustodyStore) -> Result<Arc<AtomicBool>> {
    let mut groups = LIVE_GROUPS
        .lock()
        .map_err(|_| anyhow::anyhow!("group ownership unavailable"))?;
    groups.retain(|_, owner| owner.strong_count() > 0);
    let key = Arc::as_ptr(store.store()) as usize;
    ensure!(
        !groups
            .get(&key)
            .and_then(Weak::upgrade)
            .is_some_and(|owner| owner.load(Ordering::Acquire)),
        "tenant store already has a live execution group; shut it down before reopening"
    );
    let owner = Arc::new(AtomicBool::new(true));
    groups.insert(key, Arc::downgrade(&owner));
    Ok(owner)
}

async fn failed_startup(
    error: ScratchOperationFailure,
    snapshot_buffers: &Arc<SnapshotBufferOwner>,
    storage_drain: &StorageDrain,
) -> ScratchOperationFailure {
    snapshot_buffers.seal_application_source_consumers();
    let (startup, preparation) = match error {
        ScratchOperationFailure::Operation(original) => {
            (snapshot_buffers.record_startup_error(original), None)
        }
        original @ (ScratchOperationFailure::Creation(_)
        | ScratchOperationFailure::AdmissionRefused(_)) => (
            snapshot_buffers.record_startup_preparation(&original),
            Some(original),
        ),
    };
    let mut report = kasumi_types::drain::DrainReport::default();
    report.merge(&startup);
    let startup_unresolved =
        (startup.completion() == kasumi_types::drain::DrainCompletion::Retained).then_some(startup);
    let mut buffer_unresolved = None;
    if let Err(failure) = snapshot_buffers.drain_buffers().await {
        report.merge(&failure);
        if failure.completion() == kasumi_types::drain::DrainCompletion::Retained {
            buffer_unresolved = Some(failure);
        }
    }
    storage_drain.wait().await;
    // A canceled apply waiter can leave a worker that records its failure late.
    if let Err(failure) = snapshot_buffers.drain_buffers().await {
        report.merge(&failure);
        if failure.completion() == kasumi_types::drain::DrainCompletion::Retained {
            buffer_unresolved = Some(failure);
        }
    }
    let mut source_unresolved = None;
    if let Err(failure) = snapshot_buffers.drain_application_sources().await {
        report.merge(&failure);
        if failure.completion() == kasumi_types::drain::DrainCompletion::Retained {
            source_unresolved = Some(failure);
        }
    }
    let buffer_unresolved = snapshot_buffers
        .finish_failed_buffer_drain(buffer_unresolved, &mut report)
        .await;
    let unresolved = startup_unresolved
        .or(source_unresolved)
        .or(buffer_unresolved);
    if unresolved.is_none() {
        snapshot_buffers.release_group_ownership();
    }
    let diagnostic = report
        .outcome(unresolved)
        .expect_err("startup error retained");
    match preparation {
        Some(original) => original,
        None => ScratchOperationFailure::Operation(diagnostic.into()),
    }
}

impl RaftGroup {
    /// Opens existing durable state without changing membership. `Raft::new`
    /// replays through the persisted committed cursor before returning.
    pub async fn open(
        id: u64,
        group: String,
        store: Arc<TenantStorageSet>,
        backend: Arc<dyn StateMachineBackend>,
        transport: Arc<dyn RaftTransport>,
        config: RaftGroupConfig,
        snapshot_buffers: Arc<SnapshotBufferOwner>,
    ) -> Result<Self, ScratchOperationFailure> {
        let owner = snapshot_buffers.clone();
        match owner
            .start(async move {
                Self::open_inner(
                    id,
                    group,
                    store,
                    backend,
                    transport,
                    config,
                    snapshot_buffers,
                    None,
                )
                .await
                .map(startup_owner::StartedGroup::Serving)
            })
            .await?
        {
            startup_owner::StartedGroup::Serving(group) => Ok(group),
            _ => unreachable!("serving startup result"),
        }
    }

    /// The first target startup must supply an expectation freshly derived
    /// from its authenticated journal and signed Control originals. The local
    /// custody row is compared before `Raft::new` can replay or apply entries.
    /// This check grants no child, issuer lease, or historical outcome.
    #[allow(clippy::too_many_arguments)]
    pub async fn open_target_prebound(
        id: u64,
        group: String,
        store: Arc<TenantStorageSet>,
        backend: Arc<dyn StateMachineBackend>,
        transport: Arc<dyn RaftTransport>,
        config: RaftGroupConfig,
        snapshot_buffers: Arc<SnapshotBufferOwner>,
        expected: TargetFirstMembershipPrebind,
    ) -> Result<Self, ScratchOperationFailure> {
        let owner = snapshot_buffers.clone();
        match owner
            .start(async move {
                Self::open_inner(
                    id,
                    group,
                    store,
                    backend,
                    transport,
                    config,
                    snapshot_buffers,
                    Some(expected),
                )
                .await
                .map(startup_owner::StartedGroup::Serving)
            })
            .await?
        {
            startup_owner::StartedGroup::Serving(group) => Ok(group),
            _ => unreachable!("serving startup result"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn open_inner(
        id: u64,
        group: String,
        store: Arc<TenantStorageSet>,
        backend: Arc<dyn StateMachineBackend>,
        transport: Arc<dyn RaftTransport>,
        config: RaftGroupConfig,
        snapshot_buffers: Arc<SnapshotBufferOwner>,
        target_prebind: Option<TargetFirstMembershipPrebind>,
    ) -> Result<Self, ScratchOperationFailure> {
        let RaftGroupConfig {
            raft: mut config,
            limits,
        } = config;
        ensure!(
            limits.max_snapshot_bytes > 0,
            "snapshot limit must be positive"
        );
        config.cluster_name = group.clone();
        let config = Arc::new(config.validate().map_err(anyhow::Error::from)?);
        if let Some(expected) = &target_prebind {
            ensure!(
                expected.node.node_id == id && expected.group == group,
                "target Raft prebind startup node or group differs"
            );
            read_target_first_membership_prebind(&store, expected)?;
        }
        let ownership = claim_store(&store)?;
        snapshot_buffers
            .bind_group_ownership(ownership.clone(), store.custody().store().clone())?;
        let backend = Arc::new(OwnedBackend {
            inner: backend,
            _ownership: ownership.clone(),
        });
        let (storage_drain, lease) = StorageDrain::new();
        let opened = async {
            let log = LogStore::open_tracked(store.clone(), id, lease.clone()).await?;
            log.bind_group(group.clone())
                .await
                .map_err(anyhow::Error::from)?;
            let machine = StateMachine::open_tracked(
                store.clone(),
                backend,
                limits,
                lease.clone(),
                snapshot_buffers.clone(),
            )
            .await?;
            let machine_failed = machine.failure_flag();
            let raft = Raft::new(
                id,
                config,
                network::NetworkFactory::new(id, group.clone(), transport.clone()),
                log,
                machine,
            )
            .await
            .map_err(anyhow::Error::from)?;
            Ok::<_, ScratchOperationFailure>((raft, machine_failed))
        }
        .await;
        let proposal_storage_lease = Arc::downgrade(&lease);
        drop(lease);
        let (raft, machine_failed) = match opened {
            Ok(value) => value,
            Err(error) => {
                return Err(failed_startup(error, &snapshot_buffers, &storage_drain).await);
            }
        };
        Ok(Self {
            raft: Some(raft),
            local: None,
            id,
            group,
            transport: Some(transport),
            machine_failed,
            storage_drain,
            proposal_storage_lease,
            snapshot_buffers,
            shutdown_report: Default::default(),
            store,
            ownership,
        })
    }

    /// Opens a durable standalone writer, with no Raft runtime or elections.
    /// Existing one-voter journals remain readable; clustered state is rejected.
    pub async fn local(
        id: u64,
        group: String,
        store: Arc<TenantStorageSet>,
        backend: Arc<dyn StateMachineBackend>,
        snapshot_buffers: Arc<SnapshotBufferOwner>,
    ) -> Result<Self, ScratchOperationFailure> {
        let owner = snapshot_buffers.clone();
        match owner
            .start(async move {
                Self::local_inner(id, group, store, backend, snapshot_buffers)
                    .await
                    .map(startup_owner::StartedGroup::Serving)
            })
            .await?
        {
            startup_owner::StartedGroup::Serving(group) => Ok(group),
            _ => unreachable!("local startup result"),
        }
    }

    async fn local_inner(
        id: u64,
        group: String,
        store: Arc<TenantStorageSet>,
        backend: Arc<dyn StateMachineBackend>,
        snapshot_buffers: Arc<SnapshotBufferOwner>,
    ) -> Result<Self, ScratchOperationFailure> {
        if let Some(binding) = store.deployment_binding()? {
            ensure!(
                binding.as_bytes() == b"local-v1",
                "replicated deployment cannot open in standalone mode"
            );
        }
        if let Some(first) = control::first_applied_membership(store.custody().store())?
            && let control::HeaderPayload::Membership(membership) = &first.header.payload
        {
            local::check_membership(membership, id)?;
        }
        let ownership = claim_store(&store)?;
        snapshot_buffers
            .bind_group_ownership(ownership.clone(), store.custody().store().clone())?;
        let backend = Arc::new(OwnedBackend {
            inner: backend,
            _ownership: ownership.clone(),
        });
        let (storage_drain, lease) = StorageDrain::new();
        let opened = async {
            let log = LogStore::open_tracked(store.clone(), id, lease.clone()).await?;
            log.bind_group(group.clone())
                .await
                .map_err(anyhow::Error::from)?;
            let machine = StateMachine::open_tracked(
                store.clone(),
                backend,
                RaftLimits::default(),
                lease.clone(),
                snapshot_buffers.clone(),
            )
            .await?
            // Standalone storage never sends a snapshot to another replica.
            .with_local_snapshots();
            let machine_failed = machine.failure_flag();
            #[cfg(any(test, feature = "test-utils"))]
            {
                let gate = snapshot_buffers.local_startup_gate.lock().unwrap().take();
                if let Some(gate) = gate {
                    gate.pause(&ownership).await?;
                }
            }
            let local =
                local::LocalGroup::open(id, &group, log, machine, machine_failed.clone()).await?;
            Ok::<_, ScratchOperationFailure>((local, machine_failed))
        }
        .await;
        let proposal_storage_lease = Arc::downgrade(&lease);
        drop(lease);
        let (local, machine_failed) = match opened {
            Ok(value) => value,
            Err(error) => {
                return Err(failed_startup(error, &snapshot_buffers, &storage_drain).await);
            }
        };
        let instance = Self {
            raft: None,
            local: Some(Arc::new(local)),
            id,
            group,
            transport: None,
            machine_failed,
            storage_drain,
            proposal_storage_lease,
            snapshot_buffers,
            shutdown_report: Default::default(),
            store,
            ownership,
        };
        Ok(instance)
    }

    /// Borrow this group's actual retained apply report without draining or
    /// releasing custody. `Ok(None)` means no terminal failure is latched at
    /// this observation; `ReportBusy` means inspection is temporarily busy.
    /// Neither result proves that apply or shutdown has completed.
    ///
    /// The synchronous callback must not wait for the failed worker or drain.
    /// See [`SnapshotBufferOwner::try_with_retained_apply_report`] for the
    /// borrowed-report and original-outcome ownership contract.
    pub fn try_with_retained_apply_report<R>(
        &self,
        inspect: impl for<'a> FnOnce(RetainedApplyReport<'a>) -> R,
    ) -> std::result::Result<Option<R>, ReportBusy> {
        self.snapshot_buffers
            .try_with_retained_apply_report(inspect)
    }

    /// Recover this installed group's retirement with its existing prepaid
    /// constructor seat. An initial admission original stays in that seat even
    /// when a shutdown adapter returns only a foreign diagnostic marker.
    pub fn recover_retired_custody(
        &self,
        custody: &Arc<kasumi_store::CustodyStore>,
    ) -> Result<bool, ScratchOperationFailure> {
        let guard = self.snapshot_buffers.scratch_failure_guard()?;
        guard.capture_result((|| {
            let control = ControlLog::installed(custody.clone())?
                .ok_or_else(|| anyhow::anyhow!("installed custody identity absent"))?;
            control.recover_retired()
        })())
    }

    /// Borrow an original initial admission diagnostic held by this group's
    /// prepaid inventory. This facade carries no native disposal authority.
    pub fn retained_scratch_admission(
        &self,
        index: usize,
    ) -> Option<kasumi_store::ScratchCreationFailure> {
        self.snapshot_buffers.retained_scratch_admission(index)
    }

    pub fn scratch_admission_capacity(&self) -> usize {
        self.snapshot_buffers.scratch_admission_capacity()
    }

    /// The consensus handle for replicated groups. Standalone groups do not
    /// construct one; use mode-neutral group operations for serving code.
    pub fn raft(&self) -> &Raft {
        self.raft
            .as_ref()
            .expect("standalone groups have no Raft runtime")
    }

    pub fn try_raft(&self) -> Option<&Raft> {
        self.raft.as_ref()
    }

    pub fn is_local(&self) -> bool {
        self.local.is_some()
    }

    pub fn node_id(&self) -> u64 {
        self.id
    }

    pub fn current_term(&self) -> u64 {
        match &self.local {
            Some(local) => local.current_term(),
            None => self.raft().metrics().borrow().current_term,
        }
    }

    #[cfg(any(test, feature = "test-utils"))]
    pub fn fixture_local_before_apply(&self, hook: Box<dyn FnOnce() + Send>) -> Result<()> {
        self.local
            .as_ref()
            .context("fixture hook requires standalone mode")?
            .fixture_before_apply(hook)
    }

    /// Runs once on the blocking apply worker inside this group's next entry
    /// publication, after the worker's own access preflight and immediately
    /// before the entry sink's access check. Standalone and replicated alike.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn fixture_before_entry_sink_access(&self, hook: Box<dyn FnOnce() + Send>) -> Result<()> {
        apply_publication::install_entry_sink_access_hook(self.store.application(), hook)
    }

    /// Runs once inside the next standalone snapshot task, after its capture
    /// and before its build.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn fixture_local_before_snapshot(&self, hook: Box<dyn FnOnce() + Send>) -> Result<()> {
        self.local
            .as_ref()
            .context("fixture hook requires standalone mode")?
            .fixture_before_snapshot(hook)
    }

    /// This standalone writer's joined appends by outcome since it opened.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn fixture_local_joined_appends(&self) -> Result<JoinedAppendCounts> {
        Ok(self
            .local
            .as_ref()
            .context("joined appends require a standalone group")?
            .joined_appends())
    }

    /// Entries the standalone writer appends between periodic snapshots.
    #[cfg(any(test, feature = "test-utils"))]
    pub async fn fixture_local_snapshot_interval(&self, entries: u64) -> Result<()> {
        self.local
            .as_ref()
            .context("fixture hook requires standalone mode")?
            .fixture_snapshot_interval(entries)
            .await
    }

    /// Snapshot builds the standalone writer ended as published since it opened,
    /// including a re-served stored image at an unchanged position; `None` for a
    /// replicated group.
    pub fn local_snapshots_published(&self) -> Option<u64> {
        self.local.as_ref().map(|local| local.published_snapshots())
    }

    /// Wait for the standalone writer's current snapshot task. An error means
    /// the task failed and fenced the writer, as the next snapshot would find.
    pub async fn local_snapshot_settled(&self) -> Result<()> {
        self.local
            .as_ref()
            .context("standalone snapshot wait requires standalone mode")?
            .snapshot_settled()
            .await
    }

    /// Wait for the standalone writer's current snapshot task. An error means
    /// the task failed and fenced the writer, as the next snapshot would find.
    #[cfg(any(test, feature = "test-utils"))]
    pub async fn fixture_local_snapshot_settled(&self) -> Result<()> {
        self.local
            .as_ref()
            .context("fixture hook requires standalone mode")?
            .fixture_snapshot_settled()
            .await
    }

    /// Local values describe the durable writer and its journal position. They
    /// carry no evidence of distributed agreement.
    pub fn metrics(&self) -> openraft::RaftMetrics<u64, BasicNode> {
        match &self.local {
            Some(local) => local.metrics(),
            None => self.raft().metrics().borrow().clone(),
        }
    }

    pub async fn is_initialized(&self) -> Result<bool> {
        self.check_access()?;
        match &self.local {
            Some(_) => Ok(true),
            None => Ok(self.raft().is_initialized().await?),
        }
    }

    /// Attach the installed node's bounded readiness invalidation target before
    /// publishing this group in routing. The same observer may be attached again.
    pub fn install_membership_observer(&self, observer: Arc<dyn MembershipObserver>) -> Result<()> {
        if let Some(raft) = &self.raft {
            raft.install_membership_observer(observer)?;
        }
        Ok(())
    }

    /// One complete readiness operation. The installed caller retains this
    /// future through diagnostic timeouts and stops; there is deliberately no
    /// timeout that abandons a queued SDK actor request or applied-state waiter.
    /// Followers and learners are observed through the leader's read index.
    /// Standalone groups observe their writer without queuing; a busy writer
    /// conservatively reports unready until the next observation.
    pub async fn readiness_probe(
        &self,
        local_id: u64,
        role: impl Into<ReadinessRole>,
    ) -> Result<bool> {
        use openraft::error::Fatal;
        let role = role.into();
        if let Some(local) = &self.local {
            if self.check_access().is_err() || local_id != self.id {
                return Ok(false);
            }
            if let ReadinessRole::Voter(Some(expected)) = role
                && expected != BTreeSet::from([self.id])
            {
                return Ok(false);
            }
            return Ok(local.readiness_observation() && self.check_access().is_ok());
        }
        if self.check_access().is_err() {
            return Ok(false);
        }
        let term = self.raft().metrics().borrow().current_term;
        let applied = match self.observe_within(READINESS_OBSERVATION_DEADLINE).await {
            Ok(applied) => applied,
            // A lost quorum, an unreachable or changed leader, a seal or a
            // stopped group is an ordinary observation, not an infrastructure
            // failure of the probe owner.
            Err(error) if !failed_core(&error) => return Ok(false),
            Err(error) => return Err(error),
        };
        if self.check_access().is_err() || self.raft().metrics().borrow().current_term != term {
            return Ok(false);
        }
        let result = self
            .readiness_membership_matches(applied, local_id, role)
            .await;
        match result {
            Err(error) if matches!(error.downcast_ref::<Fatal<u64>>(), Some(Fatal::Stopped)) => {
                Ok(false)
            }
            Ok(healthy) => Ok(healthy
                && self.check_access().is_ok()
                && self.raft().metrics().borrow().current_term == term),
            Err(error) => Err(error),
        }
    }

    /// An actor-ordered membership observation, never a possibly lagging metrics
    /// watch sample. Callers still establish quorum and check their node epoch.
    async fn readiness_membership_matches(
        &self,
        applied: Option<LogId<u64>>,
        local_id: u64,
        role: ReadinessRole,
    ) -> Result<bool> {
        Ok(self
            .raft()
            .with_raft_state(move |state| {
                let membership = state.membership_state.effective();
                let configurations = membership.membership().get_joint_config();
                let member = match &role {
                    ReadinessRole::Voter(expected) => {
                        configurations.first().is_some_and(|voters| {
                            voters.contains(&local_id)
                                && expected.as_ref().is_none_or(|expected| voters == expected)
                        })
                    }
                    ReadinessRole::ControlMember => {
                        membership.membership().get_node(&local_id).is_some()
                    }
                };
                membership
                    .log_id()
                    .as_ref()
                    .is_some_and(|log| applied.as_ref().is_some_and(|applied| applied >= log))
                    && configurations.len() == 1
                    && member
            })
            .await?)
    }

    /// Orders standalone reads after admitted local writes. Replicated groups
    /// observe current quorum for any member, including followers and learners:
    /// see `quorum::observation_barrier`. It grants no replicated write authority.
    pub async fn observation_barrier(&self) -> Result<Option<LogId<u64>>> {
        self.observe_within(quorum::BARRIER_DEADLINE).await
    }

    async fn observe_within(&self, within: Duration) -> Result<Option<LogId<u64>>> {
        if let Some(local) = &self.local {
            self.check_access()?;
            let applied = tokio::time::timeout(within, local.barrier()).await??;
            self.check_access()?;
            return Ok(applied);
        }
        quorum::observation_barrier(
            self.raft(),
            quorum::ReadIndexRoute {
                local: self.id,
                group: &self.group,
                transport: self.transport.as_deref().expect("replicated transport"),
            },
            || self.check_access(),
            self.store.custody().store(),
            Some(self.store.application()),
            within,
        )
        .await
    }

    pub fn storage_domains(&self) -> &Arc<TenantStorageSet> {
        &self.store
    }

    pub async fn initialize(&self, members: BTreeMap<u64, BasicNode>) -> Result<()> {
        self.check_proposal()?;
        ensure!(!self.is_local(), "standalone membership is fixed");
        ensure!(!members.is_empty(), "membership cannot be empty");
        self.raft()
            .initialize(members)
            .await
            .context("initialize raft membership")?;
        Ok(())
    }

    /// Success means a durable local commit and atomic application. Replicated
    /// groups additionally require quorum persistence before application.
    /// Timeout/cancellation does not imply rollback: retry with an application idempotency key.
    pub async fn write(&self, command: ApplicationProposal) -> Result<Vec<u8>> {
        self.write_application(command, false).await
    }

    /// [`Self::write`] for a command whose apply publishes through the
    /// installed ordinary completion and stages nothing durable before that
    /// publication. A standalone group commits its journal record in the
    /// same transaction as that publication, so the write costs one durable
    /// commit; a capacity refusal of it still rejects only this command.
    /// Replicated groups ignore the distinction.
    pub async fn write_joined(&self, command: ApplicationProposal) -> Result<Vec<u8>> {
        self.write_application(command, true).await
    }

    /// [`Self::write_joined`] for several commands of a standalone group, in
    /// order. Their journal records and their one publication commit in a
    /// single transaction, so the group costs one durable commit; each command
    /// is still applied, and answered, exactly as it would be by itself. A
    /// capacity refusal of that transaction refuses each command
    /// ([`is_application_write_capacity_denied`]) with nothing written.
    pub async fn write_joined_group(
        &self,
        commands: Vec<ApplicationProposal>,
    ) -> Result<Vec<Result<Vec<u8>>>> {
        ensure!(
            !commands.is_empty() && commands.len() <= 16,
            "a joined group contains between one and sixteen commands"
        );
        self.check_proposal()
            .inspect_err(|error| self.report_write_failure("check_proposal", error))?;
        let local = self
            .local
            .as_ref()
            .context("only a standalone group writes joined groups")?;
        let commands = commands
            .into_iter()
            .map(|command| {
                command
                    .admit(self.store.application(), &self.proposal_storage_lease)
                    .map(RaftCommand::Application)
            })
            .collect::<Result<Vec<_>>>()
            .inspect_err(|error| self.report_write_failure("application_admit", error))?;
        let results = local
            .write_joined_group(commands)
            .await
            .inspect_err(|error| self.report_write_failure("local_write", error))?;
        if results.iter().any(std::result::Result::is_ok) {
            self.check_access().context(PostCommitAccessLost)?;
        }
        Ok(results
            .into_iter()
            .map(|result| result.map_err(anyhow::Error::from))
            .collect())
    }

    async fn write_application(
        &self,
        command: ApplicationProposal,
        joined: bool,
    ) -> Result<Vec<u8>> {
        self.check_proposal()
            .inspect_err(|error| self.report_write_failure("check_proposal", error))?;
        let command = command
            .admit(self.store.application(), &self.proposal_storage_lease)
            .inspect_err(|error| self.report_write_failure("application_admit", error))?;
        if let Some(local) = &self.local {
            let command = RaftCommand::Application(command);
            let response = if joined {
                local.write_joined(command).await
            } else {
                local.write(command).await
            }
            .inspect_err(|error| self.report_write_failure("local_write", error))?;
            self.check_access().context(PostCommitAccessLost)?;
            return Ok(response);
        }
        let response = self
            .raft()
            .client_write(RaftCommand::Application(command))
            .await
            .map_err(anyhow::Error::from)
            .inspect_err(|error| self.report_write_failure("raft_client_write", error))?;
        self.check_access()
            .context(PostCommitAccessLost)
            .inspect_err(|error| self.report_write_failure("postcommit_access", error))?;
        Ok(response.data)
    }

    fn report_write_failure(&self, stage: &'static str, error: &anyhow::Error) {
        write_diagnostics::report(
            stage,
            error,
            self.access_failure_class(),
            self.snapshot_buffers.apply_failure().as_ref(),
        );
    }

    /// Submit the one original membership entry with its signed accepted cause.
    /// Cancellation never grants authority to submit another initialization.
    pub async fn initialize_target(
        &self,
        members: BTreeMap<u64, BasicNode>,
        association: &kasumi_types::SignedTargetInitializationAssociation,
    ) -> Result<()> {
        self.check_proposal()?;
        ensure!(!self.is_local(), "standalone membership is fixed");
        let bytes = serde_json::to_vec(association)?;
        initialization_association::decode(&bytes)?;
        ensure!(!members.is_empty(), "membership cannot be empty");
        let entry = Entry::<TypeConfig> {
            log_id: LogId::default(),
            payload: openraft::EntryPayload::Membership(openraft::Membership::from(members)),
            initialization: Some(bytes),
        };
        self.raft()
            .initialize_with_entry(entry)
            .await
            .context("initialize target membership and cause")?;
        Ok(())
    }

    pub async fn write_retirement(
        &self,
        command: Vec<u8>,
        seed: RetirementLogSeed,
    ) -> Result<Vec<u8>> {
        self.check_proposal()?;
        if let Some(local) = &self.local {
            let response = local.write(RaftCommand::retirement(command, seed)?).await?;
            self.check_access().context(PostCommitAccessLost)?;
            return Ok(response);
        }
        let response = self
            .raft()
            .client_write(RaftCommand::retirement(command, seed)?)
            .await?;
        self.check_access().context(PostCommitAccessLost)?;
        Ok(response.data)
    }

    pub fn custody_view(&self) -> Result<CustodyView> {
        self.check_access()?;
        Ok(CustodyView(
            control::custody_head(self.store.custody())?.policy,
        ))
    }

    /// Local point lookup only; the caller must establish current quorum and
    /// custody authorization before releasing this historical observation.
    pub fn custody_receipt(
        &self,
        command_id: &str,
    ) -> Result<Option<kasumi_types::CustodyReceipt>> {
        self.check_access()?;
        kasumi_types::validate_name(command_id)?;
        let receipt = crate::custody_tables::receipt(self.store.custody().store(), command_id)?;
        self.check_access()?;
        Ok(receipt)
    }

    /// The term under which ordered admission may read applied state. A new
    /// leader's applied state can omit entries an earlier leader committed,
    /// such as a permanent retirement, until it applies its own term's first
    /// entry; `None` means it has not done so within `within`. Other nodes and
    /// a stopped core proceed to the ordinary redirect or failure. Compare the
    /// term with `current_term` again just before proposing.
    pub async fn admission_term(&self, within: Duration) -> Option<u64> {
        let Some(raft) = self.try_raft() else {
            return Some(self.current_term());
        };
        let mut metrics = raft.metrics();
        let observed = tokio::time::timeout(
            within,
            metrics.wait_for(|metrics| {
                metrics.state != openraft::ServerState::Leader
                    || metrics
                        .last_applied
                        .is_some_and(|applied| applied.leader_id.term == metrics.current_term)
            }),
        )
        .await;
        match observed {
            Ok(Ok(ready)) => Some(ready.current_term),
            Ok(Err(_)) => Some(self.current_term()),
            Err(_) => None,
        }
    }

    pub async fn write_custody(&self, command: CustodyCommand) -> Result<Vec<u8>> {
        self.check_proposal()?;
        if let Some(local) = &self.local {
            return local.write(RaftCommand::custody(&command)?).await;
        }
        let response = self
            .raft()
            .client_write(RaftCommand::custody(&command)?)
            .await?;
        Ok(response.data)
    }

    pub async fn linearizable_barrier(&self) -> Result<Option<LogId<u64>>> {
        if self.is_local() {
            return self.observation_barrier().await;
        }
        quorum::barrier(
            self.raft(),
            || self.check_access(),
            self.store.custody().store(),
            Some(self.store.application()),
        )
        .await
    }

    pub async fn add_learner(&self, id: u64, node: BasicNode) -> Result<()> {
        ensure!(!self.is_local(), "standalone membership is fixed");
        self.check_proposal()?;
        self.raft().add_learner(id, node, true).await?;
        Ok(())
    }

    /// Remove one nonvoting member without changing unrelated learners or voters.
    pub async fn remove_learner(&self, id: u64) -> Result<()> {
        ensure!(!self.is_local(), "standalone membership is fixed");
        self.check_proposal()?;
        ensure!(
            !self
                .raft()
                .metrics()
                .borrow()
                .membership_config
                .voter_ids()
                .any(|voter| voter == id),
            "remove voter through joint consensus before revocation"
        );
        self.raft()
            .change_membership(
                openraft::ChangeMembers::RemoveNodes(BTreeSet::from([id])),
                true,
            )
            .await?;
        Ok(())
    }

    pub async fn change_membership(&self, voters: BTreeSet<u64>) -> Result<()> {
        ensure!(!self.is_local(), "standalone membership is fixed");
        self.check_proposal()?;
        ensure!(!voters.is_empty(), "membership cannot be empty");
        self.raft().change_membership(voters, false).await?;
        Ok(())
    }

    pub async fn snapshot(&self) -> Result<()> {
        self.check_access()?;
        if let Some(local) = &self.local {
            return local.snapshot().await;
        }
        self.raft().trigger().snapshot().await?;
        Ok(())
    }

    fn check_proposal(&self) -> Result<()> {
        self.check_access()?;
        self.store
            .application()
            .storage_access()
            .check_consensus_proposal()
    }
    pub fn check_access(&self) -> Result<()> {
        self.snapshot_buffers.check()?;
        ensure!(
            self.ownership.load(Ordering::Acquire),
            "execution group has shut down"
        );
        self.store.check_access()?;
        ensure!(
            !self.core_ended(),
            "database execution failed; recovery required"
        );
        ensure!(
            !self.machine_failed.load(Ordering::Acquire),
            "state machine unavailable; recovery required"
        );
        Ok(())
    }

    /// A returned core publishes its Fatal in metrics. A panicked core cannot,
    /// but its task-owned metrics sender is dropped; both end this group.
    fn core_ended(&self) -> bool {
        if let Some(local) = &self.local {
            return local.ended();
        }
        let metrics = self.raft().metrics();
        metrics.borrow().running_state.is_err() || metrics.has_changed().is_err()
    }

    /// Fixed, non-sensitive class of the first failed access gate, in the same
    /// order as `check_access`. Diagnostics only; never an admission decision.
    pub fn access_failure_class(&self) -> Option<&'static str> {
        if self.snapshot_buffers.check().is_err() {
            Some("snapshot_buffer_failed")
        } else if !self.ownership.load(Ordering::Acquire) {
            Some("ownership_lost")
        } else if self.store.check_access().is_err() {
            Some("key_lease_sealed")
        } else if self.core_ended() {
            Some(if self.is_local() {
                "local_executor_failed"
            } else {
                "raft_core_failed"
            })
        } else if self.machine_failed.load(Ordering::Acquire) {
            Some("state_machine_failed")
        } else {
            None
        }
    }

    pub async fn shutdown(&self) -> kasumi_types::drain::DrainResult {
        let mut report = self.shutdown_report.lock().await;
        let mut buffer_unresolved = None;
        if let Some(local) = &self.local {
            if let Err(failure) = local.shutdown().await {
                report.merge(&failure);
            }
        } else if let Err(error) = self.raft().shutdown_gracefully().await {
            report.record("OpenRaft runtime", 0, error.into());
        }
        // Local snapshot builders and accepted apply work read their exact
        // immutable document sources. Join the actual runtime before sealing
        // those sources; subsequent buffer/source drains retain all failures.
        self.snapshot_buffers.seal_application_source_consumers();
        if let Err(failure) = self.snapshot_buffers.drain_buffers().await {
            report.merge(&failure);
            if failure.completion() == kasumi_types::drain::DrainCompletion::Retained {
                buffer_unresolved = Some(failure);
            }
        }
        self.storage_drain.wait().await;
        if let Err(failure) = self.snapshot_buffers.drain_buffers().await {
            report.merge(&failure);
            if failure.completion() == kasumi_types::drain::DrainCompletion::Retained {
                buffer_unresolved = Some(failure);
            }
        }
        let mut source_unresolved = None;
        if let Err(failure) = self.snapshot_buffers.drain_application_sources().await {
            report.merge(&failure);
            if failure.completion() == kasumi_types::drain::DrainCompletion::Retained {
                source_unresolved = Some(failure);
            }
        }
        // SDK shutdown has joined every runtime child. Its failed incoming
        // facade is now unusable because the independent buffer owner closed
        // every backing; keep the original errors while establishing completion.
        let buffer_unresolved = self
            .snapshot_buffers
            .finish_failed_buffer_drain(buffer_unresolved, &mut report)
            .await;
        let unresolved = source_unresolved.or(buffer_unresolved);
        if unresolved.is_none() {
            self.snapshot_buffers.release_group_ownership();
        }
        report.outcome(unresolved)
    }
}

/// An SDK fatal other than a stop, from either a leader round or a follower's
/// application wait. Every other barrier failure is an unhealthy observation.
fn failed_core(error: &anyhow::Error) -> bool {
    use openraft::error::{Fatal, RaftError};
    let fatal = match error.downcast_ref::<ReadIndexError>() {
        Some(RaftError::Fatal(fatal)) => Some(fatal),
        _ => error.downcast_ref::<Fatal<u64>>(),
    };
    fatal.is_some_and(|fatal| !matches!(fatal, Fatal::Stopped))
}

mod local_applied;
pub use local_applied::ConfirmedLocalApplication;
