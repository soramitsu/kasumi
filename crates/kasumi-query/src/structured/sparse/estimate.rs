//! Select the implementation once, before visiting any postings.
#[cfg(feature = "makoto-counts")]
use super::inline;
use crate::structured::RANGE_ESTIMATE_BUDGET;

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[derive(Default, Clone, Copy)]
pub(in crate::structured) struct Policy {
    #[cfg(feature = "makoto-counts")]
    rust_limit: bool,
    #[cfg(feature = "makoto-counts")]
    rust_add: bool,
    #[cfg(feature = "makoto-counts")]
    rust_stop: bool,
    #[cfg(feature = "makoto-counts")]
    rust_broad: bool,
}

impl Policy {
    #[inline]
    pub(in crate::structured) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountEstimateAdd, CountEstimateBroad, CountEstimateLimit, CountEstimateStop,
                Counts, reference,
            };
            let component = reference();
            Self {
                rust_limit: matches!(component, Some(Counts | CountEstimateLimit)),
                rust_add: matches!(component, Some(Counts | CountEstimateAdd)),
                rust_stop: matches!(component, Some(Counts | CountEstimateStop)),
                rust_broad: matches!(component, Some(Counts | CountEstimateBroad)),
            }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    pub(in crate::structured) fn limit(self, budget: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_limit {
            return inline::makoto_6kasumi_6sparse_limit(budget as u64) as usize;
        }
        budget.min(RANGE_ESTIMATE_BUDGET)
    }

    #[inline]
    pub(in crate::structured) fn add(self, total: usize, length: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_add {
            return crate::structured::posting::saturating_rows(total as u64, length as u64)
                as usize;
        }
        total.saturating_add(length)
    }

    #[inline]
    pub(in crate::structured) fn stop(self, total: usize, visited: usize, limit: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_stop {
            return inline::makoto_6kasumi_6sparse_stop(total as u64, visited as u64, limit as u64)
                == 1;
        }
        total > limit || visited >= limit
    }

    #[inline]
    pub(in crate::structured) fn broad(self, universe: usize, total: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.rust_broad {
            return inline::makoto_6kasumi_6sparse_broad(universe as u64, total as u64) as usize;
        }
        universe.max(total)
    }
}

// Record the decisions reached once per estimate, outside the posting loop.
#[cfg(all(test, feature = "makoto-counts"))]
thread_local! {
    static REACHED: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(in crate::structured) fn observe(mask: u8) {
    REACHED.set(REACHED.get() | mask);
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_estimate() -> u8 {
    REACHED.take()
}
