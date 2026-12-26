//! Same-field grouping uses range cardinality. Row requests exercise
//! value visits without using the cardinality shortcut.
use super::{
    Aggregation, BTreeMap, CollectionState, Document, ErrorCode, Filter, Fixture, FixtureQueries,
    Limits, QueryIndexes, QueryRequest, ReadFailure, ResidentSource, json, pending, query_memory,
    schedule::Trace,
};
use crate::{
    paired_bench::{CountRangeLimit, CountRangeRows, CountRangeValues, CountRangeVisit, Counts},
    structured::posting::{Stage, take_range},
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
    // 128 singleton postings, 16 with four IDs each, one with 56 IDs,
    // then four nulls and four missing values outside the scalar range.
    let documents = (0..256)
        .map(|i| {
            let id = format!("{i:03}");
            let mut body = json!({});
            match i {
                0..128 => body["bucket"] = json!(i),
                128..192 => body["bucket"] = json!(128 + (i - 128) / 4),
                192..248 => body["bucket"] = json!(144),
                248..252 => body["bucket"] = json!(null),
                _ => {}
            }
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
    use Stage::{Cardinality, Uncapped, Visit};

    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    // Force a scan over the original documents for an independent oracle.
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
    for (label, filter, stage) in [
        ("empty", range(145, 146), Cardinality(0, 0, true)),
        ("one", range(144, 145), Cardinality(56, 1, true)),
        ("unique", range(0, 128), Cardinality(128, 128, true)),
        ("dense", range(128, 144), Cardinality(64, 16, true)),
        ("mixed", range(125, 145), Cardinality(123, 20, true)),
        (
            "head",
            Filter::new().lt("/bucket", 16),
            Cardinality(16, 16, true),
        ),
        (
            "tail",
            Filter::new().gte("/bucket", 142),
            Cardinality(64, 3, true),
        ),
        ("candidates", range(80, 112), Visit(32, true)),
        // Equality runs first. Exactly one eighth of the collection keeps
        // the posting walk, which may visit more keys than the ID budget.
        ("subset", range(0, 128).eq("/tag", "eighth"), Uncapped(128)),
    ] {
        let request = QueryRequest::new("orders").filter(filter);
        let (request, cap, short) = match stage {
            Cardinality(matched, values, _) => {
                let grouped = request
                    .group_by(["/bucket"])
                    .aggregate("rows", Aggregation::count());
                // A one-row deficit on singleton postings stops before the
                // last callback. A larger last posting crosses the row cap.
                let stop = if matched == values {
                    Visit(values, false)
                } else {
                    Cardinality(matched, values, false)
                };
                (grouped, matched, Some(stop))
            }
            Visit(n, _) => (request.limit(n), n, Some(Visit(n, false))),
            Uncapped(_) => (request.limit(32), 32, None),
        };
        let expected = scan
            .execute_fixture(&rows, &request.clone().allow_scan(), &Limits::default())
            .unwrap();
        match stage {
            Cardinality(_, n, _) => assert_eq!(expected.aggregates.len(), n),
            Visit(n, _) => assert_eq!(expected.rows.len(), n),
            Uncapped(_) => assert_eq!(expected.rows.len(), 16),
        }
        let limits = Limits {
            max_query_candidates: cap.max(1),
            ..Limits::default()
        };
        let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
        let grouped = matches!(stage, Cardinality(..));
        let checked = cap > 0 && !matches!(stage, Uncapped(_));
        for (component, scope, reached) in [
            (CountRangeVisit, "visit_query", checked),
            (CountRangeRows, "rows_query", checked && grouped),
            (CountRangeValues, "values_query", checked && grouped),
            (CountRangeLimit, "limit_query", checked && grouped),
            (Counts, "query", true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_range();
                    assert_eq!(execute(&request).unwrap(), expected, "{scope} {label}");
                    assert_eq!(take_range(), Some(stage), "{scope} {label}");
                    if cap > 0 {
                        let tight = Limits {
                            max_query_candidates: cap - 1,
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
                        assert_eq!(take_range(), short, "{scope} {label}");
                        assert!(source.reads.take().is_empty());
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed && checked {
                component.compare(
                    &format!("range_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    2,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn range_queries_distinguish_value_visits_from_matched_rows() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode range visits and cardinality in resident queries"]
fn bench_makoto_range_queries() {
    queries(true);
}
