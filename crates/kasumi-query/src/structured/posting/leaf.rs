//! Decisions for one field posting from a selected source.
#[cfg(feature = "makoto-counts")]
use super::inline;
use crate::FieldPredicate;

#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const LIMIT: u8 = 1;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const MODE: u8 = 2;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const ORDER: u8 = 4;
#[cfg(feature = "makoto-counts")]
pub(in crate::structured) const PARTIAL: u8 = 8;

// This mapping is independent of the enum's layout and discriminants.
#[cfg(feature = "makoto-counts")]
#[inline]
pub(super) fn kind(predicate: FieldPredicate<'_>) -> u8 {
    match predicate {
        FieldPredicate::Exists(_) => 0,
        FieldPredicate::Equals { .. } => 1,
        FieldPredicate::Range { .. } => 2,
        FieldPredicate::In { .. } => 3,
    }
}

#[derive(Clone, Copy, Default)]
pub(in crate::structured) struct Policy {
    #[cfg(feature = "makoto-counts")]
    pub(super) rust: u8,
}

impl Policy {
    #[inline]
    pub(in crate::structured) fn current() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{
                CountLeafLimit, CountLeafMode, CountLeafOrder, CountLeafPartial, Counts, reference,
            };
            let rust = match reference() {
                Some(Counts) => u8::MAX,
                Some(CountLeafLimit) => LIMIT,
                Some(CountLeafMode) => MODE,
                Some(CountLeafOrder) => ORDER,
                Some(CountLeafPartial) => PARTIAL,
                _ => 0,
            };
            Self { rust }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    }

    #[inline]
    pub(in crate::structured) fn by_value(self, predicate: FieldPredicate<'_>) -> bool {
        #[cfg(feature = "makoto-counts")]
        if self.rust & MODE == 0 {
            return inline::predicate_makoto_6kasumi_7posting_by_value(kind(predicate));
        }
        matches!(
            predicate,
            FieldPredicate::Range { .. } | FieldPredicate::In { .. }
        )
    }

    #[inline]
    pub(in crate::structured) fn fits(self, size: usize, cap: usize) -> bool {
        #[cfg(feature = "makoto-counts")]
        if self.rust & LIMIT == 0 {
            return inline::predicate_makoto_6kasumi_7posting_visit(size as u64, cap as u64);
        }
        size < cap
    }

    #[inline]
    pub(in crate::structured) fn before(self, previous: &str, id: &str) -> bool {
        #[cfg(feature = "makoto-counts")]
        if self.rust & ORDER == 0 {
            let order = crate::rank::id_order(previous.as_bytes(), id.as_bytes());
            return inline::order_makoto_6kasumi_7posting_resume(order);
        }
        previous < id
    }

    #[inline]
    pub(in crate::structured) fn incomplete(self, available: bool, visited: bool) -> bool {
        #[cfg(feature = "makoto-counts")]
        if self.rust & PARTIAL == 0 {
            return inline::makoto_6kasumi_7posting_incomplete(available.into(), visited.into())
                == 1;
        }
        !available && visited
    }
}

#[cfg(all(test, feature = "makoto-counts"))]
thread_local! {
    static REACHED: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(in crate::structured) fn observe(bit: u8) {
    REACHED.set(REACHED.get() | bit);
}

#[cfg(all(test, feature = "makoto-counts"))]
pub(crate) fn take_leaf() -> u8 {
    REACHED.take()
}
