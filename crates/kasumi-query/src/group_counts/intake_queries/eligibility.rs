//! Use the same ID shapes in isolated tree walks and complete queries.
use super::super::{Lookup, classify, lookup};
use super::{FORCE, Filtered, Force, fixture_by_id, plan};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::{CountEligibility, Counts},
    scalar::Scalar,
    source_test_utils::{FixtureQueries, query_memory},
    structured::Posting,
    workspace,
};
use kasumi_types::{Aggregation, Filter, Limits, QueryRequest};
use std::sync::Arc;

pub(in crate::group_counts) const MATCHED: usize = 128;

#[derive(Clone, Copy)]
pub(in crate::group_counts) enum Shape {
    Suffix,
    Mixed,
    Prefix,
    Short,
    Ties,
    Switch,
}

pub(in crate::group_counts) const CASES: [(&str, Shape); 6] = [
    ("suffix", Shape::Suffix),
    ("mixed", Shape::Mixed),
    ("prefix", Shape::Prefix),
    ("short", Shape::Short),
    ("ties", Shape::Ties),
    ("switch", Shape::Switch),
];

impl Shape {
    pub(in crate::group_counts) fn id(self, i: usize) -> String {
        match self {
            // The NUL is part of the comparison word. Adjacent lengths
            // require string comparisons on both sides of the tree search.
            Self::Mixed if i % 5 == 2 => format!("tenant01{i:04}\0ab"),
            Self::Mixed if i % 5 == 3 => format!("tenant01{i:04}\0abcd"),
            Self::Switch if i == 0 => format!("tenant01{i:04}\0abc"),
            Self::Suffix | Self::Mixed => format!("tenant01{i:04}\0abc"),
            Self::Short if i % 11 == 4 => format!("tenant01{i:04}abc"),
            Self::Ties => format!("tenant01{:02}prefix{i:04}", i / 64),
            Self::Prefix | Self::Short | Self::Switch => format!("tenant01{i:04}abcdefgh"),
        }
    }

    pub(in crate::group_counts) fn suffix(self, after_cursor: bool) -> bool {
        match self {
            Self::Suffix | Self::Mixed => true,
            Self::Switch => !after_cursor,
            _ => false,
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
        // Public document IDs reject control characters. Preserve the
        // byte widths here and exercise embedded zeros in the raw tree.
        let rows = fixture_by_id(Some((4, MATCHED)), |i| shape.id(i).replace('\0', "~"));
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
        let postings: Vec<_> = tree.fields["/region"]
            .entries
            .values()
            .enumerate()
            .map(|(i, posting)| (posting, i))
            .collect();
        let lo = ids.get_min().unwrap();
        let hi = ids.get_max().unwrap();
        let first = ids.iter().nth(1).unwrap();
        // One owner is consumed by the cursor. In the switch case the
        // remaining IDs need a prefix word even though lo has exact width.
        let Posting::Many(owners) = postings[0].0 else {
            panic!("expected a missing-region posting")
        };
        assert!(Arc::ptr_eq(owners.get_min().unwrap(), lo));
        assert!(!owners.contains(first));
        assert_eq!(lo.len() == 16, shape.suffix(false));
        assert_eq!(first.len() == 16, shape.suffix(true));
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        for (component, rust) in [(Counts, false), (Counts, true), (CountEligibility, true)] {
            component.with_rust(rust, || {
                assert_eq!(
                    lookup(first.len(), lo.len(), hi.len(), ids.len()),
                    Lookup::Inspect
                );
                assert_eq!(classify::shared_interval_offset(lo, hi, &postings), Some(8));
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
            for (component, prefix) in [
                (Counts, "eligibility"),
                (CountEligibility, "eligibility_only"),
            ] {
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
fn eligibility_preserves_classified_queries_after_the_cursor() {
    run(false);
}

#[test]
#[ignore = "paired release-mode word eligibility in grouped queries"]
fn bench_makoto_eligibility_queries() {
    run(true);
}
