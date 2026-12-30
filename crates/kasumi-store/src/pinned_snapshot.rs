//! A seekable payload inside one already selected, encrypted chunk sequence.
//! Storage reads stay on the same native root through the last image clone.
use super::*;
use crate::{PlaintextValue, TenantReadView};
use anyhow::{Context, Result, ensure};

/// Payload frames have a fixed gap and every frame except the last is full.
/// Chunk keys are the given prefix followed by a big-endian u64 ordinal.
pub struct StoredSnapshotLayout {
    pub namespace: &'static str,
    pub prefix: Vec<u8>,
    pub encoded_bytes: u64,
    pub chunk_bytes: u64,
    pub payload_start: u64,
    pub payload_bytes: u64,
    pub frame_bytes: u64,
    pub gap_bytes: u64,
}

impl StoredSnapshotLayout {
    fn offset(&self, position: u64) -> Result<u64> {
        let gaps = (position / self.frame_bytes)
            .checked_mul(self.gap_bytes)
            .context("snapshot frame offset overflow")?;
        self.payload_start
            .checked_add(gaps)
            .and_then(|offset| offset.checked_add(position))
            .filter(|offset| *offset < self.encoded_bytes)
            .context("snapshot payload exceeds stored sequence")
    }
}

pub(super) struct Pinned {
    current: Option<(u64, PlaintextValue)>,
    failure: Option<anyhow::Error>,
    view: TenantReadView,
    layout: StoredSnapshotLayout,
}

impl std::fmt::Debug for Pinned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pinned").finish_non_exhaustive()
    }
}

impl Pinned {
    pub(super) fn read(&mut self, position: u64, dst: &mut [u8]) -> io::Result<usize> {
        // Read must return io::Error. Preserve the first typed storage failure
        // for the owner settling the native view, even across reader clones.
        if self.failure.is_some() {
            return Err(io::Error::other("pinned snapshot read already failed"));
        }
        self.read_at(position, dst).map_err(|failure| {
            self.current = None;
            self.failure = Some(failure);
            io::Error::other("pinned snapshot read failed")
        })
    }

    fn read_at(&mut self, position: u64, dst: &mut [u8]) -> Result<usize> {
        let layout = &self.layout;
        if dst.is_empty() || position == layout.payload_bytes {
            return Ok(0);
        }
        ensure!(position < layout.payload_bytes, "invalid snapshot position");
        let offset = layout.offset(position)?;
        let index = offset / layout.chunk_bytes;
        if !matches!(self.current, Some((old, _)) if old == index) {
            // Release the previous admitted plaintext before fetching another.
            self.current = None;
            let mut key = layout.prefix.clone();
            key.extend_from_slice(&index.to_be_bytes());
            let left = layout.encoded_bytes - index * layout.chunk_bytes;
            let expected = usize::try_from(left.min(layout.chunk_bytes))?;
            let chunk = self
                .view
                .get(layout.namespace, &key, expected)?
                .context("missing pinned snapshot chunk")?;
            ensure!(
                chunk.len() == expected,
                "pinned snapshot chunk length differs"
            );
            self.current = Some((index, chunk));
        }
        // A cached grant cannot authorize a read after revocation.
        self.view.tenant_store().check_access()?;
        let (_, chunk) = self.current.as_ref().context("snapshot chunk absent")?;
        let start = usize::try_from(offset % layout.chunk_bytes)?;
        let frame = layout.frame_bytes - position % layout.frame_bytes;
        let count = dst
            .len()
            .min(chunk.len() - start)
            .min(usize::try_from(frame.min(layout.payload_bytes - position))?);
        dst[..count].copy_from_slice(&chunk[start..start + count]);
        Ok(count)
    }
}

impl SnapshotImage {
    /// Release the pinned root or replay resources and return the first typed
    /// read failure before a new reservation or publication.
    /// Close pinned and replay images after releasing all dependent readers
    /// and clones. A composite releases its shares, leaving any pending
    /// staging owner responsible for final source closure.
    pub fn close(self) -> Result<()> {
        match self.backing {
            ImageBacking::Spool(_) => Ok(()),
            ImageBacking::Composite(composite) => composite_snapshot::Composite::close(composite),
            ImageBacking::Replay(replay) => replay_snapshot::Replay::close(replay),
            ImageBacking::Stored(pinned) => {
                let pinned = Arc::try_unwrap(pinned)
                    .map_err(|_| anyhow::anyhow!("snapshot readers still active"))?
                    .into_inner()
                    .map_err(|_| anyhow::anyhow!("pinned snapshot poisoned"))?;
                drop(pinned.current);
                let close = pinned.view.close();
                if let Some(failure) = pinned.failure {
                    return Err(failure);
                }
                close
            }
        }
    }

    /// Compute the digest from the pinned payload itself. The caller must also
    /// authenticate the framing, envelope digest and coverage before selecting it.
    pub fn from_stored_frames(
        view: TenantReadView,
        layout: StoredSnapshotLayout,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<Self> {
        ensure!(
            layout.chunk_bytes > 0
                && layout.frame_bytes > 0
                && layout.payload_start <= layout.encoded_bytes,
            "invalid stored snapshot layout"
        );
        let disk = view.scratch_disk().clone();
        let length = layout.payload_bytes;
        if length > 0 {
            layout.offset(length - 1)?;
        }
        let mut pinned = Pinned {
            current: None,
            failure: None,
            view,
            layout,
        };
        let mut digest = Sha256::new();
        let mut buffer = Zeroizing::new(vec![0; BLOCK]);
        let mut position = 0;
        while position < length {
            check()?;
            let count = pinned.read_at(position, &mut buffer)?;
            ensure!(count > 0, "stored snapshot ended early");
            digest.update(&buffer[..count]);
            position += count as u64;
        }
        pinned.current = None;
        Ok(Self {
            disk,
            backing: ImageBacking::Stored(Arc::new(Mutex::new(pinned))),
            length,
            sha256: hex::encode(digest.finalize()),
        })
    }
}
