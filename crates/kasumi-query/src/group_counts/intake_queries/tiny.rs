//! Hold grouping and cursor consumption constant across tiny ID widths.
use super::super::{Lookup, lookup};
use super::{
    Aggregation, FORCE, Filter, Filtered, FixtureQueries, Force, Limits, QueryCancellation,
    QueryIndexes, QueryRequest, Scalar, fixture_by_id, plan, query_memory,
};
use crate::{
    paired_bench::{CountTiny, Counts},
    structured::Posting,
    workspace,
};
use std::sync::Arc;

pub(in crate::group_counts) const MATCHED: usize = 128;

#[derive(Clone, Copy)]
pub(in crate::group_counts) enum Shape {
    Uniform(usize),
    Mixed,
}

pub(in crate::group_counts) const CASES: [(&str, Shape); 6] = [
    ("three", Shape::Uniform(3)),
    ("fixed4", Shape::Uniform(4)),
    ("fixed5", Shape::Uniform(5)),
    ("fixed6", Shape::Uniform(6)),
    ("fixed7", Shape::Uniform(7)),
    ("mixed", Shape::Mixed),
];

impl Shape {
    pub(in crate::group_counts) fn id(self, i: usize) -> String {
        // Keep the endpoints and first post-cursor key at seven bytes
        // while exercising other tiny widths and the ordinary string path.
        let width = match self {
            Self::Uniform(width) => width,
            Self::Mixed if i % 11 == 3 => 6,
            Self::Mixed if i % 11 == 4 => 8,
            Self::Mixed => 7,
        };
        format!("{i:03X}{}", &"abcde"[..width - 3])
    }

    pub(in crate::group_counts) fn route(self) -> Lookup {
        match self {
            Self::Uniform(3) => Lookup::Tiny,
            _ => Lookup::FixedTiny,
        }
    }
}

fn run(timed: bool) {
    let query = QueryRequest::new("orders")
        .filter(Filter::new().eq("/segment", "selected"))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
        .sort_desc("/values/rows");
    let limits = Limits {
        max_query_candidates: MATCHED,
        max_query_groups: 4,
        ..Limits::default()
    };
    for (label, shape) in CASES {
        let rows = fixture_by_id(Some((4, MATCHED)), |i| shape.id(i));
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_none());
        assert_eq!(tree.ids.len(), 4096);
        let Posting::Many(ids) =
            &tree.fields["/segment"].entries[&Scalar::String("selected".into())]
        else {
            panic!("expected a resident candidate posting")
        };
        assert_eq!(ids.len(), MATCHED);
        let lo = ids.get_min().unwrap();
        let hi = ids.get_max().unwrap();
        let first = ids.iter().nth(1).unwrap();
        // Exactly one shared owner precedes the lookup tail.
        let Posting::Many(owners) = &tree.fields["/region"].entries[&Scalar::Missing] else {
            panic!("expected a missing-region posting")
        };
        assert!(Arc::ptr_eq(owners.get_min().unwrap(), lo));
        assert!(!owners.contains(first));
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        for (component, rust) in [(Counts, false), (Counts, true), (CountTiny, true)] {
            component.with_rust(rust, || {
                assert_eq!(
                    lookup(first.len(), lo.len(), hi.len(), ids.len()),
                    shape.route()
                );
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
                assert_eq!(&actual[..4], &[32; 4]);
                counts.release(&mut memory).unwrap();
                assert_eq!(memory.live_bytes(), 0);
                assert_eq!(
                    memory.peak_bytes(),
                    2 * workspace::imbl_iterator_bytes().unwrap()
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
            for (component, prefix) in [(Counts, "tiny"), (CountTiny, "tiny_only")] {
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
fn tiny_preserves_classified_queries_after_the_cursor() {
    run(false);
}

#[test]
#[ignore = "paired release-mode tiny ID decisions in grouped queries"]
fn bench_makoto_tiny_queries() {
    run(true);
}
