//! Count singleton seeds until a run saves a read or the sample fills.
//! The caller keeps the borrowed seed IDs and stops at the eighth slot.

pub(super) const CAPACITY: usize = 8;

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The C-compatible tags accompany the Boolean predicates.
mod inline {
    include!("../../../makoto/sample/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

pub(super) struct Sample {
    active: bool,
    len: usize,
    #[cfg(all(test, feature = "makoto-counts"))]
    rust: bool,
}

impl Sample {
    #[inline]
    pub(super) fn new(matched: usize) -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        let rust = {
            use crate::paired_bench::{CountSample, Counts, reference};
            matches!(reference(), Some(Counts | CountSample))
        };
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let rust = !cfg!(feature = "makoto-counts");
        Self {
            active: start(matched, rust),
            len: 0,
            #[cfg(all(test, feature = "makoto-counts"))]
            rust,
        }
    }

    #[inline]
    fn use_rust(&self) -> bool {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            self.rust
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        {
            !cfg!(feature = "makoto-counts")
        }
    }

    #[inline]
    pub(super) fn record(&mut self, run: u64) -> Option<usize> {
        if !self.active {
            return None;
        }
        let next = advance(self.len, run, self.use_rust());
        if next == 0 {
            self.active = false;
            return None;
        }
        let slot = self.len;
        self.len = next;
        Some(slot)
    }

    #[inline]
    pub(super) fn full(&self) -> bool {
        filled(self.len, self.use_rust())
    }
}

#[inline]
fn start(matched: usize, _rust: bool) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !_rust {
        return inline::predicate_makoto_6kasumi_6sample_start(matched as u64);
    }
    matched > CAPACITY
}

#[inline]
fn advance(len: usize, run: u64, _rust: bool) -> usize {
    #[cfg(feature = "makoto-counts")]
    if !_rust {
        return inline::makoto_6kasumi_6sample_record(len as u64, run) as usize;
    }
    if run > 1 || len >= CAPACITY {
        0
    } else {
        len + 1
    }
}

#[inline]
fn filled(len: usize, _rust: bool) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !_rust {
        return inline::predicate_makoto_6kasumi_6sample_full(len as u64);
    }
    len == CAPACITY
}
