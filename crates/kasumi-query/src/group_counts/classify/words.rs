//! Order the big-endian words already checked and loaded by the classifier.
use std::cmp::Ordering;

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // Keep the scalar tag entry alongside its native Ordering.
mod inline {
    include!("../../../makoto/words/inline.rs");
}

#[cfg(feature = "makoto-counts")]
#[inline]
fn order(tag: u8) -> Ordering {
    match tag {
        0 => Ordering::Less,
        1 => Ordering::Equal,
        2 => Ordering::Greater,
        _ => unreachable!("invalid ID order {tag}"),
    }
}

#[inline]
pub(super) fn join<const RUST: bool>(first: u32, last: u32) -> u64 {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::makoto_6kasumi_5words_join(first, last);
    }
    (u64::from(first) << 32) | u64::from(last)
}

#[inline]
pub(super) fn word<const RUST: bool>(left: u64, right: u64) -> Ordering {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::ordering_makoto_6kasumi_5words_word(left, right);
    }
    left.cmp(&right)
}

#[inline]
pub(super) fn pair<const RUST: bool>(
    left: u64,
    tail: u64,
    right: u64,
    end: impl FnOnce() -> u64,
) -> Ordering {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return order(inline::makoto_6kasumi_5words_pair(left, tail, right, end()));
    }
    // Preserve the original comparator's lazy load on a first-word tie.
    left.cmp(&right).then_with(|| tail.cmp(&end()))
}

// The caller has checked equal widths in 8..=16. At exactly eight
// bytes the first and last words are the same on each side. A search
// reads the last word of an ID only if its first word ties. The first
// read has checked the width, so the later one cannot fail.
#[inline]
pub(super) fn window<const RUST: bool>(left: u64, tail: u64, bytes: &[u8]) -> Ordering {
    let right = u64::from_be_bytes(*bytes.first_chunk().unwrap());
    let end = || u64::from_be_bytes(*bytes.last_chunk().unwrap());
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        let tails = (bytes.len() != 8).then_some(|| (tail, end()));
        return inline::lazy_ordering_makoto_6kasumi_5words_pair(left, right, tails);
    }
    pair::<true>(left, tail, right, end)
}
