use super::*;
use bytes::Bytes;
use kasumi_types::{DocumentKey, ReadTimeBounds};
use serde_json::json;
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Duration;

fn options() -> SnapshotReadOptions {
    SnapshotReadOptions {
        resources: ClientResources::new(16 << 20, 2).unwrap(),
        limits: ClientDecodeLimits {
            max_request_bytes: 64 << 10,
            max_wire_bytes: 64 << 10,
            max_json_bytes: 64 << 10,
            max_decoded_bytes: 2 << 20,
            ..Default::default()
        },
        deadline: tokio::time::Instant::now() + Duration::from_secs(30),
        expected_incarnation: uuid::Uuid::new_v4(),
    }
}
fn response(call: &Call) -> serde_json::Value {
    json!({"revision":4, "incarnation":call.expected_incarnation, "policy_epoch":1, "schema_epoch":1, "trusted_leader_time_ms":null, "collection_epochs":{}, "documents":[], "queries":[]})
}
#[test]
fn bounded_snapshot_requires_exact_trusted_leader_time_witness() {
    let options = options();
    let call = options.admit().unwrap();
    let input = ReadSnapshotRequest {
        documents: vec![DocumentKey {
            collection: "docs".into(),
            id: "lease".into(),
        }],
        queries: vec![],
        time_bounds: Some(ReadTimeBounds {
            not_before_ms: 100,
            not_after_ms: 200,
        }),
    };
    let expected = Expected::read(&input, &call).unwrap();
    let mut reply = response(&call);
    reply["documents"] = json!([{"key":{"collection":"docs","id":"lease"},"document":null}]);
    for now in [100, 200] {
        reply["trusted_leader_time_ms"] = json!(now);
        expected
            .validate(&serde_json::to_vec(&reply).unwrap(), &call)
            .unwrap();
    }
    for value in [json!(null), json!(99), json!(201)] {
        reply["trusted_leader_time_ms"] = value;
        assert!(
            expected
                .validate(&serde_json::to_vec(&reply).unwrap(), &call)
                .is_err()
        );
    }
    reply
        .as_object_mut()
        .unwrap()
        .remove("trusted_leader_time_ms");
    assert!(
        expected
            .validate(&serde_json::to_vec(&reply).unwrap(), &call)
            .is_err()
    );
    let mut inverted = input;
    inverted.time_bounds = Some(ReadTimeBounds {
        not_before_ms: 201,
        not_after_ms: 200,
    });
    assert!(Expected::read(&inverted, &call).is_err());
}
#[test]
fn snapshot_and_json_reads_share_admission_but_only_snapshots_bind_an_incarnation() {
    let mut snapshot = options();
    let limits = snapshot.limits;
    let resources = ClientResources::new(limits.accounted_bytes().unwrap(), 1).unwrap();
    snapshot.resources = resources.clone();
    let json = JsonReadOptions {
        resources: resources.clone(),
        limits,
        deadline: snapshot.deadline,
    };
    let call = snapshot.admit().unwrap();
    assert_eq!(
        call.expected_incarnation,
        Some(snapshot.expected_incarnation)
    );
    assert!(json.admit().is_err());
    drop(call);

    let call = json.admit().unwrap();
    assert_eq!(call.expected_incarnation, None);
    assert!(snapshot.admit().is_err());
    drop(call);
    snapshot.expected_incarnation = uuid::Uuid::nil();
    assert!(snapshot.admit().is_err());
    assert_eq!(resources.usage(), ClientResourceUsage::default());
}

#[test]
fn shared_response_retains_exact_original_reservation() {
    let mut options = options();
    options.resources = ClientResources::new(options.limits.accounted_bytes().unwrap(), 1).unwrap();
    let call = options.admit().unwrap();
    let value = AdmittedResponse::new(vec![1u8, 2], &call);
    let clone = value.clone();
    let initial = options.resources.usage();
    assert_eq!(initial.live_owners, 1);
    drop(call);
    drop(value);
    assert!(options.admit().is_err());
    assert_eq!(options.resources.usage(), initial);
    assert_eq!(&**clone, &[1, 2]);
    drop(clone);
    assert_eq!(options.resources.usage(), ClientResourceUsage::default());
}
#[test]
fn exact_points_scope_order_and_revision_are_checked_before_values() {
    let options = options();
    let call = options.admit().unwrap();
    let input = ReadSnapshotRequest {
        documents: vec![DocumentKey {
            collection: "docs".into(),
            id: "a".into(),
        }],
        queries: vec![],
        time_bounds: None,
    };
    let expected = Expected::read(&input, &call).unwrap();
    let mut valid = response(&call);
    valid["documents"] = json!([{"key":{"collection":"docs","id":"a"},"document":{"id":"a","version":4,"body":{"data":[1,2]}}}]);
    let bytes = serde_json::to_vec(&valid).unwrap();
    tokens::admit(&bytes, &call).unwrap();
    expected.validate(&bytes, &call).unwrap();
    for change in 0..5 {
        let mut candidate = valid.clone();
        match change {
            0 => candidate["documents"][0]["key"]["id"] = json!("foreign"),
            1 => candidate["documents"][0]["document"]["version"] = json!(5),
            2 => candidate["incarnation"] = json!(uuid::Uuid::new_v4()),
            3 => candidate["documents"]
                .as_array_mut()
                .unwrap()
                .push(valid["documents"][0].clone()),
            _ => candidate["queries"] = json!([{}]),
        }
        assert!(
            expected
                .validate(&serde_json::to_vec(&candidate).unwrap(), &call)
                .is_err()
        );
    }
    let lease = SnapshotLease {
        lease_id: uuid::Uuid::new_v4().to_string(),
        incarnation: call.expected_incarnation.unwrap().to_string(),
        revision: 4,
        policy_epoch: 1,
        schema_epoch: 1,
        ttl_ms: 1000,
    };
    let scan = Expected::Scan {
        lease: lease.clone(),
        collection: "docs".into(),
        after: Some("a".into()),
        limit: 2,
    };
    let mut page = json!({"snapshot":lease,"collection":"docs","data_epoch":4,"documents":[{"id":"b","version":4,"body":{}}],"next_after_id":"b"});
    scan.validate(&serde_json::to_vec(&page).unwrap(), &call)
        .unwrap();
    page["documents"][0]["id"] = json!("a");
    assert!(
        scan.validate(&serde_json::to_vec(&page).unwrap(), &call)
            .is_err()
    );
    page["documents"][0]["id"] = json!("b");
    page["data_epoch"] = json!(3);
    assert!(
        scan.validate(&serde_json::to_vec(&page).unwrap(), &call)
            .is_err()
    );
    page["data_epoch"] = json!(5);
    assert!(
        scan.validate(&serde_json::to_vec(&page).unwrap(), &call)
            .is_err()
    );
}

fn mixed_read(call: &Call) -> (Expected, String) {
    let request = ReadSnapshotRequest {
        documents: ["a", "missing", "b"]
            .map(|id| DocumentKey {
                collection: "docs".into(),
                id: id.into(),
            })
            .to_vec(),
        queries: vec![kasumi_types::QueryRequest::new("docs").limit(2)],
        time_bounds: None,
    };
    let mut reply = response(call);
    reply["collection_epochs"] = json!({"docs":3});
    reply["documents"] = json!([
        {"key":request.documents[0],"document":{"id":"a","version":3,"body":"x".repeat(8193)}},
        {"key":request.documents[1],"document":null},
        {"key":request.documents[2],"document":{"id":"b","version":2,"body":"\"\\\n💳"}}
    ]);
    // Keep the exact wire spelling of escaped keys and arbitrary-precision numbers.
    let rows = r#"[
        {"id":"first","version":3,"score":0.5,"body":{"\u0024serde_json::private::Number":"123"}},
        {"id":"last","version":1,"score":null,"body":[{"$serde_json::private::RawValue":"[1]"},123456789012345678901234567890]}
    ]"#;
    reply["queries"] = json!([{"revision":4,"rows":"ROWS","aggregates":[],"cursor":null}]);
    let wire = reply.to_string().replace(r#""ROWS""#, rows);
    (Expected::read(&request, call).unwrap(), wire)
}

#[test]
fn mixed_snapshot_keeps_absences_and_literal_bodies_in_order() {
    let call = options().admit().unwrap();
    let (expected, wire) = mixed_read(&call);
    tokens::admit(wire.as_bytes(), &call).unwrap();
    let semantic::Decoded::Read(result) = expected.decode(wire.as_bytes(), &call).unwrap() else {
        panic!("wrong snapshot kind")
    };
    let [first, missing, last] = result.documents.as_slice() else {
        panic!("wrong point count")
    };
    assert_eq!(first.document.as_ref().unwrap().body, "x".repeat(8193));
    assert_eq!(missing.key.id, "missing");
    assert!(missing.document.is_none());
    assert_eq!(last.document.as_ref().unwrap().body, "\"\\\n💳");
    let rows = &result.queries[0].rows;
    assert_eq!(rows[0].score, Some(0.5));
    assert_eq!(rows[0].body["$serde_json::private::Number"], "123");
    assert_eq!(rows[1].body[0]["$serde_json::private::RawValue"], "[1]");
    assert_eq!(
        rows[1].body[1].as_number().unwrap().to_string(),
        "123456789012345678901234567890"
    );
}

#[test]
fn late_header_errors_precede_materializing_the_first_point() {
    let call = options().admit().unwrap();
    let (expected, wire) = mixed_read(&call);
    // After admission, make decoding the first body fail observably. A malformed
    // final header must still be rejected before that body is touched.
    let mut limited = call.clone();
    limited.limits.max_string_bytes = 128;
    let rejection = |input: &str| {
        tokens::admit(input.as_bytes(), &call).unwrap();
        let Err(error) = expected.decode(input.as_bytes(), &limited) else {
            panic!("unexpected successful snapshot")
        };
        error.grpc_code()
    };
    assert_eq!(rejection(&wire), tonic::Code::ResourceExhausted);
    for invalid in [
        wire.replacen(r#""id":"b""#, r#""id":"foreign""#, 1),
        wire.replace(r#""id":"last""#, r#""id":"first""#),
        wire.replace(r#""id":"last""#, r#""id":"last","id":"last""#),
        wire.replace(r#""version":2"#, r#""version":2,"version":2"#),
    ] {
        assert_eq!(rejection(&invalid), tonic::Code::DataLoss);
    }
}

struct Hooks {
    entered: tokio::sync::oneshot::Sender<()>,
    release: mpsc::Receiver<()>,
    panic: bool,
}
static HOOKS: OnceLock<Mutex<Option<Hooks>>> = OnceLock::new();
struct PausedValue;
impl SnapshotOutput for PausedValue {
    fn from_decoded(_: semantic::Decoded) -> Result<Self, ClientError> {
        let hooks = HOOKS.get().unwrap().lock().unwrap().take().unwrap();
        hooks.entered.send(()).ok();
        hooks.release.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(!hooks.panic, "injected owned decoder panic");
        Ok(Self)
    }
}
#[tokio::test]
async fn cancelled_and_panicking_decoder_keeps_charge_until_actual_worker_exit() {
    for mode in 0..3 {
        let panic = mode == 1;
        let mut options = options();
        if mode == 2 {
            options.deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        }
        let call = options.admit().unwrap();
        let mut waiter = Some(call.waiter());
        let prepared = prepare_read(
            &ReadSnapshotRequest {
                documents: vec![],
                queries: vec![],
                time_bounds: None,
            },
            &call,
        )
        .unwrap();
        let bytes = Bytes::from(serde_json::to_vec(&response(&call)).unwrap());
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (release, wait) = mpsc::channel();
        *HOOKS.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(Hooks {
            entered,
            release: wait,
            panic,
        });
        let worker = decode_wire::<PausedValue>(
            transport::Wire {
                bytes,
                call: call.clone(),
            },
            prepared,
        );
        drop(call);
        tokio::time::timeout(Duration::from_secs(5), observed)
            .await
            .unwrap()
            .unwrap();
        if mode == 2 {
            // The actual worker has entered its final conversion; expiration
            // must still fence release when the conversion completes.
            tokio::time::sleep_until(options.deadline).await;
        }
        if mode != 2 {
            drop(waiter.take());
        }
        assert_eq!(options.resources.usage().live_owners, 1);
        release.send(()).unwrap();
        let result = worker.await;
        if panic {
            assert!(result.is_err());
        } else {
            assert!(result.unwrap().is_err());
        }
        assert_eq!(options.resources.usage(), ClientResourceUsage::default());
        drop(waiter);
    }
}

#[test]
fn literal_marker_keys_and_nested_payloads_round_trip_as_ordinary_documents() {
    let options = options();
    let call = options.admit().unwrap();
    let raw = br#"{"$serde_json::private::RawValue":"[null,null]","\u0024serde_json::private::Number":"123456789012345678901234567890","ordinary":{"values":[1,true,null,"text"]}}"#;
    tokens::admit(raw, &call).unwrap();
    let literal = tokens::literal(raw, &call).unwrap();
    let object = literal.as_object().unwrap();
    assert_eq!(
        object["$serde_json::private::RawValue"].as_str(),
        Some("[null,null]")
    );
    assert_eq!(
        object["$serde_json::private::Number"].as_str(),
        Some("123456789012345678901234567890")
    );
    assert_eq!(object["ordinary"]["values"], json!([1, true, null, "text"]));
    let repeated = tokens::literal(&serde_json::to_vec(&literal).unwrap(), &call).unwrap();
    assert_eq!(literal, repeated);
    let input = ReadSnapshotRequest {
        documents: vec![DocumentKey {
            collection: "docs".into(),
            id: "a".into(),
        }],
        queries: vec![],
        time_bounds: None,
    };
    let expected = Expected::read(&input, &call).unwrap();
    let mut outer = response(&call);
    outer["documents"] = json!([{"key":{"collection":"docs","id":"a"},"document":{"id":"a","version":4,"body":literal.clone()}}]);
    let outer = serde_json::to_vec(&outer).unwrap();
    tokens::admit(&outer, &call).unwrap();
    let semantic::Decoded::Read(result) = expected.decode(&outer, &call).unwrap() else {
        panic!("wrong snapshot kind")
    };
    assert_eq!(result.documents[0].document.as_ref().unwrap().body, literal);
}

#[test]
fn outbound_borrowed_walk_and_nil_scope_fail_before_encoding_growth() {
    let mut options = options();
    options.limits.max_depth = 3;
    let call = options.admit().unwrap();
    let mut value = json!("leaf");
    for _ in 0..8 {
        value = serde_json::Value::Array(vec![value]);
    }
    assert!(request::admit(&value, &call).is_err());
    assert!(encode(&value, &call).is_err());
    drop(call);
    options.expected_incarnation = uuid::Uuid::nil();
    assert!(options.admit().is_err());
    assert_eq!(options.resources.usage(), ClientResourceUsage::default());
}

#[tokio::test]
async fn parser_error_payload_drops_before_worker_admission_is_released() {
    let options = options();
    let call = options.admit().unwrap();
    let prepared = prepare_read(
        &ReadSnapshotRequest {
            documents: vec![],
            queries: vec![],
            time_bounds: None,
        },
        &call,
    )
    .unwrap();
    let mut reply = response(&call);
    // Unknown-field diagnostics from stock metadata Deserialize would otherwise
    // retain this peer-controlled field name after the owned worker exits.
    reply
        .as_object_mut()
        .unwrap()
        .insert("x".repeat(16 << 10), json!(0));
    let wire = transport::Wire {
        bytes: Bytes::from(serde_json::to_vec(&reply).unwrap()),
        call: call.clone(),
    };
    let worker = decode_wire::<SnapshotReadResponse>(wire, prepared);
    drop(call);
    let error = worker.await.unwrap().unwrap_err();
    assert!(matches!(
        error,
        ClientError::DecodeRejected {
            code: tonic::Code::DataLoss,
            reason: "native JSON failed validation",
            database: None,
        }
    ));
    assert_eq!(options.resources.usage(), ClientResourceUsage::default());
}

#[test]
fn transport_error_retains_code_without_peer_message_details_or_metadata() {
    let options = options();
    let call = options.admit().unwrap();
    let mut status = tonic::Status::with_details(
        tonic::Code::Unavailable,
        "peer text".repeat(4096),
        Bytes::from(vec![42; 16 << 10]),
    );
    status
        .metadata_mut()
        .insert("peer-data", "x".repeat(16 << 10).parse().unwrap());
    let error = normalize(ClientError::Transport(status));
    assert_eq!(options.resources.usage().live_owners, 1);
    drop(call);
    assert!(matches!(
        error,
        ClientError::DecodeRejected {
            code: tonic::Code::Unavailable,
            reason: "native transport failed",
            database: None,
        }
    ));
    assert_eq!(options.resources.usage(), ClientResourceUsage::default());
    // A Kasumi status keeps its closed error code, never its peer message.
    let status = tonic::Status::with_details(
        tonic::Code::FailedPrecondition,
        "peer text",
        Bytes::from(br#"{"code":"INDEX_REQUIRED","message":"declare an index"}"#.to_vec()),
    );
    let error = normalize(ClientError::Transport(status));
    assert_eq!(error.code(), Some(kasumi_types::ErrorCode::IndexRequired));
    assert!(!error.to_string().contains("peer text"));
}

#[test]
fn snapshot_groups_follow_the_query_limit_and_the_client_budget() {
    let mut options = options();
    options.limits.max_rows = 2;
    let call = options.admit().unwrap();
    let mut reply = response(&call);
    reply["collection_epochs"] = json!({"docs":4});
    reply["queries"] = json!([{"revision":4,"rows":[],"cursor":null,"aggregates":[
        {"group":{"region":"eu"},"values":{"n":3}},
        {"group":{"region":"jp"},"values":{"n":1}}
    ]}]);
    let bytes = serde_json::to_vec(&reply).unwrap();
    for limit in [None, Some(1), Some(2), Some(3)] {
        let mut query = kasumi_types::QueryRequest::new("docs")
            .group_by(["/region"])
            .aggregate("n", kasumi_types::Aggregation::count())
            .sort_desc("/values/n");
        query.limit = limit;
        let input = ReadSnapshotRequest {
            documents: vec![],
            queries: vec![query],
            time_bounds: None,
        };
        let expected = Expected::read(&input, &call);
        if limit == Some(3) {
            assert!(expected.is_err());
        } else {
            let decoded = expected.unwrap().decode(&bytes, &call);
            assert_eq!(decoded.is_ok(), limit != Some(1));
        }
    }
}

#[test]
fn snapshot_groups_beyond_the_client_budget_are_its_refusal_not_corruption() {
    let mut options = options();
    options.limits.max_rows = 2;
    let call = options.admit().unwrap();
    let mut reply = response(&call);
    reply["collection_epochs"] = json!({"docs":4});
    reply["queries"] = json!([{"revision":4,"rows":[],"cursor":null,"aggregates":[
        {"group":{"region":"eu"},"values":{"n":3}},
        {"group":{"region":"jp"},"values":{"n":2}},
        {"group":{"region":"us"},"values":{"n":1}}
    ]}]);
    let bytes = serde_json::to_vec(&reply).unwrap();
    for (limit, code) in [
        // Without a limit the server may return every group: three exceed
        // this client's budget of two, as an ordinary query reports it.
        (None, tonic::Code::ResourceExhausted),
        // Three groups for a limit of two break the server's contract.
        (Some(2), tonic::Code::DataLoss),
    ] {
        let mut query = kasumi_types::QueryRequest::new("docs")
            .group_by(["/region"])
            .aggregate("n", kasumi_types::Aggregation::count())
            .sort_desc("/values/n");
        query.limit = limit;
        let input = ReadSnapshotRequest {
            documents: vec![],
            queries: vec![query],
            time_bounds: None,
        };
        let Err(error) = Expected::read(&input, &call).unwrap().decode(&bytes, &call) else {
            panic!("{limit:?}: three groups decoded");
        };
        assert_eq!(error.grpc_code(), code, "{limit:?}: {error}");
    }
}

#[test]
fn query_rows_cannot_advance_beyond_their_collection_epoch() {
    let options = options();
    let call = options.admit().unwrap();
    let input = ReadSnapshotRequest {
        documents: vec![],
        queries: vec![
            serde_json::from_value(json!({"collection":"docs", "limit":2, "allow_scan":true}))
                .unwrap(),
        ],
        time_bounds: None,
    };
    let expected = Expected::read(&input, &call).unwrap();
    let mut reply = response(&call);
    reply["revision"] = json!(10);
    reply["collection_epochs"] = json!({"docs":2});
    reply["queries"] = json!([{"revision":10,"rows":[{"id":"a","version":9,"body":{"value":"too new for this collection"},"score":null}],"aggregates":[],"cursor":null}]);
    let bytes = serde_json::to_vec(&reply).unwrap();
    tokens::admit(&bytes, &call).unwrap();
    assert!(expected.validate(&bytes, &call).is_err());
    assert!(expected.decode(&bytes, &call).is_err());
    reply["queries"][0]["rows"][0]["version"] = json!(2);
    let bytes = serde_json::to_vec(&reply).unwrap();
    tokens::admit(&bytes, &call).unwrap();
    expected.validate(&bytes, &call).unwrap();
    let semantic::Decoded::Read(decoded) = expected.decode(&bytes, &call).unwrap() else {
        panic!("wrong snapshot kind")
    };
    assert_eq!(decoded.queries[0].rows[0].version, 2);
    assert_eq!(decoded.collection_epochs["docs"], 2);
}

#[test]
fn shared_document_bridge_retains_real_decode_owner_and_drains_after_last_clone() {
    let mut options = options();
    options.resources = ClientResources::new(options.limits.accounted_bytes().unwrap(), 1).unwrap();
    let call = options.admit().unwrap();
    let raw = br#"{"amount":90071992547409931234567890.123456789,"nested":{"items":[true,null,"value"]},"$serde_json::private::Number":"literal key"}"#;
    tokens::admit(raw, &call).unwrap();
    let value = AdmittedResponse::new(
        kasumi_types::Document {
            id: "one".into(),
            version: 7,
            body: tokens::literal(raw, &call).unwrap(),
        },
        &call,
    );
    let original = value.clone();
    let expected = serde_json::to_vec(&*value).unwrap();
    let initial = options.resources.usage();
    assert_eq!(initial.live_owners, 1);
    let shared = value.into_shared_document();
    assert!(std::ptr::eq(&*original, shared.as_ref()));
    assert_eq!(options.resources.usage(), initial);
    assert_eq!(serde_json::to_vec(&shared).unwrap(), expected);
    let clone = shared.clone();
    assert!(std::ptr::eq(shared.as_ref(), clone.as_ref()));
    // Completion/cancellation does not detach the released immutable payload's
    // charge or make another decode slot available while it is still held.
    drop(call.waiter());
    assert!(call.check().is_err());
    drop(call);
    drop(original);
    drop(shared);
    assert!(options.admit().is_err());
    assert_eq!(options.resources.usage(), initial);
    std::thread::spawn(move || {
        assert_eq!(clone.id, "one");
        assert_eq!(clone.version, 7);
        assert_eq!(
            clone.body["amount"].to_string(),
            "90071992547409931234567890.123456789"
        );
        assert_eq!(clone.body["$serde_json::private::Number"], "literal key");
        drop(clone);
    })
    .join()
    .unwrap();
    assert_eq!(options.resources.usage(), ClientResourceUsage::default());
    drop(options.admit().unwrap());
    assert_eq!(options.resources.usage(), ClientResourceUsage::default());
}
