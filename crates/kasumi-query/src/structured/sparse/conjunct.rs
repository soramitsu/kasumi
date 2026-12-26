//! Schedule cheap estimates first, then order all children by their upper bounds.
#[cfg(feature = "makoto-counts")]
use super::inline;
use std::cmp::Ordering;

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const PASS: u8 = 1;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const BUDGET: u8 = 2;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const COMPARE: u8 = 4;

// A separate unknown bit sorts a known usize::MAX ahead of every unknown.
type Rank = (bool, usize, usize);

#[derive(Clone, Copy, Default)]
pub(in crate::structured) struct Policy {
    #[cfg(feature = "makoto-counts")]
    rust: u8,
}

impl Policy {
    #[inline]
    pub(in crate::structured) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountConjunctBudget, CountConjunctCompare, CountConjunctPass, Counts, reference,
            };
            let rust = match reference() {
                Some(Counts) => u8::MAX,
                Some(CountConjunctPass) => PASS,
                Some(CountConjunctBudget) => BUDGET,
                Some(CountConjunctCompare) => COMPARE,
                _ => 0,
            };
            Self { rust }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    pub(in crate::structured) fn pass(self, range: bool, pass: bool) -> bool {
        #[cfg(feature = "makoto-counts")]
        if self.rust & PASS == 0 {
            return inline::predicate_makoto_6kasumi_6sparse_scheduled(range.into(), pass.into());
        }
        range == pass
    }

    #[inline]
    pub(in crate::structured) fn budget(self, budget: usize, estimate: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if self.rust & BUDGET == 0 {
            return inline::makoto_6kasumi_6sparse_minimum(budget as u64, estimate as u64) as usize;
        }
        budget.min(estimate)
    }

    #[inline]
    pub(in crate::structured) fn compare(self, a: Rank, b: Rank) -> Ordering {
        #[cfg(feature = "makoto-counts")]
        if self.rust & COMPARE == 0 {
            return inline::flag_order_makoto_6kasumi_6sparse_priority(
                a.0, a.1 as u64, a.2 as u64, b.0, b.1 as u64, b.2 as u64,
            );
        }
        a.cmp(&b)
    }
}

#[cfg(all(test, feature = "makoto-counts"))]
thread_local! {
    static REACHED: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(in crate::structured) fn observe(bit: u8) {
    REACHED.set(REACHED.get() | bit);
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_conjunct() -> u8 {
    REACHED.take()
}
