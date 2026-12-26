//! Decide when a candidate fits the tiny representation and when a
//! comparison can use fixed offsets for both overlapping loads.

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The scalar admission export accompanies its predicate.
mod inline {
    include!("../../../makoto/tiny/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[inline]
pub(super) fn admit<const RUST: bool>(width: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::predicate_makoto_6kasumi_4tiny_admit(width as u64);
    }
    width <= 7
}

#[inline]
pub(super) fn fixed<const RUST: bool>(width: usize, owner: usize, expected: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::makoto_6kasumi_4tiny_fixed(width as u64, owner as u64, expected as u64)
            == 1;
    }
    width == expected && owner == expected
}
