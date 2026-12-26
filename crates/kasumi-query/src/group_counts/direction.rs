//! Resolve the leading count and the first group direction in a ranked order.
use super::GroupSort;

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[cfg(feature = "makoto-counts")]
mod inline {
    include!("../../makoto/direction/inline.rs");
}

#[cfg(any(test, not(feature = "makoto-counts")))]
#[inline]
fn rust(keys: &[(GroupSort, bool)]) -> Option<(bool, bool)> {
    let &(GroupSort::Value(_), descending) = keys.first()? else {
        return None;
    };
    let reverse_ties = keys
        .iter()
        .find_map(|(key, descending)| matches!(key, GroupSort::Group(_)).then_some(*descending))
        .unwrap_or(false);
    Some((descending, reverse_ties))
}

// The count planner accepts only one group field and document counts, so
// positions within the group and value arrays do not affect the decisions.
#[cfg(feature = "makoto-counts")]
#[inline]
fn encode(key: Option<&(GroupSort, bool)>) -> (u8, u8) {
    match key {
        None => (0, 0),
        Some((GroupSort::Group(_), desc)) => (1, u8::from(*desc)),
        Some((GroupSort::Value(_), desc)) => (2, u8::from(*desc)),
    }
}

#[cfg(feature = "makoto-counts")]
#[inline]
fn decode(tag: u8) -> Option<bool> {
    match tag {
        0 => None,
        1 => Some(false),
        2 => Some(true),
        _ => unreachable!("invalid count direction tag"),
    }
}

#[cfg(feature = "makoto-counts")]
#[inline]
fn makoto(keys: &[(GroupSort, bool)]) -> Option<(bool, bool)> {
    let mut keys = keys.iter();
    let (kind, desc) = encode(keys.next());
    let descending = decode(inline::makoto_6kasumi_9direction_lead(kind, desc))?;
    let tie = |key| {
        let (kind, desc) = encode(key);
        decode(inline::makoto_6kasumi_9direction_tie(kind, desc))
    };
    let reverse_ties = keys.find_map(|key| tie(Some(key))).or_else(|| tie(None))?;
    Some((descending, reverse_ties))
}

#[inline]
pub(super) fn resolve(keys: &[(GroupSort, bool)]) -> Option<(bool, bool)> {
    #[cfg(feature = "makoto-counts")]
    {
        #[cfg(test)]
        if crate::paired_bench::Counts.use_rust() || crate::paired_bench::CountDirection.use_rust()
        {
            return rust(keys);
        }
        makoto(keys)
    }
    #[cfg(not(feature = "makoto-counts"))]
    rust(keys)
}
