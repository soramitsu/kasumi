//! The fitted state of one field. Makoto finds and updates the leaves,
//! records exceptions, merges at capacity and lists the predicted windows.
use super::{EXCEPTIONS, Interval, LEAVES};

mod inline {
    include!("../../makoto/field/inline.rs");
}

// Arrays returned by value. Each has the layout of the one-field C struct
// that Makoto emits for a u32 array of this length.
#[repr(C)]
struct Words<const N: usize>([u32; N]);

// SAFETY: Each generated function is total on every state and word. It
// checks both lengths before it reads or writes an array, keeps to the
// fields of the borrowed state and retains no pointer.
unsafe extern "C" {
    safe fn makoto_6kasumi_5field_fit(field: &mut State, x: u32, id: u32) -> Words<3>;
    safe fn makoto_6kasumi_5field_predict(field: &State, lo: u32, hi: u32) -> Words<2>;
    safe fn makoto_6kasumi_5field_windows(
        field: &State,
        lo: u32,
        hi: u32,
        first: u32,
        last: u32,
        ids: &mut [u32; EXCEPTIONS],
    ) -> Words<2>;
}

/// Leaves are disjoint and ordered by value. A point is a value whose ID
/// is kept outside its leaf. Unused leaves hold the largest value and an
/// empty ID interval, so that fixed-size searches can read them.
#[derive(Clone, Debug)]
#[repr(C)]
pub(super) struct State {
    value_lo: [u32; LEAVES],
    value_hi: [u32; LEAVES],
    id_lo: [u32; LEAVES],
    id_hi: [u32; LEAVES],
    points: [u32; EXCEPTIONS],
    owners: [u32; EXCEPTIONS],
    leaves: u32,
    exceptions: u32,
}

const _: () = assert!(size_of::<State>() == 4 * (4 * LEAVES + 2 * EXCEPTIONS + 2));

/// The action of a fit with a length above its capacity, which changes
/// nothing. Lengths start at zero and no step takes them out of range.
pub(super) const INVALID: u32 = 67;

impl State {
    pub(super) fn new() -> Self {
        Self {
            value_lo: [u32::MAX; LEAVES],
            value_hi: [u32::MAX; LEAVES],
            id_lo: [u32::MAX; LEAVES],
            id_hi: [0; LEAVES],
            points: [0; EXCEPTIONS],
            owners: [0; EXCEPTIONS],
            leaves: 0,
            exceptions: 0,
        }
    }

    #[inline]
    pub(super) fn fit(&mut self, x: u32, id: u32) {
        let Words([_, action, _]) = makoto_6kasumi_5field_fit(self, x, id);
        debug_assert_ne!(action, INVALID);
    }

    #[inline]
    pub(super) fn predict(&self, values: Interval) -> Option<Interval> {
        let Words([lo, hi]) = makoto_6kasumi_5field_predict(self, values.lo, values.hi);
        (lo <= hi).then_some(Interval { lo, hi })
    }

    /// The caller lends the buffer, because an iterator that owned the IDs
    /// would copy them each time it moves.
    #[inline]
    pub(super) fn windows<'a>(
        &self,
        values: Interval,
        main: Option<Interval>,
        ids: &'a mut [u32; EXCEPTIONS],
    ) -> Windows<'a> {
        // Without exceptions the generated function returns two zeros and
        // writes nothing. Save such a field the call.
        let Words([count, front]) = if self.exceptions == 0 {
            Words([0, 0])
        } else {
            let outer = main.unwrap_or(Interval { lo: 1, hi: 0 });
            makoto_6kasumi_5field_windows(self, values.lo, values.hi, outer.lo, outer.hi, ids)
        };
        Windows {
            ids: &ids[..count as usize],
            next: 0,
            front: front as usize,
            main,
        }
    }
}

/// Exception IDs in ascending order with the main interval between those
/// below it and those above it.
pub(super) struct Windows<'a> {
    ids: &'a [u32],
    next: usize,
    front: usize,
    main: Option<Interval>,
}

impl Iterator for Windows<'_> {
    type Item = Interval;

    #[inline]
    fn next(&mut self) -> Option<Interval> {
        if self.next == self.front
            && let Some(main) = self.main.take()
        {
            return Some(main);
        }
        let id = *self.ids.get(self.next)?;
        self.next += 1;
        Some(Interval::point(id))
    }
}

/// One end of a range over unsigned 32-bit values.
#[derive(Clone, Copy)]
pub(super) enum End {
    Unbounded,
    Included(u32),
    Excluded(u32),
}

impl End {
    fn parts(self) -> (u32, u32) {
        match self {
            Self::Unbounded => (0, 0),
            Self::Included(x) => (1, x),
            Self::Excluded(x) => (2, x),
        }
    }
}

/// The closed interval of a range, unless an excluded end has no neighbor.
#[inline]
pub(super) fn domain(lower: End, upper: End) -> Option<Interval> {
    let ((lower, start), (upper, end)) = (lower.parts(), upper.parts());
    let (mut lo, mut hi) = (0, 0);
    let known = inline::makoto_6kasumi_5field_domain(lower, start, upper, end, &mut lo, &mut hi);
    (known != 0).then_some(Interval { lo, hi })
}

/// One more than the widest main interval that a plan can use. Zero when
/// the number of rows rules out a plan.
#[inline]
pub(super) fn allowance(rows: usize, cap: usize, extent: Interval) -> u32 {
    inline::makoto_6kasumi_5field_allowance(rows as u64, cap as u64, extent.lo, extent.hi)
}

/// Accept a main interval narrower than the limit and lower the limit to
/// its width. The first of several equally narrow ones is kept.
#[inline]
pub(super) fn prefer(main: Option<Interval>, limit: &mut u32) -> bool {
    let main = main.unwrap_or(Interval::point(0));
    inline::makoto_6kasumi_5field_prefer(main.lo, main.hi, limit) != 0
}

#[cfg(test)]
impl State {
    pub(super) fn leaves(&self) -> Vec<(Interval, Interval)> {
        (0..self.leaves as usize)
            .map(|i| {
                let (lo, hi) = (self.value_lo[i], self.value_hi[i]);
                let values = Interval { lo, hi };
                let (lo, hi) = (self.id_lo[i], self.id_hi[i]);
                (values, Interval { lo, hi })
            })
            .collect()
    }

    pub(super) fn exceptions(&self) -> Vec<(u32, u32)> {
        (0..self.exceptions as usize)
            .map(|i| (self.points[i], self.owners[i]))
            .collect()
    }

    pub(super) fn set_lengths(&mut self, leaves: u32, exceptions: u32) {
        (self.leaves, self.exceptions) = (leaves, exceptions);
    }

    /// Every word, including the unused slots.
    pub(super) fn words(&self) -> Vec<u32> {
        [&self.value_lo, &self.value_hi, &self.id_lo, &self.id_hi]
            .into_iter()
            .flatten()
            .chain(&self.points)
            .chain(&self.owners)
            .chain([&self.leaves, &self.exceptions])
            .copied()
            .collect()
    }

    /// Unused leaves must stay neutral for the searches that read them.
    pub(super) fn spare_leaves_are_neutral(&self) -> bool {
        (self.leaves as usize..LEAVES).all(|i| {
            [self.value_lo[i], self.value_hi[i], self.id_lo[i]] == [u32::MAX; 3]
                && self.id_hi[i] == 0
        })
    }

    /// Fit a pair and return the position of its leaf, the action and the
    /// price of a merge.
    pub(super) fn step(&mut self, x: u32, id: u32) -> [u32; 3] {
        makoto_6kasumi_5field_fit(self, x, id).0
    }

    /// Both counts and the whole ID buffer, for lengths out of range too.
    pub(super) fn raw_windows(
        &self,
        values: Interval,
        main: Interval,
    ) -> ([u32; 2], [u32; EXCEPTIONS]) {
        let mut ids = [7; EXCEPTIONS];
        let Words(counts) =
            makoto_6kasumi_5field_windows(self, values.lo, values.hi, main.lo, main.hi, &mut ids);
        (counts, ids)
    }
}
