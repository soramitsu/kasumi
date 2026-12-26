//! Compare complete requests at the IN and ordered posting cost cutoffs.
use super::{
    Decision, FORCE, Filtered, Force, SelectedCounts, classify_in, decision, document_cost,
    hash_steps, makoto::query_bench::fixture_by_id, ordered_lower, ordered_upper, plan,
    rust_intersect, selected_counts,
};
use crate::{
    QueryCancellation, QueryIndexes,
    paired_bench::Counts,
    scalar::Scalar,
    source_test_utils::{FixtureQueries, pending_document_mut, query_memory},
    structured::Posting,
    workspace,
};
use kasumi_types::{Aggregation, CollectionState, Filter, Limits, QueryRequest};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn request(operands: &[&str]) -> QueryRequest {
    QueryRequest::new("orders")
        .filter(Filter::new().is_in("/segment", operands.iter().copied()))
        .group_by(["/region"])
        .aggregate("rows", Aggregation::count())
}

// The selected documents cycle through the groups in dictionary order.
fn verify(
    name: &str,
    rows: &BTreeMap<String, CollectionState>,
    indexes: &QueryIndexes,
    query: &QueryRequest,
    matched: usize,
    values: usize,
    timed: bool,
) {
    let limits = Limits {
        max_query_candidates: matched,
        ..Limits::default()
    };
    let execute = |q: &QueryRequest| indexes.execute_fixture(rows, q, &limits);
    let previous = FORCE.replace(Some(Force::Documents));
    let oracle = execute(query);
    FORCE.set(previous);
    let oracle = oracle.unwrap();
    let expected: Vec<_> = (0..values)
        .map(|g| {
            let group = match g {
                0 => json!({}),
                1 => json!({"region":null}),
                _ => json!({"region":format!("g{g:02}")}),
            };
            json!({"group":group,"values":{"rows":(matched-g).div_ceil(values)}})
        })
        .collect();
    assert_eq!(oracle.aggregates, expected, "{name}");
    let denied = Limits {
        max_query_candidates: matched - 1,
        ..Limits::default()
    };
    for rust in [false, true] {
        Counts.with_rust(rust, || {
            assert_eq!(execute(query).unwrap(), oracle, "{name}");
            let err = indexes.execute_fixture(rows, query, &denied).unwrap_err();
            assert_eq!(err.message, "query candidate budget exceeded", "{name}");
            let err = indexes
                .execute_with_cancellation_fixture(
                    rows,
                    query,
                    &limits,
                    &QueryCancellation::after_checks(8),
                )
                .unwrap_err();
            assert_eq!(err.message, "query work cancelled", "{name}");
        });
    }
    if timed {
        Counts.compare(
            &format!("cutoff_query_{name}"),
            std::slice::from_ref(query),
            4,
            |q| execute(q).unwrap(),
        );
    }
}

fn disjoint(timed: bool) {
    // Long IDs with differing prefixes cannot earn a probe discount. At
    // 141 matches the ordinary estimate equals the two-posting cutoff of
    // 4,941. At 409 short IDs the discounted estimate equals 6,140.
    // Splitting either input three ways charges one extra dictionary pass.
    for (name, values, matched, distinct, admitted) in [
        ("in_equal", 6, 141, 2, true),
        ("in_over", 6, 141, 3, false),
        ("in_discount", 5, 409, 2, true),
        ("in_reject", 5, 409, 3, false),
        ("in_single", 5, 409, 1, false),
        ("in_half", 5, 2048, 2, false),
        ("in_broad", 5, 2049, 2, false),
    ] {
        let id = |i| {
            if values == 6 {
                format!("{i:04}/tenant/long/orders")
            } else {
                format!("{i:08}")
            }
        };
        let mut rows = fixture_by_id(Some((values, matched)), id);
        let segments = ["selected", "right", "third"];
        let docs = &mut rows.get_mut("orders").unwrap().documents;
        for i in 0..matched {
            let doc = pending_document_mut(docs.get_mut(&id(i)).unwrap());
            doc.body["segment"] = json!(segments[i % distinct]);
        }
        let mut operands = segments[..distinct].to_vec();
        operands.extend(["selected", "absent"]);
        let query = request(&operands);
        let args: Vec<_> = operands.into_iter().map(Value::from).collect();
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_none());
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let classify = |cap| {
                    let mut mem = query_memory();
                    let result = classify_in(
                        tree,
                        "/segment",
                        &args,
                        &query,
                        cap,
                        &QueryCancellation::default(),
                        &mut mem,
                    );
                    assert_eq!(mem.live_bytes(), 0);
                    result
                };
                let counts = classify(matched).unwrap();
                assert_eq!(counts.is_some(), admitted, "{name}");
                if let Some(counts) = counts {
                    assert_eq!(counts.matched, matched);
                    for g in 0..values {
                        assert_eq!(counts.bins[g], (matched - g).div_ceil(values));
                    }
                }
                // Eligibility precedes the candidate cap. A single unique
                // posting or a majority must defer the cap to the fallback.
                let limited = classify(matched - 1);
                if distinct < 2 || matched > 2048 {
                    assert!(limited.unwrap().is_none());
                } else {
                    let Err(error) = limited else {
                        panic!("expected candidate budget rejection for {name}");
                    };
                    assert_eq!(error.message, "query candidate budget exceeded");
                }
            });
        }
        verify(name, &rows, &indexes, &query, matched, values, timed);
    }
}

fn joint(timed: bool) {
    // A joint table charges no extra dictionary pass. With 32 selected
    // rows the budget is 1,440. Seven groups cost 1,287 and eight cost
    // 1,448, so only the latter has to wait for the ordinary posting plan.
    let matched = 32;
    let query = request(&["selected"]);
    let filter = crate::structured::plan(&query.filter).unwrap();
    for (name, values, ready) in [("joint_ready", 7, true), ("joint_deferred", 8, false)] {
        let id = |i| format!("{i:08}");
        let mut rows = fixture_by_id(Some((values, matched)), id);
        let docs = &mut rows.get_mut("orders").unwrap().documents;
        // Keep the segment dictionary small enough for a joint table.
        for i in matched..docs.len() {
            let doc = pending_document_mut(docs.get_mut(&id(i)).unwrap());
            doc.body["segment"] = json!(format!("other-{:02}", i % 16));
        }
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_some());
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let mut mem = query_memory();
                let counts = selected_counts(
                    tree,
                    &filter,
                    &query,
                    matched,
                    &QueryCancellation::default(),
                    &mut mem,
                )
                .unwrap()
                .expect("joint counts");
                let (immediate, known) = match counts {
                    SelectedCounts::Ready(counts) => (true, counts),
                    SelectedCounts::AfterPostingPlan(counts) => (false, counts),
                };
                assert_eq!(immediate, ready, "{name}");
                assert_eq!(known.matched, matched);
                assert_eq!(mem.live_bytes(), 0);
            });
        }
        verify(name, &rows, &indexes, &query, matched, values, timed);
    }
}

fn ordered(timed: bool) {
    // A single IN operand bypasses direct classification and avoids the
    // equality filter's ordered-run fallback. In each trio the exact sum
    // lies one step below, at or one step above the competing plan's cost.
    let query = request(&["selected"]);
    for (name, matched, cutoff, exact, distribution) in [
        (
            "docs_below",
            64,
            2880,
            2879,
            &[(1, 2961), (1, 575), (14, 40)][..],
        ),
        (
            "docs_equal",
            64,
            2880,
            2880,
            &[(1, 2960), (1, 576), (14, 40)],
        ),
        (
            "docs_above",
            64,
            2880,
            2881,
            &[(1, 2959), (1, 576), (1, 41), (13, 40)],
        ),
        (
            "hash_below",
            514,
            18504,
            18503,
            &[(1, 2525), (5, 64), (33, 22), (25, 21)],
        ),
        (
            "hash_equal",
            514,
            18504,
            18504,
            &[(1, 2518), (6, 64), (54, 21), (3, 20)],
        ),
        (
            "hash_above",
            514,
            18504,
            18505,
            &[(1, 2511), (7, 64), (17, 21), (39, 20)],
        ),
    ] {
        let lengths: Vec<usize> = distribution
            .iter()
            .flat_map(|&(count, length)| std::iter::repeat_n(length, count))
            .collect();
        let values = lengths.len();
        let id = |i| format!("{i:08}");
        let mut rows = fixture_by_id(Some((values, matched)), id);
        // Keep the selected rows fixed. Fill the remaining slots in each
        // group from unmatched rows, preserving all 4,096 documents.
        let docs = &mut rows.get_mut("orders").unwrap().documents;
        let mut i = matched;
        for (g, &length) in lengths.iter().enumerate() {
            for _ in (matched - g).div_ceil(values)..length {
                let doc = pending_document_mut(docs.get_mut(&id(i)).unwrap());
                match g {
                    0 => {
                        doc.body.as_object_mut().unwrap().remove("region");
                    }
                    1 => doc.body["region"] = Value::Null,
                    _ => doc.body["region"] = json!(format!("g{g:02}")),
                }
                i += 1;
            }
        }
        let indexes = QueryIndexes::build_fixture(&rows).unwrap();
        let tree = &indexes.collections["orders"].structured;
        assert!(tree.joint.is_none());
        let universe = tree.ids.len();
        assert_eq!(i, universe);
        let field = &tree.fields["/region"];
        assert!(
            field
                .entries
                .values()
                .map(Posting::len)
                .eq(lengths.iter().copied())
        );
        let cost = lengths
            .iter()
            .fold(values, |sum, &len| sum + rust_intersect(len, matched).1);
        assert_eq!(cost, exact);
        let Posting::Many(ids) =
            &tree.fields["/segment"].entries[&Scalar::String("selected".into())]
        else {
            panic!("expected a resident posting")
        };
        assert_eq!(ids.len(), matched);
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let documents = document_cost(matched, universe);
                let hash = hash_steps(values, matched, universe);
                assert_eq!(documents.min(hash), cutoff);
                let lower = ordered_lower(values, matched, universe);
                let upper = ordered_upper(values, matched, universe);
                assert_eq!(decision(lower, upper, cutoff), Decision::Inspect);
                let mut mem = query_memory();
                let selected = plan(
                    tree,
                    &query,
                    ids,
                    true,
                    &QueryCancellation::default(),
                    &mut mem,
                )
                .unwrap();
                let route = selected.as_ref().map(|counts| &counts.filtered);
                if exact <= cutoff {
                    assert!(matches!(route, Some(Filtered::Ordered)), "{name}");
                } else if hash <= documents {
                    assert!(matches!(route, Some(Filtered::Hashed { .. })), "{name}");
                } else {
                    assert!(route.is_none(), "{name}");
                }
                assert!(mem.peak_bytes() >= workspace::imbl_iterator_bytes().unwrap());
                if let Some(selected) = selected {
                    selected.release(&mut mem).unwrap();
                }
                assert_eq!(mem.live_bytes(), 0);
            });
        }
        verify(name, &rows, &indexes, &query, matched, values, timed);
    }
}

#[test]
fn cutoff_queries_match_document_walk_and_respect_candidate_caps() {
    disjoint(false);
    joint(false);
    ordered(false);
}

#[test]
#[ignore = "paired release-mode grouped-count cost cutoffs"]
fn bench_makoto_cutoff_queries() {
    disjoint(true);
    joint(true);
    ordered(true);
}
