//! Classifier budgets and the per-posting step of the ordered cost walk.
//! The host supplies deduplicated input counts and actual intersection costs.

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[cfg(any(test, not(feature = "makoto-counts")))]
mod rust {
    #[inline]
    pub fn eligible(distinct: usize, matched: usize, universe: usize) -> bool {
        distinct >= 2 && matched <= universe / 2
    }

    // Both counts are in 1..=8. One input is the joint-count case.
    #[inline]
    pub fn budget(documents: usize, upper: usize, distinct: usize, values: usize) -> usize {
        documents
            .min(upper.saturating_sub(1))
            .saturating_sub((distinct - 1) * values)
    }

    #[inline]
    pub fn step(cost: usize, next: usize, cutoff: usize) -> (usize, bool) {
        let total = cost.saturating_add(next);
        (total, total > cutoff)
    }
}

#[cfg(feature = "makoto-counts")]
mod makoto {
    mod inline {
        include!("../../makoto/cutoff/inline.rs");
    }

    #[inline]
    pub fn eligible(distinct: usize, matched: usize, universe: usize) -> bool {
        inline::makoto_6kasumi_6cutoff_eligible(distinct as u64, matched as u64, universe as u64)
            == 1
    }

    #[inline]
    pub fn budget(documents: usize, upper: usize, distinct: usize, values: usize) -> usize {
        inline::makoto_6kasumi_6cutoff_budget(
            documents as u64,
            upper as u64,
            distinct as u64,
            values as u64,
        ) as usize
    }

    #[inline]
    pub fn step(cost: usize, next: usize, cutoff: usize) -> (usize, bool) {
        let mut total = 0;
        let stop = inline::makoto_6kasumi_6cutoff_step(
            cost as u64,
            next as u64,
            cutoff as u64,
            &mut total,
        );
        (total as usize, stop == 1)
    }
}

#[cfg(all(feature = "makoto-counts", not(test)))]
pub(super) use makoto::*;
#[cfg(not(feature = "makoto-counts"))]
pub(super) use rust::*;

// Only full runs and queries need a dynamic selector. Scalar benchmarks
// call each implementation directly.
#[cfg(all(test, feature = "makoto-counts"))]
mod paired {
    use super::{makoto, rust};
    use crate::paired_bench::Counts;

    macro_rules! select {
        ($name:ident($($arg:ident),+) -> $output:ty) => {
            #[inline]
            pub fn $name($($arg: usize),+) -> $output {
                if Counts.use_rust() {
                    rust::$name($($arg),+)
                } else {
                    makoto::$name($($arg),+)
                }
            }
        };
    }

    select!(eligible(distinct, matched, universe) -> bool);
    select!(budget(documents, upper, distinct, values) -> usize);
    select!(step(cost, next, cutoff) -> (usize, bool));
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) use paired::*;
