//! Exact application selection custody. This is a publication/lifecycle owner,
//! not a document source, authorization or cache-residency proof.
use crate::admission::{MemoryCore, NodeAdmission, Reservation};
use anyhow::{Context as _, Result, ensure};
use kasumi_query::QueryWorkspace;
use kasumi_raft::{
    ApplicationBoundaryRef, ApplicationSelectionMode, PreparedSelectionPlan, RaftLimits,
    SelectedApplicationPosition, SelectionPreparer, SelectionWorkspace,
};
use kasumi_store::{
    PreparedTenantPointWorkspace, PreparedTenantStorageReadView, TenantStorageReadView,
    TenantStorageSet,
};
use kasumi_types::drain::{DrainFailure, DrainReport, DrainResult};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    task::{Context, Poll, Waker},
};

#[path = "application_source_ownership.rs"]
mod ownership;
use ownership::SourceCredit;
#[path = "application_source_completion.rs"]
pub(crate) mod completion;
pub(crate) use completion::CompletionLoan;
#[cfg(test)]
#[path = "application_source_capture_access_test_hook.rs"]
mod capture_access_test_hook;

pub(crate) type SourceRootsRef = ownership::Strong<SourceRoots>;
type SourceRootsWeak = ownership::Weak<SourceRoots>;
type CellRef = ownership::Strong<Cell>;
type CellWeak = ownership::Weak<Cell>;
type ViewRef = ownership::Strong<TenantStorageReadView>;
type FailureRef = ownership::Strong<FailureOwner>;

type Position = SelectedApplicationPosition<Workspace>;

fn allocated(bytes: usize) -> Result<u64> {
    u64::try_from(
        bytes
            .checked_next_power_of_two()
            .and_then(|n| n.checked_add(64))
            .context("application source allocation overflow")?,
    )
    .map_err(Into::into)
}
fn cell_bytes() -> Result<u64> {
    // Cell Arc, independent paired-view Arc and a full B=6 internal registry
    // node per entry (including partially occupied nodes), plus error owner boxes.
    Ok(
        allocated(std::mem::size_of::<Cell>() + 2 * std::mem::size_of::<usize>())?
            + allocated(
                std::mem::size_of::<TenantStorageReadView>() + 2 * std::mem::size_of::<usize>(),
            )?
            + allocated(
                11 * std::mem::size_of::<(u64, CellRef)>() + 16 * std::mem::size_of::<usize>(),
            )?
            + SourceCredit::required_bytes()?
            + allocated(2 * std::mem::size_of::<RootPreparation>())?
            + 4096,
    )
}

/// Actual temporary reader control backing, separate from its native fork and
/// body decoding. A composite bootstrap resolver can hold two such readers.
pub(crate) fn document_reader_credit_bytes() -> Result<u64> {
    cell_bytes()
}

/// Real installed-provider workspace. The proof keeps its own mutable grant;
/// the independently charged cell remains funded even if a decoder unwinds.
pub(crate) struct Workspace {
    core: Arc<MemoryCore>,
    baseline: u64,
    // Capture cannot grow beyond the complete producer-owned prospective quote.
    planned_peak: Option<u64>,
    reservation: Reservation,
}
impl SelectionWorkspace for Workspace {
    fn require_memory(&self, view: &kasumi_raft::SelectionReadIdentity<'_>) -> Result<()> {
        let memory: Arc<dyn kasumi_store::NodeDiskMemoryAdmission> = self.core.clone();
        view.require_memory(&memory)
    }
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        let total = self
            .baseline
            .checked_add(bytes)
            .context("application source quote overflow")?;
        ensure!(
            self.planned_peak.is_none_or(|peak| total <= peak),
            "application source exceeded prospective peak"
        );
        self.reservation.ensure_peak(total)?;
        Ok(())
    }
    fn retain(&mut self, bytes: u64) -> Result<()> {
        let bytes = self
            .baseline
            .checked_add(bytes)
            .context("application source retained quote overflow")?;
        ensure!(
            self.planned_peak.is_none_or(|peak| bytes <= peak),
            "application source retained quote exceeds prospective peak"
        );
        self.reservation.ensure_peak(bytes)?;
        self.reservation.retain(bytes);
        Ok(())
    }
}

struct Gate {
    consumers_closed: bool,
    preparations_closed: bool,
    serving: bool,
    next: u64,
    cells: BTreeMap<u64, CellRef>,
    latest: CellWeak,
    waiter: Option<Waker>,
}
/// Engine capacity for exactly one committed ordinary publication, admitted by
/// a local proposer before consensus submission under the rules its Entry sink
/// would otherwise apply after commitment. A refusal there could only fail the
/// committed entry and close the tenant; a refusal here proposes nothing.
struct PublicationGrant {
    envelope: kasumi_raft::PreparedOrdinarySourceEnvelope,
    // Admitted under audit-maintenance scope; never funds unscoped work.
    scoped: bool,
    cell: Reservation,
    workspace: Reservation,
}
/// One database-local inventory. It owns no Engine, Generation, startup owner,
/// worker or reaper. The existing Raft startup custody anchors this registry.
pub(crate) struct SourceRoots {
    stores: Arc<TenantStorageSet>,
    admission: Arc<NodeAdmission>,
    limits: RaftLimits,
    gate: Mutex<Gate>,
    // Every application proposer holds the database proposal gate through its
    // consensus write, so at most one admitted publication is outstanding.
    publication: Mutex<Option<PublicationGrant>>,
    // Native KV capacity for the next committed apply, admitted alongside the
    // grant by an unscoped proposer and spent by the applying thread.
    escrow: Mutex<Option<Arc<crate::admission::ApplyEscrow>>>,
    completion: OnceLock<completion::CompletionRef>,
    /// Edit journal custody of the ordinary structured directory.
    pub(crate) structured: crate::application_structured::StructuredOwner,
    _reservation: SourceCredit,
}
struct CellState {
    preparing: bool,
    closing: bool,
    closed: bool,
    inflight: usize,
    view: Option<ViewRef>,
}
/// The producer's exact application boundary during covered startup replay.
/// It can validate the previous directory for the next write. Only an exact
/// selected physical position can authorize a reader.
struct ReplayPredecessor {
    log: Option<kasumi_raft::LogId<u64>>,
    command: Option<[u8; 32]>,
}

impl ReplayPredecessor {
    fn capture(boundary: ApplicationBoundaryRef<'_>) -> Option<Self> {
        match boundary {
            ApplicationBoundaryRef::Bootstrap(_) => Some(Self {
                log: None,
                command: None,
            }),
            ApplicationBoundaryRef::Snapshot(snapshot) => Some(Self {
                log: snapshot.meta.last_log_id,
                command: None,
            }),
            ApplicationBoundaryRef::Entry(entry) => {
                let mut command = [0; 32];
                hex::decode_to_slice(&entry.command_sha256, &mut command).ok()?;
                Some(Self {
                    log: Some(entry.log_id),
                    command: Some(command),
                })
            }
        }
    }

    fn applied<T>(
        &self,
        build: impl FnOnce(&kasumi_raft::LogId<u64>, Option<[u8; 32]>) -> Result<T>,
    ) -> Result<Option<T>> {
        self.log
            .as_ref()
            .map(|log| build(log, self.command))
            .transpose()
    }
}

struct Cell {
    id: u64,
    roots: SourceRootsWeak,
    handles: AtomicUsize,
    state: Mutex<CellState>,
    position: OnceLock<Position>,
    // This immutable cell served primary descriptors and headers at this boundary.
    verified_primary: OnceLock<(u64, u64)>,
    // Inline, covered by cell_bytes. A fork gets its own empty proof.
    ordinary_primary: OnceLock<reader::VerifiedPrimaryRoot>,
    // A snapshot feed opened on this immutable selection at the applied boundary.
    verified_feed: OnceLock<(u64, u64, u64)>,
    replay_predecessor: OnceLock<ReplayPredecessor>,
    // Node evacuations finished before this cell's view selected its root.
    evacuations: OnceLock<u64>,
    _metadata_parent: OnceLock<CellRef>,
    frozen: OnceLock<bool>,
    failure: OnceLock<RecordedFailure>,
    // Actual point backing has one independent consuming retirement. Its
    // original panic must not replace body, alias or registered-close evidence.
    point_failure: OnceLock<RecordedFailure>,
    close_failure: OnceLock<RecordedFailure>,
    alias_failure: OnceLock<RecordedFailure>,
    native_retained: AtomicBool,
    // Preclaimed before capture, then transferred into the canonical proof.
    workspace: Mutex<Option<Workspace>>,
    _registry_reservation: SourceCredit,
    _reservation: SourceCredit,
}

/// Explicit selected-handle count excludes registry, in-flight callbacks and
/// returned diagnostic aliases. The last actual selected handle retires the
/// parent during ordinary operation, independently of database shutdown.
pub(crate) struct SelectedApplication {
    cell: CellRef,
}
impl Clone for SelectedApplication {
    fn clone(&self) -> Self {
        let old = self.cell.handles.fetch_add(1, Ordering::Relaxed);
        assert!(
            old > 0 && old < isize::MAX as usize,
            "selected application handle overflow"
        );
        Self {
            cell: self.cell.clone(),
        }
    }
}
impl Drop for SelectedApplication {
    fn drop(&mut self) {
        if self.cell.handles.fetch_sub(1, Ordering::AcqRel) == 1
            && let Some(roots) = self.cell.roots.upgrade()
        {
            roots.retire(&self.cell, false);
        }
    }
}
impl std::fmt::Debug for SelectedApplication {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SelectedApplication")
            .field(&self.cell.id)
            .finish()
    }
}
impl SelectedApplication {
    pub(crate) fn id(&self) -> u64 {
        self.cell.id
    }
    /// Its root was selected before the node finished `evacuations`, so it
    /// may still name files the latest of them emptied.
    pub(crate) fn predates(&self, evacuations: u64) -> bool {
        self.cell
            .evacuations
            .get()
            .is_none_or(|selected| *selected < evacuations)
    }
    /// No entry or snapshot has been applied since the bootstrap image.
    pub(crate) fn at_bootstrap(&self) -> bool {
        self.cell
            .position
            .get()
            .is_some_and(|position| position.applied().is_none())
    }
    pub(crate) fn matches_structured_boundary(
        &self,
        manifest: &kasumi_store::structured_manifest::StructuredManifest,
    ) -> Result<bool> {
        Ok(self
            .structured_applied()?
            .is_some_and(|applied| manifest.matches_applied(applied.as_ref())))
    }
    fn replay_predecessor(&self) -> Option<&ReplayPredecessor> {
        (self.cell.frozen.get() == Some(&false))
            .then(|| self.cell.replay_predecessor.get())
            .flatten()
    }

    pub(crate) fn text_predecessor(
        &self,
    ) -> Result<Option<kasumi_store::text_manifest::TextBoundary>> {
        if let Some(replayed) = self.replay_predecessor() {
            return Ok(Some(
                replayed
                    .applied(crate::application_text::applied_boundary)?
                    .unwrap_or(kasumi_store::text_manifest::TextBoundary::Bootstrap),
            ));
        }
        self.text_boundary()
    }

    pub(crate) fn matches_primary_predecessor(
        &self,
        manifest: &kasumi_store::primary_manifest::PrimaryManifest,
    ) -> Result<bool> {
        if let Some(replayed) = self.replay_predecessor() {
            let applied = replayed.applied(crate::application_primary::log_applied)?;
            return Ok(manifest.matches_applied(applied.as_ref()));
        }
        self.matches_primary_boundary(manifest)
    }

    pub(crate) fn matches_structured_predecessor(
        &self,
        manifest: &kasumi_store::structured_manifest::StructuredManifest,
    ) -> Result<bool> {
        if let Some(replayed) = self.replay_predecessor() {
            let applied = replayed.applied(crate::application_structured::log_applied)?;
            return Ok(manifest.matches_applied(applied.as_ref()));
        }
        self.matches_structured_boundary(manifest)
    }

    pub(crate) fn text_boundary(
        &self,
    ) -> Result<Option<kasumi_store::text_manifest::TextBoundary>> {
        let Some(position) =
            self.cell.position.get().filter(|p| {
                self.cell.frozen.get() == Some(&false) && !p.is_covered_reconstruction()
            })
        else {
            return Ok(None);
        };
        let boundary = match position.applied() {
            Some(kasumi_raft::SelectedAppliedRef::Entry {
                log_id,
                command_sha256,
                ..
            }) => crate::application_text::entry_boundary(&log_id, command_sha256)?,
            Some(kasumi_raft::SelectedAppliedRef::Snapshot { meta, .. }) => {
                crate::application_text::snapshot_boundary(meta)?
            }
            None => kasumi_store::text_manifest::TextBoundary::Bootstrap,
        };
        Ok(Some(boundary))
    }

    pub(crate) fn matches_primary_boundary(
        &self,
        manifest: &kasumi_store::primary_manifest::PrimaryManifest,
    ) -> Result<bool> {
        let Some(position) =
            self.cell.position.get().filter(|p| {
                self.cell.frozen.get() == Some(&false) && !p.is_covered_reconstruction()
            })
        else {
            return Ok(false);
        };
        let applied = match position.applied() {
            Some(kasumi_raft::SelectedAppliedRef::Entry {
                log_id,
                command_sha256,
                ..
            }) => Some(crate::application_primary::entry_identity(
                &log_id,
                command_sha256,
            )?),
            Some(kasumi_raft::SelectedAppliedRef::Snapshot { meta, .. }) => {
                crate::application_primary::snapshot_applied(meta)?
            }
            None => None,
        };
        Ok(manifest.matches_applied(applied.as_ref()))
    }

    /// A serving bootstrap has no applied entry. A frozen or covered source
    /// has no valid maintenance position at all.
    pub(crate) fn structured_applied(
        &self,
    ) -> Result<Option<Option<kasumi_store::structured_manifest::StructuredApplied>>> {
        let Some(position) =
            self.cell.position.get().filter(|p| {
                self.cell.frozen.get() == Some(&false) && !p.is_covered_reconstruction()
            })
        else {
            return Ok(None);
        };
        let applied = match position.applied() {
            Some(kasumi_raft::SelectedAppliedRef::Entry {
                log_id,
                command_sha256,
                ..
            }) => Some(crate::application_structured::entry_identity(
                &log_id,
                command_sha256,
            )?),
            Some(kasumi_raft::SelectedAppliedRef::Snapshot { meta, .. }) => {
                crate::application_structured::snapshot_applied(meta)?
            }
            None => None,
        };
        Ok(Some(applied))
    }
    pub(crate) fn primary_entry(
        &self,
    ) -> Result<Option<kasumi_store::primary_manifest::PrimaryApplied>> {
        let Some(position) =
            self.cell.position.get().filter(|p| {
                self.cell.frozen.get() == Some(&false) && !p.is_covered_reconstruction()
            })
        else {
            return Ok(None);
        };
        match position.applied() {
            Some(kasumi_raft::SelectedAppliedRef::Entry {
                log_id,
                command_sha256,
                ..
            }) => crate::application_primary::entry_identity(&log_id, command_sha256).map(Some),
            _ => Ok(None),
        }
    }

    /// This exact (not covered) selection was captured at `entry`.
    #[cfg(test)]
    pub(crate) fn selected_at_entry(&self, entry: &kasumi_raft::AppliedEntryContext) -> bool {
        self.cell.position.get().is_some_and(|position| {
            !position.is_covered_reconstruction()
                && matches!(
                    position.applied(),
                    Some(kasumi_raft::SelectedAppliedRef::Entry {
                        log_id,
                        previous,
                        membership,
                        command_sha256,
                    }) if log_id == entry.log_id
                        && previous == entry.previous
                        && *membership == entry.membership
                        && command_sha256 == entry.command_sha256
                )
        })
    }
}

/// Evacuations the node database has finished; its cycle already counts the
/// one in progress. A root selected before the latest of them can still name
/// every file that evacuation emptied, and reclamation keeps those files.
pub(crate) fn completed_evacuations(stores: &TenantStorageSet) -> Option<u64> {
    let status = stores.application().storage_maintenance_status().ok()?;
    Some(status.cycle.saturating_sub(u64::from(
        status.phase == kasumi_store::StorageCompactionPhase::Evacuating,
    )))
}

struct SourcePanic {
    _payload: Mutex<Box<dyn std::any::Any + Send>>,
}
impl std::fmt::Debug for SourcePanic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("application source captured original panic")
    }
}
impl std::fmt::Display for SourcePanic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for SourcePanic {}

// OPEN: enclosing SourceFailure anyhow boxes and diagnostic collection
// backing still require their own ownership boundary. The paired FailureRef
// covers only the actual FailureOwner allocation and its owned original error.
struct FailureOwner {
    original: anyhow::Error,
}
struct RecordedFailure {
    owner: FailureRef,
    issue: kasumi_types::drain::DrainIssueRef,
}
#[derive(Clone)]
struct SourceFailure {
    owner: FailureRef,
}
impl SourceFailure {
    fn original(&self) -> &(dyn std::error::Error + 'static) {
        self.owner.original.as_ref()
    }
}

/// Borrow the exact outer captured failure and one of its two canonical owners:
/// a bare Store denial, or the actual selection failure's own bare Store denial.
/// The immutable selection owner keeps its original workspace grant throughout.
/// This carries no retirement authority and follows no arbitrary source chain.
#[cfg(test)]
pub(crate) fn captured_key_access_denied(
    error: &anyhow::Error,
) -> Option<&kasumi_store::KeyAccessDenied> {
    let outer: &(dyn std::error::Error + Send + Sync) = error.as_ref();
    let original = outer.downcast_ref::<SourceFailure>()?.original();
    if let Some(denial) = original.downcast_ref::<kasumi_store::KeyAccessDenied>() {
        return Some(denial);
    }
    let selection = original.downcast_ref::<kasumi_raft::SelectionFailure<Workspace>>()?;
    let original: &(dyn std::error::Error + Send + Sync) = selection.original_error().as_ref();
    original.downcast_ref::<kasumi_store::KeyAccessDenied>()
}
impl std::fmt::Debug for SourceFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ApplicationSourceFailure")
            .field(&self.owner.original)
            .finish()
    }
}
impl std::fmt::Display for SourceFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self.original(), f)
    }
}
impl std::error::Error for SourceFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.original())
    }
}
impl Cell {
    fn record_failure(&self, error: anyhow::Error, close: bool) {
        let slot = if close {
            &self.close_failure
        } else {
            &self.failure
        };
        self.record_failure_in(
            error,
            slot,
            if close {
                "application source close"
            } else {
                "application source"
            },
        );
    }
    fn capture_failed(&self) -> bool {
        self.failure.get().is_some() || self.point_failure.get().is_some()
    }
    fn record_point_failure(&self, payload: Box<dyn std::any::Any + Send>) {
        self.record_failure_in(
            SourcePanic {
                _payload: Mutex::new(payload),
            }
            .into(),
            &self.point_failure,
            "application point backing retirement",
        );
    }
    fn record_alias_failure(&self, error: anyhow::Error) {
        self.record_failure_in(error, &self.alias_failure, "application source alias close");
    }
    fn record_failure_in(
        &self,
        error: anyhow::Error,
        slot: &OnceLock<RecordedFailure>,
        phase: &'static str,
    ) {
        if slot.get().is_some() {
            return;
        }
        // Conservatively retain until a callback-free inventory pass has made
        // the exact native disposition check outside every registry lock.
        self.native_retained.store(true, Ordering::Release);
        // The diagnostic may outlive its cell; carry the actual cell floor
        // outside the failure allocation without retaining the Cell/registry.
        let owner = FailureRef::new(FailureOwner { original: error }, self._reservation.clone());
        let mut report = DrainReport::default();
        let issue = report.record(
            phase,
            self.id as usize,
            SourceFailure {
                owner: owner.clone(),
            }
            .into(),
        );
        let _ = slot.set(RecordedFailure { owner, issue });
    }
    fn error(&self) -> anyhow::Error {
        SourceFailure {
            owner: self
                .failure
                .get()
                .or_else(|| self.point_failure.get())
                .or_else(|| self.close_failure.get())
                .or_else(|| self.alias_failure.get())
                .expect("source failure recorded")
                .owner
                .clone(),
        }
        .into()
    }
    fn retains_native_failure(&self) -> bool {
        let mut retained = false;
        // Visit every alias even after one reports Pending: a body failure and
        // its close shell can share one reader, and both facades must detach.
        for failure in [
            self.failure.get(),
            self.point_failure.get(),
            self.alias_failure.get(),
            self.close_failure.get(),
        ]
        .into_iter()
        .flatten()
        {
            for cause in failure.owner.original.chain() {
                if cause.downcast_ref::<SourcePanic>().is_some()
                    || cause
                        .downcast_ref::<kasumi_store::PointRetirementFailure>()
                        .is_some()
                {
                    retained = true;
                }
                if let Some(failure) = cause.downcast_ref::<kasumi_store::NodeScopedReadFailure>() {
                    retained |= failure.try_retire_routine()
                        != kasumi_store::StorageCensusDisposition::Retired;
                }
                if let Some(retirement) =
                    cause.downcast_ref::<kasumi_store::NodeScopedReadRetirement>()
                {
                    retained |= retirement.retry_retirement()
                        != kasumi_store::StorageCensusDisposition::Retired;
                }
            }
        }
        retained
    }
    fn close_has_exact_native_retirement(&self) -> bool {
        self.close_failure.get().is_some_and(|failure| {
            failure.owner.original.chain().any(|cause| {
                cause
                    .downcast_ref::<kasumi_store::NodeScopedReadFailure>()
                    .is_some()
                    || cause
                        .downcast_ref::<kasumi_store::NodeScopedReadRetirement>()
                        .is_some()
            })
        })
    }
}

/// Keep incoming backing outside every fallible preparation branch until the
/// registered Cell takes it. Retiring it cannot replace the original failure.
fn with_incoming_points(
    points: PreparedTenantPointWorkspace,
    prepare: impl FnOnce(&mut Option<PreparedTenantPointWorkspace>) -> Result<()>,
) -> Result<()> {
    let mut points = Some(points);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| prepare(&mut points)));
    if let Some(points) = points {
        if let Err(payload) = points.retire() {
            let original = match outcome {
                Ok(result) => result.err().unwrap_or_else(|| {
                    anyhow::anyhow!("application source preparation omitted point transfer")
                }),
                Err(payload) => SourcePanic {
                    _payload: Mutex::new(payload),
                }
                .into(),
            };
            return Err(kasumi_store::PointRetirementFailure::new(original, payload).into());
        }
        if outcome.as_ref().is_ok_and(|result| result.is_ok()) {
            anyhow::bail!("application source preparation omitted point transfer");
        }
    }
    // After clean retirement or transfer, the original unwind still belongs to
    // the publisher's panic custodian. Only two independent failures need the
    // combined error above; do not turn an ordinary unwind into a returned error.
    match outcome {
        Ok(result) => result,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

pub(crate) struct RootPreparation {
    roots: SourceRootsRef,
    cell: CellRef,
    plan: Option<PreparedSelectionPlan>,
    points: Option<PreparedTenantPointWorkspace>,
    queued: Option<PreparedTenantStorageReadView>,
    settled: bool,
}

/// The actual storage publisher supplies the closed prospective plan.
pub(crate) struct PublicationPreparation<'a> {
    roots: &'a SourceRootsRef,
    prepared: Option<RootPreparation>,
    attempted: bool,
    repeated: bool,
}
impl SelectionPreparer for PublicationPreparation<'_> {
    fn prepare(
        &mut self,
        plan: &PreparedSelectionPlan,
        points: PreparedTenantPointWorkspace,
    ) -> Result<()> {
        with_incoming_points(points, |points| {
            if self.attempted {
                self.repeated = true;
                anyhow::bail!("application source preparation repeated");
            }
            self.attempted = true;
            plan.require_stores(&self.roots.stores)?;
            self.prepared = Some(self.roots.prepare_kind_planned(true, Some(plan), points)?);
            Ok(())
        })
    }
}
impl PublicationPreparation<'_> {
    pub(crate) fn finish_publication(
        self,
        expectation: &kasumi_raft::PublicationExpectation<'_>,
        receipt: kasumi_raft::JointPublicationReceipt<'_>,
    ) -> Result<RootPreparation> {
        let prepared = self.finish_inner()?;
        let plan = prepared
            .plan
            .as_ref()
            .context("actual publication plan absent")?;
        expectation.consume(receipt, plan)?;
        Ok(prepared)
    }
    fn finish_inner(self) -> Result<RootPreparation> {
        ensure!(!self.repeated, "application source preparation repeated");
        self.prepared
            .context("application publisher omitted or failed source preparation")
    }
}
/// Ordinary snapshot pin credits a client holder of one selection charges: a
/// snapshot lease or a cursor can strand its generation's own selection and
/// the older one its located rows may still read through.
pub(crate) const RETAINED_SELECTION_PIN_CREDITS: usize = 2;

impl SourceRoots {
    /// Charge the ordinary pin credits of one client holder that may keep
    /// this tenant's selection alive across publication, on the database that
    /// holds its selections. Refused with no effect (`ResourceExhausted`)
    /// once ordinary credits would reach into the pins reserved for writes,
    /// applies and their successor captures, the service audit, Control
    /// and activation.
    pub(crate) fn admit_retained_selection(
        &self,
    ) -> kasumi_types::Result<kasumi_kv::OrdinaryPinCredits> {
        self.stores
            .application()
            .node_store()
            .admit_ordinary_snapshot_pins(RETAINED_SELECTION_PIN_CREDITS)
            .map_err(|error| {
                if error.is_capacity_denied() {
                    kasumi_types::Error::new(
                        kasumi_types::ErrorCode::ResourceExhausted,
                        "snapshot pins for leases and cursors are exhausted; retry after some close",
                    )
                } else {
                    kasumi_types::Error::new(
                        kasumi_types::ErrorCode::Unavailable,
                        "snapshot pin admission unavailable",
                    )
                }
            })
    }

    /// The exact admission core already bound to this installed source root.
    /// This borrows no primary graph or test-only publication capability.
    pub(crate) fn memory_owner(&self) -> &Arc<MemoryCore> {
        self.admission.memory()
    }
    fn registry_bytes() -> Result<u64> {
        let registry = allocated(std::mem::size_of::<Self>() + 2 * std::mem::size_of::<usize>())?;
        let credit = SourceCredit::required_bytes()?;
        let binding = kasumi_raft::ApplicationSourceBinding::required_bytes::<SourceRootsRef>()?;
        registry
            .checked_add(credit)
            .and_then(|bytes| bytes.checked_add(binding))
            .and_then(|bytes| bytes.checked_add(2 * 4096))
            .context("application source registry quote overflow")
    }
    /// Fixed registry and completion owners installed for one database. Selected
    /// roots, point buffers and candidate bodies use their own workload quotes.
    #[cfg(test)]
    pub(crate) fn required_fixed_admission_bytes() -> Result<u64> {
        Self::registry_bytes()?
            .checked_add(completion::OrdinarySourceCompletion::required_bytes()?)
            .context("application source fixed owner quote overflow")
    }

    pub(crate) fn new(
        stores: Arc<TenantStorageSet>,
        admission: Arc<NodeAdmission>,
        limits: RaftLimits,
    ) -> Result<(SourceRootsRef, kasumi_raft::ApplicationSourceBinding)> {
        admission
            .memory()
            .require_store_memory(stores.application())?;
        admission
            .memory()
            .require_store_memory(stores.custody().store())?;
        let bytes = Self::registry_bytes()?;
        let reservation = admission.reserve_application_source(bytes)?;
        let credit = SourceCredit::new(reservation);
        let roots = SourceRootsRef::new(
            Self {
                stores,
                admission,
                limits,
                gate: Mutex::new(Gate {
                    consumers_closed: false,
                    preparations_closed: false,
                    serving: false,
                    next: 0,
                    cells: BTreeMap::new(),
                    latest: CellWeak::new(),
                    waiter: None,
                }),
                publication: Mutex::new(None),
                escrow: Mutex::new(None),
                completion: OnceLock::new(),
                structured: Default::default(),
                _reservation: credit.clone(),
            },
            credit,
        );
        let binding = kasumi_raft::ApplicationSourceBinding::new(roots.clone());
        Ok((roots, binding))
    }
    fn retry_retirements(&self) {
        let end = self.gate.lock().unwrap_or_else(|p| p.into_inner()).next;
        let mut cursor = None;
        loop {
            let cell = {
                let gate = self.gate.lock().unwrap_or_else(|p| p.into_inner());
                match cursor {
                    None => gate.cells.first_key_value(),
                    Some(id) => gate
                        .cells
                        .range((
                            std::ops::Bound::Excluded(id),
                            std::ops::Bound::Excluded(end),
                        ))
                        .next(),
                }
                .filter(|(id, _)| **id < end)
                .map(|(_, cell)| cell.clone())
            };
            let Some(cell) = cell else { break };
            cursor = Some(cell.id);
            self.retire(&cell, false);
        }
    }
}
impl SourceRoots {
    /// Admit the next committed publication's Cell and planned workspace before
    /// a local proposal, with the same reservations its Entry sink would make.
    /// The caller holds the database proposal gate through its consensus write.
    /// The workspace covers every ordinary advancing plan for the selected
    /// bootstrap and membership shape. Scoped grants never fund unscoped work.
    /// An unscoped proposer also admits the native escrow its apply spends;
    /// scoped native leases already draw on the maintenance escrow.
    pub(crate) fn admit_publication(&self) -> Result<()> {
        let scoped =
            crate::audit_maintenance::NodeAuditMaintenance::current_for(self.admission.memory())
                .is_some();
        self.admit_source_grant(scoped)?;
        if !scoped {
            self.admit_apply_escrow()?;
        }
        Ok(())
    }
    pub(crate) fn admit_document_publication(&self, bytes: u64) -> Result<()> {
        self.admit_publication()?;
        if bytes != 0 {
            self.admit_apply_escrow()?;
        }
        let escrow = self.escrow.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(escrow) = escrow.as_ref() {
            // A smaller next request must not retain a prior unspent peak.
            escrow.admit_document_capacity(bytes)?;
        }
        Ok(())
    }

    fn admit_source_grant(&self, scoped: bool) -> Result<()> {
        let replaced = {
            let mut slot = self.publication.lock().unwrap_or_else(|p| p.into_inner());
            if slot.as_ref().is_some_and(|grant| scoped || !grant.scoped) {
                return Ok(());
            }
            slot.take()
        };
        drop(replaced);
        let latest = {
            let gate = self.gate.lock().unwrap_or_else(|p| p.into_inner());
            ensure!(
                !gate.preparations_closed,
                "application source preparation sealed"
            );
            gate.latest.upgrade()
        }
        .context("application selected position absent")?;
        let position = latest
            .position
            .get()
            .context("application selected position absent")?;
        let unapplied = kasumi_raft::StoredMembership::default();
        let membership = match position.applied() {
            None => &unapplied,
            Some(kasumi_raft::SelectedAppliedRef::Entry { membership, .. }) => membership,
            Some(kasumi_raft::SelectedAppliedRef::Snapshot { meta, .. }) => &meta.last_membership,
        };
        let envelope = kasumi_raft::PreparedOrdinarySourceEnvelope::for_membership(
            &self.stores,
            position.bootstrap(),
            membership,
        )?;
        drop(latest);
        let grant = PublicationGrant {
            cell: self.admission.reserve_application_source(cell_bytes()?)?,
            workspace: self
                .admission
                .reserve_application_source(envelope.peak_bytes())?,
            envelope,
            scoped,
        };
        let unused = self
            .publication
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .replace(grant);
        drop(unused);
        // A drain that sealed preparations meanwhile releases what it missed.
        if self
            .gate
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .preparations_closed
        {
            self.release_publication();
        }
        Ok(())
    }
    /// The actual producer plan must fit the admitted ordinary shape. Covered
    /// replay, snapshot reconstruction or a changed membership leaves the grant
    /// for the next proposal and acquires this publication's own capacity.
    fn take_publication(&self, plan: &PreparedSelectionPlan) -> Option<PublicationGrant> {
        let scoped =
            crate::audit_maintenance::NodeAuditMaintenance::current_for(self.admission.memory())
                .is_some();
        let mut slot = self.publication.lock().unwrap_or_else(|p| p.into_inner());
        if slot.as_ref().is_some_and(|grant| {
            (scoped || !grant.scoped) && grant.envelope.require_plan(plan).is_ok()
        }) {
            slot.take()
        } else {
            None
        }
    }
    fn admit_apply_escrow(&self) -> Result<()> {
        if self
            .escrow
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some()
        {
            return Ok(());
        }
        ensure!(
            !self
                .gate
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .preparations_closed,
            "application source preparation sealed"
        );
        let escrow = crate::admission::ApplyEscrow::admit(self.admission.memory())?;
        let unused = self
            .escrow
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .replace(escrow);
        drop(unused);
        // A drain that sealed preparations meanwhile releases what it missed.
        if self
            .gate
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .preparations_closed
        {
            self.release_publication();
        }
        Ok(())
    }
    /// The committed entry applying on this thread draws its native leases
    /// from the escrow admitted before its proposal. Entries without one
    /// (startup replay, metadata, replicated followers) admit them as before.
    pub(crate) fn enter_committed_apply(&self) -> Option<crate::admission::ApplyScope> {
        let escrow = self
            .escrow
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()?;
        Some(escrow.enter())
    }
    fn release_publication(&self) {
        let grant = self
            .publication
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        let escrow = self.escrow.lock().unwrap_or_else(|p| p.into_inner()).take();
        drop(grant);
        drop(escrow);
    }
}
impl SourceRootsRef {
    /// Closed startup installer. These newly constructed roots have not escaped
    /// to an Engine or begun any source acquisition when this is called.
    pub(crate) fn bind_lifecycle(
        &self,
        buffers: &Arc<kasumi_raft::SnapshotBufferOwner>,
        source: kasumi_raft::ApplicationSourceBinding,
    ) -> Result<()> {
        ensure!(
            self.completion.get().is_none(),
            "application completion already installed"
        );
        ensure!(
            self.gate.lock().unwrap_or_else(|p| p.into_inner()).next == 0,
            "application completion must precede source acquisition"
        );
        let (completion, binding) = completion::OrdinarySourceCompletion::new(self)?;
        let mut source = Some(source);
        let mut binding = Some(binding);
        buffers.bind_application_sources_with_completion(&mut source, &mut binding)?;
        debug_assert!(source.is_none() && binding.is_none());
        // The private construction caller owns these roots exclusively at this
        // point; neither provider callbacks nor user work occur after binding.
        assert!(self.completion.set(completion).is_ok());
        Ok(())
    }

    pub(crate) fn completion(&self) -> Result<&completion::CompletionRef> {
        self.completion
            .get()
            .context("application completion is not installed")
    }
    pub(crate) fn prepare(&self) -> Result<RootPreparation> {
        self.prepare_kind(true)
    }
    /// Startup and rebase select an already durable root. Capture still verifies
    /// every planned record against the root begun by this actual preparation.
    /// Independent selection cannot spend a pending proposal's publication grant.
    pub(crate) fn prepare_initial(&self) -> Result<RootPreparation> {
        let (plan, points) = PreparedSelectionPlan::for_current_root(&self.stores)?;
        let mut preparation = None;
        with_incoming_points(points, |points| {
            let mut prepared = self.prepare_kind_unqueued(true, Some(&plan), points, false)?;
            prepared.queue_planned_in_place()?;
            preparation = Some(prepared);
            Ok(())
        })?;
        preparation.context("initial source preparation absent")
    }
    pub(crate) fn publication_expectation<'call>(
        &'call self,
        position: &'call kasumi_raft::AppliedEntryContext,
        writes: &'call [kasumi_store::WriteOp],
        response: &kasumi_raft::AppliedResponse,
    ) -> Result<kasumi_raft::PublicationExpectation<'call>> {
        Ok(kasumi_raft::PublicationExpectation::for_entry(
            &self.stores,
            position,
            writes,
            response,
        )?)
    }
    pub(crate) fn publication_preparation(&self) -> PublicationPreparation<'_> {
        PublicationPreparation {
            roots: self,
            prepared: None,
            attempted: false,
            repeated: false,
        }
    }
    fn prepare_kind(&self, canonical: bool) -> Result<RootPreparation> {
        self.prepare_kind_planned(canonical, None, &mut None)
    }
    fn prepare_kind_planned(
        &self,
        canonical: bool,
        plan: Option<&PreparedSelectionPlan>,
        points: &mut Option<PreparedTenantPointWorkspace>,
    ) -> Result<RootPreparation> {
        let mut preparation = self.prepare_kind_unqueued(canonical, plan, points, true)?;
        if plan.is_some() {
            preparation.queue_planned_in_place()?;
        }
        Ok(preparation)
    }
    // The completion corridor stores this owner before queueing the actual
    // registered read. The registry already owns the Cell and proof workspace.
    fn prepare_kind_unqueued(
        &self,
        canonical: bool,
        plan: Option<&PreparedSelectionPlan>,
        points: &mut Option<PreparedTenantPointWorkspace>,
        spend_publication: bool,
    ) -> Result<RootPreparation> {
        ensure!(
            plan.is_some() == points.is_some(),
            "prospective source lost its point backing"
        );
        if let Some(points) = points.as_ref() {
            points.require_stores(&self.stores)?;
        }
        self.retry_retirements();
        ensure!(
            !self
                .gate
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .preparations_closed,
            "application source preparation sealed"
        );
        // No admission/provider callback while the source gate is locked.
        let (credit, workspace) = if let Some((plan, grant)) = plan
            .filter(|_| canonical && spend_publication)
            .and_then(|plan| self.take_publication(plan).map(|grant| (plan, grant)))
        {
            // This committed publication spends the capacity its proposer
            // admitted before consensus; nothing is acquired after commitment.
            let PublicationGrant {
                cell,
                mut workspace,
                ..
            } = grant;
            let peak = plan.peak_bytes();
            // Return the admitted shape's excess above this plan's exact quote.
            workspace.retain(peak);
            (
                SourceCredit::new(cell),
                Some(Workspace {
                    core: self.admission.memory().clone(),
                    baseline: 0,
                    planned_peak: Some(peak),
                    reservation: workspace,
                }),
            )
        } else {
            let baseline = cell_bytes()?;
            // A descriptor lookup during committed apply must fund its reader
            // cell from the original proposal, even if native traffic has
            // since filled every slot. A scoped read uses its own grant.
            let credit = if !canonical
                && (crate::admission::ApplyEscrow::current_for(self.admission.memory()).is_some()
                    || crate::admission::DocumentReadBudget::current_for(self.admission.memory())
                        .is_some())
            {
                SourceCredit::document_read(crate::admission::DocumentWorkspace::new(
                    &self.admission,
                    baseline,
                )?)
            } else {
                SourceCredit::new(self.admission.reserve_application_source(baseline)?)
            };
            let workspace = if canonical {
                let peak = match plan {
                    Some(plan) => plan.peak_bytes(),
                    None => {
                        // Unplanned snapshot capture retains its format ceiling.
                        let plaintext = kasumi_store::plaintext_get_workspace_bytes(
                            self.stores.application().tenant().len(),
                            "raft.snapshot".len(),
                            b"current".len(),
                            2 << 20,
                        )?
                        .max(kasumi_store::plaintext_get_workspace_bytes(
                            self.stores.custody().store().tenant().len(),
                            "raft.meta".len(),
                            b"snapshot_coverage".len(),
                            2 << 20,
                        )?);
                        plaintext
                            .checked_add(64 << 10)
                            .context("application decode floor overflow")?
                    }
                };
                Some(Workspace {
                    core: self.admission.memory().clone(),
                    baseline: 0,
                    planned_peak: plan.map(|_| peak),
                    reservation: self.admission.reserve_application_source(peak)?,
                })
            } else {
                None
            };
            (credit, workspace)
        };
        let mut gate = self.gate.lock().unwrap_or_else(|p| p.into_inner());
        ensure!(
            !gate.preparations_closed,
            "application source preparation sealed"
        );
        let id = gate.next;
        gate.next = id
            .checked_add(1)
            .context("application source identifier exhausted")?;
        let cell = CellRef::new(
            Cell {
                id,
                roots: self.downgrade(),
                handles: AtomicUsize::new(0),
                state: Mutex::new(CellState {
                    preparing: true,
                    closing: false,
                    closed: false,
                    inflight: 0,
                    view: None,
                }),
                position: OnceLock::new(),
                verified_primary: OnceLock::new(),
                ordinary_primary: OnceLock::new(),
                verified_feed: OnceLock::new(),
                replay_predecessor: OnceLock::new(),
                evacuations: OnceLock::new(),
                _metadata_parent: OnceLock::new(),
                frozen: OnceLock::new(),
                failure: OnceLock::new(),
                point_failure: OnceLock::new(),
                close_failure: OnceLock::new(),
                alias_failure: OnceLock::new(),
                native_retained: AtomicBool::new(false),
                workspace: Mutex::new(workspace),
                _registry_reservation: self._reservation.clone(),
                _reservation: credit.clone(),
            },
            credit,
        );
        gate.cells.insert(id, cell.clone());
        drop(gate);
        Ok(RootPreparation {
            roots: self.clone(),
            cell,
            plan: plan.cloned(),
            points: points.take(),
            queued: None,
            settled: false,
        })
    }
}
impl SourceRoots {
    fn wake(&self) {
        let wake = self
            .gate
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .waiter
            .take();
        if let Some(wake) = wake {
            wake.wake();
        }
    }
    fn finish_retirement(&self, cell: &CellRef) {
        // The Store operation is read-only with respect to the original error
        // object, and can release its native facade without cleanup admission.
        let mut native_retained = cell.retains_native_failure();
        if native_retained {
            // At most two local shells own this reader (body and close). A
            // second fixed pass observes retirement after the second detaches;
            // it is not an unbounded wait on another owner's callbacks.
            native_retained = cell.retains_native_failure();
        }
        let close_has_exact_native_retirement = cell.close_has_exact_native_retirement();
        let closed = {
            let mut state = cell.state.lock().unwrap_or_else(|p| p.into_inner());
            if !native_retained
                && close_has_exact_native_retirement
                && !state.closing
                && state.view.is_none()
            {
                state.closed = true;
            }
            state.closed
        };
        cell.native_retained
            .store(native_retained, Ordering::Release);
        if closed && !native_retained {
            let (removed, empty) = {
                let mut gate = self.gate.lock().unwrap_or_else(|p| p.into_inner());
                let removed = gate.cells.remove(&cell.id);
                if CellWeak::ptr_eq(&gate.latest, &cell.downgrade()) {
                    gate.latest = CellWeak::new();
                }
                // Empty BTree root backing retires before the cell's node credit.
                let empty = gate
                    .cells
                    .is_empty()
                    .then(|| std::mem::take(&mut gate.cells));
                (removed, empty)
            };
            drop(empty);
            drop(removed);
        }
    }
    fn retire(&self, cell: &CellRef, forced: bool) {
        let close = {
            let mut state = cell.state.lock().unwrap_or_else(|p| p.into_inner());
            if state.preparing
                || state.closing
                || state.inflight != 0
                || (!forced && cell.handles.load(Ordering::Acquire) != 0)
            {
                return;
            }
            if state.closed || (cell.close_failure.get().is_some() && state.view.is_none()) {
                None
            } else {
                state.closing = true;
                Some(state.view.take())
            }
        };
        if let Some(view) = close {
            // No root/list/gate locks during native close or disposition work.
            let mut still_shared = None;
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                #[cfg(test)]
                reader::close_test_hook::before_native_close();
                view.map(|view| match view.try_unwrap() {
                    Ok(view) => view.consume(TenantStorageReadView::close),
                    Err(view) => {
                        still_shared = Some(view);
                        Err(anyhow::anyhow!(
                            "application source has an uncounted view alias"
                        ))
                    }
                })
                .unwrap_or(Ok(()))
            }))
            .unwrap_or_else(|payload| {
                Err(SourcePanic {
                    _payload: Mutex::new(payload),
                }
                .into())
            });
            let failed = outcome.is_err();
            if let Err(error) = outcome {
                if still_shared.is_some() {
                    // This retryable local alias refusal must not occupy the
                    // single consuming-close slot: a later actual close may
                    // fail with its own original native owner or panic.
                    cell.record_alias_failure(error);
                } else {
                    cell.record_failure(error, true);
                }
            }
            let mut state = cell.state.lock().unwrap_or_else(|p| p.into_inner());
            state.closing = false;
            state.closed = !failed;
            if let Some(view) = still_shared {
                state.view = Some(view);
            }
        }
        self.finish_retirement(cell);
        self.wake();
    }
}
impl RootPreparation {
    fn retire_points(&mut self) {
        if let Some(points) = self.points.take()
            && let Err(payload) = points.retire()
        {
            // The actual destructor ran; never fabricate a refund or infer
            // clean retirement from catching it. Retain the original payload in
            // a distinct Cell slot and let strict disposition stay Retained.
            self.cell.record_point_failure(payload);
        }
    }
    fn queue_planned_in_place(&mut self) -> Result<()> {
        ensure!(
            self.plan.is_some() && self.points.is_some() && self.queued.is_none() && !self.settled,
            "prospective source queue is not pristine"
        );
        // The ordinary completion already owns self before this provider call.
        // Store retains its actual request on a failed pre-return acquisition.
        self.queued = Some(self.roots.stores.prepare_read_view()?);
        Ok(())
    }
    pub(crate) fn capture(
        mut self,
        boundary: ApplicationBoundaryRef<'_>,
        frozen: bool,
    ) -> Result<SelectedApplication> {
        self.capture_in_place(boundary, frozen)
    }
    fn capture_in_place(
        &mut self,
        boundary: ApplicationBoundaryRef<'_>,
        frozen: bool,
    ) -> Result<SelectedApplication> {
        ensure!(!self.settled, "application source capture already settled");
        self.capture_position(boundary);
        self.finish_capture(frozen)
    }
    fn capture_position(&mut self, boundary: ApplicationBoundaryRef<'_>) {
        let mode = {
            let gate = self.roots.gate.lock().unwrap_or_else(|p| p.into_inner());
            if gate.serving {
                ApplicationSelectionMode::Serving
            } else {
                ApplicationSelectionMode::Reconstructing
            }
        };
        // Observed before the view selects its root, so a later evacuation is
        // never attributed to it; an unknown count reads as older than any.
        if let Some(evacuations) = completed_evacuations(&self.roots.stores) {
            let _ = self.cell.evacuations.set(evacuations);
        }
        let acquired = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<()> {
            #[cfg(test)]
            let originally_queued = self.queued.is_some();
            let acquired = match self.queued.take() {
                Some(queued) => queued.begin(),
                None if self.plan.is_none() => self.roots.stores.read_view(),
                None => anyhow::bail!("prospective source lost its queued reader"),
            };
            match acquired {
                Ok(view) => {
                    let view = ViewRef::new(view, self.cell._reservation.clone());
                    self.cell
                        .state
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .view = Some(view.clone());
                    #[cfg(test)]
                    if originally_queued {
                        capture_access_test_hook::after_queued_begin(
                            &view,
                            self.roots.stores.application(),
                        );
                    }
                    let workspace = self
                        .cell
                        .workspace
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .take()
                        .expect("preclaimed source workspace");
                    let result = match &self.plan {
                        Some(plan) => kasumi_raft::selected_application_at_prepared(
                            &view,
                            boundary,
                            mode,
                            &self.roots.limits,
                            workspace,
                            plan,
                            self.points.as_mut().expect("prepublished point backing"),
                        ),
                        None => kasumi_raft::selected_application_at(
                            &view,
                            boundary,
                            mode,
                            &self.roots.limits,
                            workspace,
                        ),
                    };
                    match result {
                        Ok(position) => {
                            if position.is_covered_reconstruction()
                                && let Some(predecessor) = ReplayPredecessor::capture(boundary)
                            {
                                let _ = self.cell.replay_predecessor.set(predecessor);
                            }
                            let _ = self.cell.position.set(position);
                        }
                        Err(error) => {
                            #[cfg(test)]
                            let error = capture_access_test_hook::selection_failure(error);
                            #[cfg_attr(
                                test,
                                allow(
                                    clippy::useless_conversion,
                                    reason = "The test hook already returns Anyhow; production still converts the original SelectionFailure custody."
                                )
                            )]
                            self.cell.record_failure(error.into(), false);
                        }
                    }
                    drop(view);
                }
                Err(error) => {
                    self.cell.record_failure(error, false);
                }
            }
            Ok(())
        }));
        // Preserve the original operation before invoking another destructor.
        match acquired {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                self.cell.record_failure(error, false);
            }
            Err(payload) => {
                self.cell.record_failure(
                    SourcePanic {
                        _payload: Mutex::new(payload),
                    }
                    .into(),
                    false,
                );
            }
        }
        // Loans have ended even on panic. The Cell retains its exact registered
        // view while point backing retirement records its independent outcome.
        self.retire_points();
    }
    fn finish_capture(&mut self, frozen: bool) -> Result<SelectedApplication> {
        let _ = self.cell.frozen.set(frozen);
        // Declared before the gate so unwinding releases source locks before
        // the selected owner's retirement path reacquires those same locks.
        let selected;
        let mut gate = self.roots.gate.lock().unwrap_or_else(|p| p.into_inner());
        if gate.preparations_closed && !self.cell.capture_failed() {
            self.cell.record_failure(
                anyhow::anyhow!("application source sealed during capture"),
                false,
            );
        }
        // Capture may have sampled Reconstructing before the startup handoff.
        // Settle against the same gate as that handoff; only an actually frozen
        // Generation may retain covered custody after serving starts.
        if gate.serving
            && !frozen
            && !self.cell.capture_failed()
            && self
                .cell
                .position
                .get()
                .is_some_and(Position::is_covered_reconstruction)
        {
            self.cell.record_failure(
                anyhow::anyhow!("covered application reconstruction settled after serving"),
                false,
            );
        }
        // A retirement worker may already own this Cell Arc. Set the initial
        // selected count and end preparation in the same state transition;
        // there is never a prepared=false, handles=0 success window.
        let failed = self.cell.capture_failed();
        {
            let mut state = self.cell.state.lock().unwrap_or_else(|p| p.into_inner());
            if !failed {
                self.cell.handles.store(1, Ordering::Release);
                selected = Some(SelectedApplication {
                    cell: self.cell.clone(),
                });
            } else {
                selected = None;
            }
            state.preparing = false;
            self.settled = true;
        }
        if failed {
            drop(gate);
            self.roots.retire(&self.cell, true);
            return Err(self.cell.error());
        }
        // Own the counted handle before replacing an old weak-credit alias or
        // invoking a registered wake callback. Unwind must discharge a real
        // selected owner, never leave only a numeric handle count behind.
        gate.latest = self.cell.downgrade();
        drop(gate);
        self.roots.wake();
        Ok(selected.expect("successful counted selection"))
    }
}
impl Drop for RootPreparation {
    fn drop(&mut self) {
        // Retire point buffers before cancelling/closing their actual reader.
        self.retire_points();
        if !self.settled {
            if let Some(queued) = self.queued.take() {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| queued.cancel())) {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => self.cell.record_failure(error, true),
                    Err(payload) => self.cell.record_failure(
                        SourcePanic {
                            _payload: Mutex::new(payload),
                        }
                        .into(),
                        true,
                    ),
                }
            }
            // Unused preparation owns no selected view. Every native capture
            // and fork callback is caught above with its original panic payload;
            // unrelated producer unwind remains owned by the enclosing caller.
            self.cell
                .state
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .preparing = false;
            self.roots.retire(&self.cell, true);
        }
        self.roots.wake();
    }
}
impl kasumi_raft::ApplicationSourceCustody for SourceRoots {
    fn seal_consumers(&self) {
        self.gate
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .consumers_closed = true;
        self.wake();
    }
    fn finish_reconstruction(&self) -> Result<()> {
        let mut gate = self.gate.lock().unwrap_or_else(|p| p.into_inner());
        ensure!(
            !gate.preparations_closed && !gate.consumers_closed,
            "application source closed before serving"
        );
        let latest = gate
            .latest
            .upgrade()
            .context("application selected position absent after replay")?;
        let position = latest
            .position
            .get()
            .context("application selected position failed after replay")?;
        ensure!(
            !position.is_covered_reconstruction() || latest.frozen.get() == Some(&true),
            "application replay did not reach current durable coverage"
        );
        gate.serving = true;
        Ok(())
    }
    fn poll_drain(&self, cx: &mut Context<'_>) -> Poll<DrainResult> {
        let waiter = cx.waker().clone();
        let previous = {
            let mut gate = self.gate.lock().unwrap_or_else(|p| p.into_inner());
            gate.consumers_closed = true;
            gate.preparations_closed = true;
            gate.waiter.replace(waiter)
        };
        drop(previous);
        // No later publication can spend an outstanding proposal's grant.
        self.release_publication();
        let mut cursor = None;
        let mut pending = false;
        let mut report = DrainReport::default();
        let mut retained = None;
        loop {
            let cell = {
                let gate = self.gate.lock().unwrap_or_else(|p| p.into_inner());
                match cursor {
                    None => gate.cells.first_key_value(),
                    Some(id) => gate
                        .cells
                        .range((std::ops::Bound::Excluded(id), std::ops::Bound::Unbounded))
                        .next(),
                }
                .map(|(_, cell)| cell.clone())
            };
            let Some(cell) = cell else { break };
            cursor = Some(cell.id);
            self.retire(&cell, true);
            let state = cell.state.lock().unwrap_or_else(|p| p.into_inner());
            pending |= state.preparing || state.inflight != 0 || state.closing;
            drop(state);
            let native_retained = cell.native_retained.load(Ordering::Acquire);
            for failure in [
                cell.failure.get(),
                cell.point_failure.get(),
                cell.alias_failure.get(),
                cell.close_failure.get(),
            ]
            .into_iter()
            .flatten()
            {
                let issue = DrainFailure::retained(failure.issue.clone());
                report.merge(&issue);
                if !cell.state.lock().unwrap_or_else(|p| p.into_inner()).closed || native_retained {
                    retained = Some(issue);
                }
            }
        }
        if pending {
            Poll::Pending
        } else {
            Poll::Ready(report.outcome(retained))
        }
    }
    fn is_drained(&self) -> bool {
        let gate = self.gate.lock().unwrap_or_else(|p| p.into_inner());
        gate.preparations_closed
            && gate.cells.values().all(|cell| {
                let state = cell.state.lock().unwrap_or_else(|p| p.into_inner());
                state.closed
                    && !state.preparing
                    && !state.closing
                    && state.inflight == 0
                    && !cell.native_retained.load(Ordering::Acquire)
            })
    }
}

impl kasumi_raft::ApplicationSourceCustody for SourceRootsRef {
    fn seal_consumers(&self) {
        kasumi_raft::ApplicationSourceCustody::seal_consumers(self.as_ref());
    }
    fn finish_reconstruction(&self) -> Result<()> {
        kasumi_raft::ApplicationSourceCustody::finish_reconstruction(self.as_ref())
    }
    fn poll_drain(&self, cx: &mut Context<'_>) -> Poll<DrainResult> {
        kasumi_raft::ApplicationSourceCustody::poll_drain(self.as_ref(), cx)
    }
    fn is_drained(&self) -> bool {
        kasumi_raft::ApplicationSourceCustody::is_drained(self.as_ref())
    }
}

fn add_quote(total: &mut u64, extra: u64) -> Result<()> {
    *total = total
        .checked_add(extra)
        .context("selection boundary quote overflow")?;
    Ok(())
}
/// Charge for cloning one stored membership's containers and strings.
fn membership_bytes(
    membership: &kasumi_raft::StoredMembership<u64, kasumi_raft::BasicNode>,
) -> Result<u64> {
    let membership = membership.membership();
    let configs = membership.get_joint_config();
    let mut bytes = allocated(
        configs
            .len()
            .checked_mul(std::mem::size_of::<std::collections::BTreeSet<u64>>())
            .context("membership vector quote overflow")?,
    )?;
    let set_node = allocated(11 * std::mem::size_of::<u64>() + 16 * std::mem::size_of::<usize>())?;
    for config in configs {
        // One full internal node per element also bounds clone's partially
        // occupied leaf/root nodes; Vec clone requests exactly its length.
        add_quote(
            &mut bytes,
            set_node
                .checked_mul(config.len() as u64)
                .context("membership voter quote overflow")?,
        )?;
    }
    let map_node = allocated(
        11 * (std::mem::size_of::<u64>() + std::mem::size_of::<kasumi_raft::BasicNode>())
            + 16 * std::mem::size_of::<usize>(),
    )?;
    for (_, node) in membership.nodes() {
        add_quote(&mut bytes, map_node)?;
        add_quote(&mut bytes, allocated(node.addr.len())?)?;
    }
    Ok(bytes)
}

/// Restore outlives the borrowed adapter context. Charge the concrete clone
/// before copying its membership containers and strings; drop it before grant.
pub(crate) struct RestoreSelection {
    context: kasumi_raft::SnapshotRestoreContext,
    preparation: RootPreparation,
    _reservation: Reservation,
}
impl SourceRootsRef {
    pub(crate) fn prepare_restore(
        &self,
        context: &kasumi_raft::SnapshotRestoreContext,
        prepared_owner_bytes: usize,
    ) -> Result<RestoreSelection> {
        let mut bytes = allocated(prepared_owner_bytes)?;
        add_quote(&mut bytes, allocated(context.backend_sha256.len())?)?;
        add_quote(&mut bytes, allocated(context.meta.snapshot_id.len())?)?;
        add_quote(&mut bytes, membership_bytes(&context.meta.last_membership)?)?;
        let reservation = self.admission.reserve_application_source(bytes)?;
        // The capture follows an installed snapshot, which cannot be undone:
        // queue its reader now, with its pin slot reserved, so that capture
        // cannot be refused for pin capacity.
        let mut preparation = self.prepare()?;
        preparation.queued = Some(self.stores.prepare_read_view()?);
        let context = kasumi_raft::SnapshotRestoreContext {
            mode: context.mode,
            backend_sha256: context.backend_sha256.clone(),
            meta: context.meta.clone(),
        };
        Ok(RestoreSelection {
            context,
            preparation,
            _reservation: reservation,
        })
    }
}
impl RestoreSelection {
    pub(crate) fn capture(self, frozen: bool) -> Result<SelectedApplication> {
        self.preparation
            .capture(ApplicationBoundaryRef::Snapshot(&self.context), frozen)
    }
}

impl SourceRootsRef {
    /// Serving after reconstruction, with consumers and preparations open.
    pub(crate) fn rebases_selections(&self) -> bool {
        let gate = self.gate.lock().unwrap_or_else(|p| p.into_inner());
        gate.serving && !gate.consumers_closed && !gate.preparations_closed
    }
    /// Select the node's current root at `current`'s exact applied boundary,
    /// for a Generation whose state does not change. Serving validation of the
    /// new root's applied cursor proves nothing was applied since. The old
    /// cell keeps its own root until its last handle drops. `bootstrap` is the
    /// authenticated image a selection with no applied position is checked
    /// against. None once consumers are sealed or before serving starts. The
    /// caller must publish the returned selection: dropping it unpublished
    /// would retire the latest selected position later proposals need.
    pub(crate) fn rebase(
        &self,
        current: &SelectedApplication,
        bootstrap: Option<&kasumi_store::SnapshotImage>,
    ) -> Result<Option<SelectedApplication>> {
        if !self.rebases_selections() {
            return Ok(None);
        }
        let position = current
            .cell
            .position
            .get()
            .context("selected application position absent")?;
        // A frozen Generation's covered selection has no exact serving boundary.
        ensure!(
            current.cell.frozen.get() == Some(&false) && !position.is_covered_reconstruction(),
            "only an exact unfrozen selection moves to a later root"
        );
        let applied = position.applied();
        // Charge the owned boundary before cloning its membership and strings.
        let bytes = match &applied {
            None => 0,
            Some(kasumi_raft::SelectedAppliedRef::Entry {
                membership,
                command_sha256,
                ..
            }) => {
                let mut bytes = allocated(command_sha256.len())?;
                add_quote(&mut bytes, membership_bytes(membership)?)?;
                bytes
            }
            Some(kasumi_raft::SelectedAppliedRef::Snapshot {
                meta,
                backend_sha256,
                ..
            }) => {
                let mut bytes = allocated(backend_sha256.len())?;
                add_quote(&mut bytes, allocated(meta.snapshot_id.len())?)?;
                add_quote(&mut bytes, membership_bytes(&meta.last_membership)?)?;
                bytes
            }
        };
        let _reservation = (bytes != 0)
            .then(|| self.admission.reserve_application_source(bytes))
            .transpose()?;
        let entry;
        let snapshot;
        let boundary = match applied {
            None => ApplicationBoundaryRef::Bootstrap(
                bootstrap.context("bootstrap selection requires its authenticated image")?,
            ),
            Some(kasumi_raft::SelectedAppliedRef::Entry {
                log_id,
                previous,
                membership,
                command_sha256,
            }) => {
                entry = kasumi_raft::AppliedEntryContext {
                    log_id,
                    previous,
                    membership: membership.clone(),
                    command_sha256: command_sha256.to_owned(),
                    retirement_seed: None,
                };
                ApplicationBoundaryRef::Entry(&entry)
            }
            Some(kasumi_raft::SelectedAppliedRef::Snapshot {
                meta,
                backend_sha256,
                ..
            }) => {
                snapshot = kasumi_raft::SnapshotRestoreContext {
                    mode: kasumi_raft::SnapshotRestoreMode::Reopen,
                    backend_sha256: backend_sha256.to_owned(),
                    meta: meta.clone(),
                };
                ApplicationBoundaryRef::Snapshot(&snapshot)
            }
        };
        // Serving validation selected exactly this boundary: the new root's
        // applied cursor equals the entry or snapshot, or there is none at a
        // bootstrap, and a covered capture cannot settle after serving. The
        // capture is now the latest selected position that later proposals
        // are admitted against, so nothing fallible may follow: the caller
        // publishes it at once.
        self.prepare_initial()?.capture(boundary, false).map(Some)
    }
}

// Exact native-view loans for immutable document bodies. A loan never advances
// a selected generation to the current physical root.
struct ForkPermit {
    roots: SourceRootsRef,
    parent: CellRef,
    view: Option<ViewRef>,
}
impl Drop for ForkPermit {
    fn drop(&mut self) {
        drop(self.view.take());
        {
            let mut state = self.parent.state.lock().unwrap_or_else(|p| p.into_inner());
            state.inflight -= 1;
        }
        let force = self
            .roots
            .gate
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .preparations_closed;
        self.roots.retire(&self.parent, force);
        self.roots.wake();
    }
}
#[cfg(test)]
impl SelectedApplication {
    fn begin_fork(&self) -> Result<(RootPreparation, ForkPermit)> {
        let roots = self
            .cell
            .roots
            .upgrade()
            .context("selected application registry absent")?;
        {
            let gate = roots.gate.lock().unwrap_or_else(|p| p.into_inner());
            ensure!(
                !gate.consumers_closed && !gate.preparations_closed,
                "application source consumers sealed"
            );
        }
        // Both child registry slot and its owner are funded before gate entry.
        // The second check below settles a concurrent consumer seal.
        let child = roots.prepare()?;
        let gate = roots.gate.lock().unwrap_or_else(|p| p.into_inner());
        ensure!(
            !gate.consumers_closed && !gate.preparations_closed,
            "application source consumers sealed"
        );
        let mut parent = self.cell.state.lock().unwrap_or_else(|p| p.into_inner());
        ensure!(
            !parent.preparing && !parent.closing && !parent.closed,
            "selected application parent closed"
        );
        let view = parent
            .view
            .as_ref()
            .context("selected application parent absent")?
            .clone();
        parent.inflight = parent
            .inflight
            .checked_add(1)
            .context("application source fork count overflow")?;
        drop(parent);
        drop(gate);
        Ok((
            child,
            ForkPermit {
                roots,
                parent: self.cell.clone(),
                view: Some(view),
            },
        ))
    }
    fn settle_fork(child: RootPreparation, permit: ForkPermit) -> Result<SelectedApplication> {
        let mut child = child;
        let forked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            permit.view.as_ref().expect("inflight parent").fork()
        }))
        .unwrap_or_else(|payload| {
            Err(SourcePanic {
                _payload: Mutex::new(payload),
            }
            .into())
        });
        match forked {
            Ok(view) => {
                child
                    .cell
                    .state
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .view = Some(ViewRef::new(view, child.cell._reservation.clone()));
                let _ = child.cell._metadata_parent.set(permit.parent.clone());
            }
            Err(error) => {
                child.cell.record_failure(error, false);
            }
        }
        // Seal is settled against the same gate after physical fork. An
        // accepted child is registered already; a rejected child is closed here.
        let gate = child.roots.gate.lock().unwrap_or_else(|p| p.into_inner());
        if gate.consumers_closed || gate.preparations_closed {
            child.cell.record_failure(
                anyhow::anyhow!("application source sealed during fork"),
                false,
            );
        }
        let failed = child.cell.failure.get().is_some();
        {
            let mut state = child.cell.state.lock().unwrap_or_else(|p| p.into_inner());
            if !failed {
                child.cell.handles.store(1, Ordering::Release);
            }
            state.preparing = false;
            child.settled = true;
        }
        if failed {
            drop(gate);
            child.roots.retire(&child.cell, true);
            return Err(child.cell.error());
        }
        // Forks keep only their concrete owner floor, never a decode maximum.
        let workspace = child
            .cell
            .workspace
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        drop(gate);
        drop(workspace);
        drop(permit);
        Ok(SelectedApplication {
            cell: child.cell.clone(),
        })
    }
}

#[cfg(test)]
#[path = "application_sources_tests.rs"]
pub(crate) mod tests;

// Immutable document reads.
#[path = "application_source_reader.rs"]
mod reader;
pub(crate) use reader::DocumentReader;
/// Identity and totals needed to bind a native snapshot directory to its generation.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SnapshotBoundary<S> {
    tenant: S,
    pub(crate) incarnation: S,
    pub(crate) revision: u64,
    revision_base: u64,
    document_count: u64,
    logical_bytes: u64,
}

impl<'a, S: From<&'a str>> From<&'a kasumi_types::TenantState> for SnapshotBoundary<S> {
    fn from(state: &'a kasumi_types::TenantState) -> Self {
        Self {
            tenant: state.tenant.as_str().into(),
            incarnation: state.incarnation.as_str().into(),
            revision: state.revision,
            revision_base: state.revision_base,
            document_count: state.document_count,
            logical_bytes: state.logical_bytes,
        }
    }
}
