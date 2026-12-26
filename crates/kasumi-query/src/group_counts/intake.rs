//! Cheap guards before collecting or deduplicating IN postings.
use super::{ScalarType, classify};

pub(super) const MAX_POSTINGS: usize = 8;

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The numeric dictionary export accompanies its Boolean entry.
mod inline {
    // Keep the host's fixed arrays in sync with the two source contracts.
    const _: () = assert!(super::MAX_POSTINGS == 8 && super::classify::MAX_VALUES == 8);
    include!("../../makoto/intake/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[inline]
fn rust_reference() -> bool {
    #[cfg(all(test, feature = "makoto-counts"))]
    {
        use crate::paired_bench::{CountIntake, Counts};
        Counts.use_rust() || CountIntake.use_rust()
    }
    #[cfg(not(all(test, feature = "makoto-counts")))]
    {
        !cfg!(feature = "makoto-counts")
    }
}

#[inline]
fn raw<const RUST: bool>(n: usize) -> bool {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::makoto_6kasumi_6intake_operands(n as u64) == 1;
    }
    (2..=MAX_POSTINGS).contains(&n)
}

#[inline]
fn accepts<const RUST: bool>(values: usize, kind: ScalarType, rows: usize) -> bool {
    let array = matches!(kind, ScalarType::StringArray | ScalarType::NumberArray);
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::predicate_makoto_6kasumi_6intake_dictionary(
            values as u64,
            array,
            rows as u64,
        );
    }
    (1..=classify::MAX_VALUES).contains(&values) && !array && rows != 0
}

#[inline]
pub(super) fn operands(n: usize) -> bool {
    if rust_reference() {
        raw::<true>(n)
    } else {
        raw::<false>(n)
    }
}

#[inline]
pub(super) fn dictionary(values: usize, kind: ScalarType, rows: usize) -> bool {
    if rust_reference() {
        accepts::<true>(values, kind, rows)
    } else {
        accepts::<false>(values, kind, rows)
    }
}
