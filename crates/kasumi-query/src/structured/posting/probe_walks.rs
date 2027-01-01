//! Time the two-leaf intersection on a prepared index. The first range
//! supplies the ID allocations for any survivors of direct probing.
use super::{
    Probe::{Absent, Empty, Merge, Scan, SmallerOrEqual},
    take_probe,
    walks::{fixture, key},
};
use crate::{
    QueryCancellation,
    paired_bench::{CountProbeNonempty, CountProbeSize, Counts, compare},
    scalar::{Scalar, indexed_values},
    structured::{DocumentPostings, FieldIndex, Node, Structured, Test},
};
use kasumi_types::{ErrorCode, ScalarType};
use serde_json::{Value, json};
use std::{ops::Bound, sync::Arc};

fn index(test: &Test<'_>, size: usize, hits: usize) -> Structured {
    // IDs 0..8 occupy two range keys. Start the second posting at the
    // selected suffix of those IDs, then fill it from outside the range.
    let mut tree = fixture(ScalarType::String, 8, 2, 64);
    let mut field = FieldIndex {
        kind: if matches!(test, Test::Contains(_)) {
            ScalarType::StringArray
        } else {
            ScalarType::String
        },
        share_strings: false,
        max_posting_len: 1,
        equal_pairs: 0,
        entries: Default::default(),
        present: Default::default(),
    };
    let start = 8 - hits;
    for (i, owner) in tree.ids.iter().enumerate() {
        // Reopened indexes can own equal ID strings at distinct addresses.
        let id = Arc::<str>::from(owner.as_ref());
        let selected = (start..start + size).contains(&i);
        let value = match test {
            Test::Eq(_) => Some(json!(if selected { "yes" } else { "no" })),
            Test::Contains(_) if selected => Some(json!(["yes", "yes"])),
            Test::Contains(_) => Some(json!(["no"])),
            Test::Exists(false) => (!selected).then_some(Value::Null),
            _ => unreachable!(),
        };
        if value.is_some() {
            field.present.insert(id.clone());
        }
        let mut row = DocumentPostings::new(&id, 1);
        for k in indexed_values(value.as_ref(), field.kind).unwrap() {
            field.insert(k, &mut row);
        }
    }
    let selected = if matches!(test, Test::Exists(false)) {
        Scalar::Missing
    } else {
        Scalar::String("yes".to_owned().into())
    };
    let other = field.entries.get(&selected);
    assert_eq!(other.map(|p| p.len()), (size > 0).then_some(size));
    if let Some(posting) = other {
        for id in posting {
            assert!(!Arc::ptr_eq(id, tree.ids.get(id).unwrap()));
        }
    }
    tree.fields.insert("/other".into(), field);
    tree
}

fn range(end: &Value) -> Node<'_> {
    Node::Leaf {
        path: "/bucket",
        test: Test::Range {
            lower: Bound::Unbounded,
            upper: Bound::Excluded(end),
        },
    }
}

fn run(timed: bool) {
    let cancel = QueryCancellation::default();
    let yes = json!("yes");
    // For 8 candidates and 39 or 40 other IDs, probes cost 8 * 6.
    // Merging costs 47 or 48. A tie in work favors probing.
    for (label, size, hits, test, decision) in [
        ("empty", 40, 0, Test::Eq(&yes), Empty),
        ("absent", 0, 0, Test::Eq(&yes), Absent),
        ("shorter", 7, 4, Test::Eq(&yes), SmallerOrEqual),
        ("tie", 8, 4, Test::Eq(&yes), SmallerOrEqual),
        ("larger", 9, 4, Test::Eq(&yes), Merge),
        ("merge", 39, 4, Test::Eq(&yes), Merge),
        ("boundary", 40, 4, Test::Eq(&yes), Scan),
        ("hit", 41, 8, Test::Eq(&yes), Scan),
        ("miss", 41, 0, Test::Eq(&yes), Scan),
        ("contains", 40, 4, Test::Contains(&yes), Scan),
        ("missing", 40, 4, Test::Exists(false), Scan),
    ] {
        let tree = index(&test, size, hits);
        let width = if decision == Empty { 0 } else { 2 };
        let cap = width * 4;
        let end = key(ScalarType::String, width);
        let first = range(&end);
        let second = Node::Leaf {
            path: "/other",
            test,
        };
        let walk = |limit, token: &QueryCancellation| {
            tree.intersect_range_posting(&first, &second, limit, token)
        };
        for (scope, component, reached) in [
            ("nonempty_walk", CountProbeNonempty, true),
            (
                "size_walk",
                CountProbeSize,
                !matches!(decision, Empty | Absent),
            ),
            ("walk", Counts, true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_probe();
                    let checks = width + if decision == Scan { cap } else { 0 };
                    let token = QueryCancellation::after_checks(checks);
                    let result = walk(cap, &token).unwrap();
                    assert_eq!(take_probe(), Some(decision), "{label}");
                    assert!(token.check().is_err(), "{label}");
                    assert_eq!(result.is_none(), matches!(decision, SmallerOrEqual | Merge));
                    if let Some(ids) = result {
                        assert_eq!(ids.len(), hits, "{label}");
                        for (id, owner) in ids.iter().zip(tree.ids.iter().skip(8 - hits)) {
                            assert!(Arc::ptr_eq(id, owner), "{label}");
                        }
                    }
                    if cap > 0 {
                        // The full range must fit even if the second key
                        // is absent or the eventual intersection is empty.
                        let err = walk(cap - 1, &cancel).unwrap_err();
                        assert_eq!(err.code, ErrorCode::ResourceExhausted);
                        assert_eq!(err.message, "query candidate budget exceeded");
                        assert_eq!(take_probe(), None);
                        let stop = QueryCancellation::after_checks(width - 1);
                        let err = walk(cap - 1, &stop).unwrap_err();
                        assert_eq!(err.message, "query work cancelled");
                        assert_eq!(take_probe(), None);
                    }
                    if decision == Scan {
                        let stop = QueryCancellation::after_checks(checks - 1);
                        let err = walk(cap, &stop).unwrap_err();
                        assert_eq!(err.message, "query work cancelled");
                    }
                });
            }
            if timed {
                let measure = |node: &Node<'_>, rust| {
                    component.with_rust(rust, || {
                        tree.intersect_range_posting(node, &second, cap, &cancel)
                            .unwrap()
                    })
                };
                compare(
                    &format!("probe_{scope}_{label}"),
                    std::slice::from_ref(&first),
                    128,
                    |node| measure(node, false),
                    |node| measure(node, true),
                );
            }
        }
    }
}

#[test]
fn probe_walks_charge_the_range_and_keep_its_owners() {
    run(false);
}

#[test]
fn empty_or_over_budget_range_skips_second_key_conversion() {
    let invalid = json!(false);
    let test = Test::Eq(&invalid);
    let tree = index(&test, 40, 4);
    let second = Node::Leaf {
        path: "/other",
        test,
    };
    let walk = |width, cap| {
        let end = key(ScalarType::String, width);
        tree.intersect_range_posting(&range(&end), &second, cap, &QueryCancellation::default())
    };
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            assert!(walk(0, 0).unwrap().unwrap().is_empty());
            assert_eq!(
                walk(2, 7).unwrap_err().message,
                "query candidate budget exceeded"
            );
            assert_eq!(
                walk(2, 8).unwrap_err().message,
                "value does not match the declared scalar type"
            );
        });
    }
}

#[test]
#[ignore = "paired release-mode intersections of ranges with single postings"]
fn bench_makoto_probe_walk() {
    run(true);
}
