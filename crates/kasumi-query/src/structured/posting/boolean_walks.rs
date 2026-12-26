//! Run the recursive Boolean planner over prepared roots without reading documents.
use super::{
    take_boolean,
    walks::{fixture, key},
};
use crate::{
    CollectionRecords, DocumentSource, Header, QueryCancellation, QueryIndexes, QueryMemory,
    ReadFailure, ReadResult, Record, SourceIdentity,
    paired_bench::{
        CountBooleanHalf, CountBooleanLimit, CountBooleanMinus, CountBooleanStop, CountBooleanSwap,
        CountBooleanWalk, Counts, compare,
    },
    source_test_utils::FixtureWorkspace,
    structured::{FieldIndex, IdSet, Node, Structured, Test},
};
use kasumi_types::{CollectionDefinition, ErrorCode, Result, ScalarType};
use std::{convert::Infallible, ops::Range, sync::Arc};

const SWAP: u8 = 1;
const WALK: u8 = 2;
const LIMIT: u8 = 4;
const MINUS: u8 = 8;
const HALF: u8 = 16;
const STOP: u8 = 32;
const UNION: u8 = SWAP | WALK | LIMIT;
const COMPLEMENT: u8 = MINUS | LIMIT | HALF;

// A fallback to a document scan would change what a prepared walk measures.
struct NoReads;

impl CollectionRecords for NoReads {
    type Failure = Infallible;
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

impl DocumentSource for NoReads {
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
}

struct Walk<'a> {
    index: &'a Structured,
    node: Node<'a>,
    expected: IdSet,
    shared: Option<&'a IdSet>,
    cap: usize,
    polls: usize,
    mask: u8,
    // At cap - 1, the child may fail before the parent makes any decision.
    short: (usize, u8),
}

impl Walk<'_> {
    fn collect(
        &self,
        cap: usize,
        token: &QueryCancellation,
        memory: &mut QueryMemory<FixtureWorkspace>,
    ) -> Result<IdSet> {
        self.index
            .candidates(
                &NoReads,
                &self.node,
                &self.index.ids,
                true,
                false,
                false,
                cap,
                token,
                memory,
            )
            .map_err(ReadFailure::into_query_error)
    }

    fn check(&self, label: &str) {
        let mut memory = QueryMemory::empty(FixtureWorkspace);
        let _ = take_boolean();
        let token = QueryCancellation::after_checks(self.polls);
        let found = self.collect(self.cap, &token, &mut memory).unwrap();
        assert_eq!(take_boolean(), self.mask, "{label}");
        assert_eq!(found, self.expected, "{label}");
        for id in &found {
            assert!(Arc::ptr_eq(id, self.expected.get(id).unwrap()), "{label}");
        }
        if let Some(root) = self.shared {
            assert!(found.ptr_eq(root), "{label}");
        }
        assert!(token.check().is_err(), "{label}");
        assert_eq!(memory.live_bytes(), 0);

        if self.cap > 0 {
            let (polls, mask) = self.short;
            let token = QueryCancellation::after_checks(polls);
            let error = self.collect(self.cap - 1, &token, &mut memory).unwrap_err();
            assert_eq!(error.code, ErrorCode::ResourceExhausted, "{label}");
            assert_eq!(error.message, "query candidate budget exceeded", "{label}");
            assert_eq!(take_boolean(), mask, "{label}");
            assert!(token.check().is_err(), "{label}");
            assert_eq!(memory.live_bytes(), 0);
        }

        // Cancellation on the last requested poll must stop the walk at the exact cap.
        let stop = QueryCancellation::after_checks(self.polls - 1);
        let error = self.collect(self.cap, &stop, &mut memory).unwrap_err();
        assert_eq!(error.message, "query work cancelled", "{label}");
        assert_eq!(memory.live_bytes(), 0);
    }

    fn run(&self, label: &str, timed: bool) {
        let token = QueryCancellation::default();
        for (scope, component, bit) in [
            ("swap_walk", CountBooleanSwap, SWAP),
            ("nonempty_walk", CountBooleanWalk, WALK),
            ("limit_walk", CountBooleanLimit, LIMIT),
            ("minus_walk", CountBooleanMinus, MINUS),
            ("half_walk", CountBooleanHalf, HALF),
            ("stop_walk", CountBooleanStop, STOP),
            ("walk", Counts, self.mask),
        ] {
            if self.mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || self.check(label));
            }
            if timed {
                let execute = |walk: &Self, rust| {
                    component.with_rust(rust, || {
                        walk.collect(walk.cap, &token, &mut QueryMemory::empty(FixtureWorkspace))
                            .unwrap()
                    })
                };
                compare(
                    &format!("boolean_{scope}_{label}"),
                    std::slice::from_ref(self),
                    16,
                    |walk| execute(walk, false),
                    |walk| execute(walk, true),
                );
            }
        }
    }
}

fn ids(range: Range<usize>) -> IdSet {
    range.map(|i| Arc::from(format!("d{i:04}"))).collect()
}

// Existence tests only consult the presence posting. Build each independently
// so equal values can belong to different roots and different Arc owners.
fn presence(present: IdSet) -> FieldIndex {
    FieldIndex {
        kind: ScalarType::String,
        share_strings: false,
        max_posting_len: 1,
        equal_pairs: 0,
        entries: Default::default(),
        present,
    }
}

fn exists(path: &str) -> Node<'_> {
    Node::Leaf {
        path,
        test: Test::Exists(true),
    }
}

fn unions(timed: bool) {
    for (label, left, right, size, walked, short) in [
        ("empty", 0..0, 0..0, 0, 0, (0, 0)),
        ("first", 0..0, 0..16, 16, 0, (3, UNION)),
        ("grow", 0..16, 8..40, 40, 16, (19, UNION)),
        ("equal", 0..24, 24..48, 48, 24, (27, UNION)),
        ("keep", 0..32, 24..40, 40, 16, (19, UNION)),
        ("overlap", 0..24, 8..32, 32, 24, (27, UNION)),
        ("shared", 0..16, 0..16, 16, 0, (2, 0)),
        ("distinct", 0..16, 0..16, 16, 16, (2, 0)),
    ] {
        let mut index = fixture(ScalarType::String, 48, 48, 48);
        let left = ids(left);
        let right = if label == "shared" {
            left.clone()
        } else {
            ids(right)
        };
        index.fields.insert("/left".into(), presence(left.clone()));
        index
            .fields
            .insert("/right".into(), presence(right.clone()));
        // OrdSet insertion replaces the owner's Arc for an existing ID.
        // A tie retains the left root and inserts the IDs from the right.
        let expected = ids(0..size)
            .iter()
            .map(|id| {
                let owner = match label {
                    "grow" => left.get(id).or_else(|| right.get(id)),
                    _ => right.get(id).or_else(|| left.get(id)),
                };
                Arc::clone(owner.unwrap())
            })
            .collect();
        Walk {
            index: &index,
            node: Node::Or(vec![exists("/left"), exists("/right")]),
            expected,
            shared: matches!(label, "first" | "shared").then_some(&right),
            cap: size,
            polls: 3 + walked,
            mask: UNION,
            short,
        }
        .run(label, timed);
    }
}

fn complements(timed: bool) {
    // At exactly half, remove excluded IDs from a clone. Above half,
    // the planner checks the entire universe to construct a smaller set.
    for (label, excluded, cap, walked, short) in [
        ("none", 0, 48, 0, MINUS | LIMIT),
        ("below", 23, 25, 23, MINUS | LIMIT),
        ("tie", 24, 24, 24, 0),
        ("above", 25, 25, 48, 0),
        ("full", 48, 48, 48, 0),
    ] {
        let mut index = fixture(ScalarType::String, 48, 48, 48);
        index
            .fields
            .insert("/set".into(), presence(ids(0..excluded)));
        Walk {
            index: &index,
            node: Node::Not(Box::new(exists("/set"))),
            expected: index.ids.iter().skip(excluded).cloned().collect(),
            shared: (excluded == 0).then_some(&index.ids),
            cap,
            polls: 2 + walked,
            mask: COMPLEMENT,
            short: (2, short),
        }
        .run(label, timed);
    }
}

fn conjunctions(timed: bool) {
    let kind = ScalarType::String;
    let index = fixture(kind, 48, 48, 48);
    let a = key(kind, 0);
    let b = key(kind, 1);
    let leaf = |value| Node::Leaf {
        path: "/bucket",
        test: Test::Eq(value),
    };
    // Both singleton tests sort before All. A mismatch must stop before
    // that third child, and Not(All) must stop after just the first child.
    for (label, children, cap, polls) in [
        ("hits", vec![Node::All, leaf(&a), leaf(&a)], 1, 4),
        (
            "early",
            vec![Node::All, Node::Not(Box::new(Node::All))],
            0,
            2,
        ),
        ("late", vec![Node::All, leaf(&a), leaf(&b)], 1, 3),
    ] {
        Walk {
            index: &index,
            node: Node::And(children),
            expected: index
                .ids
                .iter()
                .take(usize::from(label == "hits"))
                .cloned()
                .collect(),
            shared: None,
            cap,
            polls,
            mask: STOP,
            short: (2, 0),
        }
        .run(label, timed);
    }
}

#[test]
fn boolean_candidates_preserve_ownership_charges_and_poll_order() {
    unions(false);
    complements(false);
    conjunctions(false);
}

#[test]
fn boolean_shortcuts_skip_all_arithmetic() {
    let index = fixture(ScalarType::String, 48, 48, 48);
    for node in [Node::Or(vec![]), Node::Not(Box::new(Node::All))] {
        let walk = Walk {
            index: &index,
            node,
            expected: IdSet::new(),
            shared: None,
            cap: 0,
            polls: 1,
            mask: 0,
            short: (0, 0),
        };
        for rust in [false, true] {
            Counts.with_rust(rust, || walk.check("shortcut"));
        }
    }
}

#[test]
#[ignore = "paired release-mode prepared Boolean candidate selection"]
fn bench_makoto_boolean_walks() {
    unions(true);
    complements(true);
    conjunctions(true);
}
