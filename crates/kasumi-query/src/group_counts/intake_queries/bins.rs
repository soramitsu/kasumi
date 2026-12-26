//! Exercise verified prefixes and the two ways a remaining ID can hit a bin.
use super::{Path, Postings, exercise};
use crate::{
    scalar::Scalar,
    structured::{Posting, Structured},
    workspace,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub(super) enum Case {
    Full,
    Partial,
    PrefixPair,
    Explicit,
    Residual,
    RemainingPair,
}

impl Case {
    pub(super) fn prefix(self) -> bool {
        matches!(self, Self::Full | Self::Partial | Self::PrefixPair)
    }

    fn paired(self) -> bool {
        matches!(self, Self::PrefixPair | Self::RemainingPair)
    }

    pub(super) fn segments(self) -> Vec<&'static str> {
        if self.paired() {
            return ["a", "b"].repeat(64);
        }
        // One extra singleton keeps the main posting on the single-cursor path.
        let mut selected = vec!["a"; if self.prefix() { 96 } else { 62 }];
        selected.push("b");
        selected
    }

    pub(super) fn region(self, i: usize) -> usize {
        if !self.paired() && i == (if self.prefix() { 96 } else { 62 }) {
            return 4;
        }
        match self {
            Self::Full => 2,
            Self::Partial if i < 48 => 2,
            Self::Partial | Self::Explicit => 3 - i % 2,
            Self::PrefixPair if i < 64 => 2,
            Self::PrefixPair => 3 + i % 2,
            Self::RemainingPair if i < 4 => 2,
            // Each hit swaps the last posting and the front posting. The first
            // dictionary entry represents a missing region, so use it on odd IDs.
            Self::Residual | Self::RemainingPair => {
                if i.is_multiple_of(2) {
                    5
                } else {
                    0
                }
            }
        }
    }

    pub(super) fn check_path(self, tree: &Structured, peak: u64) {
        let segments = &tree.fields["/segment"].entries;
        let groups = &tree.fields["/region"].entries;
        let group = |i| groups.values().nth(i).unwrap();
        assert_eq!(
            groups.values().map(Posting::len).sum::<usize>(),
            tree.ids.len()
        );
        let run = match self {
            Self::Full => 96,
            Self::Partial => 48,
            Self::PrefixPair => 32,
            Self::RemainingPair => 2,
            Self::Explicit | Self::Residual => 0,
        };
        let streams = if self.paired() { 2 } else { 1 };
        let cursors = streams + usize::from(run > 0);
        assert_eq!(
            peak,
            cursors as u64 * workspace::imbl_iterator_bytes().unwrap(),
            "{self:?}"
        );
        let mut total = 0;
        for key in ["a", "b"].into_iter().take(streams) {
            let Posting::Many(ids) = &segments[&Scalar::String(key.into())] else {
                panic!("expected a candidate stream");
            };
            total += ids.len();
            if run == 0 {
                assert!(ids.len() < 64);
                continue;
            }
            let Posting::Many(owners) = group(2) else {
                panic!("expected a group posting")
            };
            assert!(ids.len() >= 64 && owners.len() <= 16 * ids.len());
            // Replay the bounded cursor with the actual Arc owners in this index.
            let mut entries = owners.iter().skip_while(|id| *id < ids.get_min().unwrap());
            let window = 2 * owners.len().div_ceil(ids.len());
            let actual = ids
                .iter()
                .take_while(|id| {
                    entries
                        .by_ref()
                        .take(window)
                        .any(|owner| Arc::ptr_eq(owner, id))
                })
                .count();
            assert_eq!(actual, run, "{self:?}");
        }
        if !self.paired() {
            assert!(matches!(
                &segments[&Scalar::String("b".into())],
                Posting::One(_)
            ));
        }
        // Both streams cover the first IDs in order. Their verified runs have
        // equal length, so the merged tail starts after those runs.
        let mut order = [0, 1, 2, 3, 4, 5];
        let mut residual = 0;
        for id in tree.ids.iter().take(total).skip(streams * run) {
            let hit = order
                .iter()
                .position(|&ordinal| group(ordinal).contains(id))
                .unwrap();
            residual += usize::from(hit == order.len() - 1);
            order.swap(0, hit);
        }
        assert_eq!(
            residual,
            match self {
                Self::Residual => 62,
                Self::RemainingPair => 124,
                _ => 0,
            },
            "{self:?}"
        );
    }
}

fn run(timed: bool) {
    for (label, case) in [
        ("prefix_full", Case::Full),
        ("prefix_partial", Case::Partial),
        ("prefix_pair", Case::PrefixPair),
        ("remaining_explicit", Case::Explicit),
        ("remaining_residual", Case::Residual),
        ("remaining_pair", Case::RemainingPair),
    ] {
        exercise(
            timed,
            label,
            &["a", "b"],
            6,
            false,
            Path::Direct,
            Postings::Bins(case),
        );
    }
}

#[test]
fn bins_preserve_cursor_runs_and_tail_counts() {
    run(false);
}

#[test]
#[ignore = "paired release-mode bin updates in complete classified queries"]
fn bench_makoto_bins_queries() {
    run(true);
}
