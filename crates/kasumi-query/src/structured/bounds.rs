//! Pair counts and posting length bounds for a complete scalar partition.
use std::ops::RangeInclusive;

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[cfg(any(test, not(feature = "makoto-counts")))]
mod rust {
    use super::RangeInclusive;

    #[inline]
    pub fn pairs(n: usize) -> u128 {
        n as u128 * n.saturating_sub(1) as u128 / 2
    }

    #[inline]
    pub fn whole(
        rows: usize,
        values: usize,
        max: usize,
        equal_pairs: u128,
    ) -> RangeInclusive<usize> {
        let min = rows.saturating_sub(values.saturating_sub(1).saturating_mul(max));
        if min != max && values != 0 {
            let size = rows / values;
            let extra = rows % values;
            if equal_pairs == values as u128 * pairs(size) + (extra * size) as u128 {
                return size..=size + usize::from(extra != 0);
            }
        }
        min.max(1)..=max
    }
}

#[cfg(feature = "makoto-counts")]
mod makoto {
    use super::RangeInclusive;

    mod inline {
        include!("../../makoto/bounds/inline.rs");
    }

    #[inline]
    pub fn pairs(n: usize) -> u128 {
        let mut high = 0;
        let low = inline::makoto_6kasumi_6bounds_pairs(n as u64, &mut high);
        (u128::from(high) << 64) | u128::from(low)
    }

    #[inline]
    pub fn whole(
        rows: usize,
        values: usize,
        max: usize,
        equal_pairs: u128,
    ) -> RangeInclusive<usize> {
        let mut upper = 0;
        let lower = inline::makoto_6kasumi_6bounds_whole(
            rows as u64,
            values as u64,
            max as u64,
            (equal_pairs >> 64) as u64,
            equal_pairs as u64,
            &mut upper,
        );
        lower as usize..=upper as usize
    }
}

#[cfg(all(feature = "makoto-counts", not(test)))]
pub(crate) use makoto::pairs;
#[cfg(all(feature = "makoto-counts", not(test)))]
pub(super) use makoto::whole;
#[cfg(not(feature = "makoto-counts"))]
pub(crate) use rust::pairs;
#[cfg(not(feature = "makoto-counts"))]
pub(super) use rust::whole;

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn pairs(n: usize) -> u128 {
    if crate::paired_bench::Counts.use_rust() {
        rust::pairs(n)
    } else {
        makoto::pairs(n)
    }
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(super) fn whole(
    rows: usize,
    values: usize,
    max: usize,
    equal_pairs: u128,
) -> RangeInclusive<usize> {
    if crate::paired_bench::Counts.use_rust() {
        rust::whole(rows, values, max, equal_pairs)
    } else {
        makoto::whole(rows, values, max, equal_pairs)
    }
}
