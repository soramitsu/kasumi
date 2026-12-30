//! A genesis image can reuse two authenticated classes of the verified image.
//! Its intervening metadata occupies a single private, encrypted stream.
use super::*;
use anyhow::{Result, ensure};

const MAX_RANGES: usize = 2;

// The output between successive ranges is always the next portion of metadata.
// Neither offsets in the output nor metadata positions come from the caller.
struct Slice {
    begin: u64,
    end: u64,
    source: SnapshotImage,
    offset: u64,
}

/// Sequentially write new bytes and append up to two unchanged source ranges.
/// All bytes contribute to the image digest in output order. Any failure prevents
/// further assembly, including publication of a partially hashed image.
pub struct SnapshotAssembly {
    metadata: EncryptedSpool,
    ranges: Vec<Slice>,
    digest: Sha256,
    length: u64,
    failed: bool,
}

impl std::fmt::Debug for SnapshotAssembly {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SnapshotAssembly").finish_non_exhaustive()
    }
}

impl SnapshotAssembly {
    /// The limit bounds the whole image. Only metadata consumes new scratch.
    pub fn new(disk: &Arc<ScratchDisk>, limit: u64) -> Result<Self> {
        Ok(Self {
            metadata: EncryptedSpool::new(disk, limit)?,
            ranges: Vec::with_capacity(MAX_RANGES),
            digest: Sha256::new(),
            length: 0,
            failed: false,
        })
    }

    // Keep the writer poisoned across every fallible operation and callback.
    fn begin(&mut self) -> io::Result<()> {
        if std::mem::replace(&mut self.failed, true) {
            return Err(io::Error::other("snapshot assembly previously failed"));
        }
        self.metadata.check_owner()
    }

    fn end(&self, bytes: u64) -> io::Result<u64> {
        self.length
            .checked_add(bytes)
            .filter(|end| *end <= self.metadata.limit() && end.checked_mul(8).is_some())
            .ok_or_else(|| io::ErrorKind::StorageFull.into())
    }

    /// Read each byte of a nonempty source range once, presenting each block
    /// to the framing observer before hashing it. The source remains responsible
    /// for authenticating all subsequent reads, including after a seek.
    pub fn append_range(
        &mut self,
        source: &SnapshotImage,
        start: u64,
        length: u64,
        observe: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        self.begin()?;
        ensure!(self.ranges.len() < MAX_RANGES, "too many snapshot ranges");
        ensure!(
            Arc::ptr_eq(source.disk(), self.metadata.disk()),
            "snapshot range belongs to another scratch governor"
        );
        ensure!(
            length > 0
                && start
                    .checked_add(length)
                    .is_some_and(|end| end <= source.len()),
            "snapshot range outside source"
        );
        // A history relocation can precede genesis encoding. Reuse only
        // a whole unchanged range from that intermediate and flatten it.
        // Never retain a chain of composites or splice metadata into a range.
        let (backing, offset) = match &source.backing {
            ImageBacking::Spool(_) | ImageBacking::Replay(_) => (source.clone(), start),
            ImageBacking::Composite(shared) => {
                let image = shared
                    .lock()
                    .map_err(|_| anyhow::anyhow!("snapshot assembly poisoned"))?;
                ensure!(image.failure.is_none(), "earlier assembly read failed");
                let range = image
                    .ranges
                    .iter()
                    .find(|range| range.begin == start && range.end - start == length)
                    .ok_or_else(|| {
                        anyhow::anyhow!("snapshot range does not match an authenticated class")
                    })?;
                (range.source.clone(), range.offset)
            }
            ImageBacking::Stored(_) => {
                anyhow::bail!("snapshot range requires a spool or replay source")
            }
        };
        let end = self.end(length)?;
        let mut reader = source.reader();
        reader.seek(SeekFrom::Start(start))?;
        let mut block = Zeroizing::new(vec![0; BLOCK]);
        let mut left = length;
        while left != 0 {
            let n = left.min(BLOCK as u64) as usize;
            reader.read_exact(&mut block[..n])?;
            observe(&block[..n])?;
            self.digest.update(&block[..n]);
            left -= n as u64;
        }
        self.ranges.push(Slice {
            begin: self.length,
            end,
            source: backing,
            offset,
        });
        self.length = end;
        self.failed = false;
        Ok(())
    }

    /// Seal the metadata and expose only the completed, immutable image.
    pub fn finish(mut self) -> Result<SnapshotImage> {
        self.begin()?;
        let metadata = SnapshotImage::freeze(self.metadata)?;
        let disk = metadata.disk().clone();
        let composite = Composite {
            metadata,
            ranges: self.ranges,
            length: self.length,
            failure: None,
        };
        Ok(SnapshotImage {
            disk,
            backing: ImageBacking::Composite(Arc::new(Mutex::new(composite))),
            length: self.length,
            sha256: hex::encode(self.digest.finalize()),
        })
    }
}

impl Write for SnapshotAssembly {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.begin()?;
        self.end(bytes.len() as u64)?;
        let n = self.metadata.write(bytes)?;
        if n == 0 && !bytes.is_empty() {
            return Err(io::ErrorKind::WriteZero.into());
        }
        self.digest.update(&bytes[..n]);
        self.length += n as u64;
        self.failed = false;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.begin()?;
        self.metadata.flush()?;
        self.failed = false;
        Ok(())
    }
}

pub(super) struct Composite {
    metadata: SnapshotImage,
    ranges: Vec<Slice>,
    length: u64,
    failure: Option<io::Error>,
}

impl std::fmt::Debug for Composite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Composite").finish_non_exhaustive()
    }
}

impl Composite {
    pub(super) fn close(shared: Arc<Mutex<Self>>) -> Result<()> {
        // Publication can finish before pending staging releases its copy.
        let Some(last) = Arc::into_inner(shared) else {
            return Ok(());
        };
        let composite = last
            .into_inner()
            .map_err(|_| anyhow::anyhow!("composite snapshot poisoned"))?;
        let mut result = Ok(());
        for slice in composite.ranges {
            // Two ranges may refer to the same replay. Other source owners
            // retain the typed error until their own final acknowledgement.
            if let ImageBacking::Replay(replay) = &slice.source.backing
                && Arc::strong_count(replay) == 1
            {
                result = result.and(slice.source.close());
            }
        }
        result?;
        if let Some(error) = composite.failure {
            return Err(error.into());
        }
        Ok(())
    }

    pub(super) fn read(&mut self, position: u64, dst: &mut [u8]) -> io::Result<usize> {
        if self.failure.is_some() {
            return Err(io::Error::other("composite snapshot read already failed"));
        }
        self.read_at(position, dst).map_err(|error| {
            let kind = error.kind();
            let replay = error
                .get_ref()
                .and_then(|cause| cause.downcast_ref::<replay_snapshot::ReadFailure>())
                .cloned();
            self.failure = Some(error);
            match replay {
                Some(cause) => io::Error::new(kind, cause),
                None => io::Error::new(kind, "composite snapshot read failed"),
            }
        })
    }

    fn read_at(&self, position: u64, dst: &mut [u8]) -> io::Result<usize> {
        // A metadata-only seek must still respect revocation of a replay
        // source. An empty replay read checks its grant without fetching.
        for range in &self.ranges {
            if range.source.is_replay() {
                range.source.read_at(0, &mut [])?;
            }
        }
        if position > self.length {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if position == self.length || dst.is_empty() {
            return Ok(0);
        }
        let mut skipped = 0;
        let mut end = self.length;
        for range in &self.ranges {
            if position < range.begin {
                end = range.begin;
                break;
            }
            if position < range.end {
                // The entire source extent was checked on append.
                let offset = range.offset + (position - range.begin);
                return Self::read_part(&range.source, offset, range.end - position, dst);
            }
            skipped += range.end - range.begin;
        }
        Self::read_part(&self.metadata, position - skipped, end - position, dst)
    }

    fn read_part(
        image: &SnapshotImage,
        offset: u64,
        left: u64,
        dst: &mut [u8],
    ) -> io::Result<usize> {
        let n = dst.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        match image.read_at(offset, &mut dst[..n])? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            read => Ok(read),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn fixture() -> (tempfile::TempDir, Arc<ScratchDisk>) {
        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = ScratchDisk::isolated_fixture(
            directory.path(),
            1 << 20,
            crate::test_utils::TestDiskMemory::new(256 << 20, 4096),
        );
        (directory, disk)
    }

    #[test]
    fn composite_hashes_each_range_once_and_seeks_across_all_boundaries() {
        let (_dir, disk) = fixture();
        let data: Vec<_> = (0..3 * BLOCK).map(|n| (n % 251) as u8).collect();
        let source = SnapshotImage::from_bytes(&disk, &data).unwrap();
        let first = &data[17..17 + BLOCK + 5];
        let second = &data[2 * BLOCK - 5..2 * BLOCK + 50];
        let expected = [b"head".as_slice(), first, b"middle", second, b"end"].concat();
        let mut assembly = SnapshotAssembly::new(&disk, expected.len() as u64).unwrap();
        let mut observed = Vec::new();
        let mut sizes = Vec::new();
        let mut observe = |block: &[u8]| {
            sizes.push(block.len());
            observed.extend_from_slice(block);
            Ok(())
        };
        assembly.write_all(b"head").unwrap();
        assembly
            .append_range(&source, 17, first.len() as u64, &mut observe)
            .unwrap();
        assembly.write_all(b"middle").unwrap();
        assembly.flush().unwrap();
        assembly
            .append_range(
                &source,
                (2 * BLOCK - 5) as u64,
                second.len() as u64,
                &mut observe,
            )
            .unwrap();
        assembly.write_all(b"end").unwrap();
        assert_eq!(observed, [first, second].concat());
        assert_eq!(sizes, [BLOCK, 5, 55]);
        let image = assembly.finish().unwrap();
        drop(source);
        assert!(image.is_composite());
        assert!(!image.is_stored() && !image.is_replay());
        assert_eq!(image.sha256(), hex::encode(Sha256::digest(&expected)));
        assert_eq!(image.len(), expected.len() as u64);
        let ImageBacking::Composite(inner) = &image.backing else {
            unreachable!()
        };
        assert_eq!(inner.lock().unwrap().metadata.len(), 13);
        assert_eq!(image.read_bounded(expected.len()).unwrap(), expected);
        let mut reader = image.reader();
        for at in [
            3,
            4 + first.len() - 1,
            4 + first.len() + 5,
            expected.len() - 4,
        ] {
            reader.seek(SeekFrom::Start(at as u64)).unwrap();
            let mut bytes = [0; 4];
            reader.read_exact(&mut bytes).unwrap();
            assert_eq!(bytes.as_slice(), &expected[at..at + 4]);
        }
        assert_eq!(reader.read(&mut [0]).unwrap(), 0);
        assert!(reader.seek(SeekFrom::Start(u64::MAX)).is_err());
        assert_eq!(reader.stream_position().unwrap(), image.len());
        drop(reader);
        image.close().unwrap();
        assert_eq!(disk.snapshot().charged_bytes, 0);
    }

    #[test]
    fn composite_rejects_invalid_ranges_foreign_disks_nesting_and_overflow() {
        let (_a, disk) = fixture();
        let (_b, other) = fixture();
        let source = SnapshotImage::from_bytes(&disk, b"abc").unwrap();
        let foreign = SnapshotImage::from_bytes(&other, b"abc").unwrap();
        let mut pair = SnapshotAssembly::new(&disk, 8).unwrap();
        pair.append_range(&source, 1, 2, &mut |_| Ok(())).unwrap();
        pair.append_range(&source, 0, 1, &mut |_| Ok(())).unwrap();
        let composite = pair.finish().unwrap();
        assert_eq!(composite.read_bounded(3).unwrap().as_slice(), b"bca");
        let mut rebound = SnapshotAssembly::new(&disk, 8).unwrap();
        rebound.write_all(b"abcd").unwrap();
        rebound
            .append_range(&composite, 0, 2, &mut |_| Ok(()))
            .unwrap();
        let next = rebound.finish().unwrap();
        assert_eq!(next.read_bounded(6).unwrap(), b"abcdbc");
        let ImageBacking::Composite(owner) = &next.backing else {
            unreachable!()
        };
        assert!(matches!(
            owner.lock().unwrap().ranges[0].source.backing,
            ImageBacking::Spool(_)
        ));
        for (image, start, length) in [
            (&foreign, 0, 1),
            (&composite, 0, 1),
            (&source, 1, 0),
            (&source, u64::MAX, 1),
            (&source, 1, u64::MAX),
            (&source, 2, 2),
            (&source, 0, 3),
        ] {
            let mut assembly = SnapshotAssembly::new(&disk, 3).unwrap();
            assembly.write_all(b"x").unwrap();
            assert!(
                assembly
                    .append_range(image, start, length, &mut |_| panic!(
                        "invalid range observed"
                    ))
                    .is_err()
            );
            assert!(assembly.write_all(b"x").is_err());
            assert!(assembly.flush().is_err());
            assert!(assembly.finish().is_err());
        }
        let mut third = SnapshotAssembly::new(&disk, 3).unwrap();
        for index in 0..2 {
            third
                .append_range(&source, index, 1, &mut |_| Ok(()))
                .unwrap();
        }
        assert!(third.append_range(&source, 2, 1, &mut |_| Ok(())).is_err());
        assert!(third.finish().is_err());
        let mut full = SnapshotAssembly::new(&disk, 3).unwrap();
        full.append_range(&source, 0, 3, &mut |_| Ok(())).unwrap();
        assert_eq!(
            full.write_all(b"x").unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
        assert!(full.finish().is_err());
    }

    #[test]
    fn composite_observer_error_is_typed_and_prevents_publication() {
        let (_dir, disk) = fixture();
        let data = vec![8; 2 * BLOCK + 1];
        let source = SnapshotImage::from_bytes(&disk, &data).unwrap();
        let mut assembly = SnapshotAssembly::new(&disk, source.len()).unwrap();
        let mut calls = 0;
        let error = assembly
            .append_range(&source, 0, source.len(), &mut |_| {
                calls += 1;
                if calls > 1 {
                    return Err(io::Error::from(io::ErrorKind::TimedOut).into());
                }
                Ok(())
            })
            .unwrap_err();
        assert_eq!(calls, 2);
        assert_eq!(
            error.downcast::<io::Error>().unwrap().kind(),
            io::ErrorKind::TimedOut
        );
        assert!(assembly.finish().is_err());
        assert_eq!(disk.snapshot().live_files, 1);
    }

    #[test]
    fn composite_larger_than_disk_preserves_staging_owner_and_reauthenticates() {
        let (_dir, disk) = fixture();
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let mut replay = SnapshotReplay::new(&disk, 32 * BLOCK as u64, BLOCK).unwrap();
        for n in 0..32 {
            replay.push(&vec![n; BLOCK]).unwrap();
        }
        let source = replay
            .finish(
                move |index| {
                    observed.fetch_add(1, Ordering::SeqCst);
                    Ok(Zeroizing::new(vec![index as u8; BLOCK]))
                },
                || Ok(()),
            )
            .unwrap();
        let mut assembly = SnapshotAssembly::new(&disk, source.len() + 1).unwrap();
        assembly
            .append_range(&source, 0, source.len(), &mut |_| Ok(()))
            .unwrap();
        assembly.write_all(b"!").unwrap();
        let image = assembly.finish().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 32);
        assert!(image.len() > disk.snapshot().max_bytes);
        assert_eq!(disk.snapshot().live_files, 2);
        let mut reader = image.reader();
        image.close().unwrap();
        let mut bytes = [0; 2];
        reader.seek(SeekFrom::Start(BLOCK as u64 - 1)).unwrap();
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, [0, 1]);
        assert_eq!(calls.load(Ordering::SeqCst), 34);
        reader.seek(SeekFrom::End(-2)).unwrap();
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, [31, b'!']);
        drop(reader);
        assert_eq!(disk.snapshot().live_files, 1);
        source.close().unwrap();
        assert_eq!(disk.snapshot().charged_bytes, 0);
    }

    #[test]
    fn closing_composite_leaves_shared_replay_with_its_staging_owner() {
        let (_dir, disk) = fixture();
        let changed = Arc::new(AtomicBool::new(false));
        let corrupt = changed.clone();
        let mut replay = SnapshotReplay::new(&disk, 2, 1).unwrap();
        replay.push(b"a").unwrap();
        replay.push(b"b").unwrap();
        let source = replay
            .finish(
                move |index| {
                    let byte = if corrupt.load(Ordering::SeqCst) {
                        b'x'
                    } else {
                        b"ab"[index as usize]
                    };
                    Ok(Zeroizing::new(vec![byte]))
                },
                || Ok(()),
            )
            .unwrap();
        let mut first = SnapshotAssembly::new(&disk, 3).unwrap();
        first.write_all(b"*").unwrap();
        first.append_range(&source, 0, 2, &mut |_| Ok(())).unwrap();
        first.finish().unwrap().close().unwrap();
        assert_eq!(disk.snapshot().live_files, 1);
        let mut next = SnapshotAssembly::new(&disk, 2).unwrap();
        next.append_range(&source, 0, 2, &mut |_| Ok(())).unwrap();
        let image = next.finish().unwrap();
        changed.store(true, Ordering::SeqCst);
        let mut dst = [9; 2];
        assert!(image.reader().read(&mut dst).is_err());
        assert_eq!(dst, [9; 2]);
        assert!(image.close().is_err());
        assert!(
            source
                .close()
                .unwrap_err()
                .to_string()
                .contains("digest differs")
        );
        assert_eq!(disk.snapshot().live_files, 0);
    }

    #[test]
    fn composite_reader_can_recover_original_failure_after_consuming_image() {
        let (_dir, disk) = fixture();
        let mut replay = SnapshotReplay::new(&disk, 2, 1).unwrap();
        replay.push(b"a").unwrap();
        replay.push(b"b").unwrap();
        let mut calls = 0;
        let source = replay
            .finish(
                move |index| {
                    calls += 1;
                    if calls > 2 {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "sensitive").into());
                    }
                    Ok(Zeroizing::new(vec![b"ab"[index as usize]]))
                },
                || Ok(()),
            )
            .unwrap();
        let mut assembly = SnapshotAssembly::new(&disk, 2).unwrap();
        assembly
            .append_range(&source, 0, 2, &mut |_| Ok(()))
            .unwrap();
        drop(source);
        let image = assembly.finish().unwrap();
        let error = image.reader().read(&mut [0; 1]).unwrap_err();
        drop(image);
        assert!(!format!("{error:?}").contains("sensitive"));
        let original = SnapshotReplay::take_read_failure(&error).unwrap();
        assert_eq!(
            original.downcast::<io::Error>().unwrap().kind(),
            io::ErrorKind::TimedOut
        );
        assert!(SnapshotReplay::take_read_failure(&error).is_none());
        assert_eq!(disk.snapshot().live_files, 0);
    }

    #[test]
    fn composite_cannot_bypass_revocation_by_seeking_to_metadata() {
        let (_dir, disk) = fixture();
        let revoked = Arc::new(AtomicBool::new(false));
        let checked = revoked.clone();
        let mut replay = SnapshotReplay::new(&disk, 4, 4).unwrap();
        replay.push(b"data").unwrap();
        let source = replay
            .finish(
                |_| Ok(Zeroizing::new(b"data".to_vec())),
                move || {
                    if checked.load(Ordering::SeqCst) {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "confidential-replay-value",
                        )
                        .into());
                    }
                    Ok(())
                },
            )
            .unwrap();
        let mut assembly = SnapshotAssembly::new(&disk, 8).unwrap();
        assembly
            .append_range(&source, 0, 2, &mut |_| Ok(()))
            .unwrap();
        assembly.write_all(b"meta").unwrap();
        assembly
            .append_range(&source, 2, 2, &mut |_| Ok(()))
            .unwrap();
        drop(source);
        let image = assembly.finish().unwrap();
        let mut reader = image.reader();
        revoked.store(true, Ordering::SeqCst);
        reader.seek(SeekFrom::Start(2)).unwrap();
        let mut bytes = [9; 4];
        assert!(reader.read(&mut bytes).is_err());
        assert_eq!(bytes, [9; 4]);
        revoked.store(false, Ordering::SeqCst);
        assert!(reader.clone().read(&mut bytes).is_err());
        assert!(!format!("{reader:?}").contains("confidential-replay-value"));
        drop(reader);
        let error = image.close().unwrap_err().downcast::<io::Error>().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(disk.snapshot().live_files, 0);
    }
}
