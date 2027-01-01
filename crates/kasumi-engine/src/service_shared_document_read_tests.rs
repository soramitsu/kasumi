#[cfg(feature = "learned-scan")]
#[tokio::test]
async fn learned_scan_retains_cursor_across_backfill_and_replacement() {
    let fixture = CredentialFixture::new().await;
    let batch = MutationBatch {
        idempotency_key: "learned-first".into(),
        read_set: vec![],
        operations: (0..256)
            .map(|i| Mutation::Put {
                collection: "docs".into(),
                id: format!("evt-{i:05}"),
                body: json!({"day": i/4}),
                expected: Precondition::Absent,
            })
            .collect(),
    };
    fixture
        .db
        .mutate(fixture.context.clone(), batch)
        .await
        .unwrap();
    let mut query: QueryRequest = serde_json::from_value(json!({
        "collection":"docs", "allow_scan":true, "filter":{"/day":1}, "limit":2
    }))
    .unwrap();
    let first = fixture
        .db
        .query(&fixture.context, query.clone())
        .await
        .unwrap();
    let ids = |rows: &[QueryRow]| rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&first.rows), ["evt-00004", "evt-00005"]);
    query.cursor = Some(first.cursor.clone().unwrap());
    drop(first);
    let batch = MutationBatch {
        idempotency_key: "learned-backfill".into(),
        read_set: vec![],
        operations: [("evt-00006", 77), ("evt-99999", 1)]
            .into_iter()
            .map(|(id, day)| Mutation::Put {
                collection: "docs".into(),
                id: id.into(),
                body: json!({"day":day}),
                expected: Precondition::Any,
            })
            .collect(),
    };
    fixture
        .db
        .mutate(fixture.context.clone(), batch)
        .await
        .unwrap();
    let next = fixture
        .db
        .query(&fixture.context, query.clone())
        .await
        .unwrap();
    assert_eq!(ids(&next.rows), ["evt-00006", "evt-00007"]);
    assert!(next.cursor.is_none());
    drop(next);
    query.cursor = None;
    query.limit = Some(10);
    let now = fixture.db.query(&fixture.context, query).await.unwrap();
    assert_eq!(
        ids(&now.rows),
        ["evt-00004", "evt-00005", "evt-00007", "evt-99999"]
    );
    drop(now);
    // Two complete 32-header batches. The next header is beyond the upper bound.
    let range: QueryRequest = serde_json::from_value(json!({
        "collection":"docs", "allow_scan":true, "filter":{"/day":{"gte":6,"lt":22}}
    }))
    .unwrap();
    let page = fixture.db.query(&fixture.context, range).await.unwrap();
    assert_eq!(
        ids(&page.rows),
        (24..88).map(|i| format!("evt-{i:05}")).collect::<Vec<_>>()
    );
    assert!(page.cursor.is_none());
    drop(page);
    fixture.close().await;
}

fn shared_read_put(id: &str, value: u64) -> MutationBatch {
    MutationBatch {
        idempotency_key: id.into(),
        read_set: vec![],
        operations: vec![Mutation::Put {
            collection: "docs".into(),
            id: id.into(),
            body: json!({ "value": value }),
            expected: Precondition::Absent,
        }],
    }
}

#[tokio::test]
async fn native_read_census_waits_for_the_idle_monitors_source_reader() {
    let fixture = CredentialFixture::new().await;
    fixture
        .db
        .mutate(fixture.context.clone(), credential_batch("a"))
        .await
        .unwrap();
    let db = &fixture.db;
    let monitor = db.quiescent_monitor_for_test().await;
    let roots = db.engine().application_sources_for_test().unwrap().clone();
    let active_readers = || {
        db.engine()
            .application_sources_for_test()
            .unwrap()
            .reader_cells_for_test()
            .1
    };
    let open = active_readers();
    let generation = db.engine().generation().unwrap();
    let bytes = || {
        db.admission()
            .snapshot()
            .resident_reserved_bytes_by_origin
            .document_source
    };
    let before = bytes();
    let credit = crate::application_sources::document_reader_credit_bytes().unwrap();
    let (entered, active) = tokio::sync::oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    // Force the interleaving where an idle reader is live at the first
    // sample and retires while the foreground worker is draining.
    *db.worker_test_hooks.monitor.lock().unwrap() = Some(Box::new(move || {
        let selection = generation.application_selection.get().unwrap();
        let reader = selection.open_document_reader(&roots).unwrap();
        entered.send(()).unwrap();
        resume.recv_timeout(Duration::from_secs(5)).unwrap();
        reader.close().unwrap();
    }));
    db.seal_monitor_wake.notify_one();
    drop(monitor);
    tokio::time::timeout(Duration::from_secs(5), active)
        .await
        .unwrap()
        .unwrap();
    let mut census = Box::pin(db.quiescent_monitor_for_test());
    assert!(
        std::future::poll_fn(|cx| Poll::Ready(census.as_mut().poll(cx)))
            .await
            .is_pending()
    );
    assert_eq!(active_readers(), open + 1);
    assert_eq!(bytes(), before + credit);
    release.send(()).unwrap();
    let monitor = tokio::time::timeout(Duration::from_secs(5), census)
        .await
        .unwrap();
    assert_eq!(active_readers(), open);
    assert_eq!(bytes(), before);
    drop(monitor);
    fixture.close().await;
}

#[tokio::test]
async fn query_pages_and_snapshot_reads_load_their_documents_through_one_reader() {
    let fixture = CredentialFixture::new().await;
    let ids = ["c", "a", "b"];
    for (value, id) in ids.iter().enumerate() {
        fixture
            .db
            .mutate(fixture.context.clone(), shared_read_put(id, value as u64))
            .await
            .unwrap();
    }
    // The idle monitor can open and retire a source cell for index
    // maintenance. Isolate the exact reader counts for these foreground calls.
    let monitor = fixture.db.quiescent_monitor_for_test().await;
    let generation = fixture.db.engine().generation().unwrap();
    assert!(
        generation.state.collections["docs"]
            .documents
            .values()
            .all(|slot| matches!(
                slot.as_ref(),
                DocumentSlot::Stored(_) | DocumentSlot::Located(_)
            ))
    );
    drop(generation);
    let roots = fixture
        .db
        .engine()
        .application_sources_for_test()
        .unwrap()
        .clone();
    let (opened, open) = roots.reader_cells_for_test();
    // Each point read opens and retires a reader of its own.
    for id in ids {
        assert!(
            fixture
                .db
                .get(&fixture.context, "docs", id)
                .await
                .unwrap()
                .is_some()
        );
    }
    assert_eq!(roots.reader_cells_for_test(), (opened + 3, open));
    // A sorted page loads every candidate twice, for its sort key and for its
    // row, all through one reader.
    let query = |limit: usize| -> QueryRequest {
        serde_json::from_value(json!({
            "collection": "docs",
            "allow_scan": true,
            "sort": ["/value"],
            "limit": limit,
        }))
        .unwrap()
    };
    let page = fixture.db.query(&fixture.context, query(10)).await.unwrap();
    assert_eq!(
        page.rows
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        ids
    );
    drop(page);
    assert_eq!(roots.reader_cells_for_test(), (opened + 4, open));
    // Its cursor retains no reader; each continuation page opens its own.
    let mut request = query(1);
    let first = fixture
        .db
        .query(&fixture.context, request.clone())
        .await
        .unwrap();
    assert_eq!(roots.reader_cells_for_test(), (opened + 5, open));
    request.cursor = first.cursor.clone();
    drop(first);
    let second = fixture.db.query(&fixture.context, request).await.unwrap();
    assert_eq!(second.rows.len(), 1);
    drop(second);
    assert_eq!(roots.reader_cells_for_test(), (opened + 6, open));
    // A snapshot (batch) read opens one for all of its documents.
    let snapshot = fixture
        .db
        .read_snapshot(
            &fixture.context,
            ReadSnapshotRequest {
                documents: ids
                    .iter()
                    .map(|id| DocumentKey {
                        collection: "docs".into(),
                        id: (*id).into(),
                    })
                    .collect(),
                queries: vec![query(10)],
                time_bounds: None,
            },
        )
        .await
        .unwrap();
    assert!(snapshot.documents.iter().all(|row| row.document.is_some()));
    assert_eq!(snapshot.queries[0].rows.len(), 3);
    drop(snapshot);
    assert_eq!(roots.reader_cells_for_test(), (opened + 7, open));
    // Lease pages share within one page, and keep no reader between pages.
    let lease = fixture
        .db
        .open_snapshot_lease(&fixture.context, OpenSnapshotLease { ttl_ms: 60_000 })
        .await
        .unwrap();
    let (opened, open) = roots.reader_cells_for_test();
    let point = fixture
        .db
        .read_snapshot_page(
            &fixture.context,
            ReadSnapshotPage {
                lease_id: lease.lease_id.clone(),
                documents: ids
                    .iter()
                    .map(|id| DocumentKey {
                        collection: "docs".into(),
                        id: (*id).into(),
                    })
                    .collect(),
            },
        )
        .await
        .unwrap();
    assert_eq!(point.documents.len(), 3);
    drop(point);
    assert_eq!(roots.reader_cells_for_test(), (opened + 1, open));
    let scan = fixture
        .db
        .scan_snapshot_page(
            &fixture.context,
            ScanSnapshotPage {
                lease_id: lease.lease_id.clone(),
                collection: "docs".into(),
                after_id: None,
                limit: 10,
            },
        )
        .await
        .unwrap();
    assert_eq!(scan.documents.len(), 3);
    drop(scan);
    assert_eq!(roots.reader_cells_for_test(), (opened + 2, open));
    fixture
        .db
        .close_snapshot_lease(&fixture.context, &lease.lease_id)
        .await
        .unwrap();
    drop(roots);
    drop(monitor);
    fixture.close().await;
}

#[tokio::test]
async fn document_reads_start_no_load_after_their_native_deadline() {
    let fixture = CredentialFixture::new().await;
    fixture
        .db
        .mutate(fixture.context.clone(), shared_read_put("late", 1))
        .await
        .unwrap();
    // The idle monitor can open and retire a source cell for index
    // maintenance. Isolate the exact reader counts for these foreground calls.
    let monitor = fixture.db.quiescent_monitor_for_test().await;
    let generation = fixture.db.engine().generation().unwrap();
    let roots = fixture
        .db
        .engine()
        .application_sources_for_test()
        .unwrap()
        .clone();
    let cancellation = QueryCancellation::default();
    let load = |reads: &DocumentReads| {
        reads
            .source("docs")?
            .with_record("late", None, &cancellation, |record| {
                assert!(matches!(record, Some(Record::Live(_))));
                Ok(())
            })
            .map_err(source_read_error)
    };
    let (opened, open) = roots.reader_cells_for_test();
    assert_eq!(
        with_document_reads(&generation, std::time::Instant::now(), load).unwrap_err(),
        Error::new(
            ErrorCode::ResourceExhausted,
            "document read deadline exceeded"
        )
    );
    // A point worker can be dispatched just as its waiter times out. Even
    // without a cancellation signal, it must not start the primary lookup or
    // leave the timeout behind as a failed child.
    let node = fixture.db.admission();
    let mut point =
        point_read::PointRead::new(node.reserve(4096, Some(cancellation.clone())).unwrap());
    point.generation = Some(generation.clone());
    let permit = fixture
        .db
        .query_slots
        .clone()
        .acquire_owned()
        .await
        .unwrap();
    let expired = point
        .read_native(
            "docs",
            "late",
            tokio::time::Instant::now(),
            permit,
            &cancellation,
            point_read::PointRead::owned,
        )
        .await;
    assert!(matches!(expired, Err(error) if error.code == ErrorCode::ResourceExhausted));
    node.drain_blocking_children().await.unwrap();
    // Neither refused load opened a reader.
    assert_eq!(roots.reader_cells_for_test(), (opened, open));
    let deadline = std::time::Instant::now() + kasumi_store::NATIVE_READ_TIMEOUT;
    with_document_reads(&generation, deadline, load).unwrap();
    assert_eq!(roots.reader_cells_for_test(), (opened + 1, open));
    drop(generation);
    drop(roots);
    drop(monitor);
    fixture.close().await;
}
