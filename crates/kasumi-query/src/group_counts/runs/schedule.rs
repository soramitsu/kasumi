//! Probe at opportunities 1, 2, 4, 8, ... after misses. A verified hit
//! resumes probing immediately. One schedule spans all filter postings.
use super::{FieldIndex, Peekable, PostingIter, QueryCancellation, Result, Scalar, matching_tail};

#[cfg(feature = "makoto-counts")]
mod inline {
    include!("../../../makoto/schedule/inline.rs");
}

#[cfg(all(test, feature = "makoto-counts"))]
mod kernels;

pub(super) struct Schedule {
    opportunity: usize,
    #[cfg(all(test, feature = "makoto-counts"))]
    rust_schedule: bool,
    #[cfg(all(test, feature = "makoto-counts"))]
    rust_seed: bool,
}

impl Schedule {
    #[inline]
    pub(super) fn new() -> Self {
        #[cfg(all(test, feature = "makoto-counts"))]
        use crate::paired_bench::{CountSchedule, CountSeed, Counts};
        #[cfg(all(test, feature = "makoto-counts"))]
        let reference = crate::paired_bench::reference();
        Self {
            opportunity: 1,
            #[cfg(all(test, feature = "makoto-counts"))]
            rust_schedule: matches!(reference, Some(Counts | CountSchedule)),
            #[cfg(all(test, feature = "makoto-counts"))]
            rust_seed: matches!(reference, Some(Counts | CountSeed)),
        }
    }

    #[cfg(all(test, feature = "makoto-counts"))]
    pub(super) fn opportunity(&self) -> usize {
        self.opportunity
    }

    #[inline]
    fn probe(&self) -> bool {
        #[cfg(all(test, feature = "makoto-counts"))]
        if self.rust_schedule {
            return self.opportunity.is_power_of_two();
        }
        #[cfg(feature = "makoto-counts")]
        {
            inline::makoto_6kasumi_8schedule_probe(self.opportunity as u64) != 0
        }
        #[cfg(not(feature = "makoto-counts"))]
        self.opportunity.is_power_of_two()
    }

    #[inline]
    fn advance(&self, run: u64) -> usize {
        #[cfg(any(test, not(feature = "makoto-counts")))]
        let rust = || {
            if run == 1 {
                self.opportunity.saturating_add(1)
            } else {
                1
            }
        };
        #[cfg(all(test, feature = "makoto-counts"))]
        if self.rust_schedule {
            return rust();
        }
        #[cfg(feature = "makoto-counts")]
        {
            inline::makoto_6kasumi_8schedule_advance(self.opportunity as u64, run) as usize
        }
        #[cfg(not(feature = "makoto-counts"))]
        rust()
    }

    #[inline]
    fn seed(&self, tail: u64) -> u64 {
        // The seed has already been removed from the posting.
        debug_assert!(tail < u64::MAX);
        #[cfg(all(test, feature = "makoto-counts"))]
        if self.rust_seed {
            return tail + 1;
        }
        #[cfg(feature = "makoto-counts")]
        {
            inline::makoto_6kasumi_8schedule_seed(tail)
        }
        #[cfg(not(feature = "makoto-counts"))]
        {
            tail + 1
        }
    }

    #[inline]
    pub(super) fn run(
        &mut self,
        tail: Option<&mut Peekable<PostingIter<'_>>>,
        field: &FieldIndex,
        value: &Scalar,
        cancellation: &QueryCancellation,
    ) -> Result<u64> {
        // Neither a last seed nor a read in global ID order is a probe
        // opportunity. Never look up a group on a skipped opportunity.
        let Some(ids) = tail else { return Ok(1) };
        if ids.peek().is_none() {
            return Ok(1);
        }
        let run = if self.probe()
            && let Some(group) = field.entries.get(value)
        {
            self.seed(matching_tail(ids, group, cancellation)?)
        } else {
            1
        };
        self.opportunity = self.advance(run);
        Ok(run)
    }
}
