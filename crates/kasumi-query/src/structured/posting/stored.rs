//! Keep the three stored posting decisions independent of resident planning.
#[cfg(feature = "makoto-counts")]
use super::inline;

#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const STOP: u8 = 1;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const ADOPT: u8 = 2;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const LIMIT: u8 = 4;

#[derive(Clone, Copy, Default)]
pub(in crate::structured) struct Policy {
    #[cfg(feature = "makoto-counts")]
    pub(super) rust: u8,
}

impl Policy {
    #[inline]
    pub(in crate::structured) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountStoredAdopt, CountStoredLimit, CountStoredStop, Counts, reference,
            };
            let rust = match reference() {
                Some(Counts) => u8::MAX,
                Some(CountStoredStop) => STOP,
                Some(CountStoredAdopt) => ADOPT,
                Some(CountStoredLimit) => LIMIT,
                _ => 0,
            };
            Self { rust }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    pub(in crate::structured) fn stop(self, survivors: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if self.rust & STOP == 0 {
            return inline::predicate_makoto_6kasumi_7posting_empty(survivors as u64);
        }
        survivors == 0
    }

    #[inline]
    pub(in crate::structured) fn adopt(self, union: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if self.rust & ADOPT == 0 {
            return inline::predicate_makoto_6kasumi_7posting_empty(union as u64);
        }
        union == 0
    }

    // A distinct ID needs the next zero-based slot. Test before reserving it.
    #[inline]
    pub(in crate::structured) fn fits(self, size: usize, cap: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if self.rust & LIMIT == 0 {
            return inline::predicate_makoto_6kasumi_7posting_visit(size as u64, cap as u64);
        }
        size < cap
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
pub(crate) fn take_stored() -> u8 {
    REACHED.take()
}
