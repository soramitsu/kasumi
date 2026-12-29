//! Measure the scalar range walk through admission of the borrowed page.
//! Build the index and check the returned postings outside the timed region.
use crate::{
    QueryCancellation, QueryMemory, QueryWorkspace,
    paired_bench::{
        CountSparseBelow, CountSparseCutoff, CountSparseMultiple, CountSparseSingle, Counts,
        compare,
    },
    scalar::{Scalar, exhausted},
    structured::{DocumentPostings, FieldIndex, GroupPostings, IdSet, Node, Structured, Test},
    workspace,
};
use kasumi_types::{ErrorCode, Result, ScalarType};
use std::{hint::black_box, ops::Bound};

struct Capacity(u64);

impl QueryWorkspace for Capacity {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        if bytes > self.0 {
            return Err(exhausted("sparse iterator refused"));
        }
        Ok(())
    }
}

fn fixture(rows: usize, values: usize, universe: usize) -> Structured {
    let ids: IdSet = (0..universe).map(|i| format!("d{i:04}")).collect();
    let mut field = FieldIndex {
        kind: ScalarType::String,
        share_strings: false,
        max_posting_len: 1,
        equal_pairs: 0,
        entries: Default::default(),
        present: ids.iter().take(rows).cloned().collect(),
    };
    for (i, id) in ids.iter().enumerate() {
        let key = if i < rows {
            Scalar::String(format!("{:03}", i % values).into())
        } else {
            Scalar::Missing
        };
        field.insert(key, &mut DocumentPostings::new(id, 1));
    }
    Structured {
        fields: [("/bucket".into(), field)].into(),
        ids,
        joint: None,
        unique: Default::default(),
    }
}

fn run(timed: bool) {
    let filter = Node::Leaf {
        path: "/bucket",
        test: Test::Range {
            lower: Bound::Unbounded,
            upper: Bound::Unbounded,
        },
    };
    let bytes = workspace::imbl_iterator_bytes().unwrap();
    let cancel = QueryCancellation::default();
    for (name, rows, values, universe) in [
        ("one", 1, 1, 64),
        ("pair", 2, 1, 64),
        ("single_edge", 8, 1, 64),
        ("single_round", 8, 1, 65),
        ("thin", 5, 3, 64),
        ("even", 6, 3, 64),
        ("odd", 7, 3, 64),
        ("edge", 8, 4, 64),
        ("round", 8, 4, 65),
        ("early", 10, 5, 64),
        ("refill", 258, 129, 2065),
        ("late", 258, 129, 2064),
    ] {
        let index = fixture(rows, values, universe);
        let range = index.count_range(&filter, &[]).unwrap().unwrap();
        let postings: Vec<_> = range.entries().map(|(_, p)| p).collect();
        assert_eq!(postings.len(), values);
        // In these small fixtures the direct products are always exact.
        // A dense prefix stops the walk before the per-value test.
        let mut seen = 0;
        let mut visits = 0;
        let sparse = postings.iter().all(|p| {
            visits += 1;
            seen += p.len();
            8 * seen < universe
        });
        let admitted = sparse && 2 * values <= rows;
        for (scope, component, reached) in [
            ("cutoff_walk", CountSparseCutoff, true),
            ("single_walk", CountSparseSingle, values == 1),
            ("below_walk", CountSparseBelow, values > 1),
            ("multiple_walk", CountSparseMultiple, values > 1 && sparse),
            ("walk", Counts, true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let mut memory = QueryMemory::empty(Capacity(bytes));
                    let token = QueryCancellation::after_checks(visits);
                    let page = index
                        .sparse_run_postings(&filter, seen, &token, &mut memory)
                        .unwrap();
                    assert_eq!(page.is_some(), admitted, "{name}");
                    assert!(token.check().is_err(), "{name}");
                    assert_eq!(memory.live_bytes(), 0);
                    assert_eq!(memory.peak_bytes(), bytes);
                    if let Some((n, mut page)) = page {
                        assert_eq!(n, rows);
                        assert_eq!(matches!(page, GroupPostings::Single(_)), values == 1);
                        for posting in &postings {
                            assert!(std::ptr::eq(page.next().unwrap(), *posting), "{name}");
                        }
                        assert!(page.next().is_none());
                    }

                    // On the last visited posting cancellation precedes the
                    // candidate cap, and the cap precedes either fallback.
                    for (checks, msg) in [
                        (visits - 1, "query work cancelled"),
                        (visits, "query candidate budget exceeded"),
                    ] {
                        let token = QueryCancellation::after_checks(checks);
                        let err = index
                            .sparse_run_postings(&filter, seen - 1, &token, &mut memory)
                            .map(|page| page.is_some())
                            .unwrap_err();
                        assert_eq!(err.code, ErrorCode::ResourceExhausted);
                        assert_eq!(err.message, msg, "{name}");
                        assert_eq!(memory.live_bytes(), 0);
                    }

                    let mut denied = QueryMemory::empty(Capacity(bytes - 1));
                    assert!(
                        index
                            .sparse_run_postings(&filter, 0, &cancel, &mut denied)
                            .unwrap()
                            .is_none()
                    );
                    let stopped = QueryCancellation::after_checks(0);
                    let err = index
                        .sparse_run_postings(&filter, 0, &stopped, &mut denied)
                        .map(|page| page.is_some())
                        .unwrap_err();
                    assert_eq!(err.message, "query work cancelled");
                    assert_eq!(denied.peak_bytes(), 0);
                });
            }
            if timed {
                let measure = |tree: &Structured, rust| {
                    component.with_rust(rust, || {
                        let mut memory = QueryMemory::empty(Capacity(bytes));
                        let page = tree
                            .sparse_run_postings(&filter, rows, &cancel, &mut memory)
                            .unwrap();
                        black_box(page).map(|(n, _)| n)
                    })
                };
                compare(
                    &format!("sparse_{scope}_{name}"),
                    std::slice::from_ref(&index),
                    if values > 128 { 16 } else { 256 },
                    |tree| measure(tree, false),
                    |tree| measure(tree, true),
                );
            }
        }
    }
}

#[test]
fn sparse_walk_preserves_postings_limits_and_check_order() {
    run(false);
}

#[test]
#[ignore = "paired release-mode sparse posting range walks"]
fn bench_makoto_sparse_walk() {
    run(true);
}
