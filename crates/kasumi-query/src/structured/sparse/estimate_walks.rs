//! Measure range estimates over prepared posting trees. No documents are read.
use super::{NarrowPolicy, estimate::take_estimate};
use crate::{
    paired_bench::{
        CountEstimateAdd, CountEstimateBroad, CountEstimateLimit, CountEstimateStop, Counts,
        compare,
    },
    scalar::Scalar,
    structured::{DocumentPostings, FieldIndex, IdSet, Node, Structured, Test},
};
use kasumi_types::{ErrorCode, ScalarType};
use serde_json::Value;
use std::ops::Bound;

const LIMIT: u8 = 1;
const ADD: u8 = 2;
const STOP: u8 = 4;
const BROAD: u8 = 8;
const EXACT: u8 = LIMIT | ADD | STOP;
const EXCESS: u8 = EXACT | BROAD;
pub(super) const LENGTHS: &[usize] = &[1, 3, 2, 10, 1, 4];

pub(super) fn fixture(lengths: &[usize]) -> Structured {
    let rows: usize = lengths.iter().sum();
    let ids: IdSet = (0..rows).map(|i| format!("d{i:04}")).collect();
    let mut field = FieldIndex {
        kind: ScalarType::String,
        share_strings: false,
        max_posting_len: 1,
        equal_pairs: 0,
        entries: Default::default(),
        present: ids.clone(),
    };
    let mut owners = ids.iter();
    for (i, &length) in lengths.iter().enumerate() {
        let key = Scalar::String(format!("{i:04}").into());
        for id in owners.by_ref().take(length) {
            field.insert(key.clone(), &mut DocumentPostings::new(id, 1));
        }
    }
    Structured {
        fields: [("/bucket".into(), field)].into(),
        ids,
        joint: None,
        unique: Default::default(),
    }
}

pub(super) fn key(i: usize) -> Value {
    Value::String(format!("{i:04}"))
}

pub(super) fn range<'a>(lower: &'a Value, upper: &'a Value) -> Node<'a> {
    Node::Leaf {
        path: "/bucket",
        test: Test::Range {
            lower: Bound::Included(lower),
            upper: Bound::Excluded(upper),
        },
    }
}

struct Walk<'a> {
    tree: &'a Structured,
    node: Node<'a>,
    universe: usize,
    budget: usize,
}

impl Walk<'_> {
    fn estimate(&self) -> Option<usize> {
        self.tree
            .estimate(&self.node, self.universe, self.budget, true)
            .unwrap()
    }
}

fn run(timed: bool) {
    let mixed = fixture(LENGTHS);
    let singletons = fixture(&[1; 4098]);
    let all = mixed.ids.len();
    let cap = singletons.ids.len();
    for (label, tree, bounds, universe, budget, expected, mask) in [
        ("miss", &mixed, 6..7, all, 0, 0, LIMIT),
        ("one", &mixed, 0..1, all, 16, 1, EXACT),
        ("exact", &mixed, 0..3, all, 6, 6, EXACT),
        ("uneven", &mixed, 0..6, all, usize::MAX, 21, EXACT),
        ("zero", &mixed, 0..6, all, 0, all, EXCESS),
        ("first", &mixed, 1..6, all, 2, all, EXCESS),
        ("over", &mixed, 0..6, all, 4, all, EXCESS),
        ("floor", &mixed, 0..6, 5, 4, 6, EXCESS),
        ("cap", &singletons, 0..4096, cap, cap, 4096, EXACT),
        ("cap_over", &singletons, 0..4097, cap, cap, cap, EXCESS),
    ] {
        let lower = key(bounds.start);
        let upper = key(bounds.end);
        let walk = Walk {
            tree,
            node: range(&lower, &upper),
            universe,
            budget,
        };
        for (scope, component, bit) in [
            ("limit_walk", CountEstimateLimit, LIMIT),
            ("add_walk", CountEstimateAdd, ADD),
            ("stop_walk", CountEstimateStop, STOP),
            ("broad_walk", CountEstimateBroad, BROAD),
            ("walk", Counts, mask),
        ] {
            if mask & bit == 0 {
                continue;
            }
            let execute = |walk: &Walk<'_>, rust| component.with_rust(rust, || walk.estimate());
            for rust in [false, true] {
                let _ = take_estimate();
                assert_eq!(execute(&walk, rust), Some(expected), "{label} {scope}");
                assert_eq!(take_estimate(), mask, "{label} {scope}");
            }
            if timed {
                compare(
                    &format!("estimate_{scope}_{label}"),
                    std::slice::from_ref(&walk),
                    16,
                    |w| execute(w, false),
                    |w| execute(w, true),
                );
            }
        }
    }
}

#[test]
fn estimates_match_posting_lengths_and_visited_decisions() {
    run(false);
}

#[test]
fn estimate_returns_the_first_excess_prefix() {
    let tree = fixture(LENGTHS);
    let (lo, hi) = (key(0), key(6));
    let node = range(&lo, &hi);
    // With a reduced universe the result exposes exactly where the walk
    // stopped. A later posting would increase the returned bound.
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            for budget in 0..21 {
                let prefix = [1, 4, 6, 16, 17, 21].into_iter().find(|&n| n > budget);
                assert_eq!(tree.estimate(&node, budget, budget, false).unwrap(), prefix);
            }
        });
    }
}

#[test]
fn estimates_respect_conjunct_budgets_and_direct_lookup() {
    let tree = fixture(LENGTHS);
    let all = tree.ids.len();
    let keys = (0..=7).map(key).collect::<Vec<_>>();
    let span = |lo: usize, hi: usize| range(&keys[lo], &keys[hi]);
    // Equality sets budget 3 before any range. The first size-3 range ties
    // it exactly. The size-1 range then makes the same size-3 range broad.
    let children = [
        span(0, 4),
        span(0, 3),
        Node::Leaf {
            path: "/bucket",
            test: Test::Eq(&keys[1]),
        },
        span(1, 2),
        span(0, 1),
        span(1, 2),
        Node::Leaf {
            path: "/unknown",
            test: Test::Eq(&keys[0]),
        },
    ];
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let _ = take_estimate();
            assert_eq!(
                tree.conjunct_order(&children, all, true).unwrap(),
                [4, 2, 3, 0, 1, 5, 6]
            );
            assert_eq!(take_estimate(), EXCESS);
            for (node, direct, mask) in [
                (span(6, 7), false, LIMIT),
                (span(2, 3), false, EXACT),
                (span(1, 2), true, EXCESS),
            ] {
                let selected = NarrowPolicy::current()
                    .direct(2, all, || tree.estimate(&node, all, 2, true))
                    .unwrap();
                assert_eq!(selected, direct);
                assert_eq!(take_estimate(), mask);
            }
        });
    }
}

#[test]
fn empty_and_invalid_bounds_skip_estimation() {
    let tree = fixture(LENGTHS);
    let (lo, hi, bad) = (key(0), key(1), Value::Bool(true));
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let _ = take_estimate();
            for node in [range(&lo, &lo), range(&hi, &lo)] {
                assert_eq!(tree.estimate(&node, 21, 0, true).unwrap(), Some(0));
            }
            for node in [range(&bad, &hi), range(&lo, &bad)] {
                let error = tree.estimate(&node, 21, 0, true).unwrap_err();
                assert_eq!(error.code, ErrorCode::InvalidArgument);
                assert_eq!(
                    tree.conjunct_order(&[node], 21, true).unwrap_err().code,
                    error.code
                );
            }
            assert_eq!(take_estimate(), 0);
        });
    }
}

#[test]
#[ignore = "paired release-mode prepared range estimates"]
fn bench_makoto_estimate_walks() {
    run(true);
}
