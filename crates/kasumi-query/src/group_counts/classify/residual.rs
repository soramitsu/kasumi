//! A residual identifies a slot in the current posting order. After a swap
//! the inferred posting may change, but the partition and final slot do not.
#[cfg(feature = "makoto-counts")]
use super::histogram;

#[cfg(feature = "makoto-counts")]
#[allow(dead_code)] // The scalar prefer entry accompanies its Option projection.
mod inline {
    include!("../../../makoto/residual/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[inline]
fn rust_reference() -> bool {
    #[cfg(all(test, feature = "makoto-counts"))]
    {
        use crate::paired_bench::{CountResidual, Counts};
        Counts.use_rust() | CountResidual.use_rust()
    }
    #[cfg(not(all(test, feature = "makoto-counts")))]
    {
        !cfg!(feature = "makoto-counts")
    }
}

#[inline]
pub(super) fn last(
    resident: Option<usize>,
    lengths: impl ExactSizeIterator<Item = usize>,
) -> Option<usize> {
    if rust_reference() {
        last_with::<true>(resident, lengths)
    } else {
        last_with::<false>(resident, lengths)
    }
}

#[inline]
fn last_with<const RUST: bool>(
    resident: Option<usize>,
    mut lengths: impl ExactSizeIterator<Item = usize>,
) -> Option<usize> {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        // Unknown or empty universes never require reading posting lengths.
        let size = resident.filter(|&size| size != 0)?;
        let values = lengths.len();
        let total = lengths.try_fold(0, histogram::checked_add)?;
        return inline::reduced_makoto_6kasumi_8residual_limit(
            size as u64,
            total as u64,
            values as u64,
        )
        .map(|index| index as usize);
    }
    let values = lengths.len();
    resident
        .filter(|&size| size != 0 && lengths.try_fold(0usize, usize::checked_add) == Some(size))
        .map(|_| values - 1)
}

// Resolve the test selector once per walk. The production feature fixes it
// at compile time, including when there are no explicit lookups.
#[derive(Clone, Copy)]
pub(super) struct Selection(#[cfg(feature = "makoto-counts")] bool);

impl Selection {
    #[inline]
    pub(super) fn new() -> Self {
        Self(
            #[cfg(feature = "makoto-counts")]
            rust_reference(),
        )
    }

    #[inline]
    pub(super) fn probes(self, residual: Option<usize>, values: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if !self.0 {
            return self.resolve(residual, Some(values)).unwrap();
        }
        residual.unwrap_or(values)
    }

    #[inline]
    pub(super) fn resolve(self, explicit: Option<usize>, residual: Option<usize>) -> Option<usize> {
        #[cfg(feature = "makoto-counts")]
        if !self.0 {
            return inline::optional_makoto_6kasumi_8residual_prefer(
                explicit.map(|i| i as u64),
                residual.map(|i| i as u64),
            )
            .map(|i| i as usize);
        }
        explicit.or(residual)
    }
}
