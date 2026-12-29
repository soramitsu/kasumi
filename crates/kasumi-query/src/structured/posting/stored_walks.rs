//! Walk prepared, selected-generation postings without resident IDs or record reads.
use super::{stored::take_stored, walks::Capacity};
use crate::{
    CollectionRecords, DocumentSource, FieldPredicate, Header, QueryCancellation, QueryIndexes,
    QueryMemory, ReadFailure, ReadResult, Record, SourceIdentity,
    paired_bench::{CountStoredAdopt, CountStoredLimit, CountStoredStop, Counts, compare},
    structured::{FieldIndex, IdSet, Node, Structured, Test, reserve_posting_id},
};
use kasumi_types::{CollectionDefinition, ErrorCode, Result, ScalarType};
use std::{hint::black_box, io};

const STOP: u8 = 1;
const ADOPT: u8 = 2;
const LIMIT: u8 = 4;
const UNION: u8 = ADOPT | LIMIT;
const ALL: u8 = STOP | UNION;

const IDS: [&str; 16] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
];

struct Postings;

impl CollectionRecords for Postings {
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

impl DocumentSource for Postings {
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
        predicate: FieldPredicate<'_>,
        token: &QueryCancellation,
        mut lend: impl FnMut(&str) -> Result<()>,
    ) -> ReadResult<bool, Self::Failure> {
        assert!(matches!(predicate, FieldPredicate::Exists(true)));
        let ids = match field {
            0 => &IDS[..8],
            1 => &IDS[4..12],
            2 => &IDS[8..],
            3 => &IDS[..],
            4 => &IDS[..0],
            5 => return Ok(false),
            6 | 7 => &IDS[..1],
            8 => &["b", "a"][..],
            _ => unreachable!(),
        };
        for &id in ids {
            token.check()?;
            lend(id)?;
        }
        match field {
            6 => Err(ReadFailure::Source(io::Error::other("posting failed"))),
            7 => Ok(false), // A partial posting must never permit fallback.
            _ => Ok(true),
        }
    }
}

// All resident estimates tie at zero. Conjuncts run in source order even
// when the selected generation supplies a large posting for the first one.
fn layout() -> Structured {
    let fields = [
        "/a",
        "/b",
        "/c",
        "/d",
        "/empty",
        "/fallback",
        "/fault",
        "/partial",
        "/unordered",
    ]
    .into_iter()
    .map(|path| {
        (
            path.to_owned(),
            FieldIndex {
                kind: ScalarType::String,
                share_strings: false,
                max_posting_len: 1,
                equal_pairs: 0,
                entries: Default::default(),
                present: IdSet::new(),
            },
        )
    })
    .collect();
    Structured {
        fields,
        ids: IdSet::new(),
        joint: None,
        unique: Default::default(),
    }
}

fn leaf(path: &str) -> Node<'_> {
    Node::Leaf {
        path,
        test: Test::Exists(true),
    }
}

const BASE: u64 = 17;

fn run(timed: bool) {
    use Node::{And, Or};
    let index = layout();
    let token = QueryCancellation::default();
    let mut unit = QueryMemory::empty(Capacity(u64::MAX));
    reserve_posting_id(&mut unit, IDS[0]).unwrap();
    let bytes = unit.live_bytes();
    let a = || leaf("/a");
    let b = || leaf("/b");
    let c = || leaf("/c");
    let d = || leaf("/d");
    let e = || leaf("/empty");
    let f = || leaf("/fallback");

    // Peak includes the previous survivors or the posting being merged.
    // Count a poll per node, two per lent ID and one per ID walked in a union.
    #[rustfmt::skip]
    let cases = [
        // Label, prepared root, selected IDs, cap, peak IDs, polls, reached decisions.
        ("early", And(vec![e(), f()]), Some(0..0), 0, 0, 2, STOP),
        ("late", And(vec![a(), c(), f()]), Some(0..0), 8, 8, 35, STOP),
        ("hits", And(vec![a(), b(), d()]), Some(4..8), 8, 12, 68, STOP),
        ("restricted", And(vec![a(), d()]), Some(0..8), 8, 16, 51, STOP),
        ("and_fallback", And(vec![a(), f()]), None, 8, 8, 19, STOP),
        ("empty", Or(vec![e(), e()]), Some(0..0), 0, 0, 3, ADOPT),
        ("first", Or(vec![e(), e(), a()]), Some(0..8), 8, 8, 20, ADOPT),
        ("duplicate", Or(vec![a(), a(), e()]), Some(0..8), 8, 16, 44, ADOPT),
        ("subset", Or(vec![d(), b()]), Some(0..16), 16, 24, 59, ADOPT),
        ("disjoint", Or(vec![a(), c()]), Some(0..16), 16, 24, 43, UNION),
        ("overlap", Or(vec![a(), b()]), Some(0..12), 12, 20, 43, UNION),
        ("reverse", Or(vec![b(), a()]), Some(0..12), 12, 20, 43, UNION),
        ("or_fallback", Or(vec![a(), b(), f()]), None, 12, 20, 44, UNION),
        ("nested", And(vec![b(), Or(vec![a(), c()])]), Some(4..12), 8, 20, 57, ALL),
        ("mixed", Or(vec![And(vec![a(), b()]), And(vec![b(), c()])]), Some(4..12), 8, 16, 75, ALL),
    ];
    for (label, node, ids, cap, peak, polls, mask) in cases {
        let expected = ids.map(|range| IDS[range].iter().copied().collect::<IdSet>());
        let total = BASE + peak * bytes;
        for (scope, component, bit) in [
            ("stop_walk", CountStoredStop, STOP),
            ("adopt_walk", CountStoredAdopt, ADOPT),
            ("limit_walk", CountStoredLimit, LIMIT),
            ("walk", Counts, mask),
        ] {
            if mask & bit == 0 {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_stored();
                    let mut memory = QueryMemory::new(Capacity(total), BASE).unwrap();
                    let exact = QueryCancellation::after_checks(polls);
                    let found = index
                        .stored_posting(&Postings, &node, cap, &exact, &mut memory)
                        .unwrap();
                    assert_eq!(found, expected, "{label}");
                    assert_eq!(take_stored(), mask, "{label}");
                    assert!(exact.check().is_err(), "{label}");
                    assert_eq!(memory.peak_bytes(), total, "{label}");
                    let retained = found.as_ref().map_or(0, IdSet::len) as u64 * bytes;
                    assert_eq!(memory.live_bytes(), BASE + retained, "{label}");
                    drop(found);
                    memory.release(retained).unwrap();

                    let fail = |limit, allowance, cancel: &QueryCancellation, message| {
                        let mut scratch = QueryMemory::new(Capacity(allowance), BASE).unwrap();
                        let err = index
                            .stored_posting(&Postings, &node, limit, cancel, &mut scratch)
                            .unwrap_err();
                        let ReadFailure::Query(err) = err else {
                            panic!("{label}")
                        };
                        assert_eq!(err.code, ErrorCode::ResourceExhausted, "{label}");
                        assert_eq!(err.message, message, "{label}");
                        assert_eq!(scratch.live_bytes(), BASE, "{label}");
                    };
                    fail(
                        cap,
                        total,
                        &QueryCancellation::after_checks(polls - 1),
                        "query work cancelled",
                    );
                    if cap > 0 {
                        fail(cap - 1, total, &token, "query candidate budget exceeded");
                        fail(cap, total - 1, &token, "posting iterator refused");
                    }
                });
            }
            if timed {
                let execute = |node: &Node<'_>, rust| {
                    component.with_rust(rust, || {
                        let mut memory = QueryMemory::empty(Capacity(u64::MAX));
                        let ids = index
                            .stored_posting(&Postings, node, cap, &token, &mut memory)
                            .unwrap();
                        black_box(&ids).as_ref().map(IdSet::len)
                    })
                };
                compare(
                    &format!("stored_{scope}_{label}"),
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
fn stored_sets_keep_exact_charges_and_poll_order() {
    run(false);
}

#[test]
fn stored_union_releases_the_partial_set_on_source_or_corruption_errors() {
    let index = layout();
    let token = QueryCancellation::default();
    for path in ["/fault", "/partial", "/unordered"] {
        let node = Node::Or(vec![leaf("/a"), leaf("/b"), leaf(path)]);
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let mut memory = QueryMemory::new(Capacity(u64::MAX), BASE).unwrap();
                let _ = take_stored();
                let err = index
                    .stored_posting(&Postings, &node, 12, &token, &mut memory)
                    .unwrap_err();
                match err {
                    ReadFailure::Source(e) => {
                        assert_eq!(path, "/fault");
                        assert_eq!(e.to_string(), "posting failed");
                    }
                    ReadFailure::Query(e) => {
                        assert_eq!(e.code, ErrorCode::Corruption);
                        let expected = match path {
                            "/partial" => "partial field postings",
                            "/unordered" => "unordered field postings",
                            _ => unreachable!(),
                        };
                        assert_eq!(e.message, expected);
                    }
                }
                assert_eq!(take_stored(), UNION);
                assert_eq!(memory.live_bytes(), BASE);
            });
        }
    }
}

#[test]
#[ignore = "paired release-mode stored candidate walks"]
fn bench_makoto_stored_walks() {
    run(true);
}
