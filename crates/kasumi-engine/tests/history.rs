use kasumi_engine::test_utils::{SnapshotFixture, snapshot_accounted_bytes};
mod common;
use kasumi_engine::{Database, SecurityAudit};
use kasumi_store::BackupDestination;
use kasumi_store::{NodeStore, TenantStore, test_utils::LocalKeyProvider};
use kasumi_types::*;
use serde_json::json;
use std::{collections::BTreeSet, sync::Arc, time::Duration};

/// Fixture budget for resolving one request whose attempts keep missing a
/// production deadline on a CPU-starved host (load 90-350 on 16 cores runs
/// this debug build at a few percent of a core). Every attempt keeps its
/// production deadline; this bounds only how long the fixture repeats it.
const RESOLUTION_WINDOW: Duration = Duration::from_secs(300);

/// Errors that report only a missed production deadline: an uncertain write
/// that may still commit, a read/admission wait that returned nothing, or a
/// strict-audited read withheld because its audit write could not be confirmed
/// (the audit command missed its write deadline). None of them released data.
fn missed_deadline(error: &Error) -> bool {
    match error.code {
        ErrorCode::UnknownOutcome => error.message.starts_with("write deadline exceeded"),
        ErrorCode::AuditUnavailable => {
            error.message == "required read audit could not be confirmed durable"
        }
        ErrorCode::ResourceExhausted => matches!(
            error.message.as_str(),
            "query deadline exceeded"
                | "point read deadline exceeded"
                | "document read deadline exceeded"
                | "snapshot page deadline exceeded"
                | "snapshot scan deadline exceeded"
                | "proposal admission deadline exceeded"
        ),
        _ => false,
    }
}

/// Wait until no admitted proposal is still running, so a write that missed
/// its caller's deadline has committed or failed before it is repeated.
/// Repeating a large staged finalize while the original is still in flight
/// admits a second copy of its input until node admission is exhausted. (An
/// archive repeated meanwhile waits for its original on the same node.)
async fn settle_proposals(db: &Database, window: tokio::time::Instant) {
    while db.fixture_running_proposals() != 0 && tokio::time::Instant::now() < window {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Resolve one exact request that reports only a missed deadline, as the error
/// tells a client to: let the original settle, then repeat it. Every request
/// wrapped here replays by its permanent identity (idempotency key, archive
/// id or staged transaction), so a write that committed after its caller's
/// deadline returns its original receipt. Every other outcome, including
/// expected rejections, is unchanged.
macro_rules! resolved {
    ($db:expr, $request:expr) => {{
        let window = tokio::time::Instant::now() + RESOLUTION_WINDOW;
        loop {
            match $request.await {
                Err(error) if missed_deadline(&error) && tokio::time::Instant::now() < window => {
                    eprintln!(
                        "fixture resolves a request that missed a production deadline: {}",
                        error.message
                    );
                    settle_proposals(&$db, window).await;
                }
                result => break result,
            }
        }
    }};
}

fn context() -> RequestContext {
    RequestContext {
        authorization: kasumi_types::RequestAuthorization::service_identity(),
        tenant: "history".into(),
        principal: "owner".into(),
        scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin]),
        request_id: "history-test".into(),
    }
}
fn policy() -> Policy {
    Policy {
        grants: vec![Grant {
            principal: "owner".into(),
            collection: None,
            actions: context().scopes,
        }],
        strict_read_audit: false,
    }
}
async fn open(
    physical: &common::PhysicalFixture,
    path: &std::path::Path,
    limits: Limits,
    create: bool,
) -> (Arc<Database>, Arc<SecurityAudit>, NodeStore) {
    let node = (if create {
        physical
            .storage
            .create_new(path, kasumi_store::test_utils::NODE_STORE_ID)
    } else {
        physical
            .storage
            .open_existing(path, kasumi_store::test_utils::NODE_STORE_ID)
    })
    .unwrap();
    let audit = if create {
        common::security_audit(node.clone(), physical.storage.admission.clone()).await
    } else {
        common::existing_security_audit(node.clone(), physical.storage.admission.clone()).await
    };
    let store = if create {
        TenantStore::initialize_catalog_fixture(
            node.clone(),
            "history".into(),
            Arc::new(LocalKeyProvider::new([0xD3; 32])),
        )
        .await
    } else {
        TenantStore::open_existing_fixture(
            node.clone(),
            "history".into(),
            Arc::new(LocalKeyProvider::new([0xD3; 32])),
        )
        .await
    }
    .unwrap();
    let domains = if create {
        kasumi_store::test_utils::initialize_custody_fixture(
            store,
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await
    } else {
        kasumi_store::test_utils::open_existing_custody_fixture(
            store,
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await
    }
    .unwrap();
    let db = kasumi_engine::test_utils::open_fixture(domains, policy(), limits, audit.clone())
        .await
        .unwrap();
    (db, audit, node)
}
async fn collection(db: &Database, name: &str, retention_class: CollectionRetentionClass) {
    let created = db
        .administer(
            context(),
            Operation::CreateCollection(CollectionDefinition {
                name: name.into(),
                write_mode: if retention_class == CollectionRetentionClass::ArchivableHistory {
                    CollectionWriteMode::AppendOnly
                } else {
                    CollectionWriteMode::Mutable
                },
                retention_class,
                schema: json!({"type":"object"}),
                indexes: vec![IndexDefinition {
                    name: "number".into(),
                    fields: vec![IndexField {
                        path: "/n".into(),
                        kind: ScalarType::Number,
                    }],
                    unique: true,
                    text: None,
                }],
                strict_read_audit: true,
            }),
        )
        .await;
    match created {
        Ok(_) => {}
        // CreateCollection has no idempotency key; resolve an uncertain one by
        // observing its applied effect instead of proposing it again.
        Err(error) if error.code == ErrorCode::UnknownOutcome => {
            eprintln!(
                "fixture resolves an uncertain collection {name}: {}",
                error.message
            );
            tokio::time::timeout(RESOLUTION_WINDOW, async {
                while !db
                    .engine()
                    .generation()
                    .unwrap()
                    .state
                    .collections
                    .contains_key(name)
                {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("uncertain collection {name} never applied: {error:?}"));
        }
        Err(error) => panic!("collection {name} rejected: {error:?}"),
    }
}
fn batch(key: &str, first: u64, count: u64) -> MutationBatch {
    MutationBatch {
        idempotency_key: key.into(),
        read_set: vec![],
        operations: (first..first + count)
            .map(|n| Mutation::Put {
                collection: "docs".into(),
                id: format!("r{n:04}"),
                expected: Precondition::Absent,
                body: serde_json::from_str(&format!(
                    "{{\"n\":{n},\"amount\":90071992547409931234567890.123456789}}"
                ))
                .unwrap(),
            })
            .collect(),
    }
}
fn feed(start: ChangeFeedStart, limit: usize) -> ReadChangeFeed {
    ReadChangeFeed {
        collections: BTreeSet::from(["docs".into()]),
        start,
        limit,
    }
}

#[tokio::test]
async fn change_feed_is_atomic_ordered_resumable_and_detects_retention_gaps() {
    let root = kasumi_store::test_utils::private_tempdir().unwrap();
    let mut limits = Limits::default();
    limits.history.max_feed_events = 4;
    let physical = common::PhysicalFixture::new(&root.path().join("node.kv"), Default::default());
    let (db, audit, node) = open(&physical, &root.path().join("node.kv"), limits, true).await;
    collection(&db, "docs", CollectionRetentionClass::Operational).await;
    let receipt = db.mutate(context(), batch("first", 0, 3)).await.unwrap();
    assert_eq!(
        db.mutate(context(), batch("first", 0, 3)).await.unwrap(),
        receipt
    );
    let first = db
        .read_change_feed(&context(), feed(ChangeFeedStart::Beginning, 2))
        .await
        .unwrap();
    let ChangeFeedPage::Events {
        events,
        next,
        caught_up,
        ..
    } = first.as_ref()
    else {
        panic!("unexpected retention gap")
    };
    assert_eq!(events.len(), 2);
    assert!(!*caught_up);
    assert!(
        events
            .iter()
            .all(|event| event.revision == receipt.revision && event.commit_event_count == 3)
    );
    assert_eq!(events[1].ordinal, 1);
    assert_eq!(
        events[1].document.as_ref().unwrap().body["amount"].to_string(),
        "90071992547409931234567890.123456789"
    );
    let next = next.clone();
    drop(first);
    let next_page = db
        .read_change_feed(
            &context(),
            feed(
                ChangeFeedStart::After {
                    cursor: next.clone(),
                },
                2,
            ),
        )
        .await
        .unwrap();
    let ChangeFeedPage::Events {
        events,
        next: finished,
        caught_up,
        ..
    } = next_page.as_ref()
    else {
        panic!("unexpected gap")
    };
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].sequence, 3);
    assert!(*caught_up);
    let finished = finished.clone();
    drop(next_page);
    assert_eq!(
        db.engine().snapshot_bytes().unwrap() as u64,
        snapshot_accounted_bytes(
            &db.engine()
                .fixture_snapshot(&physical.storage.scratch)
                .unwrap(),
        )
        .unwrap()
    );
    db.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(db);
    drop(audit);
    let (db, audit, node) = open(
        &physical,
        &root.path().join("node.kv"),
        Limits::default(),
        false,
    )
    .await;
    let resumed = db
        .read_change_feed(
            &context(),
            feed(
                ChangeFeedStart::After {
                    cursor: next.clone(),
                },
                2,
            ),
        )
        .await
        .unwrap();
    let ChangeFeedPage::Events { events, .. } = resumed.as_ref() else {
        panic!("unexpected restart gap")
    };
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].sequence, 3);
    drop(resumed);
    db.mutate(context(), batch("second", 3, 2)).await.unwrap();
    assert!(matches!(
        &*db.read_change_feed(&context(), feed(ChangeFeedStart::After { cursor: next }, 2))
            .await
            .unwrap(),
        ChangeFeedPage::RetentionGap {
            first_available_sequence: 4,
            head_sequence: 5,
            ..
        }
    ));
    let retained = db
        .read_change_feed(
            &context(),
            feed(ChangeFeedStart::After { cursor: finished }, 2),
        )
        .await
        .unwrap();
    let ChangeFeedPage::Events { events, next, .. } = retained.as_ref() else {
        panic!("unexpected retained gap")
    };
    assert_eq!(
        events
            .iter()
            .map(|event| event.sequence)
            .collect::<Vec<_>>(),
        vec![4, 5]
    );
    let next = next.clone();
    drop(retained);
    let before = db.engine().generation().unwrap().state.document_count;
    assert_eq!(
        db.mutate(context(), batch("too-large", 10, 5))
            .await
            .unwrap_err()
            .code,
        ErrorCode::QuotaExceeded
    );
    assert_eq!(
        db.engine().generation().unwrap().state.document_count,
        before
    );
    assert_eq!(
        db.engine()
            .generation()
            .unwrap()
            .state
            .change_feed
            .next_sequence,
        6
    );
    let mut foreign = next.clone();
    foreign.incarnation = "another-incarnation".into();
    assert_eq!(
        db.read_change_feed(
            &context(),
            feed(ChangeFeedStart::After { cursor: foreign }, 2)
        )
        .await
        .unwrap_err()
        .code,
        ErrorCode::CursorExpired
    );
    db.administer(
        context(),
        Operation::SetPolicy(Policy {
            grants: vec![Grant {
                principal: "owner".into(),
                collection: None,
                actions: BTreeSet::from([Action::Admin]),
            }],
            strict_read_audit: false,
        }),
    )
    .await
    .unwrap();
    assert_eq!(
        db.read_change_feed(&context(), feed(ChangeFeedStart::After { cursor: next }, 2))
            .await
            .unwrap_err()
            .code,
        ErrorCode::Forbidden
    );
    assert_eq!(
        db.engine().snapshot_bytes().unwrap() as u64,
        snapshot_accounted_bytes(
            &db.engine()
                .fixture_snapshot(&physical.storage.scratch)
                .unwrap(),
        )
        .unwrap()
    );
    db.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}

#[tokio::test]
async fn archived_prefixes_keep_logical_reads_unique_indexes_and_dedup_after_restart() {
    let root = kasumi_store::test_utils::private_tempdir().unwrap();
    let physical = common::PhysicalFixture::new(&root.path().join("node.kv"), Default::default());
    let destination = Arc::new(
        kasumi_store::FilesystemBackupDestination::new_fixture(
            root.path().join("history-objects"),
            16 << 20,
            physical.storage.admission.memory().clone(),
        )
        .unwrap(),
    );
    let (db, audit, node) = open(
        &physical,
        &root.path().join("node.kv"),
        Limits::default(),
        true,
    )
    .await;
    db.install_archive_destination("cold".into(), destination.clone())
        .unwrap();
    collection(&db, "docs", CollectionRetentionClass::ArchivableHistory).await;
    collection(&db, "commands", CollectionRetentionClass::Operational).await;
    let mut cutoff = 0;
    for n in 0..3 {
        cutoff = resolved!(
            db,
            db.mutate(context(), batch(&format!("seed-{n}"), n * 200, 200))
        )
        .unwrap()
        .revision;
    }
    let before = resolved!(db, db.get(&context(), "docs", "r0599"))
        .unwrap()
        .expect("document exists");
    let request = ArchiveHistory {
        archive_id: "period-one".into(),
        collection: "docs".into(),
        cutoff_revision: cutoff,
        destination: "cold".into(),
    };
    let receipt = resolved!(db, db.archive_history(context(), request.clone())).unwrap();
    assert_eq!(
        resolved!(db, db.archive_history(context(), request.clone())).unwrap(),
        receipt
    );
    let state = db.engine().generation().unwrap();
    assert_eq!(state.state.collections["docs"].documents.len(), 0);
    assert_eq!(
        state.state.collections["docs"].archived_documents.len(),
        600
    );
    assert_eq!(state.state.collections["docs"].data_epoch, cutoff);
    assert_eq!(state.state.document_count, 600);
    assert_eq!(state.state.logical_bytes, 0);
    let head = state.state.change_feed.next_sequence;
    assert_eq!(head, 601, "archival cannot emit logical deletes");
    let archive = state.state.history_archives["period-one"].clone();
    drop(state);
    assert_eq!(
        resolved!(db, db.get(&context(), "docs", "r0599"))
            .unwrap()
            .expect("document exists")
            .as_ref(),
        before.as_ref()
    );
    assert_eq!(
        resolved!(
            db,
            db.mutate(context(), batch("duplicate-archived-id", 599, 1))
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let mut duplicate_index = batch("duplicate-cold-index", 600, 1);
    if let Mutation::Put { body, .. } = &mut duplicate_index.operations[0] {
        body["n"] = json!(0);
    }
    assert_eq!(
        resolved!(db, db.mutate(context(), duplicate_index.clone()))
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    resolved!(db, db.mutate(context(), batch("new-hot-segment", 600, 1))).unwrap();
    let snapshot = resolved!(
        db,
        db.read_snapshot(
            &context(),
            ReadSnapshotRequest {
                documents: vec![
                    DocumentKey {
                        collection: "docs".into(),
                        id: "r0599".into(),
                    },
                    DocumentKey {
                        collection: "docs".into(),
                        id: "absent".into(),
                    },
                ],
                queries: vec![],
                time_bounds: None,
            },
        )
    )
    .unwrap();
    assert_eq!(
        snapshot.documents[0].document.as_ref().unwrap(),
        before.as_ref()
    );
    assert!(snapshot.documents[1].document.is_none());
    resolved!(
        db,
        db.mutate(
            context(),
            MutationBatch {
                idempotency_key: "guard-archived-receipt".into(),
                read_set: snapshot.read_assertions(),
                operations: vec![Mutation::Put {
                    collection: "commands".into(),
                    id: "command".into(),
                    expected: Precondition::Absent,
                    body: json!({"n":1}),
                }],
            },
        )
    )
    .unwrap();
    assert_eq!(
        resolved!(
            db,
            db.mutate(
                context(),
                MutationBatch {
                    idempotency_key: "false-cold-absence".into(),
                    read_set: vec![ReadAssertion::Document {
                        collection: "docs".into(),
                        id: "r0599".into(),
                        expected: ReadPrecondition::Absent
                    }],
                    operations: vec![Mutation::Put {
                        collection: "commands".into(),
                        id: "must-not-commit".into(),
                        expected: Precondition::Absent,
                        body: json!({"n":2})
                    }],
                }
            )
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let query: QueryRequest = serde_json::from_value(json!({
        "collection":"docs", "limit":10,
        "filter":{"/n":{"gte":598}},
        "sort":["/n"]
    }))
    .unwrap();
    let rows = resolved!(db, db.query(&context(), query.clone())).unwrap();
    assert_eq!(
        rows.rows
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        vec!["r0598", "r0599", "r0600"]
    );
    let snapshot = resolved!(
        db,
        db.read_snapshot(
            &context(),
            ReadSnapshotRequest {
                documents: vec![],
                queries: vec![query.clone()],
                time_bounds: None,
            },
        )
    )
    .unwrap();
    assert_eq!(snapshot.queries[0].rows.len(), 3);
    let lease = resolved!(
        db,
        db.open_snapshot_lease(&context(), OpenSnapshotLease { ttl_ms: 60_000 })
    )
    .unwrap();
    let leased = resolved!(
        db,
        db.read_snapshot_page(
            &context(),
            ReadSnapshotPage {
                lease_id: lease.lease_id.clone(),
                documents: vec![DocumentKey {
                    collection: "docs".into(),
                    id: "r0599".into(),
                }],
            },
        )
    )
    .unwrap();
    assert_eq!(
        leased.documents[0].document.as_ref().unwrap(),
        before.as_ref()
    );
    drop(leased);
    let mut after_id = None;
    let mut read = 0;
    loop {
        let page = resolved!(
            db,
            db.scan_snapshot_page(
                &context(),
                ScanSnapshotPage {
                    lease_id: lease.lease_id.clone(),
                    collection: "docs".into(),
                    after_id: after_id.clone(),
                    limit: 97,
                },
            )
        )
        .unwrap();
        read += page.documents.len();
        match &page.next_after_id {
            Some(next) => after_id = Some(next.clone()),
            None => break,
        }
    }
    assert_eq!(read, 601);
    db.close_snapshot_lease(&context(), &lease.lease_id)
        .await
        .unwrap();
    assert_eq!(
        db.engine().snapshot_bytes().unwrap() as u64,
        snapshot_accounted_bytes(
            &db.engine()
                .fixture_snapshot(&physical.storage.scratch)
                .unwrap(),
        )
        .unwrap()
    );
    assert!(
        !db.backup(context(), destination.as_ref(), uuid::Uuid::new_v4())
            .await
            .unwrap()
            .is_nil()
    );
    db.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(db);
    drop(audit);
    let (db, audit, node) = open(
        &physical,
        &root.path().join("node.kv"),
        Limits::default(),
        false,
    )
    .await;
    assert_eq!(
        resolved!(db, db.get(&context(), "docs", "r0599"))
            .unwrap_err()
            .code,
        ErrorCode::Unavailable
    );
    let key_request = ReadKeyRetentionRequest {
        scope: KeyRetentionScope::Tenant {
            tenant: context().tenant,
        },
        cursor: None,
        limit: 1,
    };
    let missing = db
        .read_key_retention(&context(), key_request.clone())
        .await
        .unwrap();
    assert!(
        matches!(&missing.coverage, KeyRetentionCoverage::Incomplete { missing, .. }
        if missing.contains(&MissingKeyDependency::RecordUnreadable {
            record_kind: KeyReferenceKind::HistoryArchive, id: archive.manifest_object_id.clone()
        }))
    );
    let stale = missing
        .next_cursor
        .clone()
        .expect("both current catalogs exist");
    drop(missing);
    db.install_archive_destination("cold".into(), destination.clone())
        .unwrap();
    let error = db
        .read_key_retention(
            &context(),
            ReadKeyRetentionRequest {
                cursor: Some(stale),
                ..key_request.clone()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::CursorExpired);
    let page = db
        .read_key_retention(
            &context(),
            ReadKeyRetentionRequest {
                limit: 256,
                ..key_request
            },
        )
        .await
        .unwrap();
    let observed: BTreeSet<_> = page
        .entries
        .iter()
        .filter_map(|entry| match &entry.reference {
            KeyReference::HistoryArchive {
                archive_id,
                object_id,
            } if archive_id == "period-one" => Some(object_id.as_str()),
            _ => None,
        })
        .collect();
    let expected: BTreeSet<_> = std::iter::once(archive.manifest_object_id.as_str())
        .chain(archive.manifest.chunks.iter().map(|c| c.object_id.as_str()))
        .collect();
    assert_eq!(observed, expected);
    drop(page);

    assert_eq!(
        resolved!(db, db.get(&context(), "docs", "r0599"))
            .unwrap()
            .expect("document exists")
            .as_ref(),
        before.as_ref()
    );
    assert_eq!(
        resolved!(db, db.query(&context(), query.clone()))
            .unwrap()
            .rows
            .len(),
        3
    );
    let mut duplicate_index = batch("duplicate-cold-index-after-restart", 601, 1);
    if let Mutation::Put { body, .. } = &mut duplicate_index.operations[0] {
        body["n"] = json!(599);
    }
    assert_eq!(
        resolved!(db, db.mutate(context(), duplicate_index.clone()))
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert_eq!(
        resolved!(
            db,
            db.archive_history(
                context(),
                ArchiveHistory {
                    archive_id: "not-operational".into(),
                    collection: "commands".into(),
                    cutoff_revision: db.engine().generation().unwrap().state.revision,
                    destination: "cold".into()
                }
            )
        )
        .unwrap_err()
        .code,
        ErrorCode::Forbidden
    );
    let path = root
        .path()
        .join("history-objects")
        .join(format!("{}.kasumi", archive.manifest.chunks[0].object_id));
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(
        resolved!(db, db.get(&context(), "docs", "r0000"))
            .unwrap_err()
            .code,
        ErrorCode::Corruption
    );
    assert_eq!(
        resolved!(db, db.query(&context(), query.clone()))
            .unwrap_err()
            .code,
        ErrorCode::Corruption
    );
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        resolved!(db, db.get(&context(), "docs", "r0000"))
            .unwrap_err()
            .code,
        ErrorCode::Unavailable
    );
    db.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    assert!(
        node.shutdown().await.is_err(),
        "offline archive corruption must retain the failed node owner"
    );
}

#[tokio::test]
async fn chunked_full_backup_restores_cold_history_and_permanent_identity_without_source_objects() {
    // Deliberate offline corruption starts before the next managed census.
    // Never reconcile an owner that already failed during an admitted read.
    #[track_caller]
    fn external_change(disk: &kasumi_store::NodeDisk, change: impl FnOnce()) {
        assert_eq!(disk.snapshot().phase, kasumi_store::NodeDiskPhase::Open);
        disk.pause()
            .unwrap_or_else(|error| panic!("{error:#}; remaining owners: {:?}", disk.snapshot()));
        change();
        disk.reconcile(&kasumi_store::CensusCancellation::default())
            .unwrap();
        assert_eq!(disk.snapshot().phase, kasumi_store::NodeDiskPhase::Open);
    }
    let root = kasumi_store::test_utils::private_tempdir().unwrap();
    let physical = common::PhysicalFixture::new(&root.path().join("source.kv"), Default::default());
    let cold_path = root.path().join("cold");
    let backup_path = root.path().join("backup");
    let cold = Arc::new(
        kasumi_store::FilesystemBackupDestination::new_fixture(
            &cold_path,
            16 << 20,
            physical.storage.admission.memory().clone(),
        )
        .unwrap(),
    );
    let backups = Arc::new(
        kasumi_store::FilesystemBackupDestination::new_fixture(
            &backup_path,
            16 << 20,
            physical.storage.admission.memory().clone(),
        )
        .unwrap(),
    );
    let (db, audit, node) = open(
        &physical,
        &root.path().join("source.kv"),
        Limits::default(),
        true,
    )
    .await;
    db.install_archive_destination("cold".into(), cold).unwrap();
    collection(&db, "docs", CollectionRetentionClass::ArchivableHistory).await;
    let chunks: Vec<_> = (0..2)
        .map(|chunk| StagedChunk {
            read_set: vec![],
            operations: (chunk * 6..chunk * 6 + 6)
                .map(|n| Mutation::Put {
                    collection: "docs".into(),
                    id: format!("r{n:04}"),
                    expected: Precondition::Absent,
                    body: json!({"n": n, "payload": "x".repeat(900_000)}),
                })
                .collect(),
        })
        .collect();
    let manifest = StagedManifest::from_chunks(&chunks).unwrap();
    let reference = StagedTransactionRef {
        scope: kasumi_types::StagedTransactionScope {
            tenant: context().tenant,
            principal: context().principal,
            incarnation: db.engine().generation().unwrap().state.incarnation.clone(),
        },
        transaction_id: "permanent-history-command".into(),
        manifest_digest: staged_digest(&manifest).unwrap().0,
    };
    // Upload lifetime is a fixture budget here, not the property: two 5.4 MB
    // chunks can take minutes on a loaded host, so allow an hour (max 24 h).
    let begin = BeginStagedTransaction {
        scope: kasumi_types::StagedTransactionScope {
            tenant: context().tenant,
            principal: context().principal,
            incarnation: db.engine().generation().unwrap().state.incarnation.clone(),
        },
        transaction_id: reference.transaction_id.clone(),
        manifest,
        ttl_ms: 3_600_000,
    };
    resolved!(db, db.begin_staged_transaction(context(), begin.clone())).unwrap();
    for (index, chunk) in chunks.into_iter().enumerate() {
        let request = AppendStagedChunk {
            transaction: reference.clone(),
            index,
            chunk,
        };
        let original_context = context();
        match db
            .append_staged_chunk(original_context.clone(), request.clone())
            .await
        {
            Ok(_) => {}
            Err(error) => {
                assert_eq!(error.code, ErrorCode::UnknownOutcome);
                // A caller timeout can leave the original write completing.
                // Resolve the same manifest/index before retrying its exact
                // chunk. Neither the upload TTL nor the old worker is renewed.
                tokio::time::timeout(RESOLUTION_WINDOW, async {
                    loop {
                        match db
                            .staged_transaction_status(&original_context, &reference)
                            .await
                        {
                            Ok(status) if status.received_chunks.contains(&index) => {
                                assert_eq!(
                                    status.transaction.manifest_digest,
                                    reference.manifest_digest
                                );
                                break;
                            }
                            Ok(status) => {
                                assert!(matches!(status.outcome, StagedOutcome::Uploading));
                                match db
                                    .append_staged_chunk(original_context.clone(), request.clone())
                                    .await
                                {
                                    Ok(_) => break,
                                    Err(error) => assert_eq!(error.code, ErrorCode::UnknownOutcome),
                                }
                            }
                            // A loaded host can also withhold this strict-audited
                            // status read when its audit write misses its deadline.
                            Err(error) => assert!(
                                matches!(
                                    error.code,
                                    ErrorCode::UnknownOutcome | ErrorCode::Unavailable
                                ) || missed_deadline(&error),
                                "original staged status resolution rejected: {error:?}"
                            ),
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                    }
                })
                .await
                .expect("original staged chunk outcome did not resolve");
            }
        }
    }
    let original = resolved!(
        db,
        db.finalize_staged_transaction(context(), reference.clone())
    )
    .unwrap();
    resolved!(
        db,
        db.archive_history(
            context(),
            ArchiveHistory {
                archive_id: "large-period".into(),
                collection: "docs".into(),
                cutoff_revision: original.revision,
                destination: "cold".into(),
            },
        )
    )
    .unwrap();
    let state = db.engine().generation().unwrap();
    let archive = state.state.history_archives["large-period"].clone();
    assert!(
        archive.manifest.chunks.len() >= 2,
        "exercise real multiple-chunk archival"
    );
    assert!(state.state.collections["docs"].documents.is_empty());
    drop(state);
    let checkpoint = db
        .backup_checkpoint(context(), backups.as_ref(), uuid::Uuid::new_v4())
        .await
        .unwrap();
    let backup_id = checkpoint.backup_id();
    let encrypted = backups
        .session_get(
            backup_id,
            kasumi_store::BackupSessionSlot::Object(backup_id),
            8 << 20,
        )
        .await
        .unwrap()
        .unwrap();
    let full =
        kasumi_store::EncryptedBackup::from_bytes(&encrypted, 4 << 20, db.stores().application())
            .unwrap()
            .decrypt_fixture(
                "history",
                Arc::new(LocalKeyProvider::new([0xD3; 32])),
                db.stores().application(),
            )
            .await
            .unwrap();
    let full: serde_json::Value = serde_json::from_slice(&full.snapshot).unwrap();
    assert_eq!(full["kind"], "full_database");
    assert!(
        full["chunk_count"].as_u64().unwrap() >= 2,
        "exercise real multiple-chunk resident export"
    );
    db.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(db);
    drop(audit);
    drop(backups);
    external_change(&physical.storage.persistent, || {
        std::fs::remove_dir_all(&cold_path).unwrap();
    });
    let backups = Arc::new(
        kasumi_store::FilesystemBackupDestination::new_fixture(
            &backup_path,
            16 << 20,
            physical.storage.admission.memory().clone(),
        )
        .unwrap(),
    );
    let node = physical
        .storage
        .create_new(
            root.path().join("restored.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )
        .unwrap();
    let restored_audit =
        common::security_audit(node.clone(), physical.storage.admission.clone()).await;
    let target = TenantStore::initialize_catalog_fixture(
        node.clone(),
        "history".into(),
        Arc::new(LocalKeyProvider::new([0xD3; 32])),
    )
    .await
    .unwrap();
    // A fixture budget; use the API maximum so a loaded host's verification
    // of the 10.8 MB backup cannot be cut short.
    let restore_source = kasumi_engine::RestoreSource {
        timeout_ms: 600_000,
        destination_alias: "recovered".into(),
        destination: backups.clone(),
        keys: Arc::new(LocalKeyProvider::new([0xD3; 32])),
    };
    let restored = kasumi_engine::restore_local(
        &restore_source,
        kasumi_store::test_utils::initialize_custody_fixture(
            target,
            std::sync::Arc::new(kasumi_store::test_utils::LocalKeyProvider::new([241; 32])),
        )
        .await
        .unwrap(),
        common::local_restore_request(context(), checkpoint.checkpoint(), uuid::Uuid::new_v4()),
        restored_audit.admission().clone(),
        restored_audit.clone(),
    )
    .await
    .unwrap();
    assert!(restored.engine().generation().unwrap().state.suspended);
    let restored_archive = restored
        .engine()
        .generation()
        .unwrap()
        .state
        .history_archives["large-period"]
        .clone();
    assert_eq!(restored_archive.storage_destination, "recovered");
    assert_eq!(
        restored_archive.manifest, archive.manifest,
        "source provenance is immutable"
    );
    restored.complete_restore(context()).await.unwrap();
    restored
        .administer(context(), Operation::Suspend(false))
        .await
        .unwrap();
    assert_eq!(
        resolved!(restored, restored.get(&context(), "docs", "r0011"))
            .unwrap()
            .expect("document exists")
            .body["payload"]
            .as_str()
            .unwrap()
            .len(),
        900_000
    );
    assert_eq!(
        resolved!(
            restored,
            restored.finalize_staged_transaction(context(), reference.clone())
        )
        .unwrap(),
        original
    );
    let lease = resolved!(
        restored,
        restored.open_snapshot_lease(&context(), OpenSnapshotLease { ttl_ms: 60_000 })
    )
    .unwrap();
    let page = resolved!(
        restored,
        restored.scan_snapshot_page(
            &context(),
            ScanSnapshotPage {
                lease_id: lease.lease_id.clone(),
                collection: "docs".into(),
                after_id: None,
                limit: 12,
            },
        )
    )
    .unwrap();
    assert!(page.next_after_id.is_some(), "byte bound splits cold pages");
    assert!(
        page.documents
            .iter()
            .all(|doc| doc.version == original.revision)
    );
    restored
        .close_snapshot_lease(&context(), &lease.lease_id)
        .await
        .unwrap();
    restored.shutdown().await.unwrap();
    restored_audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(restored);
    drop(restored_audit);
    drop(restore_source);
    drop(backups);

    // Subsets, unavailable historical keys and corrupt/missing dependencies
    // cannot install either bootstrap or Raft identity.
    let dependency_path = backup_path
        .join("sessions")
        .join(backup_id.to_string())
        .join("objects")
        .join(format!("{}.kasumi", archive.manifest.chunks[1].object_id));
    let valid_dependency = std::fs::read(&dependency_path).unwrap();
    for (suffix, selected_id) in [
        (
            "subset",
            uuid::Uuid::parse_str(&archive.manifest_object_id).unwrap(),
        ),
        ("wrong-keys", backup_id),
        ("corrupt", backup_id),
        ("missing", backup_id),
    ] {
        if suffix == "corrupt" {
            let mut corrupt = valid_dependency.clone();
            let last = corrupt.len() - 1;
            corrupt[last] ^= 1;
            external_change(&physical.storage.persistent, || {
                std::fs::write(&dependency_path, corrupt).unwrap();
            });
        } else if suffix == "missing" {
            external_change(&physical.storage.persistent, || {
                std::fs::remove_file(&dependency_path).unwrap();
            });
        }
        let backups = Arc::new(
            kasumi_store::FilesystemBackupDestination::new_fixture(
                &backup_path,
                16 << 20,
                physical.storage.admission.memory().clone(),
            )
            .unwrap(),
        );
        let restore_source = kasumi_engine::RestoreSource {
            timeout_ms: 300_000,
            destination_alias: "recovered".into(),
            destination: backups.clone(),
            keys: Arc::new(LocalKeyProvider::new([0xD3; 32])),
        };
        let node = physical
            .storage
            .create_new(
                root.path().join(format!("{suffix}.kv")),
                kasumi_store::test_utils::NODE_STORE_ID,
            )
            .unwrap();
        let audit = common::security_audit(node.clone(), physical.storage.admission.clone()).await;
        let target = TenantStore::initialize_catalog_fixture(
            node.clone(),
            "history".into(),
            Arc::new(LocalKeyProvider::new(
                [if suffix == "wrong-keys" { 0xD4 } else { 0xD3 }; 32],
            )),
        )
        .await
        .unwrap();
        let domains = kasumi_store::test_utils::initialize_custody_fixture(
            target.clone(),
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await
        .unwrap();
        assert!(
            kasumi_engine::restore_local(
                &restore_source,
                domains.clone(),
                common::local_restore_request(
                    context(),
                    &kasumi_types::FullBackupCheckpoint {
                        backup_id: selected_id,
                        ..checkpoint.checkpoint().clone()
                    },
                    uuid::Uuid::new_v4()
                ),
                audit.admission().clone(),
                audit.clone(),
            )
            .await
            .is_err()
        );
        assert!(
            target
                .get("engine.bootstrap", b"manifest")
                .unwrap()
                .is_none()
        );
        let reopened = kasumi_store::test_utils::open_existing_custody_fixture(
            target.clone(),
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await
        .unwrap();
        assert!(
            reopened
                .custody()
                .store()
                .get("raft.meta", b"node_id")
                .unwrap()
                .is_none()
        );
        reopened.custody().store().shutdown().await.unwrap();
        reopened.application().shutdown().await.unwrap();
        domains.custody().store().shutdown().await.unwrap();
        target.shutdown().await.unwrap();
        audit.shutdown().await.unwrap();
        node.shutdown().await.unwrap();
        drop(restore_source);
        drop(backups);
        drop(reopened);
        drop(domains);
        drop(target);
        drop(audit);
        drop(node);
        if suffix == "corrupt" {
            external_change(&physical.storage.persistent, || {
                std::fs::write(&dependency_path, &valid_dependency).unwrap();
            });
        }
    }
}

struct PendingDestination {
    entered: tokio::sync::Notify,
}

#[tokio::test]
async fn scoped_feed_advances_through_filtered_commit_tail_and_emits_only_real_deletions() {
    let root = kasumi_store::test_utils::private_tempdir().unwrap();
    let physical = common::PhysicalFixture::new(&root.path().join("node.kv"), Default::default());
    let (db, audit, node) = open(
        &physical,
        &root.path().join("node.kv"),
        Limits::default(),
        true,
    )
    .await;
    collection(&db, "docs", CollectionRetentionClass::Operational).await;
    collection(&db, "other", CollectionRetentionClass::Operational).await;
    let mut write = batch("cross-collection", 0, 1);
    write.operations.push(Mutation::Put {
        collection: "other".into(),
        id: "x".into(),
        expected: Precondition::Absent,
        body: json!({"n": 99}),
    });
    let receipt = db.mutate(context(), write).await.unwrap();
    let first = db
        .read_change_feed(&context(), feed(ChangeFeedStart::Beginning, 1))
        .await
        .unwrap();
    let ChangeFeedPage::Events {
        events,
        next,
        caught_up,
        ..
    } = first.as_ref()
    else {
        panic!("unexpected gap")
    };
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].revision, receipt.revision);
    assert_eq!(events[0].commit_event_count, 2);
    assert_eq!(events[0].ordinal, 0);
    assert_eq!(next.after_sequence, 1);
    assert!(!*caught_up);
    let next = next.clone();
    drop(first);
    let second = db
        .read_change_feed(&context(), feed(ChangeFeedStart::After { cursor: next }, 1))
        .await
        .unwrap();
    let ChangeFeedPage::Events {
        events,
        next,
        caught_up,
        ..
    } = second.as_ref()
    else {
        panic!("unexpected gap")
    };
    assert!(events.is_empty());
    assert_eq!(
        next.after_sequence, 2,
        "a scoped consumer can complete the atomic commit"
    );
    assert!(*caught_up);
    let next = next.clone();
    drop(second);
    let deletion = db
        .mutate(
            context(),
            MutationBatch {
                idempotency_key: "delete".into(),
                read_set: vec![],
                operations: vec![
                    Mutation::Delete {
                        collection: "docs".into(),
                        id: "r0000".into(),
                        expected: Precondition::Any,
                    },
                    Mutation::Delete {
                        collection: "docs".into(),
                        id: "never-existed".into(),
                        expected: Precondition::Any,
                    },
                ],
            },
        )
        .await
        .unwrap();
    let page = db
        .read_change_feed(
            &context(),
            feed(ChangeFeedStart::After { cursor: next }, 10),
        )
        .await
        .unwrap();
    let ChangeFeedPage::Events { events, next, .. } = page.as_ref() else {
        panic!("unexpected gap")
    };
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].id, "r0000");
    assert_eq!(events[0].revision, deletion.revision);
    assert_eq!(events[0].commit_event_count, 1);
    assert!(events[0].document.is_none());
    assert_eq!(next.after_sequence, 3);
    db.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}

#[async_trait::async_trait]
impl BackupDestination for PendingDestination {
    fn namespace_binding(&self) -> anyhow::Result<kasumi_types::BackupNamespaceBinding> {
        anyhow::bail!("pending test destination has no physical namespace")
    }
    async fn session_get(
        &self,
        _session: uuid::Uuid,
        _slot: kasumi_store::BackupSessionSlot,
        _limit: usize,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        Ok(None)
    }
    async fn session_put(
        &self,
        _session: uuid::Uuid,
        _slot: kasumi_store::BackupSessionSlot,
        _bytes: kasumi_store::BackupUpload,
    ) -> anyhow::Result<()> {
        self.entered.notify_one();
        std::future::pending().await
    }

    async fn put(&self, _id: uuid::Uuid, _bytes: kasumi_store::BackupUpload) -> anyhow::Result<()> {
        self.entered.notify_one();
        std::future::pending().await
    }
    async fn get(&self, _id: uuid::Uuid, _max_bytes: usize) -> anyhow::Result<Vec<u8>> {
        anyhow::bail!("no object was published")
    }
}

#[tokio::test]
async fn shutdown_cancels_pending_archive_upload_and_keeps_source_rows_on_restart() {
    let root = kasumi_store::test_utils::private_tempdir().unwrap();
    let path = root.path().join("node.kv");
    let physical = common::PhysicalFixture::new(&path, Default::default());
    let (db, audit, node) = open(&physical, &path, Limits::default(), true).await;
    collection(&db, "docs", CollectionRetentionClass::ArchivableHistory).await;
    let cutoff = db
        .mutate(context(), batch("seed", 0, 1))
        .await
        .unwrap()
        .revision;
    let pending = Arc::new(PendingDestination {
        entered: tokio::sync::Notify::new(),
    });
    db.install_archive_destination("pending".into(), pending.clone())
        .unwrap();
    let task = tokio::spawn({
        let db = db.clone();
        async move {
            db.archive_history(
                context(),
                ArchiveHistory {
                    archive_id: "interrupted".into(),
                    collection: "docs".into(),
                    cutoff_revision: cutoff,
                    destination: "pending".into(),
                },
            )
            .await
        }
    });
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        pending.entered.notified(),
    )
    .await
    .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), db.shutdown())
        .await
        .unwrap()
        .unwrap();
    assert!(task.await.unwrap().is_err());
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(db);
    drop(audit);
    let (db, audit, node) = open(&physical, &path, Limits::default(), false).await;
    assert_eq!(
        db.get(&context(), "docs", "r0000")
            .await
            .unwrap()
            .expect("document exists")
            .version,
        cutoff
    );
    assert!(
        db.engine()
            .generation()
            .unwrap()
            .state
            .history_archives
            .is_empty()
    );
    assert!(
        db.engine().generation().unwrap().state.collections["docs"]
            .archived_documents
            .is_empty()
    );
    let backup = tokio::spawn({
        let db = db.clone();
        let pending = pending.clone();
        async move {
            db.backup(context(), pending.as_ref(), uuid::Uuid::new_v4())
                .await
        }
    });
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        pending.entered.notified(),
    )
    .await
    .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), db.shutdown())
        .await
        .unwrap()
        .unwrap();
    assert!(backup.await.unwrap().is_err());
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}

/// Archived objects that stop answering once `stalled` is set.
struct StallingReads {
    inner: Arc<kasumi_store::FilesystemBackupDestination>,
    stalled: std::sync::atomic::AtomicBool,
}
impl StallingReads {
    async fn stall(&self) {
        if self.stalled.load(std::sync::atomic::Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
    }
}
#[async_trait::async_trait]
impl BackupDestination for StallingReads {
    fn namespace_binding(&self) -> anyhow::Result<kasumi_types::BackupNamespaceBinding> {
        self.inner.namespace_binding()
    }
    async fn put(&self, id: uuid::Uuid, bytes: kasumi_store::BackupUpload) -> anyhow::Result<()> {
        self.inner.put(id, bytes).await
    }
    async fn get(&self, id: uuid::Uuid, max_bytes: usize) -> anyhow::Result<Vec<u8>> {
        self.stall().await;
        self.inner.get(id, max_bytes).await
    }
    async fn session_put(
        &self,
        session: uuid::Uuid,
        slot: kasumi_store::BackupSessionSlot,
        bytes: kasumi_store::BackupUpload,
    ) -> anyhow::Result<()> {
        self.inner.session_put(session, slot, bytes).await
    }
    async fn session_get(
        &self,
        session: uuid::Uuid,
        slot: kasumi_store::BackupSessionSlot,
        max_bytes: usize,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        self.stall().await;
        self.inner.session_get(session, slot, max_bytes).await
    }
    async fn session_objects(
        &self,
        aborted: &kasumi_store::VerifiedBackupAbort,
        limit: usize,
    ) -> anyhow::Result<kasumi_store::BackupSessionObjectPage> {
        self.inner.session_objects(aborted, limit).await
    }
    async fn session_delete(
        &self,
        aborted: &kasumi_store::VerifiedBackupAbort,
        objects: &[kasumi_store::BackupSessionObject],
    ) -> anyhow::Result<()> {
        self.inner.session_delete(aborted, objects).await
    }
}

#[tokio::test]
async fn stalled_archive_point_reads_expire_and_release_their_query_workers() {
    let root = kasumi_store::test_utils::private_tempdir().unwrap();
    let physical = common::PhysicalFixture::new(&root.path().join("node.kv"), Default::default());
    let destination = Arc::new(StallingReads {
        inner: Arc::new(
            kasumi_store::FilesystemBackupDestination::new_fixture(
                root.path().join("history-objects"),
                16 << 20,
                physical.storage.admission.memory().clone(),
            )
            .unwrap(),
        ),
        stalled: false.into(),
    });
    let (db, audit, node) = open(
        &physical,
        &root.path().join("node.kv"),
        Limits::default(),
        true,
    )
    .await;
    db.install_archive_destination("cold".into(), destination.clone())
        .unwrap();
    collection(&db, "docs", CollectionRetentionClass::ArchivableHistory).await;
    let cutoff = db
        .mutate(context(), batch("seed", 0, 8))
        .await
        .unwrap()
        .revision;
    db.archive_history(
        context(),
        ArchiveHistory {
            archive_id: "stalled".into(),
            collection: "docs".into(),
            cutoff_revision: cutoff,
            destination: "cold".into(),
        },
    )
    .await
    .unwrap();
    destination
        .stalled
        .store(true, std::sync::atomic::Ordering::SeqCst);
    // More stalled reads than the four query workers: each one expires and
    // returns its worker instead of holding it for as long as the archive.
    let reads = (0..6)
        .map(|n| {
            let db = db.clone();
            tokio::spawn(async move {
                db.get(&context(), "docs", &format!("r{n:04}"))
                    .await
                    .map(|_| ())
            })
        })
        .collect::<Vec<_>>();
    tokio::time::timeout(kasumi_store::NATIVE_READ_TIMEOUT * 6, async {
        for read in reads {
            let error = read.await.unwrap().expect_err("stalled archive read");
            assert_eq!(error.code, ErrorCode::ResourceExhausted);
            assert_eq!(error.message, "point read deadline exceeded");
        }
    })
    .await
    .expect("archived point reads have a deadline");
    destination
        .stalled
        .store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        db.get(&context(), "docs", "r0007")
            .await
            .unwrap()
            .expect("archived document exists")
            .body["n"],
        7
    );
    db.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}

/// One grouped report over the same invoices, in a collection with declared
/// indexes (indexed groups and index-only counts) and in one without any
/// (scanned groups read from stored documents), before and after archival
/// moves every body to cold history, and after a hot write joins them.
#[tokio::test]
async fn grouped_reports_rank_alike_for_indexed_scanned_and_archived_invoices() {
    let root = kasumi_store::test_utils::private_tempdir().unwrap();
    let physical = common::PhysicalFixture::new(&root.path().join("node.kv"), Default::default());
    let destination = Arc::new(
        kasumi_store::FilesystemBackupDestination::new_fixture(
            root.path().join("history-objects"),
            16 << 20,
            physical.storage.admission.memory().clone(),
        )
        .unwrap(),
    );
    let (db, audit, node) = open(
        &physical,
        &root.path().join("node.kv"),
        Limits::default(),
        true,
    )
    .await;
    db.install_archive_destination("cold".into(), destination.clone())
        .unwrap();
    for (name, indexed) in [("invoices", true), ("ledger", false)] {
        let indexes: Vec<IndexDefinition> = if indexed {
            [
                ("/status", ScalarType::String),
                ("/region", ScalarType::String),
                ("/amount", ScalarType::Number),
            ]
            .map(|(path, kind)| IndexDefinition {
                name: path[1..].into(),
                fields: vec![IndexField {
                    path: path.into(),
                    kind,
                }],
                unique: false,
                text: None,
            })
            .into()
        } else {
            vec![]
        };
        report_collection(&db, name, indexes).await;
    }
    // Floating-point sums would rank alpha above beta (2^53 + 1 rounds to
    // 2^53) and gamma above delta (0.1 + 0.2 + 100 > 100.3). Equal totals rank
    // by region, which puts north, tied with coast, sixth. Absent and null
    // regions are two groups; null and absent amounts add nothing.
    let invoices = [
        json!({"region":"beta","status":"paid","amount":9007199254740993u64}),
        json!({"region":"alpha","status":"paid","amount":9007199254740992u64}),
        json!({"region":"alpha","status":"open","amount":5}),
        json!({"region":"gamma","status":"paid","amount":0.1}),
        json!({"region":"gamma","status":"paid","amount":0.2}),
        json!({"region":"gamma","status":"paid","amount":100}),
        json!({"region":"delta","status":"paid","amount":100.3}),
        json!({"region":"coast","status":"paid","amount":50}),
        json!({"region":"coast","status":"paid","amount":50.25}),
        json!({"region":"north","status":"paid","amount":100.25}),
        json!({"region":"north","status":"paid","amount":null}),
        json!({"region":"north","status":"paid"}),
        json!({"status":"paid","amount":40}),
        json!({"region":null,"status":"paid","amount":40}),
        json!({"region":"west","status":"open","amount":1000000}),
    ];
    let put = |key: &str, first: usize, bodies: &[serde_json::Value]| MutationBatch {
        idempotency_key: key.into(),
        read_set: vec![],
        operations: ["invoices", "ledger"]
            .into_iter()
            .flat_map(|collection| {
                bodies
                    .iter()
                    .enumerate()
                    .map(move |(n, body)| Mutation::Put {
                        collection: collection.into(),
                        id: format!("i{:02}", first + n),
                        expected: Precondition::Absent,
                        body: body.clone(),
                    })
            })
            .collect(),
    };
    let cutoff = resolved!(db, db.mutate(context(), put("report-seed", 0, &invoices)))
        .unwrap()
        .revision;

    let query = |collection: &str, value: serde_json::Value| {
        let mut value = value;
        value["collection"] = json!(collection);
        // The unindexed copy is read by scanning its stored documents.
        if collection == "ledger" {
            value["allow_scan"] = json!(true);
        }
        serde_json::from_value::<QueryRequest>(value).unwrap()
    };
    let revenue = json!({
        "filter": {"/status": "paid"},
        "group_by": ["/region"],
        "aggregate": {"invoices": {"count": "*"}, "revenue": {"sum": "/amount"}},
        "sort": ["-/values/revenue", "/group/region"],
        "limit": 5
    });
    let mut every_region = revenue.clone();
    every_region.as_object_mut().unwrap().remove("limit");
    let busiest = json!({
        "filter": {"/status": "paid"},
        "group_by": ["/region"],
        "aggregate": {"invoices": {"count": "*"}},
        "sort": ["-/values/invoices", "/group/region"],
        "limit": 3
    });
    let busiest_overall = json!({
        "group_by": ["/region"],
        "aggregate": {"invoices": {"count": "*"}},
        "sort": ["-/values/invoices", "/group/region"],
        "limit": 3
    });
    let last_regions = json!({
        "filter": {"/status": "paid"},
        "group_by": ["/region"],
        "aggregate": {"revenue": {"sum": "/amount"}},
        "sort": ["-/group/region"],
        "limit": 2
    });
    let group = |region: Option<serde_json::Value>, values: serde_json::Value| match region {
        Some(region) => json!({"group": {"region": region}, "values": values}),
        None => json!({"group": {}, "values": values}),
    };
    let rev = |region: &str, invoices: u64, revenue: serde_json::Value| {
        group(
            Some(json!(region)),
            json!({"invoices": invoices, "revenue": revenue}),
        )
    };
    let mut ranked = vec![
        rev("beta", 1, json!(9007199254740993u64)),
        rev("alpha", 1, json!(9007199254740992u64)),
        rev("delta", 1, json!(100.3)),
        rev("gamma", 3, json!(100.3)),
        rev("coast", 2, json!(100.25)),
        rev("north", 3, json!(100.25)),
        group(None, json!({"invoices": 1, "revenue": 40})),
        group(Some(json!(null)), json!({"invoices": 1, "revenue": 40})),
    ];
    let count =
        |region: &str, invoices: u64| group(Some(json!(region)), json!({"invoices": invoices}));
    let expectations = |ranked: &[serde_json::Value], north: u64| {
        vec![
            (revenue.clone(), ranked[..5].to_vec()),
            (every_region.clone(), ranked.to_vec()),
            (
                busiest.clone(),
                if north > 3 {
                    vec![count("north", north), count("gamma", 3), count("coast", 2)]
                } else {
                    vec![count("gamma", 3), count("north", 3), count("coast", 2)]
                },
            ),
            (
                busiest_overall.clone(),
                if north > 3 {
                    vec![count("north", north), count("gamma", 3), count("alpha", 2)]
                } else {
                    vec![count("gamma", 3), count("north", 3), count("alpha", 2)]
                },
            ),
            (
                last_regions.clone(),
                vec![
                    ranked
                        .iter()
                        .find(|entry| entry["group"]["region"] == "north")
                        .map(|entry| {
                            group(
                                Some(json!("north")),
                                json!({"revenue": entry["values"]["revenue"]}),
                            )
                        })
                        .unwrap(),
                    group(Some(json!("gamma")), json!({"revenue": 100.3})),
                ],
            ),
        ]
    };
    let check = |stage: &'static str,
                 expected: Vec<(serde_json::Value, Vec<serde_json::Value>)>| {
        let db = db.clone();
        async move {
            for collection in ["invoices", "ledger"] {
                let requests: Vec<QueryRequest> = expected
                    .iter()
                    .map(|(request, _)| query(collection, request.clone()))
                    .collect();
                for (request, (_, groups)) in requests.iter().zip(&expected) {
                    let response = resolved!(db, db.query(&context(), request.clone())).unwrap();
                    assert_eq!(
                        &response.aggregates, groups,
                        "{stage} {collection} query {request:?}"
                    );
                    assert!(response.rows.is_empty() && response.cursor.is_none());
                }
                let snapshot = resolved!(
                    db,
                    db.read_snapshot(
                        &context(),
                        ReadSnapshotRequest {
                            documents: vec![],
                            queries: requests.clone(),
                            time_bounds: None,
                        },
                    )
                )
                .unwrap();
                for (result, (_, groups)) in snapshot.queries.iter().zip(&expected) {
                    assert_eq!(&result.aggregates, groups, "{stage} {collection} snapshot");
                }
            }
        }
    };
    check("resident", expectations(&ranked, 3)).await;

    for collection in ["invoices", "ledger"] {
        resolved!(
            db,
            db.archive_history(
                context(),
                ArchiveHistory {
                    archive_id: format!("report-{collection}"),
                    collection: collection.into(),
                    cutoff_revision: cutoff,
                    destination: "cold".into(),
                },
            )
        )
        .unwrap();
    }
    let state = db.engine().generation().unwrap();
    for collection in ["invoices", "ledger"] {
        assert_eq!(state.state.collections[collection].documents.len(), 0);
        assert_eq!(
            state.state.collections[collection].archived_documents.len(),
            invoices.len()
        );
    }
    drop(state);
    check("archived", expectations(&ranked, 3)).await;

    // A hot invoice ties north with delta and gamma, so coast drops out.
    resolved!(
        db,
        db.mutate(
            context(),
            put(
                "report-hot",
                invoices.len(),
                &[json!({"region":"north","status":"paid","amount":0.05})]
            )
        )
    )
    .unwrap();
    ranked[5] = rev("north", 4, json!(100.3));
    ranked[2..6].sort_by_key(|entry| {
        (
            entry["values"]["revenue"] != json!(100.3),
            entry["group"]["region"].as_str().unwrap().to_owned(),
        )
    });
    assert_eq!(
        ranked[..6]
            .iter()
            .map(|entry| entry["group"]["region"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["beta", "alpha", "delta", "gamma", "north", "coast"]
    );
    check("archived with hot", expectations(&ranked, 4)).await;

    db.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}

/// An append-only archivable collection with these indexes. As in
/// `collection`, an uncertain creation is resolved by its applied effect.
async fn report_collection(db: &Database, name: &str, indexes: Vec<IndexDefinition>) {
    let created = db
        .administer(
            context(),
            Operation::CreateCollection(CollectionDefinition {
                name: name.into(),
                write_mode: CollectionWriteMode::AppendOnly,
                retention_class: CollectionRetentionClass::ArchivableHistory,
                schema: json!({"type":"object"}),
                indexes,
                strict_read_audit: false,
            }),
        )
        .await;
    match created {
        Ok(_) => {}
        Err(error) if error.code == ErrorCode::UnknownOutcome => {
            tokio::time::timeout(RESOLUTION_WINDOW, async {
                while !db
                    .engine()
                    .generation()
                    .unwrap()
                    .state
                    .collections
                    .contains_key(name)
                {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("uncertain collection {name} never applied: {error:?}"));
        }
        Err(error) => panic!("collection {name} rejected: {error:?}"),
    }
}
