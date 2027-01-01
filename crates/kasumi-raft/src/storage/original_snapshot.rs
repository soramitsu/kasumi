//! Authenticate a stored original envelope without materializing an encrypted
//! copy of the whole envelope alongside the decoded backend.
use super::*;
use kasumi_store::{PlaintextValue, TenantReadView};
use sha2::{Digest, Sha256};
use std::io::{self, Cursor};

pub(super) fn load(
    domains: &TenantStorageSet,
    limit: u64,
) -> Result<Option<SnapshotEnvelope>, ScratchOperationFailure> {
    load_while(domains, limit, &|| Ok(()))
}

pub(super) fn load_while(
    domains: &TenantStorageSet,
    limit: u64,
    check: &dyn Fn() -> Result<()>,
) -> Result<Option<SnapshotEnvelope>, ScratchOperationFailure> {
    select(domains, limit, check, None)
}

/// The wire image and decoded backend must refer to the same generation.
/// Leave both copies detached when there is room, as for fresh captures.
/// Otherwise authenticate the entire wire representation on a fork of the
/// decoder's exact root. Only that wire pin may outlive this blocking call.
pub(super) fn transfer(
    domains: &StorageHandle<TenantStorageSet>,
    limit: u64,
    owner: &Arc<SnapshotBufferOwner>,
    accept: impl FnOnce(&SnapshotEnvelope) -> Result<bool>,
) -> Result<Option<Snapshot<TypeConfig>>, ScratchOperationFailure> {
    let store = domains.application();
    let Some(manifest) = load_manifest(store, b"current", limit)? else {
        return Ok(None);
    };
    if EncryptedSpool::fits_copies(store.scratch_disk(), manifest.bytes, 2)? {
        let snapshot = load_snapshot(store, limit)?.context("current snapshot disappeared")?;
        validate_snapshot_coverage(domains, &snapshot, limit)?;
        if !accept(&snapshot)? {
            return Ok(None);
        }
        let image = snapshot.encode(limit)?;
        return Ok(Some(application_transfer(
            snapshot.meta,
            image,
            domains,
            owner,
        )?));
    }
    let check = || {
        owner.check()?;
        domains.check_access()
    };
    let mut wire = None;
    let selected = (|| -> Result<_, ScratchOperationFailure> {
        let snapshot = select(domains, limit, &check, Some(&mut wire))?
            .context("current snapshot disappeared")?;
        let accepted = (|| -> Result<bool> {
            if !accept(&snapshot)? {
                return Ok(false);
            }
            if let Some(retirement) = &snapshot.retirement {
                retirement.verified_records()?.visit(|_, _| check())?;
            }
            check()?;
            Ok(true)
        })();
        let accepted = owner.settle_transfer(accepted, snapshot.backend.close())?;
        Ok(accepted.then_some(snapshot.meta))
    })();
    let meta = match selected {
        Ok(Some(meta)) => meta,
        other => {
            let close = wire.map_or(Ok(()), SnapshotImage::close);
            return owner.settle_transfer(other.map(|_| None), close);
        }
    };
    let image = wire.context("missing authenticated snapshot envelope")?;
    Ok(Some(application_transfer(meta, image, domains, owner)?))
}

fn layout(manifest: &SnapshotManifest) -> kasumi_store::StoredSnapshotLayout {
    let mut prefix = manifest.id.as_bytes().to_vec();
    prefix.push(b'/');
    kasumi_store::StoredSnapshotLayout {
        namespace: SNAPSHOT,
        prefix,
        encoded_bytes: manifest.bytes,
        chunk_bytes: SNAPSHOT_CHUNK_BYTES as u64,
        // The transfer covers every encoded byte. The decoder overwrites
        // these fields with the authenticated DATA range for the backend.
        payload_start: 0,
        payload_bytes: manifest.bytes,
        frame_bytes: SNAPSHOT_CHUNK_BYTES as u64,
        gap_bytes: 0,
    }
}

fn select(
    domains: &TenantStorageSet,
    limit: u64,
    check: &dyn Fn() -> Result<()>,
    wire: Option<&mut Option<SnapshotImage>>,
) -> Result<Option<SnapshotEnvelope>, ScratchOperationFailure> {
    let store = domains.application();
    let view = store.read_view()?;
    let manifest = (|| -> Result<Option<SnapshotManifest>> {
        let Some(bytes) = view.get(SNAPSHOT, b"current", MAX_SNAPSHOT_COVERAGE_BYTES)? else {
            return Ok(None);
        };
        let manifest = decode_snapshot_record_admitted(&bytes, |_| Ok(()))?;
        validate_snapshot_manifest(&manifest, limit)?;
        Ok(Some(manifest))
    })();
    let manifest = match manifest {
        Ok(Some(manifest)) => manifest,
        other => return settle_view(other.map(|_| None), view.close()).map_err(Into::into),
    };
    let decoded = decode_pinned(&view, &manifest, limit, check, wire, false);
    let snapshot = settle_decode(decoded, view.close())?;
    let verified = (|| {
        let current =
            load_manifest(store, b"current", limit)?.context("recovery snapshot absent")?;
        ensure!(
            manifest == current,
            "original snapshot changed during recovery"
        );
        validate_selected_snapshot_coverage(domains, &snapshot, &current)
    })();
    if let Err(error) = verified {
        return Err(close_failed(snapshot, error).into());
    }
    Ok(Some(snapshot))
}

// Never replace a typed primary failure with a secondary close error.
// Native cleanup remains registered in the store's own census.
pub(super) fn settle_view<T>(result: Result<T>, close: Result<()>) -> Result<T> {
    match (result, close) {
        (Err(error), Err(secondary)) => Err(error.context(secondary)),
        (Ok(_), Err(error)) => Err(error),
        (result, Ok(())) => result,
    }
}

pub(super) fn close_failed(snapshot: SnapshotEnvelope, error: anyhow::Error) -> anyhow::Error {
    match snapshot.backend.close() {
        Err(secondary) => error.context(secondary),
        Ok(()) => error,
    }
}

pub(super) fn settle_decode(
    result: Result<SnapshotEnvelope, ScratchOperationFailure>,
    close: Result<()>,
) -> Result<SnapshotEnvelope, ScratchOperationFailure> {
    match (result, close) {
        (Ok(snapshot), Err(error)) => Err(close_failed(snapshot, error).into()),
        (Err(ScratchOperationFailure::Operation(error)), Err(secondary)) => {
            Err(error.context(secondary).into())
        }
        // An owning constructor failure must reach its scratch guard intact.
        (result, _) => result,
    }
}

/// Decode authenticated bytes only. The caller must independently bind
/// this root to current coverage or to its private receiving marker.
pub(super) fn decode_pinned(
    view: &TenantReadView,
    manifest: &SnapshotManifest,
    limit: u64,
    check: &dyn Fn() -> Result<()>,
    wire: Option<&mut Option<SnapshotImage>>,
    pin_backend: bool,
) -> Result<SnapshotEnvelope, ScratchOperationFailure> {
    // Both passes use one pinned native root. No envelope record reaches the
    // decoder before the complete stored manifest digest has been verified.
    let transfer = wire.is_some() || pin_backend;
    let digest = if let Some(wire) = wire {
        let image = SnapshotImage::from_stored_frames(view.fork()?, layout(manifest), check)?;
        wire.insert(image).sha256().to_owned()
    } else {
        let mut digest = Sha256::new();
        for index in 0..manifest.chunks {
            check()?;
            digest.update(chunk(view, manifest, index)?.as_ref());
        }
        hex::encode(digest.finalize())
    };
    ensure!(digest == manifest.sha256, "snapshot content digest differs");

    let mut chunks = Chunks {
        view,
        manifest,
        next: 0,
        current: None,
        failure: None,
        check,
    };
    // Preserve the detached one-spool path when it fits. Otherwise keep a
    // fork of this authenticated root, without charging a whole second copy.
    let decoded = if transfer || !EncryptedSpool::fits_budget(view.scratch_disk(), manifest.bytes)?
    {
        SnapshotEnvelope::decode_stored(&mut chunks, limit, view, layout(manifest), check)
    } else {
        SnapshotEnvelope::decode_bounded(
            view.scratch_disk(),
            &mut chunks,
            limit,
            Some(manifest.bytes),
        )
    };
    // Read only returns io::Error. Give the caller the actual storage error,
    // including typed access and capacity denials, when the decoder saw one.
    let failure = chunks.failure.take();
    drop(chunks);
    if let Some(original) = failure {
        return Err(original.into());
    }
    decoded
}

fn chunk(view: &TenantReadView, manifest: &SnapshotManifest, index: u64) -> Result<PlaintextValue> {
    // Manifest validation binds the exact chunk count to the capped length.
    let remaining = manifest.bytes - index * SNAPSHOT_CHUNK_BYTES as u64;
    let expected = remaining.min(SNAPSHOT_CHUNK_BYTES as u64) as usize;
    let bytes = view
        .get(SNAPSHOT, &chunk_key(manifest, index), expected)?
        .context("missing snapshot chunk")?;
    ensure!(bytes.len() == expected, "snapshot chunk length mismatch");
    Ok(bytes)
}

struct Chunks<'a> {
    view: &'a TenantReadView,
    manifest: &'a SnapshotManifest,
    next: u64,
    current: Option<Cursor<PlaintextValue>>,
    failure: Option<anyhow::Error>,
    check: &'a dyn Fn() -> Result<()>,
}

impl Read for Chunks<'_> {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        if dst.is_empty() {
            return Ok(0);
        }
        if let Some(current) = &mut self.current {
            let n = current.read(dst)?;
            if n != 0 {
                return Ok(n);
            }
        }
        // Retire the current native plaintext grant before acquiring the next.
        self.current = None;
        if self.next == self.manifest.chunks {
            return Ok(0);
        }
        let bytes = (self.check)()
            .and_then(|()| chunk(self.view, self.manifest, self.next))
            .map_err(|original| {
                self.failure = Some(original);
                io::Error::other("original snapshot chunk read failed")
            })?;
        self.next += 1;
        let cursor = self.current.insert(Cursor::new(bytes));
        cursor.read(dst)
    }
}
