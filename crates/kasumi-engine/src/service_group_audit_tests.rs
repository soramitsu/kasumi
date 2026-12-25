type StrictRead = tokio::task::JoinHandle<Result<()>>;

fn strict_reader(fixture: &CredentialFixture, principal: &str, request: &str) -> RequestContext {
    RequestContext {
        principal: principal.into(),
        request_id: request.into(),
        ..fixture.context.clone()
    }
}

/// Start one strict read of `first` and wait until its audit is queued behind
/// the proposal gate, which the caller holds with `queued` commands waiting.
async fn queue_strict_read(
    fixture: &CredentialFixture,
    context: RequestContext,
    queued: usize,
) -> StrictRead {
    let db = fixture.db.clone();
    let read = tokio::spawn(async move {
        db.read_snapshot(
            &context,
            ReadSnapshotRequest {
                documents: vec![DocumentKey {
                    collection: "first".into(),
                    id: "missing".into(),
                }],
                queries: vec![],
                time_bounds: None,
            },
        )
        .await
        .map(drop)
    });
    wait_until(|| fixture.db.proposals.queued_for_test() == queued + 1).await;
    read
}

async fn wait_until(mut done: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !done() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

async fn queue_put(
    fixture: &CredentialFixture,
    id: &str,
    queued: usize,
) -> tokio::task::JoinHandle<Result<WriteReceipt>> {
    let db = fixture.db.clone();
    let context = fixture.context.clone();
    let batch = grouped_put(id, id);
    let put = tokio::spawn(async move { db.mutate(context, batch).await });
    wait_until(|| fixture.db.proposals.queued_for_test() == queued + 1).await;
    put
}

/// Every audit event after the first `skip`, as (action, request, revision).
fn audit_events(db: &Database, skip: usize) -> Vec<(String, String, u64)> {
    db.engine
        .generation()
        .unwrap()
        .state
        .audits
        .iter()
        .skip(skip)
        .map(|event| {
            (
                event.action.clone(),
                event.request_id.clone(),
                event.data_revision.unwrap(),
            )
        })
        .collect()
}

fn position(db: &Database) -> (u64, usize) {
    let generation = db.engine.generation().unwrap();
    (generation.state.revision, generation.state.audits.len())
}

#[tokio::test]
async fn a_lone_strict_read_commits_its_record_with_its_publication() {
    let fixture = snapshot_audit_fixture().await;
    let before = fixture.db.group.fixture_local_joined_appends().unwrap();
    let (revision, count) = position(&fixture.db);
    fixture
        .db
        .read_snapshot(&fixture.context, snapshot_audit_request())
        .await
        .unwrap();
    let after = fixture.db.group.fixture_local_joined_appends().unwrap();
    assert_eq!(after.applied, before.applied + 1, "two commits, not one");
    assert_eq!(after.groups, before.groups, "a lone caller waited");
    assert_eq!(position(&fixture.db), (revision + 1, count + 2));
    // Nothing had to be made durable ahead of the shared transaction.
    assert_eq!(fixture.db.stores.deferred_flushes_for_test(), 0);
    fixture.close().await;
}

#[tokio::test]
async fn strict_reads_waiting_together_share_one_publication_and_keep_their_own_events() {
    let fixture = snapshot_audit_fixture().await;
    let before = fixture.db.group.fixture_local_joined_appends().unwrap();
    let (revision, count) = position(&fixture.db);
    let gate = fixture.db.proposal_gate.lock().await;
    let mut reads = Vec::new();
    for index in 0..5 {
        let context = strict_reader(&fixture, "owner", &format!("read-{index}"));
        reads.push(queue_strict_read(&fixture, context, index).await);
    }
    assert!(reads.iter().all(|read| !read.is_finished()));
    assert_eq!(position(&fixture.db), (revision, count));
    drop(gate);
    for read in reads {
        read.await.unwrap().unwrap();
    }
    let after = fixture.db.group.fixture_local_joined_appends().unwrap();
    assert_eq!(after.groups, before.groups + 1);
    assert_eq!(after.applied, before.applied + 5);
    // Five entries with consecutive revisions, five events, in their order.
    assert_eq!(position(&fixture.db), (revision + 5, count + 5));
    let expected: Vec<_> = (0..5)
        .map(|index| ("read".into(), format!("read-{index}"), revision))
        .collect();
    assert_eq!(audit_events(&fixture.db, count), expected);
    fixture.close().await;
}

#[tokio::test]
async fn read_audits_and_independent_mutations_share_one_publication_in_their_order() {
    let fixture = snapshot_audit_fixture().await;
    let before = fixture.db.group.fixture_local_joined_appends().unwrap();
    let (revision, count) = position(&fixture.db);
    let gate = fixture.db.proposal_gate.lock().await;
    let first = queue_put(&fixture, "a", 0).await;
    let read = queue_strict_read(&fixture, strict_reader(&fixture, "owner", "between"), 1).await;
    let second = queue_put(&fixture, "b", 2).await;
    let last = queue_strict_read(&fixture, strict_reader(&fixture, "owner", "last"), 3).await;
    // The same target as an earlier member: it must see that one applied.
    let conflicting = queue_put(&fixture, "a", 4).await;
    let after_it = queue_strict_read(&fixture, strict_reader(&fixture, "owner", "after"), 5).await;
    drop(gate);
    assert_eq!(first.await.unwrap().unwrap().revision, revision + 1);
    read.await.unwrap().unwrap();
    assert_eq!(second.await.unwrap().unwrap().revision, revision + 3);
    last.await.unwrap().unwrap();
    // An exact repetition is answered from the first member's receipt.
    assert_eq!(conflicting.await.unwrap().unwrap().revision, revision + 1);
    after_it.await.unwrap().unwrap();
    let after = fixture.db.group.fixture_local_joined_appends().unwrap();
    assert_eq!(after.groups, before.groups + 2);
    assert_eq!(after.applied, before.applied + 6);
    let events = audit_events(&fixture.db, count);
    let reads: Vec<_> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| event.0 == "read")
        .map(|(at, event)| (at, event.1.as_str(), event.2))
        .collect();
    assert_eq!(
        reads,
        [
            (1, "between", revision),
            (3, "last", revision),
            (events.len() - 1, "after", revision)
        ],
        "{events:?}"
    );
    assert!(
        fixture
            .db
            .get(&fixture.context, "docs", "b")
            .await
            .unwrap()
            .is_some()
    );
    fixture.close().await;
}

#[tokio::test]
async fn a_strict_reader_revoked_while_audits_wait_is_refused_alone_and_nothing_is_released() {
    let fixture = snapshot_audit_fixture().await;
    let mut policy = Policy::clone(&fixture.db.engine.generation().unwrap().state.policy);
    policy.grants.push(Grant {
        principal: "reader".into(),
        collection: None,
        actions: BTreeSet::from([Action::Read]),
    });
    fixture
        .db
        .administer(
            fixture.context.clone(),
            Operation::SetPolicy(policy.clone()),
        )
        .await
        .unwrap();
    policy.grants.retain(|grant| grant.principal != "reader");
    let (revision, count) = position(&fixture.db);
    let gate = fixture.db.proposal_gate.lock().await;
    // The revocation is ordered first, but both readers were authorized and
    // served their data from the state before it.
    let db = fixture.db.clone();
    let context = strict_reader(&fixture, "owner", "revoke");
    let revoke =
        tokio::spawn(async move { db.administer(context, Operation::SetPolicy(policy)).await });
    wait_until(|| fixture.db.proposals.queued_for_test() == 1).await;
    let revoked =
        queue_strict_read(&fixture, strict_reader(&fixture, "reader", "revoked"), 1).await;
    let allowed = queue_strict_read(&fixture, strict_reader(&fixture, "owner", "kept"), 2).await;
    let before = fixture.db.group.fixture_local_joined_appends().unwrap();
    drop(gate);
    revoke.await.unwrap().unwrap();
    assert_eq!(
        revoked.await.unwrap().unwrap_err().code,
        ErrorCode::Forbidden
    );
    // Its own audit applied, but the policy epoch it read under has passed.
    allowed.await.unwrap().unwrap_err();
    let after = fixture.db.group.fixture_local_joined_appends().unwrap();
    assert_eq!(after.groups, before.groups + 1);
    let reads: Vec<_> = audit_events(&fixture.db, count)
        .into_iter()
        .filter(|event| event.0 == "read")
        .collect();
    assert_eq!(reads, [("read".into(), "kept".into(), revision)]);
    // The refused member is one entry of the group like any other.
    assert_eq!(position(&fixture.db).0, revision + 3);
    fixture.close().await;
}

#[tokio::test]
async fn a_permission_revoked_after_a_grouped_audit_withholds_the_result() {
    let fixture = snapshot_audit_fixture().await;
    let (revision, count) = position(&fixture.db);
    let gate = fixture.db.proposal_gate.lock().await;
    let context = strict_reader(&fixture, "owner", "late");
    let read = fixture.db.read_snapshot(&context, snapshot_audit_request());
    tokio::pin!(read);
    tokio::select! {
        biased;
        () = wait_until(|| fixture.db.proposals.queued_for_test() == 1) => {},
        _ = &mut read => panic!("a strict read finished without its audit"),
    }
    let other = queue_strict_read(&fixture, strict_reader(&fixture, "owner", "other"), 1).await;
    drop(gate);
    // The group commits while the first caller is not polled.
    other.await.unwrap().unwrap();
    assert_eq!(position(&fixture.db), (revision + 2, count + 3));
    let mut policy = Policy::clone(&fixture.db.engine.generation().unwrap().state.policy);
    policy.grants[0].actions.remove(&Action::Read);
    fixture
        .db
        .administer(fixture.context.clone(), Operation::SetPolicy(policy))
        .await
        .unwrap();
    assert_eq!(read.await.unwrap_err().code, ErrorCode::Forbidden);
    // The audit of the withheld result stays: it was durable first.
    assert_eq!(
        audit_events(&fixture.db, count)
            .iter()
            .filter(|event| event.1 == "late")
            .count(),
        2
    );
    fixture.close().await;
}

#[tokio::test]
async fn a_cancelled_strict_reader_leaves_its_event_and_does_not_hold_up_its_group() {
    let fixture = snapshot_audit_fixture().await;
    let before = fixture.db.group.fixture_local_joined_appends().unwrap();
    let (revision, count) = position(&fixture.db);
    let gate = fixture.db.proposal_gate.lock().await;
    let mut reads = Vec::new();
    for index in 0..3 {
        let context = strict_reader(&fixture, "owner", &format!("read-{index}"));
        reads.push(queue_strict_read(&fixture, context, index).await);
    }
    // The driver of the group itself, whose caller goes away.
    reads[0].abort();
    drop(gate);
    for (index, read) in reads.into_iter().enumerate() {
        match read.await {
            Err(error) => assert!(index == 0 && error.is_cancelled()),
            Ok(result) => {
                assert_ne!(index, 0);
                result.unwrap();
            }
        }
    }
    fixture.db.work.drain().await;
    let after = fixture.db.group.fixture_local_joined_appends().unwrap();
    assert_eq!(after.groups, before.groups + 1);
    let expected: Vec<_> = (0..3)
        .map(|index| ("read".into(), format!("read-{index}"), revision))
        .collect();
    assert_eq!(audit_events(&fixture.db, count), expected);
    fixture.close().await;
}

#[tokio::test]
async fn a_refused_group_audits_and_releases_nothing_and_the_readers_can_retry() {
    use crate::application_sources::completion::{CompletionCheckpoint, CompletionFault};
    let fixture = snapshot_audit_fixture().await;
    let start = position(&fixture.db);
    fixture
        .db
        .engine
        .application_sources_for_test()
        .unwrap()
        .arm_completion_fault_for_test(
            CompletionCheckpoint::Queued,
            CompletionFault::Window(Box::new(|| {
                kasumi_store::NodeDisk::fixture_refuse_transactions_on_this_thread(1);
            })),
        );
    for refused in [true, false] {
        let gate = fixture.db.proposal_gate.lock().await;
        let mut reads = Vec::new();
        for index in 0..2 {
            let context = strict_reader(&fixture, "owner", &format!("read-{index}"));
            reads.push(queue_strict_read(&fixture, context, index).await);
        }
        drop(gate);
        for read in reads {
            let result = read.await.unwrap();
            if refused {
                assert_eq!(result.unwrap_err().code, ErrorCode::ResourceExhausted);
            } else {
                result.unwrap();
            }
        }
        assert_eq!(fixture.db.serving_failure_class(), None);
        if refused {
            assert_eq!(position(&fixture.db), start);
        }
    }
    assert_eq!(position(&fixture.db), (start.0 + 2, start.1 + 2));
    fixture.close().await;
}

#[tokio::test]
async fn grouped_read_audits_replay_as_separate_entries_after_a_physical_reopen() {
    let fixture = snapshot_audit_fixture().await;
    // Recovery starts before the group and replays each member's own record.
    fixture.db.group.snapshot().await.unwrap();
    let policy = Policy::clone(&fixture.db.engine.generation().unwrap().state.policy);
    let (_, count) = position(&fixture.db);
    let gate = fixture.db.proposal_gate.lock().await;
    let read = queue_strict_read(&fixture, strict_reader(&fixture, "owner", "one"), 0).await;
    let put = queue_put(&fixture, "a", 1).await;
    let last = queue_strict_read(&fixture, strict_reader(&fixture, "owner", "two"), 2).await;
    drop(gate);
    read.await.unwrap().unwrap();
    put.await.unwrap().unwrap();
    last.await.unwrap().unwrap();
    fixture.db.work.drain().await;
    let expected = position(&fixture.db);
    let events = audit_events(&fixture.db, count);
    assert_eq!(events.len(), 3);
    let fixture = reopen_group_fixture(fixture, policy, false).await;
    assert_eq!(position(&fixture.db), expected);
    assert_eq!(audit_events(&fixture.db, count), events);
    assert_eq!(
        fixture.db.engine.generation().unwrap().state.document_count,
        1
    );
    fixture.close().await;
}

/// Strict-read fixture on a device that loses everything not synchronized.
async fn fixture_on_faulty_disk(
    disk: kasumi_store::test_utils::FaultBackend,
    create: bool,
) -> CredentialFixture {
    let directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let (persistent, scratch) = crate::test_utils::fixture_disk_configs(directory.path()).unwrap();
    let storage =
        crate::test_utils::FixtureStorage::open(&persistent, &scratch, Default::default()).unwrap();
    let native = kasumi_store::test_utils::storage_admission();
    let (persistent, scratch) = (storage.persistent.clone(), storage.scratch.clone());
    let node = if create {
        kasumi_store::NodeStore::create_fixture_backend_on_disk(disk, native, persistent, scratch)
    } else {
        kasumi_store::NodeStore::open_fixture_backend_on_disk(disk, native, persistent, scratch)
    }
    .unwrap();
    let provider = Arc::new(LocalKeyProvider::new([0x97; 32]));
    let custody = Arc::new(LocalKeyProvider::new([241; 32]));
    let context = RequestContext {
        authorization: RequestAuthorization::service_identity(),
        tenant: "audit-crash".into(),
        principal: "owner".into(),
        scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin]),
        request_id: "crash-test".into(),
    };
    let policy = Policy {
        grants: vec![Grant {
            principal: context.principal.clone(),
            collection: None,
            actions: context.scopes.clone(),
        }],
        strict_read_audit: false,
    };
    let (audit, stores) = if create {
        let security = TenantStore::initialize_catalog_fixture(
            node.clone(),
            crate::SECURITY_TENANT.into(),
            provider.clone(),
        )
        .await
        .unwrap();
        let store =
            TenantStore::initialize_catalog_fixture(node.clone(), context.tenant.clone(), provider)
                .await
                .unwrap();
        (
            SecurityAudit::initialize(security, Default::default(), storage.admission.clone())
                .unwrap(),
            kasumi_store::test_utils::initialize_custody_fixture(store, custody)
                .await
                .unwrap(),
        )
    } else {
        let security = TenantStore::open_existing_fixture(
            node.clone(),
            crate::SECURITY_TENANT.into(),
            provider.clone(),
        )
        .await
        .unwrap();
        (
            SecurityAudit::open(security, Default::default(), storage.admission.clone()).unwrap(),
            kasumi_store::TenantStorageSet::open_existing_fixture(
                node.clone(),
                context.tenant.clone(),
                provider,
                custody,
            )
            .await
            .unwrap(),
        )
    };
    let db = crate::test_utils::open_fixture(stores, policy, Limits::default(), audit.clone())
        .await
        .unwrap();
    CredentialFixture {
        storage,
        node,
        db,
        audit,
        context,
        _directory: directory,
    }
}

/// Two strict reads and an independent write that wait together, on a device
/// that stops at every possible point of their one commit, synchronizations
/// included. No result leaves before its audit is durable, no member appears
/// without the others, and a restart finds exactly the acknowledged state.
#[tokio::test]
async fn a_crash_at_every_point_of_a_group_keeps_all_of_its_members_or_none() {
    let seed = kasumi_store::test_utils::FaultBackend::new();
    let fixture = fixture_on_faulty_disk(seed.clone(), true).await;
    for (name, strict) in [("docs", false), ("first", true)] {
        fixture
            .db
            .administer(
                fixture.context.clone(),
                Operation::CreateCollection(CollectionDefinition {
                    name: name.into(),
                    write_mode: CollectionWriteMode::Mutable,
                    retention_class: CollectionRetentionClass::Operational,
                    schema: json!({"type":"object"}),
                    indexes: vec![],
                    strict_read_audit: strict,
                }),
            )
            .await
            .unwrap();
    }
    let start = position(&fixture.db);
    fixture.close().await;

    let mut outcomes = [0usize; 2];
    let mut failure = 0;
    loop {
        let disk = seed.crash();
        let fixture = fixture_on_faulty_disk(disk.clone(), false).await;
        assert_eq!(position(&fixture.db), start);
        let before = fixture.db.group.fixture_local_joined_appends().unwrap();
        let gate = fixture.db.proposal_gate.lock().await;
        let one = queue_strict_read(&fixture, strict_reader(&fixture, "owner", "one"), 0).await;
        let put = queue_put(&fixture, "a", 1).await;
        let two = queue_strict_read(&fixture, strict_reader(&fixture, "owner", "two"), 2).await;
        disk.fail_after(failure);
        drop(gate);
        let answers = [
            one.await.unwrap().is_ok(),
            put.await.unwrap().is_ok(),
            two.await.unwrap().is_ok(),
        ];
        assert!(
            answers.iter().all(|answer| *answer == answers[0]),
            "members of one group were answered differently at {failure}: {answers:?}"
        );
        let acknowledged = answers[0];
        let survivor = disk.crash();
        disk.disarm();
        if acknowledged {
            let after = fixture.db.group.fixture_local_joined_appends().unwrap();
            assert_eq!(after.groups, before.groups + 1);
        }
        // A failed commit fences this writer; its owners report that here.
        let shutdown = fixture.db.shutdown().await;
        assert!(shutdown.is_ok() || !acknowledged);
        let _ = fixture.audit.shutdown().await;
        let _ = fixture.node.shutdown().await;
        drop(fixture);

        let fixture = fixture_on_faulty_disk(survivor, false).await;
        let found = position(&fixture.db);
        let documents = fixture.db.engine.generation().unwrap().state.document_count;
        if found == start {
            assert!(!acknowledged, "an acknowledged group was lost at {failure}");
            assert_eq!(documents, 0);
        } else {
            assert_eq!(found, (start.0 + 3, start.1 + 3), "torn at {failure}");
            assert_eq!(documents, 1);
            let requests: Vec<_> = audit_events(&fixture.db, start.1)
                .into_iter()
                .map(|(action, request, revision)| {
                    assert!(action != "read" || revision == start.0);
                    (action == "read").then_some(request)
                })
                .collect();
            assert_eq!(requests, [Some("one".into()), None, Some("two".into())]);
        }
        outcomes[usize::from(found != start)] += 1;
        // The recovered writer goes on in either case.
        fixture
            .db
            .mutate(fixture.context.clone(), grouped_put("next", "next"))
            .await
            .unwrap();
        fixture.close().await;
        if acknowledged {
            break;
        }
        failure += 1;
        assert!(failure < 1000, "the group never committed");
    }
    assert!(
        outcomes[0] > 6 && outcomes[1] > 0,
        "{outcomes:?} of {failure} cut points"
    );
}
