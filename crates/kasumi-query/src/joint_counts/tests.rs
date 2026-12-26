mod boolean;
use super::*;
use crate::source_test_utils::{FixtureQueries, pending, pending_document};
use crate::{
    CollectionDefinition, CollectionState, Document, Filter, Limits, QueryIndexes, QueryRequest,
};
use kasumi_types::Aggregation;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const FILTER: &str = "/f~1~0";
pub(super) const GROUP: &str = "/attrs/g~1~0";
pub(super) type Collections = BTreeMap<String, CollectionState>;

pub(super) fn collection(
    n: usize,
    text: bool,
    mut body: impl FnMut(usize) -> Value,
) -> Collections {
    let mut definition: CollectionDefinition = serde_json::from_value(json!({
        "name":"docs", "schema":{"type":"object"}, "write_mode":"mutable",
        "retention_class":"operational", "strict_read_audit":false, "indexes":[
            {"name":"f","fields":[{"path":FILTER,"kind":"string"}]},
            {"name":"g","fields":[{"path":GROUP,"kind":"string"}]}]
    }))
    .unwrap();
    if text {
        definition.indexes.push(
            serde_json::from_value(json!({
                "name":"words","fields":[{"path":"/word","kind":"string"}],
                "text":{"analyzer":"english_v1"}
            }))
            .unwrap(),
        );
    }
    let documents = (0..n)
        .map(|i| {
            let id = format!("文-{i:x}");
            let mut value = body(i);
            if text {
                value["word"] = json!(if i == 20 { "needle" } else { "other" });
            }
            (
                id.clone(),
                pending(Document {
                    id,
                    version: 1,
                    body: value,
                }),
            )
        })
        .collect();
    BTreeMap::from([(
        "docs".into(),
        CollectionState {
            definition: definition.into(),
            data_epoch: 0,
            documents,
            archived_documents: Default::default(),
            archived_document_bytes: 0,
        },
    )])
}

fn bins(indexes: &QueryIndexes, data: &Collections, operands: &[Value]) {
    assert_axis(indexes, data, FILTER, GROUP, operands);
    for reverse in [
        vec![Value::Null, json!("s2"), json!("s2")],
        vec![json!("a"), json!("old"), json!("missing")],
    ] {
        assert_axis(indexes, data, GROUP, FILTER, &reverse);
    }
}

fn assert_axis(
    indexes: &QueryIndexes,
    data: &Collections,
    axis: &str,
    grouped: &str,
    operands: &[Value],
) {
    let index = &indexes.collections["docs"].structured;
    let table = index.joint.as_ref().expect("eligible field pair");
    let groups = &[grouped.to_owned()];
    let filter = Node::Leaf {
        path: axis,
        test: Test::In(operands),
    };
    let result = table
        .counts(
            index,
            &filter,
            groups,
            usize::MAX,
            &QueryCancellation::default(),
        )
        .unwrap()
        .unwrap();
    let mut expected = BTreeMap::new();
    for slot in data["docs"].documents.values() {
        let body = &pending_document(slot).body;
        let region = body.get("f/~");
        let status = body.get("attrs").and_then(|v| v.get("g/~"));
        let (condition, value) = if axis == FILTER {
            (region, status)
        } else {
            (status, region)
        };
        if condition.is_some_and(|v| operands.contains(v)) {
            *expected
                .entry(scalar(value, Some(ScalarType::String)).unwrap())
                .or_insert(0) += 1;
        }
    }
    assert_eq!(result.matched, expected.values().sum::<usize>());
    for (ordinal, key) in result.field.entries.keys().enumerate() {
        assert_eq!(
            result.bins[ordinal],
            expected.get(key).copied().unwrap_or(0),
            "{key:?}"
        );
    }
}

pub(super) fn changed(
    indexes: &QueryIndexes,
    data: &Collections,
    i: usize,
    body: Option<Value>,
) -> (QueryIndexes, Collections) {
    let id = format!("文-{i:x}");
    let mut next = data.clone();
    let docs = &mut next.get_mut("docs").unwrap().documents;
    if let Some(body) = body {
        docs.insert(
            id.clone(),
            pending(Document {
                id: id.clone(),
                version: 2,
                body,
            }),
        );
    } else {
        docs.remove(&id);
    }
    let changed = BTreeMap::from([("docs".into(), BTreeSet::from([id]))]);
    (indexes.update_fixture(data, &next, &changed).unwrap(), next)
}

fn query(filter: Filter) -> QueryRequest {
    QueryRequest::new("docs")
        .filter(filter)
        .group_by([GROUP])
        .aggregate("n", Aggregation::count())
}

#[test]
fn randomized_bins_distinguish_absent_and_null_and_deduplicate_in_operands() {
    let mut state = 19u32;
    let data = collection(MIN_ROWS * 2, true, |i| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mut body = json!({"attrs":{}});
        match i % 20 {
            18 => (),
            19 => body["f/~"] = Value::Null,
            n => body["f/~"] = json!(format!("r{n}")),
        }
        match state >> 29 {
            0 => (),
            1 => body["attrs"]["g/~"] = Value::Null,
            n => body["attrs"]["g/~"] = json!(format!("s{n}")),
        }
        body
    });
    let indexes = QueryIndexes::build_fixture(&data).unwrap();
    for operands in [
        vec![json!("r7")],
        vec![json!("r8"), Value::Null, json!("unknown"), json!("r8")],
        vec![],
    ] {
        bins(&indexes, &data, &operands);
    }
    let equal = query(Filter::new().eq(FILTER, "r0"));
    let limits = Limits::default();
    let restricted = equal
        .clone()
        .search(kasumi_types::TextSearch::new("words", "needle"));
    let found = indexes
        .execute_fixture(&data, &restricted, &limits)
        .unwrap();
    assert_eq!(found.aggregates.len(), 1);
    assert_eq!(found.aggregates[0]["values"]["n"], json!(1));
    let cap = Limits {
        max_query_candidates: 2,
        ..limits.clone()
    };
    assert_eq!(
        indexes
            .execute_fixture(&data, &equal, &cap)
            .unwrap_err()
            .message,
        "query candidate budget exceeded"
    );
    let cap = Limits {
        max_query_groups: 1,
        ..limits
    };
    assert_eq!(
        indexes
            .execute_fixture(&data, &equal, &cap)
            .unwrap_err()
            .message,
        "query group budget exceeded"
    );
}

#[test]
fn updates_reuse_an_empty_column_and_preserve_retained_snapshots_at_capacity() {
    let body = |i: usize| json!({"f/~":format!("r{}",i%16),"attrs":{"g/~": if i == 0 {"old".to_owned()} else {format!("s{}",i%7)}}});
    let initial = collection(MIN_ROWS - 1, false, body);
    let tiny = QueryIndexes::build_fixture(&initial).unwrap();
    assert!(tiny.collections["docs"].structured.joint.is_none());
    let (before, data) = changed(&tiny, &initial, MIN_ROWS - 1, Some(body(MIN_ROWS - 1)));
    let old_selection = [json!("r0"), json!("r1")];
    bins(&before, &data, &old_selection);
    let (replaced, moved) = changed(
        &before,
        &data,
        0,
        Some(json!({"f/~":"r1","attrs":{"g/~":"a"}})),
    );
    bins(&replaced, &moved, &[json!("r1")]);
    bins(&before, &data, &old_selection);
    let (deleted, fewer) = changed(&replaced, &moved, 0, None);
    bins(&deleted, &fewer, &old_selection);
    let (overflow, full) = changed(
        &replaced,
        &moved,
        1,
        Some(json!({"f/~":"r1","attrs":{"g/~":"extra"}})),
    );
    assert!(overflow.collections["docs"].structured.joint.is_none());
    let equal = query(Filter::new().eq(FILTER, "r1"));
    let actual = overflow
        .execute_fixture(&full, &equal, &Limits::default())
        .unwrap();

    let rebuilt = QueryIndexes::build_fixture(&full).unwrap();
    assert_eq!(
        actual,
        rebuilt
            .execute_fixture(&full, &equal, &Limits::default())
            .unwrap()
    );
    bins(&replaced, &moved, &[json!("r1")]);
}

#[test]
fn new_filter_key_above_the_row_limit_discards_only_the_new_table() {
    let data = collection(
        MIN_ROWS,
        false,
        |i| json!({"f/~":format!("r{}",i%MAX_ROWS),"attrs":{"g/~":format!("s{}",i%3)}}),
    );
    let before = QueryIndexes::build_fixture(&data).unwrap();
    let (next, updated) = changed(
        &before,
        &data,
        0,
        Some(json!({"f/~":"new","attrs":{"g/~":"s2"}})),
    );
    assert!(next.collections["docs"].structured.joint.is_none());
    bins(&before, &data, &[json!("r0")]);
    let query = query(Filter::new().eq(FILTER, "new"));
    let result = next
        .execute_fixture(&updated, &query, &Limits::default())
        .unwrap();
    assert_eq!(result.aggregates.len(), 1);
    assert_eq!(result.aggregates[0]["values"]["n"], json!(1));
}

// The selected posting is authoritative even when this snapshot also has the
// full resident field pair. Exercise the public query entry point with both.
#[test]
fn selected_external_posting_restricts_group_counts() {
    use crate::source_test_utils::{ResidentSource, query_memory};
    use crate::{
        CollectionRecords, DocumentSource, FieldPredicate, Header, ReadResult, Record,
        SourceIdentity,
    };
    use std::convert::Infallible;
    struct Selected<'a>(ResidentSource<'a>);
    impl CollectionRecords for Selected<'_> {
        type Failure = Infallible;
        fn identity(&self) -> SourceIdentity<'_> {
            self.0.identity()
        }
        fn definition(&self) -> &CollectionDefinition {
            self.0.definition()
        }
        fn visit_records(
            &self,
            lend: impl for<'a> FnMut(&'a str, Record<'a>) -> Result<()>,
        ) -> ReadResult<(), Infallible> {
            self.0.visit_records(lend)
        }
    }
    impl DocumentSource for Selected<'_> {
        fn indexes(&self) -> &QueryIndexes {
            self.0.indexes
        }
        fn visit_field_posting(
            &self,
            _: usize,
            predicate: FieldPredicate<'_>,
            cancellation: &QueryCancellation,
            mut lend: impl FnMut(&str) -> Result<()>,
        ) -> ReadResult<bool, Infallible> {
            assert!(matches!(predicate, FieldPredicate::Equals { .. }));
            cancellation.check()?;
            lend("文-7")?;
            Ok(true)
        }
        fn with_record<T>(
            &self,
            id: &str,
            expected: Option<u64>,
            cancellation: &QueryCancellation,
            lend: impl for<'a> FnOnce(Option<Record<'a>>) -> Result<T>,
        ) -> ReadResult<T, Infallible> {
            self.0.with_record(id, expected, cancellation, lend)
        }
        fn header_after<T>(
            &self,
            after: Option<&str>,
            cancellation: &QueryCancellation,
            lend: impl for<'a> FnOnce(Option<Header<'a>>) -> Result<T>,
        ) -> ReadResult<T, Infallible> {
            self.0.header_after(after, cancellation, lend)
        }
    }
    let data = collection(
        MIN_ROWS,
        false,
        |i| json!({"f/~":format!("r{}",i%16),"attrs":{"g/~":format!("s{}",i%3)}}),
    );
    let indexes = QueryIndexes::build_fixture(&data).unwrap();
    assert!(indexes.collections["docs"].structured.joint.is_some());
    let source = Selected(ResidentSource {
        collection: &data["docs"],
        indexes: &indexes,
    });
    let query = query(Filter::new().eq(FILTER, "r7"));
    let response = indexes
        .execute(&source, &query, &Limits::default(), &mut query_memory())
        .unwrap();
    assert_eq!(response.aggregates.len(), 1);
    assert_eq!(response.aggregates[0]["values"]["n"], json!(1));
}
