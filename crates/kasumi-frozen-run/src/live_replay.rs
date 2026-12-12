//! Prepare dependent batches against a private view, then submit their
//! original frames through the existing durable group-commit path.
use super::{Delta, LiveDb, MAX_LEVELS, WalOp, apply, group::Batches, live_levels};
use arrayvec::ArrayVec;
use std::{io, ops::Bound, sync::Arc};

/// A bounded, unpublished group of ordered batches for one writer.
/// Each stage is visible only through this view. Dropping the group
/// discards its contents. A competing commit invalidates the view.
#[must_use]
pub struct ReplayGroup {
    instance: Arc<()>,
    base: u64,
    // Retain every operation for the WAL, including writes superseded
    // within the group. Only the newest change per key serves reads.
    batches: Batches,
    changes: Delta,
}

impl LiveDb {
    /// Begin a group whose later batches can read earlier staged writes.
    /// Only available with per-commit durability. The writer remains usable
    /// and sees its original data until the group commits.
    pub fn begin_replay(&self) -> io::Result<ReplayGroup> {
        self.check()?;
        if self.syncer.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "replay requires per-commit durability",
            ));
        }
        Ok(ReplayGroup {
            instance: self.instance.clone(),
            base: self.sequence(),
            batches: Batches::default(),
            changes: Delta::new(),
        })
    }
}

impl ReplayGroup {
    fn check(&self, writer: &LiveDb) -> io::Result<()> {
        writer.check()?;
        if !Arc::ptr_eq(&self.instance, &writer.instance) || writer.sequence() != self.base {
            return Err(io::Error::other("stale replay group or different writer"));
        }
        Ok(())
    }

    /// Stage one block without writing or acknowledging it. All blocks,
    /// including a singleton, share the 512 KiB conservative charge limit.
    /// A rejected batch leaves the preceding stages unchanged.
    pub fn stage(&mut self, writer: &LiveDb, ops: &[WalOp<'_>]) -> io::Result<()> {
        self.check(writer)?;
        self.batches.push(self.base, ops)?;
        apply(&mut self.changes, ops);
        Ok(())
    }

    /// Like stage, but return false without changing the group if this
    /// valid batch would exceed its block count or byte budget.
    pub fn try_stage(&mut self, writer: &LiveDb, ops: &[WalOp<'_>]) -> io::Result<bool> {
        self.check(writer)?;
        if !self.batches.try_push(self.base, ops)? {
            return Ok(false);
        }
        apply(&mut self.changes, ops);
        Ok(true)
    }

    /// Read the newest staged value or fall through to the writer.
    pub fn get_ref<'a>(
        &'a self,
        writer: &'a mut LiveDb,
        key: &[u8],
    ) -> io::Result<Option<&'a [u8]>> {
        self.check(writer)?;
        match self.changes.get(key) {
            Some(change) => Ok(change.as_deref()),
            None => writer.get_ref(key),
        }
    }

    /// Visit rows in this group's view. Bounds describe ascending key
    /// space even when the traversal runs in reverse.
    pub fn visit(
        &self,
        writer: &mut LiveDb,
        lo: Bound<&[u8]>,
        hi: Bound<&[u8]>,
        limit: usize,
        reverse: bool,
        emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<usize> {
        self.check(writer)?;
        if let Some(cache) = &mut writer.cache {
            cache.release();
        }
        let mut levels: ArrayVec<_, MAX_LEVELS> = writer.levels.iter_mut().collect();
        live_levels::visit_overlay(
            &mut levels,
            &writer.delta,
            &self.changes,
            lo,
            hi,
            limit,
            reverse,
            emit,
        )
    }

    /// Commit the staged blocks in order and return their durable sequences.
    /// A crash or uncertain write can leave a complete prefix of the group.
    /// Reopen and check the recovered sequence before resuming.
    pub fn commit(self, writer: &mut LiveDb) -> io::Result<Vec<u64>> {
        self.check(writer)?;
        writer.commit_prepared(self.batches, |delta| {
            // The overlay already owns the last change for every key.
            // Inserting just those keys avoids walking the whole writer delta.
            if delta.is_empty() {
                *delta = self.changes;
            } else {
                delta.extend(self.changes);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LIVE_CHECKPOINT_BYTES;

    #[test]
    fn eight_dependent_blocks_share_one_sync_and_keep_each_frame() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = LiveDb::create(dir.path()).unwrap();
        db.commit(&[WalOp::Put(b"counter", &[0])]).unwrap();
        let before = db.stats();
        let mut group = db.begin_replay().unwrap();
        for n in 1..=8 {
            let prior = group.get_ref(&mut db, b"counter").unwrap().unwrap()[0];
            assert_eq!(prior + 1, n);
            group
                .stage(&db, &[WalOp::Put(b"counter", &[prior + 1])])
                .unwrap();
            assert_eq!(db.get_ref(b"counter").unwrap(), Some([0].as_slice()));
        }
        assert_eq!(before.wal_bytes, db.stats().wal_bytes);
        assert_eq!(before.sequence, db.sequence());
        assert_eq!(before.file_syncs, db.stats().file_syncs);
        assert_eq!(group.commit(&mut db).unwrap(), (2..=9).collect::<Vec<_>>());
        assert_eq!(db.stats().file_syncs, before.file_syncs + 1);
        assert_eq!(db.stats().directory_syncs, before.directory_syncs);
        assert_eq!(db.durable_sequence(), 9);
        drop(db);
        let mut db = LiveDb::open(dir.path()).unwrap();
        assert_eq!(db.sequence(), 9);
        assert_eq!(db.get(b"counter").unwrap(), Some(vec![8]));
    }

    #[test]
    fn a_view_cannot_follow_a_different_writer_reopen_or_competing_commit() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = LiveDb::create(dir.path()).unwrap();
        let mut old = db.begin_replay().unwrap();
        old.stage(&db, &[WalOp::Put(b"k", b"stale")]).unwrap();
        let other = tempfile::tempdir().unwrap();
        let mut unrelated = LiveDb::create(other.path()).unwrap();
        assert!(old.get_ref(&mut unrelated, b"k").is_err());
        assert!(old.stage(&unrelated, &[]).is_err());
        let mut sibling = db.begin_replay().unwrap();
        sibling.stage(&db, &[WalOp::Delete(b"k")]).unwrap();
        db.commit(&[WalOp::Put(b"k", b"current")]).unwrap();
        assert!(sibling.commit(&mut db).is_err());
        let mut prepared = db.begin_replay().unwrap();
        prepared.stage(&db, &[WalOp::Delete(b"k")]).unwrap();
        drop(db);
        let mut db = LiveDb::open(dir.path()).unwrap();
        assert!(prepared.commit(&mut db).is_err());
        assert_eq!(db.get(b"k").unwrap(), Some(b"current".to_vec()));
        assert_eq!(db.sequence(), 1);
    }

    #[test]
    fn staging_across_a_checkpoint_matches_serial_frames_and_recovered_charges() {
        use crate::{live::batch_charge, live_wal::Wal};
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let mut db = LiveDb::create(dir.path()).unwrap();
        db.commit(&[WalOp::Put(b"k", b"old")]).unwrap();
        let mut group = db.begin_replay().unwrap();
        // Promote the compression table, shift an overlapping uncompressed
        // frame forward, then mix empty frames, tombstones and overwrites.
        let large = vec![7; 65536];
        let noise: Vec<_> = (0..3000u64)
            .flat_map(|n| n.wrapping_mul(0x9e3779b97f4a7c15).to_le_bytes())
            .collect();
        let batches: &[&[WalOp<'_>]] = &[
            &[WalOp::Put(b"k", &large)],
            &[WalOp::Put(b"raw", &noise)],
            &[],
            &[WalOp::Delete(b"k"), WalOp::Put(b"k", &[0; 2048])],
            &[WalOp::Delete(b"k"), WalOp::Put(b"", b"")],
        ];
        for (i, batch) in batches.iter().enumerate() {
            assert!(group.try_stage(&db, batch).unwrap());
            if i == 0 {
                db.checkpoint().unwrap();
                assert_eq!(
                    group.get_ref(&mut db, b"k").unwrap(),
                    Some(large.as_slice())
                );
            }
        }
        let expected = tempfile::NamedTempFile::new().unwrap();
        let mut serial = Wal::initialize(expected.reopen().unwrap(), 1, db.head.binding()).unwrap();
        let mut charge = 0;
        for batch in batches {
            serial.append(batch).unwrap();
            charge += batch_charge(batch);
        }
        assert_eq!(group.commit(&mut db).unwrap(), vec![2, 3, 4, 5, 6]);
        assert_eq!(db.stats().pending_bytes, charge);
        assert_eq!(db.get(b"k").unwrap(), None);
        assert_eq!(db.get(b"").unwrap(), Some(vec![]));
        assert_eq!(
            fs::read(dir.path().join(db.head.wal_name())).unwrap(),
            fs::read(expected.path()).unwrap()
        );
        drop(db);
        let mut reopened = LiveDb::open(dir.path()).unwrap();
        assert_eq!(reopened.stats().pending_bytes, charge);
        assert_eq!(reopened.get(b"raw").unwrap(), Some(noise));
        assert_eq!(reopened.get(b"k").unwrap(), None);
    }

    #[test]
    fn rejected_stages_keep_the_last_admitted_checkpoint_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = LiveDb::create_with_buffer(dir.path(), LIVE_CHECKPOINT_BYTES).unwrap();
        let large = vec![1; LIVE_CHECKPOINT_BYTES as usize - 800];
        db.commit(&[WalOp::Put(b"key", &large)]).unwrap();
        let mut group = db.begin_replay().unwrap();
        assert!(
            group
                .try_stage(&db, &[WalOp::Put(b"k", &[1; 128])])
                .unwrap()
        );
        assert!(!group.try_stage(&db, &[WalOp::Put(b"k", &large)]).unwrap());
        assert!(
            group
                .try_stage(&db, &[WalOp::Delete(&[0; crate::MAX_KEY + 1])])
                .is_err()
        );
        assert_eq!(
            group.get_ref(&mut db, b"k").unwrap(),
            Some([1; 128].as_slice())
        );
        assert!(group.try_stage(&db, &[WalOp::Delete(b"k")]).unwrap());
        assert_eq!(group.commit(&mut db).unwrap(), vec![2, 3]);
        assert_eq!(db.stats().base_sequence, 1);
        drop(db);
        let mut db = LiveDb::open(dir.path()).unwrap();
        assert_eq!(db.sequence(), 3);
        assert_eq!(db.get(b"k").unwrap(), None);
        assert_eq!(db.get(b"key").unwrap(), Some(large));
    }

    #[test]
    fn failed_rotation_fences_other_views_and_does_not_append_staged_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = LiveDb::create_with_buffer(dir.path(), LIVE_CHECKPOINT_BYTES).unwrap();
        let large = vec![42; LIVE_CHECKPOINT_BYTES as usize - 800];
        db.commit(&[WalOp::Put(b"k", &large)]).unwrap();
        let mut group = db.begin_replay().unwrap();
        let mut other = db.begin_replay().unwrap();
        other.stage(&db, &[WalOp::Put(b"x", b"pending")]).unwrap();
        group.stage(&db, &[WalOp::Put(b"k", &[1; 128])]).unwrap();
        group.stage(&db, &[WalOp::Delete(b"k")]).unwrap();
        crate::live_files::FAIL_AFTER_RENAME.set(true);
        assert!(group.commit(&mut db).is_err());
        assert!(other.get_ref(&mut db, b"x").is_err());
        assert!(other.commit(&mut db).is_err());
        drop(db);
        let mut db = LiveDb::open(dir.path()).unwrap();
        assert_eq!(db.sequence(), 1);
        assert_eq!(db.get(b"k").unwrap(), Some(large));
        assert_eq!(db.get(b"x").unwrap(), None);
    }
}
