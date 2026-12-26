//! Count postings equal to the best attainable length, in tie order.

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // Only differential tests call the all-input entry.
mod inline {
    include!("../../makoto/winner/inline.rs");
}

#[cfg(feature = "makoto-counts")]
pub(super) use inline::active_makoto_6kasumi_6winner_step::Counter;

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

// Every live probe starts at zero and stops on its limit-th winner.
// The Rust reference retains that invariant. The public Makoto export
// additionally handles a full or empty page without overflowing.
#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
pub(super) fn rust_step(winners: usize, length: usize, best: usize, limit: usize) -> (usize, bool) {
    if length == best {
        let next = winners + 1;
        (next, next == limit)
    } else {
        (winners, false)
    }
}
