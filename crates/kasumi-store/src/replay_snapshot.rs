//! A second pass over a verified stream. Retain the digest of each chunk in
//! encrypted scratch, and at most one plaintext chunk across all readers.
use super::*;
use anyhow::{Context, Result, ensure};

const DIGEST_BYTES: usize = 32;

/// Records the original bytes of a snapshot by digest. The producer must
/// authenticate the stream and its framing before selecting the resulting
/// image. No supplied digest can stand in for the original pass.
pub struct SnapshotReplay {
    length: u64,
    remaining: u64,
    chunk_size: u64,
    stream: Option<Sha256>,
    digests: EncryptedSpool,
}

impl std::fmt::Debug for SnapshotReplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SnapshotReplay").finish_non_exhaustive()
    }
}

impl SnapshotReplay {
    /// Reserve the complete encrypted digest table before accepting any data.
    pub fn new(disk: &Arc<ScratchDisk>, length: u64, chunk_size: usize) -> Result<Self> {
        let chunk_size = u64::try_from(chunk_size)?;
        ensure!(chunk_size > 0, "zero snapshot replay chunk size");
        let extent = length
            .div_ceil(chunk_size)
            .checked_mul(DIGEST_BYTES as u64)
            .context("snapshot replay digest extent overflow")?;
        let mut digests = EncryptedSpool::new(disk, extent)?;
        digests.reserve(extent)?;
        Ok(Self {
            length,
            remaining: length,
            chunk_size,
            stream: Some(Sha256::new()),
            digests,
        })
    }

    /// Supply one complete chunk in order. Only the final chunk may be short.
    /// A failed push invalidates the builder, including an excess final push.
    pub fn push(&mut self, chunk: &[u8]) -> Result<()> {
        let mut stream = self.stream.take().context("snapshot replay push failed")?;
        let expected = self.remaining.min(self.chunk_size);
        ensure!(
            expected > 0 && u64::try_from(chunk.len())? == expected,
            "snapshot replay chunk length differs"
        );
        self.digests.write_all(&Sha256::digest(chunk))?;
        stream.update(chunk);
        self.remaining -= expected;
        self.stream = Some(stream);
        Ok(())
    }

    /// Fetch by zero-based chunk ordinal. The callback must bound the returned
    /// allocation to one chunk. Both callbacks and the cache are shared across
    /// all readers and released with the last owner. Call SnapshotImage::close
    /// to recover the original typed failure after a reader reports an error.
    pub fn finish(
        mut self,
        fetch: impl FnMut(u64) -> Result<Zeroizing<Vec<u8>>> + Send + 'static,
        check: impl Fn() -> Result<()> + Send + 'static,
    ) -> Result<SnapshotImage> {
        let digest = self.stream.context("snapshot replay push failed")?;
        ensure!(
            self.remaining == 0 && self.digests.len() == self.digests.limit(),
            "snapshot replay stream incomplete"
        );
        check()?;
        self.digests.flush()?;
        // The first lookup also authenticates a just-written final block.
        self.digests.cached_index = None;
        self.digests.cached.fill(0);
        let disk = self.digests.disk().clone();
        let replay = Replay {
            current: None,
            failure: None,
            length: self.length,
            chunk_size: self.chunk_size,
            digests: self.digests,
            fetch: Box::new(fetch),
            check: Box::new(check),
        };
        Ok(SnapshotImage {
            disk,
            backing: ImageBacking::Replay(Arc::new(Mutex::new(replay))),
            length: self.length,
            sha256: hex::encode(digest.finalize()),
        })
    }
}

impl SnapshotImage {
    /// Whether reads use the chunk source retained by SnapshotReplay.
    pub fn is_replay(&self) -> bool {
        matches!(self.backing, ImageBacking::Replay(_))
    }
}

type Fetch = dyn FnMut(u64) -> Result<Zeroizing<Vec<u8>>> + Send;

pub(super) struct Replay {
    current: Option<(u64, Zeroizing<Vec<u8>>)>,
    failure: Option<ReadFailure>,
    length: u64,
    chunk_size: u64,
    digests: EncryptedSpool,
    fetch: Box<Fetch>,
    check: Box<dyn Fn() -> Result<()> + Send>,
}

impl std::fmt::Debug for Replay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Replay").finish_non_exhaustive()
    }
}

// A reader and its image owner share the first failure. Either may settle
// it, including a reader whose source was consumed during publication.
// Debug and Display must not expose provider details or plaintext.
#[derive(Clone)]
pub(super) struct ReadFailure(Arc<Mutex<Option<anyhow::Error>>>);
impl std::fmt::Display for ReadFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("snapshot replay read failed")
    }
}
impl std::fmt::Debug for ReadFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}
impl std::error::Error for ReadFailure {}
impl ReadFailure {
    fn take(&self) -> Option<anyhow::Error> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).take()
    }
}

impl SnapshotReplay {
    /// Recover the first typed replay error through a reader, even if the
    /// image was consumed. A subsequent close still reports a failed image.
    pub fn take_read_failure(error: &io::Error) -> Option<anyhow::Error> {
        error.get_ref()?.downcast_ref::<ReadFailure>()?.take()
    }
}

impl Replay {
    pub(super) fn close(shared: Arc<Mutex<Self>>) -> Result<()> {
        let replay = Arc::try_unwrap(shared)
            .map_err(|_| anyhow::anyhow!("snapshot readers still active"))?
            .into_inner()
            .map_err(|_| anyhow::anyhow!("snapshot replay poisoned"))?;
        if let Some(failure) = replay.failure {
            return Err(failure.take().unwrap_or_else(|| failure.into()));
        }
        Ok(())
    }

    pub(super) fn read(&mut self, position: u64, dst: &mut [u8]) -> io::Result<usize> {
        if let Some(error) = &self.failure {
            return Err(io::Error::other(error.clone()));
        }
        self.read_at(position, dst).map_err(|failure| {
            self.current = None;
            let error = ReadFailure(Arc::new(Mutex::new(Some(failure))));
            self.failure = Some(error.clone());
            io::Error::other(error)
        })
    }

    fn read_at(&mut self, position: u64, dst: &mut [u8]) -> Result<usize> {
        (self.check)()?;
        self.digests.check_owner()?;
        ensure!(position <= self.length, "invalid snapshot replay position");
        if dst.is_empty() || position == self.length {
            return Ok(0);
        }
        let index = position / self.chunk_size;
        let offset = position % self.chunk_size;
        if !matches!(self.current, Some((cached, _)) if cached == index) {
            // Release the old plaintext before asking for another allocation.
            self.current = None;
            let slot = index
                .checked_mul(DIGEST_BYTES as u64)
                .context("snapshot replay digest offset overflow")?;
            self.digests.seek(SeekFrom::Start(slot))?;
            let mut expected = Zeroizing::new([0; DIGEST_BYTES]);
            self.digests.read_exact(&mut expected[..])?;
            (self.check)()?;
            let chunk = (self.fetch)(index)?;
            // A blocking fetch may have been cancelled, even if the source
            // also returned a truncated response.
            (self.check)()?;
            let length = (self.length - (position - offset)).min(self.chunk_size);
            ensure!(
                u64::try_from(chunk.len())? == length,
                "snapshot replay chunk length differs"
            );
            ensure!(
                Sha256::digest(&chunk[..])[..] == expected[..],
                "snapshot replay chunk digest differs"
            );
            // Hashing a large chunk can also outlast its grant.
            (self.check)()?;
            self.digests.check_owner()?;
            self.current = Some((index, chunk));
        }
        let (_, chunk) = self
            .current
            .as_ref()
            .context("snapshot replay chunk absent")?;
        let rest = &chunk[usize::try_from(offset)?..];
        let count = dst.len().min(rest.len());
        dst[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn fixture() -> (tempfile::TempDir, Arc<ScratchDisk>) {
        let dir = crate::test_utils::private_tempdir().unwrap();
        let disk = ScratchDisk::isolated_fixture(
            dir.path(),
            1 << 20,
            crate::test_utils::TestDiskMemory::new(256 << 20, 4096),
        );
        (dir, disk)
    }

    fn unexpected_fetch(_: u64) -> Result<Zeroizing<Vec<u8>>> {
        panic!("unexpected fetch")
    }

    #[test]
    fn replay_rejects_invalid_extent_incomplete_and_malformed_streams() {
        let (_dir, disk) = fixture();
        assert!(SnapshotReplay::new(&disk, 1, 0).is_err());
        assert!(SnapshotReplay::new(&disk, u64::MAX, 1).is_err());
        // The table is charged before accepting any bytes.
        assert!(SnapshotReplay::new(&disk, 1 << 20, 1).is_err());
        let mut incomplete = SnapshotReplay::new(&disk, 5, 3).unwrap();
        incomplete.push(b"abc").unwrap();
        assert!(incomplete.finish(unexpected_fetch, || Ok(())).is_err());
        for (good, bad) in [
            (0, &b""[..]),
            (0, b"ab"),
            (0, b"abcd"),
            (1, b"d"),
            (1, b"def"),
            (2, b"f"),
            (2, b""),
        ] {
            let mut replay = SnapshotReplay::new(&disk, 5, 3).unwrap();
            for chunk in b"abcde".chunks(3).take(good) {
                replay.push(chunk).unwrap();
            }
            assert!(replay.push(bad).is_err());
            assert!(replay.push(b"abc").is_err());
            assert!(replay.finish(unexpected_fetch, || Ok(())).is_err());
        }
        let empty = SnapshotReplay::new(&disk, 0, 3)
            .unwrap()
            .finish(unexpected_fetch, || Ok(()))
            .unwrap();
        assert!(empty.is_empty());
        assert!(empty.read_bounded(0).unwrap().is_empty());
        assert_eq!(empty.sha256(), hex::encode(Sha256::digest([])));
        empty.close().unwrap();
        assert_eq!(disk.snapshot().live_files, 0);
        assert_eq!(disk.snapshot().charged_bytes, 0);
    }

    #[test]
    fn replay_has_independent_cursors_one_shared_cache_and_last_owner_cleanup() {
        let (_dir, disk) = fixture();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let observed = calls.clone();
        let data = b"secret1!secret2!end";
        let mut replay = SnapshotReplay::new(&disk, data.len() as u64, 8).unwrap();
        for chunk in data.chunks(8) {
            replay.push(chunk).unwrap();
        }
        let image = replay
            .finish(
                move |index| {
                    observed.lock().unwrap().push(index);
                    Ok(Zeroizing::new(
                        data.chunks(8).nth(index as usize).unwrap().to_vec(),
                    ))
                },
                || Ok(()),
            )
            .unwrap();
        assert!(image.is_replay());
        assert!(Arc::ptr_eq(image.disk(), &disk));
        assert_eq!(image.sha256(), hex::encode(Sha256::digest(data)));
        assert_eq!(image.len(), data.len() as u64);
        assert_eq!(disk.snapshot().live_files, 1);
        let mut reader = image.reader();
        let mut prefix = [0; 3];
        reader.read_exact(&mut prefix).unwrap();
        assert_eq!(&prefix, b"sec");
        let mut second = reader.clone();
        assert!(reader.seek(SeekFrom::Current(i64::MIN)).is_err());
        assert!(reader.seek(SeekFrom::Start(u64::MAX)).is_err());
        assert!(reader.seek(SeekFrom::End(1)).is_err());
        assert_eq!(reader.stream_position().unwrap(), 3);
        reader.read_exact(&mut prefix).unwrap();
        assert_eq!(&prefix, b"ret");
        second.read_exact(&mut prefix).unwrap();
        assert_eq!(&prefix, b"ret");
        assert!(!format!("{second:?}").contains("secret1!"));
        assert!(!format!("{second:?}").contains("115, 101, 99, 114, 101, 116"));
        assert_eq!(reader.seek(SeekFrom::End(-3)).unwrap(), 16);
        reader.read_exact(&mut prefix).unwrap();
        assert_eq!(&prefix, b"end");
        assert_eq!(reader.read(&mut prefix).unwrap(), 0);
        second.read_exact(&mut prefix).unwrap();
        assert_eq!(&prefix, b"1!s");
        assert_eq!(*calls.lock().unwrap(), [0, 2, 0, 1]);
        assert!(image.clone().close().is_err());
        drop((second, reader));
        assert_eq!(Arc::strong_count(&calls), 2);
        image.close().unwrap();
        assert_eq!(Arc::strong_count(&calls), 1);
        assert_eq!(disk.snapshot().charged_bytes, 0);
        let ordinary = SnapshotImage::from_bytes(&disk, data).unwrap();
        assert!(!ordinary.is_replay());
    }

    #[test]
    fn replay_rechecks_every_refetch_and_poisons_all_readers_before_copy() {
        let (_dir, disk) = fixture();
        for bad in [&b"ab"[..], b"abce", b"abcde"] {
            let mut builder = SnapshotReplay::new(&disk, 8, 4).unwrap();
            builder.push(b"abcd").unwrap();
            builder.push(b"efgh").unwrap();
            let mut next = [b"abcd".as_slice(), b"efgh", bad].into_iter();
            let image = builder
                .finish(
                    move |_| Ok(Zeroizing::new(next.next().unwrap().to_vec())),
                    || Ok(()),
                )
                .unwrap();
            assert_eq!(image.read_bounded(8).unwrap().as_slice(), b"abcdefgh");
            let mut reader = image.reader();
            let mut dst = [9; 4];
            assert!(reader.read(&mut dst).is_err());
            assert_eq!(dst, [9; 4]);
            assert_eq!(reader.stream_position().unwrap(), 0);
            assert!(image.reader().read(&mut dst).is_err());
            drop(reader);
            assert!(image.close().is_err());
        }
    }

    #[test]
    fn replay_preserves_cancellation_during_fetch_on_cache_hits_and_at_eof() {
        let (_dir, disk) = fixture();
        for revoke_at in [0, 1, 4] {
            let revoked = Arc::new(AtomicBool::new(false));
            let calls = Arc::new(AtomicUsize::new(0));
            let mut builder = SnapshotReplay::new(&disk, 4, 4).unwrap();
            builder.push(b"data").unwrap();
            let fetch_cancel = revoked.clone();
            let check_cancel = revoked.clone();
            let fetch_calls = calls.clone();
            let image = builder
                .finish(
                    move |_| {
                        fetch_calls.fetch_add(1, Ordering::SeqCst);
                        if revoke_at == 0 {
                            fetch_cancel.store(true, Ordering::SeqCst);
                        }
                        Ok(Zeroizing::new(b"data".to_vec()))
                    },
                    move || {
                        if check_cancel.load(Ordering::SeqCst) {
                            return Err(
                                io::Error::new(io::ErrorKind::Interrupted, "sensitive").into()
                            );
                        }
                        Ok(())
                    },
                )
                .unwrap();
            let mut reader = image.reader();
            let mut dst = [0; 4];
            if revoke_at > 0 {
                reader.read_exact(&mut dst[..revoke_at]).unwrap();
                revoked.store(true, Ordering::SeqCst);
            }
            let before = dst;
            assert!(reader.read(&mut dst).is_err());
            assert_eq!(dst, before);
            assert_eq!(reader.stream_position().unwrap(), revoke_at as u64);
            revoked.store(false, Ordering::SeqCst);
            assert!(image.reader().read(&mut dst).is_err());
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            assert!(!format!("{reader:?}").contains("sensitive"));
            drop(reader);
            let err = image.close().unwrap_err().downcast::<io::Error>().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        }
    }

    #[test]
    fn replay_returns_original_fetch_failure_on_close() {
        let (_dir, disk) = fixture();
        let mut builder = SnapshotReplay::new(&disk, 1, 1).unwrap();
        builder.push(b"x").unwrap();
        let image = builder
            .finish(
                |_| Err(io::Error::from(io::ErrorKind::TimedOut).into()),
                || Ok(()),
            )
            .unwrap();
        assert!(image.read_bounded(1).is_err());
        let error = image.close().unwrap_err().downcast::<io::Error>().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(disk.snapshot().live_files, 0);
    }

    #[test]
    fn replay_digest_table_spans_authenticated_blocks() {
        let (_dir, disk) = fixture();
        let len = BLOCK / DIGEST_BYTES + 1;
        let mut builder = SnapshotReplay::new(&disk, len as u64, 1).unwrap();
        for ordinal in 0..len {
            builder.push(&[(ordinal % 251) as u8]).unwrap();
        }
        assert_eq!(builder.digests.len(), (BLOCK + DIGEST_BYTES) as u64);
        let image = builder
            .finish(
                |index| Ok(Zeroizing::new(vec![(index % 251) as u8])),
                || Ok(()),
            )
            .unwrap();
        let mut reader = image.reader();
        let mut dst = [0; 1];
        for index in [len - 1, 0, len - 2, len - 1] {
            reader.seek(SeekFrom::Start(index as u64)).unwrap();
            reader.read_exact(&mut dst).unwrap();
            assert_eq!(dst[0], (index % 251) as u8);
        }
        drop(reader);
        image.close().unwrap();
    }
}
