//! A read-only handle's cache for point reads. Nothing in an immutable view
//! changes, so authenticated state can be kept for as long as memory allows:
//!
//! - each level's piece table, read and authenticated once from its index;
//! - each piece's authenticated block directories, once they are needed;
//! - each block read, authenticated and checked once, as its rows in
//!   independently compressed chunks of about 4 KiB, so that a lookup
//!   decompresses one chunk rather than the whole 32 KiB block. A cached
//!   block is one allocation, released only when it leaves.
//!
//! Every byte the cache keeps is charged against one budget. Before anything
//! is added, blocks leave least recently used first by a clock, then block
//! directories. A lookup of a cached block reads no file and hashes nothing.
use super::{
    Level,
    index::{self, HEIGHT, Leaf, Link, Node},
};
use crate::{
    BLOCK_TARGET, invalid,
    live_merge::Delta,
    read::{ChunkWriter, Chunked, Decoded, RunIndex},
};
use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
    io,
    ops::Range,
};

/// Heap bytes charged for a cached block beyond its own bytes: its slot, map
/// entry and free-list room.
const SLOT_BYTES: usize = size_of::<Option<Slot>>() + size_of::<(u64, u32)>() + 1 + 4;
/// A block or directory larger than this share of the budget is not kept.
const LARGEST_SHARE: usize = 4;
/// A working buffer keeps at most this capacity from one read to the next:
/// room for an ordinary block, prefix-coded or not.
const WORKING_BYTES: usize = 2 * BLOCK_TARGET;

/// Mixes a packed block key into a well-spread hash.
#[derive(Default)]
struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte) ^ self.0.rotate_left(8));
        }
    }
    fn write_u64(&mut self, n: u64) {
        let n = (n ^ (n >> 31)).wrapping_mul(0x7fb5_d329_728e_a185);
        self.0 = (n ^ (n >> 27)).wrapping_mul(0x81da_def4_bc2d_d44d) ^ (n >> 33);
    }
}

/// Which run of a piece a block belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    Rows = 0,
    Deletes = 1,
}

/// One piece of a level: its authenticated bounds and run links, and its
/// block directories once they have been read.
struct Piece {
    first: Box<[u8]>,
    last: Box<[u8]>,
    rows: Link,
    deleted: Option<Link>,
    indexes: [Option<Box<RunIndex>>; 2],
    referenced: bool,
}

/// A cached block, authenticated and checked when it was read.
struct Slot {
    key: u64,
    rows: Chunked,
    referenced: bool,
}

/// Where the value a read found is held.
enum Value {
    /// In the decode buffer, at a row position.
    Decoded(usize),
    /// In a block too large to cache, decoded for this read only.
    Spill(usize),
    /// In the chunk buffer, decompressed from a cached block.
    Chunk(Range<usize>),
}

/// What one run of a piece holds for a key.
enum Found {
    Row(Value),
    Absent,
    /// The run's directory would not fit the budget.
    TooSmall,
}

pub(crate) struct ReadCache {
    budget: usize,
    /// False once the piece tables alone would take more than half the
    /// budget: reads then use the levels' bounded caches instead.
    usable: bool,
    tables: usize,
    indexes: usize,
    blocks: usize,
    levels: Vec<Option<Vec<Piece>>>,
    map: HashMap<u64, u32, BuildHasherDefault<KeyHasher>>,
    slots: Vec<Option<Slot>>,
    free: Vec<u32>,
    hand: usize,
    index_hand: (usize, usize),
    /// Reused for blocks read from a file.
    scratch: Vec<u8>,
    /// Reused for prefix-coded blocks before they are expanded.
    temp: Vec<u8>,
    /// Reused for decoding blocks.
    decoded: Decoded,
    /// Reused for decompressing chunks.
    chunk: Vec<u8>,
    writer: ChunkWriter,
    spill: Option<Decoded>,
}

impl ReadCache {
    pub(crate) fn new(budget: usize, levels: usize) -> Self {
        Self {
            budget,
            usable: true,
            tables: 0,
            indexes: 0,
            blocks: 0,
            levels: (0..levels).map(|_| None).collect(),
            map: HashMap::default(),
            slots: Vec::new(),
            free: Vec::new(),
            hand: 0,
            index_hand: (0, 0),
            scratch: Vec::new(),
            temp: Vec::new(),
            decoded: Decoded::empty(),
            chunk: Vec::new(),
            writer: ChunkWriter::default(),
            spill: None,
        }
    }

    /// Heap bytes the cache keeps, as it charges them. Its working buffers,
    /// a few blocks' worth reused by every read, are not included; nor is a
    /// block too large to keep, decoded for one read and released at the next.
    pub(crate) fn charged(&self) -> usize {
        self.tables
            + self.indexes
            + self.blocks
            + self.slots.capacity() * size_of::<Option<Slot>>()
            + self.map.capacity() * (size_of::<(u64, u32)>() + 1)
            + self.free.capacity() * size_of::<u32>()
    }

    /// Release working buffers that an oversized row enlarged.
    fn trim_buffers(&mut self) {
        for buffer in [&mut self.scratch, &mut self.temp, &mut self.chunk] {
            if buffer.capacity() > WORKING_BYTES {
                *buffer = Vec::new();
            }
        }
        if self.decoded.heap_bytes() > 2 * WORKING_BYTES
            || self.writer.heap_bytes() > 2 * WORKING_BYTES
        {
            self.decoded = Decoded::empty();
            self.writer = ChunkWriter::default();
        }
    }

    /// The value stored under `key`: the newest write in the replayed log,
    /// then the newest level that holds the key, as `live_levels::get` reads.
    /// None when the budget cannot hold what this read needs; the caller then
    /// reads through the levels' bounded caches.
    pub(crate) fn get<'a>(
        &'a mut self,
        levels: &[Level],
        delta: &'a Delta,
        key: &[u8],
    ) -> io::Result<Option<Option<&'a [u8]>>> {
        if let Some(change) = delta.get(key) {
            return Ok(Some(change.as_deref()));
        }
        self.spill = None;
        self.trim_buffers();
        if !self.usable {
            return Ok(None);
        }
        for (level_at, level) in levels.iter().enumerate() {
            if level.root.is_none()
                || level
                    .membership
                    .as_ref()
                    .is_some_and(|filter| !filter.may_contain(key))
            {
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
            Value::Decoded(position) => self.decoded.value(*position),
            Value::Spill(position) => self.spill.as_ref().expect("held block").value(*position),
            Value::Chunk(range) => &self.chunk[range.clone()],
        }
    }

    /// Read a level's piece table from its authenticated index, checking
    /// every piece against the split keys above it. False when the tables
    /// would take more than half the budget.
    fn load_table(&mut self, level_at: usize, level: &Level) -> io::Result<bool> {
        if self.levels[level_at].is_some() {
            return Ok(true);
        }
        let mut pieces: Vec<Piece> = Vec::new();
        // A node to visit, the split keys bounding it and its depth.
        type Visit = (Link, Option<Vec<u8>>, Option<Vec<u8>>, usize);
        let mut stack: Vec<Visit> = vec![(level.root.unwrap(), None, None, 0)];
        // The right child is pushed first so that pieces come out in order.
        while let Some((link, low, high, depth)) = stack.pop() {
            if depth > HEIGHT {
                return Err(invalid("live level tree is too deep"));
            }
            match index::read(&level.file, link)? {
                Node::Branch { split, left, right } => {
                    if low.as_ref().is_some_and(|low| *low > split)
                        || high.as_ref().is_some_and(|high| *high <= split)
                    {
                        return Err(invalid("live level split out of order"));
                    }
                    stack.push((right, Some(split.clone()), high, depth + 1));
                    stack.push((left, low, Some(split), depth + 1));
                }
                Node::Leaf(Leaf {
                    first,
                    last,
                    rows,
                    deleted,
                }) => {
                    if first > last
                        || low.as_ref().is_some_and(|low| *low > first)
                        || high.as_ref().is_some_and(|high| *high <= last)
                        || pieces.last().is_some_and(|prior| *prior.last >= *first)
                    {
                        return Err(invalid("live level pieces out of order"));
                    }
                    pieces.push(Piece {
                        first: first.into_boxed_slice(),
                        last: last.into_boxed_slice(),
                        rows,
                        deleted,
                        indexes: [None, None],
                        referenced: false,
                    });
                }
                Node::BulkRoot { .. } => return Err(invalid("nested bulk membership root")),
            }
        }
        pieces.shrink_to_fit();
        let bytes = pieces.capacity() * size_of::<Piece>()
            + pieces
                .iter()
                .map(|piece| piece.first.len() + piece.last.len())
                .sum::<usize>();
        if self.tables + bytes > self.budget / 2 {
            self.usable = false;
            return Ok(false);
        }
        self.make_room(bytes, None, None);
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
        if !self.load_index(level, level_at, at, run)? {
            return Ok(Found::TooSmall);
        }
        let piece = &mut self.levels[level_at].as_mut().unwrap()[at];
        piece.referenced = true;
        let Some(id) = piece.indexes[run as usize].as_ref().unwrap().locate(key) else {
            return Ok(Found::Absent);
        };
        self.block(level_at, at, run, id, key)
    }

    /// Make sure one run's block directory is held, reading and
    /// authenticating it if not. False when it would take more than a
    /// quarter of the budget.
    fn load_index(
        &mut self,
        level: &Level,
        level_at: usize,
        at: usize,
        run: Run,
    ) -> io::Result<bool> {
        let piece = &self.levels[level_at].as_ref().unwrap()[at];
        if piece.indexes[run as usize].is_some() {
            return Ok(true);
        }
        let link = match run {
            Run::Rows => piece.rows,
            Run::Deletes => piece
                .deleted
                .ok_or_else(|| invalid("missing tombstone run"))?,
        };
        let index = RunIndex::open(level.file.clone(), link.at, link.at + link.len, link.root)?;
        if run == Run::Rows && index.bounds() != Some((&piece.first[..], &piece.last[..])) {
            return Err(invalid("live piece key bounds differ"));
        }
        let bytes = size_of::<RunIndex>() + index.heap_bytes();
        if bytes > self.budget / LARGEST_SHARE {
            return Ok(false);
        }
        self.make_room(bytes, None, Some((level_at, at)));
        let piece = &mut self.levels[level_at].as_mut().unwrap()[at];
        piece.indexes[run as usize] = Some(Box::new(index));
        self.indexes += bytes;
        Ok(true)
    }

    /// Look `row` up in block `id` of a piece's run. A cached block
    /// decompresses one chunk; a block not cached is read, authenticated,
    /// decoded, checked and kept in chunks.
    fn block(
        &mut self,
        level_at: usize,
        at: usize,
        run: Run,
        id: usize,
        row: &[u8],
    ) -> io::Result<Found> {
        let found = |position: Option<usize>, value: &dyn Fn(usize) -> Value| match position {
            Some(position) => Found::Row(value(position)),
            None => Found::Absent,
        };
        let key = (level_at as u64) << 58 | (run as u64) << 57 | (at as u64) << 20 | id as u64;
        let index = self.levels[level_at].as_ref().unwrap()[at].indexes[run as usize]
            .as_ref()
            .unwrap();
        if let Some(&slot_at) = self.map.get(&key) {
            let slot = self.slots[slot_at as usize].as_mut().unwrap();
            slot.referenced = true;
            return Ok(match slot.rows.find(row, &mut self.chunk)? {
                Some(range) => Found::Row(Value::Chunk(range)),
                None => Found::Absent,
            });
        }
        index.read_block(id, &mut self.scratch)?;
        index.decode_into(id, &self.scratch, &mut self.decoded, &mut self.temp)?;
        let position = self.decoded.find(row);
        // Chunks hold at most the rows and their first keys.
        let rows = (2 * self.decoded.heap_bytes() + SLOT_BYTES <= self.budget / LARGEST_SHARE)
            .then(|| Chunked::new(&self.decoded, &mut self.writer));
        let Some(rows) = rows.filter(|rows| {
            self.decoded.heap_bytes() + rows.heap_bytes() + SLOT_BYTES
                <= self.budget / LARGEST_SHARE
        }) else {
            // Too large to keep; this read alone uses it.
            self.spill = Some(std::mem::replace(&mut self.decoded, Decoded::empty()));
            return Ok(found(position, &Value::Spill));
        };
        let bytes = rows.heap_bytes();
        let need = bytes + SLOT_BYTES;
        // Room for the slot table and map to grow, if they must.
        let growth = if self.free.is_empty() && self.slots.len() == self.slots.capacity() {
            self.slots.capacity().max(4) * size_of::<Option<Slot>>()
                + self.map.capacity().max(4) * (size_of::<(u64, u32)>() + 1)
        } else {
            0
        };
        self.make_room(need + growth, None, Some((level_at, at)));
        let slot = Slot {
            key,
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
        self.map.insert(key, slot_at);
        self.blocks += bytes;
        Ok(found(position, &Value::Decoded))
    }

    /// Release cached state until `need` more bytes fit, keeping the block
    /// `keep` and the piece in use.
    fn make_room(&mut self, need: usize, keep: Option<u32>, piece: Option<(usize, usize)>) {
        while self.charged() + need > self.budget {
            if self.sweep(keep) || self.release_index(piece) {
                continue;
            }
            // Nothing evictable is left: give back the empty tables' room.
            if keep.is_none() && self.map.is_empty() && self.slots.capacity() != 0 {
                self.slots = Vec::new();
                self.free = Vec::new();
                self.map = HashMap::default();
                continue;
            }
            return;
        }
    }

    /// One step of a clock over cached blocks: drop the first block not used
    /// since the hand last passed it.
    fn sweep(&mut self, keep: Option<u32>) -> bool {
        let count = self.slots.len();
        // Two turns: the first may only clear reference marks.
        for _ in 0..2 * count {
            let at = self.hand % count;
            self.hand = at + 1;
            if keep == Some(at as u32) {
                continue;
            }
            let Some(slot) = self.slots[at].as_mut() else {
                continue;
            };
            if std::mem::take(&mut slot.referenced) {
                continue;
            }
            let slot = self.slots[at].take().unwrap();
            self.map.remove(&slot.key);
            self.blocks -= slot.rows.heap_bytes();
            self.free.push(at as u32);
            return true;
        }
        false
    }

    /// One step of a clock over block directories, never the piece in use.
    fn release_index(&mut self, in_use: Option<(usize, usize)>) -> bool {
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
            if in_use == Some((level_at, at)) || piece.indexes.iter().all(Option::is_none) {
                continue;
            }
            if std::mem::take(&mut piece.referenced) {
                continue;
            }
            for index in piece.indexes.iter_mut().filter_map(Option::take) {
                self.indexes -= size_of::<RunIndex>() + index.heap_bytes();
            }
            return true;
        }
        false
    }
}
