//! Account for one new posting after the caller fills its fixed-array slot.
#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The total advance entry accompanies the checked slot.
mod inline {
    const _: () = assert!(super::super::intake::MAX_POSTINGS == 8);
    include!("../../makoto/tally/inline.rs");
}

#[cfg(feature = "makoto-counts")]
use inline::slot_makoto_6kasumi_5tally_advance::Slot;

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[inline]
fn rust_reference() -> bool {
    #[cfg(all(test, feature = "makoto-counts"))]
    {
        use crate::paired_bench::{CountTally, Counts};
        Counts.use_rust() || CountTally.use_rust()
    }
    #[cfg(not(all(test, feature = "makoto-counts")))]
    {
        !cfg!(feature = "makoto-counts")
    }
}

#[inline]
#[cfg(feature = "makoto-counts")]
fn prepared(slot: Slot, matched: usize, length: usize) -> (usize, usize) {
    (
        slot.advance() as usize,
        inline::makoto_6kasumi_5tally_accumulate(matched as u64, length as u64) as usize,
    )
}

#[inline]
fn step<const RUST: bool>(distinct: usize, matched: usize, length: usize) -> (usize, usize) {
    debug_assert!(distinct < super::intake::MAX_POSTINGS);
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        let slot = Slot::new(distinct as u64).expect("posting slot was just filled");
        return prepared(slot, matched, length);
    }
    (distinct + 1, matched.saturating_add(length))
}

#[inline]
pub(super) fn record(distinct: usize, matched: usize, length: usize) -> (usize, usize) {
    if rust_reference() {
        step::<true>(distinct, matched, length)
    } else {
        step::<false>(distinct, matched, length)
    }
}
