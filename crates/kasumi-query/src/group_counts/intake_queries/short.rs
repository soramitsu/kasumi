//! Check both ways the classifier reaches short-key comparisons.
use super::super::{Lookup, classify, lookup};
use super::{
    Aggregation, FORCE, Filter, Filtered, FixtureQueries, Force, Limits, QueryCancellation,
    QueryIndexes, QueryRequest, Scalar, fixture_by_id, plan, query_memory,
};
use crate::{
    paired_bench::{CountShort, Counts},
    structured::{IdSet, Posting},
    workspace,
};
use std::sync::Arc;

pub(in crate::group_counts) const MAX_IDS: usize = 128;

#[derive(Clone, Copy)]
pub(in crate::group_counts) enum Shape {
    Uniform(usize),
    Mixed,
    Ties,
    Inspect,
}

pub(in crate::group_counts) const CASES: [(&str, Shape); 6] = [
    ("eight", Shape::Uniform(8)),
    ("nine", Shape::Uniform(9)),
    ("sixteen", Shape::Uniform(16)),
    ("mixed", Shape::Mixed),
    ("ties", Shape::Ties),
    ("inspect", Shape::Inspect),
];

impl Shape {
    pub(in crate::group_counts) fn selected(self) -> usize {
        // Fewer than 64 candidates bypass the cursor and interval inspection.
        match self {
            Self::Inspect => MAX_IDS,
            _ => 48,
        }
    }

    pub(in crate::group_counts) fn id(self, i: usize) -> String {
        let width = match self {
            Self::Uniform(width) => width,
            // Both sides of the admission range occur between the endpoints.
            Self::Mixed => match i % 13 {
                2 => 7,
                4 => 17,
                5 => 9,
                _ => 12,
            },
            Self::Ties => return format!("tenant01{i:08}"),
            // The first word ties within a block but differs across blocks.
            Self::Inspect => return format!("{:02X}東京{:08}", i / 16, i % 16),
        };
        format!("{i:04}{}", &"abcdefghijklm"[..width - 4])
    }

    pub(in crate::group_counts) fn check_route(self, ids: &IdSet, consumed: usize) {
        let lo = ids.get_min().unwrap();
        let hi = ids.get_max().unwrap();
        let first = ids.iter().nth(consumed).unwrap();
        let route = lookup(first.len(), lo.len(), hi.len(), ids.len());
        if matches!(self, Self::Inspect) {
            assert_eq!(route, Lookup::Inspect);
            // The candidates alone prevent a prefix or suffix shortcut.
            assert_eq!(classify::shared_interval_offset(lo, hi, &[]), None);
        } else {
            assert_eq!(route, Lookup::Short);
        }
        match self {
            Self::Uniform(width) => assert!(ids.iter().all(|id| id.len() == width)),
            Self::Mixed => {
                assert_eq!((lo.len(), hi.len()), (12, 12));
                for width in [7, 9, 12, 17] {
                    assert!(ids.iter().any(|id| id.len() == width));
                }
            }
            Self::Ties | Self::Inspect => {
                let second = ids.iter().nth(consumed + 1).unwrap();
                assert_eq!(first.as_bytes()[..8], second.as_bytes()[..8]);
                assert_ne!(first, second);
            }
        }
    }
}

fn run(timed: bool) {
    let query = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "selected"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .sort_desc("/values/rows");
    for (label, shape) in CASES {
        let selected = shape.selected();
        let limits = Limits {
            max_query_candidates: selected,
            max_query_groups: 4,
            ..Limits::default()
        };
        let rows = fixture_by_id(Some((4, selected)), |i| shape.id(i));
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_none());
        assert_eq!(tree.ids.len(), 4096);
        let Posting::Many(ids) =
            &tree.fields["/segment"].entries[&Scalar::String("selected".into())]
        else {
            panic!("expected a resident candidate posting")
        };
        assert_eq!(ids.len(), selected);
        let consumed = usize::from(matches!(shape, Shape::Inspect));
        if consumed == 1 {
            // Only the first candidate belongs to the initial cursor's group.
            let Posting::Many(owners) = &tree.fields["/region"].entries[&Scalar::Missing] else {
                panic!("expected a missing-region posting")
            };
            assert!(Arc::ptr_eq(
                owners.get_min().unwrap(),
                ids.get_min().unwrap()
            ));
            assert!(!owners.contains(ids.iter().nth(1).unwrap()));
        }
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        for (component, rust) in [(Counts, false), (Counts, true), (CountShort, true)] {
            component.with_rust(rust, || {
                shape.check_route(ids, consumed);
                let mut memory = query_memory();
                let counts = plan(
                    tree,
                    &query,
                    ids,
                    true,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap()
                .expect("posting plan");
                let Filtered::ByValue(actual) = &counts.filtered else {
                    panic!("expected classification for {label}")
                };
                assert_eq!(&actual[..4], &[selected / 4; 4]);
                counts.release(&mut memory).unwrap();
                assert_eq!(memory.live_bytes(), 0);
                assert_eq!(
                    memory.peak_bytes(),
                    (1 + consumed as u64) * workspace::imbl_iterator_bytes().unwrap()
                );
                assert_eq!(execute(&query).unwrap(), oracle, "{label}");
                let err = indexes
                    .execute_with_cancellation_fixture(
                        &rows,
                        &query,
                        &limits,
                        &QueryCancellation::after_checks(32),
                    )
                    .unwrap_err();
                assert_eq!(err.message, "query work cancelled");
            });
        }
        if timed {
            for (component, prefix) in [(Counts, "short"), (CountShort, "short_only")] {
                component.compare(
                    &format!("{prefix}_query_{label}"),
                    std::slice::from_ref(&query),
                    4,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn short_preserves_classified_queries_with_and_without_a_cursor() {
    run(false);
}

#[test]
#[ignore = "paired release-mode short-key decisions in grouped queries"]
fn bench_makoto_short_queries() {
    run(true);
}
