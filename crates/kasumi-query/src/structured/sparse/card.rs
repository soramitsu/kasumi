//! Non-range cardinality estimates. The caller retains fallible lookups and
//! distinguishes unknown estimates from every possible machine-word count.
#[cfg(feature = "makoto-counts")]
use super::inline;
#[cfg(feature = "makoto-counts")]
use crate::structured::posting;

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

// The seven sites can switch independently, even when they reuse an export.
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const MIN: u8 = 1;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const SUM: u8 = 2;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const CAP: u8 = 4;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const LIST: u8 = 8;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const ROUTE: u8 = 16;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const MISSING: u8 = 32;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const ABSENT: u8 = 64;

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
                CountCardAbsent, CountCardCap, CountCardList, CountCardMin, CountCardMissing,
                CountCardRoute, CountCardSum, Counts, reference,
            };
            let rust = match reference() {
                Some(Counts) => u8::MAX,
                Some(CountCardMin) => MIN,
                Some(CountCardSum) => SUM,
                Some(CountCardCap) => CAP,
                Some(CountCardList) => LIST,
                Some(CountCardRoute) => ROUTE,
                Some(CountCardMissing) => MISSING,
                Some(CountCardAbsent) => ABSENT,
                _ => 0,
            };
            Self { rust }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    pub(in crate::structured) fn minimum(self, best: usize, next: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if self.rust & MIN == 0 {
            return inline::makoto_6kasumi_6sparse_minimum(best as u64, next as u64) as usize;
        }
        best.min(next)
    }

    #[inline]
    pub(in crate::structured) fn sum(self, total: usize, next: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if self.rust & SUM == 0 {
            return posting::saturating_rows(total as u64, next as u64) as usize;
        }
        total.saturating_add(next)
    }

    #[inline]
    pub(in crate::structured) fn cap(self, total: usize, universe: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if self.rust & CAP == 0 {
            return inline::makoto_6kasumi_6sparse_minimum(total as u64, universe as u64) as usize;
        }
        total.min(universe)
    }

    #[inline]
    pub(in crate::structured) fn list(self, total: usize, count: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if self.rust & LIST == 0 {
            return posting::saturating_rows(total as u64, count as u64) as usize;
        }
        total.saturating_add(count)
    }

    #[inline]
    pub(in crate::structured) fn route(self, wanted: bool, resident: bool) -> u8 {
        #[cfg(feature = "makoto-counts")]
        if self.rust & ROUTE == 0 {
            return inline::flags_makoto_6kasumi_6sparse_existence(wanted, resident);
        }
        if wanted {
            0
        } else if resident {
            1
        } else {
            2
        }
    }

    #[inline]
    pub(in crate::structured) fn missing(self, count: usize, universe: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if self.rust & MISSING == 0 {
            return inline::makoto_6kasumi_6sparse_minimum(count as u64, universe as u64) as usize;
        }
        count.min(universe)
    }

    #[inline]
    pub(in crate::structured) fn absent(self, universe: usize, present: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if self.rust & ABSENT == 0 {
            return posting::saturating_minus(universe as u64, present as u64) as usize;
        }
        universe.saturating_sub(present)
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
pub(crate) fn take_card() -> u8 {
    REACHED.take()
}
