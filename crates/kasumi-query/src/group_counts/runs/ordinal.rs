//! Rank only strings that still have deferred counts. The caller already
//! drained retained groups and excludes the missing and null slots.
use super::{CountRank, MAX_STRINGS};

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The total exports accompany the predicates and slot.
mod inline {
    const _: () = assert!(super::MAX_STRINGS == 64);
    include!("../../../makoto/ordinal/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;
#[cfg(all(test, feature = "makoto-counts"))]
mod selection;

#[inline]
fn nonempty(count: u64, _rust: bool) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !_rust {
        return inline::predicate_makoto_6kasumi_7ordinal_nonempty(count);
    }
    count > 0
}

#[inline]
fn advance(used: usize, _rust: bool) -> usize {
    #[cfg(feature = "makoto-counts")]
    if !_rust {
        use inline::slot_makoto_6kasumi_7ordinal_advance::Slot;
        return Slot::new(used as u64)
            .expect("ordinal slot was just filled")
            .advance() as usize;
    }
    used + 1
}

#[inline]
fn partition(limit: usize, used: usize, _rust: bool) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !_rust {
        return inline::predicate_makoto_6kasumi_7ordinal_partition(limit as u64, used as u64);
    }
    limit < used
}

#[inline]
fn collect(counts: &[u64], out: &mut [u8; MAX_STRINGS], rust: bool) -> usize {
    debug_assert!(counts.len() <= MAX_STRINGS);
    let mut used = 0;
    for (i, &count) in counts.iter().enumerate() {
        if nonempty(count, rust) {
            out[used] = i as u8;
            used = advance(used, rust);
        }
    }
    used
}

#[inline]
pub(super) fn winners<'a>(
    counts: &[u64],
    rank: CountRank,
    out: &'a mut [u8; MAX_STRINGS],
) -> &'a [u8] {
    #[cfg(all(test, feature = "makoto-counts"))]
    let (rust_collect, rust_partition) = {
        use crate::paired_bench::{CountOrdinal, CountPartition, Counts, reference};
        let component = reference();
        (
            matches!(component, Some(Counts | CountOrdinal)),
            matches!(component, Some(Counts | CountPartition)),
        )
    };
    #[cfg(not(all(test, feature = "makoto-counts")))]
    let (rust_collect, rust_partition) = (
        !cfg!(feature = "makoto-counts"),
        !cfg!(feature = "makoto-counts"),
    );

    let used = collect(counts, out, rust_collect);
    let ordinals = &mut out[..used];
    let split = partition(rank.limit, used, rust_partition);
    #[cfg(all(test, feature = "makoto-counts"))]
    super::super::makoto::ordered_pages::observed_ordinals(used, split);
    if split {
        // The pivot is the first excluded ordinal. An equal limit keeps
        // the entire prefix in dictionary order and needs no pivot.
        let (winners, _, _) = ordinals.select_nth_unstable_by_key(rank.limit, |&i| {
            super::super::priority(
                counts[usize::from(i)],
                i,
                rank.descending,
                rank.reverse_ties,
            )
        });
        winners
    } else {
        ordinals
    }
}
