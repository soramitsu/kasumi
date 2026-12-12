//! Authenticated, immutable runs for the mutable store. The manifest supplies
//! levels in descending age order (newest first). Only a newly produced run and
//! its bounded merge inputs participate in a flush.
use crate::{
    BlockCodec, FrozenRun, invalid, live_bulk_filter::BulkFilter, live_merge::Delta,
    read::RunCursor,
};
use std::{
    cmp::Ordering,
    collections::VecDeque,
    fs::File,
    io::{self, Seek},
    ops::Bound,
    sync::Arc,
};

#[path = "live_levels_index.rs"]
mod index;
use index::{Leaf, Link, Node};

#[path = "live_levels_cache.rs"]
mod cache;
pub(crate) use cache::ReadCache;

#[path = "live_levels_filter.rs"]
mod filter;
use filter::PointProbe;
pub(super) use filter::{BlockFilters, WriterFilter};

/// Index nodes this thread has read from level files.
#[cfg(test)]
pub(crate) fn node_reads() -> usize {
    index::NODE_READS.with(std::cell::Cell::get)
}

const PIECE_TARGET: usize = 4 << 20;
const ORDINARY_RECENT: usize = 2;
const DEEP_RECENT: usize = ORDINARY_RECENT + 32;
const MAX_EXTRA_INDEX: usize = 512 << 10;
// Share the original five index slots' byte budget among more small directories.
const EXTRA_INDEX_BUDGET: usize = 5 * MAX_EXTRA_INDEX;
const MEMO_BRANCHES: usize = 1024;
const MEMO_KEY_BYTES: usize = 128 << 10;
const NOT_KEPT: u32 = u32::MAX;

struct Loaded {
    descriptor: Leaf,
    rows: FrozenRun,
    deletes: Option<FrozenRun>,
    misses: BlockFilters,
}

impl Loaded {
    fn candidate(&self, query: &mut PointProbe<'_>) -> Option<usize> {
        let id = self.rows.point_block(query.key())?;
        self.misses.may_contain(id, query).then_some(id)
    }

    fn index_bytes(&self) -> usize {
        size_of::<Self>()
            + self.misses.heap_bytes()
            + self.rows.index_heap_bytes()
            + self.deletes.as_ref().map_or(0, FrozenRun::index_heap_bytes)
            + self.descriptor.first.capacity()
            + self.descriptor.last.capacity()
    }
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

pub(super) struct Level {
    file: Arc<File>,
    root: Option<Link>,
    // Each piece embeds two block caches. Rotate pointers, not the caches.
    loaded: Option<Box<Loaded>>,
    only_piece: bool,
    recent_limit: usize,
    recent: VecDeque<Box<Loaded>>,
    extra_index_bytes: usize,
    membership: Option<BulkFilter>,
    pub(super) writer_filter: WriterFilter,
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
            extra_index_bytes: 0,
            membership,
            writer_filter: WriterFilter::default(),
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

    fn activate(&mut self, piece: Box<Loaded>, demote: bool) {
        let Some(mut previous) = self.loaded.replace(piece) else {
            return;
        };
        previous.rows.forget_oversized();
        if let Some(deletes) = &mut previous.deletes {
            deletes.forget_oversized();
        }
        if self.recent_limit != DEEP_RECENT {
            if self.recent.len() == self.recent_limit {
                self.recent.pop_back();
            }
            self.recent.push_front(previous);
            return;
        }

        self.recent.push_front(previous);
        if demote && let Some(cold) = self.recent.get_mut(ORDINARY_RECENT) {
            // Keep only the index behind the two warm pieces. A cache hit
            // within the warm prefix leaves the entire cold suffix intact.
            let bytes = cold.index_bytes();
            if bytes > MAX_EXTRA_INDEX {
                self.recent.remove(ORDINARY_RECENT);
                return;
            }
            cold.rows.discard_decoded();
            if let Some(deletes) = &mut cold.deletes {
                deletes.discard_decoded();
            }
            self.extra_index_bytes += bytes;
            while self.extra_index_bytes > EXTRA_INDEX_BUDGET || self.recent.len() > DEEP_RECENT {
                self.extra_index_bytes -= self.recent.pop_back().unwrap().index_bytes();
            }
        }
    }

    fn reuse(&mut self, position: usize) {
        let piece = self.recent.remove(position).expect("recent piece position");
        let cold = self.recent_limit == DEEP_RECENT && position >= ORDINARY_RECENT;
        if cold {
            self.extra_index_bytes -= piece.index_bytes();
        }
        self.activate(piece, cold);
    }

    fn load(&mut self, descriptor: Leaf) -> io::Result<()> {
        if self
            .loaded
            .as_ref()
            .is_some_and(|s| s.descriptor.rows == descriptor.rows)
        {
            return Ok(());
        }
        if let Some(position) = self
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
        let rows = open(descriptor.rows)?;
        if rows.extent_bounds() != Some((descriptor.first.as_slice(), descriptor.last.as_slice())) {
            return Err(invalid("live piece key bounds differ"));
        }
        let deletes = descriptor.deleted.map(open).transpose()?;
        self.activate(
            Box::new(Loaded {
                descriptor,
                rows,
                deletes,
                misses: BlockFilters::default(),
            }),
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

    fn may_contain(&self, query: &mut PointProbe<'_>) -> bool {
        self.writer_filter.may_contain(query)
            && self
                .membership
                .as_ref()
                .is_none_or(|filter| filter.may_contain(query.key()))
    }

    fn lookup_with_probe(
        &mut self,
        query: &mut PointProbe<'_>,
    ) -> io::Result<Option<Option<&[u8]>>> {
        let Some(root) = self.root else {
            return Ok(None);
        };
        if !self.may_contain(query) {
            return Ok(None);
        }
        let key = query.key();
        let contains = |s: &Loaded| {
            s.descriptor.first.as_slice() <= key && key <= s.descriptor.last.as_slice()
        };
        let learn = self.membership.is_none() && self.writer_filter.is_empty();
        let mut candidate = None;
        if !self.only_piece && !self.loaded.as_deref().is_some_and(contains) {
            if let Some(position) = self.recent.iter().position(|s| contains(s)) {
                // An index-only miss should not evict a warm decoded piece.
                // Keep the block number to avoid searching the directory twice.
                if learn {
                    candidate = self.recent[position].candidate(query);
                    if candidate.is_none() {
                        return Ok(None);
                    }
                }
                self.reuse(position);
            } else {
                self.descend(root, Bound::Included(key), false, None)?;
            }
        }
        let shard = self.loaded.as_mut().unwrap();
        let found = if learn {
            let Some(id) = candidate.or_else(|| shard.candidate(query)) else {
                return Ok(None);
            };
            shard.rows.get_with_filters(id, key, &mut shard.misses)?
        } else {
            shard.rows.get_ref(key)?
        };
        let Some(v) = found else {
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
    let mut query = PointProbe::new(key);
    for level in levels {
        if let Some(change) = level.lookup_with_probe(&mut query)? {
            return Ok(change);
        }
    }
    Ok(None)
}

struct Cursor {
    later: Vec<Link>,
    scan: Option<RunCursor>,
    pos: Option<(usize, u16)>,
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
            if let Some((row, key)) = scan.next(&mut shard.rows, lo, hi)? {
                self.key.clear();
                self.key.extend_from_slice(key);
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

type Change<'a> = (&'a Vec<u8>, &'a Option<Vec<u8>>);

/// Call after checking for inverted or empty bounds, which a BTreeMap
/// range can reject. Neither direction needs to collect the matching keys.
fn ordered_changes<'a>(
    delta: &'a Delta,
    lo: Bound<&[u8]>,
    hi: Bound<&[u8]>,
    rev: bool,
) -> impl Iterator<Item = Change<'a>> {
    let mut changes = delta.range::<[u8], _>((lo, hi));
    std::iter::from_fn(move || {
        if rev {
            changes.next_back()
        } else {
            changes.next()
        }
    })
}

/// Merge the bounded, ordered changes with the immutable levels. The
/// callback stops a limited scan without advancing or decoding another row.
fn merge<'a>(
    levels: &mut [&mut Level],
    mut changes: impl Iterator<Item = Change<'a>>,
    lo: Bound<&[u8]>,
    hi: Bound<&[u8]>,
    rev: bool,
    verify_membership: bool,
    mut emit: impl FnMut(&[u8], Option<&[u8]>) -> io::Result<bool>,
) -> io::Result<()> {
    if empty(lo, hi) {
        return Ok(());
    }
    // One bit per immutable level. The delta competes separately, so even
    // a full manifest can advance every version of a key in one pass.
    if levels.len() > u64::BITS as usize {
        return Err(invalid("too many levels for a live merge"));
    }
    let mut cursors = levels
        .iter_mut()
        .map(|l| Cursor::start(l, lo, hi, rev, verify_membership))
        .collect::<io::Result<Vec<_>>>()?;
    let mut change = changes.next();
    let before = if rev {
        Ordering::Greater
    } else {
        Ordering::Less
    };
    loop {
        let mut chosen = None;
        let mut advance = 0u64;
        let mut smallest = change.map(|(k, _)| k.as_slice());
        for (i, cursor) in cursors.iter().enumerate() {
            if cursor.pos.is_none() {
                continue;
            }
            let order = smallest.map_or(before, |other| cursor.key.as_slice().cmp(other));
            if order == before {
                chosen = Some(i);
                smallest = Some(&cursor.key);
                advance = 1 << i;
            } else if order == Ordering::Equal {
                // The first source is newest. Skip its older copies too.
                advance |= 1 << i;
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
        if chosen.is_none() {
            change = changes.next();
        }
        while advance != 0 {
            let i = advance.trailing_zeros() as usize;
            advance &= advance - 1;
            cursors[i].advance(levels[i], lo, hi, rev)?;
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
    emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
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
    let changes = ordered_changes(delta, lo, hi, rev);
    visit_changes(levels, changes, lo, hi, limit, rev, emit)
}

/// Merge staged updates with the committed delta before consulting the
/// levels. Only the next entry from each delta needs to be held. A staged
/// deletion must still reach the level merge to suppress an older value.
#[expect(
    clippy::too_many_arguments,
    reason = "same scan as visit with a second delta"
)]
pub(super) fn visit_overlay(
    levels: &mut [&mut Level],
    delta: &Delta,
    overlay: &Delta,
    lo: Bound<&[u8]>,
    hi: Bound<&[u8]>,
    limit: usize,
    rev: bool,
    emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
) -> io::Result<usize> {
    if overlay.is_empty() {
        return visit(levels, delta, lo, hi, limit, rev, emit);
    }
    if delta.is_empty() {
        return visit(levels, overlay, lo, hi, limit, rev, emit);
    }
    if limit == 0 || empty(lo, hi) {
        return Ok(0);
    }
    let mut older = ordered_changes(delta, lo, hi, rev).peekable();
    let mut newer = ordered_changes(overlay, lo, hi, rev).peekable();
    let before = if rev {
        Ordering::Greater
    } else {
        Ordering::Less
    };
    let changes = std::iter::from_fn(move || {
        let Some((a, _)) = older.peek() else {
            return newer.next();
        };
        let Some((b, _)) = newer.peek() else {
            return older.next();
        };
        let order = a.cmp(b);
        if order == before {
            return older.next();
        }
        if order == Ordering::Equal {
            older.next();
        }
        newer.next()
    });
    visit_changes(levels, changes, lo, hi, limit, rev, emit)
}

fn visit_changes<'a>(
    levels: &mut [&mut Level],
    changes: impl Iterator<Item = Change<'a>>,
    lo: Bound<&[u8]>,
    hi: Bound<&[u8]>,
    limit: usize,
    rev: bool,
    mut emit: impl FnMut(&[u8], &[u8]) -> io::Result<()>,
) -> io::Result<usize> {
    let mut count = 0;
    merge(levels, changes, lo, hi, rev, false, |key, value| {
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
        delta.iter(),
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

#[path = "live_levels_piece.rs"]
mod piece;

/// File synchronization and publication are owned by the manifest writer.
pub(super) fn write_level(
    file: &mut File,
    delta: &Delta,
    older: &mut [&mut Level],
    drop_tombstones: bool,
    codec: BlockCodec,
    filter: &mut WriterFilter,
) -> io::Result<[u8; 32]> {
    write_pieces(
        file,
        delta,
        older,
        drop_tombstones,
        PIECE_TARGET,
        codec,
        filter,
    )
}

fn write_pieces(
    file: &mut File,
    delta: &Delta,
    older: &mut [&mut Level],
    drop_tombstones: bool,
    target: usize,
    codec: BlockCodec,
    writer_filter: &mut WriterFilter,
) -> io::Result<[u8; 32]> {
    if file.stream_position()? != 0 || file.metadata()?.len() != 0 {
        return Err(invalid("live level output must be empty"));
    }
    let mut pieces = piece::PieceWriter::new(file, target, codec);
    // A full compaction may grow or shrink the immutable base substantially.
    // Count the actual survivors before allocating the replacement filter.
    let mut membership = None;
    if older.iter().any(|level| level.membership.is_some()) {
        let mut count = 0u64;
        merge(
            older,
            delta.iter(),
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
        delta.iter(),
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
            pieces.push(key, value)?;
            writer_filter.insert(key);
            Ok(true)
        },
    )?;
    pieces.finish(membership.as_ref())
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
    let mut pieces = piece::PieceWriter::new(file, PIECE_TARGET, codec);
    let mut membership = expected_filter_rows.map(BulkFilter::for_rows).transpose()?;
    let mut count = 0u64;
    for row in source {
        let (key, value) = row?;
        if expected_filter_rows.is_some_and(|limit| count >= limit) {
            return Err(invalid("filtered import exceeds expected row count"));
        }
        pieces.push(&key, Some(&value))?;
        if let Some(filter) = &mut membership {
            filter.insert(&key);
        }
        count = count
            .checked_add(1)
            .ok_or_else(|| invalid("bulk row count overflow"))?;
    }
    if expected_filter_rows.is_some_and(|expected| expected != count) {
        return Err(invalid("filtered import row count differs"));
    }
    Ok((pieces.finish(membership.as_ref())?, count))
}
