//! Lowest-count heap decisions for nonempty postings visited in tie order.

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The byte exports remain available alongside the predicates.
mod inline {
    include!("../../makoto/lowest/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[inline]
pub(super) fn stop<const RUST: bool>(cutoff: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::predicate_makoto_6kasumi_6lowest_stop(cutoff as u64);
    }
    cutoff == 1
}

#[inline]
pub(super) fn replace<const RUST: bool>(count: usize, cutoff: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::predicate_makoto_6kasumi_6lowest_replace(count as u64, cutoff as u64);
    }
    count < cutoff
}
