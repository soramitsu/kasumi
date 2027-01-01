use super::*;
use crate::source_test_utils::pending;
use crate::source_test_utils::{FixtureQueries, query_memory};
use std::cell::{Cell, RefCell};

#[derive(Debug)]
struct Marker(Arc<()>);
impl std::fmt::Display for Marker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("original source failure")
    }
}
impl std::error::Error for Marker {}

/// Bodies are decoded into one local allocation per loan, never retained in
/// the source or returned behind Arc. The only long-lived body copies are the
/// fixture's encoded input and the query's bounded final output.
struct LoanSource {
    definition: CollectionDefinition,
    indexes: QueryIndexes,
    encoded: BTreeMap<String, String>,
    owners: [Box<u8>; 2],
    owner: Cell<usize>,
    switch_after_first: bool,
    calls: Cell<usize>,
    callbacks: Cell<usize>,
    active: Cell<bool>,
    cancel_after_read: bool,
    cancel_after_loan: bool,
    missing_output: bool,
    fail_at: usize,
    failure: Arc<()>,
    archived: bool,
    field_postings: Vec<Vec<&'static str>>,
    check_posting: fn(usize, FieldPredicate<'_>),
    primary_ids: Option<Vec<String>>,
    fail_primary: bool,
    expected: RefCell<Vec<Option<u64>>>,
    loan_ids: Option<RefCell<Vec<String>>>,
}
impl LoanSource {
    fn new() -> Self {
        let definition: CollectionDefinition = serde_json::from_value(serde_json::json!({
            "name":"docs", "schema":{"type":"object"}, "write_mode":"mutable", "retention_class":"operational", "strict_read_audit":false, "indexes":[]
        })).unwrap();
        let documents: imbl::OrdMap<String, Arc<DocumentSlot>> = (0..3)
            .map(|n| {
                let id = format!("d{n}");
                (
                    id.clone(),
                    pending(Document {
                        id,
                        version: 7,
                        body: serde_json::json!({"order":2-n,"group":"g","n":n}),
                    }),
                )
            })
            .collect();
        let encoded = documents
            .iter()
            .map(|(id, doc)| (id.clone(), serde_json::to_string(doc).unwrap()))
            .collect();
        let collection = CollectionState {
            definition: definition.clone().into(),
            data_epoch: 7,
            documents,
            archived_documents: Default::default(),
            archived_document_bytes: 0,
        };
        let indexes =
            QueryIndexes::build_fixture(&BTreeMap::from([("docs".to_owned(), collection)]))
                .unwrap();
        Self {
            definition,
            indexes,
            encoded,
            owners: [Box::new(1), Box::new(2)],
            owner: Cell::new(0),
            switch_after_first: false,
            calls: Cell::new(0),
            callbacks: Cell::new(0),
            active: Cell::new(false),
            cancel_after_read: false,
            cancel_after_loan: false,
            missing_output: false,
            fail_at: usize::MAX,
            failure: Arc::new(()),
            archived: false,
            field_postings: Vec::new(),
            check_posting: |_, predicate| {
                assert!(matches!(predicate, FieldPredicate::Exists(true)))
            },
            primary_ids: None,
            fail_primary: false,
            expected: RefCell::new(vec![]),
            loan_ids: None,
        }
    }
    fn query(&self) -> QueryRequest {
        serde_json::from_value(serde_json::json!({"collection":"docs","allow_scan":true,"limit":1}))
            .unwrap()
    }

    fn set_body(&mut self, body: Value) {
        // The fixture has no field indexes. Replacing the encoded bodies keeps
        // its maintained ID root and exact document versions unchanged.
        for encoded in self.encoded.values_mut() {
            let mut document: Document = serde_json::from_str(encoded).unwrap();
            document.body = body.clone();
            *encoded = serde_json::to_string(&document).unwrap();
        }
    }
}

fn grouped_count_fixture() -> (LoanSource, QueryRequest) {
    use serde_json::json;

    let mut source = LoanSource::new();
    source.definition.indexes = serde_json::from_value(json!([
        {"name":"bucket","fields":[{"path":"/bucket","kind":"number"}]},
        {"name":"group","fields":[{"path":"/group","kind":"number"}]},
    ]))
    .unwrap();
    // Buckets zero and three are uniform. Bucket one changes group twice. Most later
    // groups are distinct, making a scan of the grouping dictionary costly.
    source.encoded = (0..256)
        .map(|i| {
            let group = match i {
                0..4 => 0,
                4 | 5 | 7 | 10 => 1,
                6 => 2,
                12..16 => 3,
                _ => i,
            };
            let id = format!("d{i:03}");
            // Buckets four through seven interleave in document ID order.
            let bucket = if (16..32).contains(&i) {
                4 + i % 4
            } else {
                i / 4
            };
            let mut body = json!({"bucket":bucket});
            if i != 9 {
                body["group"] = if i == 8 { Value::Null } else { json!(group) };
            }
            let doc = json!({"id":id,"version":7,"body":body});
            (id, doc.to_string())
        })
        .collect();
    source.indexes = QueryIndexes::build([document_source::BoundSource::new(&source)]).unwrap();
    let request = QueryRequest::new("docs")
        .group_by(["/group"])
        .aggregate("n", Aggregation::count())
        .aggregate("rows", Aggregation::count())
        .sort_desc("/values/n");
    (source, request)
}

fn counted_query(
    source: &LoanSource,
    request: &QueryRequest,
    limits: &Limits,
) -> ReadResult<QueryResponse, Marker> {
    source.calls.set(0);
    source
        .indexes
        .execute(source, request, limits, &mut query_memory())
}

#[test]
fn grouped_counts_read_seeds_and_verify_the_remaining_filter_posting() {
    let (mut source, request) = grouped_count_fixture();
    let equal = request.clone().filter(Filter::new().eq("/bucket", 0));
    let range = request
        .clone()
        .filter(Filter::new().gte("/bucket", 0).lt("/bucket", 2));
    // All four groups in bucket two differ. Probing resumes in bucket three
    // and its four IDs need only one document read.
    let recovered = request.filter(Filter::new().gte("/bucket", 2).lt("/bucket", 4));
    let limits = Limits::default();
    for (request, seeds, documents) in [(&equal, 1, 4), (&range, 4, 8), (&recovered, 5, 8)] {
        let actual = counted_query(&source, request, &limits).unwrap();
        assert_eq!(source.calls.get(), seeds);
        group_counts::FORCE.set(Some(group_counts::Force::Documents));
        let oracle = counted_query(&source, request, &limits);
        group_counts::FORCE.set(None);
        assert_eq!(actual, oracle.unwrap());
        assert_eq!(source.calls.get(), documents);
    }
    let tight = Limits {
        max_query_groups: 2,
        ..limits.clone()
    };
    assert!(matches!(
        counted_query(&source, &range.clone().limit(1), &tight),
        Err(ReadFailure::Query(error)) if error.message == "query group budget exceeded"
    ));

    source.fail_at = 2;
    assert!(matches!(
        counted_query(&source, &range, &limits),
        Err(ReadFailure::Source(marker)) if Arc::ptr_eq(&source.failure, &marker.0)
    ));
}

#[test]
fn grouped_narrow_range_keeps_fractional_keys_and_endpoint_inclusion() {
    let (mut source, request) = grouped_count_fixture();
    let mut row: Value = serde_json::from_str(&source.encoded["d004"]).unwrap();
    row["body"]["bucket"] = serde_json::json!(0.5);
    source.encoded.insert("d004".into(), row.to_string());
    source.indexes = QueryIndexes::build([document_source::BoundSource::new(&source)]).unwrap();
    for (filter, rows) in [
        (Filter::new().gte("/bucket", 0).lt("/bucket", 1), 5),
        (Filter::new().gt("/bucket", 0).lt("/bucket", 1), 1),
        (Filter::new().gt("/bucket", 0).lte("/bucket", 1), 4),
        (Filter::new().gte("/bucket", 1).lt("/bucket", 2), 3),
        (Filter::new().gt("/bucket", 1).lt("/bucket", 2), 0),
        (Filter::new().gte("/bucket", 0).lt("/bucket", 5), 20),
    ] {
        let query = request.clone().filter(filter).limit(5);
        let limits = Limits {
            max_query_candidates: rows,
            ..Limits::default()
        };
        let actual = counted_query(&source, &query, &limits).unwrap();
        group_counts::FORCE.set(Some(group_counts::Force::Documents));
        let oracle = counted_query(&source, &query, &limits);
        group_counts::FORCE.set(None);
        assert_eq!(actual, oracle.unwrap());
        assert_eq!(source.calls.get(), rows);
    }
}

#[test]
fn grouped_range_runs_preserve_cap_precedence_and_seed_loan_order() {
    let (mut source, request) = grouped_count_fixture();
    source.loan_ids = Some(RefCell::default());
    let query = request
        .clone()
        .filter(Filter::new().gte("/bucket", 0).lt("/bucket", 2));
    let mut limits = Limits {
        max_query_candidates: 7,
        ..Limits::default()
    };
    source.fail_at = 2;
    assert!(matches!(
        counted_query(&source, &query, &limits),
        Err(ReadFailure::Query(error)) if error.message == "query candidate budget exceeded"
    ));
    assert_eq!(source.calls.get(), 0);

    limits.max_query_candidates = 8;
    assert!(matches!(
        counted_query(&source, &query, &limits),
        Err(ReadFailure::Source(marker)) if Arc::ptr_eq(&source.failure, &marker.0)
    ));
    assert_eq!(
        source.loan_ids.as_ref().unwrap().borrow().as_slice(),
        ["d000", "d004"]
    );

    source.fail_at = usize::MAX;
    let one = request.filter(Filter::new().gte("/bucket", 0).lt("/bucket", 1));
    // Each range should stay on its filter posting, even a one-key range.
    for (request, cap, expected_groups, expected_loans) in [
        (&query, 8, 3, &["d000", "d004", "d006", "d007"][..]),
        (&one, 4, 1, &["d000"][..]),
    ] {
        source.loan_ids.as_ref().unwrap().borrow_mut().clear();
        let filter = structured::plan(&request.filter).unwrap();
        let order = GroupOrder::new(request).unwrap();
        let aggregates: Vec<_> = request.aggregate.values().collect();
        let groups = collect_groups(
            &source,
            request,
            &order,
            &source.indexes.collections["docs"].structured,
            |_| panic!("clustered scalar range requested the candidate union"),
            0,
            Some(&filter),
            &aggregates,
            &[Some(ScalarType::Number)],
            &[None, None],
            &Limits {
                max_query_candidates: cap,
                ..limits.clone()
            },
            &QueryCancellation::default(),
            &mut query_memory(),
        )
        .unwrap();
        assert_eq!(groups.len(), expected_groups);
        assert_eq!(
            source.loan_ids.as_ref().unwrap().borrow().as_slice(),
            expected_loans
        );
    }
    let single = counted_query(&source, &one, &limits).unwrap();
    assert_eq!(
        single.aggregates,
        [serde_json::json!({"group":{"group":0},"values":{"n":4,"rows":4}})]
    );
    source.loan_ids.as_ref().unwrap().borrow_mut().clear();
    source.archived = true;
    assert!(matches!(
        counted_query(&source, &query, &limits),
        Err(ReadFailure::Query(error)) if error.code == ErrorCode::Unavailable
    ));
    assert_eq!(
        source.loan_ids.as_ref().unwrap().borrow().as_slice(),
        ["d000"]
    );
}

#[test]
fn mixed_resident_range_borrows_the_page_only_with_candidate_storage() {
    let (mut source, request) = grouped_count_fixture();
    source.loan_ids = Some(RefCell::default());
    let query = request.filter(Filter::new().gte("/bucket", 4).lt("/bucket", 8));
    let tree = &source.indexes.collections["docs"].structured;
    let filter = structured::plan(&query.filter).unwrap();
    let order = GroupOrder::new(&query).unwrap();
    let aggregates: Vec<_> = query.aggregate.values().collect();
    let token = QueryCancellation::default();
    let limits = Limits {
        max_query_candidates: 16,
        ..Limits::default()
    };
    let result = collect_groups(
        &source,
        &query,
        &order,
        tree,
        |memory| {
            assert_eq!(
                source.loan_ids.as_ref().unwrap().borrow().as_slice(),
                [
                    "d016", "d020", "d024", "d028", "d017", "d021", "d025", "d029",
                ]
            );
            let memory_before = (memory.live_bytes(), memory.peak_bytes());
            let ids = tree.candidates(
                &source, &filter, &tree.ids, true, false, false, 16, &token, memory,
            )?;
            assert_eq!((memory.live_bytes(), memory.peak_bytes()), memory_before);
            Ok(ids)
        },
        0,
        Some(&filter),
        &aggregates,
        &[Some(ScalarType::Number)],
        &[None, None],
        &limits,
        &token,
        &mut query_memory(),
    )
    .unwrap();
    assert_eq!(result.len(), 16);
    assert_eq!(source.calls.get(), 16);
    let expected = source.loan_ids.as_ref().unwrap().borrow().clone();
    let mut memory = query_memory();
    let prepaid = workspace::candidate_storage(&limits).unwrap();
    memory.reserve(prepaid).unwrap();
    source.loan_ids.as_ref().unwrap().borrow_mut().clear();
    let sorted = collect_groups(
        &source,
        &query,
        &order,
        tree,
        |_| panic!("prepaid mixed page unexpectedly requested the union"),
        prepaid,
        Some(&filter),
        &aggregates,
        &[Some(ScalarType::Number)],
        &[None, None],
        &limits,
        &token,
        &mut memory,
    )
    .unwrap();
    assert_eq!(result.len(), sorted.len());
    assert_eq!(expected, *source.loan_ids.as_ref().unwrap().borrow());
}

#[test]
fn grouped_counts_classify_disjoint_in_postings_without_building_the_union() {
    use serde_json::json;

    let (mut source, request) = grouped_count_fixture();
    source.encoded = (0..48 * 64)
        .map(|i| {
            let bucket = i % 48;
            let rank = i / 48;
            let group = if rank < 13 + bucket {
                1
            } else if rank < 45 {
                2
            } else {
                3
            };
            let id = format!("d{i:09}");
            let row = json!({"id":id,"version":7,"body":{"bucket":bucket,"group":group}});
            (id, row.to_string())
        })
        .collect();
    source.indexes = QueryIndexes::build([document_source::BoundSource::new(&source)]).unwrap();
    // Exercise disjoint-posting classification without the resident pair summary.
    Arc::make_mut(source.indexes.collections.get_mut("docs").unwrap())
        .structured
        .joint = None;
    let request = request
        .filter(Filter::new().is_in("/bucket", [json!(3), json!(1), json!(1.0), json!(999)]));
    let limits = Limits {
        max_query_candidates: 128,
        ..Limits::default()
    };

    let actual = counted_query(&source, &request, &limits).unwrap();
    assert_eq!(source.calls.get(), 0);
    let expected = [(2, 60), (3, 38), (1, 30)]
        .map(|(g, n)| json!({"group":{"group":g},"values":{"n":n,"rows":n}}));
    assert_eq!(actual.aggregates.as_slice(), &expected);
    group_counts::FORCE.set(Some(group_counts::Force::Documents));
    let oracle = counted_query(&source, &request, &limits);
    group_counts::FORCE.set(None);
    assert_eq!(actual, oracle.unwrap());
    assert_eq!(source.calls.get(), 128);

    // The ordinary grouped-postings plan also avoids body loans. Verify at
    // the common executor entry that this IN path skips the union itself.
    let filter = structured::plan(&request.filter).unwrap();
    let order = GroupOrder::new(&request).unwrap();
    let aggregates: Vec<_> = request.aggregate.values().collect();
    let groups = collect_groups(
        &source,
        &request,
        &order,
        &source.indexes.collections["docs"].structured,
        |_| panic!("disjoint scalar IN requested the candidate union"),
        0,
        Some(&filter),
        &aggregates,
        &[Some(ScalarType::Number)],
        &[None, None],
        &limits,
        &QueryCancellation::default(),
        &mut query_memory(),
    )
    .unwrap();
    assert_eq!(groups.len(), 3);

    let under = Limits {
        max_query_candidates: 127,
        ..limits.clone()
    };
    assert!(matches!(
        counted_query(&source, &request, &under),
        Err(ReadFailure::Query(error)) if error.message == "query candidate budget exceeded"
    ));
    assert_eq!(source.calls.get(), 0);

    let mut memory = query_memory();
    let cancelled = source.indexes.execute_with_cancellation(
        &source,
        &request,
        &limits,
        &QueryCancellation::after_checks(32),
        &mut memory,
    );
    assert!(
        matches!(cancelled, Err(ReadFailure::Query(error)) if error.message == "query work cancelled")
    );
    assert_eq!(memory.live_bytes(), 0);
    assert_eq!(source.calls.get(), 0);
}

#[test]
fn grouped_counts_replay_two_full_posting_pages_and_a_partial_page() {
    use serde_json::json;

    let (mut source, request) = grouped_count_fixture();
    source.encoded = (0..5120)
        .map(|i| {
            let id = format!("d{i:04}");
            let bucket = i / 2;
            let row = json!({"id":id,"version":7,"body":{"bucket":bucket,"group":bucket}});
            (id, row.to_string())
        })
        .collect();
    source.indexes = QueryIndexes::build([document_source::BoundSource::new(&source)]).unwrap();
    let request = request.filter(Filter::new().gte("/bucket", 19).lt("/bucket", 276));
    let limits = Limits {
        max_query_candidates: 514,
        ..Limits::default()
    };
    let actual = counted_query(&source, &request, &limits).unwrap();
    assert_eq!(actual.aggregates.len(), 257);
    assert_eq!(source.calls.get(), 257);
    group_counts::FORCE.set(Some(group_counts::Force::Documents));
    let oracle = counted_query(&source, &request, &limits);
    group_counts::FORCE.set(None);
    assert_eq!(actual, oracle.unwrap());
    assert_eq!(source.calls.get(), 514);

    // The third page ends after one posting. The scalar range certifies all
    // 514 IDs without constructing its union, including that final pair.
    let filter = structured::plan(&request.filter).unwrap();
    let order = GroupOrder::new(&request).unwrap();
    let aggregates: Vec<_> = request.aggregate.values().collect();
    let groups = collect_groups(
        &source,
        &request,
        &order,
        &source.indexes.collections["docs"].structured,
        |_| panic!("multi-page scalar range requested the candidate union"),
        0,
        Some(&filter),
        &aggregates,
        &[Some(ScalarType::Number)],
        &[None, None],
        &limits,
        &QueryCancellation::default(),
        &mut query_memory(),
    )
    .unwrap();
    assert_eq!(groups.len(), 257);

    let tight = Limits {
        max_query_candidates: 513,
        ..limits
    };
    assert!(matches!(
        counted_query(&source, &request, &tight),
        Err(ReadFailure::Query(error)) if error.message == "query candidate budget exceeded"
    ));
    assert_eq!(source.calls.get(), 0);

    // Cancel during the coverage check, after it has passed the first page.
    let mut memory = query_memory();
    let error = source.indexes.collections["docs"]
        .structured
        .group_postings(
            &filter,
            514,
            &QueryCancellation::after_checks(192),
            &mut memory,
        )
        .err()
        .unwrap();
    assert_eq!(error.message, "query work cancelled");
    assert_eq!(memory.live_bytes(), 0);
}

#[test]
fn grouped_counts_resume_mixed_buckets_in_id_order_without_repeating_loans() {
    let (mut source, request) = grouped_count_fixture();
    source.loan_ids = Some(RefCell::default());
    let request = request.filter(Filter::new().gte("/bucket", 4).lt("/bucket", 8));
    let limits = Limits::default();
    let actual = counted_query(&source, &request, &limits).unwrap();
    let expected = [
        16, 20, 24, 28, 17, 21, 25, 29, 18, 19, 22, 23, 26, 27, 30, 31,
    ]
    .map(|i| format!("d{i:03}"));
    assert_eq!(*source.loan_ids.as_ref().unwrap().borrow(), expected);
    group_counts::FORCE.set(Some(group_counts::Force::Documents));
    let oracle = counted_query(&source, &request, &limits);
    group_counts::FORCE.set(None);
    assert_eq!(actual, oracle.unwrap());

    source.fail_at = 9;
    assert!(matches!(
        counted_query(&source, &request, &limits),
        Err(ReadFailure::Source(marker)) if Arc::ptr_eq(&source.failure, &marker.0)
    ));
}

#[test]
fn grouped_counts_with_a_fixed_indexed_key_use_the_filtered_cardinality() {
    use serde_json::json;

    let (source, request) = grouped_count_fixture();
    let limits = Limits::default();
    for (value, bucket, count) in [(json!(1), 1, 3), (Value::Null, 2, 1), (json!(0), 1, 0)] {
        let filter = Filter::new()
            .eq("/group", value.clone())
            .eq("/bucket", bucket);
        let query = request.clone().filter(filter);
        let response = counted_query(&source, &query, &limits).unwrap();
        assert_eq!(source.calls.get(), 0);
        let expected = if count == 0 {
            vec![]
        } else {
            vec![json!({"group":{"group":value},"values":{"n":count,"rows":count}})]
        };
        assert_eq!(response.aggregates, expected);
        group_counts::FORCE.set(Some(group_counts::Force::Documents));
        let oracle = counted_query(&source, &query, &limits);
        group_counts::FORCE.set(None);
        assert_eq!(response, oracle.unwrap());
        assert_eq!(source.calls.get(), count);
    }
    let tight = Limits {
        max_query_groups: 0,
        ..limits
    };
    let query = request.filter(Filter::new().eq("/group", 0));
    assert!(matches!(
        counted_query(&source, &query, &tight),
        Err(ReadFailure::Query(error)) if error.message == "query group budget exceeded"
    ));
    assert_eq!(source.calls.get(), 0);
}

#[test]
fn unfiltered_candidate_ids_use_only_bounded_selected_headers() {
    let mut source = LoanSource::new();
    let expected: Vec<_> = (0..70).map(|i| format!("selected-{i:03}")).collect();
    source.primary_ids = Some(expected.clone());
    let request = QueryRequest::new("docs");
    let cancellation = QueryCancellation::default();
    let mut limits = Limits::default();
    let mut memory = query_memory();
    let selected = source
        .indexes
        .indexed_candidate_ids(&source, &request, &limits, &cancellation, &mut memory)
        .unwrap();
    assert_eq!(selected, expected);
    assert_eq!(source.calls.get(), 0);
    limits.max_query_candidates = 69;
    let mut memory = query_memory();
    assert!(
        matches!(source.indexes.indexed_candidate_ids(&source, &request, &limits, &cancellation, &mut memory),
        Err(ReadFailure::Query(error)) if error.code == ErrorCode::ResourceExhausted)
    );
    assert_eq!(memory.live_bytes(), 0);
    source.primary_ids.as_mut().unwrap().swap(32, 33);
    assert!(
        matches!(source.indexes.indexed_candidate_ids(&source, &request, &limits, &cancellation, &mut memory),
        Err(ReadFailure::Query(error)) if error.code == ErrorCode::Corruption)
    );
    assert_eq!(memory.live_bytes(), 0);
}

#[test]
fn stored_range_and_missing_are_authoritative_for_their_selected_generation() {
    let (mut source, _) = grouped_count_fixture();
    source.field_postings = vec![
        vec!["external-a", "external-b", "external-c"],
        vec!["external-b", "external-c", "external-d"],
    ];
    source.check_posting = |field, predicate| {
        assert!(matches!(
            (field, predicate),
            (0, FieldPredicate::Range { .. }) | (1, FieldPredicate::Exists(false))
        ))
    };
    let query = QueryRequest::new("docs")
        .filter(
            Filter::new()
                .gte("/bucket", 0)
                .lt("/bucket", 1)
                .missing("/group"),
        )
        .aggregate("n", Aggregation::count());
    let response = counted_query(&source, &query, &Limits::default()).unwrap();
    assert_eq!(
        response.aggregates,
        [serde_json::json!({"group":{},"values":{"n":2}})]
    );
    assert_eq!(source.calls.get(), 0);
}

#[test]
fn compound_postings_use_selected_ids_and_release_partial_results() {
    let mut source = LoanSource::new();
    source.field_postings = vec![vec!["a", "b"], vec!["b", "c", "d", "e"], vec!["b", "f"]];
    // Only the field layout is resident. No resident posting contains these IDs.
    let index = structured::Structured {
        joint: None,
        fields: ["/a", "/b", "/c", "/unavailable"]
            .into_iter()
            .map(|path| {
                (
                    path.to_owned(),
                    structured::FieldIndex {
                        kind: ScalarType::String,
                        share_strings: false,
                        max_posting_len: 1,
                        equal_pairs: 0,
                        entries: Default::default(),
                        present: Default::default(),
                    },
                )
            })
            .collect(),
        ids: Default::default(),
        unique: Default::default(),
    };
    let exists = |path| Filter::new().exists(path);
    let intersection = exists("/a").and(exists("/b"));
    let union = Filter::or([intersection.clone(), exists("/c")]);
    let cancellation = QueryCancellation::default();
    for (filter, expected) in [(intersection, vec!["b"]), (union, vec!["b", "f"])] {
        let mut memory = query_memory();
        let ids = index
            .stored_posting(
                &source,
                &structured::plan(&filter).unwrap(),
                2,
                &cancellation,
                &mut memory,
            )
            .unwrap()
            .unwrap();
        assert_eq!(ids.iter().map(AsRef::as_ref).collect::<Vec<_>>(), expected);
        assert!(memory.live_bytes() > 0);
    }
    let mut memory = query_memory();
    let partial = Filter::or([exists("/a"), exists("/unavailable")]);
    assert!(
        index
            .stored_posting(
                &source,
                &structured::plan(&partial).unwrap(),
                2,
                &cancellation,
                &mut memory
            )
            .unwrap()
            .is_none()
    );
    assert_eq!(memory.live_bytes(), 0);
    let oversized = Filter::or([exists("/a"), exists("/c")]);
    assert!(
        matches!(index.stored_posting(&source, &structured::plan(&oversized).unwrap(), 2, &cancellation, &mut memory),
        Err(ReadFailure::Query(error)) if error.code == ErrorCode::ResourceExhausted)
    );
    assert_eq!(memory.live_bytes(), 0);
    assert_eq!(source.calls.get(), 0);
}

struct Loan<'a>(&'a Cell<bool>);
impl Drop for Loan<'_> {
    fn drop(&mut self) {
        assert!(self.0.replace(false));
    }
}

struct LimitedWorkspace(u64);

#[test]
fn cursor_source_copies_only_the_requested_page_with_one_exact_version_loan() {
    let mut source = LoanSource::new();
    source.fail_at = 2;
    let mut memory = query_memory();
    let page = copy_page_from_source(
        &source,
        [("d0", 7, None), ("d1", 7, None), ("d2", 7, None)].into_iter(),
        &[],
        PageBound {
            rows: 1,
            bytes: 1 << 20,
        },
        &QueryCancellation::default(),
        &mut memory,
    )
    .unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].id, "d0");
    assert_eq!(
        source.calls.get(),
        1,
        "later cursor rows must remain undecoded"
    );
    assert_eq!(&*source.expected.borrow(), &[Some(7)]);
    assert!(!source.active.get());
}

#[test]
fn cursor_source_failure_retains_original_error_and_releases_partial_page() {
    let mut source = LoanSource::new();
    source.fail_at = 2;
    let mut memory = query_memory();
    let error = copy_page_from_source(
        &source,
        [("d0", 7, None), ("d1", 7, None)].into_iter(),
        &[],
        PageBound {
            rows: 2,
            bytes: 1 << 20,
        },
        &QueryCancellation::default(),
        &mut memory,
    )
    .unwrap_err();
    let ReadFailure::Source(error) = error else {
        panic!("original source failure required");
    };
    assert!(Arc::ptr_eq(&error.0, &source.failure));
    assert_eq!(memory.live_bytes(), 0);
    assert!(!source.active.get());
}

#[test]
fn cursor_source_rejects_stale_versions_and_changed_generation() {
    let mut source = LoanSource::new();
    let bound = PageBound {
        rows: 2,
        bytes: 1 << 20,
    };
    let error = copy_page_from_source(
        &source,
        [("d0", 8, None)].into_iter(),
        &[],
        bound,
        &QueryCancellation::default(),
        &mut query_memory(),
    )
    .unwrap_err();
    assert!(matches!(error, ReadFailure::Query(error) if error.code == ErrorCode::Corruption));
    source.calls.set(0);
    source.switch_after_first = true;
    let error = copy_page_from_source(
        &source,
        [("d0", 7, None), ("d1", 7, None)].into_iter(),
        &[],
        bound,
        &QueryCancellation::default(),
        &mut query_memory(),
    )
    .unwrap_err();
    assert!(matches!(error, ReadFailure::Query(error) if error.code == ErrorCode::Corruption));
    assert_eq!(source.calls.get(), 1);
    assert!(!source.active.get());
}
impl QueryWorkspace for LimitedWorkspace {
    fn ensure_peak(&mut self, total: u64) -> Result<()> {
        if total > self.0 {
            return Err(Error::new(
                ErrorCode::ResourceExhausted,
                "fixture workspace exhausted",
            ));
        }
        Ok(())
    }
}

#[test]
fn workspace_denial_keeps_prior_typed_output_as_the_next_query_baseline() {
    let source = LoanSource::new();
    let query = source.query();
    let limits = Limits::default();
    let mut pilot = query_memory();
    let response = source
        .indexes
        .execute(&source, &query, &limits, &mut pilot)
        .unwrap();
    let allowance = pilot.peak_bytes();
    drop(response);
    let mut memory = QueryMemory::new(LimitedWorkspace(allowance), 0).unwrap();
    let first = source
        .indexes
        .execute(&source, &query, &limits, &mut memory)
        .unwrap();
    let retained = memory.live_bytes();
    assert!(retained > 0);
    assert_eq!(
        retained,
        query_response_clone_bytes(&first, 0..first.rows.len()).unwrap()
    );
    assert_eq!(memory.peak_bytes(), allowance);
    assert!(matches!(
        source
            .indexes
            .execute(&source, &query, &limits, &mut memory),
        Err(ReadFailure::Query(Error {
            code: ErrorCode::ResourceExhausted,
            ..
        }))
    ));
    assert_eq!(
        (memory.live_bytes(), memory.peak_bytes()),
        (retained, allowance)
    );
    assert_eq!(first.rows.len(), 3);
    drop(first);
    memory.release(retained).unwrap();
    assert_eq!(memory.live_bytes(), 0);
}

#[test]
fn long_string_sort_key_is_admitted_even_when_projection_is_tiny() {
    let mut source = LoanSource::new();
    source.set_body(serde_json::json!({ "sort": "x".repeat(64 << 10), "tiny": true }));
    let query: QueryRequest = serde_json::from_value(serde_json::json!({
        "collection": "docs", "allow_scan": true, "limit": 1,
        "sort": ["/sort"], "select": ["/tiny"]
    }))
    .unwrap();
    let limits = Limits {
        max_query_candidates: 3,
        max_query_groups: 0,
        max_result_bytes: 2048,
        ..Limits::default()
    };
    let mut memory = QueryMemory::new(LimitedWorkspace(16 << 10), 0).unwrap();
    assert!(matches!(
        source
            .indexes
            .execute(&source, &query, &limits, &mut memory),
        Err(ReadFailure::Query(Error {
            code: ErrorCode::ResourceExhausted,
            ..
        }))
    ));
    // The first borrowed source loan can decode its own body, but copying its
    // large sort string is denied before any selected row or output is built.
    assert_eq!(source.calls.get(), 1);
    assert_eq!(&*source.expected.borrow(), &[None]);
    assert!(!source.active.get());
    assert_eq!(memory.live_bytes(), 0);
    assert!(memory.peak_bytes() > 0 && memory.peak_bytes() <= 16 << 10);
}

#[test]
fn many_small_json_members_require_owned_nodes_before_the_row_clone() {
    let mut source = LoanSource::new();
    source.set_body(Value::Object(
        (0..200)
            .map(|n| (format!("k{n}"), Value::Bool(true)))
            .collect(),
    ));
    let query = source.query();
    let limits = Limits {
        max_query_candidates: 3,
        max_query_groups: 0,
        max_result_bytes: 16 << 10,
        ..Limits::default()
    };
    let mut memory = QueryMemory::new(LimitedWorkspace(64 << 10), 0).unwrap();
    assert!(matches!(
        source
            .indexes
            .execute(&source, &query, &limits, &mut memory),
        Err(ReadFailure::Query(Error {
            code: ErrorCode::ResourceExhausted,
            ..
        }))
    ));
    // The first loan cannot copy its object, even though every row fits the
    // configured wire-byte budget; no later document is read.
    assert_eq!(&*source.expected.borrow(), &[None]);
    assert!(!source.active.get());
    assert_eq!(memory.live_bytes(), 0);
}

#[test]
fn nested_select_retains_its_complete_owned_clone_and_rejects_overlaps() {
    let mut source = LoanSource::new();
    source.set_body(serde_json::json!({ "nested": { "text": "x".repeat(8192), "other": 1 } }));
    let mut query = source.query();
    query.select = vec!["/nested/text".into()];
    let limits = Limits {
        max_query_candidates: 3,
        max_query_groups: 0,
        ..Limits::default()
    };
    let mut memory = query_memory();
    let response = source
        .indexes
        .execute(&source, &query, &limits, &mut memory)
        .unwrap();
    assert_eq!(
        memory.live_bytes(),
        query_response_clone_bytes(&response, 0..response.rows.len()).unwrap()
    );
    assert!(memory.live_bytes() > 3 * 8192);
    assert_eq!(
        response.rows[0].body,
        serde_json::json!({"nested": {"text": "x".repeat(8192)}})
    );
    drop(response);
    query.select.push("/nested".into());
    let mut denied = query_memory();
    assert!(matches!(
        source
            .indexes
            .execute(&source, &query, &limits, &mut denied),
        Err(ReadFailure::Query(Error {
            code: ErrorCode::InvalidArgument,
            ..
        }))
    ));
    assert_eq!(source.calls.get(), 3);
}

#[test]
fn candidate_id_output_retains_only_its_admitted_vector_and_string_backing() {
    let source = LoanSource::new();
    let query = source.query();
    let limits = Limits {
        max_query_candidates: 100,
        ..Limits::default()
    };
    let mut memory = query_memory();
    let ids = source
        .indexes
        .indexed_candidate_ids(
            &source,
            &query,
            &limits,
            &QueryCancellation::default(),
            &mut memory,
        )
        .unwrap();
    let expected = ids
        .iter()
        .try_fold(
            allocation::vec_bytes::<String>(ids.len()).unwrap(),
            |bytes, id| allocation::add(bytes, allocation::string_clone_bytes(id)?),
        )
        .unwrap();
    assert_eq!(ids, ["d0", "d1", "d2"]);
    assert_eq!(memory.live_bytes(), expected);
    assert!(memory.peak_bytes() > expected + 128 * 100);
    assert_eq!(source.calls.get(), 0);
    drop(ids);
    memory.release(expected).unwrap();
    assert_eq!(memory.live_bytes(), 0);
}

#[test]
fn indexed_planning_requires_explicit_admission_before_candidate_allocation() {
    let source = LoanSource::new();
    let mut query = source.query();
    query.allow_scan = false;
    let limits = Limits::default();
    let mut memory = QueryMemory::new(LimitedWorkspace(0), 0).unwrap();
    assert!(matches!(
        source.indexes.indexed_candidate_ids(
            &source,
            &query,
            &limits,
            &QueryCancellation::default(),
            &mut memory,
        ),
        Err(ReadFailure::Query(Error {
            code: ErrorCode::ResourceExhausted,
            ..
        }))
    ));
    assert_eq!(source.calls.get(), 0);
    assert_eq!((memory.live_bytes(), memory.peak_bytes()), (0, 0));
}
impl CollectionRecords for LoanSource {
    type Failure = Marker;
    fn identity(&self) -> SourceIdentity<'_> {
        // A hostile fixture can change its selected owner; the canonical read
        // must keep the first identity even though both captures share indexes.
        SourceIdentity::new(
            self.owners[self.owner.get()].as_ref(),
            "tenant",
            "incarnation",
            "docs",
        )
    }
    fn definition(&self) -> &CollectionDefinition {
        &self.definition
    }
    fn visit_records(
        &self,
        mut lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
    ) -> ReadResult<(), Self::Failure> {
        for (id, encoded) in &self.encoded {
            assert!(!self.active.replace(true));
            let _loan = Loan(&self.active);
            let document: Document = serde_json::from_str(encoded).unwrap();
            lend(id, Record::Live(&document))?;
        }
        Ok(())
    }
}
impl DocumentSource for LoanSource {
    #[cfg(feature = "learned-scan")]
    fn visit_primary_window(
        &self,
        after: Option<&str>,
        through: &str,
        cancel: &QueryCancellation,
        mut lend: impl FnMut(&str, u64) -> ReadResult<(), Marker>,
    ) -> ReadResult<bool, Marker> {
        let Some(ids) = &self.primary_ids else {
            return Ok(false);
        };
        for id in ids {
            cancel.check()?;
            if id.as_str() <= through && after.is_none_or(|previous| id.as_str() > previous) {
                lend(id, 7)?;
                if self.fail_primary {
                    return Err(ReadFailure::Source(Marker(self.failure.clone())));
                }
            }
        }
        Ok(true)
    }

    fn visit_primary_ids(
        &self,
        cancellation: &QueryCancellation,
        mut lend: impl FnMut(&str) -> Result<()>,
    ) -> ReadResult<bool, Self::Failure> {
        let Some(ids) = &self.primary_ids else {
            return Ok(false);
        };
        for id in ids {
            cancellation.check()?;
            lend(id)?;
            if self.fail_primary {
                return Err(ReadFailure::Source(Marker(self.failure.clone())));
            }
        }
        Ok(true)
    }

    fn visit_field_posting(
        &self,
        field: usize,
        predicate: FieldPredicate<'_>,
        cancellation: &QueryCancellation,
        mut lend: impl FnMut(&str) -> Result<()>,
    ) -> ReadResult<bool, Self::Failure> {
        let Some(posting) = self.field_postings.get(field) else {
            return Ok(false);
        };
        (self.check_posting)(field, predicate);
        for id in posting {
            cancellation.check()?;
            lend(id)?;
        }
        Ok(true)
    }

    fn indexes(&self) -> &QueryIndexes {
        &self.indexes
    }
    fn with_record<T>(
        &self,
        id: &str,
        expected_version: Option<u64>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
    ) -> ReadResult<T, Marker> {
        cancellation.check()?;
        assert!(!self.active.replace(true), "simultaneous decoded loans");
        let _loan = Loan(&self.active);
        let call = self.calls.get() + 1;
        self.calls.set(call);
        self.expected.borrow_mut().push(expected_version);
        if let Some(ids) = &self.loan_ids {
            ids.borrow_mut().push(id.to_owned());
        }
        if call == self.fail_at {
            return Err(ReadFailure::Source(Marker(self.failure.clone())));
        }
        let mut document: Option<Document> = self
            .encoded
            .get(id)
            .map(|encoded| serde_json::from_str(encoded).unwrap());
        if self.missing_output {
            document = None;
        }
        if self.cancel_after_read {
            cancellation.cancel();
        }
        cancellation.check()?;
        self.callbacks.set(self.callbacks.get() + 1);
        let archive = ArchivedDocument {
            version: 7,
            archive_id: "archive".to_owned(),
            chunk_index: 0,
            document_sha256: "digest".to_owned(),
            document_bytes: 10,
            indexed_fields: BTreeMap::new(),
        };
        let record = if self.archived {
            Some(Record::Archived(&archive))
        } else {
            document.as_ref().map(Record::Live)
        };
        // Deliberately omit the source's expected-version validation so the
        // query-side defensive validation is independently exercised.
        let result = lend(record)?;
        if self.cancel_after_loan {
            cancellation.cancel();
        }
        if self.switch_after_first && call == 1 {
            self.owner.set(1);
        }
        cancellation.check()?;
        Ok(result)
    }
    fn header_after<T>(
        &self,
        after: Option<&str>,
        cancellation: &QueryCancellation,
        lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
    ) -> ReadResult<T, Marker> {
        cancellation.check()?;
        let id = self
            .encoded
            .keys()
            .find(|id| after.is_none_or(|after| id.as_str() > after));
        let result = lend(id.map(|id| Header {
            id,
            version: 7,
            kind: if self.archived {
                RecordKind::Archived
            } else {
                RecordKind::Live
            },
        }))?;
        cancellation.check()?;
        Ok(result)
    }
}

#[test]
fn indexed_sort_reads_only_the_page_and_keeps_ties_in_id_order() {
    let (source, _) = grouped_count_fixture();
    let limits = Limits::default();
    let page = |request: &QueryRequest, cancellation: &QueryCancellation| {
        source.calls.set(0);
        source.indexes.execute_page(
            &source,
            request,
            &limits,
            PageBound {
                rows: 3,
                bytes: usize::MAX,
            },
            cancellation,
            &mut query_memory(),
            |remaining, _| {
                let len = remaining.len();
                let ids: Vec<_> = remaining.map(|(id, _)| id.to_owned()).collect();
                assert_eq!(len, ids.len());
                Ok((ids, 0))
            },
        )
    };
    let all = QueryRequest::new("docs").sort_asc("/group");
    let subset = QueryRequest::new("docs")
        .filter(Filter::new().lt("/bucket", 16))
        .sort_desc("/group");
    for (request, candidates) in [(&all, 256), (&subset, 64)] {
        // Repeating the sort key preserves order while forcing a multi-key
        // sort on the documents. Both queries include missing, null and ties.
        let reference = request.clone().sort_asc("/group");
        let expected = page(&reference, &QueryCancellation::default()).unwrap();
        assert_eq!(source.calls.get(), candidates + 3);
        let actual = page(request, &QueryCancellation::default()).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(source.calls.get(), 3);
    }
    let token = QueryCancellation::after_checks(50);
    assert!(matches!(
        page(&all, &token),
        Err(ReadFailure::Query(error)) if error.code == ErrorCode::ResourceExhausted
    ));
    assert!(token.is_cancelled());
    assert_eq!(source.calls.get(), 0);
}

#[test]
fn lending_scan_sort_select_and_aggregate_read_each_document_once() {
    let source = LoanSource::new();
    let query: QueryRequest = serde_json::from_value(serde_json::json!({
        "collection":"docs","allow_scan":true,"limit":1,
        "filter":{"/group":"g"}, "sort":["/order"], "select":["/n"]
    }))
    .unwrap();
    let (response, remaining) = source
        .indexes
        .execute_page(
            &source,
            &query,
            &Limits::default(),
            crate::PageBound {
                rows: 1,
                bytes: usize::MAX,
            },
            &QueryCancellation::default(),
            &mut query_memory(),
            |remaining, _| {
                Ok((
                    remaining.map(|(id, _)| id.to_owned()).collect::<Vec<_>>(),
                    0,
                ))
            },
        )
        .unwrap();
    assert_eq!(
        response
            .rows
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        vec!["d2"]
    );
    assert_eq!(remaining, ["d1", "d0"]);
    assert_eq!(response.rows[0].body, serde_json::json!({"n":2}));
    assert!(response.aggregates.is_empty());
    // The scanned filter reads each document, ordering reads each one's sort
    // key, and only the page's row is read again to copy it.
    assert_eq!(source.calls.get(), 7);
    assert!(source.expected.borrow().iter().all(Option::is_none));
    let totals: QueryRequest = serde_json::from_value(serde_json::json!({
        "collection":"docs","allow_scan":true,
        "filter":{"/group":"g"}, "aggregate":{"total":{"sum":"/n"},"n":{"count":"*"}}
    }))
    .unwrap();
    let response = source
        .indexes
        .execute(&source, &totals, &Limits::default(), &mut query_memory())
        .unwrap();
    assert!(response.rows.is_empty());
    assert_eq!(
        response.aggregates,
        vec![serde_json::json!({"group":{},"values":{"n":3,"total":3}})]
    );
    assert!(!source.active.get());
}

/// When every candidate fits in the page, ordering's loan also copies the
/// row, so no document is read a second time for the page.
#[test]
fn a_sorted_page_holding_every_candidate_copies_rows_on_the_ordering_loan() {
    let page = |source: &LoanSource, select: &[&str], bound: crate::PageBound| {
        let query: QueryRequest = serde_json::from_value(serde_json::json!({
            "collection":"docs","allow_scan":true,"limit":bound.rows,
            "filter":{"/group":"g"}, "sort":["/order"], "select":select
        }))
        .unwrap();
        source
            .indexes
            .execute_page(
                source,
                &query,
                &Limits::default(),
                bound,
                &QueryCancellation::default(),
                &mut query_memory(),
                |remaining, _| {
                    Ok((
                        remaining.map(|(id, _)| id.to_owned()).collect::<Vec<_>>(),
                        0,
                    ))
                },
            )
            .unwrap()
    };
    let ids = |response: &QueryResponse| {
        response
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect::<Vec<_>>()
    };
    let source = LoanSource::new();
    let whole = crate::PageBound {
        rows: 3,
        bytes: usize::MAX,
    };
    let (response, remaining) = page(&source, &["/n"], whole);
    assert_eq!(ids(&response), ["d2", "d1", "d0"]);
    assert_eq!(
        response
            .rows
            .iter()
            .map(|row| row.body.clone())
            .collect::<Vec<_>>(),
        [
            serde_json::json!({"n":2}),
            serde_json::json!({"n":1}),
            serde_json::json!({"n":0})
        ]
    );
    assert!(remaining.is_empty());
    // Three reads for the scanned filter and three for ordering; none to copy.
    assert_eq!(source.calls.get(), 6);
    assert!(!source.active.get());

    // A page of bytes for two rows cannot hold all three, so every copy is
    // given up when the third is read and the page loads its rows as it does
    // without copies: two that fit and the one that does not.
    let mut source = LoanSource::new();
    for encoded in source.encoded.values_mut() {
        let mut document: Document = serde_json::from_str(encoded).unwrap();
        document.body["pad"] = "x".repeat(120).into();
        *encoded = serde_json::to_string(&document).unwrap();
    }
    let (padded, _) = page(&source, &[], whole);
    assert_eq!(ids(&padded), ["d2", "d1", "d0"]);
    assert_eq!(source.calls.get(), 6);
    let two = serde_json::to_string(&QueryResponse {
        revision: u64::MAX,
        rows: padded.rows[..2].to_vec(),
        aggregates: Vec::new(),
        cursor: Some("00000000-0000-0000-0000-000000000000".into()),
    })
    .unwrap()
    .len();
    source.calls.set(0);
    let (response, remaining) = page(
        &source,
        &[],
        crate::PageBound {
            rows: 3,
            bytes: two,
        },
    );
    assert_eq!(response.rows, padded.rows[..2]);
    assert_eq!(remaining, ["d0"]);
    assert_eq!(source.calls.get(), 9);
    assert!(!source.active.get());
}

/// Copies are optional. Whatever the workspace allows, a sorted query runs if
/// it could run without them, returns the same rows, and has nothing of them
/// still admitted when its remaining rows are retained.
#[test]
fn row_copies_never_raise_the_memory_a_sorted_query_needs() {
    let query: QueryRequest = serde_json::from_value(serde_json::json!({
        "collection":"docs","allow_scan":true,"limit":3,
        "filter":{"/group":"g"}, "sort":["/order"]
    }))
    .unwrap();
    // The rows, the bytes live when the rest is retained, the peak, the loads.
    let run = |limit: u64| {
        let source = LoanSource::new();
        let mut memory = QueryMemory::new(LimitedWorkspace(limit), 0).unwrap();
        let mut live = 0;
        let result = source.indexes.execute_page(
            &source,
            &query,
            &Limits::default(),
            crate::PageBound {
                rows: 3,
                bytes: usize::MAX,
            },
            &QueryCancellation::default(),
            &mut memory,
            |remaining, memory| {
                live = memory.live_bytes();
                Ok((remaining.count(), 0))
            },
        );
        result.map(|(response, rest)| {
            assert_eq!(rest, 0);
            (response.rows, live, memory.peak_bytes(), source.calls.get())
        })
    };
    let (rows, live, peak, loads) = run(u64::MAX).unwrap();
    assert_eq!(loads, 6);
    assert_eq!(run(peak).unwrap(), (rows.clone(), live, peak, 6));
    // The least workspace the query runs in: a limit refuses or it does not.
    let (mut refused, mut least) = (0, peak);
    while least - refused > 1 {
        let limit = refused + (least - refused) / 2;
        if run(limit).is_ok() {
            least = limit;
        } else {
            refused = limit;
        }
    }
    assert!(
        least < peak,
        "copies need room of their own: {least} against {peak}"
    );
    assert!(matches!(
        run(least - 1),
        Err(ReadFailure::Query(error)) if error.code == ErrorCode::ResourceExhausted
    ));
    // Anywhere below the room for every copy, the copies are given up at the
    // reservation they would have blocked, without reading a document again,
    // and the page loads its three rows.
    for limit in [least, least + 1, least + (peak - least) / 2, peak - 1] {
        let (limited_rows, limited_live, limited_peak, limited_loads) = run(limit).unwrap();
        assert_eq!(
            (limited_rows, limited_live),
            (rows.clone(), live),
            "{limit}"
        );
        assert!(limited_peak <= limit);
        assert_eq!(limited_loads, 9, "{limit}");
    }
}

#[test]
fn lending_source_error_retains_the_original_owner() {
    let mut source = LoanSource::new();
    source.fail_at = 2;
    let error = source
        .indexes
        .execute(
            &source,
            &source.query(),
            &Limits::default(),
            &mut query_memory(),
        )
        .unwrap_err();
    let ReadFailure::Source(Marker(original)) = error else {
        panic!("source error was flattened")
    };
    assert!(Arc::ptr_eq(&original, &source.failure));
    assert_eq!(source.calls.get(), 2);
    assert!(!source.active.get());
}

#[test]
fn cancellation_after_source_read_prevents_lending_or_next_read() {
    let mut source = LoanSource::new();
    source.cancel_after_read = true;
    let error = source
        .indexes
        .execute(
            &source,
            &source.query(),
            &Limits::default(),
            &mut query_memory(),
        )
        .unwrap_err();
    assert!(
        matches!(error, ReadFailure::Query(error) if error.code == ErrorCode::ResourceExhausted)
    );
    assert_eq!((source.calls.get(), source.callbacks.get()), (1, 0));
    assert!(!source.active.get());
}

#[test]
fn lending_rejects_unhydrated_archive() {
    let mut source = LoanSource::new();
    source.archived = true;
    let error = source
        .indexes
        .execute(
            &source,
            &source.query(),
            &Limits::default(),
            &mut query_memory(),
        )
        .unwrap_err();
    assert!(matches!(error, ReadFailure::Query(error) if error.code == ErrorCode::Unavailable));
    assert!(!source.active.get());
}

#[test]
fn expected_version_is_checked_before_archived_hydration_dispatch() {
    let mut source = LoanSource::new();
    source.archived = true;
    let cancellation = QueryCancellation::default();
    let wrong = document_source::with_live(&source, "d0", Some(8), &cancellation, |_| Ok(()));
    assert!(matches!(wrong, Err(ReadFailure::Query(error)) if error.code == ErrorCode::Corruption));
    let current = document_source::with_live(&source, "d0", Some(7), &cancellation, |_| Ok(()));
    assert!(
        matches!(current, Err(ReadFailure::Query(error)) if error.code == ErrorCode::Unavailable)
    );
}

#[test]
fn lending_rejects_foreign_indexes_before_read_and_owner_switches_across_loans() {
    let one = LoanSource::new();
    let mut two = LoanSource::new();
    let error = one
        .indexes
        .execute(&two, &two.query(), &Limits::default(), &mut query_memory())
        .unwrap_err();
    assert!(matches!(error, ReadFailure::Query(error) if error.code == ErrorCode::Corruption));
    assert_eq!(two.calls.get(), 0);
    two.switch_after_first = true;
    let error = two
        .indexes
        .execute(&two, &two.query(), &Limits::default(), &mut query_memory())
        .unwrap_err();
    assert!(matches!(error, ReadFailure::Query(error) if error.code == ErrorCode::Corruption));
    assert_eq!(two.calls.get(), 1);
}

#[test]
fn borrowed_projection_wire_accounting_matches_owned_rows_before_clone() {
    let document = Document {
        id: "x".to_owned(),
        version: 1,
        body: serde_json::json!({"a":{"b":[null,"escaped\n"]},"none":null}),
    };
    for select in [
        None,
        Some(
            crate::select::Selection::new(
                &["/a/b".to_owned(), "/none".to_owned(), "/absent".to_owned()],
                "select",
            )
            .unwrap(),
        ),
    ] {
        let row = BorrowedRow {
            document: &document,
            selection: select.as_ref(),
            score: Some(0.25),
        };
        let encoded = serde_json::to_vec(&row).unwrap();
        let mut exact = ResultBudget::new(encoded.len());
        exact.account(&row).unwrap();
        assert!(ResultBudget::new(encoded.len() - 1).account(&row).is_err());
        let owned = row.into_owned();
        assert_eq!(encoded.len(), serde_json::to_vec(&owned).unwrap().len());
        assert_eq!(
            serde_json::from_slice::<Value>(&encoded).unwrap(),
            serde_json::to_value(owned).unwrap()
        );
    }
}

#[test]
fn canceled_completed_loan_and_missing_selected_document_discard_partial_results() {
    let mut source = LoanSource::new();
    source.cancel_after_loan = true;
    assert!(
        matches!(source.indexes.execute(&source, &source.query(), &Limits::default(), &mut query_memory()),
        Err(ReadFailure::Query(error)) if error.code == ErrorCode::ResourceExhausted)
    );
    assert_eq!((source.calls.get(), source.callbacks.get()), (1, 1));
    let mut source = LoanSource::new();
    source.missing_output = true;
    assert!(
        matches!(source.indexes.execute(&source, &source.query(), &Limits::default(), &mut query_memory()),
        Err(ReadFailure::Query(error)) if error.code == ErrorCode::Corruption)
    );
    assert_eq!(source.calls.get(), 1);
}

#[test]
fn fixture_headers_are_exclusive_and_deduplicate_verified_hydration() {
    use crate::source_test_utils::ResidentSource;
    let fixture = LoanSource::new();
    let archived = Arc::new(ArchivedDocument {
        version: 7,
        archive_id: "archive".to_owned(),
        chunk_index: 0,
        document_sha256: "digest".to_owned(),
        document_bytes: 10,
        indexed_fields: BTreeMap::new(),
    });
    let collection = CollectionState {
        definition: fixture.definition.clone().into(),
        data_epoch: 7,
        archived_document_bytes: 0,
        documents: [(
            "b".to_owned(),
            pending(Document {
                id: "b".to_owned(),
                version: 7,
                body: serde_json::json!({}),
            }),
        )]
        .into_iter()
        .collect(),
        archived_documents: [
            ("a".to_owned(), archived.clone()),
            ("b".to_owned(), archived.clone()),
            ("c".to_owned(), archived),
        ]
        .into_iter()
        .collect(),
    };
    let source = ResidentSource {
        collection: &collection,
        indexes: &fixture.indexes,
    };
    let cancellation = QueryCancellation::default();
    let mut after = None;
    let mut headers = vec![];
    loop {
        let next = source
            .header_after(after.as_deref(), &cancellation, |header| {
                Ok(header.map(|header| (header.id.to_owned(), header.version, header.kind)))
            })
            .unwrap();
        let Some((id, version, kind)) = next else {
            break;
        };
        assert!(after.as_ref().is_none_or(|after| after < &id));
        after = Some(id.clone());
        headers.push((id, version, kind));
    }
    assert_eq!(
        headers,
        vec![
            ("a".to_owned(), 7, RecordKind::Archived),
            ("b".to_owned(), 7, RecordKind::Live),
            ("c".to_owned(), 7, RecordKind::Archived)
        ]
    );
}

#[test]
fn source_identity_includes_owner_type_and_all_scope_fields() {
    let first = 1u64;
    let second = 1u64;
    let identity = SourceIdentity::new(&first, "tenant", "incarnation", "docs");
    assert_eq!(
        identity,
        SourceIdentity::new(&first, "tenant", "incarnation", "docs")
    );
    assert_ne!(
        identity,
        SourceIdentity::new(&second, "tenant", "incarnation", "docs")
    );
    assert_ne!(
        identity,
        SourceIdentity::new(&first, "other", "incarnation", "docs")
    );
    assert_ne!(
        identity,
        SourceIdentity::new(&first, "tenant", "other", "docs")
    );
    assert_ne!(
        identity,
        SourceIdentity::new(&first, "tenant", "incarnation", "other")
    );
}

#[test]
fn scan_boolean_subtree_borrows_each_body_once_and_prepares_constants_once() {
    let source = LoanSource::new();
    let filter = Filter::or([Filter::new().eq("/n", 0), !Filter::new().lt("/n", 2)]);
    let node = crate::structured::plan(&filter).unwrap();
    let structured = &source.indexes.collections["docs"].structured;
    structured.validate(&node, true).unwrap();
    let before = crate::structured::prepared_leaves_for_test();
    let ids = structured
        .candidates(
            &source,
            &node,
            &structured.ids,
            true,
            true,
            true,
            100,
            &QueryCancellation::default(),
            &mut crate::source_test_utils::query_memory(),
        )
        .unwrap();
    assert_eq!(
        ids.iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        ["d0", "d2"]
    );
    assert_eq!(source.calls.get(), 3);
    assert_eq!(crate::structured::prepared_leaves_for_test() - before, 2);
}

#[test]
fn prepared_filter_constants_are_admitted_before_any_body_loan() {
    let source = LoanSource::new();
    let query = source
        .query()
        .filter(Filter::new().is_in("/group", ["g".repeat(256 << 10)]));
    let limits = Limits {
        max_query_candidates: 4,
        ..Limits::default()
    };
    let mut memory = QueryMemory::new(LimitedWorkspace(8192), 0).unwrap();
    let failure = source
        .indexes
        .execute(&source, &query, &limits, &mut memory)
        .unwrap_err();
    assert!(matches!(
        failure,
        ReadFailure::Query(Error {
            code: ErrorCode::ResourceExhausted,
            ..
        })
    ));
    assert_eq!(source.calls.get(), 0);
}

#[test]
fn no_field_source_keeps_context_free_pages_and_the_original_native_error() {
    let mut source = LoanSource::new();
    let documents = source
        .encoded
        .iter()
        .map(|(id, row)| (id.clone(), pending(serde_json::from_str(row).unwrap())))
        .collect();
    let rows = BTreeMap::from([(
        "docs".into(),
        CollectionState {
            definition: source.definition.clone().into(),
            documents,
            archived_documents: Default::default(),
            archived_document_bytes: 0,
            data_epoch: 7,
        },
    )]);
    source.indexes = source.indexes.with_collection_id_sources(&rows).unwrap();
    assert!(source.indexes.collections["docs"].structured.ids.is_empty());
    assert_eq!(
        source
            .indexes
            .document_ids_after("docs", Some("d0"), 1)
            .unwrap(),
        ["d1"]
    );
    let mut memory = crate::source_test_utils::query_memory();
    let query = QueryRequest::new("docs");
    let all = |s: &LoanSource, m: &mut QueryMemory<_>| {
        s.indexes.indexed_candidate_ids(
            s,
            &query,
            &Limits::default(),
            &QueryCancellation::default(),
            m,
        )
    };
    assert_eq!(all(&source, &mut memory).unwrap(), ["d0", "d1", "d2"]);
    source.primary_ids = Some(vec!["d0".into(), "d2".into()]);
    assert_eq!(all(&source, &mut memory).unwrap(), ["d0", "d2"]);
    source.fail_primary = true;
    assert!(
        matches!(all(&source,&mut memory),Err(ReadFailure::Source(Marker(marker))) if Arc::ptr_eq(&marker,&source.failure))
    );
    source.fail_primary = false;
    let request = QueryRequest::new("docs")
        .allow_scan()
        .filter(Filter::new().eq("/n", 2));
    let selected = source
        .indexes
        .execute_with_cancellation(
            &source,
            &request,
            &Limits::default(),
            &QueryCancellation::default(),
            &mut memory,
        )
        .unwrap();
    assert_eq!(selected.rows[0].id, "d2");
}

#[cfg(feature = "learned-scan")]
#[test]
fn learned_windows_obey_primary_selection_version_and_native_failure() {
    let mut source = LoanSource::new();
    let mut rows = CollectionState {
        definition: source.definition.clone().into(),
        documents: Default::default(),
        archived_documents: Default::default(),
        archived_document_bytes: 0,
        data_epoch: 7,
    };
    source.encoded.clear();
    for n in 0..512 {
        let id = format!("d{n:04}");
        let doc = Document {
            id: id.clone(),
            version: 7,
            body: serde_json::json!({"day":n/10}),
        };
        source
            .encoded
            .insert(id.clone(), serde_json::to_string(&doc).unwrap());
        rows.documents.insert(id, pending(doc));
    }
    source.indexes = QueryIndexes::build_installed_with_residency(
        [crate::source_test_utils::FixtureRecords { collection: &rows }],
        TextResidency::Directory,
    )
    .unwrap();
    let req = source.query().filter(Filter::new().eq("/day", 1));
    let run = |s: &LoanSource| {
        s.indexes
            .execute(s, &req, &Limits::default(), &mut query_memory())
    };
    source.primary_ids = Some(vec![
        "d0001".into(),
        "d0011".into(),
        "d0014".into(),
        "d0120".into(),
    ]);
    let response = run(&source).unwrap();
    assert_eq!(
        response
            .rows
            .iter()
            .map(|r| r.id.as_str())
            .collect::<Vec<_>>(),
        ["d0011", "d0014"]
    );
    assert_eq!(&source.expected.borrow()[..2], &[Some(7), Some(7)]);
    source.fail_primary = true;
    assert!(
        matches!(run(&source),Err(ReadFailure::Source(Marker(x))) if Arc::ptr_eq(&x,&source.failure))
    );
    source.fail_primary = false;
    source.primary_ids = Some(vec!["d0011".into(), "d0011".into()]);
    assert!(matches!(
        run(&source),
        Err(ReadFailure::Query(Error {
            code: ErrorCode::Corruption,
            ..
        }))
    ));
    source.primary_ids = Some(vec!["d0011".into()]);
    source.encoded.insert(
        "d0011".into(),
        serde_json::to_string(&Document {
            id: "d0011".into(),
            version: 8,
            body: serde_json::json!({"day":1}),
        })
        .unwrap(),
    );
    assert!(matches!(
        run(&source),
        Err(ReadFailure::Query(Error {
            code: ErrorCode::Corruption,
            ..
        }))
    ));
}
