use super::*;
use crate::source_test_utils::{FixtureQueries, FixtureRecords, pending, pending_document};
use crate::{QueryIndexes, SnapshotIndexBuilder, TextResidency, structured};
use kasumi_types::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

type Rows = BTreeMap<String, CollectionState>;

fn slot(i: usize, day: Value) -> Arc<DocumentSlot> {
    pending(Document {
        id: format!("e-{i:06}"),
        version: 1,
        body: json!({"day":day,"amount":i,"region":if i.is_multiple_of(3) {"jp"} else {"uk"}}),
    })
}

fn fixture(n: usize) -> Rows {
    let state = CollectionState {
        definition: Arc::new(CollectionDefinition {
            name: "events".into(),
            schema: json!({"type":"object"}),
            retention_class: CollectionRetentionClass::Operational,
            write_mode: CollectionWriteMode::Mutable,
            strict_read_audit: false,
            indexes: vec![],
        }),
        documents: (0..n)
            .map(|i| (format!("e-{i:06}"), slot(i, json!(i / 5))))
            .collect(),
        archived_documents: Default::default(),
        archived_document_bytes: 0,
        data_epoch: 1,
    };
    BTreeMap::from([("events".into(), state)])
}

fn query(filter: Value) -> QueryRequest {
    serde_json::from_value(json!({"collection":"events","allow_scan":true,"filter":filter}))
        .unwrap()
}

fn planned(indexes: &QueryIndexes, request: &QueryRequest) -> bool {
    let node = structured::plan(&request.filter).unwrap();
    indexes.collections["events"]
        .learned
        .plan(&node, usize::MAX)
        .is_some()
}

fn compare(indexes: &QueryIndexes, rows: &Rows, requests: &[QueryRequest]) {
    let full =
        QueryIndexes::without_learning_for_test(|| QueryIndexes::build_fixture(rows)).unwrap();
    for req in requests {
        let expected = full.execute_fixture(rows, req, &Limits::default()).unwrap();
        assert_eq!(
            indexes
                .execute_fixture(rows, req, &Limits::default())
                .unwrap(),
            expected,
            "{req:?}"
        );
    }
}

#[test]
fn generated_arithmetic_matches_rust_at_boundaries() {
    let points = [0, 1, 2, 255, 4096, 4097, 1 << 31, u32::MAX - 1, u32::MAX];
    for lo in points {
        for hi in points {
            let r = Interval { lo, hi };
            let union = Interval::point(lo).union(Interval::point(hi));
            let expected = (lo.min(hi), lo.max(hi));
            assert_eq!((union.lo, union.hi), expected);
            assert_eq!(
                (kasumi_model_lower(lo, hi), kasumi_model_upper(lo, hi)),
                expected
            );
            let span = hi.saturating_sub(lo);
            assert_eq!(r.span(), span);
            assert_eq!(kasumi_model_span(lo, hi), span);
            for id in points {
                let distance = if lo <= hi {
                    id.abs_diff(id.clamp(lo, hi))
                } else {
                    0
                };
                assert_eq!(r.distance(id), distance);
                assert_eq!(kasumi_model_distance(id, lo, hi), distance);
                let outlier = distance > 4096 && u64::from(distance) > 4 * u64::from(span);
                assert_eq!(r.outlier(id), outlier);
                assert_eq!(kasumi_model_outlier(id, lo, hi), u32::from(outlier));
                for end in points {
                    let other = Interval { lo: id, hi: end };
                    let cost = hi.max(end).saturating_sub(lo.min(id));
                    assert_eq!(r.merge_cost(other), cost);
                    assert_eq!(kasumi_model_merge_cost(lo, hi, id, end), cost);
                    let overlap = lo.max(id) <= hi.min(end);
                    assert_eq!(r.overlaps(other), overlap);
                    assert_eq!(kasumi_model_overlap(lo, hi, id, end), u32::from(overlap));
                }
            }
        }
    }
}

#[test]
fn compacted_leaves_and_complete_filters_match_scan() {
    let rows = fixture(1200);
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let Learner::Active(model) = &indexes.collections["events"].learned else {
        panic!("model unavailable")
    };
    for field in &model.fields {
        assert_eq!(field.state.leaves().len(), LEAVES);
        for (id, slot) in &rows["events"].documents {
            let value = number(pending_document(slot).body.pointer(&field.path).unwrap()).unwrap();
            let id = id[2..].parse::<u32>().unwrap();
            assert!(
                field
                    .state
                    .predict(Interval::point(value))
                    .is_some_and(|r| r.distance(id) == 0)
            );
        }
    }
    let mut requests = vec![
        query(json!({"/day":{"gt":4,"lte":27}, "or":[{"/region":"jp"},{"/amount":{"lt":40}}]})),
        query(json!({"/day":{"lt":0}})),
        query(json!({"/day":{"gt":u32::MAX}})),
        query(json!({"/day":{"gte":8,"lt":8}})),
        query(json!({"/day":u32::MAX})),
        query(json!({"/day":{"gte":7,"lt":11},"not":{"/amount":{"in":[37,45]}}})),
        query(json!({"/day":{"gte":4,"lte":23},"/amount":{"gt":50,"lt":54}})),
        query(json!({"/day":{"gte":10,"lt":13}}))
            .sort_desc("/amount")
            .select(["/day"]),
        query(json!({"/day":{"lt":3}})).aggregate("count", Aggregation::count()),
        query(json!({"not":{"/day":3}})),
        query(json!({"or":[{"/day":8},{"/day":40}]})),
    ];
    assert!(planned(&indexes, &requests[0]));
    assert!(!planned(&indexes, requests.last().unwrap()));
    requests.extend((0..245).step_by(7).map(|i| query(json!({"/day":i}))));
    compare(&indexes, &rows, &requests);
}

#[test]
fn changes_keep_old_snapshots_and_cover_exceptions_and_holes() {
    let rows = fixture(512);
    let base = QueryIndexes::build_fixture(&rows).unwrap();
    let mut next = rows.clone();
    let mut changed = BTreeSet::new();
    let collection = next.get_mut("events").unwrap();
    for (i, day) in [(99999, 1), (301, 1), (88, 2)] {
        let id = format!("e-{i:06}");
        collection.documents.insert(id.clone(), slot(i, json!(day)));
        changed.insert(id);
    }
    collection.documents.remove("e-000005");
    changed.insert("e-000005".to_string());
    let updated = base
        .update_fixture(&rows, &next, &BTreeMap::from([("events".into(), changed)]))
        .unwrap();
    let requests = [
        query(json!({"/day":1})),
        query(json!({"/day":2})),
        query(json!({"/day":60})),
        query(json!({"/amount":99999})),
    ];
    assert!(planned(&updated, &requests[0]));
    let node = structured::plan(&requests[0].filter).unwrap();
    let windows = updated.collections["events"]
        .learned
        .plan(&node, usize::MAX)
        .unwrap()
        .windows(&mut [0; EXCEPTIONS])
        .collect::<Vec<_>>();
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[1].lo, 99999);
    compare(&updated, &next, &requests);
    compare(&base, &rows, &requests);

    let mut restored = SnapshotIndexBuilder::default();
    restored.add_collection(&next["events"].definition).unwrap();
    for doc in next["events"].documents.values() {
        restored
            .add_document("events", pending_document(doc))
            .unwrap();
    }
    let rebuilt = restored.finish(TextResidency::Resident).unwrap();
    assert!(planned(&rebuilt, &requests[0]));
    compare(&rebuilt, &next, &requests);

    let mut many = next.clone();
    let mut changed = BTreeSet::new();
    for i in 60000..60000 + EXCEPTIONS + 3 {
        let id = format!("e-{i:06}");
        many.get_mut("events")
            .unwrap()
            .documents
            .insert(id.clone(), slot(i, json!(1)));
        changed.insert(id);
    }
    many.get_mut("events").unwrap().documents.remove("e-099999");
    changed.insert("e-099999".into());
    let crowded = updated
        .update_fixture(&next, &many, &BTreeMap::from([("events".into(), changed)]))
        .unwrap();
    let Learner::Active(model) = &crowded.collections["events"].learned else {
        panic!()
    };
    assert_eq!(
        model
            .fields
            .iter()
            .find(|f| f.path == "/day")
            .unwrap()
            .state
            .exceptions()
            .len(),
        EXCEPTIONS
    );
    compare(&crowded, &many, &requests);
}

#[test]
fn unsupported_values_and_logical_owners_fall_back() {
    let mut rows = fixture(512);
    let req = query(json!({"/day":1}));
    let indexes = QueryIndexes::build_installed_with_residency(
        [FixtureRecords {
            collection: &rows["events"],
        }],
        TextResidency::Directory,
    )
    .unwrap();
    assert!(planned(&indexes, &req));
    compare(&indexes, &rows, std::slice::from_ref(&req));
    // Exponent notation can compare equal to a JSON integer.
    rows.get_mut("events").unwrap().documents.insert(
        "e-000500".into(),
        slot(500, serde_json::from_str("1.00e0").unwrap()),
    );
    let decimal = QueryIndexes::build_fixture(&rows).unwrap();
    assert!(!planned(&decimal, &req));
    compare(&decimal, &rows, std::slice::from_ref(&req));
    let nonuniform = Document {
        id: "different".into(),
        version: 1,
        body: json!({"day":1}),
    };
    rows.get_mut("events")
        .unwrap()
        .documents
        .insert(nonuniform.id.clone(), pending(nonuniform));
    let disabled = QueryIndexes::build_fixture(&rows).unwrap();
    assert_eq!(disabled.learned_bytes_for_test("events"), 0);
    compare(&disabled, &rows, &[req]);
}

#[test]
fn admission_cancellation_and_index_requirement_are_preserved() {
    let rows = fixture(300);
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let mut req = query(json!({"/day":1}));
    let limits = Limits {
        max_query_candidates: 299,
        ..Limits::default()
    };
    assert_eq!(
        indexes
            .execute_fixture(&rows, &req, &limits)
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
    let cancelled = QueryCancellation::after_checks(3);
    assert_eq!(
        indexes
            .execute_with_cancellation_fixture(&rows, &req, &Limits::default(), &cancelled)
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
    req.allow_scan = false;
    assert_eq!(
        indexes
            .execute_fixture(&rows, &req, &Limits::default())
            .unwrap_err()
            .code,
        ErrorCode::IndexRequired
    );
}
