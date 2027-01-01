//! Decisions for a disjoint scalar range. Check the running row count at
//! each posting, then test the average only after seeing the full range.
#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The byte export accompanies the native predicate.
mod inline {
    include!("../../makoto/sparse/inline.rs");
}

pub(crate) mod card;
#[cfg(all(test, feature = "makoto-counts"))]
mod card_walks;
pub(crate) mod conjunct;
#[cfg(all(test, feature = "makoto-counts"))]
mod conjunct_walks;
pub(crate) mod estimate;
#[cfg(all(test, feature = "makoto-counts"))]
mod estimate_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;
#[cfg(all(test, feature = "makoto-counts"))]
mod narrow_walks;
#[cfg(all(test, feature = "makoto-counts"))]
mod walks;

// Read the benchmark selector just once per range. In production the
// choice is fixed by the feature and there is no per-posting dispatch.
#[derive(Clone, Copy, Default)]
pub(super) struct Policy {
    #[cfg(feature = "makoto-counts")]
    rust_cutoff: bool,
    #[cfg(feature = "makoto-counts")]
    rust_single: bool,
    #[cfg(feature = "makoto-counts")]
    rust_below: bool,
    #[cfg(feature = "makoto-counts")]
    rust_multiple: bool,
}

impl Policy {
    #[inline]
    pub(super) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountSparseBelow, CountSparseCutoff, CountSparseMultiple, CountSparseSingle,
                Counts, reference,
            };
            let component = reference();
            Self {
                rust_cutoff: matches!(component, Some(Counts | CountSparseCutoff)),
                rust_single: matches!(component, Some(Counts | CountSparseSingle)),
                rust_below: matches!(component, Some(Counts | CountSparseBelow)),
                rust_multiple: matches!(component, Some(Counts | CountSparseMultiple)),
            }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    pub(super) fn cutoff(self, universe: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_cutoff {
            return inline::makoto_6kasumi_6sparse_cutoff(universe as u64) as usize;
        }
        universe.div_ceil(8)
    }

    #[inline]
    pub(super) fn single(self, rows: usize, cutoff: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_single {
            return inline::makoto_6kasumi_6sparse_single(rows as u64, cutoff as u64) == 1;
        }
        rows >= 2 && rows < cutoff
    }

    #[inline]
    pub(super) fn below(self, rows: usize, cutoff: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_below {
            return inline::predicate_makoto_6kasumi_6sparse_below(rows as u64, cutoff as u64);
        }
        rows < cutoff
    }

    #[inline]
    pub(super) fn multiple(self, values: usize, rows: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_multiple {
            return inline::makoto_6kasumi_6sparse_multiple(values as u64, rows as u64) == 1;
        }
        values != 0 && values <= rows / 2
    }
}

// The leaf planner can avoid a broad posting walk by checking just the
// surviving records. Keep the original Rust decisions as independent
// benchmark controls, selected together before requesting an estimate.
#[derive(Clone, Copy, Default)]
pub(super) struct NarrowPolicy {
    #[cfg(feature = "makoto-counts")]
    rust_cutoff: bool,
    #[cfg(feature = "makoto-counts")]
    rust_estimate: bool,
}

impl NarrowPolicy {
    #[inline]
    pub(super) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{CountNarrowCutoff, CountNarrowEstimate, Counts, reference};
            let component = reference();
            Self {
                rust_cutoff: matches!(component, Some(Counts | CountNarrowCutoff)),
                rust_estimate: matches!(component, Some(Counts | CountNarrowEstimate)),
            }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    fn cutoff(self, remaining: usize, collection: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_cutoff {
            return inline::makoto_6kasumi_6sparse_narrow(remaining as u64, collection as u64) == 1;
        }
        remaining.saturating_mul(8) < collection
    }

    #[inline]
    fn estimate(self, remaining: usize, size: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_estimate {
            return inline::predicate_makoto_6kasumi_6sparse_below(remaining as u64, size as u64);
        }
        size > remaining
    }

    #[inline]
    pub(super) fn direct(
        self,
        remaining: usize,
        collection: usize,
        lookup: impl FnOnce() -> kasumi_types::Result<Option<usize>>,
    ) -> kasumi_types::Result<bool> {
        #[cfg(all(test, feature = "makoto-counts"))]
        NARROW.set(NARROW.get() | 1);
        if !self.cutoff(remaining, collection) {
            return Ok(false);
        }
        let Some(size) = lookup()? else {
            return Ok(false);
        };
        #[cfg(all(test, feature = "makoto-counts"))]
        NARROW.set(NARROW.get() | 2);
        Ok(self.estimate(remaining, size))
    }
}

#[cfg(all(test, feature = "makoto-counts"))]
thread_local! {
    static NARROW: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    static DECISION: std::cell::Cell<Option<(usize, usize, bool)>> = const { std::cell::Cell::new(None) };
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn observe(rows: usize, values: usize, accepted: bool) {
    DECISION.set(Some((rows, values, accepted)));
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_decision() -> Option<(usize, usize, bool)> {
    DECISION.take()
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_narrow() -> u8 {
    NARROW.take()
}
