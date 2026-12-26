//! Admission and capacity decisions after a posting has been counted.

#[cfg(feature = "makoto-counts")]
mod inline {
    include!("../../makoto/admission/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Ignore,
    Insert,
    Compare,
}

#[cfg(feature = "makoto-counts")]
#[inline]
fn decode(code: u8) -> Action {
    match code {
        0 => Action::Ignore,
        1 => Action::Insert,
        2 => Action::Compare,
        _ => unreachable!("invalid heap admission tag"),
    }
}

#[inline]
pub(super) fn admit<const RUST: bool>(count: usize, used: usize, limit: usize) -> Action {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return decode(inline::makoto_6kasumi_9admission_admit(
            count as u64,
            used as u64,
            limit as u64,
        ));
    }
    if count == 0 {
        Action::Ignore
    } else if used < limit {
        Action::Insert
    } else {
        Action::Compare
    }
}

#[inline]
pub(super) fn grow<const RUST: bool>(slots: usize, limit: usize) -> usize {
    #[cfg(feature = "makoto-counts")]
    if !RUST {
        return inline::makoto_6kasumi_9admission_grow(slots as u64, limit as u64) as usize;
    }
    slots.saturating_mul(2).max(1).min(limit)
}
