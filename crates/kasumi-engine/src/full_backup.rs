//! Stream one coherent resident generation, verify transitive cold objects,
//! then publish the authenticated full manifest last.
use super::backup_producer_jobs::Failure as ProducerFailure;
use super::*;
use crate::backup_format::*;
use anyhow::Context as _;
use std::io::Write;

/// Publication identity and private captured-resident evidence have no complete
/// graph proof or key lineage. Only authenticated readback creates a checkpoint.
pub(super) struct PublishedRoot {
    tenant: String,
    source_incarnation: String,
    revision: u64,
    resident_sha256: String,
    backup_id: uuid::Uuid,
    manifest_ciphertext_sha256: String,
    pub(super) capture: Option<crate::backup_verify::ResidentCapture>,
}
impl PublishedRoot {
    pub(super) fn matches(&self, checkpoint: &FullBackupCheckpoint) -> bool {
        self.tenant == checkpoint.tenant
            && self.source_incarnation == checkpoint.source_incarnation
            && self.revision == checkpoint.revision
            && self.resident_sha256 == checkpoint.resident_sha256
            && self.backup_id == checkpoint.backup_id
            && self.manifest_ciphertext_sha256 == checkpoint.manifest_ciphertext_sha256
    }
}

#[derive(Debug)]
struct AuditCopyFailure {
    object_id: uuid::Uuid,
    upload: Option<anyhow::Error>,
    readback: anyhow::Error,
}

impl std::fmt::Display for AuditCopyFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "audit object {} readback: {:#}",
            self.object_id, self.readback
        )?;
        if let Some(upload) = &self.upload {
            write!(f, ", original upload: {upload:#}")?;
        }
        Ok(())
    }
}

impl std::error::Error for AuditCopyFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.readback.as_ref())
    }
}

struct StateStream {
    sender: tokio::sync::mpsc::Sender<Vec<u8>>,
    buffer: Vec<u8>,
    hash: Sha256,
    total: u64,
    limit: u64,
    cancellation: QueryCancellation,
    stopped: bool,
    #[cfg(test)]
    pause_before_check: Option<Box<dyn FnOnce() + Send>>,
}

impl StateStream {
    fn check(&mut self) -> std::io::Result<()> {
        #[cfg(test)]
        if let Some(pause) = self.pause_before_check.take() {
            pause();
        }
        self.cancellation.check().map_err(|error| {
            self.stopped = true;
            std::io::Error::other(error)
        })
    }
    fn send_chunk(&mut self) -> std::io::Result<()> {
        self.check()?;
        let bytes = std::mem::replace(&mut self.buffer, Vec::with_capacity(CHUNK_BYTES));
        self.sender.blocking_send(bytes).map_err(|_| {
            self.stopped = true;
            std::io::Error::other("backup consumer stopped")
        })
    }
    fn finish(&mut self) -> std::io::Result<(u64, String)> {
        if !self.buffer.is_empty() {
            self.send_chunk()?;
        }
        Ok((self.total, hex::encode(self.hash.clone().finalize())))
    }
}

impl Write for StateStream {
    fn write(&mut self, mut bytes: &[u8]) -> std::io::Result<usize> {
        self.check()?;
        let len = bytes.len();
        self.total = self
            .total
            .checked_add(len as u64)
            .filter(|value| *value <= self.limit)
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "backup resident state exceeds format limit",
                )
            })?;
        self.hash.update(bytes);
        while !bytes.is_empty() {
            let count = bytes.len().min(CHUNK_BYTES - self.buffer.len());
            self.buffer.extend_from_slice(&bytes[..count]);
            bytes = &bytes[count..];
            if self.buffer.len() == CHUNK_BYTES {
                self.send_chunk()?;
            }
        }
        Ok(len)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.check()
    }
}

struct StreamWork {
    generation: Arc<crate::Generation>,
    writer: StateStream,
    document_budget: Arc<crate::admission::DocumentReadBudget>,
    _reservation: Arc<Reservation>,
    _permit: Arc<tokio::sync::OwnedSemaphorePermit>,
    _registration: WorkRegistration,
}

#[cfg(test)]
#[path = "full_backup_encoding_tests.rs"]
mod encoding_tests;

fn document_source_peak(tenant_bytes: usize, id: &str, slot: &DocumentSlot) -> anyhow::Result<u64> {
    let decoded_peak = crate::document_store::source_workspace(id, slot)?;
    // A located slot keeps the exact charges of its complete descriptor.
    let (body_bytes, body_object_bytes, body_manifest_work) = match slot {
        DocumentSlot::Pending(_) => return Ok(decoded_peak),
        DocumentSlot::Stored(document) => (
            document.body_bytes,
            document.body_object_bytes,
            document.body_manifest_work,
        ),
        DocumentSlot::Located(document) => (
            document.body_bytes(),
            document.body_object_bytes(),
            document.body_manifest_work(),
        ),
    };
    let manifest = usize::try_from(body_object_bytes)?;
    let manifest_point = kasumi_store::plaintext_get_workspace_bytes(
        tenant_bytes,
        crate::document_store::BODIES.len(),
        64,
        manifest,
    )?;
    let blob_point = if body_bytes >= crate::document_encoding::STRING_THRESHOLD as u64 {
        kasumi_store::plaintext_get_workspace_bytes(
            tenant_bytes,
            crate::document_store::BLOBS.len(),
            64,
            usize::try_from(body_bytes)?.min(crate::document_encoding::BLOB_CHUNK_BYTES),
        )?
    } else {
        0
    };
    // SelectedDocuments lends native plaintext under the same workspace while
    // retaining canonical reconstruction and manifest parsing buffers. That
    // temporary native point peak may exceed the final decoded-body peak.
    let native_peak = (64u64 << 10)
        .checked_add(
            body_bytes
                .checked_mul(2)
                .context("backup source wire overflow")?,
        )
        .and_then(|bytes| bytes.checked_add(body_object_bytes.checked_mul(2)?))
        .and_then(|bytes| bytes.checked_add(body_manifest_work))
        .and_then(|bytes| bytes.checked_add(manifest_point.max(blob_point)))
        .context("backup native document workspace overflow")?;
    Ok(decoded_peak.max(native_peak))
}

impl StreamWork {
    fn run(mut self) -> std::result::Result<(u64, String), ProducerFailure> {
        // A synchronous scope borrows only the separately funded source slice;
        // stream buffers still retain their full independent 96 MiB allowance.
        let _documents = self
            .document_budget
            .clone()
            .enter()
            .map_err(ProducerFailure::Failed)?;
        if let Err(original) = crate::snapshot_codec::write_with_resolver(
            &self.generation.state,
            &self.generation.receipts,
            &self.generation.backup_bindings,
            &self.generation.terminals,
            &self.generation.target_resolutions,
            self.generation.document_resolver(),
            &mut self.writer,
        ) {
            let error = crate::state::snapshot_encoding_failure::encoding_error(original);
            return Err(if self.writer.stopped {
                ProducerFailure::Stopped(error)
            } else {
                ProducerFailure::Failed(error)
            });
        }
        self.writer.finish().map_err(|_| {
            let error = Error::new(ErrorCode::Unavailable, "backup state stream incomplete");
            if self.writer.stopped {
                ProducerFailure::Stopped(error)
            } else {
                ProducerFailure::Failed(error)
            }
        })
    }
}

struct AuditReadWork {
    store: Arc<TenantStore>,
    engine: Arc<TenantEngine>,
    context: RequestContext,
    policy_epoch: u64,
    cancellation: QueryCancellation,
    _reservation: Arc<Reservation>,
    _permit: Arc<tokio::sync::OwnedSemaphorePermit>,
    _registration: WorkRegistration,
}
impl AuditReadWork {
    fn check(&self) -> Result<()> {
        self.cancellation.check()?;
        self.engine
            .authorize_release(&self.context, None, Action::Admin, self.policy_epoch)?;
        self.store
            .check_access()
            .map_err(|_| Error::new(ErrorCode::Unavailable, "backup audit storage unavailable"))
    }
}

impl Database {
    pub(super) async fn publish_full_backup(
        &self,
        context: RequestContext,
        destination: &dyn BackupDestination,
        session_id: uuid::Uuid,
        alias: Option<&str>,
    ) -> Result<(PublishedRoot, kasumi_store::VerifiedBackupSession)> {
        self.access()?;
        self.engine.authorize(&context, None, Action::Admin)?;
        let cancellation = QueryCancellation::default();
        let _cancel_on_drop = CancelOnDrop(cancellation.clone());
        let _registration = self.work.begin(cancellation.clone())?;
        let permit = Arc::new(self.query_slots.clone().try_acquire_owned().map_err(|_| {
            Error::new(
                ErrorCode::ResourceExhausted,
                "backup concurrency limit reached",
            )
        })?);
        self.backup_producers.prepare(self.admission())?;
        tokio::select! {
            result = self.barrier() => result?,
            _ = cancelled(&cancellation) => return Err(cancelled_error()),
        }
        let generation = self.engine.generation()?;
        let state = &generation.state;
        self.engine
            .authorize_release(&context, None, Action::Admin, state.policy_epoch)?;
        // Intent publication and bounded session readback precede the stream.
        // Retain their own workspace while their small metadata remains live;
        // stream buffers do not exist yet and must not occupy their later grant
        // while the ordered "started" audit publishes its selected source.
        let mut intent_reservation = self
            .admission()
            .reserve(16 << 20, Some(cancellation.clone()))?;
        // A fresh native call has its own authenticated request ID. If Control
        // already committed the original intent before its response was lost,
        // resume only its immutable capture and ciphertext. A newer generation
        // cannot be substituted for that original snapshot.
        let (intent, intent_bytes) =
            if let Some(record) = self.backup_owner(&context, destination, session_id).await? {
                let claim = &record.claim;
                if claim.principal != context.principal
                    || claim.source_incarnation != state.incarnation
                    || claim.revision != state.revision
                {
                    return Err(Error::new(
                        ErrorCode::Conflict,
                        "original backup capture unavailable or differs",
                    ));
                }
                let bytes = self
                    .original_backup_intent_for_effect(&context, &record)
                    .await?;
                (claim.intent(), bytes)
            } else {
                let intent = BackupSessionIntent {
                    session_id,
                    tenant: state.tenant.clone(),
                    source_incarnation: state.incarnation.clone(),
                    revision: state.revision,
                    principal: context.principal.clone(),
                    request_id: context.request_id.clone(),
                };
                intent.validate()?;
                let bytes = self
                    .claim_backup_intent(&context, destination, &intent, &generation, alias)
                    .await?;
                (intent, bytes)
            };
        self.engine
            .authorize_release(&context, None, Action::Admin, state.policy_epoch)?;
        destination
            .session_put(
                session_id,
                kasumi_store::BackupSessionSlot::Intent,
                intent_bytes.into(),
            )
            .await
            .map_err(|original| {
                Error::new(
                    ErrorCode::UnknownOutcome,
                    "backup intent publication uncertain; resolve the same session identity",
                )
                .with_physical_source(original)
            })?;
        let session = self
            .backup_session(&context, destination, session_id)
            .await?
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::UnknownOutcome,
                    "backup intent readback unavailable",
                )
            })?;
        if session.intent() != &intent || session.outcome().is_some() {
            return Err(Error::new(
                ErrorCode::Conflict,
                "backup session was concurrently resolved or names another capture",
            ));
        }
        drop(intent);
        let retained_session = session
            .pending_retained_bytes()
            .map_err(document_load_error)?;
        if retained_session > 16 << 20 {
            return Err(query_workspace_overflow());
        }
        // Encryption and readback buffers are gone. Keep the exact pending
        // session capacities, including both purposes and its ciphertext, while
        // releasing transient intent work before the stream's separate grant.
        intent_reservation.retain(retained_session);
        let objects = kasumi_store::BackupSessionObjects::new(destination, session_id)
            .map_err(|_| Error::new(ErrorCode::InvalidArgument, "invalid backup session"))?;
        let destination: &dyn BackupDestination = &objects;
        self.maintenance_audit_inner(context.clone(), "backup", "started", state.revision)
            .await?;
        // At most one full after-image is lent by the snapshot encoder. Include
        // retained feed versions as well as current documents; an old version
        // may be larger than every live row. This inspects descriptors only.
        let source_bytes = state
            .collections
            .values()
            .flat_map(|collection| collection.documents.iter())
            .map(|(id, slot)| (id.as_str(), slot))
            .chain(
                state
                    .change_feed
                    .commits
                    .values()
                    .flat_map(|commit| commit.records.iter())
                    .filter_map(|record| Some((record.id.as_str(), record.document.as_ref()?))),
            )
            .try_fold(0u64, |maximum, (id, slot)| {
                document_source_peak(state.tenant.len(), id, slot).map(|bytes| maximum.max(bytes))
            })
            .map_err(document_load_error)?;
        let source_bytes = match &generation.staged_documents {
            Some(documents) if source_bytes > 0 => source_bytes.max(
                documents
                    .bootstrap_workspace()
                    .map_err(document_load_error)?,
            ),
            _ => source_bytes,
        };
        // Staged readers carry wire, manifest and decoded native lease tokens
        // concurrently. The exact provider quote includes each opaque owner.
        let token_bytes = crate::admission::MemoryCore::required_installed_reservation_bytes(0)
            .map_err(document_load_error)?
            .checked_mul(3)
            .ok_or_else(query_workspace_overflow)?;
        let reader_bytes = crate::application_sources::document_reader_credit_bytes()
            .map_err(document_load_error)?
            .checked_mul(2)
            .ok_or_else(query_workspace_overflow)?;
        let source_bytes = source_bytes
            .checked_add(token_bytes)
            // A bootstrap resolver checks its selected source around the
            // staged/native decode. Its outer exact child and native load's
            // inner child can coexist; both spend this real metadata slice.
            .and_then(|bytes| bytes.checked_add(reader_bytes))
            .ok_or_else(query_workspace_overflow)?;
        let stream_bytes = (96u64 << 20) + kasumi_serving::INDEPENDENT_WORKER_STACK_BYTES as u64;
        let total = stream_bytes
            .checked_add(source_bytes)
            .and_then(|bytes| {
                bytes.checked_add(crate::admission::DocumentReadBudget::CONTROL_BYTES)
            })
            .ok_or_else(query_workspace_overflow)?;
        let document_budget = crate::admission::DocumentReadBudget::bind(
            self.admission(),
            self.admission()
                .reserve(total, Some(cancellation.clone()))?,
            stream_bytes,
            source_bytes,
        )?;
        let reservation = document_budget.reservation();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
        let work = StreamWork {
            generation: generation.clone(),
            writer: StateStream {
                sender,
                buffer: Vec::with_capacity(CHUNK_BYTES),
                hash: Sha256::new(),
                total: 0,
                limit: crate::target_resolution::snapshot_limit(state)
                    .map_err(|e| Error::new(ErrorCode::Corruption, e.to_string()))?,
                cancellation: cancellation.clone(),
                stopped: false,
                #[cfg(test)]
                pause_before_check: self.worker_test_hooks.backup_stream.lock().unwrap().take(),
            },
            document_budget,
            _reservation: reservation.clone(),
            _permit: permit.clone(),
            _registration: self.work.begin(cancellation.clone())?,
        };
        let producer = self.backup_producers.start(move || work.run()).map_err(|_| {
            Error::new(
                ErrorCode::UnknownOutcome,
                "backup producer admission failed after intent publication; resolve the same session identity",
            )
        })?;
        let mut chunks = Vec::with_capacity(PAGE_CHUNKS);
        let mut chunk_count = 0u64;
        let mut page_count = 0u64;
        let mut last_page = None;
        while let Some(bytes) = tokio::select! {
            bytes = receiver.recv() => bytes,
            _ = cancelled(&cancellation) => return Err(cancelled_error()),
        } {
            let plaintext_bytes = bytes.len();
            let plaintext_sha256 = hex::encode(Sha256::digest(&bytes));
            let published = self
                .publish_history_object(
                    &context,
                    state.policy_epoch,
                    state.revision,
                    bytes,
                    destination,
                    &cancellation,
                )
                .await?;
            chunk_count = chunk_count
                .checked_add(1)
                .ok_or_else(|| Error::new(ErrorCode::Corruption, "backup chunk overflow"))?;
            chunks.push(BackupChunk {
                object_id: published.id,
                ciphertext_sha256: published.ciphertext_sha256,
                plaintext_sha256,
                plaintext_bytes,
            });
            if chunks.len() == PAGE_CHUNKS {
                let page = BackupPage {
                    index: page_count,
                    previous: last_page.take(),
                    chunks: std::mem::replace(&mut chunks, Vec::with_capacity(PAGE_CHUNKS)),
                };
                let published = self
                    .publish_history_object(
                        &context,
                        state.policy_epoch,
                        state.revision,
                        serde_json::to_vec(&page).map_err(|_| {
                            Error::new(ErrorCode::Corruption, "backup page encoding failed")
                        })?,
                        destination,
                        &cancellation,
                    )
                    .await?;
                last_page = Some(BackupPageRef {
                    object_id: published.id,
                    ciphertext_sha256: published.ciphertext_sha256,
                });
                page_count += 1;
            }
        }
        if !chunks.is_empty() {
            let page = BackupPage {
                index: page_count,
                previous: last_page.take(),
                chunks,
            };
            let published = self
                .publish_history_object(
                    &context,
                    state.policy_epoch,
                    state.revision,
                    serde_json::to_vec(&page).map_err(|_| {
                        Error::new(ErrorCode::Corruption, "backup page encoding failed")
                    })?,
                    destination,
                    &cancellation,
                )
                .await?;
            last_page = Some(BackupPageRef {
                object_id: published.id,
                ciphertext_sha256: published.ciphertext_sha256,
            });
            page_count += 1;
        }
        let (resident_bytes, resident_sha256) = producer.wait().await?;
        let manifest = FullBackupManifest {
            kind: FullBackupKind::FullDatabase,
            tenant: state.tenant.clone(),
            source_incarnation: state.incarnation.clone(),
            revision: state.revision,
            resident_bytes,
            resident_sha256,
            chunk_count,
            page_count,
            last_page: last_page.ok_or_else(|| {
                Error::new(ErrorCode::Corruption, "backup manifest pages missing")
            })?,
        };
        manifest
            .validate()
            .map_err(|_| Error::new(ErrorCode::Corruption, "backup manifest invalid"))?;
        for archive in state.history_archives.values() {
            let source = self.archive_destination(&archive.storage_destination)?;
            let scoped = archive
                .storage_backup_session
                .map(|id| kasumi_store::BackupSessionObjects::new(source.as_ref(), id))
                .transpose()
                .map_err(|_| {
                    Error::new(
                        ErrorCode::Corruption,
                        "invalid history source backup session",
                    )
                })?;
            let source: &dyn BackupDestination =
                scoped.as_ref().map_or(source.as_ref(), |view| view);
            let plaintext = self
                .copy_history_dependency(
                    &context,
                    state.policy_epoch,
                    source,
                    destination,
                    &archive.manifest_object_id,
                    &archive.manifest_ciphertext_sha256,
                    MAX_ARCHIVE_MANIFEST_BYTES,
                    &cancellation,
                )
                .await?;
            let stored: HistoryArchiveManifest = serde_json::from_slice(&plaintext.snapshot)
                .map_err(|_| {
                    Error::new(ErrorCode::Corruption, "backup history manifest invalid")
                })?;
            if stored != archive.manifest {
                return Err(Error::new(
                    ErrorCode::Corruption,
                    "backup history catalog differs",
                ));
            }
            for descriptor in &archive.manifest.chunks {
                let plaintext = self
                    .copy_history_dependency(
                        &context,
                        state.policy_epoch,
                        source,
                        destination,
                        &descriptor.object_id,
                        &descriptor.ciphertext_sha256,
                        descriptor.plaintext_bytes,
                        &cancellation,
                    )
                    .await?;
                if plaintext.snapshot.len() != descriptor.plaintext_bytes
                    || hex::encode(Sha256::digest(&plaintext.snapshot))
                        != descriptor.plaintext_sha256
                {
                    return Err(Error::new(
                        ErrorCode::Corruption,
                        "backup history plaintext differs",
                    ));
                }
            }
        }
        self.copy_audit_dependencies(
            &context,
            state,
            destination,
            &cancellation,
            reservation.clone(),
            permit.clone(),
        )
        .await?;
        let bytes = serde_json::to_vec(&manifest).map_err(|_| {
            Error::new(
                ErrorCode::Corruption,
                "full backup manifest encoding failed",
            )
        })?;
        let published = self
            .publish_history_object_named(
                &context,
                state.policy_epoch,
                state.revision,
                session_id,
                bytes,
                destination,
                &cancellation,
            )
            .await?;
        // All stream chunks and publication buffers have left this scope, and
        // the producer's actual completion has been received. Release this
        // caller's stream grant before the ordered completion audit. Any still
        // retained worker clone continues to own its original grant.
        drop(reservation);
        self.maintenance_audit_inner(context.clone(), "backup", "completed", state.revision)
            .await?;
        self.engine
            .authorize_release(&context, None, Action::Admin, state.policy_epoch)?;
        self.admission().check_release(&cancellation)?;
        self.access()?;
        Ok((
            PublishedRoot {
                tenant: manifest.tenant,
                source_incarnation: manifest.source_incarnation,
                revision: manifest.revision,
                resident_sha256: manifest.resident_sha256.clone(),
                backup_id: published.id,
                manifest_ciphertext_sha256: published.ciphertext_sha256,
                capture: Some(crate::backup_verify::ResidentCapture {
                    generation,
                    bytes: manifest.resident_bytes,
                    sha256: manifest.resident_sha256.clone(),
                    source: self.store.storage_access().purpose().clone(),
                }),
            },
            session,
        ))
    }

    async fn copy_audit_dependencies(
        &self,
        context: &RequestContext,
        state: &TenantState,
        destination: &dyn BackupDestination,
        cancellation: &QueryCancellation,
        reservation: Arc<Reservation>,
        permit: Arc<tokio::sync::OwnedSemaphorePermit>,
    ) -> Result<()> {
        let retention = &state.audit_retention;
        let root = self.store.storage_access().purpose();
        let mut expected = retention
            .archive_head
            .as_ref()
            .map(|head| head.object.clone());
        let mut total_bytes = 0u64;
        let mut total_segments = 0u64;
        while let Some(link) = expected {
            let work = AuditReadWork {
                store: self.store.clone(),
                engine: self.engine.clone(),
                context: context.clone(),
                policy_epoch: state.policy_epoch,
                cancellation: cancellation.clone(),
                _reservation: reservation.clone(),
                _permit: permit.clone(),
                _registration: self.work.begin(cancellation.clone())?,
            };
            work.check()?;
            let source_link = link.clone();
            // The node's memory core owns this child: a cancelled backup
            // gives up only its claim, and the node's drain joins the read
            // and keeps its panic. A read changes nothing, so its failure is
            // only ever this caller's.
            let read = reservation
                .blocking_children()
                .start(move || {
                    let read = || -> Result<_> {
                        work.check()?;
                        let placement = work.store.tenant_audit_archive().map_err(|_| {
                            Error::new(ErrorCode::Unavailable, "backup audit cache unavailable")
                        })?;
                        let bytes =
                            placement.cache().read_blocking(&source_link).map_err(|_| {
                                Error::new(
                                    ErrorCode::Unavailable,
                                    "backup audit dependency unavailable",
                                )
                            })?;
                        work.check()?;
                        Ok(bytes)
                    };
                    // Retain the exact store, byte reservation and work registration
                    // until the bounded result itself is consumed or dropped.
                    match read() {
                        Ok(bytes) => Ok((bytes, work)),
                        Err(error) => Err(kasumi_serving::ChildFailure::Stopped(error)),
                    }
                })
                .map_err(crate::backup_verify::child_refused)?;
            let (ciphertext, ownership) = tokio::select! {
                result = read.wait() => result.map_err(|_| Error::new(ErrorCode::Unavailable, "backup audit read failed"))??,
                _ = cancelled(cancellation) => return Err(cancelled_error()),
            };
            let reference = tokio::select! {
                result = crate::backup_verify::verify_audit_dependency(state, root, &self.store, &ciphertext, &link) => result.map_err(|_| Error::new(ErrorCode::Corruption, "backup audit source verification failed"))?,
                _ = cancelled(cancellation) => return Err(cancelled_error()),
            };
            ownership.check()?;
            if total_segments == 0 && retention.archive_head.as_ref() != Some(&reference) {
                return Err(Error::new(
                    ErrorCode::Corruption,
                    "backup audit source head differs",
                ));
            }
            total_bytes = total_bytes
                .checked_add(reference.ciphertext_bytes)
                .ok_or_else(|| Error::new(ErrorCode::Corruption, "backup audit bytes overflow"))?;
            total_segments = total_segments
                .checked_add(1)
                .ok_or_else(|| Error::new(ErrorCode::Corruption, "backup audit count overflow"))?;
            if total_bytes > retention.archive_bytes || total_segments > retention.archive_segments
            {
                return Err(Error::new(
                    ErrorCode::Corruption,
                    "backup audit accounting exceeded",
                ));
            }
            let upload = tokio::select! {
                result = destination.put(link.object_id, kasumi_store::BackupUpload::received(ciphertext)) => result,
                _ = cancelled(cancellation) => return Err(cancelled_error()),
            };
            ownership.check()?;
            let copied = tokio::select! {
                result = destination.get(link.object_id, MAX_AUDIT_SEGMENT_BYTES) => result.map_err(|readback| {
                    Error::new(ErrorCode::Unavailable, "backup audit copy unavailable")
                        .with_physical_source(AuditCopyFailure { object_id: link.object_id, upload: upload.err(), readback }.into())
                })?,
                _ = cancelled(cancellation) => return Err(cancelled_error()),
            };
            let verified = tokio::select! {
                result = crate::backup_verify::verify_audit_dependency(state, root, &self.store, &copied, &link) => result.map_err(|original| Error::new(ErrorCode::Corruption, "backup audit copy verification failed").with_physical_source(original))?,
                _ = cancelled(cancellation) => return Err(cancelled_error()),
            };
            if verified != reference {
                return Err(Error::new(
                    ErrorCode::Corruption,
                    "backup audit copy source differs",
                ));
            }
            ownership.check()?;
            expected = reference.previous;
        }
        if total_bytes != retention.archive_bytes || total_segments != retention.archive_segments {
            return Err(Error::new(
                ErrorCode::Corruption,
                "backup audit graph incomplete",
            ));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn copy_history_dependency(
        &self,
        context: &RequestContext,
        policy_epoch: u64,
        source: &dyn BackupDestination,
        destination: &dyn BackupDestination,
        object_id: &str,
        ciphertext_sha256: &str,
        max_plaintext: usize,
        cancellation: &QueryCancellation,
    ) -> Result<kasumi_store::BackupContents> {
        self.engine
            .authorize_release(context, None, Action::Admin, policy_epoch)?;
        let verified = self
            .verified_history_object(
                source,
                object_id,
                ciphertext_sha256,
                max_plaintext,
                cancellation,
            )
            .await?;
        let id = uuid::Uuid::parse_str(object_id)
            .map_err(|_| Error::new(ErrorCode::Corruption, "history object identity invalid"))?;
        let bytes = tokio::select! {
            result = source.get(id, max_plaintext.saturating_add(OBJECT_OVERHEAD)) =>
                result.map_err(|_| Error::new(ErrorCode::Unavailable, "backup history source unavailable"))?,
            _ = cancelled(cancellation) => return Err(cancelled_error()),
        };
        if hex::encode(Sha256::digest(&bytes)) != ciphertext_sha256 {
            return Err(Error::new(
                ErrorCode::Corruption,
                "backup history source changed",
            ));
        }
        self.engine
            .authorize_release(context, None, Action::Admin, policy_epoch)?;
        let _put_result = tokio::select! {
            result = destination.put(id, kasumi_store::BackupUpload::received(bytes)) => result,
            _ = cancelled(cancellation) => return Err(cancelled_error()),
        };
        let copied = self
            .verified_history_object(
                destination,
                object_id,
                ciphertext_sha256,
                max_plaintext,
                cancellation,
            )
            .await?;
        if copied.snapshot != verified.snapshot {
            return Err(Error::new(
                ErrorCode::Corruption,
                "backup history destination differs",
            ));
        }
        self.engine
            .authorize_release(context, None, Action::Admin, policy_epoch)?;
        Ok(copied)
    }
}
