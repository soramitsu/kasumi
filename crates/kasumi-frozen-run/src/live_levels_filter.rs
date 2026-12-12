//! A writer sees every key of a new ordinary level, including tombstones.
//! Keep a bounded negative lookup shortcut for that handle only. Unlike a
//! bulk filter, this never becomes part of the on-disk tree or its digest.
use super::Level;
use std::hash::{DefaultHasher, Hasher};

// Partition the sorted output by key count. This keeps the false positive
// rate independent of the compression ratio without a second merge to count
// survivors. Each partition holds 24 KiB of bits and one key (at most 4 KiB).
const ROWS: usize = 16_384;
const WORDS: usize = ROWS * 12 / u64::BITS as usize;
const MAX_PARTS: usize = 2048;

struct Part {
    first: Box<[u8]>,
    words: Box<[u64]>,
}

// One word per probe. Use the high half to choose a word and five disjoint
// six-bit fields in the low half to choose bits within it.
fn probe(key: &[u8]) -> (usize, u64) {
    let mut hasher = DefaultHasher::new();
    hasher.write(key);
    let hash = hasher.finish();
    let word = (hash >> 32) as usize;
    let mut mask = 0;
    for shift in [0, 6, 12, 18, 24] {
        mask |= 1 << ((hash >> shift) & 63);
    }
    (word, mask)
}

// Writer and learned filters have different sizes but use the same hash.
// Compute it only if a level has bits for this key.
pub(super) struct PointProbe<'a> {
    key: &'a [u8],
    bits: Option<(usize, u64)>,
}

#[cfg(test)]
std::thread_local! {
    pub(super) static POINT_HASHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl<'a> PointProbe<'a> {
    pub(super) fn new(key: &'a [u8]) -> Self {
        Self { key, bits: None }
    }

    pub(super) fn key(&self) -> &'a [u8] {
        self.key
    }

    fn matches(&mut self, words: &[u64]) -> bool {
        let (word, mask) = *self.bits.get_or_insert_with(|| {
            #[cfg(test)]
            POINT_HASHES.with(|count| count.set(count.get() + 1));
            probe(self.key)
        });
        words[word % words.len()] & mask == mask
    }
}

#[derive(Default)]
pub(crate) struct WriterFilter {
    parts: Vec<Part>,
    remaining: usize,
    // At capacity, keys from here on must always take the ordinary path.
    uncovered: Option<Box<[u8]>>,
}

impl WriterFilter {
    pub(crate) fn for_merge(levels: &mut [Level], take: usize) -> Self {
        let (retiring, retained) = levels.split_at_mut(take);
        // The merge scans these levels, never point-reads them. Release the
        // outgoing bits first to keep construction within the same limit.
        for level in retiring {
            level.writer_filter = Self::default();
        }
        let used: usize = retained.iter().map(|l| l.writer_filter.parts.len()).sum();
        // Each carry can be followed by successively smaller levels. Give
        // each at most half of what remains, rounded up for the final slot.
        Self::with_limit((MAX_PARTS - used).div_ceil(2))
    }

    fn with_limit(parts: usize) -> Self {
        Self {
            remaining: parts * ROWS,
            ..Self::default()
        }
    }

    pub(super) fn insert(&mut self, key: &[u8]) {
        if self.remaining == 0 {
            if !self.parts.is_empty() && self.uncovered.is_none() {
                self.uncovered = Some(key.into());
            }
            return;
        }
        if self.remaining.is_multiple_of(ROWS) {
            self.parts.push(Part {
                first: key.into(),
                words: vec![0; WORDS].into_boxed_slice(),
            });
        }
        let (word, mask) = probe(key);
        self.parts.last_mut().unwrap().words[word % WORDS] |= mask;
        self.remaining -= 1;
    }

    pub(super) fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub(super) fn may_contain(&self, query: &mut PointProbe<'_>) -> bool {
        let key = query.key;
        if self.parts.is_empty() || self.uncovered.as_deref().is_some_and(|end| key >= end) {
            return true;
        }
        let at = self.parts.partition_point(|part| &*part.first <= key);
        if at == 0 {
            return false;
        }
        query.matches(&self.parts[at - 1].words)
    }
}

// Old levels have no writer filter after a restart. Learn only from
// repeated misses in authenticated blocks, with no scan on open. The
// directory owns the block numbering, so the filters leave with the piece.
const BLOCK_WORDS: usize = 16;
type Bits = [u64; BLOCK_WORDS];

#[derive(Default)]
pub(crate) struct BlockFilters {
    seen: u128,
    bits: Box<[Option<Box<Bits>>]>,
    built: usize,
}

impl BlockFilters {
    pub(super) fn heap_bytes(&self) -> usize {
        size_of_val(&*self.bits) + self.built * size_of::<Bits>()
    }

    pub(super) fn may_contain(&self, id: usize, query: &mut PointProbe<'_>) -> bool {
        let Some(Some(bits)) = self.bits.get(id) else {
            return true;
        };
        query.matches(bits.as_ref())
    }

    pub(crate) fn miss<'a>(
        &mut self,
        id: usize,
        blocks: usize,
        keys: impl ExactSizeIterator<Item = &'a [u8]>,
    ) {
        // Dense blocks would saturate this small filter. Decline them
        // and any block outside the first 128 slots of a piece.
        if id >= u128::BITS as usize || keys.len() > 128 {
            return;
        }
        let flag = 1 << id;
        if self.seen & flag == 0 {
            self.seen |= flag;
            return;
        }
        if self.bits.is_empty() {
            self.bits = vec![None; blocks.min(u128::BITS as usize)].into_boxed_slice();
        }
        if self.bits[id].is_none() {
            let mut bits = Box::new([0; BLOCK_WORDS]);
            for key in keys {
                let (word, mask) = probe(key);
                bits[word % BLOCK_WORDS] |= mask;
            }
            self.bits[id] = Some(bits);
            self.built += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_filters_learn_once_per_eligible_block_and_keep_every_key() {
        let mut filters = BlockFilters::default();
        let keys: Vec<_> = (0..129u16).map(|i| (2 * i).to_be_bytes()).collect();
        let rows = || keys.iter().map(|k| k.as_slice());
        for _ in 0..2 {
            filters.miss(128, 200, rows().take(128));
            filters.miss(0, 200, rows());
        }
        filters.miss(127, 200, rows().take(128));
        assert_eq!(filters.heap_bytes(), 0);
        let charge = 128 * size_of::<Option<Box<Bits>>>() + size_of::<Bits>();
        for _ in 0..2 {
            filters.miss(127, 200, rows().take(128));
            assert_eq!(filters.heap_bytes(), charge);
        }
        for key in rows().take(128) {
            assert!(filters.may_contain(127, &mut PointProbe::new(key)));
        }
        let gap = (0..128u16)
            .map(|i| (2 * i + 1).to_be_bytes())
            .find(|k| !filters.may_contain(127, &mut PointProbe::new(k)))
            .unwrap();
        for id in [0, 1, 128] {
            assert!(filters.may_contain(id, &mut PointProbe::new(&gap)));
        }
    }

    #[test]
    fn partition_boundaries_and_the_unfiltered_suffix_never_hide_keys() {
        let mut filter = WriterFilter::with_limit(2);
        let key = |i: usize| (2 * i).to_be_bytes();
        for i in 0..2 * ROWS + 3 {
            filter.insert(&key(i));
        }
        assert_eq!(filter.parts.len(), 2);
        assert_eq!(filter.uncovered.as_deref(), Some(key(2 * ROWS).as_slice()));
        let may_contain = |k: &[u8]| filter.may_contain(&mut PointProbe::new(k));
        for i in 0..2 * ROWS + 3 {
            assert!(may_contain(&key(i)), "missing row {i}");
        }
        assert!(may_contain(&[255; crate::MAX_KEY]));
        // The filter should usually reject keys between adjacent rows.
        let skipped = (0..2 * ROWS)
            .filter(|i| !may_contain(&(2 * i + 1).to_be_bytes()))
            .count();
        assert!(skipped > 2 * ROWS * 9 / 10);

        let mut disabled = WriterFilter::with_limit(0);
        disabled.insert(b"");
        assert!(disabled.may_contain(&mut PointProbe::new(b"")));
        assert!(disabled.may_contain(&mut PointProbe::new(b"other")));
    }
}
