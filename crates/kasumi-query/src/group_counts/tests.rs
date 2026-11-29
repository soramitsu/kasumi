use super::*;
use crate::source_test_utils::{FixtureQueries, ResidentSource, pending, query_memory};
use crate::{QueryIndexes, ReadFailure, query_workspace_estimate};
use kasumi_types::{
    CollectionDefinition, CollectionRetentionClass, CollectionState, CollectionWriteMode, Document,
    ErrorCode, IndexDefinition, IndexField, QueryResponse,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// SplitMix64: a fixed, dependency-free stream of test choices.
struct Choices(u64);
impl Choices {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, values: &[&'a str]) -> &'a str {
        values[self.below(values.len())]
    }
}

const STRINGS: &[&str] = &[r#""""#, r#""a""#, r#""b""#, r#""c""#, r#""dd""#, r#""é""#];
// Equal numbers spelled differently share one posting and one group.
const NUMBERS: &[&str] = &["-2", "-1.5", "0", "1", "1.0", "2.25", "10", "1e2", "100"];
const DECIMALS: &[&str] = &[
    r#""1""#,
    r#""1.0""#,
    r#""1.00""#,
    r#""-0""#,
    r#""0.5""#,
    r#""12345678901234567890.5""#,
];
const BOOLEANS: &[&str] = &["true", "false"];

fn definition() -> CollectionDefinition {
    let index = |name: &str, fields: &[(&str, ScalarType)]| IndexDefinition {
        name: name.into(),
        fields: fields
            .iter()
            .map(|(path, kind)| IndexField {
                path: (*path).into(),
                kind: *kind,
            })
            .collect(),
        unique: false,
        text: None,
    };
    CollectionDefinition {
        retention_class: CollectionRetentionClass::Operational,
        write_mode: CollectionWriteMode::Mutable,
        name: "docs".into(),
        schema: json!({"type":"object"}),
        strict_read_audit: false,
        indexes: vec![
            index("s", &[("/s", ScalarType::String)]),
            index("n", &[("/n", ScalarType::Number)]),
            index("d", &[("/d", ScalarType::Decimal)]),
            index("b", &[("/b", ScalarType::Boolean)]),
            index("f", &[("/f", ScalarType::Number)]),
            // `/c` is indexed only as part of a compound index.
            index(
                "cf",
                &[("/c", ScalarType::String), ("/f", ScalarType::Number)],
            ),
            index("t", &[("/t", ScalarType::StringArray)]),
        ],
    }
}

/// A body whose group fields are each absent, null or one of their values.
fn body(choices: &mut Choices) -> Value {
    let mut fields = vec![format!(r#""f":{}"#, choices.below(10))];
    for (name, values) in [
        ("s", STRINGS),
        ("n", NUMBERS),
        ("d", DECIMALS),
        ("b", BOOLEANS),
        ("c", STRINGS),
    ] {
        match choices.below(7) {
            0 => {}
            1 => fields.push(format!(r#""{name}":null"#)),
            _ => fields.push(format!(r#""{name}":{}"#, choices.pick(values))),
        }
    }
    if choices.below(2) == 0 {
        fields.push(format!(r#""t":[{}]"#, choices.pick(STRINGS)));
    }
    serde_json::from_str(&format!("{{{}}}", fields.join(","))).unwrap()
}

fn collections(documents: BTreeMap<String, Value>) -> BTreeMap<String, CollectionState> {
    let documents = documents
        .into_iter()
        .map(|(id, body)| {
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
    BTreeMap::from([(
        "docs".into(),
        CollectionState {
            archived_documents: Default::default(),
            archived_document_bytes: 0,
            data_epoch: 0,
            definition: definition().into(),
            documents,
        },
    )])
}

fn corpus(seed: u64, documents: usize) -> BTreeMap<String, Value> {
    let mut choices = Choices(seed);
    (0..documents)
        .map(|i| (format!("{i:04}"), body(&mut choices)))
        .collect()
}

/// The response bytes, or the error.
type Outcome = std::result::Result<Vec<u8>, (ErrorCode, String)>;

fn run(
    collections: &BTreeMap<String, CollectionState>,
    indexes: &QueryIndexes,
    request: &QueryRequest,
    limits: &Limits,
    cancellation: &QueryCancellation,
    force: Option<Force>,
) -> Outcome {
    FORCE.set(force);
    let result = indexes.execute_with_cancellation(
        &ResidentSource {
            collection: &collections["docs"],
            indexes,
        },
        request,
        limits,
        cancellation,
        &mut query_memory(),
    );
    FORCE.set(None);
    match result.map_err(ReadFailure::into_query_error) {
        Ok(response) => {
            assert!(response.rows.is_empty() && response.cursor.is_none());
            Ok(serde_json::to_vec(&response).unwrap())
        }
        Err(error) => Err((error.code, error.message)),
    }
}

const PLANS: [Option<Force>; 5] = [
    None,
    Some(Force::Postings),
    Some(Force::With(Intersect::Posting)),
    Some(Force::With(Intersect::Candidates)),
    Some(Force::With(Intersect::Merge)),
];

fn filters() -> Vec<Value> {
    vec![
        json!({}),
        json!({"/f": {"gte": 3}}),
        json!({"/f": 4}),
        json!({"/f": {"in": [1, 2, 8]}}),
        json!({"/f": {"ne": 5}}),
        json!({"/s": "a"}),
        json!({"/n": {"exists": false}}),
        json!({"or": [{"/f": 0}, {"/b": true}]}),
        json!({"/f": 99}),
    ]
}

fn requests(field: &str, filter: &Value) -> Vec<QueryRequest> {
    let sorts: [&[String]; 7] = [
        &[],
        &[format!("/group{field}")],
        &[format!("-/group{field}")],
        &["-/values/n".into()],
        &["/values/n".into()],
        &["-/values/n".into(), format!("-/group{field}")],
        &["/values/m".into(), format!("/group{field}")],
    ];
    let mut requests = Vec::new();
    for sort in sorts {
        for limit in [None, Some(1), Some(2), Some(3), Some(50)] {
            let mut request = json!({
                "collection": "docs",
                "filter": filter,
                "group_by": [field],
                "aggregate": {"n": {"count": "*"}, "m": {"count": "*"}},
                "sort": sort,
            });
            if let Some(limit) = limit {
                request["limit"] = json!(limit);
            }
            requests.push(serde_json::from_value(request).unwrap());
        }
    }
    requests
}

/// Every plan answers every request exactly as reading documents does.
fn assert_plans_agree(
    collections: &BTreeMap<String, CollectionState>,
    indexes: &QueryIndexes,
    limits: &Limits,
) -> usize {
    let cancellation = QueryCancellation::default();
    let mut groups = 0;
    for field in ["/s", "/n", "/d", "/b", "/c"] {
        for filter in filters() {
            for request in requests(field, &filter) {
                let expected = run(
                    collections,
                    indexes,
                    &request,
                    limits,
                    &cancellation,
                    Some(Force::Documents),
                );
                if let Ok(bytes) = &expected {
                    let response: QueryResponse = serde_json::from_slice(bytes).unwrap();
                    groups += response.aggregates.len();
                }
                for plan in PLANS {
                    let actual = run(collections, indexes, &request, limits, &cancellation, plan);
                    match (&expected, &actual) {
                        (Ok(_), _) | (_, Ok(_)) => assert_eq!(
                            actual,
                            expected,
                            "{plan:?} {}",
                            serde_json::to_string(&request).unwrap()
                        ),
                        // Budget errors are reached in a different group
                        // order, so either budget can be the first to fail.
                        (Err((actual, _)), Err((expected, _))) => assert_eq!(actual, expected),
                    }
                }
            }
        }
    }
    groups
}

#[test]
fn posting_counts_match_document_reads() {
    let documents = corpus(7, 240);
    let mut collections = collections(documents.clone());
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let limits = Limits::default();
    assert!(assert_plans_agree(&collections, &indexes, &limits) > 1_000);

    // Postings maintained by updates: deletions, inserts, values that become
    // absent or null, and absent or null values that become present.
    let mut choices = Choices(11);
    let mut next = documents;
    let mut changed = BTreeSet::new();
    for _ in 0..80 {
        let id = format!("{:04}", choices.below(300));
        if choices.below(4) == 0 {
            next.remove(&id);
        } else {
            next.insert(id.clone(), body(&mut choices));
        }
        changed.insert(id);
    }
    let previous = std::mem::replace(&mut collections, self::collections(next));
    let updated = indexes
        .update_fixture(
            &previous,
            &collections,
            &BTreeMap::from([("docs".to_owned(), changed)]),
        )
        .unwrap();
    assert!(assert_plans_agree(&collections, &updated, &limits) > 1_000);
}

#[test]
fn posting_counts_keep_group_and_response_budgets() {
    let collections = collections(corpus(3, 60));
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    for (groups, bytes) in [
        (1, 1 << 20),
        (2, 1 << 20),
        (3, 1 << 20),
        (64, 40),
        (64, 90),
        (64, 160),
        (2, 60),
    ] {
        let limits = Limits {
            max_query_groups: groups,
            max_result_bytes: bytes,
            ..Limits::default()
        };
        assert_plans_agree(&collections, &indexes, &limits);
    }
}

#[test]
fn counts_from_postings_read_no_documents_and_keep_absent_apart_from_null() {
    let bodies = [
        json!({"s":"a"}),
        json!({"s":null}),
        json!({}),
        json!({"s":"a"}),
        json!({"s":"b"}),
        json!({}),
        json!({"s":"a"}),
    ];
    let full = collections(
        bodies
            .iter()
            .enumerate()
            .map(|(i, body)| (format!("{i:04}"), body.clone()))
            .collect(),
    );
    let indexes = QueryIndexes::build_fixture(&full).unwrap();
    // The same collection without its documents: any document read fails.
    let mut empty = full.clone();
    empty.get_mut("docs").unwrap().documents = Default::default();
    let query = |filter: Value, sort: &str, limit: usize| -> QueryRequest {
        serde_json::from_value(json!({
            "collection": "docs",
            "filter": filter,
            "group_by": ["/s"],
            "aggregate": {"n": {"count": "*"}},
            "sort": [sort],
            "limit": limit,
        }))
        .unwrap()
    };
    let limits = Limits::default();
    let cancellation = QueryCancellation::default();
    let groups = |outcome: Outcome| -> Vec<Value> {
        let response: QueryResponse = serde_json::from_slice(&outcome.unwrap()).unwrap();
        response.aggregates
    };
    let all = query(json!({}), "/group/s", 10);
    assert_eq!(
        groups(run(&empty, &indexes, &all, &limits, &cancellation, None)),
        [
            json!({"group":{}, "values":{"n":2}}),
            json!({"group":{"s":null}, "values":{"n":1}}),
            json!({"group":{"s":"a"}, "values":{"n":3}}),
            json!({"group":{"s":"b"}, "values":{"n":1}}),
        ]
    );
    assert_eq!(
        groups(run(
            &empty,
            &indexes,
            &query(json!({}), "-/values/n", 1),
            &limits,
            &cancellation,
            None
        )),
        [json!({"group":{"s":"a"}, "values":{"n":3}})]
    );
    // Filtered candidates, by every intersection.
    let some = query(
        json!({"/f": {"exists": false}, "not": {"/s": "b"}}),
        "-/group/s",
        2,
    );
    for plan in &PLANS[1..] {
        assert_eq!(
            groups(run(&empty, &indexes, &some, &limits, &cancellation, *plan)),
            [
                json!({"group":{"s":"a"}, "values":{"n":3}}),
                json!({"group":{"s":null}, "values":{"n":1}}),
            ],
            "{plan:?}"
        );
    }
    // The document path does read them.
    let (code, _) = run(
        &empty,
        &indexes,
        &all,
        &limits,
        &cancellation,
        Some(Force::Documents),
    )
    .unwrap_err();
    assert_eq!(code, ErrorCode::Corruption);
    // A sum still reads documents.
    let mut sum = all;
    sum.aggregate.insert("total".into(), Aggregation::sum("/f"));
    assert!(run(&empty, &indexes, &sum, &limits, &cancellation, None).is_err());
}

#[test]
fn posting_counts_stop_when_cancelled() {
    let collections = collections(corpus(5, 60));
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let limits = Limits::default();
    let request: QueryRequest = serde_json::from_value(json!({
        "collection": "docs",
        "filter": {"/f": {"gte": 2}},
        "group_by": ["/n"],
        "aggregate": {"n": {"count": "*"}},
        "sort": ["-/values/n"],
    }))
    .unwrap();
    let expected = run(
        &collections,
        &indexes,
        &request,
        &limits,
        &QueryCancellation::default(),
        Some(Force::Documents),
    );
    for plan in &PLANS[1..] {
        let mut finished = false;
        for checks in 0..20_000 {
            let outcome = run(
                &collections,
                &indexes,
                &request,
                &limits,
                &QueryCancellation::after_checks(checks),
                *plan,
            );
            match outcome {
                Ok(_) => {
                    assert_eq!(outcome, expected, "{plan:?}");
                    finished = true;
                    break;
                }
                Err((code, message)) => {
                    assert_eq!(code, ErrorCode::ResourceExhausted);
                    assert_eq!(message, "query work cancelled");
                }
            }
        }
        assert!(finished, "{plan:?}");
    }
}

#[test]
fn posting_counts_admit_their_group_keys() {
    let keys: Vec<String> = (0..8)
        .map(|i| format!("{i}{}", "k".repeat(4 << 10)))
        .collect();
    let collections = collections(
        keys.iter()
            .chain(&keys)
            .enumerate()
            .map(|(i, key)| (format!("{i:04}"), json!({"s": key})))
            .collect(),
    );
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let source = ResidentSource {
        collection: &collections["docs"],
        indexes: &indexes,
    };
    let request: QueryRequest = serde_json::from_value(json!({
        "collection": "docs",
        "group_by": ["/s"],
        "aggregate": {"n": {"count": "*"}},
    }))
    .unwrap();
    let limits = Limits::default();
    let mut memory = query_memory();
    FORCE.set(Some(Force::Postings));
    let response = indexes.execute(&source, &request, &limits, &mut memory);
    FORCE.set(None);
    let response = response.map_err(ReadFailure::into_query_error).unwrap();
    assert_eq!(response.aggregates.len(), 8);
    let mut admitted = query_workspace_estimate(&limits, &request).unwrap();
    for key in &keys {
        admitted += crate::allocation::string_clone_bytes(key).unwrap();
    }
    assert!(memory.peak_bytes() >= admitted);
}

#[test]
fn plans_count_postings_only_when_cheaper_than_documents() {
    // Every posting of the whole collection counts by its length.
    let documents: BTreeMap<String, Value> = (0..2_000)
        .map(|i| {
            (
                format!("{i:05}"),
                json!({"s": format!("{i}"), "f": i % 10, "b": i % 2 == 0}),
            )
        })
        .collect();
    let collections = collections(documents);
    let indexes = QueryIndexes::build_fixture(&collections).unwrap();
    let structured = &indexes.collections["docs"].structured;
    let request = |field: &str| -> QueryRequest {
        serde_json::from_value(json!({
            "collection": "docs",
            "group_by": [field],
            "aggregate": {"n": {"count": "*"}},
        }))
        .unwrap()
    };
    let cancellation = QueryCancellation::default();
    let mut memory = query_memory();
    let mut planned = |request: &QueryRequest, candidates: &IdSet| {
        plan(structured, request, candidates, &cancellation, &mut memory)
            .unwrap()
            .map(|counts| counts.whole)
    };
    assert_eq!(planned(&request("/s"), &structured.ids), Some(true));
    let few: IdSet = structured.ids.iter().take(3).cloned().collect();
    let half: IdSet = structured.ids.iter().step_by(2).cloned().collect();
    // Three candidates among 2,000 single-document postings: read them.
    assert_eq!(planned(&request("/s"), &few), None);
    // Half the collection over two values: intersect.
    assert_eq!(planned(&request("/b"), &half), Some(false));
    assert_eq!(planned(&request("/f"), &half), Some(false));
    // Ineligible: unindexed or array fields, several group fields, any
    // aggregate other than a count of documents.
    let mut sum = request("/b");
    sum.aggregate.insert("x".into(), Aggregation::sum("/f"));
    let mut two = request("/b");
    two.group_by.push("/f".into());
    for request in [request("/missing"), request("/t"), sum, two, {
        let mut present = request("/b");
        present
            .aggregate
            .insert("x".into(), Aggregation::count_of("/f"));
        present
    }] {
        assert_eq!(planned(&request, &structured.ids), None);
    }
    // The cost model.
    assert_eq!(intersect(1_000, 10), (Intersect::Candidates, 100));
    assert_eq!(intersect(10, 1_000), (Intersect::Posting, 100));
    assert_eq!(intersect(1_000, 1_000), (Intersect::Merge, 2_000));
    assert_eq!(bits(0), 0);
    assert_eq!(bits(1), 1);
    assert_eq!(bits(1_000), 10);
}
