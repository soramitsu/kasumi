//! Selection, page refill and range intersection decisions for filter postings.
use kasumi_types::ScalarType;
use std::cmp::Ordering;

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The byte exports accompany the native predicates.
mod inline {
    include!("../../makoto/posting/inline.rs");
}

#[cfg(feature = "makoto-counts")]
pub(super) use inline::makoto_6kasumi_7posting_minus as saturating_minus;

// Estimates use the saturated value even when the caller has no bound on the sum.
#[cfg(feature = "makoto-counts")]
pub(super) use inline::makoto_6kasumi_7posting_rows as saturating_rows;

#[cfg(all(test, feature = "makoto-counts"))]
mod boolean_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod candidate_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod coverage_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;
pub(crate) mod leaf;
#[cfg(all(test, feature = "makoto-counts"))]
mod leaf_walks;
pub(crate) mod primary;
#[cfg(all(test, feature = "makoto-counts"))]
mod primary_queries;
#[cfg(all(test, feature = "makoto-counts"))]
mod primary_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod probe_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod range_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod refill_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod row_walks;
pub(crate) mod stored;
#[cfg(all(test, feature = "makoto-counts"))]
mod stored_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod walks;

// Keep the Makoto inputs independent of the enum's Rust representation.
#[cfg(feature = "makoto-counts")]
#[inline]
fn kind_tag(kind: ScalarType) -> u8 {
    match kind {
        ScalarType::String => 0,
        ScalarType::Number => 1,
        ScalarType::Boolean => 2,
        ScalarType::Decimal => 3,
        ScalarType::StringArray => 4,
        ScalarType::NumberArray => 5,
    }
}

#[cfg(all(test, feature = "makoto-counts"))]
#[inline]
fn order_tag(order: Ordering) -> u8 {
    match order {
        Ordering::Less => 0,
        Ordering::Equal => 1,
        Ordering::Greater => 2,
    }
}

// The benchmark can switch one guard at a time. Production builds use a
// fixed policy and never read the test selector.
#[derive(Clone, Copy, Default)]
pub(super) struct Policy {
    #[cfg(feature = "makoto-counts")]
    rust_bounds: bool,
    #[cfg(feature = "makoto-counts")]
    rust_repeated: bool,
    #[cfg(feature = "makoto-counts")]
    rust_scalar: bool,
    #[cfg(feature = "makoto-counts")]
    rust_equal: bool,
    #[cfg(feature = "makoto-counts")]
    rust_cutoff: bool,
    #[cfg(feature = "makoto-counts")]
    rust_coverage: bool,
    #[cfg(feature = "makoto-counts")]
    rust_full: bool,
    #[cfg(feature = "makoto-counts")]
    rust_resume: bool,
    #[cfg(feature = "makoto-counts")]
    rust_nonempty: bool,
    #[cfg(feature = "makoto-counts")]
    rust_size: bool,
    #[cfg(feature = "makoto-counts")]
    rust_visit: bool,
    #[cfg(feature = "makoto-counts")]
    rust_rows: bool,
    #[cfg(feature = "makoto-counts")]
    rust_values: bool,
    #[cfg(feature = "makoto-counts")]
    rust_limit: bool,
}

impl Policy {
    #[inline]
    pub(super) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountPageFull, CountPageResume, CountPostingBounds, CountPostingCoverage,
                CountPostingCutoff, CountPostingEqual, CountPostingRepeated, CountPostingScalar,
                CountProbeNonempty, CountProbeSize, CountRangeLimit, CountRangeRows,
                CountRangeValues, CountRangeVisit, Counts, reference,
            };
            let component = reference();
            Self {
                rust_bounds: matches!(component, Some(Counts | CountPostingBounds)),
                rust_repeated: matches!(component, Some(Counts | CountPostingRepeated)),
                rust_scalar: matches!(component, Some(Counts | CountPostingScalar)),
                rust_equal: matches!(component, Some(Counts | CountPostingEqual)),
                rust_cutoff: matches!(component, Some(Counts | CountPostingCutoff)),
                rust_coverage: matches!(component, Some(Counts | CountPostingCoverage)),
                rust_full: matches!(component, Some(Counts | CountPageFull)),
                rust_resume: matches!(component, Some(Counts | CountPageResume)),
                rust_nonempty: matches!(component, Some(Counts | CountProbeNonempty)),
                rust_size: matches!(component, Some(Counts | CountProbeSize)),
                rust_visit: matches!(component, Some(Counts | CountRangeVisit)),
                rust_rows: matches!(component, Some(Counts | CountRangeRows)),
                rust_values: matches!(component, Some(Counts | CountRangeValues)),
                rust_limit: matches!(component, Some(Counts | CountRangeLimit)),
            }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    pub(super) fn bounded(self, matches: usize, universe: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_bounds {
            return inline::makoto_6kasumi_7posting_bounded(matches as u64, universe as u64) == 1;
        }
        matches >= 2 && matches <= universe / 2
    }

    #[inline]
    pub(super) fn repeated(self, entries: usize, universe: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_repeated {
            return inline::predicate_makoto_6kasumi_7posting_repeated(
                entries as u64,
                universe as u64,
            );
        }
        entries != universe
    }

    #[inline]
    pub(super) fn scalar(self, kind: ScalarType) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_scalar {
            return inline::predicate_makoto_6kasumi_7posting_scalar(kind_tag(kind));
        }
        !matches!(kind, ScalarType::StringArray | ScalarType::NumberArray)
    }

    // The two coverage sites share a contract but can be timed independently.
    #[inline]
    pub(super) fn equal(self, rows: usize, matches: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_equal {
            return inline::predicate_makoto_6kasumi_7posting_covers(rows as u64, matches as u64);
        }
        rows == matches
    }

    #[inline]
    pub(super) fn too_many(self, count: usize, matches: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_cutoff {
            return inline::makoto_6kasumi_7posting_too_many(count as u64, matches as u64) == 1;
        }
        count > matches / 2
    }

    #[inline]
    pub(super) fn covered(self, rows: usize, matches: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_coverage {
            return inline::predicate_makoto_6kasumi_7posting_covers(rows as u64, matches as u64);
        }
        rows == matches
    }

    // The bounded iterator supplies a zero-based slot below capacity.
    #[inline]
    pub(super) fn full(self, slot: usize, capacity: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_full {
            return inline::slot_makoto_6kasumi_7posting_full::Slot::new(slot as u64)
                .is_some_and(|slot| slot.precedes(capacity as u64));
        }
        slot + 1 == capacity
    }

    #[inline]
    pub(super) fn resume(self, order: Ordering) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_resume {
            return inline::order_makoto_6kasumi_7posting_resume(order);
        }
        order.is_lt()
    }

    #[inline]
    pub(super) fn nonempty(self, matches: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_nonempty {
            return inline::predicate_makoto_6kasumi_7posting_nonempty(matches as u64);
        }
        matches != 0
    }

    #[inline]
    pub(super) fn smaller(self, other: usize, matches: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_size {
            return inline::predicate_makoto_6kasumi_7posting_smaller(other as u64, matches as u64);
        }
        other <= matches
    }

    #[inline]
    #[allow(clippy::int_plus_one)] // Retain the original one-based Rust check for comparison.
    pub(super) fn visit(self, visited: usize, cap: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_visit {
            return inline::predicate_makoto_6kasumi_7posting_visit(visited as u64, cap as u64);
        }
        visited + 1 <= cap
    }

    // Each visited scalar value owns a nonempty, disjoint set of IDs.
    // Neither count can exceed the number of IDs in the collection.
    #[inline]
    pub(super) fn rows(self, total: usize, length: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_rows {
            let (sum, overflow) =
                inline::overflowing_makoto_6kasumi_7posting_rows(total as u64, length as u64);
            debug_assert!(!overflow);
            return sum as usize;
        }
        total + length
    }

    #[inline]
    pub(super) fn values(self, total: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_values {
            let (sum, overflow) = inline::overflowing_makoto_6kasumi_7posting_values(total as u64);
            debug_assert!(!overflow);
            return sum as usize;
        }
        total + 1
    }

    #[inline]
    pub(super) fn over(self, total: usize, cap: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_limit {
            return inline::predicate_makoto_6kasumi_7posting_over(total as u64, cap as u64);
        }
        total > cap
    }
}

// Each benchmark can switch one candidate decision while keeping
// all other posting decisions on the generated path.
#[derive(Clone, Copy, Default)]
pub(super) struct CandidatePolicy {
    #[cfg(feature = "makoto-counts")]
    rust_estimate: bool,
    #[cfg(feature = "makoto-counts")]
    rust_replace: bool,
    #[cfg(feature = "makoto-counts")]
    rust_shorter: bool,
    #[cfg(feature = "makoto-counts")]
    rust_limit: bool,
}

impl CandidatePolicy {
    #[inline]
    pub(super) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountCandidateEstimate, CountCandidateLimit, CountCandidateReplace,
                CountCandidateShorter, Counts, reference,
            };
            let component = reference();
            Self {
                rust_estimate: matches!(component, Some(Counts | CountCandidateEstimate)),
                rust_replace: matches!(component, Some(Counts | CountCandidateReplace)),
                rust_shorter: matches!(component, Some(Counts | CountCandidateShorter)),
                rust_limit: matches!(component, Some(Counts | CountCandidateLimit)),
            }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    pub(super) fn estimate(self, total: usize, length: usize, universe: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_estimate {
            return inline::makoto_6kasumi_7posting_estimate(
                total as u64,
                length as u64,
                universe as u64,
            ) as usize;
        }
        total.saturating_add(length).min(universe)
    }

    #[inline]
    pub(super) fn replace(self, total: usize, length: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_replace {
            return inline::predicate_makoto_6kasumi_7posting_replace(total as u64, length as u64);
        }
        total < length
    }

    #[inline]
    pub(super) fn shorter(self, length: usize, universe: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_shorter {
            return inline::predicate_makoto_6kasumi_7posting_smaller(
                length as u64,
                universe as u64,
            );
        }
        length <= universe
    }

    #[inline]
    pub(super) fn limit(self, size: usize, cap: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_limit {
            return inline::predicate_makoto_6kasumi_7posting_over(size as u64, cap as u64);
        }
        size > cap
    }
}

// A query can visit multiple postings and recursive subsets. Accumulate
// the reached decisions until the fixture consumes the observation.
#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe_candidate(bit: u8) {
    CANDIDATE.set(CANDIDATE.get() | bit);
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_candidate() -> u8 {
    CANDIDATE.take()
}

// Switch the Boolean set operations independently in paired tests. In a
// normal build the caller selects one implementation at compile time.
#[derive(Clone, Copy, Default)]
pub(super) struct BooleanPolicy {
    #[cfg(feature = "makoto-counts")]
    rust_swap: bool,
    #[cfg(feature = "makoto-counts")]
    rust_walk: bool,
    #[cfg(feature = "makoto-counts")]
    rust_limit: bool,
    #[cfg(feature = "makoto-counts")]
    rust_minus: bool,
    #[cfg(feature = "makoto-counts")]
    rust_half: bool,
    #[cfg(feature = "makoto-counts")]
    rust_stop: bool,
}

impl BooleanPolicy {
    #[inline]
    pub(super) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountBooleanHalf, CountBooleanLimit, CountBooleanMinus, CountBooleanStop,
                CountBooleanSwap, CountBooleanWalk, Counts, reference,
            };
            let component = reference();
            Self {
                rust_swap: matches!(component, Some(Counts | CountBooleanSwap)),
                rust_walk: matches!(component, Some(Counts | CountBooleanWalk)),
                rust_limit: matches!(component, Some(Counts | CountBooleanLimit)),
                rust_minus: matches!(component, Some(Counts | CountBooleanMinus)),
                rust_half: matches!(component, Some(Counts | CountBooleanHalf)),
                rust_stop: matches!(component, Some(Counts | CountBooleanStop)),
            }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[cfg(all(test, feature = "makoto-counts"))]
    pub(super) fn rust() -> Self {
        Self {
            rust_swap: true,
            rust_walk: true,
            rust_limit: true,
            rust_minus: true,
            rust_half: true,
            rust_stop: true,
        }
    }

    #[inline]
    pub(super) fn swap(self, total: usize, length: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_swap {
            return inline::predicate_makoto_6kasumi_7posting_replace(total as u64, length as u64);
        }
        total < length
    }

    #[inline]
    pub(super) fn walk(self, other: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_walk {
            return inline::predicate_makoto_6kasumi_7posting_nonempty(other as u64);
        }
        other != 0
    }

    #[inline]
    pub(super) fn limit(self, size: usize, cap: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_limit {
            return inline::predicate_makoto_6kasumi_7posting_over(size as u64, cap as u64);
        }
        size > cap
    }

    #[inline]
    pub(super) fn minus(self, universe: usize, excluded: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_minus {
            return inline::makoto_6kasumi_7posting_minus(universe as u64, excluded as u64)
                as usize;
        }
        universe.saturating_sub(excluded)
    }

    #[inline]
    pub(super) fn half(self, excluded: usize, total: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_half {
            return inline::makoto_6kasumi_7posting_half(excluded as u64, total as u64) == 1;
        }
        excluded <= total / 2
    }

    #[inline]
    pub(super) fn stop(self, next: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_stop {
            return inline::predicate_makoto_6kasumi_7posting_empty(next as u64);
        }
        next == 0
    }
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe_boolean(bit: u8) {
    BOOLEAN.set(BOOLEAN.get() | bit);
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_boolean() -> u8 {
    BOOLEAN.take()
}

// The batched count uses separate test selectors so the other paths
// keep their existing policy layout. Production has no runtime selector.
#[derive(Clone, Copy, Default)]
pub(super) struct RowPolicy {
    #[cfg(feature = "makoto-counts")]
    rust_batch: bool,
    #[cfg(feature = "makoto-counts")]
    rust_sum: bool,
    #[cfg(feature = "makoto-counts")]
    rust_limit: bool,
    #[cfg(feature = "makoto-counts")]
    rust_route: bool,
    #[cfg(feature = "makoto-counts")]
    rust_edge: bool,
    #[cfg(feature = "makoto-counts")]
    rust_present: bool,
    #[cfg(feature = "makoto-counts")]
    rust_outside: bool,
    #[cfg(feature = "makoto-counts")]
    rust_net: bool,
}

impl RowPolicy {
    #[inline]
    pub(super) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountRowBatch, CountRowEdge, CountRowLimit, CountRowNet, CountRowOutside,
                CountRowPresent, CountRowRoute, CountRowSum, Counts, reference,
            };
            let component = reference();
            Self {
                rust_batch: matches!(component, Some(Counts | CountRowBatch)),
                rust_sum: matches!(component, Some(Counts | CountRowSum)),
                rust_limit: matches!(component, Some(Counts | CountRowLimit)),
                rust_route: matches!(component, Some(Counts | CountRowRoute)),
                rust_edge: matches!(component, Some(Counts | CountRowEdge)),
                rust_present: matches!(component, Some(Counts | CountRowPresent)),
                rust_outside: matches!(component, Some(Counts | CountRowOutside)),
                rust_net: matches!(component, Some(Counts | CountRowNet)),
            }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    pub(super) fn batch(self, visited: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_batch {
            return inline::predicate_makoto_6kasumi_7posting_batch(visited as u64);
        }
        visited < 32
    }

    #[inline]
    pub(super) fn sum(self, total: usize, length: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_sum {
            return Self::add(total, length);
        }
        total + length
    }

    #[inline]
    pub(super) fn limit(self, total: usize, cap: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_limit {
            return inline::predicate_makoto_6kasumi_7posting_over(total as u64, cap as u64);
        }
        total > cap
    }

    // 0 scans the requested range, 1 probes the low edge, 2 the high edge.
    #[inline]
    pub(super) fn route(self, upper: bool, lower: bool) -> u8 {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_route {
            return inline::makoto_6kasumi_7posting_route(u8::from(upper), u8::from(lower));
        }
        if upper {
            1
        } else if lower {
            2
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn edge(self, visited: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_edge {
            return inline::predicate_makoto_6kasumi_7posting_edge(visited as u64);
        }
        visited < 8
    }

    #[inline]
    pub(super) fn present(self, order: Ordering) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_present {
            return inline::order_makoto_6kasumi_7posting_present(order);
        }
        order.is_gt()
    }

    #[inline]
    pub(super) fn outside(self, total: usize, length: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_outside {
            return Self::add(total, length);
        }
        total + length
    }

    #[cfg(feature = "makoto-counts")]
    #[inline]
    fn add(total: usize, length: usize) -> usize {
        let (sum, overflow) =
            inline::overflowing_makoto_6kasumi_7posting_rows(total as u64, length as u64);
        debug_assert!(!overflow);
        sum as usize
    }

    #[inline]
    pub(super) fn net(self, present: usize, nulls: usize, outside: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_net {
            return inline::makoto_6kasumi_7posting_net(present as u64, nulls as u64, outside as u64)
                as usize;
        }
        present - nulls - outside
    }
}

#[cfg(all(test, feature = "makoto-counts"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Scan,
    Tail(u8, Option<usize>),
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe_row(row: Row) {
    ROW.set(Some(row));
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_row() -> Option<Row> {
    ROW.take()
}

#[cfg(all(test, feature = "makoto-counts"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Probe {
    Empty,
    Absent,
    SmallerOrEqual,
    Merge,
    Scan,
}

#[cfg(all(test, feature = "makoto-counts"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Coverage {
    Equal(usize, bool),
    Cutoff(usize),
    Final(usize, usize, bool),
}

#[cfg(all(test, feature = "makoto-counts"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Visit(usize, bool),
    Uncapped(usize),
    Cardinality(usize, usize, bool),
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe_range(stage: Stage) {
    RANGE.set(Some(stage));
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_range() -> Option<Stage> {
    RANGE.take()
}

#[cfg(all(test, feature = "makoto-counts"))]
thread_local! {
    static CANDIDATE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    static BOOLEAN: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    static ROW: std::cell::Cell<Option<Row>> = const { std::cell::Cell::new(None) };
    static RANGE: std::cell::Cell<Option<Stage>> = const { std::cell::Cell::new(None) };
    static SPARSE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static GROUP: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static COVERAGE: std::cell::Cell<Option<Coverage>> = const { std::cell::Cell::new(None) };
    static REFILLS: std::cell::Cell<(usize, usize, usize)> = const { std::cell::Cell::new((0, 0, 0)) };
    static PROBE: std::cell::Cell<Option<Probe>> = const { std::cell::Cell::new(None) };
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe_probe(decision: Probe) {
    PROBE.set(Some(decision));
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_probe() -> Option<Probe> {
    PROBE.take()
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe_refill(slots: usize, comparisons: usize, resumed: bool) {
    let (filled, compared, saved) = REFILLS.get();
    REFILLS.set((
        filled + slots,
        compared + comparisons,
        saved + usize::from(resumed),
    ));
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_refills() -> (usize, usize, usize) {
    REFILLS.take()
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe_coverage(decision: Coverage) {
    COVERAGE.set(Some(decision));
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_coverage() -> Option<Coverage> {
    COVERAGE.take()
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe_sparse(repeated: bool) {
    SPARSE.set(Some(repeated));
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe_group(eligible: bool) {
    GROUP.set(Some(eligible));
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_decisions() -> (Option<bool>, Option<bool>) {
    (SPARSE.take(), GROUP.take())
}
