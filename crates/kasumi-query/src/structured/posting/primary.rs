//! Decisions on the ordered primary directory of a selected source.
//! Both users check one lent ID at a time, before reserving any memory.
use kasumi_types::{Error, ErrorCode};

// The generated step includes the ID comparison and the posting predicates
// it calls. Completion and source selection use the posting exports directly.
#[cfg(feature = "makoto-counts")]
use super::inline as posting;
#[cfg(feature = "makoto-counts")]
mod inline {
    include!("../../../makoto/primary/inline.rs");
}

#[cfg(feature = "makoto-counts")]
pub(crate) const SET: u8 = 1;
#[cfg(feature = "makoto-counts")]
pub(crate) const LIST: u8 = 2;
#[cfg(feature = "makoto-counts")]
pub(crate) const GROW: u8 = 4;
#[cfg(feature = "makoto-counts")]
pub(crate) const FINISH: u8 = 8;
#[cfg(feature = "makoto-counts")]
pub(crate) const UNIVERSE: u8 = 16;
#[cfg(feature = "makoto-counts")]
pub(crate) const RESIDENT: u8 = 32;

/// A repeated or reversed ID is corruption even when no slot remains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Unordered,
    Full,
    Grow,
    Append,
}

/// A source can decline its directory only before lending the first ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Visit {
    Declined,
    Complete,
    Partial,
}

/// The IDs a filter can still select, in order of preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Universe {
    Resident,
    Restricted,
    Directory,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Policy {
    #[cfg(feature = "makoto-counts")]
    pub(super) rust: u8,
}

impl Policy {
    #[inline]
    pub(crate) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountPrimaryFinish, CountPrimaryGrow, CountPrimaryList, CountPrimaryResident,
                CountPrimarySet, CountPrimaryUniverse, Counts, reference,
            };
            let rust = match reference() {
                Some(Counts) => u8::MAX,
                Some(CountPrimarySet) => SET,
                Some(CountPrimaryList) => LIST,
                Some(CountPrimaryGrow) => GROW,
                Some(CountPrimaryFinish) => FINISH,
                Some(CountPrimaryUniverse) => UNIVERSE,
                Some(CountPrimaryResident) => RESIDENT,
                _ => 0,
            };
            Self { rust }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    /// Admit the next ID of a persistent candidate set. A tree has no
    /// buffer to fill, so its slot count can never equal its size.
    #[inline]
    pub(crate) fn insert(self, last: Option<&str>, id: &str, count: usize, cap: usize) -> Step {
        #[cfg(feature = "makoto-counts")]
        if self.rust & SET == 0 {
            return admit(last, id, count, usize::MAX, cap);
        }
        if last.is_some_and(|prior| prior >= id) {
            Step::Unordered
        } else if count >= cap {
            Step::Full
        } else {
            Step::Append
        }
    }

    /// Admit the next ID of a result vector with `slots` allocated slots.
    #[inline]
    pub(crate) fn append(self, ids: &[String], id: &str, slots: usize, cap: usize) -> Step {
        #[cfg(feature = "makoto-counts")]
        if self.rust & LIST == 0 {
            let last = ids.last().map(String::as_str);
            return admit(last, id, ids.len(), slots, cap);
        }
        if ids.last().is_some_and(|prior| prior.as_str() >= id) {
            Step::Unordered
        } else if ids.len() >= cap {
            Step::Full
        } else if ids.len() == slots {
            Step::Grow
        } else {
            Step::Append
        }
    }

    /// The next buffer size. The caller has a free candidate slot, so the
    /// result always exceeds `slots`.
    #[inline]
    pub(crate) fn grow(self, slots: usize, cap: usize) -> usize {
        #[cfg(feature = "makoto-counts")]
        if self.rust & GROW == 0 {
            return inline::makoto_6kasumi_7primary_grow(slots as u64, cap as u64) as usize;
        }
        slots.saturating_mul(2).max(32).min(cap)
    }

    #[inline]
    pub(crate) fn finish(self, available: bool, visited: bool) -> Visit {
        #[cfg(feature = "makoto-counts")]
        if self.rust & FINISH == 0 {
            return match posting::makoto_6kasumi_7posting_route(available.into(), visited.into()) {
                0 => Visit::Declined,
                1 => Visit::Complete,
                2 => Visit::Partial,
                tag => unreachable!("unexpected directory outcome {tag}"),
            };
        }
        if available {
            Visit::Complete
        } else if visited {
            Visit::Partial
        } else {
            Visit::Declined
        }
    }

    #[inline]
    pub(crate) fn universe(self, restricted: bool, directory: bool) -> Universe {
        #[cfg(feature = "makoto-counts")]
        if self.rust & UNIVERSE == 0 {
            return match posting::makoto_6kasumi_7posting_route(restricted.into(), directory.into())
            {
                0 => Universe::Resident,
                1 => Universe::Restricted,
                2 => Universe::Directory,
                tag => unreachable!("unexpected candidate universe {tag}"),
            };
        }
        if restricted {
            Universe::Restricted
        } else if directory {
            Universe::Directory
        } else {
            Universe::Resident
        }
    }

    /// Only the collection's own nonempty ID root has every field posting.
    #[inline]
    pub(crate) fn resident(self, shared: bool, ids: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if self.rust & RESIDENT == 0 {
            return shared && posting::predicate_makoto_6kasumi_7posting_nonempty(ids as u64);
        }
        shared && ids != 0
    }
}

pub(crate) fn unordered() -> Error {
    Error::new(ErrorCode::Corruption, "unordered primary directory")
}

pub(crate) fn partial() -> Error {
    Error::new(ErrorCode::Corruption, "partial primary directory")
}

pub(crate) fn full() -> Error {
    crate::scalar::exhausted("query candidate budget exceeded")
}

// The count alone says whether a previous ID exists. Makoto never reads
// the empty stand-in for the first one.
#[cfg(feature = "makoto-counts")]
#[inline]
pub(super) fn admit(last: Option<&str>, id: &str, count: usize, slots: usize, cap: usize) -> Step {
    debug_assert_eq!(last.is_none(), count == 0);
    let last = last.unwrap_or_default();
    match inline::makoto_6kasumi_7primary_admit(
        last.as_bytes(),
        id.as_bytes(),
        count as u64,
        slots as u64,
        cap as u64,
    ) {
        0 => Step::Unordered,
        1 => Step::Full,
        2 => Step::Grow,
        3 => Step::Append,
        tag => unreachable!("unexpected directory step {tag}"),
    }
}

#[cfg(all(test, feature = "makoto-counts"))]
thread_local! {
    static REACHED: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn observe(bit: u8) {
    REACHED.set(REACHED.get() | bit);
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_primary() -> u8 {
    REACHED.take()
}
