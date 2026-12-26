//! Complete requests at the joint-count and selective posting decisions.
use super::{
    FORCE, Filtered, Force, SelectedCounts, makoto::query_bench::fixture_by_id, plan, ranks_counts,
    selected_counts,
};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::{CountRequest, Counts},
    scalar::Scalar,
    source_test_utils::{FixtureQueries, pending_document_mut, query_memory},
    structured::Posting,
};
use kasumi_types::{Aggregation, Filter, Limits, QueryRequest};
use serde_json::json;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Path {
    Ready,
    DeferredClassify,
    DeferredDocuments,
    Packed,
    Ordered,
}

fn run(timed: bool) {
    use Path::*;
    // A single IN operand bypasses direct IN classification and ordered runs.
    // At 32 matches the seven-value classifier fits the budget, but the
    // eighth value needs the ordinary planner's short-ID discount. At 256
    // matches the ordered upper bound alone admits joint counts.
    let base = QueryRequest::new("orders")
        .filter(Filter::new().is_in("/segment", ["selected"]))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count());
    let group = base.clone().sort_desc("/group/region");
    let count = base.clone().sort_desc("/values/rows").limit(3);
    let page = group.clone().limit(3);
    for (label, values, matched, query, ranked, path) in [
        ("joint_ready", 7, 32, &base, true, Ready),
        ("joint_count", 7, 32, &count, true, Ready),
        ("joint_group", 7, 32, &page, false, DeferredDocuments),
        ("joint_deferred", 8, 32, &base, true, DeferredClassify),
        ("joint_ordered", 8, 256, &page, false, Ready),
        ("selective_unlimited", 16, 1536, &group, true, Packed),
        ("selective_count", 16, 1536, &count, true, Packed),
        ("selective_group", 16, 1536, &page, false, Ordered),
    ] {
        let id = |i| format!("{i:08}");
        let mut rows = fixture_by_id(Some((values, matched)), id);
        let joint = matches!(path, Ready | DeferredClassify | DeferredDocuments);
        if joint {
            // Only small segment dictionaries admit a joint table.
            let docs = &mut rows.get_mut("orders").unwrap().documents;
            for i in matched..docs.len() {
                let doc = pending_document_mut(docs.get_mut(&id(i)).unwrap());
                doc.body["segment"] = json!(format!("other-{:02}", i % 16));
            }
        }
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        assert_eq!(tree.joint.is_some(), joint, "{label}");
        let Posting::Many(ids) =
            &tree.fields["/segment"].entries[&Scalar::String("selected".into())]
        else {
            panic!("expected a multi-ID posting");
        };
        assert_eq!(ids.len(), matched);
        assert_eq!(tree.fields["/region"].entries.len(), values);
        let filter = crate::structured::plan(&query.filter).unwrap();
        let limits = Limits {
            max_query_candidates: matched,
            max_query_groups: values,
            ..Limits::default()
        };
        let execute = |q: &QueryRequest| indexes.execute_fixture(&rows, q, &limits);

        // FORCE only controls the ordinary posting planner. Remove the earlier
        // joint shortcut on a separate copy for a true document comparison.
        let mut reference = indexes.for_query_collection("orders").unwrap();
        Arc::make_mut(reference.collections.get_mut("orders").unwrap())
            .structured
            .joint = None;
        let previous = FORCE.replace(Some(Force::Documents));
        let oracle = reference.execute_fixture(&rows, query, &limits);
        FORCE.set(previous);
        let oracle = oracle.unwrap();
        // Selected IDs cycle through dictionary keys, extras on the first keys.
        // Descending count therefore has the same order as the default here.
        let mut keys: Vec<_> = (0..values).collect();
        if query == &group || query == &page {
            keys.reverse();
        }
        let expected: Vec<_> = keys
            .into_iter()
            .take(query.limit.unwrap_or(values))
            .map(|g| {
                let key = match g {
                    0 => json!({}),
                    1 => json!({"region":null}),
                    _ => json!({"region":format!("g{g:02}")}),
                };
                json!({"group":key,"values":{"rows":(matched-g).div_ceil(values)}})
            })
            .collect();
        assert_eq!(oracle.aggregates, expected, "{label}");

        for (component, rust) in [(Counts, false), (Counts, true), (CountRequest, true)] {
            component.with_rust(rust, || {
                let cancel = QueryCancellation::default();
                let mut memory = query_memory();
                assert_eq!(ranks_counts(query), ranked, "{label}");
                let selected =
                    selected_counts(tree, &filter, query, matched, &cancel, &mut memory).unwrap();
                assert_eq!(selected.is_some(), joint, "{label}");
                if let Some(
                    SelectedCounts::Ready(known) | SelectedCounts::AfterPostingPlan(known),
                ) = &selected
                {
                    assert_eq!(known.matched, matched);
                    for g in 0..values {
                        assert_eq!(known.bins[g], (matched - g).div_ceil(values), "{label}");
                    }
                }
                let actual = if matches!(selected, Some(SelectedCounts::Ready(_))) {
                    Ready
                } else {
                    let posting = plan(tree, query, ids, true, &cancel, &mut memory).unwrap();
                    let actual = match posting.as_ref().map(|plan| &plan.filtered) {
                        Some(Filtered::ByValue(_)) => DeferredClassify,
                        None => DeferredDocuments,
                        Some(Filtered::Packed(_)) => Packed,
                        Some(Filtered::Ordered) => Ordered,
                        _ => panic!("unexpected posting plan for {label}"),
                    };
                    if let Some(posting) = posting {
                        assert!(!posting.whole);
                        posting.release(&mut memory).unwrap();
                    }
                    actual
                };
                assert_eq!(actual, path, "{label}");
                assert_eq!(memory.live_bytes(), 0);
                assert_eq!(execute(query).unwrap(), oracle, "{label}");
                let denied = Limits {
                    max_query_candidates: matched - 1,
                    ..limits.clone()
                };
                let err = indexes.execute_fixture(&rows, query, &denied).unwrap_err();
                assert_eq!(err.message, "query candidate budget exceeded", "{label}");
                // A group-only page can evict keys as it reads, so only
                // denying space for the page itself must fail.
                let denied = Limits {
                    max_query_groups: if ranked { values } else { query.limit.unwrap() } - 1,
                    ..limits.clone()
                };
                let err = indexes.execute_fixture(&rows, query, &denied).unwrap_err();
                assert_eq!(err.message, "query group budget exceeded", "{label}");
                let err = indexes
                    .execute_with_cancellation_fixture(
                        &rows,
                        query,
                        &limits,
                        &QueryCancellation::after_checks(8),
                    )
                    .unwrap_err();
                assert_eq!(err.message, "query work cancelled", "{label}");
            });
        }
        if timed {
            for (component, prefix) in [(Counts, "request"), (CountRequest, "request_only")] {
                component.compare(
                    &format!("{prefix}_query_{label}"),
                    std::slice::from_ref(query),
                    4,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn request_eligibility_preserves_joint_and_selective_queries() {
    run(false);
}

#[test]
#[ignore = "paired release-mode count request decisions in complete queries"]
fn bench_makoto_request_queries() {
    run(true);
}
