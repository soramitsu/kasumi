//! Inspect the same resident candidate stream under different ID encodings.
use super::super::{Lookup, classify, lookup};
use super::{FORCE, Filtered, Force, fixture_by_id, plan};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::{CountOffset, Counts},
    scalar::Scalar,
    source_test_utils::{FixtureQueries, query_memory},
    structured::Posting,
    workspace,
};
use kasumi_types::{Aggregation, Filter, Limits, QueryRequest};
use serde_json::json;
use std::sync::Arc;

const MATCHED: usize = 128;

#[derive(Clone, Copy)]
enum Shape {
    Zero,
    Suffix,
    Prefix,
    Mixed,
    Utf8,
    RejectHi,
    RejectGroup,
}

impl Shape {
    fn id(self, i: usize) -> String {
        match self {
            Self::Zero => format!("{i:08}"),
            Self::Suffix => format!("tenant/東京/{i:08}"),
            Self::Prefix => format!("tenantID{i:04}/orders"),
            Self::Mixed if i % 3 == 2 => format!("tenantID{i:08}/x"),
            Self::RejectGroup if i == 4095 => format!("tenantIE{i:08}"),
            Self::Mixed | Self::RejectGroup => format!("tenantID{i:08}"),
            Self::Utf8 => format!("tenantID{}{i:08}", if i < 64 { '汉' } else { '汊' }),
            Self::RejectHi => format!("tenant/{}{i:08}", if i < 64 { 'a' } else { 'b' }),
        }
    }
}

fn run(timed: bool) {
    use Shape::*;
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
    // Expected offsets after the candidate endpoints, then after all groups.
    for (label, shape, candidate, expected) in [
        ("zero", Zero, Some(0), Some(0)),
        ("suffix", Suffix, Some(14), Some(14)),
        ("prefix", Prefix, Some(9), Some(8)),
        ("mixed", Mixed, Some(8), Some(8)),
        ("utf8", Utf8, Some(10), Some(10)),
        ("reject_hi", RejectHi, None, None),
        ("reject_group", RejectGroup, Some(8), None),
    ] {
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
        let postings: Vec<_> = tree.fields["/region"]
            .entries
            .values()
            .enumerate()
            .map(|(i, posting)| (posting, i))
            .collect();
        assert_eq!(postings.len(), 4);
        assert!(postings.iter().all(|(posting, _)| posting.len() == 1024));
        let lo = ids.get_min().unwrap();
        let hi = ids.get_max().unwrap();
        let first = ids.iter().nth(1).unwrap();
        // The cursor accepts the first owner and stops at the next region.
        let Posting::Many(owners) = postings[0].0 else {
            panic!("expected a missing-region posting")
        };
        assert!(Arc::ptr_eq(owners.get_min().unwrap(), lo));
        assert!(!owners.contains(first));
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = execute(&query);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        assert_eq!(
            oracle.aggregates,
            [
                json!({"group":{}, "values":{"rows":32}}),
                json!({"group":{"region":null}, "values":{"rows":32}}),
                json!({"group":{"region":"g02"}, "values":{"rows":32}}),
                json!({"group":{"region":"g03"}, "values":{"rows":32}}),
            ]
        );
        for (component, rust) in [(Counts, false), (Counts, true), (CountOffset, true)] {
            component.with_rust(rust, || {
                assert_eq!(
                    lookup(first.len(), lo.len(), hi.len(), ids.len()),
                    Lookup::Inspect
                );
                let offset = |groups: &[_]| classify::shared_interval_offset(lo, hi, groups);
                assert_eq!(offset(&[]), candidate, "{label}");
                assert_eq!(offset(&postings), expected, "{label}");
                match shape {
                    Zero | Suffix => assert_eq!(first.len(), expected.unwrap() + 8),
                    Mixed => {
                        assert_eq!(first.len(), 16);
                        assert!(ids.iter().any(|id| id.len() != first.len()));
                    }
                    Prefix => assert!(first.len() > expected.unwrap() + 8),
                    Utf8 => assert!(!first.is_char_boundary(expected.unwrap())),
                    RejectGroup => assert_eq!(offset(&postings[..3]), Some(8)),
                    RejectHi => {}
                }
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
                    panic!("expected the classifier for {label}")
                };
                assert_eq!(&actual[..4], &[32; 4]);
                counts.release(&mut memory).unwrap();
                assert_eq!(memory.live_bytes(), 0);
                assert_eq!(
                    memory.peak_bytes(),
                    2 * workspace::imbl_iterator_bytes().unwrap()
                );
                assert_eq!(execute(&query).unwrap(), oracle, "{label}");
                let denied = Limits {
                    max_query_candidates: MATCHED - 1,
                    ..limits.clone()
                };
                assert_eq!(
                    indexes
                        .execute_fixture(&rows, &query, &denied)
                        .unwrap_err()
                        .message,
                    "query candidate budget exceeded",
                    "{label}"
                );
                let denied = Limits {
                    max_query_groups: 3,
                    ..limits.clone()
                };
                assert_eq!(
                    indexes
                        .execute_fixture(&rows, &query, &denied)
                        .unwrap_err()
                        .message,
                    "query group budget exceeded",
                    "{label}"
                );
                let error = indexes
                    .execute_with_cancellation_fixture(
                        &rows,
                        &query,
                        &limits,
                        &QueryCancellation::after_checks(32),
                    )
                    .unwrap_err();
                assert_eq!(error.message, "query work cancelled", "{label}");
            });
        }
        if timed {
            for (component, prefix) in [(Counts, "offset"), (CountOffset, "offset_only")] {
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
fn interval_offset_preserves_classified_query_results() {
    run(false);
}

#[test]
#[ignore = "paired release-mode interval inspection in complete queries"]
fn bench_makoto_offset_queries() {
    run(true);
}
