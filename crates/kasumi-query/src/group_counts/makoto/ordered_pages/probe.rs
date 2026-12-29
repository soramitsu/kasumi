//! Observe the ordered conjunction in the resident planner. Grouping by
//! the unique bucket exposes each surviving ID in the query response.
use super::{
    Aggregation, BTreeMap, CollectionState, Document, ErrorCode, Filter, Fixture, FixtureQueries,
    Limits, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json, pending, query_memory,
    schedule::Trace,
};
use crate::{
    paired_bench::{CountProbeNonempty, CountProbeSize, Counts},
    structured::posting::{Probe, take_probe},
};
use std::sync::Arc;

fn fixture() -> Fixture {
    let definition = serde_json::from_value::<kasumi_types::CollectionDefinition>(json!({
        "name":"orders", "schema":{"type":"object"}, "retention_class":"operational",
        "write_mode":"mutable", "strict_read_audit":false,
        "indexes":[
            {"name":"bucket","fields":[{"path":"/bucket","kind":"number"}]},
            {"name":"tag","fields":[{"path":"/tag","kind":"string"}]},
            {"name":"tags","fields":[{"path":"/tags","kind":"string_array"}]}
        ]
    }))
    .unwrap();
    let documents = (0..512)
        .map(|i| {
            let id = format!("{i:03}");
            let tags = if i % 2 == 0 { &["even"][..] } else { &[] };
            let mut body = json!({"bucket":i, "tags":tags});
            match i {
                0..16 => body["tag"] = json!("tie"),
                16..111 => body["tag"] = json!("merge"),
                111..207 => body["tag"] = json!("probe"),
                _ => {}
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
    use Probe::{Empty, Merge, Scan, SmallerOrEqual};

    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    // Force an independent scan of both leaves. Disable learned bounds
    // too, since this fixture has fixed-width, sequential IDs.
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
    // The range sorts first at equal cardinalities. With 16 range rows,
    // probing costs 112 comparisons. Merging costs 111 at 95, but ties
    // at 96 where the planner prefers probing.
    for (label, filter, charged, survivors, stage) in [
        (
            "empty",
            range(512, 513).eq("/tag", "tie"),
            0,
            0,
            Some(Empty),
        ),
        (
            "tie",
            range(8, 24).eq("/tag", "tie"),
            16,
            8,
            Some(SmallerOrEqual),
        ),
        (
            "merge",
            range(8, 24).eq("/tag", "merge"),
            16,
            8,
            Some(Merge),
        ),
        (
            "probe",
            range(103, 119).eq("/tag", "probe"),
            16,
            8,
            Some(Scan),
        ),
        (
            "all",
            range(111, 127).eq("/tag", "probe"),
            16,
            16,
            Some(Scan),
        ),
        (
            "miss",
            range(240, 256).eq("/tag", "probe"),
            16,
            0,
            Some(Scan),
        ),
        (
            "contains",
            range(0, 32).contains("/tags", "even"),
            32,
            16,
            Some(Scan),
        ),
        (
            "missing",
            range(191, 223).missing("/tag"),
            32,
            16,
            Some(Scan),
        ),
        // An absent or shorter equality posting runs before the range.
        // Verify those controls without timing the unreachable guards.
        ("absent", range(0, 32).eq("/tag", "absent"), 0, 0, None),
        ("shorter", range(0, 32).eq("/tag", "tie"), 16, 16, None),
    ] {
        let request = QueryRequest::new("orders")
            .filter(filter)
            .group_by(["/bucket"])
            .aggregate("rows", Aggregation::count());
        let expected = scan
            .execute_fixture(&rows, &request.clone().allow_scan(), &Limits::default())
            .unwrap();
        assert_eq!(expected.aggregates.len(), survivors, "{label}");
        let limits = Limits {
            max_query_candidates: charged.max(1),
            ..Limits::default()
        };
        let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
        for (component, scope, reached) in [
            (CountProbeNonempty, "nonempty_query", stage.is_some()),
            (
                CountProbeSize,
                "size_query",
                stage.is_some() && stage != Some(Empty),
            ),
            (Counts, "query", true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_probe();
                    assert_eq!(execute(&request).unwrap(), expected, "{scope} {label}");
                    assert_eq!(take_probe(), stage, "{scope} {label}");

                    // Even an empty intersection must pay for the whole range
                    // before the second lookup can influence the decision.
                    if stage.is_some() && charged != 0 {
                        let tight = Limits {
                            max_query_candidates: charged - 1,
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
                        assert_eq!(take_probe(), None);
                        assert!(source.reads.take().is_empty());
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed && stage.is_some() {
                component.compare(
                    &format!("probe_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    2,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn probe_queries_charge_the_range_before_choosing_a_posting_intersection() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode range and posting intersections in resident queries"]
fn bench_makoto_probe_queries() {
    queries(true);
}
