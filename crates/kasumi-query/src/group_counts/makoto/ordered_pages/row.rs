//! Ungrouped COUNT over an indexed range can sum posting lengths or
//! subtract the excluded end of a one-sided range from the scalar total.
use super::{
    Aggregation, BTreeMap, CollectionState, Document, ErrorCode, Filter, Fixture, FixtureQueries,
    Limits, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json, pending, query_memory,
    schedule::Trace,
};
use crate::{
    paired_bench::{
        CountRowBatch, CountRowEdge, CountRowLimit, CountRowNet, CountRowOutside, CountRowPresent,
        CountRowRoute, CountRowSum, Counts,
    },
    structured::posting::{Row, take_row},
};
use std::sync::Arc;

fn fixture() -> Fixture {
    let definition = serde_json::from_value::<kasumi_types::CollectionDefinition>(json!({
        "name":"orders", "schema":{"type":"object"}, "retention_class":"operational",
        "write_mode":"mutable", "strict_read_audit":false,
        "indexes":[
            {"name":"bucket","fields":[{"path":"/bucket","kind":"number"}]},
            {"name":"tag","fields":[{"path":"/tag","kind":"string"}]}
        ]
    }))
    .unwrap();
    // Three IDs per numeric key, then three nulls and five missing values.
    let documents = (0..200)
        .map(|i| {
            let id = format!("{i:03}");
            let mut body = match i {
                0..192 => json!({"bucket": i / 3}),
                192..195 => json!({"bucket": null}),
                _ => json!({}),
            };
            if i % 8 == 0 {
                body["tag"] = json!("eighth");
            }
            (
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body,
                }),
            )
        })
        .collect();
    let rows = BTreeMap::from([(
        "orders".into(),
        CollectionState {
            definition: definition.into(),
            documents,
            data_epoch: 1,
            archived_documents: Default::default(),
            archived_document_bytes: 0,
        },
    )]);
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    Fixture { rows, indexes }
}

fn queries(timed: bool) {
    use Row::{Scan, Tail};

    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    // Build a scan oracle without index postings or learned bounds.
    let mut rows = data.rows.clone();
    Arc::make_mut(&mut rows.get_mut("orders").unwrap().definition)
        .indexes
        .clear();
    let build = || QueryIndexes::build_fixture(&rows).unwrap();
    #[cfg(feature = "learned-scan")]
    let scan = QueryIndexes::without_learning_for_test(build);
    #[cfg(not(feature = "learned-scan"))]
    let scan = build();
    let range = |start: usize, end: usize| Filter::new().gte("/bucket", start).lt("/bucket", end);
    for (label, filter, count, stage) in [
        ("b31", range(1, 32), 93, Some(Scan)),
        ("b32", range(1, 33), 96, Some(Scan)),
        ("b33", range(1, 34), 99, Some(Scan)),
        // Missing and null each use a forward probe. Five excluded
        // values leave room for the first included key on probe eight.
        (
            "whole",
            Filter::new().gte("/bucket", 0),
            192,
            Some(Tail(1, Some(0))),
        ),
        (
            "forward",
            Filter::new().gte("/bucket", 5),
            177,
            Some(Tail(1, Some(15))),
        ),
        (
            "forward_resume",
            Filter::new().gt("/bucket", 5),
            174,
            Some(Tail(1, None)),
        ),
        // The reverse probe reaches seven numeric keys before the
        // boundary. With eight excluded keys the scan must resume.
        (
            "reverse",
            Filter::new().lt("/bucket", 57),
            171,
            Some(Tail(2, Some(21))),
        ),
        (
            "reverse_resume",
            Filter::new().lte("/bucket", 55),
            168,
            Some(Tail(2, None)),
        ),
        // Untimed controls distinguish empty bounds, no matching keys
        // and a second predicate that rules out direct row counting.
        ("empty", range(4, 4), 0, None),
        ("absent", Filter::new().gte("/bucket", 64), 0, Some(Scan)),
        ("subset", range(0, 32).eq("/tag", "eighth"), 12, None),
    ] {
        let request = QueryRequest::new("orders")
            .filter(filter)
            .aggregate("rows", Aggregation::count());
        let expected = scan
            .execute_fixture(&rows, &request.clone().allow_scan(), &Limits::default())
            .unwrap();
        assert_eq!(
            expected.aggregates,
            [json!({"group": {}, "values": {"rows": count}})],
            "{label}"
        );
        let mut limits = Limits::default();
        if stage.is_some() {
            limits.max_query_candidates = count;
        }
        let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
        let direct = count > 0 && stage.is_some();
        let edge = matches!(stage, Some(Tail(..)));
        for (component, scope, reached) in [
            (CountRowBatch, "batch_query", direct),
            (CountRowSum, "sum_query", direct),
            (CountRowLimit, "limit_query", direct),
            (CountRowRoute, "route_query", direct),
            (CountRowEdge, "edge_query", edge),
            (CountRowPresent, "present_query", edge),
            (
                CountRowOutside,
                "outside_query",
                matches!(stage, Some(Tail(_, None | Some(1..)))),
            ),
            (
                CountRowNet,
                "net_query",
                matches!(stage, Some(Tail(_, Some(_)))),
            ),
            (Counts, "query", true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_row();
                    let actual = data
                        .indexes
                        .execute(&source, &request, &limits, &mut query_memory())
                        .map_err(ReadFailure::into_query_error)
                        .unwrap();
                    assert_eq!(actual, expected, "{scope} {label}");
                    assert_eq!(take_row(), stage, "{scope} {label}");
                    let reads = source.reads.take();
                    if direct {
                        assert!(reads.is_empty(), "{scope} {label}");
                        let tight = Limits {
                            max_query_candidates: count - 1,
                            ..limits.clone()
                        };
                        let mut memory = query_memory();
                        let error = data
                            .indexes
                            .execute(&source, &request, &tight, &mut memory)
                            .map_err(ReadFailure::into_query_error)
                            .unwrap_err();
                        assert_eq!(error.code, ErrorCode::ResourceExhausted);
                        assert_eq!(error.message, "query candidate budget exceeded");
                        assert_eq!(take_row(), stage, "tight {scope} {label}");
                        assert!(source.reads.take().is_empty());
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed && direct {
                component.compare(
                    &format!("row_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    2,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn row_queries_charge_all_matches_across_both_tail_directions() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode range row counts in resident queries"]
fn bench_makoto_row_queries() {
    queries(true);
}
