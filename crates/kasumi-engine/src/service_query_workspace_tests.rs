fn query_memory_node(payload_bytes: u64) -> Arc<NodeAdmission> {
    NodeAdmission::with_fixed_memory(
        crate::test_utils::admission_config_with_bookkeeping(AdmissionConfig {
            high_water_bytes: Some(8 << 30),
            low_water_bytes: Some(7 << 30),
            max_inflight_bytes: Some(payload_bytes),
            max_reservations: 64,
            max_snapshot_startups: 2,
            max_startup_scopes: 2,
            ..Default::default()
        })
        .unwrap(),
        8 << 30,
        0,
    )
    .unwrap()
}

fn query_memory_generation() -> Arc<crate::Generation> {
    let engine = TenantEngine::new(
        "query-memory".into(),
        "incarnation".into(),
        Policy {
            grants: vec![Grant {
                principal: "owner".into(),
                collection: None,
                actions: BTreeSet::from([Action::Read, Action::Admin]),
            }],
            strict_read_audit: false,
        },
        Limits::default(),
    )
    .unwrap();
    let collection = CollectionState {
        definition: std::sync::Arc::new(CollectionDefinition {
            name: "docs".into(),
            write_mode: CollectionWriteMode::Mutable,
            retention_class: CollectionRetentionClass::Operational,
            schema: json!({"type": "object"}),
            indexes: vec![],
            strict_read_audit: false,
        }),
        data_epoch: 7,
        documents: [(
            "a".to_owned(),
            Arc::new(DocumentSlot::Pending(Arc::new(Document {
                id: "a".into(),
                version: 7,
                body: json!({"value": "x".repeat(1024)}),
            }))),
        )]
        .into_iter()
        .collect(),
        archived_documents: Default::default(),
        archived_document_bytes: 0,
    };
    let mut generation = engine
        .generation()
        .unwrap()
        .read_view(BTreeMap::from([("docs".into(), collection)]), vec![]);
    generation.state.revision = 7;
    generation.state.limits.max_result_bytes = 16 << 10;
    generation.state.limits.max_query_candidates = 4;
    generation.state.limits.max_query_groups = 4;
    generation.indexes = Arc::new(crate::index_source::build(&generation.state).unwrap());
    Arc::new(generation)
}

fn query_memory_request() -> QueryRequest {
    serde_json::from_value(json!({"collection": "docs", "allow_scan": true, "limit": 1})).unwrap()
}

fn query_memory_snapshot_work(
    node: &Arc<NodeAdmission>,
    generation: Arc<crate::Generation>,
    request: ReadSnapshotRequest,
) -> (SnapshotWork, Arc<WorkFence>, Arc<tokio::sync::Semaphore>) {
    let cancellation = QueryCancellation::default();
    let fence = Arc::new(WorkFence::default());
    let registration = Arc::new(fence.begin(cancellation.clone()).unwrap());
    let slots = Arc::new(tokio::sync::Semaphore::new(1));
    let mut work = SnapshotWork {
        generation,
        request,
        cancellation: cancellation.clone(),
        deadline: std::time::Instant::now() + kasumi_store::NATIVE_READ_TIMEOUT,
        _permit: slots.clone().try_acquire_owned().unwrap(),
        memory: QueryMemory::empty(node.reserve(512, Some(cancellation)).unwrap()),
        registration,
    };
    work.memory
        .reserve(query_input_workspace(&work.request, 1).unwrap())
        .unwrap();
    (work, fence, slots)
}

#[test]
fn snapshot_byte_limit_counts_missing_points_and_distinct_collection_epochs() {
    let node = query_memory_node(2 << 20);
    let mut generation = query_memory_generation();
    let selected = Arc::get_mut(&mut generation).unwrap();
    let mut other = selected.state.collections["docs"].clone();
    Arc::make_mut(&mut other.definition).name = "other".into();
    selected.state.collections.insert("other".into(), other);
    selected.indexes = Arc::new(crate::index_source::build(&selected.state).unwrap());

    let mut request = ReadSnapshotRequest {
        documents: ["a", "absent"]
            .map(|id| DocumentKey {
                collection: "docs".into(),
                id: id.into(),
            })
            .into(),
        queries: Vec::new(),
        time_bounds: None,
    };
    let mut other_query = query_memory_request();
    other_query.collection = "other".into();
    for query in [
        None,
        Some(query_memory_request()),
        Some(query_memory_request()),
        Some(other_query),
    ] {
        request.queries.extend(query);
        let mut read = |limit| {
            Arc::get_mut(&mut generation)
                .unwrap()
                .state
                .limits
                .max_result_bytes = limit;
            let (mut work, _, _) =
                query_memory_snapshot_work(&node, generation.clone(), request.clone());
            work.read()
        };
        let expected = read(16 << 10).unwrap();
        assert!(expected.documents[0].document.is_some());
        assert!(expected.documents[1].document.is_none());
        let exact = serde_json::to_vec(&expected).unwrap().len();
        assert_eq!(read(exact).unwrap(), expected);
        assert_eq!(
            read(exact - 1).unwrap_err(),
            Error::new(
                ErrorCode::ResourceExhausted,
                "snapshot result exceeds byte limit"
            )
        );
    }
}

#[test]
fn query_memory_reuses_prepaid_slot_and_preserves_growth_on_denial_and_cancellation() {
    let node = query_memory_node(4096);
    let baseline = node.snapshot();
    let cancellation = QueryCancellation::default();
    let mut memory = QueryMemory::empty(node.reserve(1024, Some(cancellation.clone())).unwrap());
    let prepaid = node.snapshot();
    memory.reserve(64).unwrap();
    assert_eq!(node.snapshot().reserved_bytes, prepaid.reserved_bytes);
    memory.reserve(2048).unwrap();
    let grown = node.snapshot();
    assert_eq!(crate::test_utils::reserved_payload_bytes(&node), 2112);
    assert_eq!(grown.live_reservations, prepaid.live_reservations);
    assert_eq!(grown.inflight_operations, prepaid.inflight_operations);
    assert_eq!(
        memory.reserve(2048).unwrap_err().code,
        ErrorCode::ResourceExhausted
    );
    assert_eq!((memory.live_bytes(), memory.peak_bytes()), (2112, 2112));
    assert_eq!(node.snapshot().reserved_bytes, grown.reserved_bytes);
    memory.release(2048).unwrap();
    let provider = memory.into_workspace();
    let mut memory = QueryMemory::empty(provider);
    cancellation.cancel();
    assert_eq!(
        memory.reserve(64).unwrap_err().code,
        ErrorCode::ResourceExhausted
    );
    assert_eq!(memory.live_bytes(), 0);
    assert_eq!(node.snapshot().reserved_bytes, grown.reserved_bytes);
    drop(memory);
    assert_eq!(node.snapshot().reserved_bytes, baseline.reserved_bytes);
    assert_eq!(
        node.snapshot().live_reservations,
        baseline.live_reservations
    );
}

#[tokio::test]
async fn snapshot_result_accepts_the_exact_wire_limit_and_rejects_one_byte_less() {
    let mut generation = query_memory_generation();
    let fixture = Arc::get_mut(&mut generation).unwrap();
    let mut other = fixture.state.collections["docs"].clone();
    Arc::make_mut(&mut other.definition).name = "other".into();
    other.data_epoch = 10;
    fixture.state.collections.insert("other".into(), other);
    fixture.indexes = Arc::new(crate::index_source::build(&fixture.state).unwrap());
    let mut other_query = query_memory_request();
    other_query.collection = "other".into();
    let points = ["a", "missing-₪-\"\\\n"].map(|id| DocumentKey {
        collection: "docs".into(),
        id: id.into(),
    });
    let queries = vec![query_memory_request(), query_memory_request(), other_query];
    for (documents, queries) in [
        (points.to_vec(), vec![]),
        (vec![], queries.clone()),
        (points.to_vec(), queries),
    ] {
        let request = ReadSnapshotRequest {
            documents,
            queries,
            time_bounds: None,
        };
        let node = query_memory_node(1 << 20);
        let mut read = |limit| {
            Arc::get_mut(&mut generation)
                .unwrap()
                .state
                .limits
                .max_result_bytes = limit;
            let (mut work, _fence, _slots) =
                query_memory_snapshot_work(&node, generation.clone(), request.clone());
            work.read()
        };
        let response = read(16 << 10).unwrap();
        if !request.documents.is_empty() {
            assert!(response.documents[0].document.is_some());
            assert!(response.documents[1].document.is_none());
        }
        if !request.queries.is_empty() {
            assert_eq!(response.queries.len(), 3);
            assert_eq!(response.collection_epochs.len(), 2);
        }
        let bytes = serde_json::to_vec(&response).unwrap().len();
        assert_eq!(read(bytes).unwrap(), response);
        let error = read(bytes - 1).unwrap_err();
        assert_eq!(error.code, ErrorCode::ResourceExhausted);
        assert_eq!(crate::test_utils::reserved_payload_bytes(&node), 0);
    }
}

#[tokio::test]
async fn snapshot_query_memory_keeps_points_and_prior_results_live_and_denies_second_peak() {
    let request = ReadSnapshotRequest {
        documents: vec![DocumentKey {
            collection: "docs".into(),
            id: "a".into(),
        }],
        queries: vec![query_memory_request(), query_memory_request()],
        time_bounds: None,
    };
    let generation = query_memory_generation();
    let expected_document = generation
        .load_document(&generation.state.collections["docs"].documents["a"])
        .unwrap()
        .as_ref()
        .clone();
    let metadata = 512
        + generation.state.incarnation.len() as u64
        + request
            .queries
            .iter()
            .map(|query| query.collection.len() as u64 + 256)
            .sum::<u64>();
    let point = snapshot_point_workspace(&request.documents[0], Some(&expected_document)).unwrap();
    let initial = query_input_workspace(&request, 1).unwrap();
    // A same-size invalid second query stops before its allocations, exposing
    // the completed first query's peak without duplicating planner internals.
    let mut prefix = request.clone();
    prefix.queries[1].limit = Some(0);
    assert_eq!(query_input_workspace(&prefix, 1).unwrap(), initial);
    let prefix_node = query_memory_node(1 << 20);
    let (mut prefix_work, _, _) =
        query_memory_snapshot_work(&prefix_node, query_memory_generation(), prefix);
    assert_eq!(
        prefix_work.read().unwrap_err().code,
        ErrorCode::InvalidArgument
    );
    let first_peak = prefix_work.memory.peak_bytes();
    assert!(first_peak > initial + metadata + point);
    drop(prefix_work);
    assert_eq!(crate::test_utils::reserved_payload_bytes(&prefix_node), 0);
    let node = query_memory_node(1 << 20);
    let before = node.snapshot();
    let (work, fence, slots) = query_memory_snapshot_work(&node, generation, request.clone());
    let output = work.run().expect("open fixture document reads");
    let response = &output.response;
    assert_eq!(
        response.documents[0].document.as_ref(),
        Some(&expected_document)
    );
    assert_eq!(response.queries.len(), 2);
    let retained_query = kasumi_query::query_response_clone_bytes(
        &response.queries[0],
        0..response.queries[0].rows.len(),
    )
    .unwrap();
    assert_eq!(response.queries[0], response.queries[1]);
    let second_peak = output.memory.peak_bytes();
    assert!(second_peak > first_peak);
    assert_eq!(
        output.memory.live_bytes(),
        initial + metadata + point + retained_query * 2
    );
    assert_eq!(
        crate::test_utils::reserved_payload_bytes(&node),
        second_peak
    );
    assert_eq!(slots.available_permits(), 1);
    fence.seal();
    let mut draining = Box::pin(fence.drain());
    assert!(
        std::future::poll_fn(|cx| Poll::Ready(draining.as_mut().poll(cx)))
            .await
            .is_pending()
    );
    drop(output);
    draining.await;
    assert_eq!(node.snapshot().reserved_bytes, before.reserved_bytes);

    // Both evaluations fit individually. Only the second query's overlap with
    // the already retained point and first response exceeds this fixed budget.
    let node = query_memory_node(second_peak - 1);
    let before = node.snapshot();
    let (mut work, fence, slots) =
        query_memory_snapshot_work(&node, query_memory_generation(), request);
    assert_eq!(
        work.read().unwrap_err().code,
        ErrorCode::ResourceExhausted
    );
    assert_eq!(work.memory.live_bytes(), initial);
    assert!(work.memory.peak_bytes() >= first_peak);
    assert!(work.memory.peak_bytes() < second_peak);
    assert_eq!(
        crate::test_utils::reserved_payload_bytes(&node),
        work.memory.peak_bytes()
    );
    assert_eq!(
        node.snapshot().live_reservations,
        before.live_reservations + 1
    );
    drop(work);
    assert_eq!(slots.available_permits(), 1);
    fence.seal();
    fence.drain().await;
    assert_eq!(node.snapshot().reserved_bytes, before.reserved_bytes);
    assert_eq!(node.snapshot().live_reservations, before.live_reservations);
}

#[tokio::test]
async fn query_memory_success_and_source_error_outputs_hold_custody_until_abandoned() {
    for missing in [false, true] {
        let node = query_memory_node(1 << 20);
        let before = node.snapshot();
        let generation = query_memory_generation();
        let weak = Arc::downgrade(&generation);
        let mut request = query_memory_request();
        if missing {
            request.collection = "missing".into();
        }
        let initial = query_input_workspace(&request, 1).unwrap();
        let cancellation = QueryCancellation::default();
        let fence = Arc::new(WorkFence::default());
        let slots = Arc::new(tokio::sync::Semaphore::new(1));
        let mut work = QueryWork {
            generation,
            request,
            cancellation: cancellation.clone(),
            deadline: std::time::Instant::now() + kasumi_store::NATIVE_READ_TIMEOUT,
            _permit: slots.clone().try_acquire_owned().unwrap(),
            memory: QueryMemory::empty(node.reserve(512, Some(cancellation.clone())).unwrap()),
            registration: Arc::new(fence.begin(cancellation).unwrap()),
        };
        work.memory.reserve(initial).unwrap();
        let output = tokio::task::spawn_blocking(move || work.run())
            .await
            .unwrap();
        if missing {
            assert_eq!(
                output.response.as_ref().unwrap_err(),
                &Error::new(ErrorCode::NotFound, "collection not found")
            );
            assert_eq!(output.memory.live_bytes(), initial);
        } else {
            assert_eq!(output.response.as_ref().unwrap().0.rows.len(), 1);
            assert!(output.memory.live_bytes() > initial);
        }
        assert!(weak.upgrade().is_none());
        assert_eq!(slots.available_permits(), 1);
        assert!(crate::test_utils::reserved_payload_bytes(&node) >= output.memory.peak_bytes());
        fence.seal();
        let mut draining = Box::pin(fence.drain());
        assert!(
            std::future::poll_fn(|cx| Poll::Ready(draining.as_mut().poll(cx)))
                .await
                .is_pending()
        );
        drop(output);
        draining.await;
        assert_eq!(node.snapshot().reserved_bytes, before.reserved_bytes);
        assert_eq!(node.snapshot().live_reservations, before.live_reservations);
        assert_eq!(
            node.snapshot().inflight_operations,
            before.inflight_operations
        );
    }
}
