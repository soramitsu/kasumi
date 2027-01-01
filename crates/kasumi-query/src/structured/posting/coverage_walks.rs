//! Time lookup and page construction. Check the decisions and consume any
//! tail outside the timed loop, including after a full 128-posting page.
use super::{
    Coverage, take_coverage,
    walks::{Capacity, fixture, key},
};
use crate::{
    QueryCancellation, QueryMemory,
    paired_bench::{CountPostingCoverage, CountPostingCutoff, CountPostingEqual, Counts, compare},
    scalar::Scalar,
    structured::{DocumentPostings, GroupPostings, Node, Structured, Test},
    workspace,
};
use kasumi_types::{ErrorCode, ScalarType};
use std::{hint::black_box, ops::Bound, sync::Arc};

fn index(rows: usize, width: usize) -> Structured {
    let universe = if width >= 128 { 520 } else { 64 };
    let mut index = fixture(ScalarType::String, rows, width, universe - 2);
    // An unbounded lower endpoint starts after both keys, before any polls.
    let field = index.fields.get_mut("/bucket").unwrap();
    for (kind, name) in [(Scalar::Missing, "missing"), (Scalar::Null, "null")] {
        let id = Arc::<str>::from(name);
        index.ids.insert(id.clone());
        if kind == Scalar::Null {
            field.present.insert(id.clone());
        }
        field.insert(kind, &mut DocumentPostings::new(&id, 1));
    }
    index
}

fn run(timed: bool) {
    let bytes = workspace::imbl_iterator_bytes().unwrap();
    let cancel = QueryCancellation::default();
    // Deliberately vary the supplied count independently of the actual
    // posting lengths. A short or long result must discard the entire page.
    for (label, rows, width, matches) in [
        ("eq_exact", 8, 1, 8),
        ("eq_short", 7, 1, 8),
        ("eq_long", 9, 1, 8),
        ("even", 8, 4, 8),
        ("odd", 9, 4, 9),
        ("thin", 9, 5, 9),
        ("early", 10, 7, 10),
        ("short", 7, 3, 8),
        ("long", 9, 3, 8),
        ("full", 256, 128, 256),
        ("refill", 258, 129, 258),
        ("limit", 257, 129, 257),
        ("late_short", 257, 129, 258),
        ("late_long", 259, 129, 258),
    ] {
        let tree = index(rows, width);
        let field = &tree.fields["/bucket"];
        let expected: Vec<_> = field.entries.values().skip(2).take(width).collect();
        assert_eq!(expected.iter().map(|p| p.len()).sum::<usize>(), rows);
        let first = key(field.kind, 0);
        let end = key(field.kind, width);
        let equal = width == 1;
        let filter = Node::Leaf {
            path: "/bucket",
            test: if equal {
                Test::Eq(&first)
            } else {
                Test::Range {
                    lower: Bound::Unbounded,
                    upper: Bound::Excluded(&end),
                }
            },
        };
        let cutoff = 2 * width > matches;
        let (decision, visits) = if equal {
            (Coverage::Equal(rows, rows == matches), 0)
        } else if cutoff {
            let stopped = matches / 2 + 1;
            (Coverage::Cutoff(stopped), stopped)
        } else {
            (Coverage::Final(width, rows, rows == matches), width)
        };
        for (scope, component, reached) in [
            ("equal_walk", CountPostingEqual, equal),
            ("cutoff_walk", CountPostingCutoff, !equal),
            ("final_walk", CountPostingCoverage, !equal && !cutoff),
            ("walk", Counts, true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_coverage();
                    let mut memory = QueryMemory::empty(Capacity(if equal { 0 } else { bytes }));
                    let token = QueryCancellation::after_checks(visits);
                    let page = tree
                        .group_postings(&filter, matches, &token, &mut memory)
                        .unwrap();
                    assert_eq!(take_coverage(), Some(decision), "{label}");
                    assert_eq!(page.is_some(), !cutoff && rows == matches, "{label}");
                    assert!(token.check().is_err(), "{label}");
                    assert_eq!(memory.peak_bytes(), if equal { 0 } else { bytes });
                    assert_eq!(memory.live_bytes(), 0);
                    if let Some(mut page) = page {
                        assert_eq!(matches!(page, GroupPostings::Single(_)), equal);
                        for posting in &expected {
                            assert!(std::ptr::eq(page.next().unwrap(), *posting), "{label}");
                        }
                        assert!(page.next().is_none());
                    }
                    if !equal {
                        // Cancellation wins even on the posting that would
                        // cause the cutoff or finish the range.
                        let stop = QueryCancellation::after_checks(visits - 1);
                        let err = tree
                            .group_postings(&filter, matches, &stop, &mut memory)
                            .err()
                            .unwrap();
                        assert_eq!(err.message, "query work cancelled");
                        assert_eq!(take_coverage(), None);
                        assert_eq!(memory.live_bytes(), 0);
                        let mut denied = QueryMemory::empty(Capacity(bytes - 1));
                        let err = tree
                            .group_postings(&filter, matches, &cancel, &mut denied)
                            .err()
                            .unwrap();
                        assert_eq!(err.code, ErrorCode::ResourceExhausted);
                        assert_eq!(err.message, "posting iterator refused");
                        assert_eq!(take_coverage(), None);
                        assert_eq!(denied.peak_bytes(), 0);
                    }
                });
            }
            if timed {
                let measure = |node: &Node<'_>, rust| {
                    component.with_rust(rust, || {
                        let mut memory = QueryMemory::empty(Capacity(bytes));
                        black_box(
                            tree.group_postings(node, matches, &cancel, &mut memory)
                                .unwrap(),
                        )
                        .is_some()
                    })
                };
                compare(
                    &format!("coverage_{scope}_{label}"),
                    std::slice::from_ref(&filter),
                    if width >= 128 { 16 } else { 256 },
                    |node| measure(node, false),
                    |node| measure(node, true),
                );
            }
        }
    }
}

#[test]
fn coverage_walks_require_matching_lengths_and_stop_at_the_first_excess() {
    run(false);
}

#[test]
fn absent_key_and_empty_interval_do_not_decide_coverage() {
    let tree = index(8, 4);
    let absent = key(ScalarType::String, 6);
    for test in [
        Test::Eq(&absent),
        Test::Range {
            lower: Bound::Included(&absent),
            upper: Bound::Excluded(&absent),
        },
    ] {
        let filter = Node::Leaf {
            path: "/bucket",
            test,
        };
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let _ = take_coverage();
                let mut memory = QueryMemory::empty(Capacity(0));
                let cancel = QueryCancellation::after_checks(0);
                assert!(
                    tree.group_postings(&filter, 8, &cancel, &mut memory)
                        .unwrap()
                        .is_none()
                );
                assert_eq!(take_coverage(), None);
                assert_eq!(memory.peak_bytes(), 0);
                assert!(!cancel.is_cancelled());
            });
        }
    }
}

#[test]
#[ignore = "paired release-mode posting length and range coverage walks"]
fn bench_makoto_coverage_walk() {
    run(true);
}
