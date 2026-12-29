//! Bound the prefix shared by the candidate and posting intervals in bytes.

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // Keep the scalar exports next to the native Option and bool.
mod inline {
    include!("../../../makoto/offset/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[inline]
pub(super) fn reserve<const RUST: bool>(width: usize) -> Option<usize> {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::checked_makoto_6kasumi_6offset_reserve(width as u64)
            .map(|shared| shared as usize);
    }
    width.checked_sub(8)
}

#[inline]
pub(super) fn required<const RUST: bool>(shared: usize) -> usize {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::makoto_6kasumi_6offset_required(shared as u64) as usize;
    }
    shared.min(8)
}

#[inline]
pub(super) fn bound<const RUST: bool>(shared: usize, width: usize) -> usize {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::makoto_6kasumi_6offset_bound(shared as u64, width as u64) as usize;
    }
    shared.min(width)
}

#[inline]
pub(super) fn enough<const RUST: bool>(shared: usize, required: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::predicate_makoto_6kasumi_6offset_enough(shared as u64, required as u64);
    }
    shared >= required
}

#[inline]
pub(super) fn common<const RUST: bool>(first: &[u8], other: &[u8]) -> usize {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::makoto_6kasumi_6offset_common(first, other);
    }
    if first == other {
        return first.len();
    }
    other.iter().zip(first).take_while(|(a, b)| a == b).count()
}

// The running prefix is bounded by the first ID from its initial reserve.
// The generated entry also handles arbitrary limits for other callers.
#[inline]
pub(super) fn bounded<const RUST: bool>(first: &[u8], other: &[u8], limit: usize) -> usize {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::bounded_makoto_6kasumi_6offset_common(first, other, limit);
    }
    let n = bound::<RUST>(limit, other.len());
    common::<RUST>(&first[..n], &other[..n])
}
