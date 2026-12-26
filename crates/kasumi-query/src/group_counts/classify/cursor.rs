//! The cursor only runs after the host checks ownership of the first candidate.
//! Keep the decisions independent of iterator state and memory admission.

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[cfg(any(test, not(feature = "makoto-counts")))]
mod rust {
    #[inline]
    pub fn eligible(total: usize) -> bool {
        total >= 64
    }

    #[inline]
    pub fn posting(length: usize, total: usize) -> bool {
        length <= total.saturating_mul(16)
    }

    // Only called for an eligible total and an admitted posting.
    #[inline]
    pub fn lookahead(length: usize, total: usize) -> usize {
        2 * length.div_ceil(total)
    }

    #[inline]
    pub fn pair(left: usize, right: usize) -> bool {
        left.min(right) >= 64
    }
}

#[cfg(feature = "makoto-counts")]
mod makoto {
    mod inline {
        include!("../../../makoto/cursor/inline.rs");
    }

    #[inline]
    pub fn eligible(total: usize) -> bool {
        inline::makoto_6kasumi_6cursor_eligible(total as u64) == 1
    }

    #[inline]
    pub fn posting(length: usize, total: usize) -> bool {
        inline::makoto_6kasumi_6cursor_posting(length as u64, total as u64) == 1
    }

    #[inline]
    pub fn lookahead(length: usize, total: usize) -> usize {
        inline::makoto_6kasumi_6cursor_lookahead(length as u64, total as u64) as usize
    }

    #[inline]
    pub fn pair(left: usize, right: usize) -> bool {
        inline::makoto_6kasumi_6cursor_pair(left as u64, right as u64) == 1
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

    select!(eligible(total) -> bool);
    select!(posting(length, total) -> bool);
    select!(lookahead(length, total) -> usize);
    select!(pair(left, right) -> bool);
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) use paired::*;
