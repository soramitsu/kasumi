//! Authenticated, immutable runs for the mutable store. The manifest supplies
//! levels in descending age order (newest first). Only a newly produced run and
//! its bounded merge inputs participate in a flush.
use crate::{
    BlockCodec, FrozenRun, invalid, live_bulk_filter::BulkFilter, live_merge::Delta,
    read::RunCursor, write,
};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, VecDeque},
    fs::File,
    io::{self, Seek},
    ops::Bound,
    sync::Arc,
};

#[path = "live_levels_index.rs"]
mod index;
use index::{Leaf, Link, Node};

const PIECE_TARGET: usize = 4 << 20;
const ORDINARY_RECENT: usize = 2;
const DEEP_RECENT: usize = 7;
const MAX_EXTRA_INDEX: usize = 512 << 10;
const MEMO_BRANCHES: usize = 1024;
const MEMO_KEY_BYTES: usize = 128 << 10;
const NOT_KEPT: u32 = u32::MAX;

struct Loaded {
    descriptor: Leaf,
    rows: FrozenRun,
    deletes: Option<FrozenRun>,
}

/// One authenticated branch of a level's tree and where its two children are
/// kept, if they are.
struct Branch {
    split: Box<[u8]>,
    left: Link,
    right: Link,
    kept: [u32; 2],
}

/// The top of a level's tree, kept after its first authenticated read so that
/// a lookup outside the retained pieces does not read and hash the same path
/// again. Position zero is the root branch, and every other branch is reached
/// only through the parent whose link authenticated it. At most
/// `MEMO_BRANCHES` branches and `MEMO_KEY_BYTES` of their split keys are kept;
/// branches beyond either bound are read from the file each time. Nothing is
/// evicted, so a level with more branches than that keeps the paths of its
/// earliest lookups: every branch near the root, and fewer further down.
#[derive(Default)]
struct BranchMemo {
    branches: Vec<Branch>,
    key_bytes: usize,
}

/// Where the node being visited would be kept.
#[derive(Clone, Copy)]
enum Place {
    Root,
    Child(usize, usize),
    /// Below a branch that is not kept, or outside a descent from the root.
    Untracked,
}

impl BranchMemo {
    fn kept(&self, place: Place) -> Option<usize> {
        match place {
            Place::Root => (!self.branches.is_empty()).then_some(0),
            Place::Child(parent, side) => Some(self.branches[parent].kept[side])
                .filter(|&at| at != NOT_KEPT)
                .map(|at| at as usize),
            Place::Untracked => None,
        }
    }

    /// Keep a branch that was just read through `place`, within both bounds.
    fn keep(&mut self, place: Place, split: Vec<u8>, left: Link, right: Link) -> Option<usize> {
        if matches!(place, Place::Untracked)
            || self.branches.len() >= MEMO_BRANCHES
            || self.key_bytes + split.len() > MEMO_KEY_BYTES
        {
            return None;
        }
        let at = self.branches.len();
        self.key_bytes += split.len();
        self.branches.push(Branch {
            split: split.into_boxed_slice(),
            left,
            right,
            kept: [NOT_KEPT; 2],
        });
        if let Place::Child(parent, side) = place {
            self.branches[parent].kept[side] = at as u32;
        }
        Some(at)
    }
}

/// Heap bytes charged for each retained piece's entries in the two ordered
/// maps, beyond its copied keys. A B-tree node other than the root holds at
/// least five entries, so this covers a node's share with room to spare.
const RETAINED_ENTRY_BYTES: usize = 512;
/// Heap bytes charged for the two maps' root nodes while any piece is kept.
const RETAINED_ROOT_BYTES: usize = 2048;

/// A read-only handle's cache of whole pieces: each one's authenticated
/// index and every block decoded from it while it was active. Pieces leave
/// least recently active first, before another is added, so that what they
/// hold and the maps that find them stay within the budget. Only the active
/// piece decodes blocks, so a retained piece's size is fixed when it is set
/// aside.
struct Retained {
    budget: usize,
    /// Charged bytes of the retained pieces, their entries and key copies.
    bytes: usize,
    /// Whether the maps have allocated, so that their roots are charged.
    rooted: bool,
    clock: u64,
    /// By first key: one level's pieces have disjoint key ranges.
    pieces: BTreeMap<Vec<u8>, (Box<Loaded>, u64, usize)>,
    /// First keys by the time their piece was set aside.
    order: BTreeMap<u64, Vec<u8>>,
}

impl Retained {
    fn new(budget: usize) -> Self {
        Self {
            budget,
            bytes: 0,
            rooted: false,
            clock: 0,
            pieces: BTreeMap::new(),
            order: BTreeMap::new(),
        }
    }

    /// Everything charged, including the maps' roots once they exist.
    #[cfg(test)]
    fn charged(&self) -> usize {
        self.bytes + if self.rooted { RETAINED_ROOT_BYTES } else { 0 }
    }

    /// Remove the piece set aside at `stamp`. The owned key comes from the
    /// age map, so removal allocates nothing.
    fn remove_stamp(&mut self, stamp: u64) -> Option<Box<Loaded>> {
        let first = self.order.remove(&stamp)?;
        let (piece, _, bytes) = self.pieces.remove(&first).expect("retained piece");
        self.bytes -= bytes;
        Some(piece)
    }

    /// The retained piece `descriptor` names, if it is exactly that piece.
    #[inline(never)]
    fn take(&mut self, descriptor: &Leaf) -> Option<Box<Loaded>> {
        let (piece, stamp, _) = self.pieces.get(descriptor.first.as_slice())?;
        let kept = &piece.descriptor;
        if kept.rows != descriptor.rows
            || kept.deleted != descriptor.deleted
            || kept.last != descriptor.last
        {
            return None;
        }
        let stamp = *stamp;
        self.remove_stamp(stamp)
    }

    /// The retained piece whose key range holds `key`, as the bounded cache
    /// finds a recent piece.
    #[inline(never)]
    fn take_containing(&mut self, key: &[u8]) -> Option<Box<Loaded>> {
        let (_, (piece, stamp, _)) = self
            .pieces
            .range::<[u8], _>((Bound::Unbounded, Bound::Included(key)))
            .next_back()?;
        if piece.descriptor.last.as_slice() < key {
            return None;
        }
        let stamp = *stamp;
        self.remove_stamp(stamp)
    }

    /// What keeping a piece charges, after its oversized slot is released.
    fn charge(piece: &mut Loaded) -> usize {
        piece.rows.forget_oversized();
        if let Some(deletes) = &mut piece.deletes {
            deletes.forget_oversized();
        }
        piece_heap_bytes(piece)
            + piece.rows.retained_heap_bytes()
            + piece
                .deletes
                .as_ref()
                .map_or(0, FrozenRun::retained_heap_bytes)
            + RETAINED_ENTRY_BYTES
            + 2 * piece.descriptor.first.len()
    }

    /// Make room for a piece of `bytes`: older pieces leave first. False when
    /// it could never fit, in which case nothing leaves.
    fn admit(&mut self, first: &[u8], bytes: usize) -> bool {
        if bytes + RETAINED_ROOT_BYTES > self.budget {
            return false;
        }
        // A malformed level could repeat a first key; keep the newer piece.
        if let Some(&(_, stamp, _)) = self.pieces.get(first) {
            self.remove_stamp(stamp);
        }
        while self.bytes + bytes + RETAINED_ROOT_BYTES > self.budget
            && let Some((&stamp, _)) = self.order.first_key_value()
        {
            self.remove_stamp(stamp);
        }
        true
    }

    fn insert(&mut self, piece: Box<Loaded>, bytes: usize) {
        self.clock += 1;
        self.rooted = true;
        let first = piece.descriptor.first.clone();
        self.order.insert(self.clock, first.clone());
        self.pieces.insert(first, (piece, self.clock, bytes));
        self.bytes += bytes;
    }

    /// Keep a piece that was just active. Older pieces leave first, and only
    /// then are its box and map entries allocated.
    #[inline(never)]
    fn keep(&mut self, mut piece: Loaded) {
        let bytes = Self::charge(&mut piece);
        if self.admit(&piece.descriptor.first, bytes) {
            self.insert(Box::new(piece), bytes);
        }
    }

    /// Keep a piece that was just active in the box another piece arrived
    /// in, so a switch between retained pieces allocates no second box.
    #[inline(never)]
    fn keep_boxed(&mut self, mut piece: Box<Loaded>) {
        let bytes = Self::charge(&mut piece);
        if self.admit(&piece.descriptor.first, bytes) {
            self.insert(piece, bytes);
        }
    }
}

/// Heap bytes of a piece's authenticated index, without decoded blocks.
fn piece_heap_bytes(piece: &Loaded) -> usize {
    size_of::<Loaded>()
        + piece.rows.index_heap_bytes()
        + piece
            .deletes
            .as_ref()
            .map_or(0, FrozenRun::index_heap_bytes)
        + piece.descriptor.first.capacity()
        + piece.descriptor.last.capacity()
}

pub(super) struct Level {
    file: Arc<File>,
    root: Option<Link>,
    loaded: Option<Loaded>,
    only_piece: bool,
    recent_limit: usize,
    recent: VecDeque<Loaded>,
    /// Boxed so that a writer's level grows by one pointer only.
    retained: Option<Box<Retained>>,
    membership: Option<BulkFilter>,
    memo: BranchMemo,
}

impl Level {
    pub(super) fn open(file: File, expected_root: [u8; 32], bulk: bool) -> io::Result<Self> {
        let file = Arc::new(file);
        let mut root = index::open(&file, expected_root)?;
        let mut membership = None;
        let mut first = None;
        if let Some(link) = root {
            let mut node = index::read(&file, link)?;
            if let Node::BulkRoot { tree, filter } = node {
                if !bulk {
                    return Err(invalid("membership filter outside the bulk tier"));
                }
                membership = Some(index::read_filter(&file, filter)?);
                root = Some(tree);
                node = index::read(&file, tree)?;
            }
            match node {
                Node::Leaf(leaf) => first = Some(leaf),
                Node::Branch { .. } => {}
                Node::BulkRoot { .. } => return Err(invalid("nested bulk membership root")),
            }
        }
        let mut out = Self {
            file,
            root,
            loaded: None,
            only_piece: false,
            recent_limit: if bulk { 3 } else { ORDINARY_RECENT },
            recent: VecDeque::new(),
            retained: None,
            membership,
            memo: BranchMemo::default(),
        };
        if let Some(leaf) = first {
            out.load(leaf)?;
            out.only_piece = true;
        }
        Ok(out)
    }

    /// Only the deepest ordinary tier uses additional index-only slots.
    pub(super) fn retain_deep_indexes(&mut self) {
        self.recent_limit = DEEP_RECENT;
    }

    /// Keep whole pieces with every block decoded from them, up to `budget`
    /// heap bytes beyond the active piece, instead of the few recent indexes
    /// a writer keeps. For an immutable view only: nothing invalidates them.
    pub(super) fn retain_pieces(&mut self, budget: usize) {
        if budget == 0 {
            return;
        }
        if let Some(piece) = &mut self.loaded {
            piece.rows.retain_every_block();
            if let Some(deletes) = &mut piece.deletes {
                deletes.retain_every_block();
            }
        }
        self.recent.clear();
        self.retained = Some(Box::new(Retained::new(budget)));
    }

    /// Charged retained bytes, the budget and the number of retained pieces.
    #[cfg(test)]
    pub(super) fn retained(&self) -> Option<(usize, usize, usize)> {
        let retained = self.retained.as_ref()?;
        Some((retained.charged(), retained.budget, retained.pieces.len()))
    }

    /// Index nodes and blocks this thread has read from level files.
    #[cfg(test)]
    pub(super) fn reads() -> (usize, usize) {
        (
            index::NODE_READS.with(std::cell::Cell::get),
            crate::read::BLOCK_LOADS.with(std::cell::Cell::get),
        )
    }

    /// Bytes of the level file, which sizes its share of a retention budget.
    pub(super) fn file_bytes(&self) -> io::Result<u64> {
        Ok(self.file.metadata()?.len())
    }

    /// Make a retained piece active and set the active one aside.
    #[cold]
    #[inline(never)]
    fn activate_retained(&mut self, mut piece: Box<Loaded>) {
        match &mut self.loaded {
            // Swap in place: the incoming box now holds the outgoing piece.
            Some(active) => {
                std::mem::swap(active, &mut *piece);
                let retained = self.retained.as_mut().expect("retention");
                retained.keep_boxed(piece);
            }
            None => self.loaded = Some(*piece),
        }
    }

    /// Make the retained piece holding `key` active, if there is one.
    #[cold]
    #[inline(never)]
    fn reuse_retained(&mut self, key: &[u8]) -> bool {
        let retained = self.retained.as_mut().expect("retention");
        match retained.take_containing(key) {
            Some(piece) => {
                self.activate_retained(piece);
                true
            }
            None => false,
        }
    }

    /// Make the retained piece `descriptor` names active, or set the active
    /// piece aside so that another can be opened in its place.
    #[cold]
    #[inline(never)]
    fn load_retained(&mut self, descriptor: &Leaf) -> bool {
        let retained = self.retained.as_mut().expect("retention");
        if let Some(piece) = retained.take(descriptor) {
            self.activate_retained(piece);
            return true;
        }
        if let Some(previous) = self.loaded.take() {
            retained.keep(previous);
        }
        false
    }

    fn activate(&mut self, piece: Loaded, demote: bool) {
        if let Some(retained) = &mut self.retained {
            // A newly opened piece: the active one was already set aside.
            if let Some(previous) = self.loaded.replace(piece) {
                retained.keep(previous);
            }
            return;
        }
        if let Some(mut previous) = self.loaded.replace(piece) {
            // Preserve the authenticated indexes and hot blocks when lookups alternate between
            // pieces. Drop oversized buffers before retaining a piece.
            previous.rows.forget_oversized();
            if let Some(deletes) = &mut previous.deletes {
                deletes.forget_oversized();
            }
            if self.recent.len() == self.recent_limit {
                self.recent.pop_back();
            }
            self.recent.push_front(previous);
            if demote
                && self.recent_limit == DEEP_RECENT
                && let Some(cold) = self.recent.get_mut(ORDINARY_RECENT)
            {
                let index_bytes = size_of::<Loaded>()
                    + cold.rows.index_heap_bytes()
                    + cold.deletes.as_ref().map_or(0, FrozenRun::index_heap_bytes)
                    + cold.descriptor.first.capacity()
                    + cold.descriptor.last.capacity();
                if index_bytes > MAX_EXTRA_INDEX {
                    self.recent.remove(ORDINARY_RECENT);
                } else {
                    cold.rows.discard_decoded();
                    if let Some(deletes) = &mut cold.deletes {
                        deletes.discard_decoded();
                    }
                }
            }
        }
    }

    fn reuse(&mut self, position: usize) {
        let piece = self.recent.remove(position).expect("recent piece position");
        self.activate(piece, position >= ORDINARY_RECENT);
    }

    fn load(&mut self, descriptor: Leaf) -> io::Result<()> {
        if self
            .loaded
            .as_ref()
            .is_some_and(|s| s.descriptor.rows == descriptor.rows)
        {
            return Ok(());
        }
        if self.retained.is_some() {
            // The active piece is set aside before another opens, so the
            // level holds its budget and one active piece at most.
            if self.load_retained(&descriptor) {
                return Ok(());
            }
        } else if let Some(position) = self
            .recent
            .iter()
            .position(|s| s.descriptor.rows == descriptor.rows)
        {
            self.reuse(position);
            return Ok(());
        }
        let open = |link: Link| {
            FrozenRun::from_extent(self.file.clone(), link.at, link.at + link.len, link.root)
        };
        let mut rows = open(descriptor.rows)?;
        if rows.extent_bounds() != Some((descriptor.first.as_slice(), descriptor.last.as_slice())) {
            return Err(invalid("live piece key bounds differ"));
        }
        let mut deletes = descriptor.deleted.map(open).transpose()?;
        if self.retained.is_some() {
            rows.retain_every_block();
            if let Some(deletes) = &mut deletes {
                deletes.retain_every_block();
            }
        }
        self.activate(
            Loaded {
                descriptor,
                rows,
                deletes,
            },
            true,
        );
        Ok(())
    }

    /// Find the first leaf intersecting the chosen start bound, recording later
    /// siblings on the path for a range traversal. A descent from the root
    /// follows kept branches and reads only the nodes below them.
    fn descend(
        &mut self,
        mut link: Link,
        start: Bound<&[u8]>,
        reverse: bool,
        mut siblings: Option<&mut Vec<Link>>,
    ) -> io::Result<()> {
        let right_first = |split: &[u8]| match start {
            Bound::Included(key) => key >= split,
            Bound::Excluded(key) if reverse => key > split,
            Bound::Excluded(key) => key >= split,
            Bound::Unbounded => reverse,
        };
        let mut place = if Some(link) == self.root {
            Place::Root
        } else {
            Place::Untracked
        };
        for _ in 0..=index::HEIGHT {
            let (kept, right_first, left, right) = match self.memo.kept(place) {
                Some(at) => {
                    let branch = &self.memo.branches[at];
                    (
                        Some(at),
                        right_first(&branch.split),
                        branch.left,
                        branch.right,
                    )
                }
                None => match index::read(&self.file, link)? {
                    Node::Leaf(leaf) => return self.load(leaf),
                    Node::BulkRoot { .. } => return Err(invalid("nested bulk membership root")),
                    Node::Branch { split, left, right } => {
                        let right_first = right_first(&split);
                        (
                            self.memo.keep(place, split, left, right),
                            right_first,
                            left,
                            right,
                        )
                    }
                },
            };
            if right_first == reverse
                && let Some(siblings) = siblings.as_deref_mut()
            {
                if siblings.len() >= index::HEIGHT {
                    return Err(invalid("live level tree is too deep"));
                }
                siblings.push(if reverse { left } else { right });
            }
            link = if right_first { right } else { left };
            place = match kept {
                Some(at) => Place::Child(at, usize::from(right_first)),
                None => Place::Untracked,
            };
        }
        Err(invalid("live level tree is too deep"))
    }

    fn lookup(&mut self, key: &[u8]) -> io::Result<Option<Option<&[u8]>>> {
        let Some(root) = self.root else {
            return Ok(None);
        };
        if self
            .membership
            .as_ref()
            .is_some_and(|filter| !filter.may_contain(key))
        {
            return Ok(None);
        }
        let contains = |s: &Loaded| {
            s.descriptor.first.as_slice() <= key && key <= s.descriptor.last.as_slice()
        };
        if !self.only_piece && !self.loaded.as_ref().is_some_and(contains) {
            if self.retained.is_some() {
                if !self.reuse_retained(key) {
                    self.descend(root, Bound::Included(key), false, None)?;
                }
            } else if let Some(position) = self.recent.iter().position(contains) {
                self.reuse(position);
            } else {
                self.descend(root, Bound::Included(key), false, None)?;
            }
        }
        let shard = self.loaded.as_mut().unwrap();
        let Some(v) = shard.rows.get_ref(key)? else {
            return Ok(None);
        };
        if v.is_empty() && is_deleted(&mut shard.deletes, key)? {
            return Ok(Some(None));
        }
        Ok(Some(Some(v)))
    }
}

fn is_deleted(deletes: &mut Option<FrozenRun>, key: &[u8]) -> io::Result<bool> {
    match deletes {
        Some(run) => Ok(run.get_ref(key)?.is_some()),
        None => Ok(false),
    }
}

pub(super) fn get<'a>(
    levels: impl IntoIterator<Item = &'a mut Level>,
    delta: &'a Delta,
    key: &[u8],
) -> io::Result<Option<&'a [u8]>> {
    if let Some(change) = delta.get(key) {
        return Ok(change.as_deref());
    }
    for level in levels {
        if let Some(change) = level.lookup(key)? {
            return Ok(change);
        }
    }
    Ok(None)
}

struct Cursor {
    later: Vec<Link>,
    scan: Option<RunCursor>,
    pos: Option<(usize, u32)>,
    key: Vec<u8>,
    verify_membership: bool,
}

impl Cursor {
    fn start(
        level: &mut Level,
        lo: Bound<&[u8]>,
        hi: Bound<&[u8]>,
        rev: bool,
        verify_membership: bool,
    ) -> io::Result<Self> {
        let mut c = Self {
            later: Vec::new(),
            scan: None,
            pos: None,
            key: Vec::new(),
            verify_membership,
        };
        if let Some(root) = level.root {
            if !level.only_piece {
                level.descend(root, if rev { hi } else { lo }, rev, Some(&mut c.later))?;
            }
            c.scan = Some(RunCursor::new(
                &level.loaded.as_ref().unwrap().rows,
                lo,
                hi,
                rev,
            ));
            c.advance(level, lo, hi, rev)?;
        }
        Ok(c)
    }
    fn advance(
        &mut self,
        level: &mut Level,
        lo: Bound<&[u8]>,
        hi: Bound<&[u8]>,
        rev: bool,
    ) -> io::Result<()> {
        self.pos = None;
        loop {
            let Some(scan) = &mut self.scan else {
                return Ok(());
            };
            let shard = level.loaded.as_mut().unwrap();
            if let Some(row) = scan.next(&mut shard.rows, lo, hi)? {
                self.key.clear();
                self.key.extend_from_slice(shard.rows.cursor_row(row)?.0);
                if self.verify_membership
                    && level
                        .membership
                        .as_ref()
                        .is_some_and(|filter| !filter.may_contain(&self.key))
                {
                    return Err(invalid("bulk filter omits a stored key"));
                }
                self.pos = Some(row);
                return Ok(());
            }
            // Ascending/descending pieces are disjoint. The opposite bound
            // can terminate the scan before loading the next piece.
            let finished = if rev {
                match lo {
                    Bound::Included(k) | Bound::Excluded(k) => {
                        k >= shard.descriptor.first.as_slice()
                    }
                    Bound::Unbounded => false,
                }
            } else {
                match hi {
                    Bound::Included(k) | Bound::Excluded(k) => {
                        k <= shard.descriptor.last.as_slice()
                    }
                    Bound::Unbounded => false,
                }
            };
            let Some(next) = self.later.pop().filter(|_| !finished) else {
                self.scan = None;
                return Ok(());
            };
            level.descend(next, Bound::Unbounded, rev, Some(&mut self.later))?;
            self.scan = Some(RunCursor::new(
                &level.loaded.as_ref().unwrap().rows,
                lo,
                hi,
                rev,
            ));
        }
    }
    fn value<'a>(&self, level: &'a mut Level) -> io::Result<Option<&'a [u8]>> {
        let shard = level.loaded.as_mut().unwrap();
        let (key, value) = shard.rows.cursor_row(self.pos.unwrap())?;
        Ok(
            if value.is_empty() && is_deleted(&mut shard.deletes, key)? {
                None
            } else {
                Some(value)
            },
        )
    }
}

fn empty(lo: Bound<&[u8]>, hi: Bound<&[u8]>) -> bool {
    use Bound::*;
    match (lo, hi) {
        (Unbounded, _) | (_, Unbounded) => false,
        (Included(a), Included(b)) => a > b,
        (Included(a) | Excluded(a), Included(b) | Excluded(b)) => a >= b,
    }
}

/// Emit the newest operation for each key. The callback stops a limited scan
/// without advancing or decoding any later row.
fn merge(
    levels: &mut [&mut Level],
    delta: &Delta,
    lo: Bound<&[u8]>,
    hi: Bound<&[u8]>,
    rev: bool,
    verify_membership: bool,
    mut emit: impl FnMut(&[u8], Option<&[u8]>) -> io::Result<bool>,
) -> io::Result<()> {
    if empty(lo, hi) {
        return Ok(());
    }
    let mut cursors = levels
        .iter_mut()
        .map(|l| Cursor::start(l, lo, hi, rev, verify_membership))
        .collect::<io::Result<Vec<_>>>()?;
    let mut changes = delta.range::<[u8], _>((lo, hi));
    let mut take_change = || {
        if rev {
            changes.next_back()
        } else {
            changes.next()
        }
    };
    let mut change = take_change();
    let mut key = Vec::new();
    loop {
        let mut chosen = None;
        let mut smallest = change.map(|(k, _)| k.as_slice());
        for (i, cursor) in cursors.iter().enumerate() {
            if cursor.pos.is_some()
                && smallest.is_none_or(|other| {
                    let cmp = cursor.key.as_slice().cmp(other);
                    cmp == if rev {
                        Ordering::Greater
                    } else {
                        Ordering::Less
                    }
                })
            {
                chosen = Some(i);
                smallest = Some(&cursor.key);
            }
        }
        let Some(selected_key) = smallest else {
            return Ok(());
        };
        let value = match chosen {
            Some(i) => cursors[i].value(levels[i])?,
            None => change.unwrap().1.as_deref(),
        };
        if !emit(selected_key, value)? {
            return Ok(());
        }
        key.clear();
        key.extend_from_slice(selected_key);
        if change.is_some_and(|(k, _)| k == &key) {
            change = take_change();
        }
        for (level, cursor) in levels.iter_mut().zip(&mut cursors) {
            if cursor.pos.is_some() && cursor.key == key {
                cursor.advance(level, lo, hi, rev)?;
            }
        }
    }
}

pub(super) fn visit(
    levels: &mut [&mut Level],
    delta: &Delta,
    lo: Bound<&[u8]>,
    hi: Bound<&[u8]>,
    limit: usize,
    rev: bool,
    mut emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
) -> io::Result<usize> {
    if limit == 0 || empty(lo, hi) {
        return Ok(0);
    }
    if delta.is_empty()
        && let [one] = levels
        && one.only_piece
    {
        let shard = one.loaded.as_mut().unwrap();
        if shard.deletes.is_none() {
            return if rev {
                shard.rows.visit_reverse(lo, hi, limit, emit)
            } else {
                shard.rows.visit_forward(lo, hi, limit, emit)
            };
        }
    }
    let mut count = 0;
    merge(levels, delta, lo, hi, rev, false, |key, value| {
        if let Some(row) = value {
            emit(key, row)?;
            count += 1;
        }
        Ok(count < limit)
    })?;
    Ok(count)
}

/// The full merge visits keys in every input, including tombstones and values
/// shadowed by newer writes. Validate the Bloom bits on that same traversal.
pub(super) fn visit_verified(
    levels: &mut [&mut Level],
    delta: &Delta,
    mut emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
) -> io::Result<()> {
    if !levels.iter().any(|level| level.membership.is_some()) {
        return visit(
            levels,
            delta,
            Bound::Unbounded,
            Bound::Unbounded,
            usize::MAX,
            false,
            emit,
        )
        .map(|_| ());
    }
    merge(
        levels,
        delta,
        Bound::Unbounded,
        Bound::Unbounded,
        false,
        true,
        |key, value| {
            if let Some(value) = value {
                emit(key, value)?;
            }
            Ok(true)
        },
    )
}

type Buffered = (Vec<u8>, Option<Vec<u8>>);

fn flush_piece(
    file: &mut File,
    index: &mut index::Builder,
    rows: &mut Vec<Buffered>,
    codec: BlockCodec,
) -> io::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let at = file.stream_position()?;
    let root = write::write_rows(file, codec, |put| {
        for (key, value) in rows.iter() {
            put(key, value.as_deref().unwrap_or_default())?;
        }
        Ok(())
    })?;
    let end = file.stream_position()?;
    let data = Link {
        at,
        len: end - at,
        root,
    };
    let deleted = if rows.iter().any(|(_, v)| v.is_none()) {
        let root = write::write_rows(file, codec, |put| {
            for (key, v) in rows.iter() {
                if v.is_none() {
                    put(key, &[])?;
                }
            }
            Ok(())
        })?;
        Some(Link {
            at: end,
            len: file.stream_position()? - end,
            root,
        })
    } else {
        None
    };
    index.push(
        file,
        Leaf {
            first: rows.first().unwrap().0.clone(),
            last: rows.last().unwrap().0.clone(),
            rows: data,
            deleted,
        },
    )?;
    rows.clear();
    Ok(())
}

/// File synchronization and publication are owned by the manifest writer.
pub(super) fn write_level(
    file: &mut File,
    delta: &Delta,
    older: &mut [&mut Level],
    drop_tombstones: bool,
    codec: BlockCodec,
) -> io::Result<[u8; 32]> {
    write_pieces(file, delta, older, drop_tombstones, PIECE_TARGET, codec)
}

fn write_pieces(
    file: &mut File,
    delta: &Delta,
    older: &mut [&mut Level],
    drop_tombstones: bool,
    target: usize,
    codec: BlockCodec,
) -> io::Result<[u8; 32]> {
    if file.stream_position()? != 0 || file.metadata()?.len() != 0 {
        return Err(invalid("live level output must be empty"));
    }
    let mut rows = Vec::new();
    let mut size = 0;
    let mut index = index::Builder::default();
    // A full compaction may grow or shrink the immutable base substantially.
    // Count the actual survivors before allocating the replacement filter.
    let mut membership = None;
    if older.iter().any(|level| level.membership.is_some()) {
        let mut count = 0u64;
        merge(
            older,
            delta,
            Bound::Unbounded,
            Bound::Unbounded,
            false,
            true,
            |_, value| {
                if !drop_tombstones || value.is_some() {
                    count = count
                        .checked_add(1)
                        .ok_or_else(|| invalid("compacted row count overflow"))?;
                }
                Ok(true)
            },
        )?;
        if count != 0 {
            membership = Some(BulkFilter::for_rows(count)?);
        }
    }
    merge(
        older,
        delta,
        Bound::Unbounded,
        Bound::Unbounded,
        false,
        false,
        |key, value| {
            if value.is_none() && drop_tombstones {
                return Ok(true);
            }
            if let Some(filter) = &mut membership {
                filter.insert(key);
            }
            // Charge row metadata as well as payload bytes so tiny records cannot
            // overrun the shard buffer. One legal oversized row occupies its own shard.
            let bytes = 64 + key.len() + value.map_or(0, <[u8]>::len);
            if !rows.is_empty() && size + bytes > target {
                flush_piece(file, &mut index, &mut rows, codec)?;
                size = 0;
            }
            rows.push((key.to_vec(), value.map(<[u8]>::to_vec)));
            size += bytes;
            Ok(true)
        },
    )?;
    flush_piece(file, &mut index, &mut rows, codec)?;
    index.finish(file, membership.as_ref())
}

#[cfg(test)]
#[path = "live_levels_tests.rs"]
mod tests;

/// Stream sorted live rows into the normal piece and sparse-index format. At
/// most one piece and the logarithmic index-builder stack are resident.
pub(super) fn write_sorted(
    file: &mut File,
    source: impl IntoIterator<Item = io::Result<(Vec<u8>, Vec<u8>)>>,
    expected_filter_rows: Option<u64>,
    codec: BlockCodec,
) -> io::Result<([u8; 32], u64)> {
    let mut index = index::Builder::default();
    let mut membership = expected_filter_rows.map(BulkFilter::for_rows).transpose()?;
    let mut rows: Vec<Buffered> = Vec::new();
    let mut size = 0;
    let mut count = 0u64;
    for row in source {
        let (key, value) = row?;
        if expected_filter_rows.is_some_and(|limit| count >= limit) {
            return Err(invalid("filtered import exceeds expected row count"));
        }
        if key.len() > crate::MAX_KEY || value.len() > crate::MAX_VALUE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "row exceeds live storage limits",
            ));
        }
        // Check the join to the previous piece *before* we flush its rows.
        if rows.last().is_some_and(|last| key <= last.0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "bulk keys must strictly increase",
            ));
        }
        let charge = 64 + key.len() + value.len();
        if !rows.is_empty() && size + charge > PIECE_TARGET {
            flush_piece(file, &mut index, &mut rows, codec)?;
            size = 0;
        }
        if let Some(filter) = &mut membership {
            filter.insert(&key);
        }
        rows.push((key, Some(value)));
        size += charge;
        count = count
            .checked_add(1)
            .ok_or_else(|| invalid("bulk row count overflow"))?;
    }
    flush_piece(file, &mut index, &mut rows, codec)?;
    if expected_filter_rows.is_some_and(|expected| expected != count) {
        return Err(invalid("filtered import row count differs"));
    }
    Ok((index.finish(file, membership.as_ref())?, count))
}
