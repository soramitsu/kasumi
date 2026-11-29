use super::*;
use crate::{ClientDecodeLimits, ClientResources};
use kasumi_types::{
    ChangeEvent, ChangeFeedCursor, ChangeFeedStart, CollectionDefinition, CollectionRetentionClass,
    CollectionWriteMode, Document, Mutation, Precondition, SchemaChange, SchemaCollection,
    SecurityAuditRecord, SecurityEvent, SecurityEventKind, SecurityOutcome,
};
use prost::Message;
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Duration};

fn read_options() -> JsonReadOptions {
    JsonReadOptions {
        resources: ClientResources::new(256 << 20, 8).unwrap(),
        limits: ClientDecodeLimits {
            max_request_bytes: 64 << 10,
            max_wire_bytes: 512 << 10,
            max_json_bytes: 512 << 10,
            max_depth: 32,
            max_nodes: 5000,
            max_string_bytes: 64 << 10,
            max_number_bytes: 1024,
            max_rows: 100,
            max_decoded_bytes: 16 << 20,
        },
        deadline: tokio::time::Instant::now() + Duration::from_secs(30),
    }
}
fn body() -> Value {
    json!({
        "number": {"$serde_json::private::Number":"7"},
        "raw": {"$serde_json::private::RawValue":"not JSON"},
        "deep_text": {"$serde_json::private::RawValue":format!("{}0{}", "[".repeat(256), "]".repeat(256))},
        "integer": "340282366920938463463374607431768211456".parse::<serde_json::Number>().unwrap(),
        "decimal": "90071992547409931234567890.123456789".parse::<serde_json::Number>().unwrap(),
        "exponent": "1e400".parse::<serde_json::Number>().unwrap()
    })
}
fn query_request() -> QueryRequest {
    QueryRequest::new("docs").allow_scan().limit(10)
}
fn aggregate_wire(body: &Value) -> Vec<u8> {
    proto::QueryResponse {
        revision: 4,
        rows: vec![],
        aggregates_json: vec![serde_json::to_vec(body).unwrap()],
        cursor: None,
    }
    .encode_to_vec()
}
fn query_wire(body: &Value, count: usize) -> Vec<u8> {
    proto::QueryResponse {
        revision: 4,
        rows: (0..count)
            .map(|i| proto::QueryRow {
                document: Some(proto::Document {
                    id: format!("id-{i}"),
                    version: 4,
                    body_json: serde_json::to_vec(body).unwrap(),
                }),
                score: None,
            })
            .collect(),
        aggregates_json: vec![],
        cursor: Some("opaque-original".into()),
    }
    .encode_to_vec()
}
fn raw<T: serde::Serialize>(value: &T) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}
#[test]
fn ordinary_query_preserves_literal_keys_numbers_and_original_page_revision() {
    let options = read_options();
    let call = options.admit().unwrap();
    let request = query_request();
    let expected = body();
    let bytes = query_wire(&expected, 2);
    let response = wire::query(&bytes, &request, Some(4), &call).unwrap();
    assert_eq!(response.rows[0].body, expected);
    assert!(response.aggregates.is_empty());
    assert!(wire::query(&bytes, &request, Some(3), &call).is_err());
    // Aggregate queries carry only groups; mixed or paged replies are rejected.
    let totals = QueryRequest::new("docs").aggregate("n", Aggregation::count());
    let groups = wire::query(&aggregate_wire(&expected), &totals, Some(4), &call).unwrap();
    assert_eq!(groups.aggregates, vec![expected.clone()]);
    assert!(wire::query(&bytes, &totals, Some(4), &call).is_err());
    assert!(wire::query(&aggregate_wire(&expected), &request, Some(4), &call).is_err());
    let prepared = prepare_query_page(&request, "opaque-original", 4, &call).unwrap();
    let response: QueryResponse = decode(&bytes, &prepared, &call).unwrap();
    assert_eq!(response.revision, 4);
    let mut small = options.clone();
    small.limits.max_string_bytes = 3;
    assert!(
        prepare_query_page(
            &request,
            "oversized-original-cursor",
            4,
            &small.admit().unwrap()
        )
        .is_err()
    );
}
#[test]
fn grouped_query_admits_only_the_requested_number_of_results() {
    let mut options = read_options();
    options.limits.max_rows = 2;
    let call = options.admit().unwrap();
    let query = QueryRequest::new("invoices")
        .group_by(["/region"])
        .aggregate("n", Aggregation::count())
        .sort_desc("/values/n");
    let groups = proto::QueryResponse {
        revision: 4,
        rows: vec![],
        aggregates_json: vec![
            raw(&json!({"group":{"region":"eu"},"values":{"n":3}})),
            raw(&json!({"group":{"region":"jp"},"values":{"n":1}})),
        ],
        cursor: None,
    }
    .encode_to_vec();
    for limit in [None, Some(1), Some(2), Some(3), Some(0)] {
        let query = QueryRequest {
            limit,
            ..query.clone()
        };
        let literal = serde_json::value::to_raw_value(&query).unwrap();
        let admissible = matches!(limit, None | Some(1 | 2));
        // A zero limit reaches the server, which refuses it as an invalid
        // argument; only more groups than this client admits stop here.
        assert_eq!(
            prepare_query(&query, None, &call).is_ok(),
            admissible || limit == Some(0)
        );
        assert_eq!(inputs::query(&literal, &call).is_ok(), admissible);
        if admissible {
            assert_eq!(
                wire::query(&groups, &query, None, &call).is_ok(),
                limit != Some(1)
            );
        }
    }
}
#[test]
fn query_budget_is_aggregate_across_rows_and_ignored_wire_is_rejected() {
    let mut options = read_options();
    let expected = json!({"x":"data"});
    let bytes = query_wire(&expected, 2);
    options.limits.max_nodes = 20;
    let call = options.admit().unwrap();
    assert!(wire::query(&bytes, &query_request(), None, &call).is_err());
    drop(call);
    options.limits.max_nodes = 5000;
    options.limits.max_decoded_bytes = 9000;
    assert!(wire::query(&bytes, &query_request(), None, &options.admit().unwrap()).is_err());
    let mut options = read_options();
    options.limits.max_json_bytes = raw(&expected).len() * 2 - 1;
    assert!(wire::query(&bytes, &query_request(), None, &options.admit().unwrap()).is_err());
    let mut wire = query_wire(&expected, 1);
    wire.extend([40, 0]);
    assert!(
        wire::query(
            &wire,
            &query_request(),
            None,
            &read_options().admit().unwrap()
        )
        .is_err()
    );
}
#[test]
fn numeric_lexeme_and_request_clone_work_are_admitted_before_construction() {
    let mut options = read_options();
    options.limits.max_number_bytes = 8;
    let call = options.admit().unwrap();
    let large = "340282366920938463463374607431768211456"
        .parse::<serde_json::Number>()
        .unwrap();
    let request = query_request().filter(Filter::new().eq("/x", Value::Number(large)));
    assert!(prepare_query(&request, None, &call).is_err());
    assert!(wire::query(&query_wire(&body(), 1), &query_request(), None, &call).is_err());
    drop(call);
    assert_eq!(options.resources.usage().live_owners, 0);
    let mut options = read_options();
    options.limits.max_decoded_bytes = 512;
    let call = options.admit().unwrap();
    assert!(prepare_query(&query_request(), None, &call).is_err());
}
#[test]
fn numeric_request_lexemes_do_not_consume_literal_string_key_limits() {
    let mut options = read_options();
    options.limits.max_string_bytes = 1;
    options.limits.max_number_bytes = 3;
    let call = options.admit().unwrap();
    let value = Value::Number("123".parse().unwrap());
    assert_eq!(snapshot_decode::encode(&value, &call).unwrap(), b"123");
    let value = Value::Number("1234".parse().unwrap());
    assert!(snapshot_decode::encode(&value, &call).is_err());
    assert!(snapshot_decode::encode(&Value::String("123".into()), &call).is_err());
    assert!(snapshot_decode::encode(&json!({"$serde_json::private::Number":"1"}), &call).is_err());
    assert!(
        snapshot_decode::encode(&json!({"$serde_json::private::RawValue":"1"}), &call).is_err()
    );
    drop(call);
    options.limits.max_string_bytes = 64;
    options.limits.max_number_bytes = 1;
    let call = options.admit().unwrap();
    let literal = json!({"$serde_json::private::Number":"1234"});
    assert_eq!(
        snapshot_decode::encode(&literal, &call).unwrap(),
        raw(&literal)
    );
    let literal = json!({"$serde_json::private::RawValue":"1234"});
    assert_eq!(
        snapshot_decode::encode(&literal, &call).unwrap(),
        raw(&literal)
    );
}
#[test]
fn change_feed_schema_and_audit_construct_values_from_literal_spans() {
    let options = read_options();
    let call = options.admit().unwrap();
    let expected = body();
    let feed_request = ReadChangeFeed {
        collections: BTreeSet::from(["docs".into()]),
        start: ChangeFeedStart::Beginning,
        limit: 10,
    };
    let event = ChangeFeedPage::Events {
        revision: 4,
        first_available_sequence: 1,
        head_sequence: 1,
        events: vec![ChangeEvent {
            sequence: 1,
            revision: 4,
            ordinal: 0,
            commit_event_count: 1,
            collection: "docs".into(),
            id: "a".into(),
            document: Some(Document {
                id: "a".into(),
                version: 4,
                body: expected.clone(),
            }),
        }],
        next: ChangeFeedCursor {
            tenant: "tenant".into(),
            incarnation: uuid::Uuid::new_v4().to_string(),
            principal: "owner".into(),
            collections: feed_request.collections.clone(),
            after_sequence: 1,
        },
        caught_up: true,
    };
    let prepared = Prepared {
        input: vec![],
        kind: Kind::Feed(feed_request),
        path: "",
        _owner: call.clone(),
    };
    let decoded: ChangeFeedPage = decode(&raw(&event), &prepared, &call).unwrap();
    let ChangeFeedPage::Events { events, .. } = decoded else {
        panic!("feed kind changed")
    };
    assert_eq!(events[0].document.as_ref().unwrap().body, expected);
    let definition = CollectionDefinition {
        name: "docs".into(),
        write_mode: CollectionWriteMode::Mutable,
        retention_class: CollectionRetentionClass::Operational,
        schema: expected.clone(),
        indexes: vec![],
        strict_read_audit: false,
    };
    let schema = SchemaSnapshot {
        incarnation: uuid::Uuid::new_v4().to_string(),
        revision: 4,
        policy_epoch: 1,
        schema_epoch: 1,
        collections: [(
            "docs".into(),
            Some(SchemaCollection {
                definition,
                data_epoch: 4,
                archived_document_count: 0,
            }),
        )]
        .into(),
    };
    let prepared = Prepared {
        input: vec![],
        kind: Kind::Schema(ReadSchema::Named {
            collections: BTreeSet::from(["docs".into()]),
        }),
        path: "",
        _owner: call.clone(),
    };
    let decoded: SchemaSnapshot = decode(&raw(&schema), &prepared, &call).unwrap();
    assert_eq!(
        decoded.collections["docs"]
            .as_ref()
            .unwrap()
            .definition
            .schema,
        expected
    );
    let audit = audit_page(1);
    let decoded: SecurityAuditPage = decode(&raw(&audit), &audit_request(1, &call), &call).unwrap();
    assert_eq!(decoded, audit);
}
fn audit_record(sequence: u64) -> SecurityAuditRecord {
    SecurityAuditRecord {
        format: kasumi_types::SECURITY_AUDIT_RECORD_FORMAT,
        sequence,
        timestamp_ms: 1_700_000_000_000 + sequence,
        event: SecurityEvent {
            kind: SecurityEventKind::AccessDenied,
            principal: Some("principal".into()),
            tenant: Some("tenant-a".into()),
            request_id: format!("request-{sequence}"),
            outcome: SecurityOutcome::Denied,
        },
        transport: None,
    }
}
fn audit_page(count: u64) -> SecurityAuditPage {
    let records = (0..count).map(audit_record).collect::<Vec<_>>();
    SecurityAuditPage {
        stream_id: uuid::Uuid::from_u128(11),
        through_sequence: count + 1,
        next_sequence: count,
        snapshot_segments: 0,
        snapshot_head: None,
        snapshot_tail_sha256: Some(audit_record(count).sha256().unwrap()),
        previous_record_sha256: records.last().map(|record| record.sha256().unwrap()),
        records,
    }
}
fn audit_request(limit: u16, call: &Call) -> Prepared {
    Prepared {
        input: vec![],
        kind: Kind::Audit(SecurityAuditExportRequest {
            cursor: None,
            limit,
        }),
        path: "",
        _owner: call.clone(),
    }
}
#[test]
fn security_audit_pages_accept_only_exact_typed_bounded_records() {
    let call = read_options().admit().unwrap();
    let page = audit_page(2);
    let prepared = audit_request(2, &call);
    let decoded: SecurityAuditPage = decode(&raw(&page), &prepared, &call).unwrap();
    assert_eq!(decoded, page);
    let mut value = serde_json::to_value(&page).unwrap();
    // An untyped document-bearing row is never a service audit record.
    let mut untyped = value.clone();
    untyped["records"][1] = json!({"sequence":1,"body":body()});
    assert!(decode::<SecurityAuditPage>(&raw(&untyped), &prepared, &call).is_err());
    let mut unknown = value.clone();
    unknown["records"][1]["event"]["document"] = json!({"secret":true});
    assert!(decode::<SecurityAuditPage>(&raw(&unknown), &prepared, &call).is_err());
    let mut implicit = value.clone();
    implicit["records"][1]
        .as_object_mut()
        .unwrap()
        .remove("transport");
    assert!(decode::<SecurityAuditPage>(&raw(&implicit), &prepared, &call).is_err());
    for field in [
        "snapshot_head",
        "snapshot_tail_sha256",
        "previous_record_sha256",
        "snapshot_segments",
    ] {
        let mut missing = value.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            decode::<SecurityAuditPage>(&raw(&missing), &prepared, &call).is_err(),
            "{field}"
        );
    }
    // Another spelling of the anchored last record is not its exact encoding.
    let exact = raw(&page);
    let record = raw(&page.records[1]);
    let position = exact
        .windows(record.len())
        .position(|window| window == record.as_slice())
        .unwrap();
    let mut spelled = exact[..position].to_vec();
    spelled.extend_from_slice(b"{ ");
    spelled.extend_from_slice(&exact[position + 1..]);
    assert_eq!(
        serde_json::from_slice::<SecurityAuditPage>(&spelled).unwrap(),
        page
    );
    assert!(decode::<SecurityAuditPage>(&spelled, &prepared, &call).is_err());
    // A row larger than one durable audit event is rejected before decoding.
    value["records"][1]["event"]["request_id"] =
        json!("r".repeat(kasumi_types::MAX_AUDIT_EVENT_BYTES));
    assert!(decode::<SecurityAuditPage>(&raw(&value), &prepared, &call).is_err());
    // More rows than the request admitted are rejected while scanning.
    let mut extra = audit_page(3);
    extra.through_sequence = 4;
    assert!(decode::<SecurityAuditPage>(&raw(&extra), &prepared, &call).is_err());
    // A page that completes its range must end at the captured hot tail.
    let mut complete = audit_page(2);
    complete.through_sequence = 2;
    complete.snapshot_tail_sha256 = complete.previous_record_sha256.clone();
    decode::<SecurityAuditPage>(&raw(&complete), &prepared, &call).unwrap();
    complete.snapshot_tail_sha256 = Some(audit_record(0).sha256().unwrap());
    assert!(decode::<SecurityAuditPage>(&raw(&complete), &prepared, &call).is_err());
}
#[tokio::test]
async fn canonical_intent_helpers_preserve_body_predicates_schema_and_exact_digest() {
    let options = read_options();
    let expected = body();
    let batch = MutationBatch {
        idempotency_key: "intent".into(),
        read_set: vec![],
        operations: vec![Mutation::Put {
            collection: "docs".into(),
            id: "a".into(),
            body: expected.clone(),
            expected: Precondition::Absent,
        }],
    };
    let bytes = raw(&batch);
    let decoded = decode_mutation_json(&bytes, &options).await.unwrap();
    assert_eq!(*decoded, batch);
    let patched = MutationBatch::with_key("patch").patch("docs", "a", expected.clone());
    let decoded_patch = decode_mutation_json(&raw(&patched), &options)
        .await
        .unwrap();
    assert_eq!(*decoded_patch, patched);
    assert_eq!(raw(&*decoded_patch), raw(&patched));
    drop(decoded_patch);
    assert_eq!(decoded.digest().unwrap(), batch.digest().unwrap());
    let clone = decoded.clone();
    drop(decoded);
    assert!(options.resources.usage().accounted_bytes > 0);
    drop(clone);
    let chunk = StagedChunk {
        read_set: vec![],
        operations: batch.operations.clone(),
    };
    let decoded_chunk = decode_staged_chunk_json(&raw(&chunk), &options)
        .await
        .unwrap();
    assert_eq!(raw(&*decoded_chunk), raw(&chunk));
    drop(decoded_chunk);
    let mut query = query_request();
    query.filter = Filter {
        and: vec![Filter::new().eq("/x", expected.clone())],
        ..Filter::default()
    };
    let decoded = decode_query_json(&raw(&query), &options).await.unwrap();
    assert_eq!(*decoded, query);
    drop(decoded);
    let schema = SchemaChangeSet {
        activation_id: "schema".into(),
        expected_incarnation: uuid::Uuid::new_v4().to_string(),
        expected_schema_epoch: 1,
        read_set: vec![],
        changes: vec![SchemaChange::Create {
            definition: CollectionDefinition {
                name: "docs".into(),
                write_mode: CollectionWriteMode::Mutable,
                retention_class: CollectionRetentionClass::Operational,
                schema: expected,
                indexes: vec![],
                strict_read_audit: false,
            },
        }],
    };
    let decoded = decode_schema_change_json(&raw(&schema), &options)
        .await
        .unwrap();
    assert_eq!(raw(&*decoded), raw(&schema));
    drop(decoded);
    let escaped = String::from_utf8(bytes).unwrap().replace('$', "\\u0024");
    assert_eq!(
        *decode_mutation_json(escaped.as_bytes(), &options)
            .await
            .unwrap(),
        batch
    );
    let mut limited = options.clone();
    limited.limits.max_request_bytes = 8;
    assert!(
        decode_mutation_json(escaped.as_bytes(), &limited)
            .await
            .is_err()
    );
    let mut expired = options.clone();
    expired.deadline = tokio::time::Instant::now();
    assert!(decode_query_json(&raw(&query), &expired).await.is_err());
}
fn feed_result(
    value: &Value,
    request: &ReadChangeFeed,
    call: &Call,
) -> Result<ChangeFeedPage, ClientError> {
    let prepared = Prepared {
        input: vec![],
        kind: Kind::Feed(request.clone()),
        path: "",
        _owner: call.clone(),
    };
    decode(&raw(value), &prepared, call)
}
#[test]
fn change_feed_retention_gap_binds_original_position_and_checked_range() {
    let options = read_options();
    let call = options.admit().unwrap();
    let mut request = ReadChangeFeed {
        collections: BTreeSet::from(["docs".into()]),
        start: ChangeFeedStart::After {
            cursor: ChangeFeedCursor {
                tenant: "tenant".into(),
                principal: "reader".into(),
                incarnation: uuid::Uuid::new_v4().to_string(),
                collections: BTreeSet::from(["docs".into()]),
                after_sequence: 5,
            },
        },
        limit: 10,
    };
    let valid = json!({"kind":"retention_gap","first_available_sequence":7,
        "head_sequence":10,"requested_after_sequence":5});
    assert!(feed_result(&valid, &request, &call).is_ok());
    for (field, value) in [
        ("requested_after_sequence", 0),
        ("first_available_sequence", 6),
        ("first_available_sequence", 0),
        ("first_available_sequence", 12),
        ("head_sequence", 4),
        ("head_sequence", u64::MAX),
    ] {
        let mut invalid = valid.clone();
        invalid[field] = json!(value);
        assert!(feed_result(&invalid, &request, &call).is_err(), "{invalid}");
    }
    request.start = ChangeFeedStart::Now;
    assert!(feed_result(&valid, &request, &call).is_err());
    request.start = ChangeFeedStart::Beginning;
    let mut beginning = valid;
    beginning["requested_after_sequence"] = json!(0);
    assert!(feed_result(&beginning, &request, &call).is_ok());
}
#[test]
fn change_feed_events_bind_scope_and_commit_metadata_without_rejecting_filtered_gaps() {
    let options = read_options();
    let call = options.admit().unwrap();
    let mut request = ReadChangeFeed {
        collections: BTreeSet::from(["docs".into()]),
        start: ChangeFeedStart::Beginning,
        limit: 10,
    };
    let valid = json!({"kind":"events","revision":5,"first_available_sequence":1,
    "head_sequence":7,"next":{"tenant":"tenant","principal":"reader",
        "incarnation":uuid::Uuid::new_v4().to_string(),"collections":["docs"],"after_sequence":7},
    "caught_up":true,"events":[
        {"sequence":2,"revision":3,"ordinal":1,"commit_event_count":4,
            "collection":"docs","id":"b","document":null},
        {"sequence":4,"revision":3,"ordinal":3,"commit_event_count":4,
            "collection":"docs","id":"d","document":null},
        {"sequence":6,"revision":5,"ordinal":0,"commit_event_count":2,
            "collection":"docs","id":"f","document":null}
    ]});
    assert!(feed_result(&valid, &request, &call).is_ok());
    for (pointer, value) in [
        ("/next/incarnation", json!(uuid::Uuid::nil().to_string())),
        ("/next/incarnation", json!("invalid")),
        ("/next/tenant", json!("")),
        ("/next/principal", json!("")),
        ("/next/collections", json!(["other"])),
        ("/next/after_sequence", json!(8)),
        ("/first_available_sequence", json!(2)),
        ("/caught_up", json!(false)),
        ("/events/0/id", json!("")),
        ("/events/0/revision", json!(0)),
        ("/events/0/ordinal", json!(2)),
        ("/events/1/ordinal", json!(2)),
        ("/events/1/commit_event_count", json!(5)),
        ("/events/2/revision", json!(2)),
        ("/events/2/commit_event_count", json!(3)),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert!(feed_result(&invalid, &request, &call).is_err(), "{invalid}");
    }
    request.start = ChangeFeedStart::After {
        cursor: serde_json::from_value(valid["next"].clone()).unwrap(),
    };
    let mut resumed = valid.clone();
    resumed["events"] = json!([]);
    assert!(feed_result(&resumed, &request, &call).is_ok());
    resumed["next"]["principal"] = json!("other");
    assert!(feed_result(&resumed, &request, &call).is_err());
    request.start = ChangeFeedStart::Now;
    resumed["next"]["principal"] = json!("reader");
    assert!(feed_result(&resumed, &request, &call).is_ok());
    resumed["next"]["after_sequence"] = json!(6);
    resumed["caught_up"] = json!(false);
    assert!(feed_result(&resumed, &request, &call).is_err());
}
#[test]
fn change_feed_after_image_requires_exact_commit_version_and_identity() {
    let options = read_options();
    let call = options.admit().unwrap();
    let request = ReadChangeFeed {
        collections: BTreeSet::from(["docs".into()]),
        start: ChangeFeedStart::Beginning,
        limit: 10,
    };
    // The current outer revision may be newer, but an event's full after-image
    // must retain precisely its own commit revision and document identity.
    let valid = json!({"kind":"events","revision":5,"first_available_sequence":1,
    "head_sequence":1,"next":{"tenant":"tenant","principal":"reader",
        "incarnation":uuid::Uuid::new_v4().to_string(),"collections":["docs"],"after_sequence":1},
    "caught_up":true,"events":[
        {"sequence":1,"revision":3,"ordinal":0,"commit_event_count":1,
            "collection":"docs","id":"a","document":{"id":"a","version":3,"body":body()}}
    ]});
    let ChangeFeedPage::Events { events, .. } = feed_result(&valid, &request, &call).unwrap()
    else {
        panic!("expected full after-image")
    };
    assert_eq!(events[0].document.as_ref().unwrap().body, body());
    for (pointer, value) in [
        ("/events/0/document/version", json!(0)),
        ("/events/0/document/version", json!(2)),
        ("/events/0/document/version", json!(4)),
        ("/events/0/document/id", json!("other")),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert!(feed_result(&invalid, &request, &call).is_err(), "{invalid}");
    }
    let mut deleted = valid;
    deleted["events"][0]["document"] = Value::Null;
    assert!(feed_result(&deleted, &request, &call).is_ok());
}
#[test]
fn schema_read_rejects_impossible_schema_and_collection_epochs() {
    let options = read_options();
    let call = options.admit().unwrap();
    let prepared = Prepared {
        input: vec![],
        kind: Kind::Schema(ReadSchema::Named {
            collections: BTreeSet::from(["docs".into()]),
        }),
        path: "",
        _owner: call.clone(),
    };
    let valid = json!({"incarnation":uuid::Uuid::new_v4().to_string(),
        "revision":4,"policy_epoch":3,"schema_epoch":2,
        "collections":{"docs":{"definition":{
            "name":"docs","write_mode":"mutable","retention_class":"operational",
            "schema":body(),"indexes":[],"strict_read_audit":false
        },"data_epoch":4,"archived_document_count":0}}});
    let decoded: SchemaSnapshot = decode(&raw(&valid), &prepared, &call).unwrap();
    assert_eq!(
        decoded.collections["docs"]
            .as_ref()
            .unwrap()
            .definition
            .schema,
        body()
    );
    for (pointer, value) in [
        ("/schema_epoch", json!(4)),
        ("/schema_epoch", json!(0)),
        ("/collections/docs/data_epoch", json!(5)),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert!(decode::<SchemaSnapshot>(&raw(&invalid), &prepared, &call).is_err());
    }
    // Requested absent names do not imply the installation has no schemas.
    let mut absent = valid;
    absent["collections"]["docs"] = Value::Null;
    assert!(decode::<SchemaSnapshot>(&raw(&absent), &prepared, &call).is_ok());
    absent["schema_epoch"] = json!(0);
    assert!(decode::<SchemaSnapshot>(&raw(&absent), &prepared, &call).is_ok());
}

#[test]
fn complete_schema_read_decodes_extra_installed_names_and_rejects_null_or_over_budget() {
    let options = read_options();
    let call = options.admit().unwrap();
    let prepared = Prepared {
        input: vec![],
        kind: Kind::Schema(ReadSchema::All {}),
        path: "",
        _owner: call.clone(),
    };
    let installed = |name: &str| {
        json!({"definition":{
        "name":name,"write_mode":"mutable","retention_class":"operational",
        "schema":{"type":"object"},"indexes":[],"strict_read_audit":true
    },"data_epoch":1,"archived_document_count":0})
    };
    let valid = json!({"incarnation":uuid::Uuid::new_v4().to_string(),
        "revision":2,"policy_epoch":1,"schema_epoch":1,
        "collections":{"docs":installed("docs"),"retired":installed("retired")}});
    let decoded: SchemaSnapshot = decode(&raw(&valid), &prepared, &call).unwrap();
    assert_eq!(decoded.collections.len(), 2);
    assert!(decoded.collections.contains_key("retired"));
    let mut null = valid.clone();
    null["collections"]["retired"] = Value::Null;
    assert!(decode::<SchemaSnapshot>(&raw(&null), &prepared, &call).is_err());
    let mut narrow = read_options();
    narrow.limits.max_rows = 1;
    let narrow_call = narrow.admit().unwrap();
    assert!(decode::<SchemaSnapshot>(&raw(&valid), &prepared, &narrow_call).is_err());
    assert!(serde_json::from_value::<ReadSchema>(json!({"collections":["docs"]})).is_err());
    assert!(
        serde_json::from_value::<ReadSchema>(json!({"selection":"all","collections":["docs"]}))
            .is_err()
    );
}

#[test]
fn policy_limits_readback_rejects_foreign_or_extended_identity() {
    let options = read_options();
    let call = options.admit().unwrap();
    let incarnation = uuid::Uuid::new_v4().to_string();
    let request = ReadPolicyLimits {
        tenant: "fi-core-leumi-is2".into(),
        expected_incarnation: incarnation.clone(),
    };
    let prepared = Prepared {
        input: vec![],
        kind: Kind::PolicyLimits(request.clone()),
        path: "",
        _owner: call.clone(),
    };
    let valid = serde_json::to_value(PolicyLimitsSnapshot {
        tenant: request.tenant.clone(),
        incarnation,
        revision: 3,
        policy_epoch: 2,
        schema_epoch: 1,
        policy: kasumi_types::Policy::default(),
        limits: kasumi_types::Limits::default(),
    })
    .unwrap();
    let decoded: PolicyLimitsSnapshot = decode(&raw(&valid), &prepared, &call).unwrap();
    assert_eq!(decoded.tenant, request.tenant);
    for (pointer, value) in [
        ("/tenant", json!("fi-core-hapoalim-is2")),
        ("/incarnation", json!(uuid::Uuid::new_v4().to_string())),
    ] {
        let mut forged = valid.clone();
        *forged.pointer_mut(pointer).unwrap() = value;
        assert!(decode::<PolicyLimitsSnapshot>(&raw(&forged), &prepared, &call).is_err());
    }
    let mut extended = valid;
    extended["credential"] = json!("unexpected");
    assert!(decode::<PolicyLimitsSnapshot>(&raw(&extended), &prepared, &call).is_err());
}
type Pause = (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);
static PAUSE: std::sync::Mutex<Option<Pause>> = std::sync::Mutex::new(None);
fn paused(_: &serde_json::value::RawValue, _: &Call) -> Result<(), ClientError> {
    let (entered, release) = PAUSE.lock().unwrap().take().unwrap();
    entered.send(()).unwrap();
    release.recv().unwrap();
    Ok(())
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_canonical_input_retains_reservation_until_worker_exit() {
    let options = read_options();
    let resources = options.resources.clone();
    let (entered, started) = std::sync::mpsc::channel();
    let (release, resumed) = std::sync::mpsc::channel();
    *PAUSE.lock().unwrap() = Some((entered, resumed));
    let task = tokio::spawn(async move { input(b"{}", &options, paused).await });
    tokio::task::spawn_blocking(move || started.recv_timeout(Duration::from_secs(5)).unwrap())
        .await
        .unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert_eq!(resources.usage().live_owners, 1);
    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while resources.usage().live_owners != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(resources.usage().accounted_bytes, 0);
}

#[tokio::test]
async fn literal_query_decoder_accepts_exactly_what_typed_decoding_accepts() {
    let options = read_options();
    for text in [
        r#"{"collection":"docs"}"#,
        r#"{"collection":"docs","filter":{},"sort":[],"select":[],"allow_scan":false}"#,
        r#"{"collection":"docs","filter":{"/status":"open","/amount":{"gte":10.25,"lt":1e400}},"sort":["-/amount","/id"],"select":["/amount","/customer/name"],"limit":20}"#,
        r#"{"collection":"docs","filter":{"or":[{"/a":null},{"/b":{"in":[1,"x",true]}}],"not":{"/tags":{"contains":"t"}},"and":[{"/c":{"exists":false}}]}}"#,
        r#"{"collection":"docs","filter":{"/x":{"eq":{"$serde_json::private::Number":"7"}}}}"#,
        r#"{"collection":"docs","search":{"index":"body","query":"東京"},"group_by":["/s"],"aggregate":{"n":{"count":"*"},"m":{"avg":"/v","scale":2}}}"#,
        r#"{"collection":"docs","group_by":["/s"],"aggregate":{"n":{"count":"*"}},"sort":["-/values/n","/group/s"],"limit":5}"#,
        r#"{"collection":"docs","limit":null,"cursor":null}"#,
        r#"{"collection":"docs","filter":{"/s":"x"},"sort":["-/at"],"paging":"seek","cursor":"7b7d"}"#,
        r#"{"collection":"docs","paging":"snapshot"}"#,
    ] {
        let typed: QueryRequest = serde_json::from_str(text).unwrap();
        let literal = decode_query_json(text.as_bytes(), &options).await.unwrap();
        assert_eq!(*literal, typed, "{text}");
        assert_eq!(raw(&*literal), raw(&typed), "{text}");
    }
    for text in [
        r#"{"collection":"docs","filter":{"status":"open"}}"#,
        r#"{"collection":"docs","filter":{"/a":1,"/a":2}}"#,
        r#"{"collection":"docs","filter":{"/a":{"gtt":1}}}"#,
        r#"{"collection":"docs","filter":{"/a":[1]}}"#,
        r#"{"collection":"docs","filter":{"/a":{}}}"#,
        r#"{"collection":"docs","filter":{"or":[]}}"#,
        r#"{"collection":"docs","aggregate":{"n":{"count":"*"},"n":{"count":"*"}}}"#,
        r#"{"collection":"docs","projection":["/a"]}"#,
        r#"{"collection":"docs","sort":["amount"]}"#,
        r#"{"collection":"docs","paging":"keyset"}"#,
    ] {
        assert!(
            serde_json::from_str::<QueryRequest>(text).is_err(),
            "{text}"
        );
        assert!(
            decode_query_json(text.as_bytes(), &options).await.is_err(),
            "{text}"
        );
    }
}

#[test]
fn query_page_encoding_matches_the_typed_request_with_its_cursor() {
    for query in [
        query_request(),
        QueryRequest::new("docs")
            .filter(Filter::new().eq("/s", "x").gte("/n", 1))
            .search(TextSearch::new("body", "q").fuzzy(2))
            .sort_desc("/n")
            .select(["/n"])
            .limit(5),
        QueryRequest::new("docs")
            .group_by(["/s"])
            .aggregate("n", Aggregation::count()),
        QueryRequest::new("docs")
            .filter(Filter::new().eq("/s", "x"))
            .sort_asc("/n")
            .limit(5)
            .paging(Paging::Seek),
    ] {
        let mut typed = query.clone();
        typed.cursor = Some("next".into());
        assert_eq!(raw(&BorrowedQuery::new(&query, Some("next"))), raw(&typed));
        assert_eq!(raw(&BorrowedQuery::new(&query, None)), raw(&query));
    }
}
