//! Search hits sort by descending score and then by ascending document ID.
//! Absent scores tie with positive zero. In particular, negative zero remains
//! distinct and an ID can break a NaN tie only for identical bit patterns.
use std::cmp::Ordering;

#[cfg(any(feature = "makoto-rank", feature = "makoto-counts"))]
#[allow(dead_code)] // Only parity tests use the numeric ID order.
mod inline {
    include!("../makoto/rank/inline.rs");
}

#[cfg(feature = "makoto-counts")]
pub(crate) use inline::ordering_makoto_6kasumi_4rank_id as id_order;

#[cfg(all(test, any(feature = "makoto-rank", feature = "makoto-counts")))]
pub(crate) fn c_id(left: &str, right: &str) -> u8 {
    #[repr(C)]
    struct Bytes {
        data: *const u8,
        len: u64,
    }
    unsafe extern "C" {
        fn makoto_6kasumi_4rank_id(left: *const Bytes, right: *const Bytes) -> u8;
    }
    let read = |id: &str| Bytes {
        data: id.as_ptr(),
        len: id.len() as u64,
    };
    // SAFETY: Both strings are live for the call. The generated comparator
    // reads the given lengths synchronously and retains neither descriptor.
    unsafe { makoto_6kasumi_4rank_id(&read(left), &read(right)) }
}

#[cfg(all(test, feature = "makoto-rank"))]
mod bench;
#[cfg(all(test, feature = "makoto-rank"))]
mod parity;
#[cfg(all(test, feature = "makoto-rank"))]
mod query_bench;

#[cfg(not(feature = "makoto-rank"))]
pub(crate) use rust_compare as compare;

#[cfg(not(all(test, feature = "makoto-rank")))]
pub(crate) use compare as query_compare;

// Scope backend selection to full test queries. The comparator benchmarks
// call each implementation directly.
#[cfg(all(test, feature = "makoto-rank"))]
#[inline]
pub(crate) fn query_compare(
    left: Option<f32>,
    left_id: &str,
    right: Option<f32>,
    right_id: &str,
) -> Ordering {
    if crate::paired_bench::Ranking.use_rust() {
        rust_compare(left, left_id, right, right_id)
    } else {
        compare(left, left_id, right, right_id)
    }
}

#[cfg(any(test, not(feature = "makoto-rank")))]
#[inline]
fn rust_score(left: Option<f32>, right: Option<f32>) -> Ordering {
    right
        .unwrap_or_default()
        .total_cmp(&left.unwrap_or_default())
}

#[cfg(any(test, not(feature = "makoto-rank")))]
#[inline]
pub(crate) fn rust_compare(
    left: Option<f32>,
    left_id: &str,
    right: Option<f32>,
    right_id: &str,
) -> Ordering {
    rust_score(left, right).then_with(|| left_id.cmp(right_id))
}

#[cfg(feature = "makoto-rank")]
#[inline]
fn score(left: Option<f32>, right: Option<f32>) -> Ordering {
    let rank = inline::makoto_6kasumi_4rank_score(
        left.unwrap_or_default().to_bits(),
        right.unwrap_or_default().to_bits(),
    );
    // Decode the three valid tags directly. After inlining, the optimizer
    // can reuse the ordering produced by the generated integer comparison.
    match rank {
        0 => Ordering::Less,
        1 => Ordering::Equal,
        2 => Ordering::Greater,
        _ => unreachable!("unexpected score comparison status {rank}"),
    }
}

#[cfg(feature = "makoto-rank")]
#[inline]
pub(crate) fn compare(
    left: Option<f32>,
    left_id: &str,
    right: Option<f32>,
    right_id: &str,
) -> Ordering {
    score(left, right).then_with(|| {
        inline::ordering_makoto_6kasumi_4rank_id(left_id.as_bytes(), right_id.as_bytes())
    })
}
