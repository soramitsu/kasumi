//! Compare the batch and complementary-tail decisions with the scalar
//! dictionary and bounds already prepared.
use super::{Row, RowPolicy, take_row, walks::key};
use crate::{
    QueryCancellation,
    paired_bench::{
        CountRowBatch, CountRowEdge, CountRowLimit, CountRowNet, CountRowOutside, CountRowPresent,
        CountRowRoute, CountRowSum, Counts, compare,
    },
    scalar::{Scalar, scalar},
    structured::{DocumentPostings, FieldIndex, ScalarRange},
};
use kasumi_types::{ErrorCode, ScalarType};
use serde_json::Value;
use std::{
    ops::Bound::{Excluded, Included, Unbounded},
    sync::Arc,
};

const WIDTH: usize = 96;

// Vary adjacent lengths so a resume error at a batch boundary changes the
// answer. Missing and null occupy two forward probes but contribute no rows.
fn index() -> (FieldIndex, [Value; WIDTH]) {
    let kind = ScalarType::String;
    let keys = std::array::from_fn(|i| key(kind, i));
    let mut field = FieldIndex {
        kind,
        share_strings: false,
        max_posting_len: 1,
        equal_pairs: 0,
        entries: Default::default(),
        present: Default::default(),
    };
    let mut next = 0;
    let mut add = |k: Scalar, n| {
        for _ in 0..n {
            let id = Arc::<str>::from(format!("d{next:03}"));
            next += 1;
            if k != Scalar::Missing {
                field.present.insert(id.clone());
            }
            field.insert(k.clone(), &mut DocumentPostings::new(&id, 1));
        }
    };
    add(Scalar::Missing, 2);
    add(Scalar::Null, 3);
    for (i, key) in keys.iter().enumerate() {
        add(scalar(Some(key), Some(kind)).unwrap(), 1 + i % 4);
    }
    assert_eq!(field.present.len(), 243);
    (field, keys)
}

fn run(timed: bool) {
    use Row::{Scan, Tail};
    let (field, k) = index();
    let cancel = QueryCancellation::default();
    // Poll counts are for exact and one-row-short budgets. An exact
    // batch of 32 polls again for exhaustion only if the budget held.
    for (label, lower, upper, rows, (polls, tight_polls), expected) in [
        (
            "batch31",
            Included(&k[0]),
            Excluded(&k[31]),
            76,
            (2, 2),
            Scan,
        ),
        (
            "batch32",
            Included(&k[0]),
            Excluded(&k[32]),
            80,
            (3, 2),
            Scan,
        ),
        (
            "batch33",
            Included(&k[0]),
            Excluded(&k[33]),
            81,
            (3, 3),
            Scan,
        ),
        ("all", Unbounded, Unbounded, 240, (3, 3), Tail(1, Some(0))),
        (
            "forward",
            Included(&k[5]),
            Unbounded,
            229,
            (3, 3),
            Tail(1, Some(11)),
        ),
        (
            "forward_resume",
            Included(&k[6]),
            Unbounded,
            227,
            (4, 4),
            Tail(1, None),
        ),
        (
            "reverse",
            Unbounded,
            Excluded(&k[89]),
            221,
            (3, 3),
            Tail(2, Some(19)),
        ),
        (
            "reverse_resume",
            Unbounded,
            Excluded(&k[88]),
            220,
            (4, 4),
            Tail(2, None),
        ),
    ] {
        let range = ScalarRange::new(&field, lower, upper).unwrap();
        assert_eq!(range.entries().map(|(_, p)| p.len()).sum::<usize>(), rows);
        let tail = matches!(expected, Tail(..));
        for (scope, component, reached) in [
            ("batch_walk", CountRowBatch, true),
            ("sum_walk", CountRowSum, true),
            ("limit_walk", CountRowLimit, true),
            ("route_walk", CountRowRoute, true),
            ("edge_walk", CountRowEdge, tail),
            ("present_walk", CountRowPresent, tail),
            (
                "outside_walk",
                CountRowOutside,
                tail && !matches!(expected, Tail(_, Some(0))),
            ),
            (
                "net_walk",
                CountRowNet,
                matches!(expected, Tail(_, Some(_))),
            ),
            ("walk", Counts, true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_row();
                    let token = QueryCancellation::after_checks(polls);
                    assert_eq!(range.row_count(rows, &token).unwrap(), rows, "{label}");
                    assert_eq!(take_row(), Some(expected), "{label}");
                    assert!(token.check().is_err(), "{label}");

                    let token = QueryCancellation::after_checks(tight_polls);
                    let error = range.row_count(rows - 1, &token).unwrap_err();
                    assert_eq!(error.code, ErrorCode::ResourceExhausted);
                    assert_eq!(error.message, "query candidate budget exceeded", "{label}");
                    assert_eq!(take_row(), Some(expected), "{label}");
                    assert!(token.check().is_err(), "{label}");
                    let stop = QueryCancellation::after_checks(tight_polls - 1);
                    let error = range.row_count(rows - 1, &stop).unwrap_err();
                    assert_eq!(error.message, "query work cancelled", "{label}");

                    // Fail before any possible complement lookup.
                    let _ = take_row();
                    let error = range.row_count(0, &cancel).unwrap_err();
                    assert_eq!(error.message, "query candidate budget exceeded", "{label}");
                    assert_eq!(take_row(), Some(Scan), "{label}");
                });
            }
            if timed {
                let measure = |range: &ScalarRange<'_>, rust| {
                    component.with_rust(rust, || range.row_count(rows, &cancel).unwrap())
                };
                compare(
                    &format!("row_{scope}_{label}"),
                    std::slice::from_ref(&range),
                    128,
                    |range| measure(range, false),
                    |range| measure(range, true),
                );
            }
        }
    }
}

#[test]
fn row_counts_preserve_caps_poll_order_and_resume_position() {
    run(false);
}

#[test]
fn row_counts_poll_even_for_empty_ranges() {
    let (field, keys) = index();
    let first = &keys[0];
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            for (lower, polls, stage) in
                [(Included(first), 1, None), (Unbounded, 2, Some(Row::Scan))]
            {
                let range = ScalarRange::new(&field, lower, Excluded(first)).unwrap();
                let _ = take_row();
                let token = QueryCancellation::after_checks(polls);
                assert_eq!(range.row_count(0, &token).unwrap(), 0);
                assert_eq!(take_row(), stage);
                assert!(token.check().is_err());
                let stop = QueryCancellation::after_checks(polls - 1);
                let err = range.row_count(0, &stop).unwrap_err();
                assert_eq!(err.message, "query work cancelled");
            }
        });
    }
}

#[test]
fn excluded_tail_uses_at_most_eight_keys_in_either_direction() {
    let (field, keys) = index();
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let policy = RowPolicy::current();
            for (i, key) in keys.iter().enumerate() {
                for (lower, upper, reverse, excluded) in [
                    (Included(key), Unbounded, false, 0..i),
                    (Excluded(key), Unbounded, false, 0..i + 1),
                    (Unbounded, Included(key), true, i + 1..WIDTH),
                    (Unbounded, Excluded(key), true, i..WIDTH),
                ] {
                    let range = ScalarRange::new(&field, lower, upper).unwrap();
                    let bounds = range.bounds.as_ref().unwrap();
                    let inside = WIDTH - excluded.len();
                    let skipped = excluded.len() + if reverse { 0 } else { 2 };
                    let outside: usize = excluded.map(|j| 1 + j % 4).sum();
                    let mut probes = 0;
                    let edge = field.entries.iter().inspect(|_| probes += 1);
                    let answer = if reverse {
                        ScalarRange::excluded_tail(edge.rev(), bounds, policy)
                    } else {
                        ScalarRange::excluded_tail(edge, bounds, policy)
                    };
                    assert_eq!(answer, (skipped < 8).then_some(outside));
                    assert_eq!(probes, (skipped + 1).min(8));

                    // The caller only probes after a full batch. Check
                    // every possible strict resume key in both directions.
                    let expected = if inside < 32 {
                        Row::Scan
                    } else {
                        Row::Tail(if reverse { 2 } else { 1 }, answer)
                    };
                    let _ = take_row();
                    let count = range.row_count(240 - outside, &QueryCancellation::default());
                    assert_eq!(count.unwrap(), 240 - outside);
                    assert_eq!(take_row(), Some(expected));
                }
            }
            // Exhaustion must also be observed within the eight attempts.
            let range = ScalarRange::new(&field, Included(&keys[WIDTH - 1]), Unbounded).unwrap();
            let bounds = range.bounds.as_ref().unwrap();
            for n in 0usize..=8 {
                let edge = field.entries.iter().take(n);
                let outside = (0..n.saturating_sub(2)).map(|i| 1 + i % 4).sum();
                assert_eq!(
                    ScalarRange::excluded_tail(edge, bounds, policy),
                    (n < 8).then_some(outside)
                );
            }
        });
    }
}

#[test]
#[ignore = "paired release-mode scalar row-count walks"]
fn bench_makoto_row_walks() {
    run(true);
}
