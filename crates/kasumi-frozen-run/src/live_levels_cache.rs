//! A cache for point reads. Nothing in an immutable level changes, so
//! authenticated state can be kept for as long as memory allows:
//!
//! - each level's piece table, sized and populated from its authenticated index;
//! - each piece's authenticated block directories, once they are needed;
//! - each block read, authenticated and checked once, as its rows in
//!   independently compressed chunks of about 2 KiB, so that a lookup
//!   decompresses one chunk rather than the whole 32 KiB block. A cached
//!   block uses two exact allocations, released when it leaves.
//!
//! Resident entries and slot tables share one budget. Bounded working
//! buffers are reused between calls. A second-chance clock evicts blocks,
//! then directories. A cached block skips file I/O and block authentication.
//! A writer can keep entries for immutable levels untouched by a flush.
use super::{
    Level, PointProbe,
    index::{self, HEIGHT, Leaf, Link, Node},
};
use crate::{
    BLOCK_TARGET, invalid,
    read::{ChunkWriter, Chunked, Decoded, RunIndex},
};
use std::{io, ops::Range};

/// A block or directory larger than this share of the budget is not kept.
const LARGEST_SHARE: usize = 4;
/// Maximum canonical block size decoded in the optional cache. Larger
/// rows borrow directly from the ordinary level reader.
const WORKING_BYTES: usize = 2 * BLOCK_TARGET;
/// A budget below this keeps nothing: reads use the levels' bounded caches.
const MIN_BUDGET: usize = 64 << 10;
/// Marks a block not cached in a run's slot table.
const NONE: u32 = u32::MAX;

/// Which run of a piece a block belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    Rows = 0,
    Deletes = 1,
}

/// One run's authenticated directory and where each of its cached blocks is.
struct Directory {
    index: RunIndex,
    slots: Box<[u32]>,
}

impl Directory {
    fn heap_bytes(&self) -> usize {
        size_of::<Self>() + self.index.heap_bytes() + self.slots.len() * size_of::<u32>()
    }
}

/// One piece of a level: its authenticated bounds and run links, and its
/// block directories once they have been read.
struct Piece {
    first: Box<[u8]>,
    last: Box<[u8]>,
    rows: Link,
    deleted: Option<Link>,
    directories: [Option<Box<Directory>>; 2],
    /// A directory found too large for the budget, not read again.
    refused: [bool; 2],
    referenced: bool,
}

/// A cached block, authenticated and checked when it was read, and the run
/// whose slot table names it.
struct Slot {
    /// A flush only replaces a prefix of the newest-first level list.
    /// Counting from the other end keeps every surviving slot valid.
    from_oldest: usize,
    at: usize,
    run: Run,
    id: usize,
    rows: Chunked,
    referenced: bool,
}

/// Where the value a read found is held.
enum Value {
    /// In the decode buffer, at a row's byte offset.
    Decoded(u16),
    /// In the chunk buffer, decompressed from a cached block.
    Chunk(Range<usize>),
}

/// What one run of a piece holds for a key.
enum Found {
    Row(Value),
    Absent,
    /// Use the ordinary reader for a refused directory or oversized block.
    TooSmall,
}

/// The default cache has a zero budget and allocates nothing.
#[derive(Default)]
pub(crate) struct ReadCache {
    /// Run the old publication path in the paired writer benchmark.
    #[cfg(test)]
    pub(crate) reset_on_publish: bool,
    budget: usize,
    /// False once the piece tables alone would take more than half the
    /// budget: reads then use the levels' bounded caches instead.
    usable: bool,
    tables: usize,
    directories: usize,
    blocks: usize,
    levels: Vec<Option<Vec<Piece>>>,
    /// Cached blocks; `free` has room for every slot, so that eviction never
    /// allocates.
    slots: Vec<Option<Slot>>,
    free: Vec<u32>,
    hand: usize,
    index_hand: (usize, usize),
    /// Stored block bytes, compression output, or a decompressed hot chunk.
    scratch: Vec<u8>,
    /// Reused for prefix-coded blocks before they are expanded.
    temp: Vec<u8>,
    /// Reused for decoding blocks.
    decoded: Decoded,
    writer: Option<ChunkWriter>,
}

impl ReadCache {
    pub(crate) fn new(budget: usize, levels: usize) -> Self {
<<<<<<< HEAD
        let mut cache = Self {
            #[cfg(test)]
            reset_on_publish: false,
            budget,
            usable: false,
            tables: 0,
            directories: 0,
            blocks: 0,
            levels: Vec::new(),
            slots: Vec::new(),
            free: Vec::new(),
            hand: 0,
            index_hand: (0, 0),
            scratch: Vec::new(),
            temp: Vec::new(),
            decoded: Decoded::empty(),
            writer: None,
=======
        let usable = budget >= MIN_BUDGET && levels <= budget / 2 / size_of::<Option<Vec<Piece>>>();
        let levels: Vec<_> = if usable {
            (0..levels).map(|_| None).collect()
        } else {
            Vec::new()
>>>>>>> origin/master
        };
        Self {
            budget,
            usable,
            tables: levels.capacity() * size_of::<Option<Vec<Piece>>>(),
            levels,
            ..Self::default()
        }
    }

    /// Drop the old allocations before charging the new level table.
    pub(crate) fn reset(&mut self, levels: usize) {
        let budget = std::mem::take(self).budget;
        *self = Self::new(budget, levels);
    }

    /// Mirror the writer's replacement of the newest `take` levels by one
    /// cold level. Only the retired directories need to be walked.
    pub(crate) fn replace_prefix(&mut self, take: usize, levels: usize) {
        #[cfg(test)]
        if self.reset_on_publish {
            return self.reset(levels);
        }
        // A full merge leaves nothing to keep. Retry admission after a
        // previously oversized table disabled the cache, too.
        if !self.usable || take >= self.levels.len() || self.levels.len() - take + 1 != levels {
            return self.reset(levels);
        }
        self.release();
        // Only a prepend can grow the outer table. Charge its actual
        // capacity, including spare entries left by earlier merges.
        if levels > self.levels.capacity() {
            let extra = size_of::<Option<Vec<Piece>>>();
            if self.tables + extra > self.budget / 2 || !self.make_room(extra, None) {
                return self.reset(levels);
            }
            self.levels.reserve_exact(1);
            self.tables += extra;
        }
        for i in 0..take {
            if let Some(pieces) = self.levels[i].take() {
                for piece in pieces {
                    self.tables -= size_of::<Piece>() + piece.first.len() + piece.last.len();
                    self.discard_directories(piece.directories);
                }
            }
        }
        self.levels.splice(..take, [None]);
        // Slot indices and the block hand are unchanged. The directory
        // hand follows its piece, or starts at the replacement level.
        let (level, at) = self.index_hand;
        self.index_hand = if level < take {
            (0, 0)
        } else {
            (level - take + 1, at)
        };
    }

    /// Resident entries, including the outer level table and both slot arrays.
    /// Reusable block working buffers are additional.
    pub(crate) fn charged(&self) -> usize {
        self.tables
            + self.directories
            + self.blocks
            + self.slots.capacity() * size_of::<Option<Slot>>()
            + self.free.capacity() * size_of::<u32>()
    }

    /// Drop block workspace before another kind of traversal uses its own.
    pub(crate) fn release(&mut self) {
        self.scratch = Vec::new();
        self.temp = Vec::new();
        self.decoded = Decoded::default();
        self.writer = None;
    }

    /// Search the immutable levels newest first. An outer None means the
    /// budget requires falling back to the levels' bounded caches. Some(None)
    /// is a definitive miss, including a tombstone.
    pub(super) fn lookup_with_probe(
        &mut self,
        levels: &[Level],
        query: &mut PointProbe<'_>,
    ) -> io::Result<Option<Option<&[u8]>>> {
        if self.usable && self.levels.len() != levels.len() {
            self.reset(levels.len());
        }
        if !self.usable {
            return Ok(None);
        }
        let key = query.key();
        for (level_at, level) in levels.iter().enumerate() {
            if level.root.is_none() || !level.may_contain(query) {
                continue;
            }
            if !self.load_table(level_at, level)? {
                return Ok(None);
            }
            let pieces = self.levels[level_at].as_ref().unwrap();
            let at = pieces.partition_point(|piece| &*piece.last < key);
            if pieces.get(at).is_none_or(|piece| &*piece.first > key) {
                continue;
            }
            let value = match self.find(level, level_at, at, Run::Rows, key)? {
                Found::Row(value) => value,
                Found::Absent => continue,
                Found::TooSmall => return Ok(None),
            };
            if !self.value(&value).is_empty() {
                return Ok(Some(Some(self.value(&value))));
            }
            // An empty value may be a deletion recorded in the piece's
            // tombstone run, which shadows every older level.
            if self.levels[level_at].as_ref().unwrap()[at]
                .deleted
                .is_none()
            {
                return Ok(Some(Some(&[])));
            }
            return Ok(Some(
                match self.find(level, level_at, at, Run::Deletes, key)? {
                    Found::Row(..) => None,
                    Found::Absent => Some(&[]),
                    Found::TooSmall => return Ok(None),
                },
            ));
        }
        Ok(Some(None))
    }

    fn value(&self, value: &Value) -> &[u8] {
        match value {
            Value::Decoded(offset) => self.decoded.value(*offset),
            Value::Chunk(range) => &self.scratch[range.clone()],
        }
    }

    /// Read a level's piece table from its authenticated index, checking
    /// every piece against the split keys above it. False, and the cache
    /// unusable, as soon as the tables would take more than half the budget.
    fn load_table(&mut self, level_at: usize, level: &Level) -> io::Result<bool> {
        if self.levels[level_at].is_some() {
            return Ok(true);
        }
        // Tree walks may hold one split key per ancestor. Drop the block
        // workspace first so these independent scratch peaks never overlap.
        self.release();
        let room = (self.budget / 2).saturating_sub(self.tables);
        let root = level.root.unwrap();
        let (mut bytes, mut count) = (0usize, 0);
        let fits = walk_table(level, root, None, None, 0, &mut |leaf| {
            let entry = size_of::<Piece>() + leaf.first.len() + leaf.last.len();
            if entry > room - bytes {
                return false;
            }
            bytes += entry;
            count += 1;
            true
        })?;
        if !fits {
            *self = Self {
                budget: self.budget,
                ..Self::default()
            };
            return Ok(false);
        }
        if !self.make_room_for_index(bytes, None) {
            return Ok(false);
        }
        let mut pieces = Vec::with_capacity(count);
        walk_table(level, root, None, None, 0, &mut |leaf| {
            pieces.push(Piece {
                first: leaf.first.into_boxed_slice(),
                last: leaf.last.into_boxed_slice(),
                rows: leaf.rows,
                deleted: leaf.deleted,
                directories: [None, None],
                refused: [false; 2],
                referenced: false,
            });
            true
        })?;
        self.tables += bytes;
        self.levels[level_at] = Some(pieces);
        Ok(true)
    }

    /// Find `key` in one run of a piece.
    fn find(
        &mut self,
        level: &Level,
        level_at: usize,
        at: usize,
        run: Run,
        key: &[u8],
    ) -> io::Result<Found> {
        if !self.load_directory(level, level_at, at, run)? {
            return Ok(Found::TooSmall);
        }
        let piece = &mut self.levels[level_at].as_mut().unwrap()[at];
        piece.referenced = true;
        let directory = piece.directories[run as usize].as_ref().unwrap();
        let Some(id) = directory.index.locate(key) else {
            return Ok(Found::Absent);
        };
        self.block(level_at, at, run, id, key)
    }

    /// Make sure one run's block directory is held, reading and
    /// authenticating it if not. False when it would take more than a
    /// quarter of the budget, which is remembered.
    fn load_directory(
        &mut self,
        level: &Level,
        level_at: usize,
        at: usize,
        run: Run,
    ) -> io::Result<bool> {
        let piece = &self.levels[level_at].as_ref().unwrap()[at];
        if piece.directories[run as usize].is_some() {
            return Ok(true);
        }
        if piece.refused[run as usize] {
            return Ok(false);
        }
        let link = match run {
            Run::Rows => piece.rows,
            Run::Deletes => piece
                .deleted
                .ok_or_else(|| invalid("missing tombstone run"))?,
        };
        let mut oversized = false;
        let index = RunIndex::open_if(
            level.file.clone(),
            link.at,
            link.at + link.len,
            link.root,
            |heap, count| {
                let bytes = size_of::<Directory>() + heap + count * size_of::<u32>();
                oversized = bytes > self.budget / LARGEST_SHARE;
                !oversized && self.make_room_for_index(bytes, Some((level_at, at)))
            },
        )?;
        let piece = &mut self.levels[level_at].as_mut().unwrap()[at];
        let Some(index) = index else {
            piece.refused[run as usize] = oversized;
            return Ok(false);
        };
        if run == Run::Rows && index.bounds() != Some((&piece.first[..], &piece.last[..])) {
            return Err(invalid("live piece key bounds differ"));
        }
        let directory = Directory {
            slots: vec![NONE; index.block_count()].into(),
            index,
        };
        // The box pointer is already in the piece table.
        let bytes = directory.heap_bytes();
        piece.directories[run as usize] = Some(Box::new(directory));
        self.directories += bytes;
        Ok(true)
    }

    /// Look `row` up in block `id` of a piece's run. A cached block
    /// decompresses one chunk; a block not cached is read, authenticated,
    /// decoded, checked and kept in chunks if it fits.
    fn block(
        &mut self,
        level_at: usize,
        at: usize,
        run: Run,
        id: usize,
        row: &[u8],
    ) -> io::Result<Found> {
        let directory = self.levels[level_at].as_ref().unwrap()[at].directories[run as usize]
            .as_ref()
            .unwrap();
        let slot_at = directory.slots[id];
        if slot_at != NONE {
            let slot = self.slots[slot_at as usize].as_mut().unwrap();
            slot.referenced = true;
            return Ok(match slot.rows.find(row, &mut self.scratch)? {
                Some(range) => Found::Row(Value::Chunk(range)),
                None => Found::Absent,
            });
        }
        if directory.index.raw_bytes(id) > WORKING_BYTES {
            return Ok(Found::TooSmall);
        }
        directory.index.read_block(id, &mut self.scratch)?;
        directory
            .index
            .decode_into(id, &self.scratch, &mut self.decoded, &mut self.temp)?;
        let found = self
            .decoded
            .find(row)
            .map_or(Found::Absent, |i| Found::Row(Value::Decoded(i)));
        let writer = self.writer.get_or_insert_with(ChunkWriter::default);
        writer.prepare(&self.decoded, &mut self.scratch);
        let bytes = writer.prepared_bytes();
        if !self.make_room_for_block(bytes, (level_at, at)) {
            return Ok(found);
        }
        // The final exact allocations are made only after admission.
        let rows = self.writer.as_ref().unwrap().finish();
        let slot = Slot {
            from_oldest: self.levels.len() - 1 - level_at,
            at,
            run,
            id,
            rows,
            referenced: true,
        };
        let slot_at = match self.free.pop() {
            Some(free) => {
                self.slots[free as usize] = Some(slot);
                free
            }
            None => {
                self.slots.push(Some(slot));
                (self.slots.len() - 1) as u32
            }
        };
        self.levels[level_at].as_mut().unwrap()[at].directories[run as usize]
            .as_mut()
            .unwrap()
            .slots[id] = slot_at;
        self.blocks += bytes;
        Ok(found)
    }

    /// A full table can either grow or reuse a slot. Once a sweep frees
    /// one, charge only the incoming block.
    fn make_room_for_block(&mut self, bytes: usize, piece: (usize, usize)) -> bool {
        if bytes > self.budget / LARGEST_SHARE {
            return false;
        }
        if !self.free.is_empty() || self.slots.len() < self.slots.capacity() {
            return self.make_room(bytes, Some(piece));
        }
        let growth = self.slots.len().max(4);
        let extra = growth.saturating_mul(size_of::<Option<Slot>>() + size_of::<u32>());
        let need = bytes.saturating_add(extra);
        if !self.slots.is_empty()
            && (need > self.budget.saturating_sub(self.charged())
                || self.slots.len().saturating_add(growth) > NONE as usize)
        {
            self.evict_block();
            return self.make_room(bytes, Some(piece));
        }
        if !self.make_room(need, Some(piece)) {
            return false;
        }
        self.slots.reserve_exact(growth);
        self.free.reserve_exact(self.slots.capacity());
        true
    }

    /// Evict blocks first. By the time a directory leaves, all its slots
    /// have already been cleared. Keep the piece currently in use.
    fn make_room(&mut self, need: usize, piece: Option<(usize, usize)>) -> bool {
        while need > self.budget.saturating_sub(self.charged()) {
            if self.free.len() < self.slots.len() {
                self.evict_block();
            } else if !self.release_directory(piece) {
                return false;
            }
        }
        true
    }

    /// Piece tables and directories may reclaim the empty slot arrays too.
    fn make_room_for_index(&mut self, need: usize, piece: Option<(usize, usize)>) -> bool {
        if self.make_room(need, piece) {
            return true;
        }
        debug_assert!(self.slots.iter().all(Option::is_none));
        self.slots = Vec::new();
        self.free = Vec::new();
        self.hand = 0;
        need <= self.budget.saturating_sub(self.charged())
    }

<<<<<<< HEAD
    /// Drop the block in a slot and clear its run's entry for it.
    fn evict(&mut self, at: usize) {
        let slot = self.slots[at].take().unwrap();
        let level_at = self.levels.len() - 1 - slot.from_oldest;
        if let Some(directory) =
            self.levels[level_at].as_mut().unwrap()[slot.at].directories[slot.run as usize].as_mut()
        {
            directory.slots[slot.id] = NONE;
        }
        self.blocks -= slot.rows.heap_bytes();
        self.free.push(at as u32);
    }

=======
>>>>>>> origin/master
    /// One step of a clock over cached blocks: drop the first block not used
    /// since the hand last passed it.
    fn evict_block(&mut self) {
        let count = self.slots.len();
        debug_assert!(self.free.len() < count);
        // Two turns: the first may only clear reference marks.
        for _ in 0..2 * count {
            let at = self.hand % count;
            self.hand = at + 1;
            let Some(slot) = self.slots[at].as_mut() else {
                continue;
            };
            if std::mem::take(&mut slot.referenced) {
                continue;
            }
            let slot = self.slots[at].take().unwrap();
            let piece = &mut self.levels[slot.level_at].as_mut().unwrap()[slot.at];
            let directory = piece.directories[slot.run as usize].as_mut().unwrap();
            directory.slots[slot.id] = NONE;
            self.blocks -= slot.rows.heap_bytes();
            self.free.push(at as u32);
            return;
        }
        unreachable!("two clock turns must find an occupied slot")
    }

    /// One step of a clock over block directories, never the piece in use:
    /// drop the first directory not used since the hand last passed it.
    fn release_directory(&mut self, in_use: Option<(usize, usize)>) -> bool {
        debug_assert_eq!(self.free.len(), self.slots.len());
        let total: usize = self.levels.iter().flatten().map(Vec::len).sum();
        let mut steps = 0;
        while steps < 2 * total {
            let (level_at, at) = self.index_hand;
            let Some(level) = self.levels.get_mut(level_at) else {
                self.index_hand = (0, 0);
                continue;
            };
            let Some(piece) = level.as_mut().and_then(|pieces| pieces.get_mut(at)) else {
                self.index_hand = (level_at + 1, 0);
                continue;
            };
            self.index_hand = (level_at, at + 1);
            steps += 1;
            if in_use == Some((level_at, at)) || piece.directories.iter().all(Option::is_none) {
                continue;
            }
            if std::mem::take(&mut piece.referenced) {
                continue;
            }
<<<<<<< HEAD
            let directories = std::mem::take(&mut piece.directories);
            self.discard_directories(directories);
=======
            for directory in piece.directories.iter_mut().filter_map(Option::take) {
                debug_assert!(directory.slots.iter().all(|&slot| slot == NONE));
                self.directories -= directory.heap_bytes();
            }
>>>>>>> origin/master
            return true;
        }
        false
    }

    /// Unlink both runs of a piece, returning their blocks to the free list.
    fn discard_directories(&mut self, directories: [Option<Box<Directory>>; 2]) {
        for directory in directories.into_iter().flatten() {
            for &slot_at in directory.slots.iter().filter(|&&slot| slot != NONE) {
                let slot = self.slots[slot_at as usize].take().unwrap();
                self.blocks -= slot.rows.heap_bytes();
                self.free.push(slot_at);
            }
            self.directories -= directory.heap_bytes();
        }
    }
}

/// Visit leaves in order. Each split belongs to one stack frame and is
/// borrowed by both children. Their disjoint bounds establish global order.
/// At HEIGHT there are at most 64 ancestor keys (4 KiB each), plus one
/// node's encoded and parsed fields (less than 17 KiB).
fn walk_table(
    level: &Level,
    link: Link,
    low: Option<&[u8]>,
    high: Option<&[u8]>,
    depth: usize,
    visit: &mut impl FnMut(Leaf) -> bool,
) -> io::Result<bool> {
    if depth > HEIGHT {
        return Err(invalid("live level tree is too deep"));
    }
    match index::read(&level.file, link)? {
        Node::Leaf(leaf) => {
            if leaf.first > leaf.last
                || low.is_some_and(|key| key > leaf.first.as_slice())
                || high.is_some_and(|key| key <= leaf.last.as_slice())
            {
                return Err(invalid("live level pieces out of order"));
            }
            Ok(visit(leaf))
        }
        Node::Branch { split, left, right } => {
            if low.is_some_and(|key| key > split.as_slice())
                || high.is_some_and(|key| key <= split.as_slice())
            {
                return Err(invalid("live level split out of order"));
            }
            Ok(
                walk_table(level, left, low, Some(&split), depth + 1, visit)?
                    && walk_table(level, right, Some(&split), high, depth + 1, visit)?,
            )
        }
        Node::BulkRoot { .. } => Err(invalid("nested bulk membership root")),
    }
}

#[cfg(test)]
#[path = "live_levels_cache_tests.rs"]
mod tests;
