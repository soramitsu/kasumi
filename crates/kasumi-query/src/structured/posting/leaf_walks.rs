//! Exercise one prepared leaf inside the planner's cancellation and memory scope.
use super::{
    leaf::take_leaf,
    walks::{Capacity, fixture},
};
use crate::{
    CollectionRecords, DocumentSource, FieldPredicate, Header, QueryCancellation, QueryIndexes,
    QueryMemory, ReadFailure, ReadResult, Record, SourceIdentity,
    paired_bench::{
        CountLeafLimit, CountLeafMode, CountLeafOrder, CountLeafPartial, Counts, compare,
    },
    structured::{IdSet, Node, Test, reserve_posting_id},
};
use kasumi_types::{CollectionDefinition, ErrorCode, Result, ScalarType};
use serde_json::json;
use std::{io, ops::Bound, sync::Arc};

const LIMIT: u8 = 1;
const MODE: u8 = 2;
const ORDER: u8 = 4;
const PARTIAL: u8 = 8;
const NO_HITS: u8 = MODE | PARTIAL;
const HITS: u8 = NO_HITS | LIMIT;
const STRICT: u8 = HITS | ORDER;
const BASE: u64 = 17;

struct Posting<'a> {
    ids: &'a [&'a str],
    available: bool,
    fault: bool,
}

impl CollectionRecords for Posting<'_> {
    type Failure = io::Error;
    fn identity(&self) -> SourceIdentity<'_> {
        unreachable!()
    }
    fn definition(&self) -> &CollectionDefinition {
        unreachable!()
    }
    fn visit_records(
        &self,
        _: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        unreachable!()
    }
}

impl DocumentSource for Posting<'_> {
    fn indexes(&self) -> &QueryIndexes {
        unreachable!()
    }
    fn with_record<T>(
        &self,
        _: &str,
        _: Option<u64>,
        _: &QueryCancellation,
        _: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        unreachable!()
    }
    fn header_after<T>(
        &self,
        _: Option<&str>,
        _: &QueryCancellation,
        _: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Self::Failure> {
        unreachable!()
    }
    fn visit_field_posting(
        &self,
        field: usize,
        _: FieldPredicate<'_>,
        token: &QueryCancellation,
        mut lend: impl FnMut(&str) -> Result<()>,
    ) -> ReadResult<bool, Self::Failure> {
        assert_eq!(field, 0);
        for &id in self.ids {
            token.check()?;
            lend(id)?;
        }
        if self.fault {
            return Err(ReadFailure::Source(io::Error::other("posting failed")));
        }
        Ok(self.available)
    }
}

fn charge(ids: &[&str]) -> u64 {
    let mut memory = QueryMemory::empty(Capacity(u64::MAX));
    for id in ids {
        reserve_posting_id(&mut memory, id).unwrap();
    }
    memory.live_bytes()
}

fn run(timed: bool) {
    use Test::{Contains, Eq, Exists, In, Range};
    let token = QueryCancellation::default();
    let keys = [json!("x"), json!("y")];
    let range = || Range {
        lower: Bound::Included(&keys[0]),
        upper: Bound::Included(&keys[1]),
    };
    let asc = &["a", "b", "c", "d", "e", "f", "g", "h"][..];
    // Two postings internally sorted by ID. Their concatenation is not sorted.
    let values = &["c", "d", "g", "h", "a", "b", "e", "f"][..];
    let kept = &["b", "d", "f", "h"][..];
    let only: IdSet = kept.iter().copied().collect();
    let prefix = &["a", "aa", "aaa", "aé", "é", "猫"][..];
    let none = &asc[..0];
    // Skipping "a" must leave "d" as the predecessor of "b".
    let reverse = &["d", "a", "b"][..];
    let backwards = &["d", "b"][..];
    let duplicate = &["a", "a"][..];
    let repeat = &["a", "c", "a"][..];
    let over = (
        ErrorCode::ResourceExhausted,
        "query candidate budget exceeded",
    );
    let unordered = (ErrorCode::Corruption, "unordered field postings");
    let partial = (ErrorCode::Corruption, "partial field postings");
    #[rustfmt::skip]
    let cases = [
        // Label, test, lent IDs, restriction, availability, reserved IDs, error, decisions.
        ("equal", Eq(&keys[0]), asc, None, true, asc, None, STRICT),
        ("contains", Contains(&keys[0]), asc, None, true, asc, None, STRICT),
        ("exists", Exists(true), asc, None, true, asc, None, STRICT),
        ("restricted", Exists(false), asc, Some(&only), true, kept, None, STRICT),
        ("prefix", Eq(&keys[0]), prefix, None, true, prefix, None, STRICT),
        ("first", Exists(true), &asc[..3], Some(&only), true, &kept[..1], None, HITS),
        ("range", range(), values, None, true, values, None, HITS),
        ("in", In(&keys), values, None, true, values, None, HITS),
        ("range_restricted", range(), values, Some(&only), true, kept, None, HITS),
        ("partial", Eq(&keys[0]), &asc[..1], None, false, &asc[..1], Some(partial), HITS),
        ("empty", Exists(false), none, None, true, none, None, NO_HITS),
        ("fallback", Eq(&keys[0]), none, None, false, none, None, NO_HITS),
        ("filtered", Exists(true), duplicate, Some(&only), true, none, None, NO_HITS),
        ("filtered_partial", In(&keys), &asc[..1], Some(&only), false, none, Some(partial), NO_HITS),
        ("reverse", Exists(true), reverse, Some(&only), true, backwards, Some(unordered), MODE | LIMIT | ORDER),
        ("duplicate", Eq(&keys[0]), duplicate, None, true, duplicate, Some(unordered), MODE | LIMIT | ORDER),
        ("repeat", In(&keys), repeat, None, true, repeat, Some(unordered), MODE | LIMIT),
        ("full", Exists(true), backwards, None, true, &backwards[..1], Some(over), MODE | LIMIT),
    ];
    for (label, test, ids, restrict, available, reserved, error, mask) in cases {
        let kind = if matches!(test, Contains(_)) {
            ScalarType::StringArray
        } else {
            ScalarType::String
        };
        let mut index = fixture(kind, 0, 1, 0);
        // Some IDs have existing owners and others come only from the source.
        index.ids = only.clone();
        let node = Node::Leaf {
            path: "/bucket",
            test,
        };
        let source = Posting {
            ids,
            available,
            fault: false,
        };
        let cap = reserved.len();
        let peak = BASE + charge(reserved);
        let expected = available.then(|| reserved.iter().copied().collect::<IdSet>());
        let polls = 1 + 2 * ids.len();
        for (scope, component, bit) in [
            ("limit_walk", CountLeafLimit, LIMIT),
            ("mode_walk", CountLeafMode, MODE),
            ("order_walk", CountLeafOrder, ORDER),
            ("partial_walk", CountLeafPartial, PARTIAL),
            ("walk", Counts, mask),
        ] {
            if mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_leaf();
                    let mut memory = QueryMemory::new(Capacity(peak), BASE).unwrap();
                    let exact = QueryCancellation::after_checks(polls);
                    let result =
                        index.stored_candidates(&source, &node, restrict, cap, &exact, &mut memory);
                    assert_eq!(take_leaf(), mask, "{label}");
                    assert!(exact.check().is_err(), "{label}");
                    assert_eq!(memory.peak_bytes(), peak, "{label}");
                    if let Some(want) = error {
                        let ReadFailure::Query(e) = result.unwrap_err() else {
                            panic!("{label}")
                        };
                        assert_eq!((e.code, e.message.as_str()), want, "{label}");
                        assert_eq!(memory.live_bytes(), BASE, "{label}");
                    } else {
                        let found = result.unwrap();
                        assert_eq!(found, expected, "{label}");
                        assert_eq!(memory.live_bytes(), peak, "{label}");
                        for id in found.iter().flatten() {
                            if let Some(owner) = index.ids.get(id) {
                                assert!(Arc::ptr_eq(id, owner), "{label}");
                            }
                        }
                    }

                    // An exhausted cap wins over reservation, which wins over corruption.
                    let fail = |limit, allowance, cancel: &QueryCancellation, message| {
                        let mut scratch = QueryMemory::new(Capacity(allowance), BASE).unwrap();
                        let err = index
                            .stored_candidates(
                                &source,
                                &node,
                                restrict,
                                limit,
                                cancel,
                                &mut scratch,
                            )
                            .unwrap_err();
                        let ReadFailure::Query(e) = err else {
                            panic!("{label}")
                        };
                        assert_eq!(
                            (e.code, e.message.as_str()),
                            (ErrorCode::ResourceExhausted, message),
                            "{label}"
                        );
                        assert_eq!(scratch.live_bytes(), BASE, "{label}");
                    };
                    fail(
                        cap,
                        peak,
                        &QueryCancellation::after_checks(polls - 1),
                        "query work cancelled",
                    );
                    if cap > 0 {
                        fail(cap - 1, peak - 1, &token, over.1);
                        fail(cap, peak - 1, &token, "posting iterator refused");
                    }
                });
            }
            if timed {
                let execute = |node: &Node<'_>, rust| {
                    component.with_rust(rust, || {
                        let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                        index
                            .stored_candidates(&source, node, restrict, cap, &token, &mut memory)
                            .map_err(|err| match err {
                                ReadFailure::Query(e) => (e.code, e.message),
                                ReadFailure::Source(_) => unreachable!(),
                            })
                    })
                };
                compare(
                    &format!("leaf_{scope}_{label}"),
                    std::slice::from_ref(&node),
                    32,
                    |node| execute(node, false),
                    |node| execute(node, true),
                );
            }
        }
    }
}

#[test]
fn leaf_limits_follow_restriction_and_precede_allocation_and_order_checks() {
    run(false);
}

#[test]
fn leaf_preserves_a_source_error_after_lending_even_when_all_ids_are_filtered() {
    let index = fixture(ScalarType::String, 0, 1, 0);
    let node = Node::Leaf {
        path: "/bucket",
        test: Test::Exists(true),
    };
    let source = Posting {
        ids: &["a", "b"],
        available: false,
        fault: true,
    };
    let empty = IdSet::new();
    for restrict in [None, Some(&empty)] {
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let mut memory = QueryMemory::new(Capacity(u64::MAX), BASE).unwrap();
                let _ = take_leaf();
                let err = index
                    .stored_candidates(
                        &source,
                        &node,
                        restrict,
                        2,
                        &QueryCancellation::default(),
                        &mut memory,
                    )
                    .unwrap_err();
                let ReadFailure::Source(e) = err else {
                    panic!("lost source failure")
                };
                assert_eq!(e.to_string(), "posting failed");
                assert_eq!(
                    take_leaf(),
                    if restrict.is_some() {
                        MODE
                    } else {
                        MODE | LIMIT | ORDER
                    }
                );
                assert_eq!(memory.live_bytes(), BASE);
            });
        }
    }
}

#[test]
#[ignore = "paired release-mode stored leaf walks"]
fn bench_makoto_leaf_walks() {
    run(true);
}
