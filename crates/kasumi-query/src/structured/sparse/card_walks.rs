//! Evaluate prepared filter trees over posting lengths, without reading documents.
use super::card::take_card;
use crate::{
    paired_bench::{
        CountCardAbsent, CountCardCap, CountCardList, CountCardMin, CountCardMissing,
        CountCardRoute, CountCardSum, Counts, compare,
    },
    scalar::Scalar,
    structured::{DocumentPostings, FieldIndex, IdSet, Node, Structured, Test},
};
use kasumi_types::{ErrorCode, ScalarType};
use serde_json::Value;
use std::sync::Arc;

const MIN: u8 = 1;
const SUM: u8 = 2;
const CAP: u8 = 4;
const LIST: u8 = 8;
const ROUTE: u8 = 16;
const MISSING: u8 = 32;
const ABSENT: u8 = 64;
const NESTED: u8 = MIN | SUM | CAP | LIST | ROUTE;

fn field(ids: &IdSet, lengths: &[(Scalar, usize)]) -> FieldIndex {
    let mut field = FieldIndex {
        kind: ScalarType::String,
        share_strings: false,
        max_posting_len: 1,
        equal_pairs: 0,
        entries: Default::default(),
        present: IdSet::new(),
    };
    let mut owners = ids.iter();
    for (key, len) in lengths {
        for id in owners.by_ref().take(*len) {
            field.insert(key.clone(), &mut DocumentPostings::new(id, 1));
            if key != &Scalar::Missing {
                field.present.insert(Arc::clone(id));
            }
        }
    }
    assert!(owners.next().is_none());
    field
}

fn fixture() -> Structured {
    let ids: IdSet = (0..16).map(|i| format!("d{i:02}")).collect();
    let bucket = field(
        &ids,
        &[
            (Scalar::String("a".into()), 1),
            (Scalar::String("b".into()), 3),
            (Scalar::String("c".into()), 6),
            (Scalar::Null, 2),
            (Scalar::Missing, 4),
        ],
    );
    let complete = field(&ids, &[(Scalar::String("all".into()), ids.len())]);
    Structured {
        fields: [("/bucket".into(), bucket), ("/complete".into(), complete)].into(),
        ids,
        joint: None,
        unique: Default::default(),
    }
}

fn bucket(test: Test<'_>) -> Node<'_> {
    Node::Leaf {
        path: "/bucket",
        test,
    }
}

fn unknown() -> Node<'static> {
    Node::Leaf {
        path: "/unindexed",
        test: Test::Exists(false),
    }
}

fn run(timed: bool) {
    let tree = fixture();
    let all = tree.ids.len();
    let [a, b, c, z] = ["a", "b", "c", "z"].map(Value::from);
    let one = || bucket(Test::Eq(&a));
    let three = || bucket(Test::Eq(&b));
    let six = || bucket(Test::Eq(&c));
    let duplicates = [c.clone(), c.clone(), c.clone()];
    let nulls = [Value::Null, z.clone(), a.clone()];
    let misses = [z.clone(), z.clone()];
    let present = || bucket(Test::Exists(true));
    let missing = || bucket(Test::Exists(false));
    let complete = Node::Leaf {
        path: "/complete",
        test: Test::Exists(false),
    };
    let nested = || {
        Node::And(vec![
            unknown(),
            Node::Or(vec![missing(), three()]),
            bucket(Test::In(&duplicates)),
        ])
    };
    for (label, node, universe, resident, expected, mask) in [
        (
            "replace",
            Node::And(vec![six(), one()]),
            all,
            true,
            Some(1),
            MIN,
        ),
        (
            "retain",
            Node::And(vec![one(), six()]),
            all,
            true,
            Some(1),
            MIN,
        ),
        (
            "tie",
            Node::And(vec![three(), three()]),
            all,
            true,
            Some(3),
            MIN,
        ),
        (
            "zero",
            Node::And(vec![bucket(Test::Eq(&z)), six()]),
            all,
            true,
            Some(0),
            MIN,
        ),
        (
            "skip",
            Node::And(vec![unknown(), six(), unknown(), three()]),
            all,
            true,
            Some(3),
            MIN,
        ),
        (
            "under",
            Node::Or(vec![one(), three()]),
            all,
            true,
            Some(4),
            SUM | CAP,
        ),
        (
            "exact",
            Node::Or(vec![six(), six(), three(), one()]),
            all,
            true,
            Some(16),
            SUM | CAP,
        ),
        (
            "over",
            Node::Or(vec![six(), six(), six()]),
            all,
            true,
            Some(16),
            SUM | CAP,
        ),
        (
            "unknown",
            Node::Or(vec![one(), unknown(), missing()]),
            all,
            true,
            None,
            SUM,
        ),
        ("empty_or", Node::Or(vec![]), all, true, Some(0), CAP),
        // IN counts repeated entries and does not cap the sum at the universe.
        (
            "duplicates",
            bucket(Test::In(&duplicates)),
            all,
            true,
            Some(18),
            LIST,
        ),
        ("nulls", bucket(Test::In(&nulls)), all, true, Some(3), LIST),
        ("miss", bucket(Test::In(&misses)), all, true, Some(0), LIST),
        ("present", present(), all, true, Some(12), ROUTE),
        ("present_subset", present(), 8, false, Some(12), ROUTE),
        ("missing", missing(), all, true, Some(4), ROUTE | MISSING),
        ("missing_cap", missing(), 2, true, Some(2), ROUTE | MISSING),
        ("complete", complete, all, true, Some(0), ROUTE | MISSING),
        ("absent", missing(), 14, false, Some(2), ROUTE | ABSENT),
        ("saturate", missing(), 8, false, Some(0), ROUTE | ABSENT),
        // With 14 candidates the missing posting estimates four, while
        // subtracting the 12 present IDs estimates two.
        ("nested", nested(), 14, true, Some(7), NESTED | MISSING),
        (
            "stored_nested",
            nested(),
            14,
            false,
            Some(5),
            NESTED | ABSENT,
        ),
    ] {
        for (scope, component, bit) in [
            ("min_walk", CountCardMin, MIN),
            ("sum_walk", CountCardSum, SUM),
            ("cap_walk", CountCardCap, CAP),
            ("list_walk", CountCardList, LIST),
            ("route_walk", CountCardRoute, ROUTE),
            ("missing_walk", CountCardMissing, MISSING),
            ("absent_walk", CountCardAbsent, ABSENT),
            ("walk", Counts, mask),
        ] {
            if mask & bit == 0 {
                continue;
            }
            let execute = |n: &Node<'_>, rust| {
                component.with_rust(rust, || {
                    tree.estimate(n, universe, universe, resident).unwrap()
                })
            };
            for rust in [false, true] {
                let _ = take_card();
                assert_eq!(execute(&node, rust), expected, "{label} {scope}");
                assert_eq!(take_card(), mask, "{label} {scope}");
            }
            if timed {
                compare(
                    &format!("card_{scope}_{label}"),
                    std::slice::from_ref(&node),
                    512,
                    |n| execute(n, false),
                    |n| execute(n, true),
                );
            }
        }
    }
}

#[test]
fn cardinalities_and_reached_decisions_match_posting_lengths() {
    run(false);
}

#[test]
fn only_unknown_disjuncts_skip_later_fallible_lookups() {
    let tree = fixture();
    let [a, z] = ["a", "z"].map(Value::from);
    let bad = Value::Bool(true);
    let invalid = || bucket(Test::Eq(&bad));
    let zero = || bucket(Test::Eq(&z));
    let list = [a, bad.clone(), z.clone()];
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let _ = take_card();
            for (node, expected, mask) in [
                (Node::And(vec![]), None, 0),
                (Node::And(vec![unknown(), unknown()]), None, 0),
                (Node::And(vec![unknown(), zero()]), Some(0), 0),
                (bucket(Test::In(&[])), Some(0), 0),
                (Node::Or(vec![unknown(), invalid()]), None, 0),
                (Node::Or(vec![Node::All, unknown(), invalid()]), None, SUM),
            ] {
                assert_eq!(
                    tree.estimate(&node, 1, 1, true).unwrap(),
                    expected,
                    "{node:?}"
                );
                assert_eq!(take_card(), mask, "{node:?}");
            }
            // Even a zero minimum or a sum at the universe must still
            // propagate a later scalar conversion failure.
            for (node, mask) in [
                (Node::And(vec![unknown(), invalid()]), 0),
                (Node::And(vec![zero(), Node::All, invalid()]), MIN),
                (Node::Or(vec![invalid(), unknown()]), 0),
                (Node::Or(vec![Node::All, invalid()]), SUM),
                (bucket(Test::In(&list[1..])), 0),
                (bucket(Test::In(&list)), LIST),
            ] {
                let error = tree.estimate(&node, 1, 1, true).unwrap_err();
                assert_eq!(error.code, ErrorCode::InvalidArgument, "{node:?}");
                assert_eq!(take_card(), mask, "{node:?}");
                let order = tree.conjunct_order(std::slice::from_ref(&node), 1, true);
                assert_eq!(order.unwrap_err(), error, "{node:?}");
                assert_eq!(take_card(), mask, "{node:?}");
            }
        });
    }
}

#[test]
fn conjunct_order_keeps_ties_and_ranks_unknowns_last() {
    let tree = fixture();
    let [a, b, c] = ["a", "b", "c"].map(Value::from);
    let duplicates = [c.clone(), c.clone(), c.clone()];
    let three = || bucket(Test::Eq(&b));
    let children = [
        Node::And(vec![unknown(), bucket(Test::Eq(&c)), three()]),
        Node::Or(vec![three(), bucket(Test::Eq(&a))]),
        bucket(Test::In(&duplicates)),
        bucket(Test::Exists(false)),
        bucket(Test::Exists(true)),
        unknown(),
        Node::Not(Box::new(Node::All)),
        Node::All,
        Node::Or(vec![Node::All, Node::All]),
        Node::Or(vec![three(), unknown()]),
        Node::Not(Box::new(three())),
    ];
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            let _ = take_card();
            // The missing estimate at position 3 ties position 1 when
            // resident, then moves ahead of position 0 when nonresident.
            for (resident, expected, bit) in [
                (true, [6, 0, 1, 3, 4, 7, 8, 2, 5, 9, 10], MISSING),
                (false, [6, 3, 0, 1, 4, 7, 8, 2, 5, 9, 10], ABSENT),
            ] {
                assert_eq!(
                    tree.conjunct_order(&children, 14, resident).unwrap(),
                    expected
                );
                assert_eq!(take_card(), NESTED | bit);
            }
        });
    }
}

#[test]
#[ignore = "paired release-mode prepared Boolean, list and presence estimates"]
fn bench_makoto_card_walks() {
    run(true);
}
