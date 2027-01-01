fn merge_patch_workspace_fixture() -> (TenantState, RequestContext) {
    let context = RequestContext::trusted(
        "patch-workspace",
        "owner",
        [Action::Read, Action::Write, Action::Admin],
    );
    let state = TenantEngine::new(
        context.tenant.clone(),
        "incarnation".into(),
        Policy {
            grants: vec![Grant {
                principal: context.principal.clone(),
                collection: None,
                actions: context.scopes.clone(),
            }],
            strict_read_audit: false,
        },
        Limits::default(),
    )
    .unwrap()
    .generation()
    .unwrap()
    .state
    .clone();
    (state, context)
}

#[test]
fn read_audit_quote_is_its_exact_preflight_command_length() {
    let (_, context) = merge_patch_workspace_fixture();
    let events = (0..3)
        .map(|index| AuditEvent {
            event_id: uuid::Uuid::new_v4().to_string(),
            principal: context.principal.clone(),
            action: "read".into(),
            request_id: context.request_id.clone(),
            timestamp_ms: 1,
            data_revision: Some(7),
            outcome: "authorized_release".into(),
            collection: Some(format!("collection-{index}")),
        })
        .collect::<Vec<_>>();
    let operation = Operation::AuditBatch(events);
    let quoted = preflight_command_len(&context, &operation).unwrap();
    let input = proposal_input::OperationInput::ordinary(operation).into_command(context);
    assert_eq!(proposal_input_len(&input.command).unwrap(), quoted);
    // A strict read's audit no longer quotes the tenant's maximum batch.
    assert!(quoted < Limits::default().max_batch_bytes / 1000);
}

#[test]
fn mutation_quote_is_its_exact_command_within_the_request_envelope() {
    let (state, context) = merge_patch_workspace_fixture();
    let operation = Operation::Mutate(
        MutationBatch::new()
            .upsert("docs", "a", json!({"envelope": "A".repeat(6000)}))
            .upsert("docs", "b", json!({"state": "begun"})),
    );
    let quoted = command_payload_quote(&context, &operation, &state.limits)
        .unwrap()
        .payload_bytes;
    assert_eq!(quoted, preflight_command_len(&context, &operation).unwrap());
    let input =
        proposal_input::OperationInput::ordinary(operation.clone()).into_command(context.clone());
    assert_eq!(proposal_input_len(&input.command).unwrap(), quoted);
    // Neither the envelope maximum nor the tenant's current budget: a lowered
    // budget still admits the replay of an already committed identity.
    let mut lowered = state.limits.clone();
    lowered.max_batch_bytes = 1024;
    assert_eq!(
        command_payload_quote(&context, &operation, &lowered)
            .unwrap()
            .payload_bytes,
        quoted
    );
    assert!(quoted < (8 << 20) / 1000);
    // A command beyond the envelope quotes the envelope; submission then
    // refuses it as too large, as before.
    let oversized = Operation::Mutate(MutationBatch::new().upsert(
        "docs",
        "a",
        json!({"envelope": "A".repeat(9 << 20)}),
    ));
    let quote = command_payload_quote(&context, &oversized, &state.limits).unwrap();
    assert_eq!(quote.payload_bytes, 8 << 20);
    let uncapped = quote.preflight_bytes.unwrap();
    assert_eq!(
        uncapped,
        preflight_command_len(&context, &oversized).unwrap()
    );
    assert!(uncapped > quote.payload_bytes + (64 << 10));
}

#[test]
fn mutation_preflight_matches_wire_for_every_timestamp_width_and_fallback() {
    let (state, mut context) = merge_patch_workspace_fixture();
    context.request_id = "Ω\n\t\\\"".into();
    let operation = Operation::Mutate(
        MutationBatch::with_key("identity")
            .insert("docs", "abc", json!({"payload": ["\\\"", "🦀", 0, null]}))
            .patch("docs", "xyz", json!({"value": true})),
    );
    let quote = command_payload_quote(&context, &operation, &state.limits).unwrap();
    let max_bytes = quote.preflight_bytes.unwrap();
    let mut input = proposal_input::OperationInput::ordinary(operation).into_command(context);
    assert_eq!(proposal_input_len(&input.command).unwrap(), max_bytes);
    // A group falling back to sequential admission may restamp the same
    // command again, in either direction, without changing its original bound.
    for timestamp in [u64::MAX, 0, 9, 10]
        .into_iter()
        .chain((1..=19).map(|n| 10_u64.pow(n)))
    {
        input.command.timestamp_ms = timestamp;
        let encoded = encode_proposal_input(&input.command, max_bytes).unwrap();
        assert_eq!(encoded.len(), encoded.capacity());
        assert_eq!(encoded, serde_json::to_vec(&input.command).unwrap());
    }
    assert!(encode_proposal_input(&input.command, max_bytes - 1).is_err());
    assert!(encode_proposal_input(&input.command, max_bytes + 1).is_err());
}

#[tokio::test]
async fn mutation_publication_reuses_wire_bytes_without_charging_a_replica_for_a_journal() {
    let fixture = CredentialFixture::new().await;
    let command = Command {
        context: fixture.context.clone(),
        operation: Operation::Mutate(credential_batch("quote")),
        timestamp_ms: 10,
    };
    let bytes = serde_json::to_vec(&command).unwrap().len();
    let engine = fixture.db.engine();
    let (local, with_journal) = engine
        .quote_command_publication(&command, bytes, true)
        .unwrap();
    let (replicated, without_journal) = engine
        .quote_command_publication(&command, bytes, false)
        .unwrap();
    assert!(local && !replicated);
    assert_eq!(
        with_journal - without_journal,
        2 * bytes as u64 + (256 << 10)
    );
    fixture.close().await;
}

#[test]
fn merge_patch_proposal_workspace_covers_limits_raised_while_queued() {
    let (mut state, context) = merge_patch_workspace_fixture();
    state.limits.max_document_bytes = 4096;
    state.limits.max_batch_bytes = 4096;
    let patch = Operation::Mutate(MutationBatch::new().patch("docs", "a", json!({})));
    assert_eq!(
        merge_patch_proposal_workspace(&patch, &state, &state, &context).unwrap(),
        3 << 20
    );
    let mut many = MutationBatch::new();
    for index in 0..256 {
        many = many.patch("docs", index.to_string(), json!({}));
    }
    assert_eq!(
        merge_patch_proposal_workspace(&Operation::Mutate(many), &state, &state, &context).unwrap(),
        3 * (8 << 20)
    );
    let put = Operation::Mutate(MutationBatch::new().upsert("docs", "a", json!({})));
    assert_eq!(
        merge_patch_proposal_workspace(&put, &state, &state, &context).unwrap(),
        0
    );
}

#[test]
fn staged_merge_patch_workspace_matches_live_chunks_to_the_header_read() {
    let (state, context) = merge_patch_workspace_fixture();
    for patches in [false, true] {
        let mut current = state.clone();
        let chunk = StagedChunk {
            read_set: vec![],
            operations: (0..100)
                .map(|index| {
                    if patches {
                        Mutation::patch("docs", index.to_string(), json!({}), Precondition::Any)
                    } else {
                        Mutation::put("docs", index.to_string(), json!({}), Precondition::Any)
                    }
                })
                .collect(),
        };
        let manifest = StagedManifest::from_chunks(std::slice::from_ref(&chunk)).unwrap();
        let stage = StagedTransaction {
            scope: StagedTransactionScope {
                tenant: context.tenant.clone(),
                incarnation: current.incarnation.clone(),
                principal: context.principal.clone(),
            },
            transaction_id: "stage".into(),
            manifest_digest: staged_digest(&manifest).unwrap().0,
            manifest,
            chunks: BTreeMap::from([(0, Arc::new(chunk))]),
            stored_chunk_bytes: 0,
            uploaded_payload_bytes: 0,
            uploaded_operations: 100,
            uploaded_read_assertions: 0,
            expires_at_ms: Some(u64::MAX),
            ttl_ms: 60_000,
            outcome: StagedOutcome::Uploading,
        };
        let reference = stage.status().transaction;
        let key = crate::state::staging::identity(&context.principal, "stage").unwrap();
        current.staged_transactions.insert(key.clone(), stage);
        // read_staged_identity strips chunks from its admitted header view.
        let mut header = current.clone();
        header
            .staged_transactions
            .get_mut(&key)
            .unwrap()
            .chunks
            .clear();
        let operation = Operation::FinalizeStaged(reference);
        assert_eq!(
            merge_patch_proposal_workspace(&operation, &header, &current, &context).unwrap(),
            if patches { 3 * (64 << 20) } else { 0 }
        );
        // Missing chunks could be uploaded before ordered finalization, so
        // even a currently empty header must reserve the declared envelope.
        assert_eq!(
            merge_patch_proposal_workspace(&operation, &header, &header, &context).unwrap(),
            3 * (64 << 20)
        );
        header.staged_transactions.get_mut(&key).unwrap().outcome = StagedOutcome::Finished {
            outcome: Ok(WriteReceipt {
                revision: 1,
                versions: BTreeMap::new(),
            }),
        };
        assert_eq!(
            merge_patch_proposal_workspace(&operation, &header, &current, &context).unwrap(),
            0,
            "terminal replay copies no source documents"
        );
    }
}

#[tokio::test]
async fn cancelled_submit_keeps_actual_proposal_until_original_identity_is_resolvable() {
    let fixture = CredentialFixture::new().await;
    let gate = fixture.db.proposal_gate.lock().await;
    let batch = credential_batch("cancelled-owned-proposal");
    let mut request = Box::pin(fixture.db.mutate(fixture.context.clone(), batch.clone()));
    std::future::poll_fn(|cx| {
        assert!(request.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    drop(request);
    let held = fixture.db.admission().snapshot();
    assert!(held.inflight_operations > 0);
    let mut work = Box::pin(fixture.db.work.drain());
    std::future::poll_fn(|cx| {
        assert!(work.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    drop(gate);
    tokio::time::timeout(Duration::from_secs(5), work)
        .await
        .unwrap();
    let original = fixture
        .db
        .operation_receipt(&fixture.context, &batch.idempotency_key)
        .await
        .unwrap()
        .unwrap()
        .outcome
        .unwrap();
    assert_eq!(
        fixture
            .db
            .mutate(fixture.context.clone(), batch)
            .await
            .unwrap(),
        original
    );
    assert_eq!(
        fixture
            .db
            .get(&fixture.context, "docs", "cancelled-owned-proposal")
            .await
            .unwrap()
            .expect("document exists")
            .body,
        json!({"value":7})
    );
    fixture.close().await;
}

#[tokio::test]
async fn shutdown_finishes_an_accepted_compact_body_patch_before_sealing_sources() {
    let fixture = CredentialFixture::new().await;
    let original = MutationBatch::new().insert(
        "docs",
        "shutdown-body",
        json!({"proof": "ab".repeat(32768), "version": 1}),
    );
    fixture
        .db
        .mutate(fixture.context.clone(), original)
        .await
        .unwrap();
    let before = fixture.db.raft_group().metrics().last_applied.unwrap();
    let gate = fixture.db.proposal_gate.lock().await;
    let mut request = Box::pin(fixture.db.mutate(
        fixture.context.clone(),
        MutationBatch::new().patch("docs", "shutdown-body", json!({"version": 2})),
    ));
    fixture
        .db
        .proposals
        .wait_for_admission(request.as_mut())
        .await;
    let mut shutdown = Box::pin(fixture.db.shutdown());
    tokio::time::timeout(
        Duration::from_secs(5),
        std::future::poll_fn(|cx| {
            assert!(shutdown.as_mut().poll(cx).is_pending());
            if fixture.db.proposals.check().is_err() {
                Poll::Ready(())
            } else {
                cx.waker().wake_by_ref();
                Poll::Pending
            }
        }),
    )
    .await
    .unwrap();
    assert!(fixture.db.closing.load(Ordering::Acquire));
    // Closing request admission must not revoke an accepted writer's source.
    let generation = fixture.db.engine().generation().unwrap();
    let document = generation
        .load_document_at(
            "docs",
            "shutdown-body",
            &generation.state.collections["docs"].documents["shutdown-body"],
        )
        .unwrap();
    assert_eq!(document.body["version"], 1);
    drop(document);
    drop(generation);
    drop(gate);
    let (result, drained) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(request, shutdown)
    })
    .await
    .unwrap();
    // The acknowledgement is fenced, but the original accepted command must
    // finish durably before the source/store closes.
    assert_eq!(result.unwrap_err().code, ErrorCode::UnknownOutcome);
    drained.unwrap();
    assert_eq!(
        fixture
            .db
            .raft_group()
            .metrics()
            .last_applied
            .unwrap()
            .index,
        before.index + 1
    );
    fixture.audit.shutdown().await.unwrap();
    fixture.node.shutdown().await.unwrap();
}

#[tokio::test]
async fn cancelled_database_shutdown_joins_actual_proposal_panic_before_local_journal_shutdown() {
    struct PanickingProposalClock;
    impl CommandClock for PanickingProposalClock {
        fn now_ms(&self) -> Result<u64> {
            panic!("actual proposal admission clock panic")
        }
    }
    let fixture = CredentialFixture::new().await;
    *fixture.db.command_clock.lock().unwrap() = Arc::new(PanickingProposalClock);
    let gate = fixture.db.proposal_gate.lock().await;
    let mut request = Box::pin(
        fixture
            .db
            .mutate(fixture.context.clone(), credential_batch("proposal-panic")),
    );
    std::future::poll_fn(|cx| {
        assert!(request.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    drop(request);
    let mut drain = Box::pin(fixture.db.shutdown());
    tokio::time::timeout(
        Duration::from_secs(5),
        std::future::poll_fn(|cx| {
            assert!(drain.as_mut().poll(cx).is_pending());
            if fixture.db.proposals.check().is_err() {
                Poll::Ready(())
            } else {
                cx.waker().wake_by_ref();
                Poll::Pending
            }
        }),
    )
    .await
    .unwrap();
    drop(drain);
    // The cancelled waiter cannot stop the local journal while its admitted
    // proposal still owns the ordering gate and original command workspace.
    assert!(fixture.db.group.check_access().is_ok());
    drop(gate);
    let failed = tokio::time::timeout(Duration::from_secs(5), fixture.db.shutdown())
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(failed.completion(), DrainCompletion::Complete);
    let actual = failed
        .issues()
        .iter()
        .find(|issue| issue.component() == "background worker")
        .unwrap();
    assert!(
        actual
            .error()
            .downcast_ref::<tokio::task::JoinError>()
            .unwrap()
            .is_panic()
    );
    let repeated = fixture.db.shutdown().await.unwrap_err();
    assert!(
        repeated
            .issues()
            .iter()
            .any(|issue| kasumi_types::drain::DrainIssueRef::ptr_eq(actual, issue))
    );
    fixture.audit.shutdown().await.unwrap();
}

#[tokio::test]
async fn actual_raft_leadership_redirect_does_not_poison_proposal_custody() {
    let fixture = CredentialFixture::new_replicated().await;
    let raft = fixture.db.group.raft();
    raft.runtime_config().elect(false);
    let gate = fixture.db.proposal_gate.lock().await;
    let batch = credential_batch("leadership-change-proposal");
    let mut request = Box::pin(fixture.db.mutate(fixture.context.clone(), batch.clone()));
    std::future::poll_fn(|cx| {
        assert!(request.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;

    // Exercise the real OpenRaft write path after its original leader observes
    // a higher committed vote. Disable automatic elections until the response
    // is observed; the retained request is already admitted behind the gate.
    let metrics = raft.metrics().borrow().clone();
    raft.append_entries(openraft::raft::AppendEntriesRequest {
        vote: openraft::Vote::new_committed(metrics.current_term + 1, 2),
        prev_log_id: metrics.last_applied,
        entries: vec![],
        leader_commit: metrics.last_applied,
    })
    .await
    .unwrap();
    raft.wait(Some(Duration::from_secs(5)))
        .current_leader(2, "proposal fixture observed a new leader")
        .await
        .unwrap();
    drop(gate);
    assert_eq!(request.await.unwrap_err().code, ErrorCode::UnknownOutcome);
    fixture.db.proposals.check().unwrap();
    fixture.db.check_serving().unwrap();

    // The one-voter fixture can elect itself again. The original identity has
    // no accepted receipt and may now be retried without recreating Database.
    raft.trigger().elect().await.unwrap();
    raft.wait(Some(Duration::from_secs(5)))
        .current_leader(1, "proposal fixture recovered its leader")
        .await
        .unwrap();
    assert!(
        fixture
            .db
            .operation_receipt(&fixture.context, &batch.idempotency_key)
            .await
            .unwrap()
            .is_none()
    );
    let receipt = fixture
        .db
        .mutate(fixture.context.clone(), batch.clone())
        .await
        .unwrap();
    assert_eq!(
        fixture
            .db
            .mutate(fixture.context.clone(), batch)
            .await
            .unwrap(),
        receipt
    );
    fixture.close().await;
}

#[tokio::test]
async fn retirement_workspace_rejection_is_definite_and_does_not_poison_custody() {
    let fixture = CredentialFixture::new().await;
    let prepared = retirement_input(&fixture, "retirement-workspace-pressure", u64::MAX).await;
    let reference = prepared.request.reference().unwrap();
    let gate = fixture.db.proposal_gate.lock().await;
    let mut request = Box::pin(
        fixture
            .db
            .submit(fixture.context.clone(), Operation::RetireSource(prepared)),
    );
    std::future::poll_fn(|cx| {
        assert!(request.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    // Fill the original governor's finite operation slots after outer command
    // admission. The actual closure workspace reservation must reject in run.
    let mut pressure = Vec::new();
    loop {
        match fixture.db.admission().reserve(0, None) {
            Ok(reservation) => pressure.push(reservation),
            Err(error) => {
                assert_eq!(error.code, ErrorCode::ResourceExhausted);
                break;
            }
        }
    }
    drop(gate);
    assert_eq!(
        request.await.unwrap_err().code,
        ErrorCode::ResourceExhausted
    );
    fixture.db.proposals.check().unwrap();
    fixture.db.check_serving().unwrap();
    drop(pressure);
    assert!(
        fixture
            .db
            .retirement_status(&fixture.context, &reference)
            .await
            .unwrap()
            .is_none()
    );
    assert!(!fixture.db.engine.generation().unwrap().state.retired);
    fixture
        .db
        .mutate(
            fixture.context.clone(),
            credential_batch("after-workspace-rejection"),
        )
        .await
        .unwrap();
    fixture.close().await;
}

mod proposal_paths {
    include!("proposal_path_tests.rs");
}
