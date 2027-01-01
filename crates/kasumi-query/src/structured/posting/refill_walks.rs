//! Measure a complete walk from the already selected first page. The
//! borrowed index, filter checks and workspace reservation precede timing.
use super::{
    take_refills,
    walks::{Capacity, fixture, key},
};
use crate::{
    QueryCancellation, QueryMemory,
    paired_bench::{CountPageFull, CountPageResume, Counts, compare},
    scalar::Scalar,
    structured::{GroupPostings, Node, POSTINGS_PER_PAGE, Posting, Test},
    workspace,
};
use kasumi_types::ScalarType;
use std::{hint::black_box, ops::Bound};

fn check(mut iter: GroupPostings<'_>, expected: &[(&Scalar, &Posting)]) {
    let _ = take_refills();
    let mut seen = 0;
    for (i, chunk) in expected.chunks(POSTINGS_PER_PAGE).enumerate() {
        for &(_, posting) in chunk {
            assert!(std::ptr::eq(iter.next().unwrap(), posting), "slot {seen}");
            seen += 1;
        }
        let GroupPostings::Page(page) = &iter else {
            panic!("expected a range page");
        };
        let more = seen < expected.len();
        assert_eq!(
            page.tail.map(|(_, after, last)| (after, last)),
            more.then(|| (expected[seen - 1].0, expected.last().unwrap().0)),
        );
        // The first page was filled during selection. Later pages compare
        // their final key only if they reached the last slot.
        let counts = if i == 0 {
            (0, 0, 0)
        } else {
            (
                chunk.len(),
                usize::from(chunk.len() == POSTINGS_PER_PAGE),
                usize::from(more),
            )
        };
        assert_eq!(take_refills(), counts, "page {}", i + 1);
    }
    // Poll past any empty slots on a partial page and try to refill again.
    for _ in 0..=POSTINGS_PER_PAGE {
        assert!(iter.next().is_none());
    }
    assert_eq!(take_refills(), (0, 0, 0));
}

fn run(timed: bool) {
    let kind = ScalarType::String;
    // Two owners per key. Exclude both neighbors so a repeated boundary
    // or a refill past the upper endpoint changes the observed postings.
    let index = fixture(kind, 2 * 386, 386, 8192);
    let field = &index.fields["/bucket"];
    let first = key(kind, 0);
    let cancel = QueryCancellation::default();
    let bytes = workspace::imbl_iterator_bytes().unwrap();
    for width in [128, 129, 255, 256, 257, 383, 384, 385] {
        let end = key(kind, width + 1);
        let filter = Node::Leaf {
            path: "/bucket",
            test: Test::Range {
                lower: Bound::Excluded(&first),
                upper: Bound::Excluded(&end),
            },
        };
        let expected: Vec<_> = field.entries.iter().skip(1).take(width).collect();
        assert_eq!(expected.len(), width);
        assert!(expected.iter().all(|(_, p)| p.len() == 2));
        let mut memory = QueryMemory::empty(Capacity(bytes));
        let page = index
            .group_postings(&filter, 2 * width, &cancel, &mut memory)
            .unwrap()
            .unwrap();
        let (rows, sparse) = index
            .sparse_run_postings(&filter, 2 * width, &cancel, &mut memory)
            .unwrap()
            .unwrap();
        assert_eq!(rows, 2 * width);
        assert_eq!(memory.live_bytes(), 0);
        assert_eq!(memory.peak_bytes(), bytes);
        for (scope, component, reached) in [
            ("full_walk", CountPageFull, width > POSTINGS_PER_PAGE),
            (
                "resume_walk",
                CountPageResume,
                width >= 2 * POSTINGS_PER_PAGE,
            ),
            ("walk", Counts, true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    check(page.clone(), &expected);
                    check(sparse.clone(), &expected);
                });
            }
            if timed {
                let drain = |page: &GroupPostings<'_>, rust| {
                    component.with_rust(rust, || {
                        page.clone().map(|p| black_box(p).len()).sum::<usize>()
                    })
                };
                compare(
                    &format!("refill_{scope}_{width}"),
                    std::slice::from_ref(&page),
                    16,
                    |p| drain(p, false),
                    |p| drain(p, true),
                );
            }
        }
    }
}

#[test]
fn refill_preserves_postings_and_resumes_only_after_full_nonfinal_pages() {
    run(false);
}

#[test]
#[ignore = "paired release-mode posting page iteration"]
fn bench_makoto_refill_walk() {
    run(true);
}
