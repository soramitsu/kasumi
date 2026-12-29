//! Decide whether the current candidate or tree key can supply a word.

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The scalar exact export accompanies its predicate.
mod inline {
    include!("../../../makoto/eligibility/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[inline]
pub(super) fn exact<const RUST: bool>(width: usize, expected: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::predicate_makoto_6kasumi_11eligibility_exact(width as u64, expected as u64);
    }
    width == expected
}

#[inline]
pub(super) fn fits<const RUST: bool>(width: usize, offset: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::makoto_6kasumi_11eligibility_fits(width as u64, offset as u64) == 1;
    }
    width.checked_sub(offset).is_some_and(|left| left >= 8)
}

#[inline]
pub(super) fn word<const RUST: bool>(bytes: &[u8], offset: usize) -> Option<&[u8; 8]> {
    if RUST {
        return bytes.get(offset..)?.first_chunk();
    }
    fits::<RUST>(bytes.len(), offset).then(|| bytes[offset..].first_chunk().unwrap())
}
