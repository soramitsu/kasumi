//! One complete-graph verifier shared by current administrative readback and
//! empty-target restore. Reader implementations own their authority boundary.
use crate::{
    admission::{NodeAdmission, Reservation, WorkRegistration},
    backup_format::*,
};
use kasumi_types::*;
use sha2::{Digest, Sha256};
use std::{
    borrow::Borrow,
    future::Future,
    io::{Read, Seek, SeekFrom, Write},
    sync::Arc,
};
#[path = "backup_history_work.rs"]
mod history_work;
#[path = "backup_replay.rs"]
mod replay;
#[cfg(test)]
pub(crate) use replay::REPLAY_BYTES;
pub(crate) use replay::Replay;
#[path = "backup_phase.rs"]
mod phase;
pub(crate) use phase::{VerificationPhase, decode_progress};

pub(crate) struct VerificationWork {
    _permit: tokio::sync::OwnedSemaphorePermit,
    _registration: WorkRegistration,
    target: Option<(
        Arc<crate::TargetLifecycleInvocation>,
        kasumi_query::QueryCancellation,
        Arc<crate::TargetRequestAdmission>,
    )>,
}
impl VerificationWork {
    pub(crate) fn for_target(
        registration: WorkRegistration,
        permit: tokio::sync::OwnedSemaphorePermit,
        target: Arc<crate::TargetLifecycleInvocation>,
        token: kasumi_query::QueryCancellation,
        admission: Arc<crate::TargetRequestAdmission>,
    ) -> Arc<Self> {
        Arc::new(Self {
            _permit: permit,
            _registration: registration,
            target: Some((target, token, admission)),
        })
    }
    pub(crate) fn check(&self) -> Result<()> {
        if let Some((target, token, admission)) = &self.target {
            admission.check()?;
            token.check()?;
            target.check()?;
        }
        Ok(())
    }
    pub(crate) fn binds(&self, target: &crate::TargetLifecycleInvocation) -> bool {
        self.target
            .as_ref()
            .is_some_and(|(actual, _, _)| Arc::ptr_eq(actual.gate(), target.gate()))
    }
    pub fn new(
        registration: WorkRegistration,
        permit: tokio::sync::OwnedSemaphorePermit,
    ) -> Arc<Self> {
        Arc::new(Self {
            _permit: permit,
            _registration: registration,
            target: None,
        })
    }
}

pub(crate) trait BackupReader: Sync {
    fn scratch_disk(&self) -> &Arc<kasumi_store::ScratchDisk>;
    fn tenant(&self) -> &str;
    fn session_key_catalog(&self) -> &str;
    fn work_registration(&self) -> Option<Arc<VerificationWork>>;
    fn cancellation(&self) -> Option<kasumi_query::QueryCancellation>;
    fn check_access(&self) -> impl Future<Output = anyhow::Result<()>> + Send;
    fn authorize_state<'a>(
        &'a self,
        state: &'a TenantState,
    ) -> impl Future<Output = anyhow::Result<()>> + Send + 'a;
    type AuditSegment: Borrow<AuditArchiveReference> + Send;
    fn audit_publication(
        &self,
        segment: Self::AuditSegment,
    ) -> Option<(
        Arc<kasumi_store::TenantStore>,
        kasumi_store::PreparedAuditSegment,
    )>;
    fn audit_dependency<'a>(
        &'a self,
        state: &'a VerifiedState,
        root: &'a kasumi_store::StoragePurpose,
        link: &'a AuditArchiveLink,
    ) -> impl Future<Output = anyhow::Result<Self::AuditSegment>> + Send + 'a;
    fn object<'a>(
        &'a self,
        id: uuid::Uuid,
        max_plaintext: usize,
        expected_ciphertext: Option<&'a str>,
        history: bool,
    ) -> impl Future<Output = anyhow::Result<kasumi_store::BackupContents>> + Send + 'a;
}

/// This private graph boundary authorizes the exact original application purpose
/// from authenticated state/lineage before fresh unwrap and AEAD verification.
pub(crate) async fn verify_audit_dependency(
    state: &TenantState,
    root: &kasumi_store::StoragePurpose,
    store: &kasumi_store::TenantStore,
    ciphertext: &[u8],
    link: &AuditArchiveLink,
) -> anyhow::Result<AuditArchiveReference> {
    let dependency = kasumi_store::InspectedAuditDependency::from_link(ciphertext, link)?;
    anyhow::ensure!(
        dependency.source_tenant() == state.tenant
            && dependency.reference().stream_id == state.audit_retention.stream_id,
        "backup audit stream differs"
    );
    crate::authorize_audit_source(state, root, dependency.source_purpose())?;
    let verified = store
        .verify_historical_audit(&dependency, dependency.source_purpose())
        .await?;
    Ok(verified.reference().clone())
}

pub(crate) async fn verify_indexed_audit_dependency(
    state: &VerifiedState,
    root: &kasumi_store::StoragePurpose,
    store: &kasumi_store::TenantStore,
    ciphertext: &[u8],
    link: &AuditArchiveLink,
) -> anyhow::Result<AuditArchiveReference> {
    let dependency = indexed_audit_dependency(state, root, ciphertext, link)?;
    Ok(store
        .verify_historical_audit(&dependency, dependency.source_purpose())
        .await?
        .reference()
        .clone())
}

pub(crate) fn indexed_audit_dependency<'a>(
    state: &VerifiedState,
    root: &kasumi_store::StoragePurpose,
    ciphertext: &'a [u8],
    link: &AuditArchiveLink,
) -> anyhow::Result<kasumi_store::InspectedAuditDependency<'a>> {
    let dependency = kasumi_store::InspectedAuditDependency::from_link(ciphertext, link)?;
    anyhow::ensure!(
        dependency.source_tenant() == state.metadata().tenant
            && dependency.reference().stream_id == state.metadata().audit_retention.stream_id,
        "backup audit stream differs"
    );
    state.authorize_source(root, dependency.source_purpose())?;
    Ok(dependency)
}

/// What a blocking worker's failure leaves in the node's drain report when no
/// caller receives it. Typed native custody stays with its own registry; the
/// report keeps a marker, as a database drain does for a failed custody detach.
pub(crate) trait WorkerFailure: From<anyhow::Error> + Send + 'static {
    fn unclaimed(self) -> anyhow::Error;
    fn original(&self) -> Option<&anyhow::Error>;
    fn matches_stop(&self, stop: &Error) -> bool;
}
impl WorkerFailure for anyhow::Error {
    fn original(&self) -> Option<&anyhow::Error> {
        Some(self)
    }
    fn unclaimed(self) -> anyhow::Error {
        self
    }
    fn matches_stop(&self, stop: &Error) -> bool {
        crate::state::snapshot_encoding_failure::causes(self)
            .any(|cause| cause.downcast_ref::<Error>() == Some(stop))
    }
}
impl WorkerFailure for kasumi_store::ScratchOperationFailure {
    fn original(&self) -> Option<&anyhow::Error> {
        match self {
            Self::Operation(e) => Some(e),
            _ => None,
        }
    }
    fn unclaimed(self) -> anyhow::Error {
        match self {
            Self::Operation(original) => original,
            custody => anyhow::anyhow!("{custody}"),
        }
    }
    fn matches_stop(&self, stop: &Error) -> bool {
        matches!(self, Self::Operation(error) if error.matches_stop(stop))
    }
}
impl WorkerFailure for crate::SnapshotFailure {
    fn original(&self) -> Option<&anyhow::Error> {
        self.source_error()
    }
    fn unclaimed(self) -> anyhow::Error {
        self.into_scratch_failure().unclaimed()
    }
    fn matches_stop(&self, stop: &Error) -> bool {
        match self {
            Self::Operation(error) => error == stop,
            Self::Source(error) => error.matches_stop(stop),
            Self::AdmissionRefused(_) | Self::Creation(_) => false,
        }
    }
}
struct Unclaimed<E>(E);
impl<E: WorkerFailure> From<Unclaimed<E>> for anyhow::Error {
    fn from(failure: Unclaimed<E>) -> Self {
        failure.0.unclaimed()
    }
}

/// A node's table of blocking children started nothing: every slot holds a
/// running child or retained evidence, or the process is exiting.
pub(crate) fn child_refused(refused: kasumi_serving::ChildRefused) -> Error {
    let code = match refused {
        kasumi_serving::ChildRefused::Full => ErrorCode::ResourceExhausted,
        kasumi_serving::ChildRefused::Sealed => ErrorCode::Unavailable,
    };
    Error::new(code, refused.to_string())
}

#[derive(Clone, Copy)]
pub(crate) struct VerificationDeadline(tokio::time::Instant);
impl VerificationDeadline {
    pub fn new(timeout_ms: u64) -> anyhow::Result<Self> {
        if !(1..=600_000).contains(&timeout_ms) {
            return Err(Error::new(
                ErrorCode::InvalidArgument,
                "backup verification timeout outside bounds",
            )
            .into());
        }
        Ok(Self(
            tokio::time::Instant::now() + std::time::Duration::from_millis(timeout_ms),
        ))
    }
    pub fn check(self) -> anyhow::Result<()> {
        if tokio::time::Instant::now() >= self.0 {
            return Err(Self::expired_error().into());
        }
        Ok(())
    }
    pub async fn run<T>(self, future: impl Future<Output = T>) -> anyhow::Result<T> {
        self.check()?;
        tokio::time::timeout_at(self.0, future)
            .await
            .map_err(|_| Self::expired_error().into())
    }
    fn expired_error() -> Error {
        Error::new(
            ErrorCode::Unavailable,
            "backup verification deadline expired",
        )
    }
    /// Run `work` on a blocking child that the node's memory core retains.
    /// An expired deadline or a cancelled caller gives up only its claim: the
    /// child keeps its reservation and work registration until it returns, and
    /// `NodeAdmission::drain_blocking_children` joins it. Its panic, or a
    /// failure that neither this caller nor a stop explains, stays there.
    pub async fn blocking<T, E, F>(
        self,
        reservation: Arc<Reservation>,
        registration: Option<Arc<VerificationWork>>,
        work: F,
    ) -> std::result::Result<T, E>
    where
        T: Send + 'static,
        E: WorkerFailure,
        F: FnOnce() -> std::result::Result<T, E> + Send + 'static,
    {
        struct Resources {
            _reservation: Arc<Reservation>,
            registration: Option<Arc<VerificationWork>>,
        }
        let owner = reservation.blocking_owner();
        let resources = Resources {
            _reservation: reservation,
            registration,
        };
        let (value, _) = self
            .blocking_with(
                owner,
                resources,
                |resources| {
                    resources
                        .registration
                        .as_ref()
                        .map_or(Ok(()), |work| work.check())
                },
                |_| work(),
            )
            .await?;
        Ok(value)
    }

    /// Retain the original join and its resources together, including a
    /// uniquely owned reservation that a restore must grow after inspecting
    /// the image. The output drops before the charge and work registration.
    pub(crate) async fn blocking_with<R, T, E>(
        self,
        owner: Arc<crate::admission::MemoryCore>,
        resources: R,
        check: impl Fn(&R) -> Result<()> + Send + 'static,
        work: impl FnOnce(&mut R) -> std::result::Result<T, E> + Send + 'static,
    ) -> std::result::Result<(T, R), E>
    where
        R: Send + 'static,
        T: Send + 'static,
        E: WorkerFailure,
    {
        self.blocking_named(
            ("verification.blocking_wait", "verification.blocking_worker"),
            owner,
            resources,
            check,
            work,
        )
        .await
    }

    /// `blocking_with` under the caller's own wait and worker phase names, so
    /// repeated bounded children stay separately attributable in timings.
    pub(crate) async fn blocking_named<R, T, E>(
        self,
        (wait_phase, worker_phase): (&'static str, &'static str),
        owner: Arc<crate::admission::MemoryCore>,
        mut resources: R,
        check: impl Fn(&R) -> Result<()> + Send + 'static,
        work: impl FnOnce(&mut R) -> std::result::Result<T, E> + Send + 'static,
    ) -> std::result::Result<(T, R), E>
    where
        R: Send + 'static,
        T: Send + 'static,
        E: WorkerFailure,
    {
        let phase = VerificationPhase::start(wait_phase, Some(self));
        self.check().map_err(E::from)?;
        // A replay reader waits for async filesystem reads. Those reads
        // may need the runtime's only blocking thread, so the reader must
        // use a separate child under the same bounded ownership and drain.
        let driver = replay::DRIVER.try_with(Clone::clone).ok();
        let independent = driver.is_some();
        let run = move || {
            let phase = VerificationPhase::start(worker_phase, Some(self));
            let check_stop = |resources: &R| {
                if tokio::time::Instant::now() >= self.0 {
                    Err(Self::expired_error())
                } else {
                    check(resources)
                }
            };
            let stopped = |error: Error| {
                kasumi_serving::ChildFailure::Stopped(Unclaimed(E::from(error.into())))
            };
            check_stop(&resources).map_err(stopped)?;
            let value = if independent {
                replay::worker(|| work(&mut resources)).map_err(replay::recover)
            } else {
                work(&mut resources)
            };
            let value = value.map_err(|error| {
                // Cancellation may coincide with an independent storage failure.
                // Only the original cancellation/deadline is an expected stop.
                if driver.as_ref().is_some_and(|d| d.stopped(&error))
                    || check_stop(&resources).is_err_and(|stop| error.matches_stop(&stop))
                {
                    kasumi_serving::ChildFailure::Stopped(Unclaimed(error))
                } else {
                    kasumi_serving::ChildFailure::Failed(Unclaimed(error))
                }
            })?;
            check_stop(&resources).map_err(stopped)?;
            phase.complete();
            Ok((value, resources))
        };
        let children = owner.blocking_children();
        let started = if independent {
            children.start_thread(run)
        } else {
            children.start(run)
        };
        let waited = match started {
            Ok(call) => self.run(call.wait()).await,
            Err(refused) => Err(child_refused(refused).into()),
        };
        let output = waited
            .map_err(E::from)?
            .map_err(|lost| E::from(anyhow::Error::new(lost)))?
            .map_err(|failure| failure.0)?;
        phase.complete();
        Ok(output)
    }
}

pub(crate) struct VerifiedBackup {
    pub replay: Replay,
    pub state: VerifiedState,
    pub bytes: Option<kasumi_store::SnapshotImage>,
    pub checkpoint: FullBackupCheckpoint,
    pub source_purpose: kasumi_store::StoragePurpose,
    pub _reservation: Arc<Reservation>,
    pub _registration: Option<Arc<VerificationWork>>,
}

/// A private receipt for the canonical bytes emitted from an already validated
/// committed generation. It is never accepted from a request or durable object.
pub(crate) struct ResidentCapture {
    pub generation: Arc<crate::Generation>,
    pub bytes: u64,
    pub sha256: String,
    pub source: kasumi_store::StoragePurpose,
}
pub(crate) enum VerifiedState {
    Captured(Arc<crate::Generation>),
    Indexed(Box<crate::state::snapshot_validation::ValidatedApplicationSnapshot>),
}
impl VerifiedState {
    fn verification_workspace(&self) -> anyhow::Result<u64> {
        match self {
            Self::Captured(_) => Ok(64 << 20),
            Self::Indexed(state) => state.index().summary().index_workspace(),
        }
    }
    /// Metadata fields only; record maps are accessed explicitly below so an
    /// indexed header cannot accidentally masquerade as a complete TenantState.
    pub(crate) fn metadata(&self) -> &TenantState {
        match self {
            Self::Captured(generation) => &generation.state,
            Self::Indexed(state) => state.header(),
        }
    }
    pub(crate) fn authorize_source(
        &self,
        root: &kasumi_store::StoragePurpose,
        source: &kasumi_store::StoragePurpose,
    ) -> anyhow::Result<()> {
        match self {
            Self::Captured(generation) => {
                crate::authorize_audit_source(&generation.state, root, source)
            }
            Self::Indexed(state) => state.authorize_source(root, source),
        }
    }
    pub(crate) fn collection(&self, name: &str) -> anyhow::Result<CollectionState> {
        match self {
            Self::Indexed(state) => state.collection(name),
            _ => self
                .metadata()
                .collections
                .get(name)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("backup collection absent")),
        }
    }
    pub(crate) fn archived(
        &self,
        collection: &str,
        id: &str,
    ) -> anyhow::Result<Arc<ArchivedDocument>> {
        match self {
            Self::Indexed(state) => state.archived(collection, id),
            _ => self
                .metadata()
                .collections
                .get(collection)
                .and_then(|c| c.archived_documents.get(id))
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("backup archived reference absent")),
        }
    }
    pub(crate) fn records(
        &self,
        kind: u8,
        primary: Option<&str>,
    ) -> anyhow::Result<
        Box<dyn Iterator<Item = anyhow::Result<crate::snapshot_codec::Record>> + Send + '_>,
    > {
        match self {
            Self::Indexed(state) => Ok(Box::new(state.index().cursor(kind, primary)?)),
            Self::Captured(generation) if kind == 21 => {
                let primary = primary.map(str::to_owned);
                Ok(Box::new(
                    generation
                        .terminals
                        .records()
                        .map(|row| {
                            row.map(|row| crate::snapshot_codec::Record::Terminal(Box::new(row)))
                        })
                        .filter(move |record| {
                            primary.as_ref().is_none_or(|key| {
                                record
                                    .as_ref()
                                    .map_or(true, |record| record.order().1 == *key)
                            })
                        }),
                ))
            }
            Self::Captured(generation) if kind == 22 => {
                let primary = primary.map(str::to_owned);
                Ok(Box::new(
                    generation
                        .target_resolutions
                        .records()
                        .map(|row| {
                            row.map(|row| {
                                crate::snapshot_codec::Record::TargetResolution(Box::new(row))
                            })
                        })
                        .filter(move |record| {
                            primary.as_ref().is_none_or(|key| {
                                record
                                    .as_ref()
                                    .map_or(true, |record| record.order().1 == *key)
                            })
                        }),
                ))
            }
            Self::Captured(generation) => crate::snapshot_codec::records_with_resolver(
                &generation.state,
                kind,
                primary,
                generation.document_resolver(),
            ),
        }
    }
}

/// Wait and worker phases of each resident chunk's private staging child.
const RESIDENT_STAGING_PHASES: (&str, &str) = ("verify.chunk_staging_wait", "verify.chunk_staging");

/// The private resident image and digest that accept authenticated chunks in
/// canonical order. A node-retained blocking child owns them for exactly one
/// chunk while the caller downloads and authenticates the next object. An
/// abandoned child keeps them, the reservation and the work registration until
/// it returns, as every verification child does.
struct ResidentStaging {
    spool: Option<(
        replay::Resident,
        Box<crate::snapshot_codec::StreamInspector>,
    )>,
    captured: Option<Sha256>,
    _reservation: Arc<Reservation>,
    _overlap: Option<Reservation>,
    registration: Option<Arc<VerificationWork>>,
    cancellation: Option<kasumi_query::QueryCancellation>,
}

/// A chunk bound to its page entry by object ID, ciphertext digest, AEAD,
/// revision and length. Its plaintext digest is checked before any of its bytes
/// enter the private image or the captured digest.
struct AuthenticatedChunk {
    snapshot: zeroize::Zeroizing<Vec<u8>>,
    plaintext_sha256: String,
}

impl ResidentStaging {
    fn reserve_overlap(
        admission: &Arc<NodeAdmission>,
        chunks: u64,
        cancellation: Option<kasumi_query::QueryCancellation>,
    ) -> Result<Option<Reservation>> {
        if chunks < 2 {
            return Ok(None);
        }
        // Decryption retains the 32-byte integrity prefix in the Vec's
        // capacity. Allow a page for the prefix, digest and child bookkeeping.
        match admission.reserve_waiting(CHUNK_BYTES as u64 + 4096, cancellation.clone()) {
            Ok(credit) => Ok(Some(credit)),
            Err(error) if error.code == ErrorCode::ResourceExhausted => {
                // Cancellation and ordinary budget pressure share this code.
                // Only a live request may fall back to sequential staging.
                if let Some(token) = cancellation {
                    token.check()?;
                }
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn check(&self) -> Result<()> {
        if let Some(work) = &self.registration {
            work.check()?;
        }
        if let Some(token) = &self.cancellation {
            token.check()?;
        }
        Ok(())
    }

    fn stage(
        &mut self,
        chunk: AuthenticatedChunk,
        deadline: VerificationDeadline,
    ) -> anyhow::Result<()> {
        let snapshot = chunk.snapshot.as_slice();
        anyhow::ensure!(
            hex::encode(Sha256::digest(snapshot)) == chunk.plaintext_sha256,
            "full backup chunk plaintext differs"
        );
        if let Some(hash) = &mut self.captured {
            hash.update(snapshot);
        }
        if let Some((spool, inspector)) = &mut self.spool {
            // Inspect the same authenticated bytes that enter the private
            // image. The later canonical visit checks the frozen image
            // independently against these bounds before publication.
            spool.push(snapshot, |block| {
                deadline.check()?;
                if let Some(work) = &self.registration {
                    work.check()?;
                }
                if let Some(token) = &self.cancellation {
                    token.check()?;
                }
                inspector.push(block)
            })?;
        }
        Ok(())
    }

    /// Stage one chunk on a retained blocking child and take the image back.
    async fn accept(
        staging: &mut Option<Self>,
        owner: &Arc<crate::admission::MemoryCore>,
        chunk: AuthenticatedChunk,
        deadline: VerificationDeadline,
    ) -> anyhow::Result<()> {
        let resources = staging
            .take()
            .ok_or_else(|| anyhow::anyhow!("resident staging was not returned"))?;
        let ((), resources) = deadline
            .blocking_named(
                RESIDENT_STAGING_PHASES,
                owner.clone(),
                resources,
                Self::check,
                move |staging| staging.stage(chunk, deadline),
            )
            .await?;
        *staging = Some(resources);
        Ok(())
    }
}

/// Checked, constant-space commitment to catalogs in canonical graph traversal
/// order. Repeated catalogs remain records; no tenant-sized de-duplication set.
struct KeyLineage {
    hash: Sha256,
    count: u64,
}
impl KeyLineage {
    fn new() -> Self {
        let mut hash = Sha256::new();
        hash.update(b"kasumi.full-backup-key-catalog-stream.v1\0");
        Self { hash, count: 0 }
    }
    fn add(&mut self, digest: &str) -> Result<()> {
        validate_sha256(digest)?;
        self.count = self.count.checked_add(1).ok_or_else(|| {
            Error::new(
                ErrorCode::ResourceExhausted,
                "backup key record count overflow",
            )
        })?;
        self.hash.update([1]);
        self.hash.update(
            hex::decode(digest)
                .map_err(|_| Error::new(ErrorCode::Corruption, "invalid key catalog digest"))?,
        );
        Ok(())
    }
    fn add_audit(&mut self, key: &AuditArchiveKeyDependency) -> anyhow::Result<()> {
        self.count = self
            .count
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("backup key record count overflow"))?;
        let encoded = serde_json::to_vec(key)?;
        anyhow::ensure!(
            encoded.len() <= 16 << 10,
            "audit key dependency exceeds limit"
        );
        self.hash.update([2]);
        self.hash.update((encoded.len() as u64).to_be_bytes());
        self.hash.update(encoded);
        Ok(())
    }
    fn finish(mut self) -> String {
        self.hash.update([0]);
        self.hash.update(self.count.to_be_bytes());
        hex::encode(self.hash.finalize())
    }
}

pub(crate) async fn verify(
    reader: &impl BackupReader,
    backup_id: uuid::Uuid,
    admission: &Arc<NodeAdmission>,
    deadline: VerificationDeadline,
    capture: Option<ResidentCapture>,
) -> std::result::Result<VerifiedBackup, kasumi_store::ScratchOperationFailure> {
    let (
        manifest,
        manifest_ciphertext_sha256,
        source_purpose,
        mut key_catalogs,
        reservation,
        ownership,
        spool,
        pages,
        mut replay,
        phase,
    ) = async {
        let phase = VerificationPhase::start("verify.manifest", Some(deadline));
        reader.check_access().await?;
        // Bound the envelope before trusting its declared resident size.
        let reservation = admission.reserve(
            (MANIFEST_BYTES * 3 + (8 << 20)) as u64,
            reader.cancellation(),
        )?;
        let envelope = reader
            .object(backup_id, MANIFEST_BYTES, None, false)
            .await?;
        let manifest_ciphertext_sha256 = envelope.ciphertext_sha256.clone();
        let source_purpose = envelope.source_purpose.clone();
        let mut key_catalogs = KeyLineage::new();
        key_catalogs.add(reader.session_key_catalog())?;
        key_catalogs.add(&envelope.key_catalog_sha256)?;
        let manifest: FullBackupManifest = serde_json::from_slice(&envelope.snapshot)?;
        manifest.validate()?;
        source_purpose
            .validate_application_identity(&manifest.tenant, &manifest.source_incarnation)?;
        anyhow::ensure!(
            manifest.tenant == reader.tenant() && manifest.revision == envelope.revision,
            "full backup manifest identity differs"
        );
        drop(envelope);
        drop(reservation);
        if let Some(capture) = &capture {
            let state = &capture.generation.state;
            anyhow::ensure!(
                capture.bytes == manifest.resident_bytes
                    && capture.sha256 == manifest.resident_sha256
                    && capture.source == source_purpose
                    && state.tenant == manifest.tenant
                    && state.incarnation == manifest.source_incarnation
                    && state.revision == manifest.revision,
                "backup differs from exact captured generation"
            );
        }
        let reservation = Arc::new(admission.reserve(
            if capture.is_some() {
                64 << 20
            } else {
                128 << 20
            },
            reader.cancellation(),
        )?);
        let ownership = reader.work_registration();
        phase.complete();
        let phase = VerificationPhase::start("verify.page_chain", Some(deadline));
        // Walk the authenticated reverse page chain into an encrypted fixed-slot
        // spool. Reversing it needs one page of workspace, independent of backup size.
        let page_budget = manifest
            .page_count
            .checked_mul((PAGE_BYTES + 8) as u64)
            .ok_or_else(|| anyhow::anyhow!("backup page count overflow"))?;
        let mut pages = kasumi_store::EncryptedSpool::new(reader.scratch_disk(), page_budget)?;
        pages.reserve(page_budget)?;
        let mut reference = Some(manifest.last_page.clone());
        for expected in (0..manifest.page_count).rev() {
            reader.check_access().await?;
            let edge = reference
                .take()
                .ok_or_else(|| anyhow::anyhow!("backup page chain incomplete"))?;
            let contents = reader
                .object(
                    edge.object_id,
                    PAGE_BYTES,
                    Some(&edge.ciphertext_sha256),
                    false,
                )
                .await?;
            anyhow::ensure!(
                contents.revision == manifest.revision,
                "backup page revision differs"
            );
            let page: BackupPage = serde_json::from_slice(&contents.snapshot)?;
            page.validate()?;
            anyhow::ensure!(
                page.index == expected
                    && (expected + 1 == manifest.page_count || page.chunks.len() == PAGE_CHUNKS),
                "backup page order differs"
            );
            key_catalogs.add(&contents.key_catalog_sha256)?;
            pages.write_all(&(contents.snapshot.len() as u64).to_be_bytes())?;
            pages.write_all(&contents.snapshot)?;
            pages.write_all(&vec![0; PAGE_BYTES - contents.snapshot.len()])?;
            reference = page.previous;
        }
        anyhow::ensure!(
            reference.is_none(),
            "backup page chain has trailing ancestors"
        );
        phase.complete();
        let phase = VerificationPhase::start("verify.resident_chunks", Some(deadline));
        let (spool, replay) = if capture.is_some() {
            (None, Replay::default())
        } else {
            let (storage, replay) =
                replay::Resident::prepare(reader, admission, &manifest, deadline)?;
            (
                Some((
                    storage,
                    Box::new(crate::snapshot_codec::StreamInspector::new()),
                )),
                replay,
            )
        };
        let owner = reservation.blocking_owner();
        let overlap = ResidentStaging::reserve_overlap(
            admission,
            manifest.chunk_count,
            reader.cancellation(),
        )?;
        let pipeline = overlap.is_some();
        let mut staging = Some(ResidentStaging {
            spool,
            // Both private image builders hash every byte they accept.
            // Only the captured generation needs a separate digest.
            captured: capture.as_ref().map(|_| Sha256::new()),
            _reservation: reservation.clone(),
            _overlap: overlap,
            registration: ownership.clone(),
            cancellation: reader.cancellation(),
        });
        // The previous chunk, authenticated here and not yet in the private image.
        let mut authenticated: Option<AuthenticatedChunk> = None;
        let mut resident_bytes = 0u64;
        let mut chunk_count = 0u64;
        for index in (0..manifest.page_count).rev() {
            let page = replay::read_page(&mut pages, index)?;
            for chunk in &page.chunks {
                reader.check_access().await?;
                let fetch = reader.object(
                    chunk.object_id,
                    chunk.plaintext_bytes,
                    Some(&chunk.ciphertext_sha256),
                    false,
                );
                let contents = match authenticated.take() {
                    // Stage the previous chunk while this one downloads and
                    // authenticates. At most one chunk waits for the image, and
                    // an earlier chunk's failure is reported before this one's.
                    Some(previous) => {
                        let (staged, fetched) = tokio::join!(
                            ResidentStaging::accept(&mut staging, &owner, previous, deadline),
                            fetch
                        );
                        staged?;
                        fetched?
                    }
                    None => fetch.await?,
                };
                anyhow::ensure!(
                    contents.revision == manifest.revision
                        && contents.snapshot.len() == chunk.plaintext_bytes,
                    "full backup chunk plaintext differs"
                );
                chunk_count = chunk_count
                    .checked_add(1)
                    .ok_or_else(|| anyhow::anyhow!("backup chunk count overflow"))?;
                anyhow::ensure!(
                    chunk_count <= manifest.chunk_count
                        && (chunk_count == manifest.chunk_count
                            || chunk.plaintext_bytes == CHUNK_BYTES),
                    "backup chunk order or size differs"
                );
                key_catalogs.add(&contents.key_catalog_sha256)?;
                resident_bytes = resident_bytes
                    .checked_add(contents.snapshot.len() as u64)
                    .filter(|bytes| *bytes <= manifest.resident_bytes)
                    .ok_or_else(|| anyhow::anyhow!("backup resident byte count exceeded"))?;
                let next = AuthenticatedChunk {
                    snapshot: contents.snapshot,
                    plaintext_sha256: chunk.plaintext_sha256.clone(),
                };
                if pipeline {
                    authenticated = Some(next);
                } else {
                    ResidentStaging::accept(&mut staging, &owner, next, deadline).await?;
                }
            }
        }
        if let Some(last) = authenticated.take() {
            ResidentStaging::accept(&mut staging, &owner, last, deadline).await?;
        }
        let ResidentStaging {
            spool, captured, ..
        } = staging.ok_or_else(|| anyhow::anyhow!("resident staging was not returned"))?;
        anyhow::ensure!(
            chunk_count == manifest.chunk_count,
            "backup chunk count differs"
        );
        anyhow::ensure!(
            resident_bytes == manifest.resident_bytes
                && captured
                    .is_none_or(|hash| hex::encode(hash.finalize()) == manifest.resident_sha256),
            "full backup resident stream differs"
        );
        phase.complete();
        let phase = VerificationPhase::start("verify.snapshot_wait", Some(deadline));
        Ok::<_, anyhow::Error>((
            manifest,
            manifest_ciphertext_sha256,
            source_purpose,
            key_catalogs,
            reservation,
            ownership,
            spool,
            pages,
            replay,
            phase,
        ))
    }
    .await?;
    let semantic_work = ownership.clone();
    let semantic_reservation = reservation.clone();
    let semantic_admission = admission.clone();
    let semantic_cancellation = reader.cancellation();
    let resident_bytes = manifest.resident_bytes;
    let resident_sha256 = manifest.resident_sha256.clone();
    let validation = deadline.blocking(
        reservation.clone(),
        ownership.clone(),
        move || -> std::result::Result<_, kasumi_store::ScratchOperationFailure> {
            match capture {
                Some(capture) => Ok((VerifiedState::Captured(capture.generation), None)),
                None => {
                    let (bytes, disk, layout) =
                        kasumi_store::ScratchOperationFailure::ordinary(|| {
                            let phase =
                                VerificationPhase::start("verify.snapshot_freeze", Some(deadline));
                            let (spool, inspector) = spool.ok_or_else(|| {
                                anyhow::anyhow!("historical backup staging missing")
                            })?;
                            let bytes = spool.freeze(pages)?;
                            anyhow::ensure!(
                                bytes.len() == resident_bytes && bytes.sha256() == resident_sha256,
                                "full backup resident stream differs"
                            );
                            phase.complete();
                            let disk = bytes
                                .len()
                                .checked_mul(8)
                                .and_then(|v| v.checked_add(64 << 20))
                                .ok_or_else(|| {
                                    anyhow::anyhow!("snapshot index disk budget overflow")
                                })?;
                            deadline.check()?;
                            if let Some(work) = &semantic_work {
                                work.check()?;
                            }
                            if let Some(token) = &semantic_cancellation {
                                token.check()?;
                            }
                            let layout = inspector.finish()?;
                            phase::snapshot_layout(&layout);
                            let phase = VerificationPhase::start(
                                "verify.semantic_admission",
                                Some(deadline),
                            );
                            // Retain the complete index/cache floor while admitting
                            // the measured peak record work before any DTO decode.
                            semantic_reservation.handoff_workspace(
                                &semantic_admission,
                                layout.index_workspace()?,
                            )?;
                            phase.complete();
                            Ok((bytes, disk, layout))
                        })?;
                    let mut check = || -> anyhow::Result<()> {
                        deadline.check()?;
                        if let Some(work) = &semantic_work {
                            work.check()?;
                        }
                        if let Some(token) = &semantic_cancellation {
                            token.check()?;
                        }
                        Ok(())
                    };
                    let phase =
                        VerificationPhase::start("verify.application_validation", Some(deadline));
                    let validated =
                        crate::state::snapshot_validation::ValidatedApplicationSnapshot::validate(
                            bytes.clone(),
                            disk,
                            &mut check,
                        );
                    let validated = validated?;
                    kasumi_store::ScratchOperationFailure::ordinary(|| {
                        anyhow::ensure!(
                            validated.index().summary() == layout,
                            "backup differs from admitted typed framing"
                        );
                        Ok(())
                    })?;
                    phase.complete();
                    let state = VerifiedState::Indexed(Box::new(validated));
                    Ok((state, Some(bytes)))
                }
            }
        },
    );
    let (state, bytes) = replay.drive(reader, deadline, validation).await?;
    phase.complete();
    async {
        let phase = VerificationPhase::start("verify.state_authorization", Some(deadline));
        let state = Arc::new(state);
        reader.authorize_state(state.metadata()).await?;
        anyhow::ensure!(
            state.metadata().tenant == manifest.tenant
                && state.metadata().incarnation == manifest.source_incarnation
                && state.metadata().revision == manifest.revision,
            "full backup state identity differs"
        );
        anyhow::ensure!(
            state.metadata().lifecycle_control.is_none()
                && state.metadata().recovery_control.is_empty(),
            "Control state cannot be an application backup"
        );
        state.authorize_source(&source_purpose, &source_purpose)?;
        phase.complete();
        let phase = VerificationPhase::start("verify.history_dependencies", Some(deadline));
        let mut archives = replay::Archives::new(&state)?;
        while let Some(record) = replay
            .drive(
                reader,
                deadline,
                archives.next(deadline, &reservation, &ownership),
            )
            .await?
        {
            let crate::snapshot_codec::Record::Archive(_, archive) = record else {
                unreachable!()
            };

            let archive = Arc::new(archive);
            reader.check_access().await?;
            let contents = reader
                .object(
                    uuid::Uuid::parse_str(&archive.manifest_object_id)?,
                    MAX_ARCHIVE_MANIFEST_BYTES,
                    Some(&archive.manifest_ciphertext_sha256),
                    true,
                )
                .await?;
            key_catalogs.add(&contents.key_catalog_sha256)?;
            contents.source_purpose.validate_application_identity(
                &state.metadata().tenant,
                &archive.manifest.source_incarnation,
            )?;
            let history_purpose = contents.source_purpose.clone();
            let stored: HistoryArchiveManifest = serde_json::from_slice(&contents.snapshot)?;
            anyhow::ensure!(
                stored == archive.manifest,
                "full backup history manifest differs"
            );
            drop(stored);
            drop(contents);
            for (index, chunk) in archive.manifest.chunks.iter().enumerate() {
                anyhow::ensure!(
                    chunk.plaintext_bytes <= MAX_ARCHIVE_CHUNK_BYTES,
                    "external history body exceeds its installed record limit"
                );
                let contents = reader
                    .object(
                        uuid::Uuid::parse_str(&chunk.object_id)?,
                        chunk.plaintext_bytes,
                        Some(&chunk.ciphertext_sha256),
                        true,
                    )
                    .await?;
                key_catalogs.add(&contents.key_catalog_sha256)?;
                let semantic_state = state.clone();
                let semantic_archive = archive.clone();
                let semantic_purpose = history_purpose.clone();
                let semantic_cancellation = reader.cancellation();
                let semantic_work = ownership.clone();
                let semantic_reservation = reservation.clone();
                let semantic_admission = admission.clone();
                let retained_workspace = state.verification_workspace()?;
                let history = deadline.blocking(
                    reservation.clone(),
                    ownership.clone(),
                    move || -> anyhow::Result<_> {
                        let mut check = || -> anyhow::Result<()> {
                            deadline.check()?;
                            if let Some(token) = &semantic_cancellation {
                                token.check()?;
                            }
                            if let Some(work) = &semantic_work {
                                work.check()?;
                            }
                            Ok(())
                        };
                        check()?;
                        let chunk = &semantic_archive.manifest.chunks[index];
                        let archive = semantic_archive.as_ref();
                        anyhow::ensure!(
                            contents.source_purpose == semantic_purpose
                                && contents.snapshot.len() == chunk.plaintext_bytes
                                && hex::encode(Sha256::digest(&contents.snapshot))
                                    == chunk.plaintext_sha256,
                            "full backup history chunk plaintext differs"
                        );
                        history_work::verify_body(
                            contents.snapshot,
                            &semantic_reservation,
                            &semantic_admission,
                            retained_workspace,
                            &mut check,
                            |body, check| {
                                body.verify_against(
                                    &semantic_state,
                                    &archive.manifest,
                                    index,
                                    check,
                                )
                            },
                        )
                    },
                );
                replay.drive(reader, deadline, history).await?;
            }
        }
        drop(archives);
        phase.complete();
        let phase = VerificationPhase::start("verify.audit_dependencies", Some(deadline));
        let retention = &state.metadata().audit_retention;
        let mut expected = retention
            .archive_head
            .as_ref()
            .map(|head| head.object.clone());
        let mut archive_bytes = 0u64;
        let mut archive_records = 0u64;
        while let Some(link) = expected {
            reader.check_access().await?;
            let segment = reader
                .audit_dependency(&state, &source_purpose, &link)
                .await?;
            let reference = segment.borrow();
            if archive_records == 0 {
                anyhow::ensure!(
                    retention.archive_head.as_ref() == Some(reference),
                    "backup audit head differs"
                );
            }
            expected = reference.previous.clone();
            archive_bytes = archive_bytes
                .checked_add(reference.ciphertext_bytes)
                .ok_or_else(|| anyhow::anyhow!("backup audit byte count overflow"))?;
            archive_records = archive_records
                .checked_add(1)
                .ok_or_else(|| anyhow::anyhow!("backup audit segment count overflow"))?;
            anyhow::ensure!(
                archive_bytes <= retention.archive_bytes
                    && archive_records <= retention.archive_segments,
                "backup audit accounting exceeded"
            );
            key_catalogs.add_audit(&reference.key)?;
            if let Some((target, segment)) = reader.audit_publication(segment) {
                let placement = target.tenant_audit_archive()?;
                deadline
                    .blocking(
                        reservation.clone(),
                        ownership.clone(),
                        move || -> anyhow::Result<_> {
                            // Keep the exact store/OS ownership and byte/work reservations
                            // through filesystem completion even if its waiter disappears.
                            target.check_access()?;
                            placement.cache().publish_blocking(&segment)?;
                            target.check_access()?;
                            Ok(())
                        },
                    )
                    .await?;
            }
            reader.check_access().await?;
        }
        anyhow::ensure!(
            archive_bytes == retention.archive_bytes
                && archive_records == retention.archive_segments,
            "backup audit graph incomplete"
        );
        phase.complete();
        let phase = VerificationPhase::start("verify.final_access", Some(deadline));
        reader.check_access().await?;
        let checkpoint = FullBackupCheckpoint {
            tenant: manifest.tenant,
            source_incarnation: manifest.source_incarnation,
            revision: manifest.revision,
            resident_sha256: manifest.resident_sha256,
            backup_id,
            manifest_ciphertext_sha256,
            key_lineage_digest: key_catalogs.finish(),
        };
        checkpoint.validate()?;
        phase.complete();
        Ok(VerifiedBackup {
            replay,
            source_purpose,
            state: Arc::try_unwrap(state).map_err(|_| {
                anyhow::anyhow!("backup semantic worker retained state after completion")
            })?,
            bytes,
            checkpoint,
            _reservation: reservation,
            _registration: ownership,
        })
    }
    .await
    .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_chunks_require_headroom_and_a_live_request() {
        let bytes = CHUNK_BYTES as u64 + 4096;
        let config = crate::test_utils::admission_config_with_bookkeeping(
            crate::admission::AdmissionConfig {
                max_inflight_bytes: Some(bytes),
                ..Default::default()
            },
        )
        .unwrap();
        let admission = NodeAdmission::with_fixed_memory(config, 1 << 30, 0).unwrap();
        assert!(
            ResidentStaging::reserve_overlap(&admission, 1, None)
                .unwrap()
                .is_none()
        );
        let first = ResidentStaging::reserve_overlap(&admission, 2, None)
            .unwrap()
            .unwrap();
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), bytes);
        assert!(
            ResidentStaging::reserve_overlap(&admission, 2, None)
                .unwrap()
                .is_none()
        );
        drop(first);
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);
        let token = kasumi_query::QueryCancellation::default();
        token.cancel();
        let error = ResidentStaging::reserve_overlap(&admission, 2, Some(token.clone()))
            .err()
            .expect("cancelled requests cannot fall back to sequential staging");
        assert_eq!(error, token.check().unwrap_err());
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);
    }

    fn staged_chunk(bytes: &[u8], digest_of: &[u8]) -> AuthenticatedChunk {
        AuthenticatedChunk {
            snapshot: zeroize::Zeroizing::new(bytes.to_vec()),
            plaintext_sha256: hex::encode(Sha256::digest(digest_of)),
        }
    }

    fn captured_staging(
        admission: &Arc<NodeAdmission>,
    ) -> (Option<ResidentStaging>, Arc<crate::admission::MemoryCore>) {
        let reservation = Arc::new(admission.reserve(1 << 20, None).unwrap());
        let owner = reservation.blocking_owner();
        (
            Some(ResidentStaging {
                spool: None,
                captured: Some(Sha256::new()),
                _reservation: reservation,
                _overlap: None,
                registration: None,
                cancellation: None,
            }),
            owner,
        )
    }

    #[tokio::test]
    async fn resident_staging_returns_the_image_after_each_checked_chunk_in_order() {
        let admission = NodeAdmission::new(Default::default()).unwrap();
        let (mut staging, owner) = captured_staging(&admission);
        let deadline = VerificationDeadline::new(10_000).unwrap();
        for part in [&b"first chunk"[..], &b"second"[..], &b"third and last"[..]] {
            ResidentStaging::accept(&mut staging, &owner, staged_chunk(part, part), deadline)
                .await
                .unwrap();
        }
        let digest = staging.take().unwrap().captured.unwrap().finalize();
        assert_eq!(digest, Sha256::digest(b"first chunksecondthird and last"));
        admission.drain_blocking_children().await.unwrap();
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);
    }

    #[tokio::test]
    async fn resident_staging_rejects_a_plaintext_digest_before_any_byte_is_accepted() {
        let admission = NodeAdmission::new(Default::default()).unwrap();
        let (mut staging, owner) = captured_staging(&admission);
        let deadline = VerificationDeadline::new(10_000).unwrap();
        let failure = ResidentStaging::accept(
            &mut staging,
            &owner,
            staged_chunk(b"substituted", b"original"),
            deadline,
        )
        .await
        .unwrap_err();
        assert!(format!("{failure:#}").contains("full backup chunk plaintext differs"));
        // The failed child consumed the image: no later chunk can extend it.
        assert!(staging.is_none());
        assert!(
            ResidentStaging::accept(&mut staging, &owner, staged_chunk(b"x", b"x"), deadline)
                .await
                .is_err()
        );
        tokio::time::timeout(WAIT, admission.drain_blocking_children())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);
    }

    #[tokio::test]
    async fn resident_staging_honors_the_verification_deadline() {
        let admission = NodeAdmission::new(Default::default()).unwrap();
        let (mut staging, owner) = captured_staging(&admission);
        let deadline = VerificationDeadline::new(1).unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let failure = ResidentStaging::accept(
            &mut staging,
            &owner,
            staged_chunk(b"late", b"late"),
            deadline,
        )
        .await
        .unwrap_err();
        assert!(format!("{failure:#}").contains("backup verification deadline expired"));
        tokio::time::timeout(WAIT, admission.drain_blocking_children())
            .await
            .unwrap()
            .unwrap();
    }
    #[tokio::test]
    async fn expired_live_verification_worker_keeps_bytes_and_shutdown_registration_until_done() {
        let admission = NodeAdmission::new(Default::default()).unwrap();
        let reservation = Arc::new(admission.reserve(1 << 20, None).unwrap());
        let fence = Arc::new(crate::admission::WorkFence::default());
        let slots = Arc::new(tokio::sync::Semaphore::new(1));
        let registration = VerificationWork::new(
            fence.begin(Default::default()).unwrap(),
            slots.clone().try_acquire_owned().unwrap(),
        );
        let (started, entered) = tokio::sync::oneshot::channel();
        let (release, ready) = std::sync::mpsc::channel();
        let deadline = VerificationDeadline::new(100).unwrap();
        let task = tokio::spawn(async move {
            deadline
                .blocking(
                    reservation,
                    Some(registration),
                    move || -> anyhow::Result<_> {
                        let _ = started.send(());
                        ready.recv()?;
                        Ok(vec![0u8; 1 << 20])
                    },
                )
                .await
        });
        entered.await.unwrap();
        assert!(task.await.unwrap().is_err());
        fence.seal();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(25), fence.drain())
                .await
                .is_err()
        );
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            1 << 20
        );
        assert_eq!(slots.available_permits(), 0);
        release.send(()).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), fence.drain())
            .await
            .unwrap();
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);
        assert_eq!(slots.available_permits(), 1);
        assert_eq!(admission.snapshot().inflight_operations, 0);
    }

    const WAIT: std::time::Duration = std::time::Duration::from_secs(10);

    #[derive(Debug)]
    struct WorkerFault(u64);
    impl std::fmt::Display for WorkerFault {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "original verification worker fault {}", self.0)
        }
    }
    impl std::error::Error for WorkerFault {}

    /// A real verification child that holds until released, with the caller
    /// that awaits it under `timeout_ms`.
    fn held_child(
        admission: &Arc<NodeAdmission>,
        registration: Option<Arc<VerificationWork>>,
        timeout_ms: u64,
        finish: impl FnOnce() -> anyhow::Result<()> + Send + 'static,
    ) -> (
        tokio::task::JoinHandle<anyhow::Result<()>>,
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let reservation = Arc::new(admission.reserve(1 << 20, None).unwrap());
        let (started, entered) = tokio::sync::oneshot::channel();
        let (release, ready) = std::sync::mpsc::channel::<()>();
        let deadline = VerificationDeadline::new(timeout_ms).unwrap();
        let caller = tokio::spawn(async move {
            deadline
                .blocking(reservation, registration, move || -> anyhow::Result<()> {
                    let _ = started.send(());
                    let _ = ready.recv();
                    finish()
                })
                .await
        });
        (caller, entered, release)
    }

    async fn pending_once(
        drain: &mut std::pin::Pin<Box<impl Future<Output = kasumi_types::drain::DrainResult>>>,
    ) {
        std::future::poll_fn(|cx| {
            assert!(drain.as_mut().poll(cx).is_pending());
            std::task::Poll::Ready(())
        })
        .await;
    }

    #[tokio::test]
    async fn expired_worker_is_joined_by_the_node_drain_and_its_stop_is_not_evidence() {
        let admission = NodeAdmission::new(Default::default()).unwrap();
        let (caller, entered, release) = held_child(&admission, None, 1_000, || {
            Err(VerificationDeadline::expired_error().into())
        });
        entered.await.unwrap();
        assert!(caller.await.unwrap().is_err());

        // The deadline took only the caller: the node still owns the child.
        let mut first = Box::pin(admission.drain_blocking_children());
        pending_once(&mut first).await;
        drop(first);
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            1 << 20
        );
        release.send(()).unwrap();
        tokio::time::timeout(WAIT, admission.drain_blocking_children())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);
        assert_eq!(admission.snapshot().inflight_operations, 0);
    }

    #[tokio::test]
    async fn expired_waiter_preserves_an_independent_failure_in_the_same_child() {
        let admission = NodeAdmission::new(Default::default()).unwrap();
        let (caller, entered, release) =
            held_child(&admission, None, 1_000, || Err(WorkerFault(17).into()));
        entered.await.unwrap();
        assert!(caller.await.unwrap().is_err());
        release.send(()).unwrap();
        let failure = tokio::time::timeout(WAIT, admission.drain_blocking_children())
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(failure.issues().len(), 1);
        assert_eq!(
            failure.issues()[0]
                .error()
                .downcast_ref::<WorkerFault>()
                .unwrap()
                .0,
            17
        );
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);
    }

    #[tokio::test]
    async fn cancelled_caller_leaves_the_workers_later_failure_to_the_node_drain() {
        let admission = NodeAdmission::new(Default::default()).unwrap();
        let (caller, entered, release) =
            held_child(&admission, None, 60_000, || Err(WorkerFault(7).into()));
        entered.await.unwrap();
        caller.abort();
        assert!(caller.await.unwrap_err().is_cancelled());

        let mut first = Box::pin(admission.drain_blocking_children());
        pending_once(&mut first).await;
        drop(first);
        release.send(()).unwrap();
        let failure = tokio::time::timeout(WAIT, admission.drain_blocking_children())
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(
            failure.completion(),
            kasumi_types::drain::DrainCompletion::Complete
        );
        assert_eq!(failure.issues().len(), 1);
        let original = &failure.issues()[0];
        assert_eq!(original.component(), "admitted blocking child");
        assert_eq!(original.error().downcast_ref::<WorkerFault>().unwrap().0, 7);
        let repeated = admission.drain_blocking_children().await.unwrap_err();
        assert!(kasumi_types::drain::DrainIssueRef::ptr_eq(
            original,
            &repeated.issues()[0]
        ));
        // The failed worker released its own charge; only its outcome stays.
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);

        // A failure its caller receives is that caller's alone.
        let (caller, entered, release) =
            held_child(&admission, None, 60_000, || Err(WorkerFault(9).into()));
        entered.await.unwrap();
        release.send(()).unwrap();
        let received = caller.await.unwrap().unwrap_err();
        assert_eq!(received.downcast_ref::<WorkerFault>().unwrap().0, 9);
        let repeated = admission.drain_blocking_children().await.unwrap_err();
        assert_eq!(repeated.issues().len(), 1);
    }

    #[tokio::test]
    async fn worker_panic_reaches_its_caller_and_the_node_drain() {
        for cancelled in [false, true] {
            let admission = NodeAdmission::new(Default::default()).unwrap();
            let (caller, entered, release) = held_child(&admission, None, 60_000, || {
                panic!("original verification worker panic")
            });
            entered.await.unwrap();
            if cancelled {
                caller.abort();
                assert!(caller.await.unwrap_err().is_cancelled());
                release.send(()).unwrap();
            } else {
                release.send(()).unwrap();
                let error = caller.await.unwrap().unwrap_err();
                assert!(error.is::<kasumi_serving::ChildLost>());
            }
            let failure = tokio::time::timeout(WAIT, admission.drain_blocking_children())
                .await
                .unwrap()
                .unwrap_err();
            assert_eq!(failure.issues().len(), 1);
            assert!(
                failure.issues()[0]
                    .error()
                    .downcast_ref::<tokio::task::JoinError>()
                    .unwrap()
                    .is_panic()
            );
            // Unwinding released the worker's charge with its captured owners.
            assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);
        }
    }

    #[tokio::test]
    async fn shutdown_during_verification_waits_for_the_abandoned_worker() {
        let admission = NodeAdmission::new(Default::default()).unwrap();
        let fence = Arc::new(crate::admission::WorkFence::default());
        let slots = Arc::new(tokio::sync::Semaphore::new(1));
        let registration = VerificationWork::new(
            fence.begin(Default::default()).unwrap(),
            slots.clone().try_acquire_owned().unwrap(),
        );
        let (caller, entered, release) =
            held_child(&admission, Some(registration), 60_000, || Ok(()));
        entered.await.unwrap();
        caller.abort();
        assert!(caller.await.unwrap_err().is_cancelled());

        // The database's work fence and the node's drain both wait for the
        // real worker; neither its charge nor its query slot is released.
        fence.seal();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(25), fence.drain())
                .await
                .is_err()
        );
        let mut first = Box::pin(admission.drain_blocking_children());
        pending_once(&mut first).await;
        drop(first);
        assert_eq!(
            crate::test_utils::reserved_payload_bytes(&admission),
            1 << 20
        );
        assert_eq!(slots.available_permits(), 0);

        release.send(()).unwrap();
        tokio::time::timeout(WAIT, fence.drain()).await.unwrap();
        tokio::time::timeout(WAIT, admission.drain_blocking_children())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(crate::test_utils::reserved_payload_bytes(&admission), 0);
        assert_eq!(slots.available_permits(), 1);
        assert_eq!(admission.snapshot().inflight_operations, 0);
    }
}
