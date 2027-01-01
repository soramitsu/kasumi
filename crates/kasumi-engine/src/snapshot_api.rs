//! Public capture and staged restore own admitted blocking work. Publishing a
//! generation is exclusively the responsibility of the Raft/storage coordinator.
use super::{TenantEngine, snapshot_bundle, validation_baseline::OwnedValidation};
use crate::{
    admission::{CancelOnDrop, DocumentReadBudget, NodeAdmission, Reservation},
    backup_verify::{VerificationDeadline, VerificationPhase, WorkerFailure},
};
use kasumi_query::QueryCancellation;
use kasumi_store::{SnapshotImage, TenantStore};
use kasumi_types::{Error, ErrorCode, Result};
use std::{
    io::{Read, Write},
    sync::Arc,
};

const WORKSPACE: u64 = 64 << 20;

/// The selected generation already knows the framed size of its logical
/// stream. Reserve that prefix before writing. Bundle metadata and archives
/// can still grow to the separate output limit.
pub(super) fn capture_reserved(
    disk: &Arc<kasumi_store::ScratchDisk>,
    limit: u64,
    logical: u64,
    write: impl FnOnce(&mut dyn Write) -> anyhow::Result<()>,
) -> anyhow::Result<SnapshotImage> {
    let mut spool = reserved_spool(disk, limit, logical)?;
    write(&mut spool)?;
    SnapshotImage::freeze(spool)
}

pub(super) fn reserved_spool(
    disk: &Arc<kasumi_store::ScratchDisk>,
    limit: u64,
    logical: u64,
) -> std::io::Result<kasumi_store::EncryptedSpool> {
    let mut spool = kasumi_store::EncryptedSpool::new(disk, limit)?;
    spool.reserve(logical)?;
    Ok(spool)
}

/// A fully verified backend image, staged without changing live state or Raft
/// applied position. Installation still requires its enclosing Raft snapshot
/// metadata and the owning coordinator's atomic publication path.
pub struct PreparedSnapshotRestore {
    image: SnapshotImage,
    tenant: String,
    incarnation: String,
    revision: u64,
}
impl PreparedSnapshotRestore {
    pub fn image(&self) -> &SnapshotImage {
        &self.image
    }
    pub fn tenant(&self) -> &str {
        &self.tenant
    }
    pub fn incarnation(&self) -> &str {
        &self.incarnation
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
}
struct Work {
    store: Arc<TenantStore>,
    token: QueryCancellation,
    deadline: VerificationDeadline,
    reservation: Arc<Reservation>,
}
impl Work {
    async fn run<T: Send + 'static, E: WorkerFailure>(
        self,
        operation: impl FnOnce(&mut Self) -> std::result::Result<T, E> + Send + 'static,
    ) -> std::result::Result<(T, Self), E> {
        self.deadline
            .blocking_with(
                self.reservation.blocking_owner(),
                self,
                |work| work.token.check(),
                operation,
            )
            .await
    }

    fn check(&self) -> anyhow::Result<()> {
        self.deadline.check()?;
        self.token.check()?;
        self.store.check_access()
    }
}
pub(super) struct CheckedIo<'a, T> {
    pub(super) io: T,
    pub(super) check: &'a dyn Fn() -> anyhow::Result<()>,
}
impl<T: Read> Read for CheckedIo<'_, T> {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        (self.check)().map_err(super::snapshot_encoding_failure::checked_io_failure)?;
        self.io.read(bytes)
    }
}
impl<T: Write> Write for CheckedIo<'_, T> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        (self.check)().map_err(super::snapshot_encoding_failure::checked_io_failure)?;
        self.io.write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        (self.check)().map_err(super::snapshot_encoding_failure::checked_io_failure)?;
        self.io.flush()
    }
}
fn error(error: anyhow::Error) -> Error {
    super::snapshot_encoding_failure::encoding_error(error)
}
impl TenantEngine {
    fn admitted_snapshot_store(&self, admission: &NodeAdmission) -> Result<Arc<TenantStore>> {
        let store =
            self.snapshot_store.get().cloned().ok_or_else(|| {
                Error::new(ErrorCode::Unavailable, "snapshot storage not installed")
            })?;
        admission
            .memory()
            .require_store_memory(&store)
            .map_err(|_| {
                Error::new(
                    ErrorCode::Conflict,
                    "snapshot admission and physical storage memory owners differ",
                )
            })?;
        Ok(store)
    }
    /// Capture a complete backend bundle, including retained audit ciphertext.
    /// This image is not a Raft LogId/membership envelope and cannot independently
    /// overwrite a running group. Timeout/cancellation drains owned work rather
    /// than releasing storage ownership or its byte charge prematurely.
    pub async fn snapshot(
        &self,
        admission: Arc<NodeAdmission>,
        timeout_ms: u64,
    ) -> std::result::Result<SnapshotImage, crate::SnapshotFailure> {
        let store = self.admitted_snapshot_store(&admission)?;
        let deadline = VerificationDeadline::new(timeout_ms).map_err(error)?;
        let token = QueryCancellation::default();
        let _cancel = CancelOnDrop(token.clone());
        let generation = self.generation()?;
        let logical = generation.encoded_snapshot_bytes()?;
        let retention = &generation.state.audit_retention;
        let maximum = logical
            .checked_add(retention.archive_bytes)
            .and_then(|bytes| bytes.checked_add(logical.div_ceil(64 << 10).checked_mul(9)?))
            .and_then(|bytes| bytes.checked_add(retention.archive_segments.checked_mul(9)?))
            .and_then(|bytes| bytes.checked_add((64 << 10) + 128))
            .ok_or_else(|| Error::new(ErrorCode::ResourceExhausted, "snapshot size overflow"))?;
        let work = Work {
            store,
            token: token.clone(),
            deadline,
            reservation: Arc::new(admission.reserve(WORKSPACE, Some(token))?),
        };
        let output = work
            .run(move |work| -> anyhow::Result<_> {
                work.check()?;
                let image =
                    capture_reserved(work.store.scratch_disk(), maximum, logical, |writer| {
                        let mut checked = CheckedIo {
                            io: writer,
                            check: &|| work.check(),
                        };
                        snapshot_bundle::write(&generation, &work.store, &mut checked)
                    })?;
                work.check()?;
                Ok(image)
            })
            .await
            .map_err(error)?;
        output.1.check().map_err(error)?;
        Ok(output.0)
    }

    /// Verify and stage a complete backend snapshot without publishing it. The
    /// logical allocation budget comes from a complete bounded framing pass,
    /// never from an unauthenticated claimed length alone. The owning Raft or
    /// stopped-installation coordinator remains responsible for installation.
    pub async fn prepare_snapshot_restore(
        self: &Arc<Self>,
        image: SnapshotImage,
        admission: Arc<NodeAdmission>,
        timeout_ms: u64,
    ) -> std::result::Result<PreparedSnapshotRestore, crate::SnapshotFailure> {
        let store = self.admitted_snapshot_store(&admission)?;
        let deadline = VerificationDeadline::new(timeout_ms).map_err(error)?;
        let token = QueryCancellation::default();
        let _cancel = CancelOnDrop(token.clone());
        let prior = OwnedValidation::capture(self.clone())?;
        let work = Work {
            store,
            token: token.clone(),
            deadline,
            reservation: Arc::new(admission.reserve(WORKSPACE, Some(token))?),
        };
        let wait_phase = VerificationPhase::start("public_restore.wait", Some(deadline));
        let output = work
            .run(
                move |work| -> std::result::Result<_, kasumi_store::ScratchOperationFailure> {
                    let layout = kasumi_store::ScratchOperationFailure::ordinary(|| {
                        work.check()?;
                        let phase =
                            VerificationPhase::start("public_restore.framing", Some(deadline));
                        let layout = snapshot_bundle::inspect(&mut CheckedIo {
                            io: image.reader(),
                            check: &|| work.check(),
                        })?;
                        phase.complete();
                        let additional = layout
                            .materialization_workspace()?
                            .checked_sub(WORKSPACE)
                            .ok_or_else(|| anyhow::anyhow!("snapshot workspace overflow"))?;
                        Arc::get_mut(&mut work.reservation)
                            .ok_or_else(|| anyhow::anyhow!("snapshot workspace already shared"))?
                            .reserve_additional(additional)?;
                        Ok(layout)
                    })?;
                    let document_budget = kasumi_store::ScratchOperationFailure::ordinary(|| {
                        let capacity = layout.document_workspace()?;
                        if capacity == 0 {
                            return Ok(None);
                        }
                        Ok(Some(DocumentReadBudget::bind_shared(
                            &admission,
                            work.reservation.clone(),
                            layout.materialization_base_workspace()?,
                            capacity,
                        )?))
                    })?;
                    let document_scope = kasumi_store::ScratchOperationFailure::ordinary(|| {
                        document_budget
                            .map(|budget| budget.enter())
                            .transpose()
                            .map_err(Into::into)
                    })?;
                    let phase = VerificationPhase::start("public_restore.decode", Some(deadline));
                    let generation = snapshot_bundle::read_checked(
                        prior.engine(),
                        &prior.baseline(),
                        &mut CheckedIo {
                            io: image.reader(),
                            check: &|| work.check(),
                        },
                        Some(layout),
                        // A public restore installs a transported bundle.
                        false,
                        &|| work.check(),
                    )?;
                    phase.complete();
                    kasumi_store::ScratchOperationFailure::ordinary(|| {
                        work.check()?;
                        let prepared = PreparedSnapshotRestore {
                            image,
                            tenant: generation.state.tenant.clone(),
                            incarnation: generation.state.incarnation.clone(),
                            revision: generation.state.revision,
                        };
                        // The unpublished logical state drops before returning a small image
                        // handle; its proportional reservation does not become a long lease.
                        let phase =
                            VerificationPhase::start("public_restore.discard", Some(deadline));
                        drop(generation);
                        drop(prior);
                        drop(document_scope);
                        phase.complete();
                        Ok(prepared)
                    })
                },
            )
            .await
            .map_err(crate::SnapshotFailure::from)?;
        output.1.check().map_err(error)?;
        wait_phase.complete();
        Ok(output.0)
    }

    /// A target is already on a blocking worker. Its decode scope has
    /// retired, so fund local archive verification separately just as
    /// verify_bootstrap_dependencies_owned does for ordinary startup.
    pub(crate) fn verify_target_dependencies(
        &self,
        admission: &Arc<NodeAdmission>,
        check: impl Fn() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        check()?;
        self.admitted_snapshot_store(admission)?;
        if self
            .generation()?
            .state
            .audit_retention
            .archive_head
            .is_some()
        {
            let _workspace = admission.reserve(WORKSPACE, None)?;
            self.verify_bootstrap_dependencies_checked(&check)?;
        }
        check()
    }

    pub(crate) fn verify_bootstrap_dependencies_checked(
        &self,
        check: impl Fn() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let generation = self.generation()?;
        if generation.state.audit_retention.archive_head.is_some() {
            let store = self
                .snapshot_store
                .get()
                .ok_or_else(|| anyhow::anyhow!("bootstrap archive store not installed"))?;
            snapshot_bundle::verify_local_checked(&generation, store, check)?;
        }
        Ok(())
    }
    pub(crate) async fn verify_bootstrap_dependencies_owned(
        self: &Arc<Self>,
        admission: Arc<NodeAdmission>,
    ) -> anyhow::Result<()> {
        let store = self.admitted_snapshot_store(&admission)?;
        if self
            .generation()?
            .state
            .audit_retention
            .archive_head
            .is_none()
        {
            return Ok(());
        }
        let deadline = VerificationDeadline::new(600_000)?;
        let token = QueryCancellation::default();
        let _cancel = CancelOnDrop(token.clone());
        let engine = self.clone();
        let work = Work {
            store,
            token: token.clone(),
            deadline,
            reservation: Arc::new(admission.reserve(WORKSPACE, Some(token))?),
        };
        let (_, work) = work
            .run(move |work| -> anyhow::Result<()> {
                work.check()?;
                engine.verify_bootstrap_dependencies_checked(|| work.check())?;
                work.check()?;
                Ok(())
            })
            .await?;
        work.check()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn snapshot_deadlines_keep_unavailable_in_checks_and_waits() {
        let deadline = VerificationDeadline::new(1).unwrap();
        let expired = deadline
            .run(std::future::pending::<()>())
            .await
            .unwrap_err();
        for original in [expired, deadline.check().unwrap_err()] {
            let classified = error(original);
            assert_eq!(classified.code, ErrorCode::Unavailable);
            assert_eq!(classified.message, "backup verification deadline expired");
        }
        assert_eq!(
            error(VerificationDeadline::new(0).err().unwrap()).code,
            ErrorCode::InvalidArgument
        );
    }

    #[tokio::test]
    async fn snapshot_worker_failure_is_unavailable() {
        let stopped = tokio::spawn(async { panic!("injected snapshot worker failure") })
            .await
            .unwrap_err();
        assert_eq!(error(stopped.into()).code, ErrorCode::Unavailable);
    }

    #[test]
    fn snapshot_io_errors_preserve_availability_and_integrity() {
        for (kind, expected) in [
            (std::io::ErrorKind::TimedOut, ErrorCode::Unavailable),
            (std::io::ErrorKind::StorageFull, ErrorCode::Unavailable),
            (std::io::ErrorKind::InvalidData, ErrorCode::Corruption),
            (std::io::ErrorKind::UnexpectedEof, ErrorCode::Corruption),
        ] {
            assert_eq!(error(std::io::Error::from(kind).into()).code, expected);
        }
    }
}
