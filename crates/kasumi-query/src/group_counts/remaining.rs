//! Upper bound on matches in postings still to be visited.

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The byte export accompanies the native Boolean.
mod inline {
    include!("../../makoto/remaining/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[inline]
pub(super) fn empty<const RUST: bool>(left: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::predicate_makoto_6kasumi_9remaining_empty(left as u64);
    }
    left == 0
}

#[inline]
pub(super) fn consume<const RUST: bool>(left: usize, count: usize) -> Option<usize> {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        let mut next = 0;
        let ok = inline::makoto_6kasumi_9remaining_consume(left as u64, count as u64, &mut next);
        return (ok == 1).then_some(next as usize);
    }
    left.checked_sub(count)
}
