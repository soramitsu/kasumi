//! Classify real posting sets and verify how much of each input the cursor
//! consumed separately from the final histogram.
use super::{
    FieldIndex, IdSet, MAX_VALUES, Posting, QueryCancellation, QueryMemory, QueryWorkspace,
    ShortId, count_prefix, count_remaining, counts, pair_counts, workspace,
};
use crate::{
    paired_bench::{CountPrefix, CountRemaining, Counts, compare},
    scalar::{Scalar, exhausted},
    structured::posting_pairs,
};
use kasumi_types::{Result, ScalarType};
use std::sync::Arc;

mod eligibility;
mod offset;
mod residual;
mod short;
mod tiny;

const ROWS: usize = 1024;

fn partition(keys: &[Arc<str>]) -> FieldIndex {
    let labels = [
        Scalar::Missing,
        Scalar::Null,
        Scalar::Boolean(false),
        Scalar::Boolean(true),
    ];
    let entries = labels
        .into_iter()
        .enumerate()
        .map(|(i, label)| {
            let ids = keys.iter().skip(i).step_by(4).cloned().collect();
            (label, Posting::Many(ids))
        })
        .collect();
    FieldIndex {
        kind: ScalarType::Boolean,
        share_strings: false,
        max_posting_len: keys.len() / 4,
        equal_pairs: 4 * posting_pairs(keys.len() / 4),
        entries,
        present: keys
            .iter()
            .enumerate()
            .filter(|(i, _)| !i.is_multiple_of(4))
            .map(|(_, k)| k.clone())
            .collect(),
    }
}

struct Budget {
    limit: u64,
    requested: u64,
}

impl QueryWorkspace for Budget {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        self.requested = self.requested.max(bytes);
        if bytes > self.limit {
            return Err(exhausted("bin cursor reservation refused"));
        }
        Ok(())
    }
}

fn run(timed: bool) {
    let keys: Vec<Arc<str>> = (0..ROWS).map(|i| format!("{i:08}").into()).collect();
    let complete = partition(&keys);
    let incomplete = partition(&keys[..896]);
    // Shared owners permit a run in the third posting. The pair adds two
    // disjoint runs to that same bin, so overwriting the first is observable.
    let full: IdSet = keys.iter().skip(2).step_by(4).take(128).cloned().collect();
    let partial: IdSet = full
        .iter()
        .take(32)
        .chain(&keys[128..224])
        .cloned()
        .collect();
    let even = |ids: &IdSet| ids.iter().step_by(2).cloned().collect::<IdSet>();
    let odd = |ids: &IdSet| ids.iter().skip(1).step_by(2).cloned().collect::<IdSet>();
    let a = even(&full);
    let b = odd(&full);
    // Use distinct allocations with equal bytes to force the lookup loop.
    let copied = |start| {
        (start..start + 128)
            .map(|i| Arc::<str>::from(format!("{i:08}")))
            .collect::<IdSet>()
    };
    let tail = copied(0);
    let outside = copied(928);
    let holes = copied(832);
    let left = even(&tail);
    let right = odd(&tail);
    let cursor = workspace::imbl_iterator_bytes().unwrap();
    let memory = |slots| {
        QueryMemory::new(
            Budget {
                limit: slots * cursor,
                requested: 0,
            },
            cursor,
        )
        .unwrap()
    };
    let cancel = QueryCancellation::default();
    // Number of cursor hits per input. The denied cursor still attempts a
    // reservation and leaves all IDs to the ordinary lookup loop.
    for (label, only, field, first, second, resident, consumed) in [
        (
            "prefix_empty",
            CountPrefix,
            &complete,
            &full,
            None,
            Some(ROWS),
            0,
        ),
        (
            "prefix_partial",
            CountPrefix,
            &complete,
            &partial,
            None,
            Some(ROWS),
            32,
        ),
        (
            "prefix_full",
            CountPrefix,
            &complete,
            &full,
            None,
            Some(ROWS),
            128,
        ),
        (
            "prefix_pair",
            CountPrefix,
            &complete,
            &a,
            Some(&b),
            Some(ROWS),
            64,
        ),
        (
            "remaining_explicit",
            CountRemaining,
            &complete,
            &tail,
            None,
            None,
            0,
        ),
        (
            "remaining_residual",
            CountRemaining,
            &complete,
            &tail,
            None,
            Some(ROWS),
            0,
        ),
        (
            "remaining_missing",
            CountRemaining,
            &complete,
            &outside,
            None,
            None,
            0,
        ),
        (
            "remaining_incomplete",
            CountRemaining,
            &incomplete,
            &holes,
            None,
            Some(ROWS),
            0,
        ),
        (
            "remaining_pair",
            CountRemaining,
            &complete,
            &left,
            Some(&right),
            Some(ROWS),
            0,
        ),
    ] {
        let mut expected = [0; MAX_VALUES];
        let covered = if label == "remaining_incomplete" {
            896
        } else {
            ROWS
        };
        for id in first.iter().chain(second.into_iter().flat_map(IdSet::iter)) {
            let row = id.parse::<usize>().unwrap();
            if row < covered {
                expected[row % 4] += 1;
            }
        }
        let input = (first, second);
        let pair = u64::from(second.is_some());
        let requested = 1 + pair + u64::from(only == CountPrefix);
        let available = if label == "prefix_empty" {
            1
        } else {
            requested
        };
        let execute = |&(ids, other): &(&IdSet, Option<&IdSet>),
                       token: &QueryCancellation,
                       mem: &mut QueryMemory<Budget>| {
            match other {
                Some(rhs) => pair_counts(field, ids, rhs, ROWS, token, mem),
                None => counts(field, ids, resident, token, mem).map(Some),
            }
        };
        for (component, rust) in [(Counts, false), (Counts, true), (only, true)] {
            component.with_rust(rust, || {
                let mut mem = memory(available);
                assert_eq!(
                    execute(&input, &cancel, &mut mem).unwrap(),
                    Some(expected),
                    "{label}"
                );
                assert_eq!(mem.workspace().requested, requested * cursor, "{label}");
                assert_eq!(mem.peak_bytes(), available * cursor, "{label}");
                assert_eq!(mem.live_bytes(), cursor);
                let stopped = QueryCancellation::after_checks(8);
                let err = execute(&input, &stopped, &mut mem).unwrap_err();
                assert_eq!(err.message, "query work cancelled", "{label}");
                assert_eq!(mem.live_bytes(), cursor);
                if second.is_some() {
                    let mut denied = memory(1);
                    assert_eq!(execute(&input, &cancel, &mut denied).unwrap(), None);
                    assert_eq!(denied.live_bytes(), cursor);
                }
                let postings: Vec<_> = field
                    .entries
                    .values()
                    .enumerate()
                    .map(|(i, p)| (p, i))
                    .collect();
                for set in [Some(first), second].into_iter().flatten() {
                    let mut it = set.iter().peekable();
                    let mut mem = memory(available - pair);
                    let mut bins = [3; MAX_VALUES];
                    count_prefix(set.len(), &mut it, &postings, &mut bins, &cancel, &mut mem)
                        .unwrap();
                    let mut prefix = [3; MAX_VALUES];
                    prefix[2] += consumed;
                    assert_eq!(bins, prefix, "{label}");
                    assert!(it.eq(set.iter().skip(consumed)), "{label}");
                    assert_eq!(mem.live_bytes(), cursor);
                }
            });
        }
        if timed {
            for (component, prefix) in [(Counts, "bins"), (only, "bins_only")] {
                let measure = |case: &(&IdSet, Option<&IdSet>), rust| {
                    let mut mem = memory(available);
                    component.with_rust(rust, || execute(case, &cancel, &mut mem).unwrap())
                };
                compare(
                    &format!("{prefix}_plan_{label}"),
                    &[input],
                    16,
                    |case| measure(case, false),
                    |case| measure(case, true),
                );
            }
        }
    }
}

#[test]
fn bin_plans_preserve_prefixes_residuals_and_workspace() {
    run(false);
}

#[test]
fn remaining_hits_promote_the_original_ordinal_and_misses_leave_it_unchanged() {
    let keys: Vec<Arc<str>> = (0..32).map(|i| format!("{i:08}").into()).collect();
    let field = partition(&keys);
    let foreign: Arc<str> = "00000032".into();
    for (component, rust) in [(Counts, false), (Counts, true), (CountRemaining, true)] {
        component.with_rust(rust, || {
            let mut postings: Vec<_> = field
                .entries
                .values()
                .enumerate()
                .map(|(i, p)| (p, i))
                .collect();
            let mut order = [0, 1, 2, 3];
            let mut bins = [3; MAX_VALUES];
            let mut expected = bins;
            // The omitted probe is always the final *position* after each swap.
            for (id, residual) in [
                (&keys[3], Some(3)),
                (&keys[4], Some(3)),
                (&keys[9], Some(3)),
                (&foreign, None),
                (&keys[11], None),
            ] {
                count_remaining(
                    std::iter::once(id),
                    &mut postings,
                    residual,
                    &mut bins,
                    &QueryCancellation::default(),
                    ShortId::<true>::new,
                )
                .unwrap();
                let row = id.parse::<usize>().unwrap();
                if row < keys.len() {
                    expected[row % 4] += 1;
                    let pos = order.iter().position(|&g| g == row % 4).unwrap();
                    order.swap(0, pos);
                }
                assert_eq!(bins, expected);
                assert!(postings.iter().map(|&(_, g)| g).eq(order));
            }
        });
    }
}

#[test]
#[ignore = "paired release-mode classifier prefix and remaining-ID counts"]
fn bench_makoto_bins_plans() {
    run(true);
}
