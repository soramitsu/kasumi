use super::*;
use crate::{TenantEngine, codec_fixture::ScratchScope};

// Reproduce the original pair of full stage scans in the same test binary,
// including when updated() is called by ordered application.
thread_local! { pub(super) static FULL_SCAN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

fn chunks(count: usize, rows: usize, bytes: usize) -> Vec<StagedChunk> {
    (0..count)
        .map(|index| StagedChunk {
            read_set: vec![],
            operations: (0..rows)
                .map(|row| Mutation::Put {
                    collection: "docs".into(),
                    id: format!("row-{index}-{row}"),
                    body: serde_json::json!({"data": "x".repeat(bytes)}),
                    expected: Precondition::Absent,
                })
                .collect(),
        })
        .collect()
}

fn apply(engine: &TenantEngine, scratch: &ScratchScope, operation: Operation) -> WriteReceipt {
    let revision = engine.generation().unwrap().state.revision + 1;
    let command = Command {
        context: RequestContext {
            authorization: RequestAuthorization::service_identity(),
            principal: "owner".into(),
            tenant: "tenant".into(),
            scopes: BTreeSet::from([Action::Admin, Action::Write]),
            request_id: format!("request-{revision}"),
        },
        timestamp_ms: revision,
        operation,
    };
    engine
        .apply_command(&scratch.disk, revision, command)
        .unwrap()
        .unwrap()
}

fn append(transaction: &StagedTransactionRef, index: usize, chunk: &StagedChunk) -> Operation {
    Operation::AppendStaged(AppendStagedChunk {
        transaction: transaction.clone(),
        index,
        chunk: chunk.clone(),
    })
}

fn uploads(
    disk: &ScratchScope,
    active: usize,
    chunks: &[StagedChunk],
    received: usize,
) -> (TenantEngine, StagedTransactionRef) {
    let engine = TenantEngine::new(
        "tenant".into(),
        "incarnation".into(),
        Policy {
            grants: vec![Grant {
                principal: "owner".into(),
                collection: None,
                actions: BTreeSet::from([Action::Admin, Action::Write]),
            }],
            strict_read_audit: false,
        },
        Limits::default(),
    )
    .unwrap();
    apply(
        &engine,
        disk,
        Operation::CreateCollection(CollectionDefinition {
            name: "docs".into(),
            schema: serde_json::json!({"type": "object"}),
            indexes: vec![],
            retention_class: CollectionRetentionClass::Operational,
            write_mode: CollectionWriteMode::Mutable,
            strict_read_audit: false,
        }),
    );
    let mut begin = BeginStagedTransaction {
        scope: StagedTransactionScope {
            tenant: "tenant".into(),
            incarnation: "incarnation".into(),
            principal: "owner".into(),
        },
        transaction_id: String::new(),
        manifest: StagedManifest::from_chunks(chunks).unwrap(),
        ttl_ms: 60_000,
    };
    for id in 0..active {
        begin.transaction_id = format!("stage-{id}");
        apply(&engine, disk, Operation::BeginStaged(begin.clone()));
        let transaction = begin.reference().unwrap();
        for (index, chunk) in chunks.iter().take(received).enumerate() {
            apply(&engine, disk, append(&transaction, index, chunk));
        }
    }
    (engine, begin.reference().unwrap())
}

fn scratch() -> ScratchScope {
    ScratchScope::new(kasumi_store::test_utils::TestDiskMemory::new(64 << 20, 64)).unwrap()
}

#[test]
fn shared_chunks_cancel_only_at_the_same_index_and_headers_are_always_charged() {
    let disk = scratch();
    let chunks = chunks(11, 1, 16);
    let (engine, transaction) = uploads(&disk, 2, &chunks, 9);
    let previous = engine.generation().unwrap();
    let key = crate::state::staging::identity("owner", &transaction.transaction_id).unwrap();
    let old = &previous.state.staged_transactions[&key];
    apply(&engine, &disk, append(&transaction, 10, &chunks[10]));
    let next = engine.generation().unwrap();
    let new = &next.state.staged_transactions[&key];
    assert_eq!(new.uploaded_operations, 10);
    assert_eq!(
        stage(&key, old, Some(new)).unwrap(),
        staged_header(&key, old).unwrap() as usize
    );
    let added = Record::StageChunk(key.clone(), 10, new.chunks[&10].clone());
    assert_eq!(
        stage(&key, new, Some(old)).unwrap(),
        staged_header(&key, new).unwrap() as usize + record(&added).unwrap()
    );
    let rebuilt = SnapshotAccounting::rebuild(&next.state).unwrap();
    assert_eq!(
        next.snapshot_bytes().unwrap(),
        rebuilt.bytes(&next.state).unwrap()
    );

    // Exercise a non-append transition directly. Reusing the same Arc under a
    // narrower index changes the wire length, as does replacing a chunk in place.
    let mut changed = next.state.clone();
    let stage = changed.staged_transactions.get_mut(&key).unwrap();
    let moved = stage.chunks.remove(&10).unwrap();
    stage.chunks.insert(9, moved);
    Arc::make_mut(stage.chunks.get_mut(&1).unwrap())
        .operations
        .clear();
    let updated = rebuilt
        .updated(
            &next.state,
            &changed,
            &BTreeMap::new(),
            &next.state.active_staged_transactions,
        )
        .unwrap();
    assert_eq!(
        updated.staged,
        SnapshotAccounting::rebuild(&changed).unwrap().staged
    );
}

#[test]
fn staged_replay_and_finalization_match_rebuild_with_another_active_upload() {
    let disk = scratch();
    let chunks = chunks(2, 1, 16);
    let (engine, transaction) = uploads(&disk, 2, &chunks, 2);
    let finalize = Operation::FinalizeStaged(transaction.clone());
    for op in [
        append(&transaction, 1, &chunks[1]),
        finalize.clone(),
        finalize,
    ] {
        apply(&engine, &disk, op);
        let generation = engine.generation().unwrap();
        let rebuilt = SnapshotAccounting::rebuild(&generation.state).unwrap();
        assert_eq!(
            generation.snapshot_bytes().unwrap(),
            rebuilt.bytes(&generation.state).unwrap()
        );
    }
    let generation = engine.generation().unwrap();
    assert_eq!(generation.state.staged_transactions.len(), 1);
    assert_eq!(generation.state.staged_terminal_head.count, 1);
}

#[test]
fn replacement_keeps_the_record_cap_and_checked_delta() {
    let disk = scratch();
    let (engine, _) = uploads(&disk, 1, &chunks(2, 1, 16), 2);
    let generation = engine.generation().unwrap();
    let previous = &generation.state;
    let key = previous.active_staged_transactions.first().unwrap();
    let mut next = previous.clone();
    let replace = |state: &mut TenantState, data: String| {
        let stage = state.staged_transactions.get_mut(key).unwrap();
        let chunk = Arc::make_mut(stage.chunks.get_mut(&0).unwrap());
        let Mutation::Put { body, .. } = &mut chunk.operations[0] else {
            unreachable!()
        };
        *body = serde_json::Value::String(data);
    };
    let failure = |staged, next: &TenantState| {
        SnapshotAccounting {
            staged,
            ..Default::default()
        }
        .updated(
            previous,
            next,
            &BTreeMap::new(),
            &previous.active_staged_transactions,
        )
        .err()
        .unwrap()
        .code
    };
    replace(&mut next, "x".repeat(100));
    assert_eq!(failure(0, &next), ErrorCode::Corruption);
    assert_eq!(failure(usize::MAX, &next), ErrorCode::Corruption);
    // JSON escaping expands this replacement past the 32 MiB record cap.
    replace(&mut next, "\0".repeat(6 << 20));
    let rebuilt = SnapshotAccounting::rebuild(previous).unwrap();
    assert_eq!(failure(rebuilt.staged, &next), ErrorCode::QuotaExceeded);
}

/// cargo test --locked --release -p kasumi-engine --lib benchmark_late_stage_appends -- --ignored --nocapture --test-threads=1
#[test]
#[ignore = "paired release benchmark"]
fn benchmark_late_stage_appends() {
    use std::time::{Duration, Instant};

    fn timed<T>(run: impl FnOnce() -> T) -> (Duration, T) {
        let start = Instant::now();
        let result = run();
        (start.elapsed(), result)
    }

    let disk = scratch();
    let chunks = chunks(128, 128, 1024);
    let first = 118; // Warm both paths once, then measure the last nine appends.
    for active in [1, 4] {
        let (baseline, transaction) = uploads(&disk, active, &chunks, first);
        let (optimized, _) = uploads(&disk, active, &chunks, first);
        let mut accounting = [Vec::new(), Vec::new()];
        let mut appends = [Vec::new(), Vec::new()];
        let mut cache =
            SnapshotAccounting::rebuild(&optimized.generation().unwrap().state).unwrap();
        for (index, chunk) in chunks.iter().enumerate().skip(first) {
            let _baseline_before = baseline.generation().unwrap();
            let before = optimized.generation().unwrap();
            // Alternate which variant goes first. Both engines start each pair
            // with identical uploads, and only command application is timed.
            let order = [index % 2, 1 - index % 2];
            let receipts = order.map(|i| {
                FULL_SCAN.set(i == 0);
                let engine = [&baseline, &optimized][i];
                let op = append(&transaction, index, chunk);
                let (elapsed, receipt) = timed(|| apply(engine, &disk, op));
                if index > first {
                    appends[i].push(elapsed);
                }
                receipt
            });
            assert_eq!(receipts[0], receipts[1]);
            let next = optimized.generation().unwrap();
            let previous = &before.state;
            let state = &next.state;
            let rebuilt = SnapshotAccounting::rebuild(state).unwrap();
            let bytes = rebuilt.bytes(state).unwrap();
            assert_eq!(baseline.snapshot_bytes().unwrap(), bytes);
            assert_eq!(next.snapshot_bytes().unwrap(), bytes);
            for i in order {
                FULL_SCAN.set(i == 0);
                let (elapsed, updated) = timed(|| {
                    cache
                        .updated(
                            previous,
                            state,
                            &BTreeMap::new(),
                            &previous.active_staged_transactions,
                        )
                        .unwrap()
                });
                if index > first {
                    accounting[i].push(elapsed);
                }
                assert_eq!(updated.staged, rebuilt.staged);
                assert_eq!(updated.bytes(state).unwrap(), bytes);
                assert_eq!(updated.fits(state).unwrap(), rebuilt.fits(state).unwrap());
            }
            FULL_SCAN.set(false);
            cache = rebuilt;
        }
        assert_eq!(
            staged_digest(&baseline.generation().unwrap().state).unwrap(),
            staged_digest(&optimized.generation().unwrap().state).unwrap()
        );
        let bytes = optimized.snapshot_bytes().unwrap();
        for (name, samples) in [("updated", accounting), ("apply_command", appends)] {
            let [old, new] = samples.map(|mut times| {
                times.sort_unstable();
                times[times.len() / 2].as_secs_f64() * 1e6
            });
            eprintln!(
                "{name} active={active} snapshot_bytes={bytes} median_us full={old:.1} shared={new:.1} speedup={:.2}x",
                old / new
            );
        }
    }
}
