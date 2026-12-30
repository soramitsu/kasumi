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
    let Some(bytes) = view.get(SNAPSHOT, b"current", MAX_SNAPSHOT_COVERAGE_BYTES)? else {
        view.close()?;
        return Ok(None);
    };
    let manifest: SnapshotManifest = decode_snapshot_record_admitted(&bytes, |_| Ok(()))?;
    drop(bytes);
    validate_snapshot_manifest(&manifest, limit)?;

    // Both passes use one pinned native root. No envelope record reaches the
    // decoder before the complete stored manifest digest has been verified.
    let transfer = wire.is_some();
    let digest = if let Some(wire) = wire {
        let image = SnapshotImage::from_stored_frames(view.fork()?, layout(&manifest), check)?;
        wire.insert(image).sha256().to_owned()
    } else {
        let mut digest = Sha256::new();
        for index in 0..manifest.chunks {
            check()?;
            digest.update(chunk(&view, &manifest, index)?.as_ref());
        }
        hex::encode(digest.finalize())
    };
    ensure!(digest == manifest.sha256, "snapshot content digest differs");

    let mut chunks = Chunks {
        view: &view,
        manifest: &manifest,
        next: 0,
        current: None,
        failure: None,
        check,
    };
    // Preserve the detached one-spool path when it fits. Otherwise keep a
    // fork of this authenticated root, without charging a whole second copy.
    let decoded = if transfer || !EncryptedSpool::fits_budget(store.scratch_disk(), manifest.bytes)?
    {
        SnapshotEnvelope::decode_stored(&mut chunks, limit, &view, layout(&manifest), check)
    } else {
        SnapshotEnvelope::decode_bounded(
            store.scratch_disk(),
            &mut chunks,
            limit,
            Some(manifest.bytes),
        )
    };
    // Read only returns io::Error. Give the caller the actual storage error,
    // including typed access and capacity denials, when the decoder saw one.
    let failure = chunks.failure.take();
    drop(chunks);
    let close = view.close();
    if let Some(original) = failure {
        return Err(original.into());
    }
    let snapshot = decoded?;
    let verified = close.and_then(|()| {
        let current =
            load_manifest(store, b"current", limit)?.context("recovery snapshot absent")?;
        ensure!(
            manifest == current,
            "original snapshot changed during recovery"
        );
        validate_selected_snapshot_coverage(domains, &snapshot, &current)
    });
    if let Err(error) = verified {
        snapshot.backend.close()?;
        return Err(error.into());
    }
    Ok(Some(snapshot))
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
