//! Count a selective set of candidates against a small scalar dictionary.
use super::{
    FieldIndex, IdSet, Posting, QueryCancellation, Result, endpoint, histogram, lookup, short_key,
};
use crate::{QueryMemory, QueryWorkspace, workspace};
use kasumi_types::ErrorCode;
use std::iter::Peekable;
use std::ops::Bound;
use std::sync::Arc;

#[cfg(all(test, feature = "makoto-counts"))]
mod bin_plans;
mod cursor;
#[cfg(all(test, feature = "makoto-counts"))]
mod cursor_queries;
#[cfg(all(test, feature = "makoto-counts"))]
mod cursor_runs;
mod eligibility;
#[cfg(all(test, feature = "makoto-counts"))]
mod key_bench;
#[cfg(all(test, feature = "makoto-counts"))]
mod matched;
mod offset;
mod residual;
#[cfg(all(test, feature = "makoto-counts"))]
mod short;
mod tiny;
#[cfg(all(test, feature = "makoto-counts"))]
mod word_queries;
mod words;

// Each tree walk uses a single implementation. Only paired test builds can
// select the Rust reference when the Makoto feature is enabled.
const USE_RUST: bool = !cfg!(feature = "makoto-counts");

pub(super) const MAX_VALUES: usize = 8;

pub(super) fn cost(values: usize, n: usize, universe: usize) -> Option<usize> {
    super::classification(values, n, universe)
}

/// Estimate the work with (D + 1) / 2 probes per ID for D equally likely
/// values, each probe searching a posting of average size. Consecutive hits
/// on the same value take just one probe.
#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_classification(values: usize, n: usize, universe: usize) -> Option<usize> {
    if !(1..=MAX_VALUES).contains(&values) || n > universe || values > universe {
        return None;
    }
    let probe = super::rust_bits(universe.div_ceil(values));
    let per_id = ((values + 1) * probe).div_ceil(2);
    Some(values.saturating_add(n.saturating_mul(per_id)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Allowance {
    Reject,
    Accept,
    CheckShape,
}

#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_allowance(values: usize, cost: usize, cutoff: usize) -> Allowance {
    if cost == 0 || cost < values {
        Allowance::Reject
    } else if cost <= cutoff {
        Allowance::Accept
    } else if values + (cost - values).div_ceil(2) <= cutoff {
        // The dictionary setup retains its full cost when probes fit in words.
        Allowance::CheckShape
    } else {
        Allowance::Reject
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Endpoint {
    Mismatch,
    Fits,
    CheckPrefix,
}

#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_endpoint(width: usize, other: usize) -> Endpoint {
    if width != other {
        Endpoint::Mismatch
    } else if width <= 16 {
        Endpoint::Fits
    } else {
        Endpoint::CheckPrefix
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lookup {
    Tiny,
    FixedTiny,
    Inspect,
    Short,
}

#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_lookup(first: usize, lo: usize, hi: usize, total: usize) -> Lookup {
    match first {
        4..=7 if lo == first && hi == first => Lookup::FixedTiny,
        0..=7 => Lookup::Tiny,
        8.. if total >= 64 => Lookup::Inspect,
        _ => Lookup::Short,
    }
}

#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_short_key(width: usize) -> bool {
    (8..=16).contains(&width)
}

/// Discount fixed-width endpoints likely to fit one or two word comparisons.
/// A long key counts only when the endpoints also agree up to its final word.
pub(super) fn likely_packed_ids(candidates: &IdSet, universe: &IdSet) -> bool {
    let Some(first) = candidates.get_min() else {
        return false;
    };
    let len = first.len();
    [candidates.get_max(), universe.get_min(), universe.get_max()]
        .into_iter()
        .all(|end| {
            end.is_some_and(|key| match endpoint(len, key.len()) {
                Endpoint::Mismatch => false,
                Endpoint::Fits => true,
                Endpoint::CheckPrefix => key.as_bytes().starts_with(&first.as_bytes()[..len - 8]),
            })
        })
}

/// Counts in dictionary order for a scalar field admitted by `cost`. Ignore
/// candidates absent from every posting unless the caller knows they come
/// from the same complete resident universe as this scalar dictionary.
pub(super) fn counts<W: QueryWorkspace>(
    field: &FieldIndex,
    candidates: &IdSet,
    resident_universe: Option<usize>,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<[usize; MAX_VALUES]> {
    cancellation.check()?;
    let mut counts = [0; MAX_VALUES];
    let Some((_, first)) = field.entries.get_min() else {
        return Ok(counts);
    };
    let mut slots = [(first, 0); MAX_VALUES];
    let postings = &mut slots[..field.entries.len()];
    for (ordinal, (slot, posting)) in postings.iter_mut().zip(field.entries.values()).enumerate() {
        if matches!(posting, Posting::Many(ids) if ids.ptr_eq(candidates)) {
            counts[ordinal] = candidates.len();
            return Ok(counts);
        }
        *slot = (posting, ordinal);
    }
    let mut ids = candidates.iter().peekable();
    count_prefix(
        candidates.len(),
        &mut ids,
        postings,
        &mut counts,
        cancellation,
        memory,
    )?;
    count_tail(
        ids,
        || (candidates.get_min().unwrap(), candidates.get_max().unwrap()),
        candidates.len(),
        postings,
        resident_universe,
        &mut counts,
        cancellation,
    )?;
    Ok(counts)
}

fn count_prefix<'a, W: QueryWorkspace>(
    total: usize,
    ids: &mut Peekable<impl Iterator<Item = &'a Arc<str>>>,
    postings: &[(&Posting, usize)],
    counts: &mut [usize; MAX_VALUES],
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<()> {
    // A nearby run of candidates from one group can be verified with a
    // forward cursor, avoiding a fresh search from the root for each ID.
    // Amortize the extra cursor over at least 64 candidates. If the group
    // holds at most 16 entries per candidate, probing twice that average
    // spacing costs at most 32 advances before the ordinary lookup resumes.
    if cursor::eligible(total)
        && let Some(&start) = ids.peek()
        && let Some((group, ordinal)) = postings.iter().find_map(|&(posting, ordinal)| {
            let Posting::Many(group) = posting else {
                return None;
            };
            (cursor::posting(group.len(), total)
                && group
                    .get(start)
                    .is_some_and(|owner| Arc::ptr_eq(owner, start)))
            .then_some((group, ordinal))
        })
    {
        let run = shared_prefix(group, start, ids, total, cancellation, memory)?;
        histogram::prefix(&mut counts[ordinal], run);
    }
    Ok(())
}

/// Consume each verified run independently, then classify both disjoint tails
/// in document order to reuse the group dictionary and nearby tree branches.
pub(super) fn pair_counts<W: QueryWorkspace>(
    field: &FieldIndex,
    left: &IdSet,
    right: &IdSet,
    universe: usize,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<Option<[usize; MAX_VALUES]>> {
    if !cursor::pair(left.len(), right.len()) {
        return Ok(None);
    }
    let Some((_, first)) = field.entries.get_min() else {
        return Ok(None);
    };
    let mut slots = [(first, 0); MAX_VALUES];
    let postings = &mut slots[..field.entries.len()];
    for (ordinal, (slot, posting)) in postings.iter_mut().zip(field.entries.values()).enumerate() {
        if matches!(posting, Posting::Many(ids) if ids.ptr_eq(left) || ids.ptr_eq(right)) {
            return Ok(None);
        }
        *slot = (posting, ordinal);
    }
    memory.scope(|memory| {
        let extra = workspace::imbl_iterator_bytes()?;
        if let Err(error) = memory.reserve(extra) {
            cancellation.check()?;
            return if error.code == ErrorCode::ResourceExhausted {
                Ok((None, 0))
            } else {
                Err(error)
            };
        }
        let mut a = left.iter().peekable();
        let mut b = right.iter().peekable();
        let mut counts = [0; MAX_VALUES];
        count_prefix(
            left.len(),
            &mut a,
            postings,
            &mut counts,
            cancellation,
            memory,
        )?;
        count_prefix(
            right.len(),
            &mut b,
            postings,
            &mut counts,
            cancellation,
            memory,
        )?;
        let ids = std::iter::from_fn(|| match (a.peek(), b.peek()) {
            (Some(x), Some(y)) if x < y => a.next(),
            (Some(_), None) => a.next(),
            _ => b.next(),
        });
        count_tail(
            ids.peekable(),
            || {
                // Extrema of the union bound every comparison in both tails.
                (
                    left.get_min().unwrap().min(right.get_min().unwrap()),
                    left.get_max().unwrap().max(right.get_max().unwrap()),
                )
            },
            left.len() + right.len(),
            postings,
            Some(universe),
            &mut counts,
            cancellation,
        )?;
        Ok((Some(counts), 0))
    })
}

/// Both one posting and a merged pair use this exact scalar partition and
/// key-width proof. Inspect the full posting extrema only if a tail survives.
fn count_tail<'a>(
    ids: Peekable<impl Iterator<Item = &'a Arc<str>>>,
    endpoints: impl FnOnce() -> (&'a Arc<str>, &'a Arc<str>),
    total: usize,
    postings: &mut [(&Posting, usize)],
    resident_universe: Option<usize>,
    counts: &mut [usize; MAX_VALUES],
    cancellation: &QueryCancellation,
) -> Result<()> {
    #[cfg(all(test, feature = "makoto-counts"))]
    if crate::paired_bench::Counts.use_rust() {
        return count_tail_with::<true, true, true, true>(
            ids,
            endpoints,
            total,
            postings,
            resident_universe,
            counts,
            cancellation,
        );
    }
    #[cfg(all(test, feature = "makoto-counts"))]
    if crate::paired_bench::CountEligibility.use_rust() {
        return count_tail_with::<false, true, false, false>(
            ids,
            endpoints,
            total,
            postings,
            resident_universe,
            counts,
            cancellation,
        );
    }
    #[cfg(all(test, feature = "makoto-counts"))]
    if crate::paired_bench::CountTiny.use_rust() {
        return count_tail_with::<false, false, true, false>(
            ids,
            endpoints,
            total,
            postings,
            resident_universe,
            counts,
            cancellation,
        );
    }
    #[cfg(all(test, feature = "makoto-counts"))]
    if crate::paired_bench::CountShort.use_rust() {
        return count_tail_with::<false, false, false, true>(
            ids,
            endpoints,
            total,
            postings,
            resident_universe,
            counts,
            cancellation,
        );
    }
    count_tail_with::<USE_RUST, USE_RUST, USE_RUST, USE_RUST>(
        ids,
        endpoints,
        total,
        postings,
        resident_universe,
        counts,
        cancellation,
    )
}

fn count_tail_with<
    'a,
    const RUST: bool,
    const RUST_ELIGIBILITY: bool,
    const RUST_TINY: bool,
    const RUST_SHORT: bool,
>(
    mut ids: Peekable<impl Iterator<Item = &'a Arc<str>>>,
    endpoints: impl FnOnce() -> (&'a Arc<str>, &'a Arc<str>),
    total: usize,
    postings: &mut [(&Posting, usize)],
    resident_universe: Option<usize>,
    counts: &mut [usize; MAX_VALUES],
    cancellation: &QueryCancellation,
) -> Result<()> {
    let Some(first) = ids.peek() else {
        return Ok(());
    };
    // Scalar postings are disjoint. If they cover every resident ID, a
    // resident candidate missing from the first D-1 must be in the last.
    // Check the stack references after the cursor, which may finish the job.
    let residual = residual::last(
        resident_universe,
        postings.iter().map(|(posting, _)| posting.len()),
    );
    let (lo, hi) = endpoints();
    match lookup(first.len(), lo.len(), hi.len(), total) {
        Lookup::FixedTiny => {
            count_fixed_tiny::<RUST, RUST_TINY>(
                first.len(),
                ids,
                postings,
                residual,
                counts,
                cancellation,
            )?;
        }
        Lookup::Tiny => count_remaining(
            ids,
            postings,
            residual,
            counts,
            cancellation,
            TinyId::<RUST, RUST_TINY>::new,
        )?,
        Lookup::Inspect if let Some(offset) = shared_interval_offset(lo, hi, postings) => {
            // Within a certified prefix, a fixed-width suffix of exactly
            // one word identifies the whole string, including zero bytes.
            let width = offset + 8;
            if eligibility::exact::<RUST_ELIGIBILITY>(first.len(), width) {
                count_remaining(ids, postings, residual, counts, cancellation, |text| {
                    SuffixId::<RUST, RUST_ELIGIBILITY>::new(text, width)
                })?;
            } else {
                count_remaining(ids, postings, residual, counts, cancellation, |text| {
                    PrefixId::<RUST, RUST_ELIGIBILITY>::new(text, offset)
                })?;
            }
        }
        Lookup::Inspect | Lookup::Short => {
            count_remaining(
                ids,
                postings,
                residual,
                counts,
                cancellation,
                ShortId::<RUST, RUST_SHORT>::new,
            )?;
        }
    }
    Ok(())
}

fn count_remaining<'a, K: equivalent::Comparable<Arc<str>>>(
    ids: impl Iterator<Item = &'a Arc<str>>,
    postings: &mut [(&Posting, usize)],
    residual: Option<usize>,
    counts: &mut [usize; MAX_VALUES],
    cancellation: &QueryCancellation,
    pack: impl Fn(&'a str) -> Option<K>,
) -> Result<()> {
    let hit_bin = histogram::hits();
    let decisions = residual::Selection::new();
    let probes = decisions.probes(residual, postings.len());
    for id in ids {
        cancellation.check()?;
        let key = pack(id);
        let hit = postings[..probes]
            .iter()
            .position(|(posting, _)| match (&key, posting) {
                (Some(key), Posting::Many(ids)) => ids.contains(key),
                _ => posting.contains(id),
            });
        if let Some(hit) = decisions.resolve(hit, residual) {
            hit_bin(&mut counts[postings[hit].1]);
            postings.swap(0, hit);
        }
    }
    Ok(())
}

#[inline(never)]
fn count_fixed_tiny<'a, const RUST: bool, const RUST_TINY: bool>(
    width: usize,
    ids: impl Iterator<Item = &'a Arc<str>>,
    postings: &mut [(&Posting, usize)],
    residual: Option<usize>,
    counts: &mut [usize; MAX_VALUES],
    cancellation: &QueryCancellation,
) -> Result<()> {
    match width {
        4 => count_remaining(
            ids,
            postings,
            residual,
            counts,
            cancellation,
            FixedTiny::<4, RUST, RUST_TINY>::new,
        ),
        5 => count_remaining(
            ids,
            postings,
            residual,
            counts,
            cancellation,
            FixedTiny::<5, RUST, RUST_TINY>::new,
        ),
        6 => count_remaining(
            ids,
            postings,
            residual,
            counts,
            cancellation,
            FixedTiny::<6, RUST, RUST_TINY>::new,
        ),
        7 => count_remaining(
            ids,
            postings,
            residual,
            counts,
            cancellation,
            FixedTiny::<7, RUST, RUST_TINY>::new,
        ),
        _ => unreachable!("fixed tiny search requires four through seven bytes"),
    }
}

// Choose a fixed width once per run of tiny keys. The compiler can use
// constant offsets at every search level. An owner of another width still
// uses the complete bytewise string order.
struct FixedTiny<'a, const N: usize, const RUST: bool, const RUST_TINY: bool = RUST>(
    TinyId<'a, RUST, RUST_TINY>,
);

impl<'a, const N: usize, const RUST: bool, const RUST_TINY: bool>
    FixedTiny<'a, N, RUST, RUST_TINY>
{
    fn new(text: &'a str) -> Option<Self> {
        // Different interior widths keep the general tiny-key encoding.
        TinyId::<RUST, RUST_TINY>::new(text).map(Self)
    }
}

impl<const N: usize, const RUST: bool, const RUST_TINY: bool> equivalent::Equivalent<Arc<str>>
    for FixedTiny<'_, N, RUST, RUST_TINY>
{
    fn equivalent(&self, key: &Arc<str>) -> bool {
        self.0.equivalent(key)
    }
}

impl<const N: usize, const RUST: bool, const RUST_TINY: bool> equivalent::Comparable<Arc<str>>
    for FixedTiny<'_, N, RUST, RUST_TINY>
{
    #[inline]
    fn compare(&self, key: &Arc<str>) -> std::cmp::Ordering {
        if tiny::fixed::<RUST_TINY>(self.0.text.len(), key.len(), N) {
            let bytes = <&[u8; N]>::try_from(key.as_bytes()).unwrap();
            // Match TinyId::word. Overlap is intentional: together these
            // two loads cover every byte for N = 4, 5, 6 and 7.
            let first = u32::from_be_bytes(*bytes.first_chunk().unwrap());
            let last = u32::from_be_bytes(*bytes.last_chunk().unwrap());
            words::word::<RUST>(self.0.word, words::join::<RUST>(first, last))
        } else {
            self.0.compare(key)
        }
    }
}

// Equal-length tiny IDs fit in one word. For four to seven bytes the
// first and last four-byte chunks overlap and cover every byte.
struct TinyId<'a, const RUST: bool, const RUST_TINY: bool = RUST> {
    text: &'a str,
    word: u64,
}

impl<'a, const RUST: bool, const RUST_TINY: bool> TinyId<'a, RUST, RUST_TINY> {
    fn new(text: &'a str) -> Option<Self> {
        tiny::admit::<RUST_TINY>(text.len()).then(|| Self {
            text,
            word: Self::word(text.as_bytes()),
        })
    }

    #[inline]
    fn word(bytes: &[u8]) -> u64 {
        match bytes {
            [] => 0,
            [a] => u64::from(*a),
            [a, b] => u64::from(u16::from_be_bytes([*a, *b])),
            [a, b, c] => u64::from(u32::from_be_bytes([0, *a, *b, *c])),
            _ => {
                let first = u32::from_be_bytes(*bytes.first_chunk().unwrap());
                let last = u32::from_be_bytes(*bytes.last_chunk().unwrap());
                words::join::<RUST>(first, last)
            }
        }
    }
}

impl<const RUST: bool, const RUST_TINY: bool> equivalent::Equivalent<Arc<str>>
    for TinyId<'_, RUST, RUST_TINY>
{
    fn equivalent(&self, key: &Arc<str>) -> bool {
        self.text == key.as_ref()
    }
}

impl<const RUST: bool, const RUST_TINY: bool> equivalent::Comparable<Arc<str>>
    for TinyId<'_, RUST, RUST_TINY>
{
    #[inline]
    fn compare(&self, key: &Arc<str>) -> std::cmp::Ordering {
        if eligibility::exact::<RUST_TINY>(self.text.len(), key.len()) {
            words::word::<RUST>(self.word, Self::word(key.as_bytes()))
        } else {
            self.text.cmp(key)
        }
    }
}

// A byte prefix is a lexical interval. If both ends of each posting and the
// candidates share it, every possible comparison can skip it. Cap the offset
// so the first candidate has a whole word; its differing bytes need not start
// on a UTF-8 character or machine-word boundary.
#[inline]
pub(super) fn shared_interval_offset(
    lo: &Arc<str>,
    hi: &Arc<str>,
    postings: &[(&Posting, usize)],
) -> Option<usize> {
    #[cfg(all(test, feature = "makoto-counts"))]
    {
        use crate::paired_bench::{CountOffset, Counts};
        if Counts.use_rust() | CountOffset.use_rust() {
            return shared_interval_offset_with::<true>(lo, hi, postings);
        }
    }
    shared_interval_offset_with::<USE_RUST>(lo, hi, postings)
}

fn shared_interval_offset_with<const RUST: bool>(
    lo: &Arc<str>,
    hi: &Arc<str>,
    postings: &[(&Posting, usize)],
) -> Option<usize> {
    let first = lo.as_bytes();
    let mut shared = offset::reserve::<RUST>(first.len())?;
    // When the word fills the whole ID, every endpoint shares the
    // required empty prefix. Keep the original walk as the Rust reference.
    if !RUST && shared == 0 {
        return Some(0);
    }
    let required = offset::required::<RUST>(shared);
    let mut include = |other: &Arc<str>| {
        shared = offset::bounded::<RUST>(first, other.as_bytes(), shared);
        offset::enough::<RUST>(shared, required)
    };
    if !include(hi) {
        return None;
    }
    for &(posting, _) in postings {
        let endpoints = match posting {
            Posting::One(key) => (key, None),
            Posting::Many(ids) => {
                let Some(lo) = ids.get_min() else {
                    continue;
                };
                (lo, ids.get_max())
            }
        };
        if !include(endpoints.0) || endpoints.1.is_some_and(|end| !include(end)) {
            return None;
        }
    }
    Some(shared)
}

struct SuffixId<'a, const RUST: bool, const RUST_ELIGIBILITY: bool = RUST> {
    text: &'a str,
    word: u64,
}

impl<'a, const RUST: bool, const RUST_ELIGIBILITY: bool> SuffixId<'a, RUST, RUST_ELIGIBILITY> {
    fn new(text: &'a str, width: usize) -> Option<Self> {
        eligibility::exact::<RUST_ELIGIBILITY>(text.len(), width).then(|| Self {
            text,
            word: u64::from_be_bytes(*text.as_bytes().last_chunk().unwrap()),
        })
    }
}

impl<const RUST: bool, const RUST_ELIGIBILITY: bool> equivalent::Equivalent<Arc<str>>
    for SuffixId<'_, RUST, RUST_ELIGIBILITY>
{
    fn equivalent(&self, key: &Arc<str>) -> bool {
        self.text == key.as_ref()
    }
}

impl<const RUST: bool, const RUST_ELIGIBILITY: bool> equivalent::Comparable<Arc<str>>
    for SuffixId<'_, RUST, RUST_ELIGIBILITY>
{
    #[inline]
    fn compare(&self, key: &Arc<str>) -> std::cmp::Ordering {
        if eligibility::exact::<RUST_ELIGIBILITY>(key.len(), self.text.len()) {
            words::word::<RUST>(
                self.word,
                u64::from_be_bytes(*key.as_bytes().last_chunk().unwrap()),
            )
        } else {
            self.text.cmp(key)
        }
    }
}

struct PrefixId<'a, const RUST: bool, const RUST_ELIGIBILITY: bool = RUST> {
    text: &'a str,
    offset: usize,
    word: u64,
}

impl<'a, const RUST: bool, const RUST_ELIGIBILITY: bool> PrefixId<'a, RUST, RUST_ELIGIBILITY> {
    fn new(text: &'a str, offset: usize) -> Option<Self> {
        let word = eligibility::word::<RUST_ELIGIBILITY>(text.as_bytes(), offset)?;
        Some(Self {
            text,
            offset,
            word: u64::from_be_bytes(*word),
        })
    }
}

impl<const RUST: bool, const RUST_ELIGIBILITY: bool> equivalent::Equivalent<Arc<str>>
    for PrefixId<'_, RUST, RUST_ELIGIBILITY>
{
    fn equivalent(&self, key: &Arc<str>) -> bool {
        self.text == key.as_ref()
    }
}

impl<const RUST: bool, const RUST_ELIGIBILITY: bool> equivalent::Comparable<Arc<str>>
    for PrefixId<'_, RUST, RUST_ELIGIBILITY>
{
    #[inline]
    fn compare(&self, key: &Arc<str>) -> std::cmp::Ordering {
        let Some(word) = eligibility::word::<RUST_ELIGIBILITY>(key.as_bytes(), self.offset) else {
            return self.text.cmp(key);
        };
        // The word orders every key in the certified prefix interval.
        // A tie can include different suffixes or lengths, so compare the ID.
        words::word::<RUST>(self.word, u64::from_be_bytes(*word)).then_with(|| {
            if std::ptr::eq(self.text, key.as_ref()) {
                std::cmp::Ordering::Equal
            } else {
                self.text.cmp(key)
            }
        })
    }
}

// Reuse the numeric encoding of a short candidate ID across all tree searches.
// For equal lengths from eight through sixteen, the first and last eight
// bytes cover the whole key. Big-endian words preserve bytewise order even
// when their ranges overlap. Different lengths use the usual string order.
struct ShortId<'a, const RUST: bool, const RUST_SHORT: bool = RUST> {
    text: &'a str,
    first: u64,
    last: u64,
}

impl<'a, const RUST: bool, const RUST_SHORT: bool> ShortId<'a, RUST, RUST_SHORT> {
    fn new(text: &'a str) -> Option<Self> {
        let bytes = text.as_bytes();
        short_key(bytes.len()).then(|| Self {
            text,
            first: u64::from_be_bytes(*bytes.first_chunk().unwrap()),
            last: u64::from_be_bytes(*bytes.last_chunk().unwrap()),
        })
    }
}

/// One posting lookup for a grouped run. Equal-width short IDs can use the
/// same word comparisons at each tree level, including overlapping words.
pub(super) fn contains(posting: &Posting, id: &str) -> bool {
    #[cfg(all(test, feature = "makoto-counts"))]
    match crate::paired_bench::reference() {
        Some(crate::paired_bench::Counts) => return contains_with::<true, true>(posting, id),
        Some(crate::paired_bench::CountShort) => return contains_with::<false, true>(posting, id),
        _ => {}
    }
    contains_with::<USE_RUST, USE_RUST>(posting, id)
}

#[inline]
fn contains_with<const RUST: bool, const RUST_SHORT: bool>(posting: &Posting, id: &str) -> bool {
    if let Posting::Many(keys) = posting
        && let Some(key) = ShortId::<RUST, RUST_SHORT>::new(id)
    {
        keys.contains(&key)
    } else {
        posting.contains(id)
    }
}

impl<const RUST: bool, const RUST_SHORT: bool> equivalent::Equivalent<Arc<str>>
    for ShortId<'_, RUST, RUST_SHORT>
{
    fn equivalent(&self, key: &Arc<str>) -> bool {
        self.text == key.as_ref()
    }
}

impl<const RUST: bool, const RUST_SHORT: bool> equivalent::Comparable<Arc<str>>
    for ShortId<'_, RUST, RUST_SHORT>
{
    #[inline]
    fn compare(&self, key: &Arc<str>) -> std::cmp::Ordering {
        let bytes = key.as_bytes();
        if !eligibility::exact::<RUST_SHORT>(bytes.len(), self.text.len()) {
            return self.text.cmp(key);
        }
        words::window::<RUST>(self.first, self.last, bytes)
    }
}

/// Resident postings can share the same immutable ID allocation. Each
/// identical owner proves a match; leave the first unverified candidate
/// for ordinary value-based classification, including independently owned IDs.
fn shared_prefix<'a, W: QueryWorkspace>(
    group: &IdSet,
    start: &str,
    candidates: &mut Peekable<impl Iterator<Item = &'a Arc<str>>>,
    total: usize,
    cancellation: &QueryCancellation,
    memory: &mut QueryMemory<W>,
) -> Result<usize> {
    memory.scope(|memory| {
        if let Err(error) = memory.reserve(workspace::imbl_iterator_bytes()?) {
            cancellation.check()?;
            return if error.code == ErrorCode::ResourceExhausted {
                Ok((0, 0))
            } else {
                Err(error)
            };
        }
        let mut posted = group.range::<_, str>((Bound::Included(start), Bound::Unbounded));
        let lookahead = cursor::lookahead(group.len(), total);
        let increment = histogram::shared_step();
        let mut matched = 0;
        while let Some(&candidate) = candidates.peek() {
            cancellation.check()?;
            if !posted
                .by_ref()
                .take(lookahead)
                .any(|owner| Arc::ptr_eq(owner, candidate))
            {
                break;
            }
            candidates.next();
            matched = increment(matched);
        }
        Ok((matched, 0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scalar::Scalar;
    use crate::source_test_utils::FixtureWorkspace;
    use kasumi_types::{ErrorCode, ScalarType};

    #[test]
    fn short_id_comparison_matches_str_order() {
        use equivalent::{Comparable, Equivalent};
        let ids = [
            "",
            "0123456",
            "01234567",
            "01234567\0",
            "0123456789abcde",
            "0123456789abcdef",
            "0123456789abcdefg",
            "0123456789abcde\0",
            "0123456x89abcdef",
            "X123456789abcdef",
            "\0abcdefg",
            "éø🗾",
            "日本語",
            "日\0本語",
        ];
        for text in ids {
            let short = ShortId::<USE_RUST>::new(text);
            assert_eq!(short.is_some(), (8..=16).contains(&text.len()));
            if let Some(short) = short {
                for other in ids {
                    let key: Arc<str> = other.into();
                    assert_eq!(
                        short.compare(&key),
                        text.cmp(other),
                        "{text:?} vs {other:?}"
                    );
                    assert_eq!(
                        short.equivalent(&key),
                        text == other,
                        "{text:?} vs {other:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn fixed_tiny_lookups_preserve_order_with_mixed_widths() {
        use equivalent::{Comparable, Equivalent};
        fn check<const N: usize>(values: &[Arc<str>]) {
            for id in values {
                let Some(key) = FixedTiny::<N, USE_RUST>::new(id) else {
                    assert!(id.len() > 7);
                    continue;
                };
                assert!(id.len() <= 7);
                for other in values {
                    assert_eq!(key.compare(other), id.cmp(other));
                    assert_eq!(key.equivalent(other), id == other);
                }
            }
        }
        let mut values = Vec::new();
        for id in [
            "",
            "\0",
            "abcd",
            "abcd\0",
            "abcd\0f",
            "abcd\0fg",
            "abcd\0fgh",
            "abce\0fg",
            "abcd\0ff",
            "東京",
            "東京a",
            "ééf",
            "éfgh",
            "😀",
            "😀\0ab",
        ] {
            // Independent owners with the same bytes must compare equal.
            values.push(Arc::<str>::from(id));
            values.push(Arc::<str>::from(id));
        }
        check::<4>(&values);
        check::<5>(&values);
        check::<6>(&values);
        check::<7>(&values);
    }

    #[test]
    fn tiny_ids_match_string_order_for_every_length() {
        use equivalent::{Comparable, Equivalent};
        let mut texts = vec![
            "".to_owned(),
            "é".into(),
            "e\u{301}".into(),
            "東\0京".into(),
            "😀é".into(),
        ];
        for len in 1..=9 {
            for tail in ['\0', 'a', 'b'] {
                texts.push(format!("{}{tail}", "a".repeat(len - 1)));
            }
        }
        for text in &texts {
            let packed = TinyId::<USE_RUST>::new(text);
            assert_eq!(packed.is_some(), text.len() <= 7);
            if let Some(packed) = packed {
                for other in &texts {
                    let owner = Arc::<str>::from(other.as_str());
                    assert_eq!(
                        packed.compare(&owner),
                        text.cmp(other),
                        "{text:?} vs {other:?}"
                    );
                    assert_eq!(packed.equivalent(&owner), text == other);
                }
            }
        }
    }

    #[test]
    fn shared_prefix_comparisons_use_all_posting_extrema() {
        use equivalent::{Comparable, Equivalent};
        let domain = "tenant/東京/".repeat(3);
        let ids = [
            "è000000000",
            "é",
            "éabcdefgh",
            "éabcdefgh\0",
            "éabcdefgh\0ab",
            "éabcdefgh\0ac",
            "éabcdefghè",
            "éabcdefghi",
            "ê000000000",
        ]
        .map(|tail| format!("{domain}{tail}"));
        let set = |ids: &[String]| {
            ids.iter()
                .map(|id| Arc::<str>::from(id.as_str()))
                .collect::<IdSet>()
        };
        let candidates = set(&ids);
        let group = Posting::Many(set(&ids));
        let singleton = Posting::One(Arc::from(ids[3].as_str()));
        let postings = [(&group, 0), (&singleton, 1)];
        let offset = shared_word_offset(&candidates, &postings).unwrap();
        // The lexical interval also shares the first byte of è, é and ê.
        assert_eq!(offset, domain.len() + 1);
        assert!(!ids[0].is_char_boundary(offset));
        assert!(PrefixId::<USE_RUST>::new(&ids[1], offset).is_none());
        for text in &ids {
            if let Some(packed) = PrefixId::<USE_RUST>::new(text, offset) {
                for owner in &candidates {
                    let other = owner.as_ref();
                    assert_eq!(
                        packed.compare(owner),
                        text.as_str().cmp(other),
                        "{text:?} vs {other:?}"
                    );
                    assert_eq!(packed.equivalent(owner), text == other);
                }
            }
        }
        // A key with the same word and suffix may still have a different prefix.
        let outside: Arc<str> = format!("{}è000000000", "x".repeat(domain.len())).into();
        let packed = PrefixId::<USE_RUST>::new(&ids[0], offset).unwrap();
        assert!(!packed.equivalent(&outside));
        assert_eq!(packed.compare(&outside), ids[0].as_str().cmp(&outside));
        // The candidate sample still agrees, but a projected posting may reach
        // outside it at either end, including when it has just one owner.
        for outsider in ["a/00000000", "z/00000000"] {
            let mut extended = candidates.clone();
            extended.insert(Arc::from(outsider));
            let mixed = Posting::Many(extended.clone());
            let lone = Posting::One(Arc::from(outsider));
            assert_eq!(
                shared_word_offset(&candidates, &[(&group, 0), (&mixed, 1)]),
                None
            );
            assert_eq!(
                shared_word_offset(&candidates, &[(&group, 0), (&lone, 1)]),
                None
            );
            assert_eq!(shared_word_offset(&extended, &postings), None);
        }
    }

    #[test]
    fn single_word_suffix_respects_lexical_intervals_and_mixed_widths() {
        use equivalent::{Comparable, Equivalent};
        // The shared prefix is the first byte of a two-byte UTF-8 code point.
        // The extremes have equal lengths but the interior includes shorter
        // and longer keys, independently allocated equal owners and zero bytes.
        let texts = [
            "è0000000",
            "é",
            "é0000000",
            "é0000000\0",
            "é1111111",
            "ê0000000",
        ];
        let candidates = id_set(&texts);
        let posting = Posting::Many(id_set(&texts));
        let first = texts[0];
        let width = first.len();
        assert_eq!(
            shared_word_offset(&candidates, &[(&posting, 0)]),
            Some(width - 8)
        );
        for text in texts {
            let encoded = SuffixId::<USE_RUST>::new(text, width);
            assert_eq!(encoded.is_some(), text.len() == width);
            if let Some(encoded) = encoded {
                for other in &candidates {
                    assert_eq!(encoded.compare(other), text.cmp(other.as_ref()));
                    assert_eq!(encoded.equivalent(other), text == other.as_ref());
                }
            }
        }
        let outsider = Posting::One(Arc::<str>::from("x00000000"));
        assert_eq!(
            shared_word_offset(&candidates, &[(&posting, 0), (&outsider, 1)]),
            None
        );
    }

    fn shared_word_offset(candidates: &IdSet, postings: &[(&Posting, usize)]) -> Option<usize> {
        shared_interval_offset(candidates.get_min()?, candidates.get_max()?, postings)
    }

    fn id_set(values: &[&str]) -> IdSet {
        values.iter().map(|&id| Arc::from(id)).collect()
    }

    fn boolean_partition(missing: &[&str], null: &[&str], truth: &[&str]) -> FieldIndex {
        FieldIndex {
            kind: ScalarType::Boolean,
            max_posting_len: missing.len().max(null.len()).max(truth.len()),
            equal_pairs: [missing, null, truth]
                .iter()
                .map(|ids| crate::structured::posting_pairs(ids.len()))
                .sum(),
            entries: [
                (Scalar::Missing, missing),
                (Scalar::Null, null),
                (Scalar::Boolean(true), truth),
            ]
            .map(|(key, ids)| (key, Posting::from_set(&id_set(ids))))
            .into_iter()
            .collect(),
            share_strings: false,
            present: null.iter().chain(truth).map(|&id| Arc::from(id)).collect(),
        }
    }

    #[test]
    fn disjoint_pair_merges_two_verified_runs_and_preserves_workspace_fallback() {
        struct Capped(u64);
        impl QueryWorkspace for Capped {
            fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
                if bytes > self.0 {
                    Err(crate::scalar::exhausted("limited classifier cursors"))
                } else {
                    Ok(())
                }
            }
        }
        for prefix in ["", "tenant/東京/"] {
            let mut groups = [IdSet::new(), IdSet::new(), IdSet::new()];
            let mut left = IdSet::new();
            let mut right = IdSet::new();
            let mut expected = [0; MAX_VALUES];
            for i in 0..1024 {
                let id: Arc<str> = format!("{prefix}{i:04}").into();
                // The first 128 IDs in each filter are uniform. Later rows
                // interleave across groups with independently cloned owners.
                let group = if i < 512 { i % 2 } else { (i / 3) % 3 };
                groups[group].insert(id.clone());
                match i % 4 {
                    0 => {
                        left.insert(id);
                    }
                    1 => {
                        right.insert(if i < 512 { id } else { Arc::from(id.as_ref()) });
                    }
                    _ => continue,
                }
                expected[group] += 1;
            }
            let field = FieldIndex {
                kind: ScalarType::Boolean,
                share_strings: false,
                max_posting_len: groups.iter().map(IdSet::len).max().unwrap(),
                equal_pairs: groups
                    .iter()
                    .map(|ids| crate::structured::posting_pairs(ids.len()))
                    .sum(),
                present: IdSet::new(),
                entries: [Scalar::Missing, Scalar::Null, Scalar::Boolean(true)]
                    .into_iter()
                    .zip(groups.into_iter().map(Posting::Many))
                    .collect(),
            };
            let cursor = workspace::imbl_iterator_bytes().unwrap();
            for (limit, wanted) in [
                (cursor, None),
                (cursor * 2, Some(expected)),
                (cursor * 3, Some(expected)),
            ] {
                let mut memory = QueryMemory::new(Capped(limit), cursor).unwrap();
                let found = pair_counts(
                    &field,
                    &left,
                    &right,
                    1024,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap();
                assert_eq!(found, wanted);
                assert_eq!(memory.live_bytes(), cursor);
            }
            let mut memory = QueryMemory::new(Capped(cursor), cursor).unwrap();
            let error = pair_counts(
                &field,
                &left,
                &right,
                1024,
                &QueryCancellation::after_checks(0),
                &mut memory,
            )
            .unwrap_err();
            assert_eq!(error.message, "query work cancelled");
        }
    }

    #[test]
    fn complete_scalar_bins_match_exact_probes_after_reordering() {
        let field = boolean_partition(&["c", "f", "i"], &["b", "e", "h"], &["a", "d", "g"]);
        // Successive hits change which dictionary value is last. These
        // independently owned candidates cover only seven of the nine IDs.
        let candidates = id_set(&["a", "b", "c", "d", "e", "f", "g"]);
        let run = |universe| {
            counts(
                &field,
                &candidates,
                universe,
                &QueryCancellation::default(),
                &mut QueryMemory::empty(FixtureWorkspace),
            )
            .unwrap()
        };
        let exact = run(None);
        assert_eq!(exact, [2, 2, 3, 0, 0, 0, 0, 0]);
        assert_eq!(run(Some(9)), exact);
    }

    #[test]
    fn counts_by_original_ordinal_and_skips_unmatched_ids() {
        let field = boolean_partition(&["d"], &["a", "b"], &["c", "e", "f"]);
        let selected = id_set(&["a", "b", "c", "e", "f", "z"]);
        let mut memory = QueryMemory::empty(FixtureWorkspace);
        // An external ID, an empty projected root, and a partial dictionary
        // must all leave z unassigned.
        for universe in [None, Some(0), Some(7)] {
            assert_eq!(
                counts(
                    &field,
                    &selected,
                    universe,
                    &QueryCancellation::default(),
                    &mut memory
                )
                .unwrap(),
                [0, 2, 3, 0, 0, 0, 0, 0]
            );
        }
        assert_eq!(
            counts(
                &field,
                &selected,
                None,
                &QueryCancellation::after_checks(2),
                &mut memory
            )
            .unwrap_err()
            .code,
            ErrorCode::ResourceExhausted
        );
    }
}
