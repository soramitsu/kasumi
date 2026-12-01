use super::*;
use crate::source_test_utils::{FixtureQueries, validate_collection_fixture};
use crate::source_test_utils::{pending, pending_document, pending_document_mut};
use serde_json::json;

fn definition(fields: &[(&str, ScalarType)]) -> CollectionDefinition {
    CollectionDefinition {
        retention_class: kasumi_types::CollectionRetentionClass::Operational,
        write_mode: kasumi_types::CollectionWriteMode::Mutable,
        name: "docs".into(),
        schema: json!({"type":"object"}),
        strict_read_audit: false,
        indexes: fields
            .iter()
            .enumerate()
            .map(|(i, (path, kind))| IndexDefinition {
                name: format!("i{i}"),
                fields: vec![IndexField {
                    path: (*path).into(),
                    kind: *kind,
                }],
                unique: false,
                text: None,
            })
            .collect(),
    }
}

fn collection(
    definition: CollectionDefinition,
    bodies: Vec<Value>,
) -> BTreeMap<String, CollectionState> {
    let documents = bodies
        .into_iter()
        .enumerate()
        .map(|(i, body)| {
            let id = format!("{i:03}");
            (
                id.clone(),
                pending(Document {
                    id,
                    version: 7,
                    body,
                }),
            )
        })
        .collect();
    BTreeMap::from([(
        definition.name.clone(),
        CollectionState {
            archived_documents: Default::default(),
            archived_document_bytes: 0,
            data_epoch: 0,
            definition: definition.into(),
            documents,
        },
    )])
}

fn request() -> QueryRequest {
    serde_json::from_value(json!({"collection":"docs"})).unwrap()
}
fn ids(response: QueryResponse) -> Vec<String> {
    response.rows.into_iter().map(|row| row.id).collect()
}
fn run(
    collections: &BTreeMap<String, CollectionState>,
    request: &QueryRequest,
) -> Result<QueryResponse> {
    QueryIndexes::build_fixture(collections)?.execute_fixture(
        collections,
        request,
        &Limits::default(),
    )
}

#[test]
fn plain_indexed_page_shares_only_the_ordered_ids() {
    let rows = collection(
        definition(&[("/n", ScalarType::Number)]),
        vec![json!({"n": 3}), json!({"n": 1}), json!({"n": 2})],
    );
    let original = QueryIndexes::build_fixture(&rows).unwrap();
    let request = request();
    let worker = original
        .for_query_collection_with_primary(&request, || panic!("already holds indexed IDs"))
        .unwrap();
    let before = &original.collections["docs"].structured;
    let after = &worker.collections["docs"].structured;
    assert!(!before.fields.is_empty());
    assert!(after.fields.is_empty() && after.ids.ptr_eq(&before.ids));
    assert_eq!(
        worker.structured_layout_sha256(),
        original.structured_layout_sha256()
    );
    let limits = Limits::default();
    assert_eq!(
        worker.execute_fixture(&rows, &request, &limits).unwrap(),
        original.execute_fixture(&rows, &request, &limits).unwrap()
    );
    let strict = Limits {
        max_query_candidates: 2,
        ..limits
    };
    assert_eq!(
        worker
            .execute_fixture(&rows, &request, &strict)
            .unwrap_err(),
        original
            .execute_fixture(&rows, &request, &strict)
            .unwrap_err()
    );

    let sorted = request.sort_desc("/n");
    let worker = original
        .for_query_collection_with_primary(&sorted, || panic!("sorted query uses field postings"))
        .unwrap();
    assert!(Arc::ptr_eq(
        &worker.collections["docs"],
        &original.collections["docs"]
    ));
}

#[test]
fn indexed_boolean_filters_match_independent_reference_evaluator() {
    let collections = collection(definition(&[("/n", ScalarType::Number), ("/tag", ScalarType::String), ("/tags", ScalarType::StringArray)]),
        (0..180).map(|i| json!({"n":i % 37, "tag":if i % 3 == 0 { "a" } else { "b" }, "tags":[format!("{}",i % 4)]})).collect());
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    // Reference uses native integers directly and does not invoke query internals.
    for low in [0, 7, 23, 36] {
        for high in [3, 17, 36, 50] {
            let query = request().filter(
                Filter::new()
                    .gte("/n", low)
                    .and(Filter::or([
                        Filter::new().lt("/n", high),
                        Filter::new().contains("/tags", "2"),
                    ]))
                    .and(!Filter::new().eq("/tag", "a")),
            );
            let expected: Vec<String> = (0..180)
                .filter(|i| i % 37 >= low && (i % 37 < high || i % 4 == 2) && i % 3 != 0)
                .map(|i| format!("{i:03}"))
                .collect();
            assert_eq!(
                ids(indexes
                    .execute_fixture(&collections, &query, &Limits::default())
                    .unwrap()),
                expected
            );
            // Merged bounds, negations and membership against the same reference.
            let query = request().filter(
                Filter::new()
                    .gte("/n", low)
                    .lt("/n", high)
                    .ne("/tag", "a")
                    .not_in("/n", [5, 6]),
            );
            let expected: Vec<String> = (0..180)
                .filter(|i| {
                    let n = i % 37;
                    n >= low && n < high && i % 3 != 0 && n != 5 && n != 6
                })
                .map(|i| format!("{i:03}"))
                .collect();
            assert_eq!(
                ids(indexes
                    .execute_fixture(&collections, &query, &Limits::default())
                    .unwrap()),
                expected
            );
        }
    }
}

#[test]
fn range_posting_intersections_preserve_budgets_scope_and_owners() {
    let collection = collection(
        definition(&[
            ("/amount", ScalarType::Number),
            ("/paid", ScalarType::Boolean),
            ("/opt", ScalarType::Boolean),
            ("/rare", ScalarType::Boolean),
            ("/tags", ScalarType::StringArray),
            ("/region", ScalarType::Number),
        ]),
        (0..128)
            .map(|i| {
                let paid = i >= 32 && i % 32 < 16;
                let mut record = json!({"amount":i%32,"paid":paid,"region":i%2, "rare":i%16==2,
                "tags": if paid {vec!["p","p"]} else {vec!["x"]}});
                if !paid {
                    record["opt"] = if i < 32 { Value::Null } else { json!(true) };
                }
                record
            })
            .collect(),
    );
    let mut indexes = QueryIndexes::build_fixture(&collection).unwrap();
    // Reopened field indexes can have different allocations for the same ID.
    let local = Arc::make_mut(indexes.collections.get_mut("docs").unwrap());
    for (field, key) in [
        ("/paid", Scalar::Boolean(true)),
        ("/rare", Scalar::Boolean(true)),
        ("/opt", Scalar::Missing),
    ] {
        let posting = local
            .structured
            .fields
            .get_mut(field)
            .unwrap()
            .entries
            .get_mut(&key)
            .unwrap();
        *posting = structured::Posting::Many(
            posting
                .iter()
                .map(|id| Arc::<str>::from(id.as_ref()))
                .collect(),
        );
    }

    let bounds = |lo| Filter::new().gte("/amount", lo).lt("/amount", lo + 2);
    let limits = Limits {
        max_query_candidates: 8,
        ..Limits::default()
    };
    let tight = Limits {
        max_query_candidates: 7,
        ..limits.clone()
    };
    for lo in [2, 16] {
        for filter in [
            bounds(lo).eq("/paid", true),
            bounds(lo).missing("/opt"),
            bounds(lo).contains("/tags", "p"),
        ] {
            let query = request()
                .filter(filter)
                .group_by(["/region"])
                .aggregate("n", Aggregation::count());
            let result = indexes
                .execute_fixture(&collection, &query, &limits)
                .unwrap();
            let expected = if lo == 2 {
                vec![
                    json!({"group":{"region":0},"values":{"n":3}}),
                    json!({"group":{"region":1},"values":{"n":3}}),
                ]
            } else {
                vec![]
            };
            assert_eq!(result.aggregates, expected);
            let error = indexes
                .execute_fixture(&collection, &query, &tight)
                .unwrap_err();
            assert_eq!(error.message, "query candidate budget exceeded");
        }
    }
    let source = crate::source_test_utils::ResidentSource {
        collection: &collection["docs"],
        indexes: &indexes,
    };
    let tree = &indexes.collections["docs"].structured;
    let evaluate = |filter: Filter, universe: &IdSet| {
        let filter = structured::plan(&filter).unwrap();
        tree.candidates(
            &source,
            &filter,
            universe,
            true,
            false,
            false,
            8,
            &QueryCancellation::default(),
            &mut crate::source_test_utils::query_memory(),
        )
        .unwrap()
    };
    let restricted = ["002", "034", "035", "036"]
        .map(Arc::<str>::from)
        .into_iter()
        .collect();
    assert_eq!(
        evaluate(bounds(2).missing("/opt"), &restricted),
        ["034", "035"].map(Arc::<str>::from).into_iter().collect()
    );
    // The range supplies the owners when its intersection probes a larger
    // posting. At equal sizes the ordinary planner returns the other owners.
    let larger = evaluate(bounds(2).eq("/paid", true), &tree.ids);
    assert!(
        larger
            .iter()
            .all(|id| Arc::ptr_eq(id, tree.ids.get(id).unwrap()))
    );
    let tied = evaluate(bounds(2).eq("/rare", true), &tree.ids);
    let structured::Posting::Many(rare) = &tree.fields["/rare"].entries[&Scalar::Boolean(true)]
    else {
        unreachable!()
    };
    assert_eq!(tied.len(), 4);
    assert!(tied.iter().all(|id| Arc::ptr_eq(id, rare.get(id).unwrap())));
}

fn decimal_range_fixture() -> BTreeMap<String, CollectionState> {
    collection(
        definition(&[("/d", ScalarType::Decimal)]),
        vec![
            json!({}),
            json!({"d":null}),
            json!({"d":"-2"}),
            json!({"d":"1.0"}),
            json!({"d":"1.00"}),
            json!({"d":"1.0001"}),
            json!({"d":"3"}),
        ],
    )
}

#[test]
fn range_row_counts_preserve_decimal_bounds_and_query_budgets() {
    let collections = decimal_range_fixture();
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let counts = request()
        .aggregate("n", Aggregation::count())
        .aggregate("rows", Aggregation::count());
    for (filter, expected) in [
        (Filter::new().gte("/d", "-2"), 5),
        (Filter::new().lte("/d", "3"), 5),
        (Filter::new().gt("/d", "-2"), 4),
        (Filter::new().lt("/d", "3"), 4),
        (Filter::new().lte("/d", "1.000"), 3),
        (Filter::new().gt("/d", "1"), 2),
        (Filter::new().gte("/d", "1").lte("/d", "1.00"), 2),
        (Filter::new().gt("/d", "1").lt("/d", "3"), 1),
        (Filter::new().gte("/d", "1").lt("/d", "1.00"), 0),
        (Filter::new().gte("/d", "3").lte("/d", "-2"), 0),
    ] {
        let query = counts.clone().filter(filter);
        let limits = Limits {
            max_query_candidates: expected,
            ..Limits::default()
        };
        let response = indexes
            .execute_fixture(&collections, &query, &limits)
            .unwrap();
        assert_eq!(
            response.aggregates,
            vec![json!({"group":{},"values":{"n":expected,"rows":expected}})]
        );
        if expected > 0 {
            let tight = Limits {
                max_query_candidates: expected - 1,
                ..limits
            };
            let error = indexes
                .execute_fixture(&collections, &query, &tight)
                .unwrap_err();
            assert_eq!(error.message, "query candidate budget exceeded");
        }
    }
    // Even an empty range returns one aggregate group with both zero counts.
    let empty = counts.filter(Filter::new().gt("/d", "4"));
    for limits in [
        Limits {
            max_query_groups: 0,
            ..Limits::default()
        },
        Limits {
            max_result_bytes: 1,
            ..Limits::default()
        },
    ] {
        assert_eq!(
            indexes
                .execute_fixture(&collections, &empty, &limits)
                .unwrap_err()
                .code,
            ErrorCode::ResourceExhausted
        );
    }
}

#[test]
fn range_row_counts_check_partial_batches_and_candidate_limits() {
    let collections = collection(
        definition(&[("/n", ScalarType::Number)]),
        (0..192).map(|i| json!({"n": i % 64})).collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let tree = &indexes.collections["docs"].structured;
    for values in [1, 31, 32, 33, 63] {
        let filter = Filter::new().gte("/n", 0).lt("/n", values);
        let node = structured::plan(&filter).unwrap();
        let range = tree.count_range(&node, &[]).unwrap().unwrap();
        let rows = 3 * values;
        assert_eq!(
            range
                .row_count(rows, &QueryCancellation::default())
                .unwrap(),
            rows
        );
        assert_eq!(
            range
                .row_count(rows - 1, &QueryCancellation::default())
                .unwrap_err()
                .message,
            "query candidate budget exceeded"
        );
        // Cancellation during the last chunk precedes its candidate-cap check.
        let checks = 1 + (values - 1) / 32;
        assert_eq!(
            range
                .row_count(rows - 1, &QueryCancellation::after_checks(checks))
                .unwrap_err()
                .message,
            "query work cancelled"
        );
    }
}

#[test]
fn nearly_complete_one_sided_counts_exclude_null_and_missing() {
    let mut rows: Vec<_> = (0..192).map(|i| json!({"n": i % 64})).collect();
    rows.extend([json!({"n": null}), json!({})]);
    let collections = collection(definition(&[("/n", ScalarType::Number)]), rows);
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let tree = &indexes.collections["docs"].structured;
    for value in -1..=64 {
        for filter in [
            Filter::new().lt("/n", value),
            Filter::new().lte("/n", value),
            Filter::new().gt("/n", value),
            Filter::new().gte("/n", value),
        ] {
            let node = structured::plan(&filter).unwrap();
            let range = tree.count_range(&node, &[]).unwrap().unwrap();
            let token = QueryCancellation::default();
            let expected = range.cardinality(usize::MAX, &token).unwrap().0;
            assert_eq!(range.row_count(expected, &token).unwrap(), expected);
            if expected > 0 {
                let error = range.row_count(expected - 1, &token).unwrap_err();
                assert_eq!(error.message, "query candidate budget exceeded");
            }
            if expected > 96 {
                assert_eq!(
                    range
                        .row_count(96, &QueryCancellation::after_checks(2))
                        .unwrap_err()
                        .message,
                    "query work cancelled"
                );
            }
            assert_eq!(
                range
                    .row_count(0, &QueryCancellation::after_checks(1))
                    .unwrap_err()
                    .message,
                "query work cancelled"
            );
        }
    }
}

#[test]
fn range_row_counts_grouped_by_the_filtered_decimal_preserve_ranking_and_limits() {
    let collections = decimal_range_fixture();
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let query = request()
        .filter(Filter::new().gte("/d", "-2").lt("/d", "3"))
        .group_by(["/d"])
        .aggregate("n", Aggregation::count())
        .aggregate("rows", Aggregation::count());
    let row = |key, count| json!({"group":{"d":key},"values":{"n":count,"rows":count}});
    let execute = |request: &_, limits: &_| indexes.execute_fixture(&collections, request, limits);
    for (sorted, expected) in [
        (
            query.clone(),
            vec![row("-2", 1), row("1", 2), row("1.0001", 1)],
        ),
        (
            query.clone().sort_desc("/group/d").limit(2),
            vec![row("1.0001", 1), row("1", 2)],
        ),
        (
            query
                .clone()
                .sort_desc("/values/n")
                .sort_desc("/group/d")
                .limit(2),
            vec![row("1", 2), row("1.0001", 1)],
        ),
        (
            query.clone().sort_asc("/values/rows").limit(2),
            vec![row("-2", 1), row("1.0001", 1)],
        ),
    ] {
        assert_eq!(
            execute(&sorted, &Limits::default()).unwrap().aggregates,
            expected
        );
    }
    let ranked = query.clone().sort_desc("/values/n").limit(1);
    let limits = Limits {
        max_query_candidates: 4,
        max_query_groups: 1,
        ..Limits::default()
    };
    assert_eq!(
        execute(&ranked, &limits).unwrap_err().message,
        "query group budget exceeded"
    );
    let first = query.clone().sort_asc("/group/d").limit(1);
    assert_eq!(execute(&first, &limits).unwrap().aggregates, [row("-2", 1)]);
    let fewer = Limits {
        max_query_candidates: 3,
        ..limits
    };
    for report in [ranked, first] {
        assert_eq!(
            execute(&report, &fewer).unwrap_err().message,
            "query candidate budget exceeded"
        );
    }
    let empty = query.filter(Filter::new().gt("/d", "3"));
    assert!(
        execute(
            &empty,
            &Limits {
                max_query_groups: 0,
                ..fewer
            }
        )
        .unwrap()
        .aggregates
        .is_empty()
    );
}

#[test]
fn range_row_counts_respect_search_and_overlapping_filter_matches() {
    let mut def = definition(&[
        ("/n", ScalarType::Number),
        ("/tags", ScalarType::StringArray),
        ("/text", ScalarType::String),
    ]);
    def.indexes[2].text = Some(TextIndex {
        analyzer: Analyzer::EnglishV1,
    });
    def.indexes[2].name = "text".into();
    let collections = collection(
        def,
        vec![
            json!({"n":0,"tags":["x","x"],"text":"apple"}),
            json!({"n":1,"tags":["x","y"],"text":"apple"}),
            json!({"n":2,"tags":["y"],"text":"pear"}),
            json!({"n":3,"tags":[],"text":"apple"}),
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let counts = request().aggregate("n", Aggregation::count());
    let range = Filter::new().gte("/n", 1).lt("/n", 3);
    let contains = Filter::new().contains("/tags", "x");
    for (query, expected) in [
        (counts.clone().filter(contains.clone()), 2),
        (
            counts.clone().filter(range.clone().and(contains.clone())),
            1,
        ),
        (
            counts.clone().filter(Filter::or([range.clone(), contains])),
            3,
        ),
        (
            counts
                .clone()
                .filter(range)
                .search(TextSearch::new("text", "apple")),
            1,
        ),
    ] {
        assert_eq!(
            indexes
                .execute_fixture(&collections, &query, &Limits::default())
                .unwrap()
                .aggregates,
            vec![json!({"group":{},"values":{"n":expected}})]
        );
    }
    let array_range = counts.filter(Filter::new().gte("/tags", "x"));
    assert_eq!(
        indexes
            .execute_fixture(&collections, &array_range, &Limits::default())
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgument
    );
}

#[test]
fn decimal_sort_range_and_sum_preserve_more_than_f64_precision() {
    let collections = collection(
        definition(&[("/n", ScalarType::Number), ("/d", ScalarType::Decimal)]),
        vec![
            serde_json::from_str(
                r#"{"n":900719925474099312345678901.3,"d":"900719925474099312345678901.3"}"#,
            )
            .unwrap(),
            serde_json::from_str(
                r#"{"n":900719925474099312345678901.2,"d":"900719925474099312345678901.2"}"#,
            )
            .unwrap(),
        ],
    );
    let mut query = request().sort_asc("/n");
    let result = run(&collections, &query).unwrap();
    assert_eq!(
        result.rows.iter().map(|row| &row.id).collect::<Vec<_>>(),
        vec!["001", "000"]
    );
    let totals = request()
        .aggregate("sum", Aggregation::sum("/d"))
        .aggregate("total", Aggregation::sum("/n"));
    let exact: Value = serde_json::from_str("1801439850948198624691357802.5").unwrap();
    assert_eq!(
        run(&collections, &totals).unwrap().aggregates,
        vec![json!({"group":{},"values":{"sum":"1801439850948198624691357802.5","total":exact}})]
    );
    query.filter = Filter::new().gt("/d", "900719925474099312345678901.2");
    assert_eq!(ids(run(&collections, &query).unwrap()), vec!["000"]);
    query.filter = Filter::new().eq("/d", 1);
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
}

#[test]
fn missing_null_empty_array_and_select_remain_distinct() {
    let collections = collection(
        definition(&[
            ("/value", ScalarType::String),
            ("/tags", ScalarType::StringArray),
        ]),
        vec![
            json!({}),
            json!({"value":null,"tags":null}),
            json!({"value":"a","tags":[]}),
            json!({"value":"b","tags":["x"]}),
        ],
    );
    let mut query = request();
    query.filter = Filter::new().eq("/value", Value::Null);
    assert_eq!(ids(run(&collections, &query).unwrap()), vec!["001"]);
    query.filter = Filter::new().missing("/tags");
    assert_eq!(ids(run(&collections, &query).unwrap()), vec!["000"]);
    query.filter = Filter::new().exists("/tags");
    assert_eq!(
        ids(run(&collections, &query).unwrap()),
        vec!["001", "002", "003"]
    );
    query.filter = Filter::new().contains("/tags", "x");
    assert_eq!(ids(run(&collections, &query).unwrap()), vec!["003"]);
    // ne is the negation of eq, so absent and null values match it.
    query.filter = Filter::new().ne("/value", "a");
    assert_eq!(
        ids(run(&collections, &query).unwrap()),
        vec!["000", "001", "003"]
    );
    query.filter = Filter::new();
    query.select = vec!["/value".into(), "/absent".into()];
    let result = run(&collections, &query).unwrap();
    assert_eq!(result.rows[0].body, json!({}));
    assert_eq!(result.rows[1].body, json!({"value":null}));
}

#[test]
fn restricted_absence_posting_distinguishes_null_and_empty_arrays_within_candidate_budget() {
    use crate::source_test_utils::{ResidentSource, query_memory};
    let collections = collection(
        definition(&[
            ("/selected", ScalarType::Boolean),
            ("/tags", ScalarType::StringArray),
        ]),
        vec![
            json!({"selected":true}),
            json!({"selected":true, "tags":null}),
            json!({"selected":true, "tags":[]}),
            json!({"selected":false}),
            json!({"selected":false}),
            json!({"selected":false}),
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let limits = Limits {
        max_query_candidates: 3,
        ..Limits::default()
    };
    let execute =
        |filter| indexes.execute_fixture(&collections, &request().filter(filter), &limits);
    assert_eq!(
        execute(Filter::new().missing("/tags")).unwrap_err().code,
        ErrorCode::ResourceExhausted
    );
    assert_eq!(
        ids(execute(Filter::new().eq("/selected", true).missing("/tags")).unwrap()),
        ["000"]
    );
    assert_eq!(
        ids(execute(Filter::new().eq("/selected", false).missing("/tags")).unwrap()),
        ["003", "004", "005"]
    );
    // A directory or search source can supply IDs outside the resident index.
    let source = ResidentSource {
        collection: &collections["docs"],
        indexes: &indexes,
    };
    let restricted: structured::IdSet = ["000", "001", "external"]
        .map(Arc::from)
        .into_iter()
        .collect();
    let query = request().filter(Filter::new().missing("/tags"));
    let matches = indexes.collections["docs"]
        .fallback_candidates(
            &source,
            &structured::plan(&query.filter).unwrap(),
            Some(&restricted),
            false,
            false,
            3,
            &QueryCancellation::default(),
            &mut query_memory(),
        )
        .unwrap();
    assert_eq!(
        matches.iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        ["000", "external"]
    );
}

#[test]
fn groups_distinguish_absent_and_null_and_skip_empty_numeric_inputs() {
    let collections = collection(
        definition(&[("/group", ScalarType::String), ("/n", ScalarType::Number)]),
        vec![
            json!({"n":4}),
            json!({"group":null,"n":null}),
            json!({"group":"a","n":4}),
            json!({"group":"a","n":5}),
            json!({"group":"a"}),
            json!({"group":"b","n":-1}),
        ],
    );
    let query = request()
        .group_by(["/group"])
        .aggregate("rows", Aggregation::count())
        .aggregate("numbers", Aggregation::count_of("/n"))
        .aggregate("sum", Aggregation::sum("/n"))
        .aggregate("min", Aggregation::min("/n"))
        .aggregate("max", Aggregation::max("/n"))
        .aggregate("avg", Aggregation::avg("/n", 0));
    let result = run(&collections, &query).unwrap();
    assert!(result.rows.is_empty());
    assert_eq!(
        result.aggregates,
        vec![
            json!({"group":{},"values":{"rows":1,"numbers":1,"sum":4,"min":4,"max":4,"avg":4}}),
            json!({"group":{"group":null},"values":{"rows":1,"numbers":0,"sum":0,"min":null,"max":null,"avg":null}}),
            json!({"group":{"group":"a"},"values":{"rows":3,"numbers":2,"sum":9,"min":4,"max":5,"avg":4}}),
            json!({"group":{"group":"b"},"values":{"rows":1,"numbers":1,"sum":-1,"min":-1,"max":-1,"avg":-1}}),
        ]
    );
    // The 4.5 mean ties with 4 at scale zero, and null ranks below -1.
    let sorted = run(&collections, &query.sort_desc("/values/avg")).unwrap();
    let [missing, null, a, b]: [_; 4] = result.aggregates.try_into().unwrap();
    assert_eq!(sorted.aggregates, [missing, a, b, null]);
}

#[test]
fn average_is_half_even_at_requested_scale_including_negative_ties() {
    use std::str::FromStr;
    for (sum, count, scale, expected) in [
        ("5", 2, 0, "2"),
        ("7", 2, 0, "4"),
        ("-5", 2, 0, "-2"),
        ("-7", 2, 0, "-4"),
        ("0.01", 2, 2, "0"),
        ("0.03", 2, 2, "0.02"),
        ("1", 3, 4, "0.3333"),
    ] {
        assert_eq!(
            exact_average(&BigDecimal::from_str(sum).unwrap(), count, scale),
            BigDecimal::from_str(expected).unwrap()
        );
    }
    let long = exact_average(&BigDecimal::from(1), 3, 1000);
    assert_eq!(long.to_string(), format!("0.{}", "3".repeat(1000)));
    let huge = format!("{}5", "9".repeat(100));
    let exact = exact_average(&BigDecimal::from_str(&huge).unwrap(), 2, 2);
    assert_eq!(&exact * 2, BigDecimal::from_str(&huge).unwrap());
}

#[test]
fn aggregate_validation_and_empty_collection_are_data_independent() {
    let collections = collection(definition(&[("/n", ScalarType::Number)]), vec![]);
    let mut query = request().filter(Filter::new().eq("/n", "wrong type"));
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
    query.filter = Filter::new();
    query.aggregate = BTreeMap::from([(
        "avg".into(),
        Aggregation {
            scale: None,
            ..Aggregation::avg("/n", 0)
        },
    )]);
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
    query.aggregate = BTreeMap::from([
        ("sum".into(), Aggregation::sum("/n")),
        ("count".into(), Aggregation::count()),
    ]);
    assert_eq!(
        run(&collections, &query).unwrap().aggregates,
        vec![json!({"group":{},"values":{"sum":0,"count":0}})]
    );
    let sorted = query.clone().sort_desc("/values/count").limit(5);
    assert_eq!(
        run(&collections, &sorted).unwrap(),
        run(&collections, &query).unwrap()
    );
    for invalid in [
        query.clone().limit(0),
        query.clone().limit(Limits::default().max_page_size + 1),
        query.clone().sort_asc("/n"),
        query.clone().sort_asc("/group/n"),
        query.clone().sort_asc("/values/unknown"),
        query.clone().select(["/n"]),
        request().group_by(["/n"]),
    ] {
        assert_eq!(
            run(&collections, &invalid).unwrap_err().code,
            ErrorCode::InvalidArgument
        );
    }
}

#[test]
fn top_five_regions_by_revenue_from_paid_invoices() {
    let mut invoices = definition(&[
        ("/status", ScalarType::String),
        ("/region", ScalarType::String),
        ("/amount", ScalarType::Number),
    ]);
    invoices.name = "invoices".into();
    let collections = collection(
        invoices,
        vec![
            json!({"region":"west", "amount":20, "status":"paid"}),
            json!({"region":"south", "amount":50, "status":"paid"}),
            json!({"region":"north", "amount":45, "status":"paid"}),
            json!({"region":"east", "amount":90, "status":"paid"}),
            json!({"region":"coast", "amount":20, "status":"paid"}),
            json!({"region":"central", "amount":65, "status":"paid"}),
            json!({"region":"north", "amount":30, "status":"paid"}),
            json!({"region":"west", "amount":1000, "status":"open"}),
        ],
    );
    let query = serde_json::from_value(json!({
        "collection": "invoices",
        "filter": {"/status": "paid"},
        "group_by": ["/region"],
        "aggregate": {"invoices": {"count": "*"}, "revenue": {"sum": "/amount"}},
        "sort": ["-/values/revenue", "/group/region"],
        "limit": 5
    }))
    .unwrap();
    let result = run(&collections, &query).unwrap();
    assert_eq!(
        result.aggregates,
        [
            json!({"group":{"region":"east"}, "values":{"invoices":1,"revenue":90}}),
            json!({"group":{"region":"north"}, "values":{"invoices":2,"revenue":75}}),
            json!({"group":{"region":"central"}, "values":{"invoices":1,"revenue":65}}),
            json!({"group":{"region":"south"}, "values":{"invoices":1,"revenue":50}}),
            json!({"group":{"region":"coast"}, "values":{"invoices":1,"revenue":20}}),
        ]
    );
    assert!(result.rows.is_empty() && result.cursor.is_none());
}

#[test]
fn aggregate_value_sort_orders_decimal_totals_numerically_and_breaks_ties_by_group() {
    let collections = collection(
        definition(&[
            ("/region", ScalarType::String),
            ("/price", ScalarType::Decimal),
        ]),
        vec![
            json!({"region":"west", "price":"9"}),
            json!({"region":"south", "price":"10"}),
            json!({"region":"east", "price":"3.25"}),
            json!({"region":"east", "price":"6.75"}),
        ],
    );
    let totals = request()
        .group_by(["/region"])
        .aggregate("revenue", Aggregation::sum("/price"));
    let east = json!({"group":{"region":"east"}, "values":{"revenue":"10"}});
    let south = json!({"group":{"region":"south"}, "values":{"revenue":"10"}});
    let west = json!({"group":{"region":"west"}, "values":{"revenue":"9"}});
    let by_revenue = totals.clone().sort_desc("/values/revenue");
    assert_eq!(
        run(&collections, &by_revenue).unwrap().aggregates,
        vec![east.clone(), south.clone(), west.clone()]
    );
    let top = run(
        &collections,
        &by_revenue.sort_desc("/group/region").limit(1),
    )
    .unwrap();
    assert_eq!(top.aggregates, vec![south.clone()]);
    assert!(top.rows.is_empty() && top.cursor.is_none());

    // An omitted limit still returns every group, even with a small page limit.
    let limits = Limits {
        max_page_size: 1,
        ..Limits::default()
    };
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let all = indexes
        .execute_fixture(&collections, &totals, &limits)
        .unwrap();
    assert_eq!(all.aggregates, vec![east, south, west]);
}

#[test]
fn aggregate_limit_charges_response_bytes_only_for_returned_groups() {
    let collections = collection(
        definition(&[("/region", ScalarType::String)]),
        vec![
            json!({"region":"z".repeat(1024)}),
            json!({"region":"a"}),
            json!({"region":"a"}),
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let by_region = request()
        .group_by(["/region"])
        .aggregate("n", Aggregation::count());
    let limits = Limits {
        max_result_bytes: 128,
        ..Limits::default()
    };
    for sorted in [
        by_region.clone().sort_asc("/group/region"),
        by_region.clone().sort_desc("/values/n"),
    ] {
        let response = indexes
            .execute_fixture(&collections, &sorted.limit(1), &limits)
            .unwrap();
        assert_eq!(
            response.aggregates,
            vec![json!({"group":{"region":"a"}, "values":{"n":2}})]
        );
    }
    let oversized = by_region.sort_desc("/group/region").limit(1);
    assert_eq!(
        indexes
            .execute_fixture(&collections, &oversized, &limits)
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
}

#[test]
fn group_limit_preserves_numeric_validation_for_scanned_fields() {
    let collections = collection(
        definition(&[("/region", ScalarType::String)]),
        vec![
            json!({"region":"a","amount":1}),
            json!({"region":"z","amount":"unknown"}),
        ],
    );
    let query = request()
        .allow_scan()
        .group_by(["/region"])
        .aggregate("revenue", Aggregation::sum("/amount"))
        .limit(1);
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
}

#[test]
fn group_ordered_limits_hold_only_returned_groups_for_scanned_inputs_too() {
    let collections = collection(
        definition(&[("/region", ScalarType::String)]),
        vec![
            json!({"region":"z","amount":1}),
            json!({"region":"a","amount":2}),
            json!({"region":"m","amount":"3"}),
            json!({"region":"a","amount":4}),
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let limits = Limits {
        max_query_groups: 1,
        ..Limits::default()
    };
    let first = request()
        .allow_scan()
        .filter(Filter::new().ne("/region", "m"))
        .group_by(["/region"])
        .aggregate("revenue", Aggregation::sum("/amount"))
        .limit(1);
    // The unindexed amounts are scanned, and one group is held at a time.
    assert_eq!(
        indexes
            .execute_fixture(&collections, &first, &limits)
            .unwrap()
            .aggregates,
        [json!({"group":{"region":"a"},"values":{"revenue":6}})]
    );
    // A discarded group's text amount still fails the query.
    let mut every = first.clone();
    every.filter = Filter::new();
    assert_eq!(
        indexes
            .execute_fixture(&collections, &every, &limits)
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgument
    );
    // Value-ordered limits still hold every group to rank them.
    assert_eq!(
        indexes
            .execute_fixture(&collections, &first.sort_desc("/values/revenue"), &limits)
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
}

#[test]
fn ranked_averages_admit_their_coefficients_at_every_scale() {
    use crate::source_test_utils::{ResidentSource, query_memory};
    let collections = collection(
        definition(&[
            ("/region", ScalarType::String),
            ("/price", ScalarType::Decimal),
        ]),
        (0..8)
            .map(|i| json!({"region": format!("r{i}"), "price": "1e1000"}))
            .chain((0..8).map(|i| json!({"region": format!("r{i}"), "price": "2"})))
            .collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let source = ResidentSource {
        collection: &collections["docs"],
        indexes: &indexes,
    };
    let peak = |scale: i64| {
        let query = request()
            .group_by(["/region"])
            .aggregate("mean", Aggregation::avg("/price", scale))
            .sort_desc("/values/mean")
            .limit(1);
        let mut memory = query_memory();
        let response = indexes
            .execute(&source, &query, &Limits::default(), &mut memory)
            .map_err(ReadFailure::into_query_error)
            .unwrap();
        assert_eq!(response.aggregates.len(), 1);
        memory.peak_bytes()
    };
    // Each of the eight averages at 1,000 places holds a coefficient of
    // about 2,000 digits, over 800 bytes, where scale 0 is charged the
    // decimal key allowance of 256 bytes. The scale-0 peak comes before the
    // ranking, so the difference shows only part of the larger charge.
    let (wide, narrow) = (peak(1000), peak(0));
    assert!(wide >= narrow + 8 * 300, "{wide} {narrow}");
}

#[test]
fn average_bytes_bound_every_average_coefficient() {
    use crate::exact::Exact;
    use std::str::FromStr;
    let sums = [
        "0",
        "7",
        "-7",
        "123456789012345678",
        "1e1000",
        "-1e-1000",
        "2.5",
        "1e-17",
        "99999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999",
    ];
    for text in sums {
        for small in [true, false] {
            let sum = match crate::scalar::short_parts(text) {
                Some((coefficient, scale)) if small => Exact::Small {
                    coefficient: coefficient.into(),
                    scale,
                },
                _ => Exact::Big(BigDecimal::from_str(text).unwrap()),
            };
            for count in [1u64, 3, 7, 1_000_000] {
                for scale in [0i64, 1, 2, 17, 18, 100, 500, 1000] {
                    let average = sum.average(count, scale).unwrap();
                    let (coefficient, _) = average.as_bigint_and_scale();
                    // num-bigint keeps 64-bit limbs.
                    let held = coefficient.bits().div_ceil(64) * 8;
                    assert!(
                        sum.average_bytes(scale) >= held,
                        "{text} / {count} at {scale}: {held} bytes"
                    );
                }
            }
        }
    }
}

#[test]
fn aggregate_responses_fit_the_result_byte_limit_with_their_envelope() {
    let alias = "n\"雪\\";
    let path = "/k\"名";
    let nested = "/a~1b/~0名";
    let mut rows = vec![json!({"k\"名": "雪\"\\\t\u{0001}", "a/b": {"~名": "水"}}); 12];
    rows.extend([
        json!({"k\"名": "d\\e", "a/b": {"~名": null}}),
        json!({"k\"名": null}),
        json!({}),
    ]);
    let collections = collection(
        definition(&[(path, ScalarType::String), (nested, ScalarType::String)]),
        rows,
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let query = request()
        .group_by([path])
        .aggregate(alias, Aggregation::count())
        .sort_desc(format!("/values/{alias}"));
    for (query, groups) in [
        (query.clone().limit(1), 1),
        (query.clone(), 4),
        (query.clone().filter(Filter::new().eq(nested, "水")), 1),
        (query.clone().filter(Filter::new().missing(path)), 1),
        (
            query
                .clone()
                .aggregate(alias, Aggregation::count_of(nested)),
            4,
        ),
        (
            query
                .group_by([nested])
                .aggregate("列\"\\", Aggregation::count()),
            4,
        ),
    ] {
        let response = indexes
            .execute_fixture(&collections, &query, &Limits::default())
            .unwrap();
        assert_eq!(response.aggregates.len(), groups);
        // Include the largest revision, escaped strings and inter-group commas.
        let whole = serde_json::to_vec(&QueryResponse {
            revision: u64::MAX,
            ..response.clone()
        })
        .unwrap()
        .len();
        for (max_result_bytes, fits) in [(whole, true), (whole - 1, false)] {
            let limits = Limits {
                max_result_bytes,
                ..Limits::default()
            };
            let result = indexes.execute_fixture(&collections, &query, &limits);
            match fits {
                true => assert_eq!(result.unwrap().aggregates, response.aggregates),
                false => assert_eq!(result.unwrap_err().code, ErrorCode::ResourceExhausted),
            }
        }
    }
}

#[test]
fn grouped_reports_stop_when_cancelled_and_fit_exactly_their_admitted_workspace() {
    use crate::source_test_utils::ResidentSource;
    struct Capped(u64);
    impl QueryWorkspace for Capped {
        fn ensure_peak(&mut self, total: u64) -> Result<()> {
            if total > self.0 {
                return Err(Error::new(
                    ErrorCode::ResourceExhausted,
                    "capped fixture workspace",
                ));
            }
            Ok(())
        }
    }
    let collections = collection(
        definition(&[
            ("/region", ScalarType::String),
            ("/amount", ScalarType::Number),
        ]),
        (0..600)
            .map(|i| json!({"region": format!("r{:02}", i % 60), "amount": (i * 37) % 101, "cost": i % 7}))
            .collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let source = ResidentSource {
        collection: &collections["docs"],
        indexes: &indexes,
    };
    let by_region = || request().group_by(["/region"]);
    let reports = [
        // Ranked by an exact sum: every group is held, five are finished.
        by_region()
            .aggregate("revenue", Aggregation::sum("/amount"))
            .aggregate("mean", Aggregation::avg("/amount", 2))
            .sort_desc("/values/revenue")
            .sort_asc("/group/region")
            .limit(5),
        // Ranked by rounded averages.
        by_region()
            .aggregate("mean", Aggregation::avg("/amount", 1))
            .sort_desc("/values/mean")
            .limit(5),
        // A group-ordered limit evicts groups while reading.
        by_region()
            .aggregate("revenue", Aggregation::sum("/amount"))
            .sort_desc("/group/region")
            .limit(5),
        // Scanned untyped inputs are validated in every group.
        by_region()
            .allow_scan()
            .aggregate("cost", Aggregation::sum("/cost"))
            .sort_desc("/values/cost")
            .limit(5),
        // Counts from the region postings.
        by_region()
            .aggregate("n", Aggregation::count())
            .sort_desc("/group/region")
            .limit(5),
    ];
    for report in reports {
        let expected = indexes
            .execute_fixture(&collections, &report, &Limits::default())
            .unwrap();
        assert_eq!(expected.aggregates.len(), 5, "{report:?}");
        // Every cancellation point fails the query; past the last one it
        // completes with the same groups.
        let mut checkpoints = 0;
        loop {
            let cancellation = QueryCancellation::after_checks(checkpoints);
            match indexes.execute_with_cancellation_fixture(
                &collections,
                &report,
                &Limits::default(),
                &cancellation,
            ) {
                Ok(response) => {
                    assert_eq!(response.aggregates, expected.aggregates, "{report:?}");
                    break;
                }
                Err(error) => {
                    assert_eq!(error.code, ErrorCode::ResourceExhausted, "{error:?}");
                    assert!(cancellation.is_cancelled());
                }
            }
            checkpoints += 7;
            assert!(checkpoints < 100_000, "{report:?} never completed");
        }
        // The query fits a workspace of exactly its admitted peak and fails
        // closed, with a budget error, below it.
        let mut memory = QueryMemory::new(Capped(u64::MAX), 0).unwrap();
        let response = indexes
            .execute(&source, &report, &Limits::default(), &mut memory)
            .map_err(ReadFailure::into_query_error)
            .unwrap();
        assert_eq!(response.aggregates, expected.aggregates);
        let peak = memory.peak_bytes();
        drop((response, memory));
        for cap in [0, peak / 2, peak - 1, peak] {
            let mut memory = QueryMemory::new(Capped(cap), 0).unwrap();
            let result = indexes
                .execute(&source, &report, &Limits::default(), &mut memory)
                .map_err(ReadFailure::into_query_error);
            if cap == peak {
                assert_eq!(result.unwrap().aggregates, expected.aggregates);
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.code, ErrorCode::ResourceExhausted, "{error:?}");
                assert_eq!(error.message, "capped fixture workspace", "{report:?}");
            }
        }
    }
}

#[test]
fn declared_indexes_and_explicit_scan_admission_are_enforced() {
    let collections = collection(definition(&[]), vec![json!({"n":2}), json!({"n":1})]);
    let mut query = request().filter(Filter::new().eq("/n", 1));
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::IndexRequired
    );
    query.allow_scan = true;
    assert_eq!(ids(run(&collections, &query).unwrap()), vec!["001"]);
    query.filter = Filter::new();
    query.sort = vec![Sort::asc("/n")];
    assert_eq!(ids(run(&collections, &query).unwrap()), vec!["001", "000"]);
    query.allow_scan = false;
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::IndexRequired
    );
}

#[test]
fn candidate_group_and_response_budgets_fail_closed() {
    let collections = collection(
        definition(&[("/n", ScalarType::Number)]),
        (0..8).map(|i| json!({"n":i})).collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let mut query = request();
    let mut limits = Limits {
        max_query_candidates: 4,
        ..Limits::default()
    };
    assert_eq!(
        indexes
            .execute_fixture(&collections, &query, &limits)
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
    query.filter = Filter::new().eq("/n", 1);
    assert_eq!(
        ids(indexes
            .execute_fixture(&collections, &query, &limits)
            .unwrap()),
        vec!["001"]
    );
    query.filter = Filter::new();
    limits.max_query_candidates = 10;
    limits.max_query_groups = 2;
    query.group_by = vec!["/n".into()];
    query.aggregate = BTreeMap::from([("count".into(), Aggregation::count())]);
    assert_eq!(
        indexes
            .execute_fixture(&collections, &query, &limits)
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
    query.group_by.clear();
    query.aggregate.clear();
    // A complete result without a cursor must fit in max_cursor_bytes.
    limits.max_cursor_bytes = 10;
    assert_eq!(
        indexes
            .execute_fixture(&collections, &query, &limits)
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
}

#[test]
fn a_selective_equality_bounds_a_broad_range_conjunct() {
    let collections = collection(
        definition(&[("/tenant", ScalarType::String), ("/n", ScalarType::Number)]),
        (0..8)
            .map(|i| json!({"tenant": if i == 3 { "acme" } else { "other" }, "n": i}))
            .collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let limits = Limits {
        max_query_candidates: 4,
        ..Limits::default()
    };
    // The range alone spans more keys than the budget admits.
    let mut query = request().filter(Filter::new().gte("/n", 0));
    assert_eq!(
        indexes
            .execute_fixture(&collections, &query, &limits)
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
    // After the rare equality, only its one survivor can match the range.
    query.filter = Filter::new().eq("/tenant", "acme").gte("/n", 0);
    assert_eq!(
        ids(indexes
            .execute_fixture(&collections, &query, &limits)
            .unwrap()),
        vec!["003"]
    );
}

#[test]
fn engine_owns_pagination_and_query_does_not_truncate_snapshot() {
    let collections = collection(definition(&[]), vec![json!({}), json!({}), json!({})]);
    let mut query = request().limit(1);
    let result = run(&collections, &query).unwrap();
    assert_eq!(result.rows.len(), 3);
    assert!(result.cursor.is_none());
    query.cursor = Some("untrusted-token".into());
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
    query.cursor = None;
    query.paging = Paging::Seek;
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
}

#[test]
fn json_pointer_escapes_and_invalid_pointers() {
    let collections = collection(
        definition(&[("/a~1b/~0key", ScalarType::Number)]),
        vec![json!({"a/b":{"~key":42}})],
    );
    let mut query = request()
        .filter(Filter::new().eq("/a~1b/~0key", 42))
        .select(["/a~1b/~0key"]);
    assert_eq!(
        run(&collections, &query).unwrap().rows[0].body,
        json!({"a/b":{"~key":42}})
    );
    query.select = vec!["/bad~2escape".into()];
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
}

#[test]
fn schema_202012_local_refs_and_exact_numeric_constraints() {
    let mut definition = definition(&[]);
    definition.schema = serde_json::from_str(r##"{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","$defs":{"n":{"type":"number","minimum":9007199254740993.01,"multipleOf":0.01}},"properties":{"n":{"$ref":"#/$defs/n"}},"required":["n"],"unevaluatedProperties":false}"##).unwrap();
    assert!(
        validate_document(
            &definition,
            &serde_json::from_str(r#"{"n":9007199254740993.02}"#).unwrap()
        )
        .is_ok()
    );
    assert_eq!(
        validate_document(
            &definition,
            &serde_json::from_str(r#"{"n":9007199254740993.00}"#).unwrap()
        )
        .unwrap_err()
        .code,
        ErrorCode::SchemaViolation
    );
    assert_eq!(
        validate_document(&definition, &json!({"n":1,"extra":true}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
}

#[test]
fn schemas_never_resolve_remote_or_file_resources_or_rebase_fragments() {
    for schema in [
        json!({"$ref":"https://example.invalid/secret"}),
        json!({"$ref":"file:///etc/passwd"}),
        json!({"$defs":{"hidden":{"$ref":"https://example.invalid/unused"}}}),
        json!({"$id":"https://example.invalid/rebase","$ref":"#/local"}),
        json!({"$schema":"http://json-schema.org/draft-07/schema#"}),
    ] {
        let mut definition = definition(&[]);
        definition.schema = schema;
        assert_eq!(
            validate_collection_fixture(&definition, &imbl::OrdMap::new())
                .unwrap_err()
                .code,
            ErrorCode::InvalidArgument
        );
    }
    let mut definition = definition(&[]);
    definition.schema = json!({"type":"object","properties":{"$ref":{"type":"string"},"$id":{"type":"string"}},"default":{"$ref":"literal data"}});
    validate_document(&definition, &json!({"$ref":"literal","$id":"literal"})).unwrap();
}

/// Validation runs during ordered application on every replica, where a stack
/// overflow would abort the process and repeat on replay. The schema inspection
/// permits any local reference, so termination here rests on the validator.
#[test]
fn schemas_that_refer_to_themselves_validate_without_unbounded_recursion() {
    for schema in [
        json!({"$ref": "#"}),
        json!({"type": "object", "allOf": [{"$ref": "#"}]}),
        json!({"not": {"not": {"$ref": "#"}}}),
        json!({"$defs": {"a": {"$ref": "#/$defs/b"}, "b": {"$ref": "#/$defs/a"}}, "$ref": "#/$defs/a"}),
    ] {
        let mut definition = definition(&[]);
        definition.schema = schema;
        validate_document(&definition, &json!({})).unwrap();
    }
    // Recursion through a property consumes the document and is ordinary use.
    let mut tree = definition(&[]);
    tree.schema =
        json!({"type": "object", "properties": {"child": {"$ref": "#"}, "n": {"type": "number"}}});
    validate_document(&tree, &json!({"child": {"child": {"n": 1}}})).unwrap();
    assert_eq!(
        validate_document(&tree, &json!({"child": {"child": {"n": "one"}}}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
}

#[test]
fn schemas_bound_the_number_and_compiled_size_of_their_patterns() {
    let with_patterns = |count: usize| {
        // Half as `pattern` keywords in nested locations, half as `patternProperties` keys.
        let branches: Vec<Value> = (0..count / 2)
            .map(|index| json!({"pattern": format!("^[a-z]{{2}}{index}$")}))
            .collect();
        let keyed: serde_json::Map<String, Value> = (count / 2..count)
            .map(|index| (format!("^k{index}$"), json!({"type": "string"})))
            .collect();
        let mut definition = definition(&[]);
        definition.schema = json!({
            "type": "object",
            "properties": {
                // A property may be named `pattern`; only the keyword is counted.
                "pattern": {"type": "string"},
                "code": {"allOf": branches},
            },
            "patternProperties": keyed,
        });
        definition
    };
    let accepted = with_patterns(256);
    validate_collection_fixture(&accepted, &imbl::OrdMap::new()).unwrap();
    validate_document(&accepted, &json!({"pattern": "free text", "k200": "x"})).unwrap();
    assert_eq!(
        validate_document(&accepted, &json!({"k200": 7}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    let error = validate_collection_fixture(&with_patterns(258), &imbl::OrdMap::new()).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.message, "schema has more than 256 patterns");

    // An ordinary bounded repetition compiles; one whose program would exceed
    // the per-pattern limit is rejected with its schema, not retained.
    let mut bounded = definition(&[]);
    bounded.schema =
        json!({"type": "object", "properties": {"name": {"pattern": "^[\\w.-]{1,255}$"}}});
    validate_document(&bounded, &json!({"name": "invoice-2026.pdf"})).unwrap();
    assert_eq!(
        validate_document(&bounded, &json!({"name": "no spaces"}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    let mut oversized = definition(&[]);
    oversized.schema =
        json!({"type": "object", "properties": {"name": {"pattern": "(?:\\w{100}){100}"}}});
    assert_eq!(
        validate_collection_fixture(&oversized, &imbl::OrdMap::new())
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgument
    );
}

#[test]
fn schemas_inspect_referenced_literals_before_compiling_patterns() {
    let patterns: serde_json::Map<String, Value> = (0..257)
        .map(|index| (format!("^k{index}$"), json!({"type": "string"})))
        .collect();
    let hidden = json!({"patternProperties": patterns});
    // Each of these targets is outside the usual schema-keyword traversal.
    // URI decoding must precede JSON Pointer unescaping, including UTF-8 keys.
    for schema in [
        json!({"$ref": "#/extension", "extension": hidden}),
        json!({"$ref": "#/default", "default": hidden}),
        json!({"$ref": "#/examples/0", "examples": [hidden]}),
        json!({"$dynamicRef": "#/extension", "extension": hidden}),
        json!({"dependencies": {"present": hidden}}),
        json!({"$ref": "#/extension", "extension": {"items": [hidden]}}),
        json!({"$ref": "#/extension", "extension": {"items": [], "additionalItems": hidden}}),
        json!({"$ref": "#/payload~1%E4%B8%96%E7%95%8C~0suffix", "payload/世界~suffix": hidden}),
    ] {
        let mut definition = definition(&[]);
        definition.schema = schema;
        let error = validate_collection_fixture(&definition, &imbl::OrdMap::new()).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);
        assert_eq!(error.message, "schema has more than 256 patterns");
    }
    // The same contents remain literal when no reference evaluates them.
    let mut literal = definition(&[]);
    literal.schema = json!({"type": "object", "default": hidden, "extension": hidden});
    validate_document(&literal, &json!({})).unwrap();
}

#[test]
fn schemas_apply_reference_and_draft_restrictions_to_referenced_literals() {
    for (hidden, expected) in [
        (
            json!({"$id": "https://example.invalid/rebase"}),
            "schema $id is not supported; use local $defs",
        ),
        (
            json!({"$schema": "http://json-schema.org/draft-07/schema#"}),
            "only JSON Schema Draft 2020-12 is supported",
        ),
        (
            json!({"$ref": "https://example.invalid/schema"}),
            "schemas may reference only local fragments",
        ),
        (
            json!({"$dynamicRef": "https://example.invalid/schema"}),
            "schemas may reference only local fragments",
        ),
    ] {
        let mut definition = definition(&[]);
        definition.schema = json!({"type": "object", "default": hidden});
        validate_document(&definition, &json!({})).unwrap();
        definition.schema["$ref"] = json!("#/default");
        let error = validate_collection_fixture(&definition, &imbl::OrdMap::new()).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);
        assert_eq!(error.message, expected);
    }
}

#[test]
fn schema_reference_inspection_handles_shared_targets_cycles_and_anchors() {
    let patterns: serde_json::Map<String, Value> = (0..256)
        .map(|index| (format!("^k{index}$"), json!({"type": "string"})))
        .collect();
    let mut shared = definition(&[]);
    shared.schema = json!({
        "$defs": {"shared": {"$anchor": "shared", "patternProperties": patterns}},
        "allOf": [
            {"$ref": "#/$defs/shared"},
            {"$ref": "#/$defs/shared"},
            {"$ref": "#shared"},
        ],
    });
    validate_document(&shared, &json!({"k0": "ok"})).unwrap();
    assert_eq!(
        validate_document(&shared, &json!({"k0": 1}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );

    let mut cyclic = definition(&[]);
    cyclic.schema = json!({
        "$ref": "#/left",
        "left": {"$ref": "#/right", "properties": {"n": {"type": "number"}}},
        "right": {"$ref": "#/left"},
    });
    validate_document(&cyclic, &json!({"n": 1})).unwrap();
    assert_eq!(
        validate_document(&cyclic, &json!({"n": "one"}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );

    // An anchor under an unreferenced extension is not a schema resource. It
    // must fail resolution rather than admit unchecked patterns via its name.
    let hidden_patterns: serde_json::Map<String, Value> = (0..257)
        .map(|index| (format!("^k{index}$"), json!({"type": "string"})))
        .collect();
    let mut unknown_anchor = definition(&[]);
    unknown_anchor.schema = json!({
        "$ref": "#hidden",
        "extension": {"$anchor": "hidden", "patternProperties": hidden_patterns},
    });
    let error = validate_collection_fixture(&unknown_anchor, &imbl::OrdMap::new()).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert!(
        error.message.contains("Anchor 'hidden' does not exist"),
        "{error}"
    );
}

#[test]
fn schema_local_pointers_preserve_escaping_and_reject_unresolved_targets() {
    let target = json!({"properties": {"n": {"type": "number"}}});
    for schema in [
        json!({"$ref": "#/payload~1%E4%B8%96%E7%95%8C~0suffix", "payload/世界~suffix": target}),
        json!({"$ref": "#/examples/0", "examples": [target]}),
        // Match the validator's index parsing rather than serde_json::pointer,
        // which treats a leading zero as an invalid array index.
        json!({"$ref": "#/examples/00", "examples": [target]}),
    ] {
        let mut definition = definition(&[]);
        definition.schema = schema;
        validate_document(&definition, &json!({"n": 1})).unwrap();
        assert_eq!(
            validate_document(&definition, &json!({"n": "one"}))
                .unwrap_err()
                .code,
            ErrorCode::SchemaViolation
        );
    }
    for (reference, expected) in [
        ("#/missing", "local schema pointer does not resolve"),
        ("#/examples/1", "local schema pointer does not resolve"),
        ("#/examples/no", "local schema pointer does not resolve"),
        ("#/%FF", "local schema pointer is not UTF-8"),
    ] {
        let mut definition = definition(&[]);
        definition.schema = json!({"$ref": reference, "examples": [target]});
        let error = validate_collection_fixture(&definition, &imbl::OrdMap::new()).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);
        assert_eq!(error.message, expected);
    }
}

#[test]
fn unique_indexes_are_compound_exact_and_sparse_only_for_missing() {
    let mut definition = definition(&[("/group", ScalarType::String), ("/n", ScalarType::Decimal)]);
    definition.indexes = vec![IndexDefinition {
        name: "unique_pair".into(),
        fields: vec![
            IndexField {
                path: "/group".into(),
                kind: ScalarType::String,
            },
            IndexField {
                path: "/n".into(),
                kind: ScalarType::Decimal,
            },
        ],
        unique: true,
        text: None,
    }];
    let mut collections = collection(
        definition,
        vec![
            json!({}),
            json!({}),
            json!({"group":"a","n":"1.00"}),
            json!({"group":"b","n":"1"}),
        ],
    );
    QueryIndexes::build_fixture(&collections).unwrap();
    collections.get_mut("docs").unwrap().documents.insert(
        "dup".into(),
        pending(Document {
            id: "dup".into(),
            version: 8,
            body: json!({"group":"a","n":"1"}),
        }),
    );
    assert_eq!(
        QueryIndexes::build_fixture(&collections).unwrap_err().code,
        ErrorCode::Conflict
    );
}

fn text_collection(analyzer: Analyzer, values: &[&str]) -> BTreeMap<String, CollectionState> {
    let mut definition = definition(&[("/text", ScalarType::String)]);
    definition.indexes[0].text = Some(TextIndex { analyzer });
    definition.indexes[0].name = "text".into();
    collection(
        definition,
        values.iter().map(|text| json!({"text":text})).collect(),
    )
}
fn text_query(query: &str, mode: TextMode) -> QueryRequest {
    request().search(TextSearch::new("text", query).mode(mode))
}

#[test]
fn english_terms_stem_but_prefix_uses_surface_tokens_and_phrase_has_positions() {
    let collections = text_collection(
        Analyzer::EnglishV1,
        &[
            "The runners are running swiftly",
            "swiftly running across hills",
            "We run around valleys",
            "shipping shipped ships",
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let query = |text, mode| {
        ids(indexes
            .execute_fixture(&collections, &text_query(text, mode), &Limits::default())
            .unwrap())
        .into_iter()
        .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        query("run", TextMode::Terms),
        BTreeSet::from(["000".into(), "001".into(), "002".into()])
    );
    assert_eq!(
        query("running swiftly", TextMode::Phrase),
        BTreeSet::from(["000".into()])
    );
    assert_eq!(
        query("shippi", TextMode::Prefix),
        BTreeSet::from(["003".into()])
    );
    assert!(query("swiftly runners", TextMode::Phrase).is_empty());
}

#[test]
fn unicode_nfkc_and_case_normalization_and_ranked_results() {
    let collections = text_collection(
        Analyzer::UnicodeV1,
        &[
            "ＣＡＦＥ",
            "cafe cafe cafe",
            "cafe with many unrelated ordinary words",
            "unrelated",
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let result = indexes
        .execute_fixture(
            &collections,
            &text_query("CAFE", TextMode::Terms),
            &Limits::default(),
        )
        .unwrap();
    assert_eq!(result.rows.len(), 3);
    assert!(
        result
            .rows
            .iter()
            .all(|row| row.score.is_some_and(|score| score > 0.0))
    );
    assert!(
        result
            .rows
            .windows(2)
            .all(|pair| pair[0].score >= pair[1].score)
    );
    assert!(result.rows.iter().any(|row| row.id == "000"));
}

#[test]
fn japanese_lindera_terms_phrases_and_fuzzy_typos() {
    let collections = text_collection(
        Analyzer::JapaneseV1,
        &[
            "東京都で日本語を検索します",
            "大阪で図書館へ行きます",
            "日本語のデータベース",
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let query = |text, mode| {
        ids(indexes
            .execute_fixture(&collections, &text_query(text, mode), &Limits::default())
            .unwrap())
        .into_iter()
        .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        query("日本語", TextMode::Terms),
        BTreeSet::from(["000".into(), "002".into()])
    );
    assert_eq!(
        query("日本語を検索", TextMode::Phrase),
        BTreeSet::from(["000".into()])
    );
    assert_eq!(
        query("図書官", TextMode::Fuzzy),
        BTreeSet::from(["001".into()])
    );
}

#[test]
fn fuzzy_distance_and_expansion_limits_are_enforced() {
    let collections = text_collection(
        Analyzer::UnicodeV1,
        &["kitten", "sitten", "kitchen", "puppy"],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    assert_eq!(
        ids(indexes
            .execute_fixture(
                &collections,
                &text_query("kitten", TextMode::Fuzzy),
                &Limits::default()
            )
            .unwrap()),
        vec!["000", "001"]
    );
    let mut query = text_query("kitten", TextMode::Fuzzy);
    query.search.as_mut().unwrap().distance = Some(3);
    assert_eq!(
        indexes
            .execute_fixture(&collections, &query, &Limits::default())
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgument
    );
    query.search.as_mut().unwrap().distance = Some(0);
    assert_eq!(
        ids(indexes
            .execute_fixture(&collections, &query, &Limits::default())
            .unwrap()),
        vec!["000"]
    );
    let values: Vec<String> = (0..65).map(|i| format!("prefix{i:03}")).collect();
    let collections = text_collection(
        Analyzer::UnicodeV1,
        &values.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    assert_eq!(
        run(&collections, &text_query("prefix", TextMode::Prefix))
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
}

#[test]
fn text_generation_is_immutable_and_reader_is_ready_when_published() {
    let mut collections = text_collection(Analyzer::EnglishV1, &["old contents"]);
    let old = QueryIndexes::build_fixture(&collections).unwrap();
    let old_collections = collections.clone();
    change_document(&mut collections, "000").body = json!({"text":"new contents"});
    let new = QueryIndexes::build_fixture(&collections).unwrap();
    let query = text_query("new", TextMode::Terms);
    assert!(
        old.execute_fixture(&old_collections, &query, &Limits::default())
            .unwrap()
            .rows
            .is_empty()
    );
    assert_eq!(
        ids(new
            .execute_fixture(&collections, &query, &Limits::default())
            .unwrap()),
        vec!["000"]
    );
}

#[test]
fn oversized_text_is_rejected_during_document_validation() {
    let collections = text_collection(Analyzer::EnglishV1, &[]);
    let definition = &collections["docs"].definition;
    assert_eq!(
        validate_document(definition, &json!({"text":"x".repeat(241)}))
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgument
    );
}

#[test]
fn text_planned_postings_are_bounded_even_when_intersection_has_no_hits() {
    let collections = text_collection(
        Analyzer::UnicodeV1,
        &[
            "common", "common", "common", "common", "common", "common", "common", "common",
            "common",
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let limits = Limits {
        max_query_candidates: 1,
        ..Limits::default()
    };
    assert_eq!(
        indexes
            .execute_fixture(
                &collections,
                &text_query("common missing", TextMode::Terms),
                &limits
            )
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
}

#[test]
fn invalid_queries_fail_without_hits_and_json_recursion_is_bounded() {
    let collections = collection(
        definition(&[
            ("/tags", ScalarType::StringArray),
            ("/n", ScalarType::Number),
        ]),
        vec![],
    );
    for filter in [
        Filter::new().is_in("/tags", Vec::<Value>::new()),
        Filter::new().gt("/n", Value::Null),
        Filter::new().contains("/tags", Value::Null),
        Filter::new().contains("/n", 1),
        Filter::new().gt("/n", 1).lt("/n", "z"),
        // The builder splits these into two conjuncts; the wire form may not.
        Filter {
            fields: BTreeMap::from([(
                "/n".into(),
                Condition {
                    gt: Some(1.into()),
                    gte: Some(2.into()),
                    ..Condition::default()
                },
            )]),
            ..Filter::default()
        },
        Filter::new().is_in("/n", (0..257).collect::<Vec<_>>()),
        Filter {
            fields: BTreeMap::from([("/n".into(), Condition::default())]),
            ..Filter::default()
        },
    ] {
        let query = request().filter(filter);
        assert_eq!(
            run(&collections, &query).unwrap_err().code,
            ErrorCode::InvalidArgument,
            "{query:?}"
        );
    }
    let mut query = request();
    for _ in 0..17 {
        query.filter = !query.filter;
    }
    assert_eq!(
        run(&collections, &query).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
    let mut body = json!({});
    for _ in 0..50 {
        body = json!({"next":body});
    }
    assert_eq!(
        validate_document(&definition(&[]), &body).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
}

#[test]
fn validator_cache_does_not_retain_tenant_plaintext_after_generation_drop() {
    let mut definition = definition(&[]);
    definition.schema =
        json!({"properties":{"secret":{"const":"only-this-test-schema-contains-this-secret"}}});
    let collections = collection(definition, vec![]);
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let validator = validation::compile(&collections["docs"].definition.schema).unwrap();
    let weak = std::sync::Arc::downgrade(&validator);
    drop(validator);
    assert!(weak.upgrade().is_some()); // Published generation owns the validator.
    drop(indexes);
    assert!(weak.upgrade().is_none()); // Global cache contains only a digest/Weak.
}

#[test]
fn generation_validators_survive_cache_eviction_without_recompiling_or_retaining_plaintext() {
    // More distinct schemas than the global weak cache can address. Every
    // compiled validator must remain owned only by its live generations.
    let mut previous = BTreeMap::new();
    for n in 0..70 {
        let mut definition = definition(&[("/n", ScalarType::Number)]);
        definition.name = format!("collection_{n:03}");
        definition.schema = json!({
            "type":"object", "required":["n"],
            "properties":{"n":{"const":n}}
        });
        previous.extend(collection(definition, vec![json!({"n":n})]));
    }
    let indexes = QueryIndexes::build_fixture(&previous).unwrap();
    let validators: Vec<_> = indexes
        .collections
        .values()
        .map(|value| Arc::downgrade(&value.validator))
        .collect();
    let compiled = validation::compilation_count();
    let mut next = previous.clone();
    let mut changed = BTreeMap::new();
    for (n, (name, value)) in next.iter_mut().enumerate() {
        let body = json!({"n":n,"updated":true});
        indexes.validate_document(&value.definition, &body).unwrap();
        assert_eq!(
            indexes
                .validate_document(&value.definition, &json!({"n":n+1}))
                .unwrap_err()
                .code,
            ErrorCode::SchemaViolation
        );
        value.documents.insert(
            "000".into(),
            pending(Document {
                id: "000".into(),
                version: 8,
                body,
            }),
        );
        changed.insert(name.clone(), BTreeSet::from(["000".into()]));
    }
    let updated = indexes.update_fixture(&previous, &next, &changed).unwrap();
    for value in next.values() {
        updated
            .validate_document(
                &value.definition,
                &pending_document(&value.documents["000"]).body,
            )
            .unwrap();
    }
    assert_eq!(
        validation::compilation_count(),
        compiled,
        "document checks and index updates must reuse every generation-owned schema"
    );
    drop(indexes);
    assert!(validators.iter().all(|value| value.upgrade().is_some()));
    drop(updated);
    assert!(validators.iter().all(|value| value.upgrade().is_none()));
}

#[test]
fn generation_validator_never_substitutes_for_changed_or_foreign_schema() {
    let mut original = definition(&[]);
    original.schema = json!({"type":"object","required":["n"],"properties":{"n":{"const":7}}});
    let previous = collection(original.clone(), vec![json!({"n":7})]);
    let indexes = QueryIndexes::build_fixture(&previous).unwrap();
    let mut replacement = original.clone();
    replacement.schema = json!({"type":"object","required":["n"],"properties":{"n":{"const":9}}});
    assert_eq!(
        indexes
            .validate_document(&replacement, &json!({"n":7}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    indexes
        .validate_document(&replacement, &json!({"n":9}))
        .unwrap();
    replacement.name = "foreign".into();
    assert_eq!(
        indexes
            .validate_document(&replacement, &json!({"n":7}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    indexes
        .validate_document(&replacement, &json!({"n":9}))
        .unwrap();
    replacement.name = "docs".into();
    let next = collection(replacement, vec![json!({"n":9})]);
    let updated = indexes
        .update_fixture(
            &previous,
            &next,
            &BTreeMap::from([("docs".into(), BTreeSet::from(["000".into()]))]),
        )
        .unwrap();
    assert_eq!(
        updated
            .validate_document(&next["docs"].definition, &json!({"n":7}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    indexes
        .validate_document(&original, &json!({"n":7}))
        .unwrap();
}

#[test]
fn generation_validator_preserves_document_shape_typed_index_and_text_limits() {
    let previous = text_collection(Analyzer::EnglishV1, &["bounded text"]);
    let indexes = QueryIndexes::build_fixture(&previous).unwrap();
    let definition = &previous["docs"].definition;
    assert_eq!(
        indexes
            .validate_document(definition, &json!([]))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    assert_eq!(
        indexes
            .validate_document(definition, &json!({"text":123}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    assert_eq!(
        indexes
            .validate_document(definition, &json!({"text":"x".repeat(241)}))
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgument
    );
    let mut deeply_nested = json!({});
    for _ in 0..50 {
        deeply_nested = json!({"next":deeply_nested});
    }
    assert_eq!(
        indexes
            .validate_document(definition, &deeply_nested)
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgument
    );
    let mut changed_index = (**definition).clone();
    changed_index.indexes[0].fields[0].kind = ScalarType::Number;
    assert_eq!(
        indexes
            .validate_document(&changed_index, &json!({"text":"bounded text"}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    indexes
        .validate_document(definition, &json!({"text":"bounded text"}))
        .unwrap();
}

#[test]
fn incremental_postings_match_rebuild_and_share_unchanged_roots() {
    let mut previous = collection(
        definition(&[("/n", ScalarType::Number), ("/tag", ScalarType::String)]),
        (0..10_000).map(|i| json!({"n":i,"tag":"common"})).collect(),
    );
    let mut unrelated = previous["docs"].clone();
    std::sync::Arc::make_mut(&mut unrelated.definition).name = "untouched".into();
    previous.insert("untouched".into(), unrelated);
    let old = QueryIndexes::build_fixture(&previous).unwrap();
    let mut next = previous.clone();
    let documents = &mut next.get_mut("docs").unwrap().documents;
    pending_document_mut(documents.get_mut("001").unwrap()).body["n"] = json!(10001);
    documents.remove("002");
    documents.insert(
        "new".into(),
        pending(Document {
            id: "new".into(),
            version: 8,
            body: json!({"n":-1,"tag":"common"}),
        }),
    );
    let changed = BTreeMap::from([(
        "docs".into(),
        BTreeSet::from(["001".into(), "002".into(), "new".into()]),
    )]);
    let updated = old.update_fixture(&previous, &next, &changed).unwrap();
    assert!(Arc::ptr_eq(
        &old.collections["untouched"],
        &updated.collections["untouched"]
    ));
    let rebuilt = QueryIndexes::build_fixture(&next).unwrap();
    for n in [-1, 1, 2, 9999, 10001] {
        let query = request().filter(Filter::new().eq("/n", n));
        assert_eq!(
            updated
                .execute_fixture(&next, &query, &Limits::default())
                .unwrap(),
            rebuilt
                .execute_fixture(&next, &query, &Limits::default())
                .unwrap()
        );
    }
    let query = request().filter(Filter::new().eq("/n", 1));
    assert_eq!(
        ids(old
            .execute_fixture(&previous, &query, &Limits::default())
            .unwrap()),
        vec!["001"]
    );

    let mut fields_only = previous.clone();
    change_document(&mut fields_only, "001").body["n"] = json!(12345);
    let changed = BTreeMap::from([("docs".into(), BTreeSet::from(["001".into()]))]);
    let fields_only = old
        .update_fixture(&previous, &fields_only, &changed)
        .unwrap();
    assert!(
        old.collections["docs"]
            .structured
            .ids
            .ptr_eq(&fields_only.collections["docs"].structured.ids)
    );
    assert!(
        old.collections["docs"].structured.fields["/tag"]
            .entries
            .ptr_eq(&fields_only.collections["docs"].structured.fields["/tag"].entries)
    );
}

#[test]
fn incremental_text_updates_reuse_index_and_preserve_every_old_snapshot() {
    let mut previous = text_collection(
        Analyzer::EnglishV1,
        &["first apple", "second pear", "third peach"],
    );
    let old = QueryIndexes::build_fixture(&previous).unwrap();
    let mut next = previous.clone();
    change_document(&mut next, "000").body = json!({"text":"fresh banana"});
    next.get_mut("docs").unwrap().documents.remove("001");
    next.get_mut("docs").unwrap().documents.insert(
        "added".into(),
        pending(Document {
            id: "added".into(),
            version: 8,
            body: json!({"text":"ripe banana"}),
        }),
    );
    let changed = BTreeMap::from([(
        "docs".into(),
        BTreeSet::from(["000".into(), "001".into(), "added".into()]),
    )]);
    let mut updated = old.update_fixture(&previous, &next, &changed).unwrap();
    let rebuilt = QueryIndexes::build_fixture(&next).unwrap();
    for text in ["apple", "pear", "peach", "banana"] {
        let query = text_query(text, TextMode::Terms);
        let normalize = |result: QueryResponse| ids(result).into_iter().collect::<BTreeSet<_>>();
        assert_eq!(
            normalize(
                updated
                    .execute_fixture(&next, &query, &Limits::default())
                    .unwrap()
            ),
            normalize(
                rebuilt
                    .execute_fixture(&next, &query, &Limits::default())
                    .unwrap()
            )
        );
    }
    assert_eq!(
        ids(old
            .execute_fixture(
                &previous,
                &text_query("apple", TextMode::Terms),
                &Limits::default()
            )
            .unwrap()),
        vec!["000"]
    );
    assert_eq!(
        ids(old
            .execute_fixture(
                &previous,
                &text_query("pear", TextMode::Terms),
                &Limits::default()
            )
            .unwrap()),
        vec!["001"]
    );
    assert!(
        old.execute_fixture(
            &previous,
            &text_query("banana", TextMode::Terms),
            &Limits::default()
        )
        .unwrap()
        .rows
        .is_empty()
    );

    // Successive commits/merges keep old readers usable and don't accumulate a
    // logical document for every update of the same external id.
    let mut retained = Vec::new();
    previous = next;
    for i in 0..12 {
        let mut next = previous.clone();
        change_document(&mut next, "000").body = json!({"text":format!("replacement{i} banana")});
        let changed = BTreeMap::from([("docs".into(), BTreeSet::from(["000".into()]))]);
        let current = updated.update_fixture(&previous, &next, &changed).unwrap();
        retained.push((updated, previous));
        updated = current;
        previous = next;
    }
    assert_eq!(
        updated
            .execute_fixture(
                &previous,
                &text_query("banana", TextMode::Terms),
                &Limits::default()
            )
            .unwrap()
            .rows
            .len(),
        2
    );
    for (i, (snapshot, documents)) in retained.iter().enumerate().skip(1) {
        assert_eq!(
            ids(snapshot
                .execute_fixture(
                    documents,
                    &text_query(&format!("replacement{}", i - 1), TextMode::Terms),
                    &Limits::default()
                )
                .unwrap()),
            vec!["000"]
        );
    }
}

#[test]
fn unrelated_document_fields_reuse_text_reader_and_definition_change_rebuilds() {
    let previous = text_collection(Analyzer::EnglishV1, &["first apple"]);
    let old = QueryIndexes::build_fixture(&previous).unwrap();
    let mut next = previous.clone();
    change_document(&mut next, "000").body["unindexed"] = json!(123);
    let changed = BTreeMap::from([("docs".into(), BTreeSet::from(["000".into()]))]);
    let updated = old.update_fixture(&previous, &next, &changed).unwrap();
    assert!(Arc::ptr_eq(
        old.collections["docs"].text.as_ref().unwrap(),
        updated.collections["docs"].text.as_ref().unwrap()
    ));
    let mut replacement = next.clone();
    std::sync::Arc::make_mut(&mut replacement.get_mut("docs").unwrap().definition).indexes[0]
        .text
        .as_mut()
        .unwrap()
        .analyzer = Analyzer::UnicodeV1;
    let replaced = updated
        .update_fixture(&next, &replacement, &BTreeMap::new())
        .unwrap();
    assert!(!Arc::ptr_eq(
        updated.collections["docs"].text.as_ref().unwrap(),
        replaced.collections["docs"].text.as_ref().unwrap()
    ));
    assert_eq!(
        ids(replaced
            .execute_fixture(
                &replacement,
                &text_query("apple", TextMode::Terms),
                &Limits::default()
            )
            .unwrap()),
        vec!["000"]
    );
}

#[test]
fn incremental_unique_indexes_allow_atomic_swaps_and_reject_conflicts() {
    let mut definition = definition(&[("/n", ScalarType::Decimal)]);
    definition.indexes[0].unique = true;
    let previous = collection(
        definition,
        vec![json!({"n":"1"}), json!({"n":"2"}), json!({})],
    );
    let old = QueryIndexes::build_fixture(&previous).unwrap();
    let mut next = previous.clone();
    change_document(&mut next, "000").body["n"] = json!("2.00");
    change_document(&mut next, "001").body["n"] = json!("1");
    let changed = BTreeMap::from([("docs".into(), BTreeSet::from(["000".into(), "001".into()]))]);
    old.validate_unique_changes_fixture(&previous, &next, &changed)
        .unwrap();
    let updated = old.update_fixture(&previous, &next, &changed).unwrap();
    let mut conflict = next.clone();
    change_document(&mut conflict, "002").body = json!({"n":"1.0"});
    let changed = BTreeMap::from([("docs".into(), BTreeSet::from(["002".into()]))]);
    assert_eq!(
        updated
            .validate_unique_changes_fixture(&next, &conflict, &changed)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert_eq!(
        updated
            .update_fixture(&next, &conflict, &changed)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
}

#[test]
fn text_writer_rejects_stale_branches_without_damaging_published_reader() {
    let previous = text_collection(Analyzer::UnicodeV1, &["old"]);
    let old = QueryIndexes::build_fixture(&previous).unwrap();
    let mut next = previous.clone();
    change_document(&mut next, "000").body = json!({"text":"new"});
    let changed = BTreeMap::from([("docs".into(), BTreeSet::from(["000".into()]))]);
    let updated = old.update_fixture(&previous, &next, &changed).unwrap();
    assert_eq!(
        old.update_fixture(&previous, &next, &changed)
            .unwrap_err()
            .code,
        ErrorCode::Unavailable
    );
    assert_eq!(
        ids(updated
            .execute_fixture(
                &next,
                &text_query("new", TextMode::Terms),
                &Limits::default()
            )
            .unwrap()),
        vec!["000"]
    );
    assert_eq!(
        ids(old
            .execute_fixture(
                &previous,
                &text_query("old", TextMode::Terms),
                &Limits::default()
            )
            .unwrap()),
        vec!["000"]
    );
}

#[test]
fn cooperative_cancellation_discards_partial_index_scan_sort_and_select_results() {
    let collections = collection(
        definition(&[("/n", ScalarType::Number)]),
        (0..512).map(|n| json!({"n":n,"body":"payload"})).collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    for filter in [
        Filter::new(),
        Filter::new().missing("/missing"),
        Filter::new().gte("/n", 0),
    ] {
        let query = request()
            .filter(filter)
            .allow_scan()
            .sort_desc("/n")
            .select(["/body"]);
        for checkpoints in [0, 50, 500, 1000, 2000] {
            let cancellation = QueryCancellation::after_checks(checkpoints);
            let result = indexes.execute_with_cancellation_fixture(
                &collections,
                &query,
                &Limits::default(),
                &cancellation,
            );
            assert_eq!(result.unwrap_err().code, ErrorCode::ResourceExhausted);
            assert!(cancellation.is_cancelled());
        }
        assert_eq!(
            indexes
                .execute_fixture(&collections, &query, &Limits::default())
                .unwrap()
                .rows
                .len(),
            512
        );
    }
}

#[test]
fn cooperative_cancellation_stops_text_postings_and_term_expansion() {
    let collections = text_collection(Analyzer::UnicodeV1, &vec!["prefix searchable word"; 512]);
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    for mode in [
        TextMode::Terms,
        TextMode::Phrase,
        TextMode::Prefix,
        TextMode::Fuzzy,
    ] {
        let query = text_query("prefix", mode);
        let cancellation = QueryCancellation::after_checks(100);
        assert_eq!(
            indexes
                .execute_with_cancellation_fixture(
                    &collections,
                    &query,
                    &Limits::default(),
                    &cancellation
                )
                .unwrap_err()
                .code,
            ErrorCode::ResourceExhausted
        );
        assert!(cancellation.is_cancelled());
    }
}

fn change_document<'a>(
    collections: &'a mut BTreeMap<String, CollectionState>,
    id: &str,
) -> &'a mut Document {
    pending_document_mut(
        collections
            .get_mut("docs")
            .unwrap()
            .documents
            .get_mut(id)
            .unwrap(),
    )
}

#[test]
fn shared_document_representation_preserves_snapshot_bytes_and_historical_values() {
    let body: Value = serde_json::from_str(
        r#"{"exact":123456789012345678901234567890.00001,"nested":[null,{"k":"v"}]}"#,
    )
    .unwrap();
    let old = collection(
        definition(&[]),
        vec![body.clone(), json!({"other":"untouched"})],
    );
    // A plain ordered representation of the canonical fields checks canonical
    // map ordering and Arc dereferencing independently of persistent maps.
    #[derive(serde::Serialize)]
    struct OwnedRepresentation<'a> {
        definition: &'a CollectionDefinition,
        data_epoch: u64,
        documents: BTreeMap<&'a String, &'a Document>,
        archived_documents: BTreeMap<&'a String, &'a ArchivedDocument>,
        archived_document_bytes: usize,
    }
    let expected = OwnedRepresentation {
        definition: &old["docs"].definition,
        data_epoch: old["docs"].data_epoch,
        documents: old["docs"]
            .documents
            .iter()
            .map(|(id, doc)| (id, pending_document(doc)))
            .collect(),
        archived_documents: old["docs"]
            .archived_documents
            .iter()
            .map(|(id, document)| (id, document.as_ref()))
            .collect(),
        archived_document_bytes: old["docs"].archived_document_bytes,
    };
    let encoded = serde_json::to_vec(&old["docs"]).unwrap();
    assert_eq!(encoded, serde_json::to_vec(&expected).unwrap());
    let recovered: CollectionState = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(serde_json::to_vec(&recovered).unwrap(), encoded);
    assert_eq!(pending_document(&recovered.documents["000"]).body, body);

    let mut next = old.clone();
    assert!(Arc::ptr_eq(
        &old["docs"].documents["000"],
        &next["docs"].documents["000"]
    ));
    assert!(
        Arc::get_mut(
            next.get_mut("docs")
                .unwrap()
                .documents
                .get_mut("000")
                .unwrap()
        )
        .is_none()
    );
    change_document(&mut next, "000").body = json!({"new":true});
    assert_eq!(pending_document(&old["docs"].documents["000"]).body, body);
    assert!(!Arc::ptr_eq(
        &old["docs"].documents["000"],
        &next["docs"].documents["000"]
    ));
    assert!(Arc::ptr_eq(
        &old["docs"].documents["001"],
        &next["docs"].documents["001"]
    ));
}

#[test]
fn pages_copy_only_their_rows_and_enforce_the_byte_bound() {
    use crate::source_test_utils::{ResidentSource, query_memory};
    // The third document alone exceeds a 1000-byte page.
    let collections = collection(
        definition(&[("/n", ScalarType::Number)]),
        [10, 10, 5000, 10, 10]
            .iter()
            .enumerate()
            .map(|(n, bytes)| json!({"n": n, "x": "y".repeat(*bytes)}))
            .collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let docs = &collections["docs"];
    let source = ResidentSource {
        collection: docs,
        indexes: &indexes,
    };
    let page = |request: &QueryRequest, rows: usize, bytes: usize| {
        let (response, remaining) = indexes
            .execute_page(
                &source,
                request,
                &Limits::default(),
                PageBound { rows, bytes },
                &QueryCancellation::default(),
                &mut query_memory(),
                |remaining, _| Ok((remaining.map(|(id, _)| id.to_owned()).collect(), 0)),
            )
            .map_err(ReadFailure::into_query_error)
            .unwrap();
        (ids(response), remaining)
    };
    let strings = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
    let unlimited = usize::MAX;
    assert_eq!(
        page(&request(), 2, unlimited),
        (strings(&["000", "001"]), strings(&["002", "003", "004"]))
    );
    assert_eq!(
        page(&request(), 100, unlimited),
        (strings(&["000", "001", "002", "003", "004"]), vec![])
    );
    // The large third row ends the first page early.
    assert_eq!(
        page(&request(), 100, 1000),
        (strings(&["000", "001"]), strings(&["002", "003", "004"]))
    );
    let sorted = request().sort_desc("/n");
    assert_eq!(
        page(&sorted, 2, unlimited),
        (strings(&["004", "003"]), strings(&["002", "001", "000"]))
    );
    // Continuations enforce the same bound even for their first row, so an
    // oversized document cannot bypass the configured response limit.
    let mut memory = query_memory();
    let error = copy_page(
        ["002", "003", "004"]
            .iter()
            .map(|id| (pending_document(&docs.documents[*id]), None)),
        &[],
        PageBound {
            rows: 100,
            bytes: 1000,
        },
        &QueryCancellation::default(),
        &mut memory,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::ResourceExhausted);
    assert_eq!(memory.live_bytes(), 0);
    let next = |from: &[&str], select: &[String], rows: usize, bytes: usize| {
        copy_page(
            from.iter()
                .map(|id| (pending_document(&docs.documents[*id]), None)),
            select,
            PageBound { rows, bytes },
            &QueryCancellation::default(),
            &mut query_memory(),
        )
        .unwrap()
    };
    assert_eq!(next(&["003", "004"], &[], 100, 1000).len(), 2);
    assert_eq!(next(&["003", "004"], &[], 1, 1000).len(), 1);
    // Bounds apply to the selected fields that the page actually returns.
    let rows = next(&["002", "003", "004"], &["/n".into()], 100, 1000);
    assert_eq!(
        rows.iter().map(|row| row.body.clone()).collect::<Vec<_>>(),
        [json!({"n": 2}), json!({"n": 3}), json!({"n": 4})]
    );
    // The byte bound includes the envelope and a cursor-sized token.
    let response = QueryResponse {
        revision: u64::MAX,
        rows: ["000", "001"]
            .iter()
            .map(|id| {
                let document = pending_document(&docs.documents[*id]);
                QueryRow {
                    id: document.id.clone(),
                    version: document.version,
                    body: document.body.clone(),
                    score: None,
                }
            })
            .collect(),
        aggregates: vec![],
        cursor: Some("00000000-0000-0000-0000-000000000000".into()),
    };
    assert!(serde_json::to_vec(&response).unwrap().len() <= 1000);
}

#[test]
fn negations_are_bounded_by_their_complement_not_the_collection() {
    // Eight documents against a four-candidate budget.
    let collections = collection(
        definition(&[("/n", ScalarType::Number)]),
        (0..8).map(|i| json!({"n":i})).collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let limits = Limits {
        max_query_candidates: 4,
        ..Limits::default()
    };
    let execute = |query: &QueryRequest| indexes.execute_fixture(&collections, query, &limits);
    // The canonical never-matching filter matches nothing at any size.
    let none = request().filter(Filter::or(Vec::<Filter>::new()));
    assert!(ids(execute(&none).unwrap()).is_empty());
    assert_eq!(
        execute(&none.aggregate("n", Aggregation::count()))
            .unwrap()
            .aggregates,
        vec![json!({"group":{},"values":{"n":0}})]
    );
    // A complement within the budget is admitted, as `exists: false` is.
    for filter in [
        !Filter::new().lt("/n", 4),
        Filter::new().not_in("/n", [0, 1, 2, 3]),
    ] {
        assert_eq!(
            ids(execute(&request().filter(filter)).unwrap()),
            vec!["004", "005", "006", "007"]
        );
    }
    // A complement beyond it still fails closed.
    assert_eq!(
        execute(&request().filter(Filter::new().ne("/n", 0)))
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
}

#[test]
fn resident_or_applies_candidate_limit_to_distinct_ids() {
    let collections = collection(
        definition(&[("/tags", ScalarType::StringArray)]),
        vec![
            json!({"tags":["small", "large"]}),
            json!({"tags":["small"]}),
            json!({"tags":["large"]}),
            json!({"tags":["large"]}),
            json!({"tags":["large"]}),
            json!({"tags":[]}),
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let execute = |tags: &[&str], cap| {
        let filter = Filter::or(tags.iter().map(|tag| Filter::new().contains("/tags", *tag)));
        let limits = Limits {
            max_query_candidates: cap,
            ..Limits::default()
        };
        indexes.execute_fixture(&collections, &request().filter(filter), &limits)
    };
    assert!(ids(execute(&["absent", "absent"], 0).unwrap()).is_empty());
    for tags in [
        ["absent", "small", "small", "large"],
        ["large", "large", "absent", "small"],
    ] {
        assert_eq!(
            ids(execute(&tags, 5).unwrap()),
            ["000", "001", "002", "003", "004"]
        );
        // Each posting fits four slots, their union requires five.
        assert_eq!(
            execute(&tags, 4).unwrap_err().code,
            ErrorCode::ResourceExhausted
        );
    }
}

#[test]
fn repeated_membership_values_charge_their_posting_once() {
    // Three of eight documents match, against a four-candidate budget.
    let collections = collection(
        definition(&[("/n", ScalarType::Number), ("/s", ScalarType::String)]),
        (0..8)
            .map(|i| json!({"n": i % 3, "s": if i % 3 == 0 { "open" } else { "closed" }}))
            .collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let limits = Limits {
        max_query_candidates: 4,
        ..Limits::default()
    };
    let zero: Value = serde_json::from_str("0e5").unwrap();
    // Equal values, including decimal spellings that normalize alike, select
    // one posting. Adding it once per spelling would exceed the budget.
    for filter in [
        Filter::new().is_in("/s", ["open", "open"]),
        Filter::new().is_in("/n", [json!(0), json!(0.0), zero]),
    ] {
        assert_eq!(
            ids(indexes
                .execute_fixture(&collections, &request().filter(filter), &limits)
                .unwrap()),
            vec!["000", "003", "006"]
        );
    }
}

#[test]
fn counting_a_declared_array_field_counts_its_present_values() {
    let collections = collection(
        definition(&[("/tags", ScalarType::StringArray)]),
        vec![
            json!({}),
            json!({"tags":null}),
            json!({"tags":[]}),
            json!({"tags":["x","y"]}),
        ],
    );
    let counted = request().aggregate("tagged", Aggregation::count_of("/tags"));
    assert_eq!(
        run(&collections, &counted).unwrap().aggregates,
        vec![json!({"group":{},"values":{"tagged":2}})]
    );
    // Arithmetic and grouping still require scalar fields.
    for query in [
        request().aggregate("sum", Aggregation::sum("/tags")),
        request()
            .group_by(["/tags"])
            .aggregate("n", Aggregation::count()),
    ] {
        assert_eq!(
            run(&collections, &query).unwrap_err().code,
            ErrorCode::InvalidArgument
        );
    }
}

#[test]
fn aggregate_group_keys_are_admitted_and_bounded_by_the_response() {
    use crate::source_test_utils::{ResidentSource, query_memory};
    // Eight distinct 4 KiB group keys on an unindexed field.
    let keys: Vec<String> = (0..8)
        .map(|i| format!("{i}{}", "k".repeat(4 << 10)))
        .collect();
    let mut bodies: Vec<Value> = keys.iter().map(|key| json!({"key":key})).collect();
    let query = request()
        .allow_scan()
        .group_by(["/key"])
        .aggregate("n", Aggregation::count());
    let collections = collection(definition(&[]), bodies.clone());
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let source = ResidentSource {
        collection: &collections["docs"],
        indexes: &indexes,
    };
    let limits = Limits::default();
    let mut memory = query_memory();
    let response = indexes
        .execute(&source, &query, &limits, &mut memory)
        .map_err(ReadFailure::into_query_error)
        .unwrap();
    assert_eq!(response.aggregates.len(), 8);
    // Each retained key copy is admitted beyond the provisional allowance.
    let mut admitted = query_workspace_estimate(&limits, &query).unwrap();
    for key in &keys {
        admitted += allocation::string_clone_bytes(key).unwrap();
    }
    assert!(memory.peak_bytes() >= admitted);
    // Every group returns its key, so grouping stops once the keys alone
    // exceed the response: the unreadable last row is never reached.
    bodies.push(json!({"key":{"not":"a scalar"}}));
    let collections = collection(definition(&[]), bodies);
    let limits = Limits {
        max_result_bytes: 10_000,
        ..Limits::default()
    };
    assert_eq!(
        QueryIndexes::build_fixture(&collections)
            .unwrap()
            .execute_fixture(&collections, &query, &limits)
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
}

#[test]
fn fuzzy_terms_build_one_automaton_shared_by_every_field() {
    let mut definition = definition(&[]);
    definition.indexes = vec![IndexDefinition {
        name: "text".into(),
        fields: ["/title", "/body"]
            .into_iter()
            .map(|path| IndexField {
                path: path.into(),
                kind: ScalarType::String,
            })
            .collect(),
        unique: false,
        text: Some(TextIndex {
            analyzer: Analyzer::UnicodeV1,
        }),
    }];
    let collections = collection(
        definition,
        vec![
            json!({"title":"kitten puppy","body":"other"}),
            json!({"title":"other","body":"sitten puppy"}),
            json!({"title":"kitten","body":"puppy"}),
        ],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let built = search::automaton_count();
    let result = indexes
        .execute_fixture(
            &collections,
            &text_query("kitten puppy", TextMode::Fuzzy),
            &Limits::default(),
        )
        .unwrap();
    // One field must hold every term: the third document splits them.
    assert_eq!(
        ids(result).into_iter().collect::<BTreeSet<_>>(),
        BTreeSet::from(["000".into(), "001".into()])
    );
    // Two terms over two fields: one automaton per term, from cached builders.
    assert_eq!(search::automaton_count(), built + 2);
    assert!(std::ptr::eq(
        search::levenshtein_builder(2).unwrap(),
        search::levenshtein_builder(2).unwrap()
    ));
    assert!(search::levenshtein_builder(3).is_err());
}

#[test]
fn schema_resolution_hashes_the_original_json_and_enforces_the_encoded_size() {
    use sha2::{Digest, Sha256};

    let mut definition = definition(&[]);
    definition.schema = json!({"type":"object","description":"Kasumi\n雪\""});
    let encoded = serde_json::to_vec(&definition.schema).unwrap();
    let digest = validation::DigestedSchema::new(&definition.schema).unwrap();
    assert_eq!(digest.sha256, <[u8; 32]>::from(Sha256::digest(encoded)));

    let indexes = QueryIndexes::default();
    let overhead = serde_json::to_vec(&json!({"description":""}))
        .unwrap()
        .len();
    definition.schema = json!({"description":"a".repeat(256 * 1024 - overhead)});
    let before = validation::schema_digest_count();
    indexes.schema_validator(&definition).unwrap();
    assert_eq!(validation::schema_digest_count(), before + 1);

    // One escaped newline occupies two wire bytes. The source string alone
    // fits, but the serialized schema exceeds the limit by one byte.
    definition.schema =
        json!({"description":format!("{}\n", "a".repeat(256 * 1024 - overhead - 1))});
    let error = indexes.schema_validator(&definition).err().unwrap();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.message, "schema exceeds 256 KiB");
}

#[test]
fn one_schema_resolution_validates_a_run_of_documents() {
    let collections = collection(
        definition(&[("/n", ScalarType::Number)]),
        vec![json!({"n":1})],
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let definition = &collections["docs"].definition;
    let (digests, compiled) = (
        validation::schema_digest_count(),
        validation::compilation_count(),
    );
    let validator = indexes.schema_validator(definition).unwrap();
    for n in 0..16 {
        validator
            .validate_document(definition, &json!({"n":n}))
            .unwrap();
    }
    assert_eq!(
        validator
            .validate_document(definition, &json!({"n":"one"}))
            .unwrap_err()
            .code,
        ErrorCode::SchemaViolation
    );
    // One schema digest for the whole run, reusing the generation's validator.
    assert_eq!(validation::schema_digest_count(), digests + 1);
    assert_eq!(validation::compilation_count(), compiled);
    let mut foreign = (**definition).clone();
    foreign.name = "foreign".into();
    assert_eq!(
        validator
            .validate_document(&foreign, &json!({"n":1}))
            .unwrap_err()
            .code,
        ErrorCode::Corruption
    );
}

#[test]
fn selective_equality_checks_range_survivors_and_preserves_index_only_planning() {
    use crate::source_test_utils::{ResidentSource, query_memory};
    let collections = collection(
        definition(&[("/n", ScalarType::Number), ("/tag", ScalarType::String)]),
        (0..1000)
            .map(|i| json!({"n":i,"tag":if i == 500 { "selected" } else { "other" }}))
            .collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let source = ResidentSource {
        collection: &collections["docs"],
        indexes: &indexes,
    };
    let query = request().filter(
        Filter::new()
            .eq("/tag", "selected")
            .gte("/n", 0)
            .lt("/n", 999),
    );
    let filter = structured::plan(&query.filter).unwrap();
    let tree = &indexes.collections["docs"].structured;
    let before = structured::prepared_leaves_for_test();
    let matched = tree
        .candidates(
            &source,
            &filter,
            &tree.ids,
            true,
            false,
            true,
            10,
            &QueryCancellation::default(),
            &mut crate::source_test_utils::query_memory(),
        )
        .unwrap();
    assert_eq!(
        matched.iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        ["500"]
    );
    // The one prepared range is evaluated on the one equality survivor.
    assert_eq!(structured::prepared_leaves_for_test() - before, 1);
    let before = structured::prepared_leaves_for_test();
    let mut memory = query_memory();
    let indexed = indexes
        .indexed_candidate_ids(
            &source,
            &query,
            &Limits::default(),
            &QueryCancellation::default(),
            &mut memory,
        )
        .unwrap();
    assert_eq!(indexed, ["500"]);
    assert_eq!(structured::prepared_leaves_for_test(), before);
    // A source loan must carry the requested live ID even when it would be
    // filtered out before the output stage's defensive identity check.
    let mut corrupt = collections["docs"].clone();
    let document =
        crate::source_test_utils::pending_document_mut(corrupt.documents.get_mut("500").unwrap());
    document.id = "foreign".into();
    document.body = json!({"n":-1,"tag":"selected"});
    let corrupt_source = ResidentSource {
        collection: &corrupt,
        indexes: &indexes,
    };
    assert_eq!(
        tree.candidates(
            &corrupt_source,
            &filter,
            &tree.ids,
            true,
            false,
            true,
            10,
            &QueryCancellation::default(),
            &mut crate::source_test_utils::query_memory(),
        )
        .unwrap_err()
        .into_query_error()
        .code,
        ErrorCode::Corruption
    );
    for field in ["/n", "/tag"] {
        let mut scanned = query.clone();
        scanned.allow_scan = true;
        scanned.filter = Filter::or([
            Filter::new().eq(field, serde_json::Value::Null),
            !Filter::new().exists(field),
        ]);
        assert!(
            indexes
                .execute_fixture(&collections, &scanned, &Limits::default())
                .unwrap()
                .rows
                .is_empty()
        );
    }
}

#[test]
fn schema_only_replacement_shares_structured_owners_and_checks_changed_rows() {
    let mut def = definition(&[("/key", ScalarType::String), ("/n", ScalarType::Number)]);
    let second = def.indexes[1].fields[0].clone();
    def.indexes[0].fields.push(second);
    def.indexes[0].unique = true;
    let previous = collection(
        def,
        vec![json!({"key":"a","n":1}), json!({"key":"b","n":1})],
    );
    let indexes = QueryIndexes::build_fixture(&previous).unwrap();
    let mut next = previous.clone();
    Arc::make_mut(&mut next.get_mut("docs").unwrap().definition).schema =
        json!({"type":"object","required":["key"]});
    let replaced = indexes
        .update_fixture(&previous, &next, &BTreeMap::new())
        .unwrap();
    let old = &indexes.collections["docs"].structured;
    let new = &replaced.collections["docs"].structured;
    assert!(old.ids.ptr_eq(&new.ids), "rebuilt unchanged logical IDs");
    assert!(
        old.fields["/key"]
            .entries
            .ptr_eq(&new.fields["/key"].entries)
    );
    assert!(
        old.unique["i0"]
            .entries
            .as_ref()
            .unwrap()
            .ptr_eq(new.unique["i0"].entries.as_ref().unwrap())
    );
    assert_ne!(
        indexes.collections["docs"].definition_sha256,
        replaced.collections["docs"].definition_sha256
    );
    Arc::make_mut(&mut next.get_mut("docs").unwrap().definition).schema =
        json!({"type":"object","required":["missing"]});
    assert!(
        indexes
            .update_fixture(&previous, &next, &BTreeMap::new())
            .is_err()
    );

    Arc::make_mut(&mut next.get_mut("docs").unwrap().definition).schema =
        json!({"type":"object","required":["key"]});
    change_document(&mut next, "001").body["key"] = json!("a");
    assert_eq!(
        indexes
            .update_fixture(&previous, &next, &BTreeMap::new())
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    change_document(&mut next, "001").body["key"] = json!("c");
    let moved = indexes
        .update_fixture(&previous, &next, &BTreeMap::new())
        .unwrap();
    let find = request().filter(Filter::new().eq("/key", "c"));
    assert_eq!(
        ids(moved
            .execute_fixture(&next, &find, &Limits::default())
            .unwrap()),
        ["001"]
    );
}
