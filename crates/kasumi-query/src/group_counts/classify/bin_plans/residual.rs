//! Only a complete resident partition can infer an unprobed final posting.
use super::super::count_tail;
use super::{
    Budget, FieldIndex, IdSet, MAX_VALUES, Posting, QueryCancellation, QueryMemory, ROWS, counts,
    pair_counts, partition, posting_pairs, workspace,
};
use crate::{
    paired_bench::{CountResidual, Counts},
    scalar::Scalar,
};
use kasumi_types::ScalarType;
use std::sync::Arc;

type Input<'a> = (&'a FieldIndex, &'a IdSet, Option<&'a IdSet>, Option<usize>);

fn run(timed: bool) {
    let copied = |i: usize| Arc::<str>::from(format!("{i:08}"));
    let keys: Vec<_> = (0..ROWS).map(copied).collect();
    let complete = partition(&keys);
    let partial = partition(&keys[..992]);
    // A one-posting partition infers every resident hit with zero probes.
    let single = FieldIndex {
        kind: ScalarType::Boolean,
        share_strings: false,
        max_posting_len: ROWS,
        equal_pairs: posting_pairs(ROWS),
        entries: [(
            Scalar::Missing,
            Posting::Many(keys.iter().cloned().collect()),
        )]
        .into_iter()
        .collect(),
        present: IdSet::new(),
    };
    let ordinary: IdSet = (0..33).map(copied).collect();
    let holes = (976..1009).map(copied).collect();
    let outside = (1008..1041).map(copied).collect();
    // 3, 4, 7, 8, ... alternately hit the *current* final posting.
    let swaps = (3..)
        .filter(|i| matches!(i % 4, 0 | 3))
        .take(33)
        .map(copied)
        .collect();
    let left = (896..ROWS).step_by(2).map(copied).collect();
    let right = (897..ROWS).step_by(2).map(copied).collect();
    // This is the only shared-owner input. Its entire tail disappears.
    let exhausted = keys.iter().skip(3).step_by(4).take(128).cloned().collect();
    let cursor = workspace::imbl_iterator_bytes().unwrap();
    let memory = |limit| {
        QueryMemory::new(
            Budget {
                limit,
                requested: 0,
            },
            cursor,
        )
        .unwrap()
    };
    let token = QueryCancellation::default();
    let known = Some(ROWS);
    for (label, field, ids, other, resident, hits) in [
        ("complete", &complete, &ordinary, None, known, 33),
        ("unknown", &complete, &ordinary, None, None, 33),
        ("zero", &complete, &outside, None, Some(0), 16),
        ("incomplete", &partial, &holes, None, known, 16),
        ("external", &complete, &outside, None, None, 16),
        ("swaps", &complete, &swaps, None, known, 33),
        ("single", &single, &ordinary, None, known, 33),
        ("pair", &complete, &left, Some(&right), known, 128),
        ("pair_incomplete", &partial, &left, Some(&right), known, 96),
        ("exhausted", &complete, &exhausted, None, known, 128),
    ] {
        // Explicitly search every posting, including the last, by string value.
        let mut expected = [0; MAX_VALUES];
        for (i, posting) in field.entries.values().enumerate() {
            expected[i] = ids
                .iter()
                .chain(other.into_iter().flat_map(IdSet::iter))
                .filter(|id| posting.contains(id))
                .count();
        }
        assert_eq!(expected.iter().sum::<usize>(), hits, "{label}");
        let input = (field, ids, other, resident);
        let execute = |&(tree, first, second, size): &Input<'_>,
                       cancel: &QueryCancellation,
                       memory: &mut QueryMemory<Budget>| {
            match second {
                Some(rhs) => pair_counts(tree, first, rhs, size.unwrap(), cancel, memory),
                None => counts(tree, first, size, cancel, memory).map(Some),
            }
        };
        for (component, rust) in [(Counts, false), (Counts, true), (CountResidual, true)] {
            component.with_rust(rust, || {
                let mut mem = memory(2 * cursor);
                let answer = execute(&input, &token, &mut mem).unwrap();
                assert_eq!(answer, Some(expected), "{label}");
                let extra = other.is_some() || label == "exhausted";
                assert_eq!(mem.peak_bytes(), cursor * (1 + u64::from(extra)), "{label}");
                assert_eq!(mem.live_bytes(), cursor);
                let stop = QueryCancellation::after_checks(8);
                assert_eq!(
                    execute(&input, &stop, &mut mem).unwrap_err().message,
                    "query work cancelled",
                    "{label}"
                );
                assert_eq!(mem.live_bytes(), cursor);
                if extra {
                    // Refusing the extra iterator declines a pair but allows
                    // a single run to fall back to the residual lookup loop.
                    let mut denied = memory(cursor);
                    let fallback = execute(&input, &token, &mut denied).unwrap();
                    assert_eq!(fallback, other.is_none().then_some(expected), "{label}");
                    assert_eq!(denied.live_bytes(), cursor);
                }
            });
        }
        if timed {
            for (component, prefix) in [(Counts, "residual"), (CountResidual, "residual_only")] {
                component.compare(
                    &format!("{prefix}_plan_{label}"),
                    &[input],
                    if ids.len() == 33 { 64 } else { 16 },
                    |case| execute(case, &token, &mut memory(2 * cursor)).unwrap(),
                );
            }
        }
    }
}

#[test]
fn residual_plans_match_explicit_probes_and_ignore_unassigned_ids() {
    run(false);
}

#[test]
fn exhausted_prefix_needs_no_endpoints_or_tail_work() {
    let keys: Vec<Arc<str>> = (0..ROWS).map(|i| format!("{i:08}").into()).collect();
    let field = partition(&keys);
    for (component, rust) in [(Counts, false), (Counts, true), (CountResidual, true)] {
        component.with_rust(rust, || {
            let mut postings: Vec<_> = field
                .entries
                .values()
                .enumerate()
                .map(|(i, p)| (p, i))
                .collect();
            let mut bins = [0; MAX_VALUES];
            bins[3] = 64;
            let before = bins;
            let cancel = QueryCancellation::after_checks(0);
            count_tail(
                std::iter::empty().peekable(),
                || panic!("exhausted run requested endpoints"),
                64,
                &mut postings,
                Some(ROWS),
                &mut bins,
                &cancel,
            )
            .unwrap();
            assert_eq!(bins, before);
            assert!(!cancel.is_cancelled());
        });
    }
}

#[test]
#[ignore = "paired release-mode resident partition eligibility"]
fn bench_makoto_residual_plans() {
    run(true);
}
