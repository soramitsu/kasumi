//! Publish large replayable standalone snapshots without a second on-disk
//! copy. Neither pass may select any new state. Only the caller's final
//! application and custody transaction can select the staged chunks.
use super::*;
use crate::snapshot_codec::StreamingSnapshot;

pub(super) fn stage(
    domains: &TenantStorageSet,
    logical: &LogicalSnapshot,
    limit: u64,
    commits: &BackgroundCommits,
) -> Result<PendingSnapshot, ScratchOperationFailure> {
    let stream = StreamingSnapshot {
        meta: &logical.meta,
        backend: &logical.backend,
        retirement: logical.retirement.as_ref(),
        first_membership: logical.first_membership.as_ref(),
        initialization_association: logical.initialization_association.as_ref(),
    };
    let expected = stream.encode(&mut io::sink(), limit, || commits.check_private_capture())?;
    commits.check_private_capture()?;
    let (manifest, pending) = begin_staging(
        domains,
        &logical.meta,
        logical.retirement.as_ref(),
        &expected,
        limit,
        commits,
    )?;
    // From the first persistent effect, group closing removes pacing but does
    // not cancel publication. A failed replay leaves only a cleanup cursor.
    let mut output = ChunkWriter {
        store: domains.application(),
        manifest: &manifest,
        commits,
        bytes: Vec::with_capacity(SNAPSHOT_CHUNK_BYTES),
        next: 0,
        remaining: expected.len,
        failure: None,
    };
    let second = stream.encode(&mut output, limit, || Ok(()));
    if let Some(error) = output.failure.take() {
        // Only a constructor failure carries native scratch custody. A later
        // admission refusal cannot prove the failed staging write had no effect.
        if let Err(original @ ScratchOperationFailure::Creation(_)) = second {
            return Err(original);
        }
        return Err(error.into());
    }
    let actual = second?;
    ensure!(
        actual == expected && output.remaining == 0,
        "captured snapshot changed while staging"
    );
    output.commit()?;
    ensure!(
        output.next == manifest.chunks,
        "snapshot staging count differs"
    );
    Ok(pending)
}

struct ChunkWriter<'a> {
    store: &'a TenantStore,
    manifest: &'a SnapshotManifest,
    commits: &'a BackgroundCommits,
    bytes: Vec<u8>,
    next: u64,
    remaining: u64,
    failure: Option<anyhow::Error>,
}

impl ChunkWriter<'_> {
    fn commit(&mut self) -> Result<()> {
        if self.bytes.is_empty() {
            return Ok(());
        }
        ensure!(
            self.next < self.manifest.chunks,
            "unexpected snapshot chunk"
        );
        let key = chunk_key(self.manifest, self.next);
        let bytes = std::mem::take(&mut self.bytes);
        self.commits
            .snapshot_commit(self.store, &[put(SNAPSHOT, &key, bytes)])?;
        self.next += 1;
        Ok(())
    }
}

impl Write for ChunkWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.failure.is_some() {
            return Err(io::Error::other("snapshot staging already failed"));
        }
        if bytes.len() as u64 > self.remaining {
            self.failure = Some(anyhow::anyhow!("snapshot grew beyond its pending manifest"));
            return Err(io::Error::other("unexpected snapshot growth"));
        }
        let n = bytes.len().min(SNAPSHOT_CHUNK_BYTES - self.bytes.len());
        if self.bytes.capacity() == 0 {
            self.bytes.reserve_exact(SNAPSHOT_CHUNK_BYTES);
        }
        self.bytes.extend_from_slice(&bytes[..n]);
        self.remaining -= n as u64;
        if self.bytes.len() == SNAPSHOT_CHUNK_BYTES
            && let Err(error) = self.commit()
        {
            self.failure = Some(error);
            return Err(io::Error::other("snapshot staging failed"));
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        // A producer flush is not a storage chunk boundary.
        Ok(())
    }
}
