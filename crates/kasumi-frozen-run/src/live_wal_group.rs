use super::{
    DIGEST, HEADER, SerialWriter, Wal, WalOp, compress_frame, push_raw_frame, seal_frame,
    sync_durable,
};
use crate::{LIVE_GROUP_MAX_BATCHES, LIVE_GROUP_MAX_BYTES};
use arrayvec::ArrayVec;
use std::{
    fs::File,
    io::{self, Write},
};

/// Payloads in original operation order, with space for headers and digests.
/// The conservative live charge bounds their total size, including empty frames.
#[derive(Default)]
pub(crate) struct WalGroup {
    bytes: Vec<u8>,
    // End offset and operation count of each frame.
    frames: ArrayVec<(usize, usize), LIVE_GROUP_MAX_BATCHES>,
}

impl WalGroup {
    pub(crate) fn len(&self) -> usize {
        self.frames.len()
    }

    // The caller validates the operations and admits the charge before staging.
    pub(crate) fn push(&mut self, ops: &[WalOp<'_>], size: usize) -> io::Result<()> {
        let end = self.bytes.len() + HEADER + size + DIGEST;
        debug_assert!(end <= LIVE_GROUP_MAX_BYTES as usize);
        if end > self.bytes.capacity() {
            let capacity = end
                .max(self.bytes.capacity() * 2)
                .min(LIVE_GROUP_MAX_BYTES as usize);
            let additional = capacity - self.bytes.len();
            super::reserve(&mut self.bytes, additional)?;
        }
        push_raw_frame(&mut self.bytes, ops);
        debug_assert_eq!(self.bytes.len(), end);
        self.frames.push((end, ops.len()));
        Ok(())
    }
}

impl Wal {
    pub(crate) fn append_group(&mut self, group: WalGroup) -> io::Result<()> {
        if group.len() == 1 {
            return self.append_group_with(group, SerialWriter::write);
        }
        self.append_group_with(group, |_, file, _, bytes| {
            file.write_all(bytes)?;
            sync_durable(file)?;
            Ok(1)
        })
    }

    /// Append without synchronizing. The caller makes the frames durable later.
    pub(crate) fn append_group_unsynced(&mut self, group: WalGroup) -> io::Result<()> {
        self.append_group_with(group, |_, file, _, bytes| {
            file.write_all(bytes)?;
            super::injected_write_failure()?;
            Ok(0)
        })
    }

    fn append_group_with(
        &mut self,
        group: WalGroup,
        write: impl FnOnce(&mut SerialWriter, &mut File, u64, &[u8]) -> io::Result<u64>,
    ) -> io::Result<()> {
        if self.fenced {
            return Err(io::Error::other("WAL writer requires recovery"));
        }
        debug_assert_ne!(group.len(), 0);
        let last = self
            .sequence
            .checked_add(group.len() as u64)
            .ok_or_else(|| io::Error::other("WAL sequence exhausted"))?;
        let WalGroup { mut bytes, frames } = group;
        let mut previous = self.previous;
        let mut start = 0;
        let mut written = 0;
        for (index, (end, count)) in frames.into_iter().enumerate() {
            let sequence = self.sequence + index as u64 + 1;
            // Compact toward the front. Compression only shortens a frame,
            // so the next raw payload can never be overwritten.
            let size = end - start - HEADER - DIGEST;
            let len = if let Some(packed) = compress_frame(
                &bytes[start..end],
                &mut self.encoder.packed,
                &mut self.encoder.table,
            )? {
                bytes[written..written + packed.len()].copy_from_slice(packed);
                packed.len()
            } else {
                if start != written {
                    bytes.copy_within(start..end, written);
                }
                end - start
            };
            previous = seal_frame(
                &mut bytes[written..written + len],
                count,
                size,
                sequence,
                &previous,
            );
            written += len;
            start = end;
        }
        let end = self
            .end
            .checked_add(written as u64)
            .ok_or_else(|| io::Error::other("WAL file size exhausted"))?;
        self.fenced = true;
        let syncs = write(
            &mut self.serial,
            &mut self.file,
            self.end,
            &bytes[..written],
        )?;
        self.syncs = self.syncs.saturating_add(syncs);
        self.previous = previous;
        self.end = end;
        self.sequence = last;
        self.fenced = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{WAL_HEADER, read_frames, validate_wal_batch};
    use super::*;
    use std::fs;

    #[test]
    fn group_wire_equals_serial_and_every_torn_prefix_recovers_complete_blocks() {
        let root = [13; 32];
        let source = tempfile::NamedTempFile::new().unwrap();
        let mut wal = Wal::initialize(source.reopen().unwrap(), 0, root).unwrap();
        let a = [WalOp::Put(b"a", b"first")];
        let b = [WalOp::Delete(b"a"), WalOp::Put(b"b", &[42; 256])];
        let batches: &[&[WalOp<'_>]] = &[&a, &[], &b];
        let mut group = WalGroup::default();
        for batch in batches {
            group
                .push(batch, validate_wal_batch(batch).unwrap())
                .unwrap();
        }
        let mut ends = vec![WAL_HEADER as u64];
        for batch in batches {
            wal.append(batch).unwrap();
            ends.push(wal.len());
        }
        let expected = fs::read(source.path()).unwrap();
        let grouped = tempfile::NamedTempFile::new().unwrap();
        let mut wal = Wal::initialize(grouped.reopen().unwrap(), 0, root).unwrap();
        let result = wal.append_group_with(group, |_, file, _, bytes| {
            file.write_all(bytes)?;
            Err(io::Error::other("injected group sync failure"))
        });
        assert!(result.is_err() && wal.is_fenced());
        assert_eq!((wal.sequence(), wal.syncs()), (0, 1));
        assert!(wal.append(&a).is_err());
        assert_eq!(fs::read(grouped.path()).unwrap(), expected);
        let tmp = tempfile::NamedTempFile::new().unwrap();
        for cut in WAL_HEADER..=expected.len() {
            fs::write(tmp.path(), &expected[..cut]).unwrap();
            let (seq, end, _, _) = read_frames(tmp.as_file(), 0, root, false, |seq, ops| {
                assert_eq!(ops, batches[(seq - 1) as usize]);
                Ok(())
            })
            .unwrap();
            let count = ends.partition_point(|end| *end <= cut as u64) - 1;
            assert_eq!((seq, end), (count as u64, ends[count]), "cut {cut}");
        }
    }
}
