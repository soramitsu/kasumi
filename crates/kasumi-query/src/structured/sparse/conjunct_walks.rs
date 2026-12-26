//! Order prepared conjuncts over the same posting lengths as the range tests.
use super::{
    conjunct::take_conjunct,
    estimate::take_estimate,
    estimate_walks::{LENGTHS, fixture, key, range},
};
use crate::{
    paired_bench::{CountConjunctBudget, CountConjunctCompare, CountConjunctPass, Counts, compare},
    structured::{Node, Test},
};
use kasumi_types::{ErrorCode, ScalarType};
use serde_json::Value;
use std::ops::Bound;

const PASS: u8 = 1;
const BUDGET: u8 = 2;
const COMPARE: u8 = 4;
const ALL: u8 = PASS | BUDGET | COMPARE;

fn equality(value: &Value) -> Node<'_> {
    Node::Leaf {
        path: "/bucket",
        test: Test::Eq(value),
    }
}

fn unknown_range() -> Node<'static> {
    Node::Leaf {
        path: "/unindexed",
        test: Test::Range {
            lower: Bound::Unbounded,
            upper: Bound::Unbounded,
        },
    }
}

fn run(timed: bool) {
    let tree = fixture(LENGTHS);
    let all = tree.ids.len();
    let keys = (0..=LENGTHS.len()).map(key).collect::<Vec<_>>();
    let eq = |i: usize| equality(&keys[i]);
    let span = |lo: usize, hi: usize| range(&keys[lo], &keys[hi]);
    let unknown = || Node::Not(Box::new(eq(0)));

    // Each block ranks as [unknown, 1, 10, 1, broad, 21, unknown, 3].
    // Use a stable sort over hand-assigned ranks to check ties across blocks.
    let wide = (0..8)
        .flat_map(|_| {
            [
                unknown(),
                span(0, 1),
                eq(3),
                eq(0),
                span(1, 2),
                Node::All,
                unknown_range(),
                eq(1),
            ]
        })
        .collect::<Vec<_>>();
    let mut wide_order = (0..wide.len()).collect::<Vec<_>>();
    wide_order.sort_by_key(|i| [4, 0, 2, 0, 3, 3, 4, 1][i % 8]);
    for (label, children, universe, expected, mask) in [
        ("single_unknown", vec![unknown()], all, vec![0], PASS),
        (
            "single_range",
            vec![span(0, 3)],
            all,
            vec![0],
            PASS | BUDGET,
        ),
        (
            "unknowns",
            vec![unknown_range(), unknown(), unknown_range(), unknown()],
            all,
            vec![0, 1, 2, 3],
            PASS | COMPARE,
        ),
        (
            "sorted",
            vec![eq(0), eq(2), eq(1), eq(5), eq(3), Node::All],
            all,
            vec![0, 1, 2, 3, 4, 5],
            ALL,
        ),
        (
            "reverse",
            vec![Node::All, eq(3), eq(5), eq(1), eq(2), eq(0)],
            all,
            vec![5, 4, 3, 2, 1, 0],
            ALL,
        ),
        // A size-three range ties a size-three equality even though
        // the range is visited in the second pass.
        (
            "ties",
            vec![
                span(1, 2),
                eq(1),
                Node::Or(vec![eq(0), eq(2)]),
                eq(1),
                span(1, 2),
            ],
            all,
            vec![0, 1, 2, 3, 4],
            ALL,
        ),
        (
            "maximum",
            vec![
                unknown(),
                Node::All,
                unknown_range(),
                eq(3),
                Node::All,
                unknown(),
            ],
            usize::MAX,
            vec![3, 1, 4, 0, 2, 5],
            ALL,
        ),
        // Equality lowers the budget to three before the size-six range
        // is visited. Its broad estimate then sorts behind the size-ten key.
        (
            "deferred",
            vec![span(0, 3), eq(3), eq(1)],
            all,
            vec![2, 1, 0],
            ALL,
        ),
        // A nested range inside OR runs on the first pass and retains
        // its exact size six. Only the direct range leaf is deferred.
        (
            "nested",
            vec![span(1, 2), Node::Or(vec![span(0, 3)]), eq(3), eq(1)],
            all,
            vec![0, 3, 1, 2],
            ALL,
        ),
        // The size-one range turns the second copy of size three broad.
        (
            "tighten",
            vec![span(1, 2), span(0, 1), span(1, 2), eq(3), Node::All],
            all,
            vec![1, 0, 3, 2, 4],
            ALL,
        ),
        (
            "retain",
            vec![span(1, 2), eq(0), eq(3), unknown(), eq(5), span(0, 1)],
            all,
            vec![1, 5, 4, 2, 0, 3],
            ALL,
        ),
        (
            "zero",
            vec![
                span(0, 1),
                eq(3),
                Node::Not(Box::new(Node::All)),
                eq(2),
                span(3, 3),
            ],
            all,
            vec![2, 4, 3, 1, 0],
            ALL,
        ),
        (
            "interleaved",
            vec![
                unknown(),
                span(0, 3),
                eq(5),
                span(1, 2),
                unknown(),
                span(0, 1),
                eq(1),
            ],
            all,
            vec![5, 3, 6, 2, 1, 0, 4],
            ALL,
        ),
        ("wide", wide, all, wide_order, ALL),
    ] {
        for (scope, component, bit) in [
            ("pass_walk", CountConjunctPass, PASS),
            ("budget_walk", CountConjunctBudget, BUDGET),
            ("compare_walk", CountConjunctCompare, COMPARE),
            ("walk", Counts, mask),
        ] {
            if mask & bit == 0 {
                continue;
            }
            let execute = |nodes: &[Node<'_>], rust| {
                component.with_rust(rust, || tree.conjunct_order(nodes, universe, true).unwrap())
            };
            for rust in [false, true] {
                let _ = take_conjunct();
                assert_eq!(execute(&children, rust), expected, "{scope} {label}");
                assert_eq!(take_conjunct(), mask, "{scope} {label}");
            }
            if timed {
                compare(
                    &format!("conjunct_{scope}_{label}"),
                    &[children.as_slice()],
                    128,
                    |nodes| execute(nodes, false),
                    |nodes| execute(nodes, true),
                );
            }
        }
    }
}

#[test]
fn estimates_rank_by_size_then_source_position_across_passes() {
    run(false);
}

#[test]
fn first_failure_follows_pass_order_even_with_a_zero_budget() {
    let mut tree = fixture(&[]);
    tree.fields.get_mut("/bucket").unwrap().kind = ScalarType::Decimal;
    let bad_type = Value::Bool(true);
    let too_long = Value::String("1".repeat(257));
    let lo = Value::from("0");
    let hi = Value::from("1");
    let invalid_type = tree.estimate(&equality(&bad_type), 0, 0, true).unwrap_err();
    let invalid_length = tree.estimate(&equality(&too_long), 0, 0, true).unwrap_err();
    assert_eq!(invalid_type.code, ErrorCode::InvalidArgument);
    assert_eq!(invalid_length.code, ErrorCode::InvalidArgument);
    assert_ne!(invalid_type, invalid_length);

    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let _ = take_conjunct();
            let _ = take_estimate();
            assert!(tree.conjunct_order(&[], 0, true).unwrap().is_empty());
            assert_eq!(take_conjunct(), 0);
            for (children, error, mask, visited_range) in [
                (
                    vec![
                        range(&bad_type, &hi),
                        equality(&too_long),
                        equality(&bad_type),
                    ],
                    &invalid_length,
                    PASS,
                    false,
                ),
                (
                    vec![
                        range(&too_long, &hi),
                        Node::And(vec![range(&bad_type, &hi)]),
                        equality(&too_long),
                    ],
                    &invalid_type,
                    PASS,
                    false,
                ),
                (
                    vec![
                        range(&too_long, &hi),
                        Node::Not(Box::new(Node::All)),
                        range(&bad_type, &hi),
                    ],
                    &invalid_length,
                    PASS | BUDGET,
                    false,
                ),
                (
                    vec![
                        range(&lo, &hi),
                        range(&bad_type, &hi),
                        equality(&lo),
                        range(&too_long, &hi),
                    ],
                    &invalid_type,
                    PASS | BUDGET,
                    true,
                ),
            ] {
                let result = tree.conjunct_order(&children, 0, true);
                assert_eq!(&result.unwrap_err(), error, "{children:?}");
                assert_eq!(take_conjunct(), mask, "{children:?}");
                assert_eq!(take_estimate() != 0, visited_range, "{children:?}");
            }
        });
    }
}

#[test]
#[ignore = "paired release-mode ordering of prepared conjuncts"]
fn bench_makoto_conjunct_walks() {
    run(true);
}
