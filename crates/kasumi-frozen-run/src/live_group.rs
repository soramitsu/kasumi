use super::{Delta, LIVE_GROUP_MAX_BATCHES, LIVE_GROUP_MAX_BYTES, LiveDb, apply, batch_charge};
use crate::{
    WalOp,
    live_wal::{WalGroup, validate_wal_batch},
};
use std::io;

// Both independent and read-your-writes groups use the same validation,
// checkpoint boundary, WAL append and durability rules.
#[derive(Default)]
pub(super) struct Batches {
    frames: WalGroup,
    charge: u64,
    before_last: u64,
}

impl Batches {
    pub(super) fn try_push(&mut self, base: u64, ops: &[WalOp<'_>]) -> io::Result<bool> {
        let size = validate_wal_batch(ops)?;
        let charge = self.charge + batch_charge(ops);
        if self.frames.len() == LIVE_GROUP_MAX_BATCHES || charge > LIVE_GROUP_MAX_BYTES {
            return Ok(false);
        }
        base.checked_add(self.frames.len() as u64 + 1)
            .ok_or_else(|| io::Error::other("WAL sequence exhausted"))?;
        self.frames.push(ops, size)?;
        self.before_last = self.charge;
        self.charge = charge;
        Ok(true)
    }

    pub(super) fn push(&mut self, base: u64, ops: &[WalOp<'_>]) -> io::Result<()> {
        if !self.try_push(base, ops)? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "live group exceeds the batch count or byte budget",
            ));
        }
        Ok(())
    }
}

impl LiveDb {
    /// Commit independent, already available batches in order. Each batch keeps
    /// its own sequence and atomic WAL frame. With per-commit durability one
    /// shared WAL synchronization covers the group before acknowledgment.
    /// Interval durability schedules the group for synchronization. After an uncertain error
    /// or interruption, reopen and inspect the recovered sequence. A complete
    /// prefix of unacknowledged batches may be present.
    ///
    /// Multi-batch calls accept up to 64 batches with at most 512 KiB in total
    /// conservative delta charges (128 per batch, 256 per operation, plus key
    /// and value bytes). A singleton accepts the ordinary commit limits.
    pub fn commit_group(&mut self, batches: &[&[WalOp<'_>]]) -> io::Result<Vec<u64>> {
        self.check()?;
        if batches.len() > LIVE_GROUP_MAX_BATCHES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "too many batches in live group",
            ));
        }
        if let [one] = batches {
            // Singletons retain the ordinary commit limits.
            let mut result = Vec::new();
            result
                .try_reserve_exact(1)
                .map_err(|_| io::ErrorKind::OutOfMemory)?;
            result.push(self.commit(one)?);
            return Ok(result);
        }
        let mut group = Batches::default();
        for batch in batches {
            group.push(self.sequence(), batch)?;
        }
        self.commit_prepared(group, |delta| {
            for batch in batches {
                apply(delta, batch);
            }
        })
    }

    pub(super) fn commit_prepared(
        &mut self,
        group: Batches,
        publish: impl FnOnce(&mut Delta),
    ) -> io::Result<Vec<u64>> {
        let Batches {
            frames,
            charge,
            before_last,
        } = group;
        if frames.len() == 0 {
            return Ok(Vec::new());
        }
        // Each push checked sequence overflow. Replay also checked that
        // the original writer and starting sequence are still current.
        let first = self.sequence();
        let mut sequences = Vec::new();
        sequences
            .try_reserve_exact(frames.len())
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        sequences.extend((1..=frames.len() as u64).map(|offset| first + offset));
        // A recovered tail may cross the checkpoint boundary on its final
        // frame only. Rotating before this group preserves that existing rule
        // for every possible torn prefix, including a full unsynced group.
        if self.checkpoint_due() || self.pending + before_last >= self.checkpoint_budget() {
            self.flush(false)?;
        }
        if self.syncer.is_none() {
            self.wal.append_group(frames)?;
        } else {
            // A write error fences the WAL, and stops interval durability.
            let appended = self.wal.append_group_unsynced(frames);
            self.stop_counting_durable_after(appended)?;
            if let Some(syncer) = &self.syncer {
                syncer.wrote(self.sequence());
            }
        }
        publish(&mut self.delta);
        self.pending += charge;
        if self.checkpoint_due() {
            self.flush(false)?;
        }
        self.check()?;
        Ok(sequences)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_blocks_keep_individual_sequences_and_share_one_file_barrier() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("db");
        let mut db = LiveDb::create(&path).unwrap();
        let before = db.stats();
        assert!(db.commit_group(&[]).unwrap().is_empty());
        let batches: &[&[WalOp<'_>]] = &[
            &[WalOp::Put(b"k", b"first")],
            &[],
            &[WalOp::Delete(b"k"), WalOp::Put(b"", b"")],
        ];
        assert_eq!(db.commit_group(batches).unwrap(), vec![1, 2, 3]);
        let after = db.stats();
        assert_eq!(after.file_syncs, before.file_syncs + 1);
        assert_eq!(after.directory_syncs, before.directory_syncs);
        assert_eq!(db.get(b"k").unwrap(), None);
        drop(db);
        let mut reopened = LiveDb::open(&path).unwrap();
        assert_eq!(reopened.sequence(), 3);
        assert_eq!(reopened.get(b"").unwrap(), Some(vec![]));
        assert_eq!(reopened.commit_group(&[&[]]).unwrap(), vec![4]);
    }

    #[test]
    fn invalid_groups_leave_a_nearly_full_tail_untouched_and_valid_group_rotates_first() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("db");
        let mut db =
            LiveDb::create_with_buffer(&path, super::super::LIVE_CHECKPOINT_BYTES).unwrap();
        let large = vec![42; db.checkpoint_budget() as usize - 900];
        db.commit(&[WalOp::Put(b"large", &large)]).unwrap();
        let before = db.stats();
        let bad = [WalOp::Delete(&[0; crate::MAX_KEY + 1])];
        let over_budget = [WalOp::Put(b"k", &large)];
        let small = [WalOp::Put(b"a", &[1; 256])];
        assert!(db.commit_group(&[&small, &bad]).is_err());
        assert!(db.commit_group(&[&small, &over_budget]).is_err());
        let too_many = [&[] as &[WalOp<'_>]; LIVE_GROUP_MAX_BATCHES + 1];
        assert!(db.commit_group(&too_many).is_err());
        assert_eq!(db.stats().wal_bytes, before.wal_bytes);
        assert_eq!(db.stats().file_syncs, before.file_syncs);
        assert_eq!(db.sequence(), 1);
        assert_eq!(
            db.commit_group(&[&small, &[], &small]).unwrap(),
            vec![2, 3, 4]
        );
        assert_eq!(db.stats().base_sequence, 1);
        drop(db);
        let mut reopened = LiveDb::open(&path).unwrap();
        assert_eq!(reopened.sequence(), 4);
        assert_eq!(reopened.get(b"large").unwrap(), Some(large));
        assert_eq!(reopened.get(b"a").unwrap(), Some(vec![1; 256]));
    }
}
