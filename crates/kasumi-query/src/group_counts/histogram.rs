//! Accumulate disjoint candidate contributions in dictionary order.
//! A cursor run and its tail consume each candidate at most once. A single
//! stream fits its set length, a pair fits the admitted sum of its lengths,
//! and the outer IN merge fits the half-collection cutoff.
use super::classify::MAX_VALUES;

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The total functions accompany the carry-producing entries.
mod inline {
    include!("../../makoto/histogram/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod bins;
#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;
#[cfg(all(test, feature = "makoto-counts"))]
mod matched;

#[inline]
fn rust_reference() -> bool {
    #[cfg(all(test, feature = "makoto-counts"))]
    {
        use crate::paired_bench::{CountHistogram, Counts};
        Counts.use_rust() || CountHistogram.use_rust()
    }
    #[cfg(not(all(test, feature = "makoto-counts")))]
    {
        !cfg!(feature = "makoto-counts")
    }
}

#[inline]
#[cfg(feature = "makoto-counts")]
pub(super) fn checked_add(total: usize, count: usize) -> Option<usize> {
    inline::checked_makoto_6kasumi_9histogram_merge(total as u64, count as u64)
        .map(|sum| sum as usize)
}

#[inline]
fn add<const RUST: bool>(total: usize, count: usize) -> usize {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        let (sum, overflow) =
            inline::overflowing_makoto_6kasumi_9histogram_merge(total as u64, count as u64);
        debug_assert!(!overflow);
        return sum as usize;
    }
    total + count
}

#[inline]
fn increment<const RUST: bool>(total: usize) -> usize {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return increment_u64::<false>(total as u64) as usize;
    }
    total + 1
}

#[inline]
fn increment_u64<const RUST: bool>(total: u64) -> u64 {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        let (sum, overflow) = inline::overflowing_makoto_6kasumi_9histogram_increment(total);
        debug_assert!(!overflow);
        return sum;
    }
    total + 1
}

// Each document outside the eight-seed sample contributes at most once.
// The number of remaining candidates bounds every string, null or missing bin.
#[inline]
pub(super) fn bin_increment(total: u64, rust: bool) -> u64 {
    if rust {
        increment_u64::<true>(total)
    } else {
        increment_u64::<false>(total)
    }
}

// Unlike a bin increment, adding to an existing result must expose overflow.
// Keep the full accumulator width even when the Rust host uses smaller indices.
#[inline]
pub(super) fn checked_add_u64(total: u64, count: u64, _rust: bool) -> Option<u64> {
    #[cfg(feature = "makoto-counts")]
    if !_rust {
        return inline::checked_makoto_6kasumi_9histogram_merge(total, count);
    }
    total.checked_add(count)
}

// Both scans advance once per consumed ID. Their counts fit the candidate
// posting, including when the scan stops at its first miss. Select the
// implementation once per scan and keep each caller's original count type.
#[inline]
pub(super) fn shared_step() -> impl Fn(usize) -> usize {
    #[cfg(all(test, feature = "makoto-counts"))]
    let rust = {
        use crate::paired_bench::{CountShared, Counts};
        matches!(crate::paired_bench::reference(), Some(Counts | CountShared))
    };
    #[cfg(not(all(test, feature = "makoto-counts")))]
    let rust = !cfg!(feature = "makoto-counts");
    move |count| {
        if rust {
            increment::<true>(count)
        } else {
            increment::<false>(count)
        }
    }
}

#[inline]
pub(super) fn tail_step() -> impl Fn(u64) -> u64 {
    #[cfg(all(test, feature = "makoto-counts"))]
    let rust = {
        use crate::paired_bench::{CountTail, Counts};
        matches!(crate::paired_bench::reference(), Some(Counts | CountTail))
    };
    #[cfg(not(all(test, feature = "makoto-counts")))]
    let rust = !cfg!(feature = "makoto-counts");
    move |count| {
        if rust {
            increment_u64::<true>(count)
        } else {
            increment_u64::<false>(count)
        }
    }
}

#[inline]
fn merge_bins<const RUST: bool>(bins: &mut [usize; MAX_VALUES], partial: [usize; MAX_VALUES]) {
    for (bin, count) in bins.iter_mut().zip(partial) {
        *bin = add::<RUST>(*bin, count);
    }
}

#[inline]
pub(super) fn merge(bins: &mut [usize; MAX_VALUES], partial: [usize; MAX_VALUES]) {
    if rust_reference() {
        merge_bins::<true>(bins, partial);
    } else {
        merge_bins::<false>(bins, partial);
    }
}

#[inline]
pub(super) fn singleton(bin: &mut usize) {
    *bin = if rust_reference() {
        increment::<true>(*bin)
    } else {
        increment::<false>(*bin)
    };
}

#[inline]
pub(super) fn prefix(bin: &mut usize, run: usize) {
    #[cfg(all(test, feature = "makoto-counts"))]
    {
        use crate::paired_bench::{CountPrefix, Counts};
        if Counts.use_rust() || CountPrefix.use_rust() {
            *bin = add::<true>(*bin, run);
            return;
        }
    }
    *bin = add::<{ !cfg!(feature = "makoto-counts") }>(*bin, run);
}

#[inline]
pub(super) fn hits() -> impl Fn(&mut usize) {
    // Choose the implementation once, before walking the tail. In production
    // this flag is constant and the update inlines to a single addition.
    #[cfg(all(test, feature = "makoto-counts"))]
    let rust = {
        use crate::paired_bench::{CountRemaining, Counts};
        Counts.use_rust() || CountRemaining.use_rust()
    };
    #[cfg(not(all(test, feature = "makoto-counts")))]
    let rust = !cfg!(feature = "makoto-counts");
    move |bin| {
        *bin = if rust {
            increment::<true>(*bin)
        } else {
            increment::<false>(*bin)
        };
    }
}
