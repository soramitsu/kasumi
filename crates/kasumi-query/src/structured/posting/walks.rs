//! Check which guards run before the lookup, then time the actual planner
//! with the index already built. Drain returned postings outside the timer.
use super::take_decisions;
use crate::{
    QueryCancellation, QueryMemory, QueryWorkspace,
    paired_bench::{CountPostingBounds, CountPostingRepeated, CountPostingScalar, Counts, compare},
    scalar::{exhausted, indexed_values},
    structured::{DocumentPostings, FieldIndex, GroupPostings, IdSet, Node, Structured, Test},
    workspace,
};
use kasumi_types::{ErrorCode, Result, ScalarType};
use serde_json::{Value, json};
use std::{hint::black_box, ops::Bound};

pub(super) struct Capacity(pub(super) u64);

impl QueryWorkspace for Capacity {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        if bytes > self.0 {
            return Err(exhausted("posting iterator refused"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Path {
    Equal,
    Range,
    Sparse,
    Contains(ScalarType),
}

pub(super) fn key(kind: ScalarType, i: usize) -> Value {
    if kind == ScalarType::NumberArray {
        json!(i)
    } else {
        json!(format!("{i:03}"))
    }
}

pub(super) fn fixture(kind: ScalarType, rows: usize, width: usize, universe: usize) -> Structured {
    let ids: IdSet = (0..universe).map(|i| format!("d{i:04}")).collect();
    let mut field = FieldIndex {
        kind,
        share_strings: false,
        max_posting_len: 1,
        equal_pairs: 0,
        entries: Default::default(),
        present: ids.clone(),
    };
    for (i, id) in ids.iter().enumerate() {
        // The selected keys sort before the filler. Only the two unique
        // fixtures give every unselected document its own key too.
        let element = key(
            kind,
            if i < rows {
                i % width
            } else if width == rows && rows > 1 {
                i
            } else {
                width
            },
        );
        let value = if kind == ScalarType::String {
            element
        } else {
            json!([element])
        };
        for k in indexed_values(Some(&value), kind).unwrap() {
            field.insert(k, &mut DocumentPostings::new(id, 1));
        }
    }
    Structured {
        fields: [("/bucket".into(), field)].into(),
        ids,
        joint: None,
        unique: Default::default(),
    }
}

fn run(timed: bool) {
    use Path::{Contains, Equal, Range, Sparse};
    let bytes = workspace::imbl_iterator_bytes().unwrap();
    let cancel = QueryCancellation::default();
    for (name, path, rows, width, universe) in [
        ("one", Equal, 1, 1, 64),
        ("two", Equal, 2, 1, 64),
        ("half", Equal, 32, 1, 64),
        ("odd", Equal, 32, 1, 65),
        ("over", Equal, 33, 1, 65),
        ("range", Range, 8, 4, 64),
        ("range_over", Range, 34, 17, 64),
        ("unique", Range, 4, 4, 64),
        ("thin", Range, 5, 3, 64),
        ("refill", Range, 258, 129, 516),
        ("string_array", Contains(ScalarType::StringArray), 2, 1, 64),
        ("number_array", Contains(ScalarType::NumberArray), 2, 1, 64),
        ("sparse_unique", Sparse, 4, 4, 64),
        ("sparse_repeated", Sparse, 4, 2, 64),
    ] {
        let kind = if let Contains(k) = path {
            k
        } else {
            ScalarType::String
        };
        let first = key(kind, 0);
        let end = key(kind, width);
        let filter = Node::Leaf {
            path: "/bucket",
            test: match path {
                Equal => Test::Eq(&first),
                Contains(_) => Test::Contains(&first),
                Range | Sparse => Test::Range {
                    lower: Bound::Unbounded,
                    upper: Bound::Excluded(&end),
                },
            },
        };
        let index = fixture(kind, rows, width, universe);
        let field = &index.fields["/bucket"];
        let expected: Vec<_> = field.entries.values().take(width).collect();
        assert_eq!(expected.iter().map(|p| p.len()).sum::<usize>(), rows);
        let sparse = matches!(path, Sparse);
        let bounded = rows >= 2 && 2 * rows <= universe;
        let repeated = !matches!(name, "unique" | "sparse_unique");
        assert_eq!(field.entries.len() != universe, repeated);
        let eligible = bounded && repeated && !matches!(path, Contains(_));
        let decision = if sparse {
            (Some(repeated), None)
        } else {
            (None, Some(eligible))
        };
        // Thin ranges pass the initial guards but fail the later density check.
        let admitted = eligible && 2 * width <= rows;
        let visits = if eligible && !matches!(path, Equal) {
            width
        } else {
            0
        };
        let walk =
            |node: &Node<'_>, token: &QueryCancellation, memory: &mut QueryMemory<Capacity>| {
                if sparse {
                    index.sparse_run_postings(node, rows, token, memory)
                } else {
                    index
                        .group_postings(node, rows, token, memory)
                        .map(|result| result.map(|page| (rows, page)))
                }
            };
        for (scope, component, reached) in [
            ("bounds_walk", CountPostingBounds, !sparse),
            ("repeated_walk", CountPostingRepeated, sparse || bounded),
            (
                "scalar_walk",
                CountPostingScalar,
                !sparse && bounded && repeated,
            ),
            ("walk", Counts, true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_decisions();
                    let mut memory = QueryMemory::empty(Capacity(bytes));
                    let token = QueryCancellation::after_checks(visits);
                    let result = walk(&filter, &token, &mut memory).unwrap();
                    assert_eq!(take_decisions(), decision, "{name}");
                    assert_eq!(result.is_some(), admitted, "{name}");
                    assert!(token.check().is_err(), "{name}");
                    assert_eq!(memory.live_bytes(), 0);
                    assert_eq!(memory.peak_bytes(), if visits > 0 { bytes } else { 0 });
                    if let Some((n, mut page)) = result {
                        assert_eq!(n, rows);
                        assert_eq!(
                            matches!(page, GroupPostings::Single(_)),
                            matches!(path, Equal)
                        );
                        for posting in &expected {
                            assert!(std::ptr::eq(page.next().unwrap(), *posting), "{name}");
                        }
                        assert!(page.next().is_none());
                    }
                    if visits > 0 {
                        let stop = QueryCancellation::after_checks(visits - 1);
                        let err = walk(&filter, &stop, &mut memory).err().unwrap();
                        assert_eq!(err.message, "query work cancelled", "{name}");
                        assert_eq!(memory.live_bytes(), 0);
                    }
                    let mut denied = QueryMemory::empty(Capacity(bytes - 1));
                    let result = walk(&filter, &cancel, &mut denied);
                    if visits > 0 && !sparse {
                        let err = result.err().unwrap();
                        assert_eq!(err.code, ErrorCode::ResourceExhausted);
                        assert_eq!(err.message, "posting iterator refused");
                    } else {
                        assert_eq!(result.unwrap().is_some(), matches!(path, Equal) && admitted);
                    }
                    assert_eq!(denied.peak_bytes(), 0);
                });
            }
            if timed {
                let measure = |node: &Node<'_>, rust| {
                    component.with_rust(rust, || {
                        let mut memory = QueryMemory::empty(Capacity(bytes));
                        black_box(walk(node, &cancel, &mut memory).unwrap()).map(|(n, _)| n)
                    })
                };
                compare(
                    &format!("posting_{scope}_{name}"),
                    std::slice::from_ref(&filter),
                    if width > 128 { 16 } else { 256 },
                    |node| measure(node, false),
                    |node| measure(node, true),
                );
            }
        }
    }
}

#[test]
fn posting_guards_precede_admission_and_preserve_borrowed_postings() {
    run(false);
}

#[test]
#[ignore = "paired release-mode posting eligibility walks"]
fn bench_makoto_posting_walk() {
    run(true);
}
