//! Validate both posting entry points under the ordinary resident planner.
//! A forced document pass supplies the independent group counts.
use super::{
    Aggregation, BTreeMap, CollectionState, Document, ErrorCode, FORCE, Filter, Fixture,
    FixtureQueries, Force, Limits, PATH, Path, QueryCancellation, QueryIndexes, QueryRequest,
    ReadFailure, ResidentSource, json, pending, query_memory, schedule::Trace,
};
use crate::{
    paired_bench::{CountPostingBounds, CountPostingRepeated, CountPostingScalar, Counts},
    structured::posting::take_decisions,
};

fn fixture() -> Fixture {
    let definition = serde_json::from_value::<kasumi_types::CollectionDefinition>(json!({
        "name":"orders", "schema":{"type":"object"}, "retention_class":"operational",
        "write_mode":"mutable", "strict_read_audit":false,
        "indexes":[
            {"name":"bucket","fields":[{"path":"/bucket","kind":"number"}]},
            {"name":"serial","fields":[{"path":"/serial","kind":"number"}]},
            {"name":"tags","fields":[{"path":"/tags","kind":"string_array"}]},
            {"name":"codes","fields":[{"path":"/codes","kind":"number_array"}]},
            {"name":"group","fields":[{"path":"/group","kind":"number"}]}
        ]
    }))
    .unwrap();
    // A distinct group for every row keeps ordinary intersections above
    // the document budget through 17 matches. The sparse cutoff is 17.
    let documents = [1, 2, 17, 5, 4, 4, 4, 1, 1, 1, 16, 8, 1, 64]
        .into_iter()
        .enumerate()
        .flat_map(|(bucket, count)| std::iter::repeat_n(bucket, count))
        .enumerate()
        .map(|(i, bucket)| {
            let id = format!("{i:03}");
            let tags = if i < 4 { &["a", "b"][..] } else { &["b"][..] };
            let codes = if i < 4 { &[0, 1][..] } else { &[1][..] };
            let body = json!({"bucket":bucket, "serial":i, "group":i, "tags":tags, "codes":codes});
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
    let data = fixture();
    let source = Trace {
        resident: ResidentSource {
            collection: &data.rows["orders"],
            indexes: &data.indexes,
        },
        reads: Default::default(),
    };
    assert_eq!(source.resident.collection.documents.len(), 129);
    let eq = |value: i32| Filter::new().eq("/bucket", value);
    let range = |start: i32, end: i32| Filter::new().gte("/bucket", start).lt("/bucket", end);
    let yes = Some(true);
    let no = Some(false);
    // Expected sparse field test, group_postings eligibility and final
    // route. The thin interval passes the guards but fails coverage.
    for (label, filter, n, sparse, group, route) in [
        ("one", eq(0), 1, None, no, Path::Other),
        ("two", eq(1), 2, None, yes, Path::Runs),
        ("equal", eq(2), 17, None, yes, Path::Runs),
        ("range", range(3, 7), 17, yes, yes, Path::Runs),
        ("thin", range(7, 10), 3, yes, yes, Path::Other),
        (
            "unique",
            Filter::new().lt("/serial", 9),
            9,
            no,
            no,
            Path::Other,
        ),
        ("sparse", range(10, 11), 16, yes, None, Path::Runs),
        (
            "string_array",
            Filter::new().contains("/tags", "a"),
            4,
            None,
            no,
            Path::Other,
        ),
        (
            "number_array",
            Filter::new().contains("/codes", 0),
            4,
            None,
            no,
            Path::Other,
        ),
        // For these dense ranges the regular posting planner succeeds
        // before group_postings. Check the routes without timing them.
        ("half", range(0, 12), 64, yes, None, Path::Other),
        ("over", range(0, 13), 65, yes, None, Path::Other),
    ] {
        let request = QueryRequest::new("orders")
            .filter(filter)
            .group_by(["/group"])
            .aggregate("rows", Aggregation::count());
        let limits = Limits {
            max_query_candidates: n,
            max_query_groups: n,
            ..Limits::default()
        };
        let tight = Limits {
            max_query_candidates: n - 1,
            ..limits.clone()
        };
        let execute = |q: &QueryRequest| data.indexes.execute_fixture(&data.rows, q, &limits);
        let previous = FORCE.replace(Some(Force::Documents));
        let expected = execute(&request);
        FORCE.set(previous);
        let expected = expected.unwrap();
        assert_eq!(expected.aggregates.len(), n);
        assert!(expected.aggregates.iter().all(|g| g["values"]["rows"] == 1));

        for (component, scope, reached) in [
            (CountPostingBounds, "bounds_query", group.is_some()),
            (CountPostingRepeated, "repeated_query", n >= 2),
            (
                CountPostingScalar,
                "scalar_query",
                group.is_some() && n >= 2 && sparse != no,
            ),
            (Counts, "query", true),
        ] {
            if !reached {
                continue;
            }
            for rust in [false, true] {
                component.with_rust(rust, || {
                    let _ = take_decisions();
                    PATH.set(Path::Other);
                    assert_eq!(execute(&request).unwrap(), expected, "{scope} {label}");
                    assert_eq!(take_decisions(), (sparse, group), "{scope} {label}");
                    assert_eq!(PATH.get(), route, "{scope} {label}");

                    let mut memory = query_memory();
                    for (cap, token, msg) in [
                        (
                            &tight,
                            QueryCancellation::default(),
                            "query candidate budget exceeded",
                        ),
                        (
                            &limits,
                            QueryCancellation::after_checks(0),
                            "query work cancelled",
                        ),
                    ] {
                        let err = data
                            .indexes
                            .execute_with_cancellation(&source, &request, cap, &token, &mut memory)
                            .map_err(ReadFailure::into_query_error)
                            .unwrap_err();
                        assert_eq!(err.code, ErrorCode::ResourceExhausted);
                        assert_eq!(err.message, msg, "{label}");
                        assert_eq!(take_decisions().1, None, "{label}");
                        assert!(source.reads.take().is_empty());
                        assert_eq!(memory.live_bytes(), 0);
                    }
                });
            }
            if timed && n < 64 {
                component.compare(
                    &format!("posting_{scope}_{label}"),
                    std::slice::from_ref(&request),
                    4,
                    |q| execute(q).unwrap(),
                );
            }
        }
    }
}

#[test]
fn posting_eligibility_preserves_groups_and_candidate_caps() {
    queries(false);
}

#[test]
#[ignore = "paired release-mode posting eligibility in resident queries"]
fn bench_makoto_posting_queries() {
    queries(true);
}
