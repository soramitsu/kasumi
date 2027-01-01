//! Unpublished Raft application transfers. In raft.snapshot a private key
//! "receive/" followed by the fixed transfer-cell ordinal (one binary byte)
//! contains a canonical SnapshotManifest for the committed prefix. Its UUID
//! names ordinary encrypted snapshot chunks. Neither readers nor builders
//! select these keys. Only the exact cell writes its slot, until install
//! atomically moves the marker to pending under the snapshot gate.
//!
//! The tracked closing or installing worker reclaims an abandoned prefix.
//! Slot reuse and startup are the fallback after interruption. A crash
//! during deletion leaves the same marker for the next recovery attempt.
use super::*;
use kasumi_store::{DiskMemoryLease, TenantReadView};
use sha2::{Digest, Sha256};

const WIDTH: u64 = SNAPSHOT_CHUNK_BYTES as u64;
const SLOTS: usize = crate::SNAPSHOT_BUFFER_SLOTS;
const _: () = assert!(SLOTS <= 256);

fn marker(slot: usize) -> [u8; 9] {
    let mut key = *b"receive/\0";
    key[8] = slot as u8;
    key
}

fn at(view: &TenantReadView, key: &[u8], limit: u64) -> Result<Option<SnapshotManifest>> {
    let Some(bytes) = view.get(SNAPSHOT, key, MAX_SNAPSHOT_COVERAGE_BYTES)? else {
        return Ok(None);
    };
    let manifest = decode_snapshot_record_admitted(&bytes, |_| Ok(()))?;
    validate_snapshot_manifest(&manifest, limit)?;
    Ok(Some(manifest))
}

// Account for all UUID owners on one immutable root. In particular, never
// trust a cleanup cursor that aliases live data or another RPC's prefix.
fn private(view: &TenantReadView, slot: usize, id: &str, limit: u64) -> Result<()> {
    let distinct = |key: &[u8]| -> Result<()> {
        ensure!(
            at(view, key, limit)?.is_none_or(|other| other.id != id),
            "received snapshot aliases another generation"
        );
        Ok(())
    };
    for key in [b"current".as_slice(), b"pending", b"obsolete"] {
        distinct(key)?;
    }
    for other in 0..SLOTS {
        if slot != other {
            distinct(&marker(other))?;
        }
    }
    Ok(())
}

fn remove(
    domains: &TenantStorageSet,
    slot: usize,
    manifest: &SnapshotManifest,
    limit: u64,
) -> Result<()> {
    let store = domains.application();
    ensure!(
        load_snapshot_coverage(domains.custody().store())?
            .is_none_or(|coverage| coverage.manifest_id != manifest.id),
        "received cleanup marker aliases control coverage"
    );
    let view = store.read_view()?;
    let checked = (|| {
        ensure!(
            at(&view, &marker(slot), limit)?.as_ref() == Some(manifest),
            "received cleanup marker changed"
        );
        private(&view, slot, &manifest.id, limit)
    })();
    original_snapshot::settle_view(checked, view.close())?;
    for first in (0..manifest.chunks).step_by(1024) {
        let end = manifest.chunks.min(first + 1024);
        let writes = (first..end)
            .map(|index| delete(SNAPSHOT, chunk_key(manifest, index)))
            .collect::<Vec<_>>();
        store.write_batch(&writes)?;
    }
    store.write_batch(&[delete(SNAPSHOT, marker(slot).to_vec())])
}

pub(super) fn recover(domains: &TenantStorageSet, limit: u64) -> Result<()> {
    let store = domains.application();
    // Only during open or after terminal transfer retirement. In either
    // case no writer or cleanup worker can change a private prefix.
    let view = store.read_view()?;
    let mut slots = [false; SLOTS];
    let checked = (|| -> Result<()> {
        for (slot, occupied) in slots.iter_mut().enumerate() {
            *occupied = at(&view, &marker(slot), limit)?.is_some();
        }
        Ok(())
    })();
    original_snapshot::settle_view(checked, view.close())?;
    for (slot, occupied) in slots.into_iter().enumerate() {
        if occupied {
            let manifest = load_manifest(store, &marker(slot), limit)?
                .context("received cleanup marker absent")?;
            remove(domains, slot, &manifest, limit)?;
        }
    }
    Ok(())
}

// Capture before finish consumes the receiver. The caller keeps the exact
// slot occupied until this token is dropped or its blocking cleanup returns.
pub(crate) struct Cleanup {
    domains: StorageHandle<TenantStorageSet>,
    slot: usize,
    id: String,
    limit: u64,
    may_own: Arc<AtomicBool>,
}

impl Cleanup {
    pub(crate) fn abandon(self) -> Result<()> {
        // A completed move to pending or a custody handoff has no private
        // data left. Application keys may already have been revoked.
        if !self.may_own.load(Ordering::Acquire) {
            return Ok(());
        }
        // On an ambiguous write, the durable marker is authoritative about
        // the prefix length. Only this exact slot AND UUID can be reclaimed.
        if let Some(manifest) =
            load_manifest(self.domains.application(), &marker(self.slot), self.limit)?
            && manifest.id == self.id
        {
            remove(&self.domains, self.slot, &manifest, self.limit)?;
        }
        self.may_own.store(false, Ordering::Release);
        Ok(())
    }
}

pub(crate) struct Receiver {
    slot: usize,
    limit: u64,
    committed: SnapshotManifest,
    digest: Sha256,
    poisoned: bool,
    may_own: Arc<AtomicBool>,
    // The transfer cell funds the fixed fields. Its one additional buffer
    // is admitted before allocation and freed before returning its lease.
    tail: Vec<u8>,
    charge: Option<DiskMemoryLease>,
    domains: StorageHandle<TenantStorageSet>,
}

impl std::fmt::Debug for Receiver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Receiver").finish_non_exhaustive()
    }
}

impl Receiver {
    pub(crate) fn new(
        domains: StorageHandle<TenantStorageSet>,
        slot: usize,
        limit: u64,
    ) -> Result<Self> {
        ensure!(slot < SLOTS && limit > 0, "invalid receiving slot or limit");
        Ok(Self {
            slot,
            limit,
            committed: SnapshotManifest {
                version: 1,
                sha256: String::new(),
                id: uuid::Uuid::new_v4().to_string(),
                bytes: 0,
                chunks: 0,
            },
            digest: Sha256::new(),
            poisoned: false,
            may_own: Arc::new(AtomicBool::new(false)),
            tail: Vec::new(),
            charge: None,
            domains,
        })
    }

    pub(crate) fn domains(&self) -> &StorageHandle<TenantStorageSet> {
        &self.domains
    }

    pub(crate) fn cleanup_token(&self) -> Cleanup {
        Cleanup {
            domains: self.domains.clone(),
            slot: self.slot,
            id: self.committed.id.clone(),
            limit: self.limit,
            may_own: self.may_own.clone(),
        }
    }

    pub(crate) fn abandon(self) -> Result<()> {
        let cleanup = self.cleanup_token();
        // Free the admitted tail before requesting cleanup workspace.
        drop(self);
        cleanup.abandon()
    }

    fn start(&mut self) -> Result<()> {
        let store = self.domains.application();
        let charge = store
            .plaintext_memory_owner()
            .clone()
            .reserve_installed(WIDTH)?;
        if let Some(old) = load_manifest(store, &marker(self.slot), self.limit)? {
            remove(&self.domains, self.slot, &old, self.limit)?;
        }
        let view = store.read_view()?;
        let checked = private(&view, self.slot, &self.committed.id, self.limit);
        original_snapshot::settle_view(checked, view.close())?;
        self.charge = Some(charge);
        Ok(())
    }

    fn flush_chunk(&mut self) -> Result<()> {
        if self.tail.is_empty() {
            return Ok(());
        }
        let store = self.domains.application();
        let key = marker(self.slot);
        let next = SnapshotManifest {
            version: 1,
            id: self.committed.id.clone(),
            sha256: hex::encode(self.digest.clone().finalize()),
            bytes: self.committed.bytes + self.tail.len() as u64,
            chunks: self.committed.chunks + 1,
        };
        let encoded = serde_json::to_vec(&next)?;
        // The batch owns the actual tail buffer through its synchronous
        // commit. An uncertain write is never retried on this receiver.
        self.poisoned = true;
        self.may_own.store(true, Ordering::Release);
        store.write_batch(&[
            put(
                SNAPSHOT,
                &chunk_key(&next, self.committed.chunks),
                std::mem::take(&mut self.tail),
            ),
            put(SNAPSHOT, &key, encoded),
        ])?;
        self.domains.check_access()?;
        self.committed = next;
        self.poisoned = false;
        Ok(())
    }

    fn len(&self) -> u64 {
        self.committed.bytes + self.tail.len() as u64
    }

    fn visit(
        &self,
        mut position: u64,
        count: usize,
        mut apply: impl FnMut(usize, &[u8]) -> Result<()>,
    ) -> Result<usize> {
        ensure!(!self.poisoned, "received snapshot write failed");
        self.domains.check_access()?;
        let mut offset = 0;
        while offset < count && position < self.len() {
            let chunk;
            let bytes = if position < self.committed.bytes {
                chunk = self
                    .domains
                    .application()
                    .get_bounded(
                        SNAPSHOT,
                        &chunk_key(&self.committed, position / WIDTH),
                        SNAPSHOT_CHUNK_BYTES,
                    )?
                    .context("missing received chunk")?;
                ensure!(
                    chunk.len() == SNAPSHOT_CHUNK_BYTES,
                    "incomplete received chunk"
                );
                &chunk[(position % WIDTH) as usize..]
            } else {
                &self.tail[(position - self.committed.bytes) as usize..]
            };
            let n = bytes.len().min(count - offset);
            apply(offset, &bytes[..n])?;
            position += n as u64;
            offset += n;
        }
        self.domains.check_access()?;
        Ok(offset)
    }

    pub(crate) fn read_at(&mut self, position: u64, dst: &mut [u8]) -> Result<usize> {
        self.visit(position, dst.len(), |offset, bytes| {
            dst[offset..offset + bytes.len()].copy_from_slice(bytes);
            Ok(())
        })
    }

    pub(crate) fn write_at(&mut self, position: u64, bytes: &[u8]) -> Result<()> {
        ensure!(position <= self.len(), "sparse snapshot write");
        ensure!(
            position
                .checked_add(bytes.len() as u64)
                .is_some_and(|end| end <= self.limit),
            "snapshot exceeds byte limit"
        );
        // Check the complete overlap before changing even the in-memory
        // suffix. The digest sees each accepted byte exactly once.
        let matched = self.visit(position, bytes.len(), |offset, previous| {
            ensure!(
                previous == &bytes[offset..offset + previous.len()],
                "snapshot retry differs"
            );
            Ok(())
        })?;
        let mut rest = &bytes[matched..];
        if !rest.is_empty() && self.charge.is_none() {
            self.start()?;
        }
        while !rest.is_empty() {
            let room = SNAPSHOT_CHUNK_BYTES - self.tail.len();
            if self.tail.is_empty() {
                self.tail.try_reserve_exact(room)?;
            }
            let (next, remaining) = rest.split_at(room.min(rest.len()));
            self.tail.extend_from_slice(next);
            self.digest.update(next);
            rest = remaining;
            if self.tail.len() == SNAPSHOT_CHUNK_BYTES {
                self.flush_chunk()?;
            }
        }
        self.domains.check_access()
    }

    // The installing caller retains the exact cell until stage or failure.
    pub(crate) fn finish(
        mut self,
        target: &TenantStorageSet,
    ) -> Result<(SnapshotEnvelope, Sealed), ScratchOperationFailure> {
        ensure!(
            std::ptr::eq(&*self.domains, target),
            "snapshot destination differs"
        );
        ensure!(!self.poisoned && self.len() > 0, "invalid receiving state");
        self.domains.check_access()?;
        self.flush_chunk()?;
        drop(self.charge.take());
        let store = target.application();
        let view = store.read_view()?;
        let decoded = (|| -> Result<_, ScratchOperationFailure> {
            ensure!(
                at(&view, &marker(self.slot), self.limit)?.as_ref() == Some(&self.committed),
                "received manifest differs"
            );
            private(&view, self.slot, &self.committed.id, self.limit)?;
            original_snapshot::decode_pinned(
                &view,
                &self.committed,
                self.limit,
                &|| target.check_access(),
                None,
                true,
            )
        })();
        let close = view.close();
        let mut envelope = original_snapshot::settle_decode(decoded, close)?;
        if envelope.kind == SnapshotKind::Custody {
            // Even an empty DATA range owns a native application reader.
            // Settle it before deleting chunks or closing the application.
            if !envelope.backend.is_empty() {
                return Err(original_snapshot::close_failed(
                    envelope,
                    anyhow::anyhow!("custody snapshot contains application payload"),
                )
                .into());
            }
            envelope.backend.close()?;
            remove(target, self.slot, &self.committed, self.limit)?;
            self.may_own.store(false, Ordering::Release);
            envelope.backend =
                SnapshotImage::from_bytes(target.custody().store().scratch_disk(), &[])?;
        }
        let checked = target.check_access().and_then(|()| identity(&envelope));
        let identity = match checked {
            Ok(identity) => identity,
            Err(error) => return Err(original_snapshot::close_failed(envelope, error).into()),
        };
        Ok((
            envelope,
            Sealed {
                domains: self.domains,
                slot: self.slot,
                manifest: self.committed,
                may_own: self.may_own,
                limit: self.limit,
                identity,
            },
        ))
    }
}

fn identity(envelope: &SnapshotEnvelope) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    serde_json::to_writer(
        &mut hash,
        &(
            envelope.version,
            envelope.kind,
            &envelope.meta,
            &envelope.retirement,
            &envelope.first_membership,
            &envelope.initialization_association,
            envelope.backend.len(),
            envelope.backend.sha256(),
        ),
    )?;
    Ok(hash.finalize().into())
}

pub(crate) struct Sealed {
    domains: StorageHandle<TenantStorageSet>,
    slot: usize,
    manifest: SnapshotManifest,
    may_own: Arc<AtomicBool>,
    limit: u64,
    identity: [u8; 32],
}

impl Sealed {
    pub(super) fn stage(
        self,
        target: &TenantStorageSet,
        envelope: &SnapshotEnvelope,
    ) -> Result<PendingSnapshot> {
        ensure!(
            std::ptr::eq(&*self.domains, target),
            "snapshot destination changed"
        );
        ensure!(
            envelope.kind == SnapshotKind::Application && self.identity == identity(envelope)?,
            "received snapshot identity changed"
        );
        target.check_access()?;
        if let Some(retirement) = &envelope.retirement {
            retirement.verified_records()?;
        }
        let view = target.application().read_view()?;
        let checked = private(&view, self.slot, &self.manifest.id, self.limit);
        original_snapshot::settle_view(checked, view.close())?;
        let digest = crate::snapshot_codec::StreamDigest {
            len: self.manifest.bytes,
            sha256: self.manifest.sha256.clone(),
            backend_len: envelope.backend.len(),
            backend_sha256: envelope.backend.sha256().into(),
        };
        let (_, pending) = begin_staging_from(
            target,
            &envelope.meta,
            envelope.retirement.as_ref(),
            &digest,
            self.limit,
            &BackgroundCommits::Direct,
            Some((&marker(self.slot), &self.manifest)),
        )?;
        self.may_own.store(false, Ordering::Release);
        Ok(pending)
    }
}
