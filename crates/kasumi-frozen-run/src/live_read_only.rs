//! A reader for a stopped live database, or for a copy of a running one. It
//! opens every file read-only and never creates, changes, truncates, syncs or
//! removes anything in the directory or its parent.
use super::{
    Delta, Files, Head, Level, MAX_LEVELS, admit_frame, batch_charge, live_levels, open_levels,
    replay_delta,
};
use crate::live_levels::ReadCache;
use crate::live_wal::Wal;
use arrayvec::ArrayVec;
use std::{
    io::{self, ErrorKind},
    ops::Bound,
    path::Path,
};

/// How a read-only open treats the write-ahead log. The default replays every
/// frame and refuses a log that ends inside a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadOnlyOptions {
    /// Expose the database as it was after this commit sequence, by replaying
    /// the log no further. It must lie within [`SequenceBounds`]: commits at
    /// or below the checkpoint are already merged into the immutable levels
    /// and cannot be separated, and nothing past the last complete frame
    /// exists. Later frames are still read and authenticated, so the open
    /// fails for any log that a full open would refuse.
    pub through_sequence: Option<u64>,
    /// Accept a log whose last frame is incomplete, as a copy taken while the
    /// writer was appending can be, and expose the complete frames before it:
    /// the state a writer's recovery would keep. The partial frame stays on
    /// disk. A log that is damaged rather than cut short still fails.
    pub allow_incomplete_tail: bool,
    /// Give point reads a cache of up to this many heap bytes: each level's
    /// piece table, the block directories of pieces in use, and every block
    /// read, authenticated and checked once, kept as its rows in separately
    /// LZ4-compressed chunks of about 2 KiB. A point read whose block is
    /// cached reads no file, does not authenticate the block again and
    /// decompresses one chunk into a reused buffer; a filtered bulk level
    /// still hashes the lookup key. A second-chance clock evicts blocks
    /// first, then directories with their blocks. A budget too small for the piece
    /// tables, or below 64 KiB, keeps nothing. Zero, the default, keeps the
    /// small bounded cache a writer uses, which re-reads and re-authenticates
    /// a block for most random point reads of a large database. Scans always
    /// use that bounded cache.
    pub cache_bytes: usize,
}

/// The commit sequences one database directory can be read as of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SequenceBounds {
    /// The sequence the manifest's immutable levels hold: the lowest that can
    /// be read.
    pub checkpoint: u64,
    /// The last complete frame of the log: the highest that can be read. It
    /// equals `checkpoint` when the log holds no complete frame.
    pub last: u64,
}

/// An immutable view of a stopped live database or of a copy of one.
///
/// Opening takes a shared advisory `flock` on the database directory's own
/// read-only descriptor. A writer holds that lock exclusively for its whole
/// lifetime, so the open is refused while a writer has the directory, and a
/// writer is refused while any reader has it. Readers do not exclude each
/// other. The lock is released when the handle is dropped.
///
/// The open uses only read-only descriptors. It never creates a file or a
/// lock file, and never initializes, truncates, reclaims or syncs anything,
/// so it needs no write permission anywhere. It needs search permission on
/// every directory above the database (read permission on the parent is not
/// required), read and search permission on the database directory, and read
/// permission on the manifest, the level files it selects and its log. Each
/// of those files must be a regular file with a single link. Reading may
/// still update access times, as the mount's `atime` policy decides.
pub struct ReadOnlyLiveDb {
    levels: Vec<Level>,
    delta: Delta,
    cache: Option<ReadCache>,
    sequence: u64,
    bounds: SequenceBounds,
    // Release the shared directory lock after every file is closed.
    _files: Files,
}

fn out_of_range(reason: String) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, reason)
}

impl ReadOnlyLiveDb {
    /// Authenticate the manifest, level indexes and complete WAL, and refuse
    /// a log that ends inside a frame. Level pieces are authenticated as they
    /// are read.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::open_with(path, ReadOnlyOptions::default())
    }

    /// Open as `options` describe. Every complete frame of the log is
    /// authenticated whichever sequence is exposed; of a tolerated
    /// incomplete final frame, only what can be checked is (an incomplete
    /// compressed payload is not inspected).
    pub fn open_with(path: impl AsRef<Path>, options: ReadOnlyOptions) -> io::Result<Self> {
        let files = Files::lock_shared(path.as_ref())?;
        let head = Head::read(&files)?;
        let levels = open_levels(&files, &head)?;
        let cache =
            (options.cache_bytes != 0).then(|| ReadCache::new(options.cache_bytes, levels.len()));
        let through = options.through_sequence.unwrap_or(u64::MAX);
        let mut delta = Delta::new();
        let mut pending = 0;
        let last = Wal::read_sealed(
            &files.read(&head.wal_name())?,
            head.seq,
            head.binding(),
            options.allow_incomplete_tail,
            |sequence, ops| {
                if sequence <= through {
                    return replay_delta(&head, &mut delta, &mut pending, ops);
                }
                // Recovery would admit this frame against the same tail.
                admit_frame(&head, pending)?;
                pending += batch_charge(ops);
                Ok(())
            },
        )?;
        let bounds = SequenceBounds {
            checkpoint: head.seq,
            last,
        };
        if let Some(through) = options.through_sequence
            && !(bounds.checkpoint..=bounds.last).contains(&through)
        {
            let side = if through < bounds.checkpoint {
                "below the checkpoint sequence"
            } else {
                "beyond the last complete WAL sequence"
            };
            return Err(out_of_range(format!(
                "through_sequence {through} is {side}; this database can be read as of {} through {}",
                bounds.checkpoint, bounds.last
            )));
        }
        Ok(Self {
            levels,
            delta,
            cache,
            sequence: through.min(last),
            bounds,
            _files: files,
        })
    }

    /// The sequence this view holds: `through_sequence` when one was given,
    /// otherwise the last complete sequence.
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// The sequences this directory can be opened as of.
    pub fn sequence_bounds(&self) -> SequenceBounds {
        self.bounds
    }

    /// Read the value of a binary key at this view's sequence.
    pub fn get(&mut self, key: &[u8]) -> io::Result<Option<Vec<u8>>> {
        Ok(self.get_ref(key)?.map(<[u8]>::to_vec))
    }

    /// Borrow a value from the replayed log or its verified level until the
    /// next operation.
    pub fn get_ref(&mut self, key: &[u8]) -> io::Result<Option<&[u8]>> {
        if key.len() > crate::MAX_KEY {
            return Ok(None);
        }
        if let Some(cache) = &mut self.cache
            && let Some(found) = cache.get(&self.levels, &self.delta, key)?
        {
            return Ok(found);
        }
        live_levels::get(&mut self.levels, &self.delta, key)
    }

    /// Heap bytes the point-read cache holds, as it charges them against
    /// `cache_bytes`; zero without one.
    pub fn cache_bytes(&self) -> usize {
        self.cache.as_ref().map_or(0, ReadCache::charged)
    }

    /// Export all current rows and verify every physical key in a filtered
    /// level, including rows hidden by newer writes. Discard output on error.
    pub fn visit_verified(
        &mut self,
        emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        if let Some(cache) = &mut self.cache {
            cache.release();
        }
        let mut levels: ArrayVec<_, MAX_LEVELS> = self.levels.iter_mut().collect();
        live_levels::visit_verified(&mut levels, &self.delta, emit)
    }

    /// Visit current rows in ascending order between the given bounds.
    pub fn visit_forward(
        &mut self,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        limit: usize,
        emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<usize> {
        self.visit(lower, upper, limit, false, emit)
    }

    /// Visit current rows in descending order, using the same ascending bounds.
    pub fn visit_reverse(
        &mut self,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        limit: usize,
        emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<usize> {
        self.visit(lower, upper, limit, true, emit)
    }

    fn visit(
        &mut self,
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        limit: usize,
        reverse: bool,
        emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
    ) -> io::Result<usize> {
        if let Some(cache) = &mut self.cache {
            cache.release();
        }
        let mut levels: ArrayVec<_, MAX_LEVELS> = self.levels.iter_mut().collect();
        live_levels::visit(&mut levels, &self.delta, lower, upper, limit, reverse, emit)
    }
}

#[cfg(test)]
#[path = "live_read_only_tests.rs"]
mod tests;
