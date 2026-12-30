//! Storage-adapter metadata fixtures; actual source backup/retirement production
//! is separately exercised by the engine snapshot transfer test.
use super::*;
use crate::control::tests::{
    fixture, fixture_on_disk, fixture_persistent, group, id, ordinary, retirement_entry,
};
use crate::control::{self, AppliedCursor, AppliedEntryContext, ControlLog, RetainedSeed, SEEDS};
use crate::test_utils::FixtureResult;
use crate::{RetiredSnapshotState, StateMachineBackend};
use openraft::storage::RaftLogStorageExt;

async fn accepted_snapshot(
    fixture_scratch: Arc<kasumi_store::ScratchDisk>,
    persistent: Arc<kasumi_store::NodeDisk>,
) -> FixtureResult<SnapshotEnvelope> {
    let (domains, _, _, mut log) = fixture_on_disk(
        FaultBackend::new(),
        true,
        fixture_scratch.clone(),
        persistent,
    )
    .await?;
    let entry = retirement_entry()?;
    let command = match &entry.payload {
        EntryPayload::Normal(value) => value,
        _ => unreachable!(),
    };
    let seed = command.seed()?.unwrap();
    let receipt = kasumi_types::RetirementReceipt {
        tenant: seed.source().tenant.clone(),
        source_incarnation: seed.source().incarnation.clone(),
        target_incarnation: seed.request().target_incarnation.clone(),
        retirement_id: seed.request().retirement_id.clone(),
        principal: "owner".into(),
        admitted_at_ms: 123,
        request_digest: seed.request().reference()?.request_digest,
        checkpoint: seed.request().checkpoint.clone(),
        revision: 1,
        policy_epoch: 2,
        closure_digest: "4".repeat(64),
    };
    let context = AppliedEntryContext {
        log_id: id(1),
        previous: Some(id(0)),
        membership: StoredMembership::default(),
        command_sha256: seed.command_sha256().into(),
        retirement_seed: Some(seed.clone()),
    };
    log.blocking_append([ordinary(0), entry]).await?;
    log.save_committed(Some(id(1))).await?;
    control::persist_applied(&domains, &context, Some(receipt.clone()))?;
    let state = RetiredSnapshotState {
        revision_base: 0,
        revision: 1,
        policy_epoch: 2,
        administrators: std::collections::BTreeSet::from(["owner".into()]),
        request: seed.request().clone(),
        receipt,
    };
    let mut result = envelope(serde_json::to_vec(&state)?, fixture_scratch.clone());
    result.meta.last_log_id = Some(id(1));
    result.retirement =
        crate::snapshot_custody::capture(domains.custody(), &result.meta, Some(state))?;
    Ok(result)
}
#[derive(Default)]
struct ClosedBackend(Mutex<Option<RetiredSnapshotState>>);
impl StateMachineBackend for ClosedBackend {
    fn close_application(&self) {
        *self.0.lock().unwrap() = None;
    }
    fn apply_with_publisher(
        &self,
        _: &crate::AppliedEntryContext,
        input: crate::AppliedInput<'_>,
        publisher: &mut dyn crate::ApplyPublisher,
    ) -> std::result::Result<(), kasumi_store::ScratchOperationFailure> {
        ensure!(
            matches!(input, crate::AppliedInput::Metadata),
            "metadata test cannot apply payload"
        );
        publisher
            .commit(crate::AppliedResponse::application(Vec::new()), &[])
            .map_err(anyhow::Error::from)?;
        Ok(())
    }
    fn capture_snapshot(
        &self,
    ) -> std::result::Result<crate::CapturedSnapshot, kasumi_store::ScratchOperationFailure> {
        let retirement = self.0.lock().unwrap().clone();
        Ok(crate::CapturedSnapshot::new(
            retirement.clone(),
            move |writer| {
                serde_json::to_writer(writer, &retirement)?;
                Ok(())
            },
        ))
    }
    fn validate_snapshot(
        &self,
        bytes: &mut dyn std::io::Read,
    ) -> std::result::Result<Option<RetiredSnapshotState>, kasumi_store::ScratchOperationFailure>
    {
        let mut captured = Vec::new();
        bytes.read_to_end(&mut captured)?;
        if captured == b"not-retired" {
            return Ok(None);
        }
        Ok(Some(serde_json::from_slice(&captured)?))
    }
    fn prepare_restore<'a>(
        &'a self,
        _context: &crate::SnapshotRestoreContext,
        bytes: &mut dyn std::io::Read,
    ) -> std::result::Result<
        Box<dyn crate::PreparedStateMachineRestore + 'a>,
        kasumi_store::ScratchOperationFailure,
    > {
        let retirement = self.validate_snapshot(bytes)?;
        Ok(Box::new(PreparedFixtureRestore {
            retirement: retirement.clone(),
            commit: Box::new(move || {
                *self.0.lock().unwrap() = retirement;
                Ok(())
            }),
        }))
    }
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn same_position_reencoding_preserves_custody_and_reuses_verified_current_image()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &fixture_scratch)?;
    let original = accepted_snapshot(fixture_scratch.clone(), persistent.clone()).await?;
    let (domains, _, _, _) = fixture_on_disk(
        FaultBackend::new(),
        true,
        fixture_scratch.clone(),
        persistent.clone(),
    )
    .await?;
    let backend = Arc::new(ClosedBackend::default());
    let mut machine = StateMachine::open(
        domains.clone(),
        backend,
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    machine
        .install_snapshot(
            &original.meta,
            as_snapshot(&original, 1 << 20, &crate::SnapshotBufferOwner::fixture())?.snapshot,
        )
        .await?;
    let state: RetiredSnapshotState = serde_json::from_reader(original.backend.reader())?;
    let mut reencoded = original.clone();
    reencoded.meta.snapshot_id = uuid::Uuid::new_v4().to_string();
    reencoded.backend = kasumi_store::SnapshotImage::from_bytes(
        &fixture_scratch.clone(),
        &serde_json::to_vec_pretty(&state)?,
    )?;
    assert_ne!(original.backend.sha256(), reencoded.backend.sha256());
    machine
        .install_snapshot(
            &reencoded.meta,
            as_snapshot(&reencoded, 1 << 20, &crate::SnapshotBufferOwner::fixture())?.snapshot,
        )
        .await?;
    let persisted = load_snapshot(domains.application(), 1 << 20)?.unwrap();
    assert_eq!(persisted.backend.sha256(), reencoded.backend.sha256());
    validate_snapshot_coverage(&domains, &persisted, 1 << 20)?;
    // The backend captures compact JSON, while the current image uses pretty
    // JSON. Their exact image hashes differ but their closed state is identical.
    let mut builder = machine.get_snapshot_builder().await;
    let recaptured = builder.build_snapshot().await?;
    assert_eq!(recaptured.meta, reencoded.meta);
    let recaptured = {
        let image = recaptured.snapshot.into_image()?;
        SnapshotEnvelope::decode(image.disk(), &mut image.reader(), 64 << 20)?
    };
    assert_eq!(recaptured.backend.sha256(), reencoded.backend.sha256());
    assert!(
        ControlLog::open(domains.custody().clone(), 1, group())?
            .retirement_seed(1)?
            .is_some()
    );
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn same_position_cannot_substitute_matching_backend_and_custody_policy() -> FixtureResult<()>
{
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &fixture_scratch)?;
    let original = accepted_snapshot(fixture_scratch.clone(), persistent.clone()).await?;
    for change_epoch in [false, true] {
        let (domains, _, _, _) = fixture_on_disk(
            FaultBackend::new(),
            true,
            fixture_scratch.clone(),
            persistent.clone(),
        )
        .await?;
        let backend = Arc::new(ClosedBackend::default());
        let mut machine = StateMachine::open(
            domains.clone(),
            backend.clone(),
            crate::SnapshotBufferOwner::fixture(),
        )
        .await?;
        machine
            .install_snapshot(
                &original.meta,
                as_snapshot(&original, 1 << 20, &crate::SnapshotBufferOwner::fixture())?.snapshot,
            )
            .await?;
        let mut changed = original.clone();
        changed.meta.snapshot_id = uuid::Uuid::new_v4().to_string();
        let mut state: RetiredSnapshotState = serde_json::from_reader(original.backend.reader())?;
        if change_epoch {
            state.policy_epoch += 1;
        } else {
            state.administrators.insert("substituted".into());
        }
        changed.backend = kasumi_store::SnapshotImage::from_bytes(
            &fixture_scratch.clone(),
            &serde_json::to_vec(&state)?,
        )?;
        let mut capsule = serde_json::to_value(changed.retirement.take().unwrap())?;
        capsule["state"] = serde_json::to_value(&state)?;
        changed.retirement = Some(serde_json::from_value(capsule)?);
        // Neither a newly captured image nor incoming matching metadata can
        // replace the custody identity already published at this exact position.
        *backend.0.lock().unwrap() = Some(state);
        assert!(
            machine
                .get_snapshot_builder()
                .await
                .build_snapshot()
                .await
                .is_err()
        );
        // Reopen a healthy adapter so installation is rejected by its own
        // identity check, not the earlier builder's failure fence.
        drop(machine);
        let mut machine = StateMachine::open(
            domains.clone(),
            Arc::new(ClosedBackend::default()),
            crate::SnapshotBufferOwner::fixture(),
        )
        .await?;
        assert!(
            machine
                .install_snapshot(
                    &changed.meta,
                    crate::snapshot_codec::unvalidated_snapshot(&changed, &original, 1 << 20)?
                        .snapshot
                )
                .await
                .is_err()
        );
        let persisted = load_snapshot(domains.application(), 1 << 20)?.unwrap();
        assert_eq!(persisted.meta, original.meta);
        validate_snapshot_coverage(&domains, &persisted, 1 << 20)?;
    }
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn retired_snapshot_installs_without_original_log_and_recovers_with_only_custody_key()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &fixture_scratch)?;
    let snapshot = accepted_snapshot(fixture_scratch.clone(), persistent.clone()).await?;
    let disk = FaultBackend::new();
    let (domains, app_provider, custody_provider, mut log) = fixture_on_disk(
        disk.clone(),
        true,
        fixture_scratch.clone(),
        persistent.clone(),
    )
    .await?;
    let backend = Arc::new(ClosedBackend::default());
    let mut machine = StateMachine::open(
        domains.clone(),
        backend.clone(),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    machine
        .install_snapshot(
            &snapshot.meta,
            as_snapshot(&snapshot, 1 << 20, &crate::SnapshotBufferOwner::fixture())?.snapshot,
        )
        .await?;
    assert_eq!(
        backend.0.lock().unwrap().as_ref().unwrap().administrators,
        std::collections::BTreeSet::from(["owner".into()])
    );
    assert!(
        log.get_log_state().await?.last_log_id.is_none(),
        "snapshot cannot fabricate physical log entries"
    );
    assert!(
        log.read_committed().await?.is_none(),
        "snapshot cannot rewrite raw log commit cursor"
    );
    assert!(domains.application().scan(LOG)?.is_empty());
    let view = ControlLog::open(domains.custody().clone(), 1, group())?;
    assert_eq!(view.committed()?, Some(id(1)));
    assert!(view.retirement_seed(1)?.is_some());
    assert!(matches!(
        control::load::<AppliedCursor>(domains.custody().store(), META, b"applied")?,
        Some(AppliedCursor::Snapshot { .. })
    ));
    // Crash before Raft purges the log prefix. Only metadata is reopened.
    let crash = disk.crash();
    app_provider.revoke();
    assert!(domains.application().refresh_lease().await.is_err());
    let probes = app_provider.probe_count();
    drop(view);
    drop(log);
    drop(machine);
    drop(domains);
    let custody = kasumi_store::CustodyStore::open(
        NodeStore::open_with_backend(
            crash,
            kasumi_store::test_utils::storage_admission(),
            fixture_scratch.clone(),
        )
        .expect("explicit synthetic snapshot fixture must open its admitted native node"),
        "tenant".into(),
        custody_provider,
    )
    .await?;
    let view = ControlLog::open(custody.clone(), 1, group())?;
    assert!(view.retirement_seed(1)?.is_some());
    assert_eq!(app_provider.probe_count(), probes);
    custody.store().shutdown().await.unwrap();
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn snapshot_rejects_missing_substituted_stale_and_payload_custody_before_publication()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &fixture_scratch)?;
    let original = accepted_snapshot(fixture_scratch.clone(), persistent.clone()).await?;
    for case in 0..8 {
        let (domains, _, _, _) = fixture_on_disk(
            FaultBackend::new(),
            true,
            fixture_scratch.clone(),
            persistent.clone(),
        )
        .await?;
        let mut machine = StateMachine::open(
            domains.clone(),
            Arc::new(ClosedBackend::default()),
            crate::SnapshotBufferOwner::fixture(),
        )
        .await?;
        let mut changed = original.clone();
        match case {
            0 => changed.retirement = None,
            1 => {
                changed.backend = kasumi_store::SnapshotImage::from_bytes(
                    &fixture_scratch.clone(),
                    b"not-retired",
                )?
            }
            2 | 3 => {
                let mut state: RetiredSnapshotState =
                    serde_json::from_reader(changed.backend.reader())?;
                if case == 2 {
                    state.policy_epoch += 1;
                } else {
                    state.administrators.insert("substituted".into());
                }
                changed.backend = kasumi_store::SnapshotImage::from_bytes(
                    &fixture_scratch.clone(),
                    &serde_json::to_vec(&state)?,
                )?;
            }
            4 => {
                let mut portable = serde_json::to_value(changed.retirement.take().unwrap())?;
                portable["bootstrap_sha256"] = serde_json::Value::String("f".repeat(64));
                changed.retirement = Some(serde_json::from_value(portable)?);
            }
            5 => {
                let mut portable = serde_json::to_value(changed.retirement.take().unwrap())?;
                portable["header"]["entry_sha256"] = serde_json::Value::String("f".repeat(64));
                changed.retirement = Some(serde_json::from_value(portable)?);
            }
            6 => {
                let mut portable = serde_json::to_value(changed.retirement.take().unwrap())?;
                portable["seed"] = serde_json::to_value(b"municipal-payload-command".to_vec())?;
                changed.retirement = Some(serde_json::from_value(portable)?);
            }
            7 => changed.meta.last_log_id = Some(id(0)),
            _ => unreachable!(),
        }
        assert!(
            machine
                .install_snapshot(
                    &changed.meta,
                    crate::snapshot_codec::unvalidated_snapshot(&changed, &original, 1 << 20)?
                        .snapshot
                )
                .await
                .is_err(),
            "accepted substituted case {case}"
        );
        assert!(load_manifest(domains.application(), b"current", 1 << 20)?.is_none());
        assert!(control::retired_boundary(domains.custody())?.is_none());
    }
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn accepted_snapshot_supersedes_uncommitted_candidate_and_survives_late_truncation()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &fixture_scratch)?;
    let accepted = accepted_snapshot(fixture_scratch.clone(), persistent.clone()).await?;
    let (domains, _, _, mut log) = fixture_on_disk(
        FaultBackend::new(),
        true,
        fixture_scratch.clone(),
        persistent.clone(),
    )
    .await?;
    // UUID-backed checkpoint differs, so this is a conflicting candidate.
    log.blocking_append([ordinary(0), retirement_entry()?])
        .await?;
    let mut machine = StateMachine::open(
        domains.clone(),
        Arc::new(ClosedBackend::default()),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    machine
        .install_snapshot(
            &accepted.meta,
            as_snapshot(&accepted, 1 << 20, &crate::SnapshotBufferOwner::fixture())?.snapshot,
        )
        .await?;
    let view = ControlLog::open(domains.custody().clone(), 1, group())?;
    let expected: RetiredSnapshotState = serde_json::from_reader(accepted.backend.reader())?;
    assert_eq!(
        view.retirement_seed(1)?.unwrap().seed().request(),
        &expected.request
    );
    // Physical suffix cleanup may follow committed snapshot installation. It
    // cannot delete the separately accepted seed or mint a new candidate.
    log.truncate(id(0)).await?;
    assert_eq!(
        view.retirement_seed(1)?.unwrap().seed().request(),
        &expected.request
    );
    assert!(log.blocking_append([ordinary(1)]).await.is_err());
    assert_eq!(
        view.retirement_seed(1)?.unwrap().seed().request(),
        &expected.request
    );
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn nonretired_snapshot_discards_stale_candidate_coverage_without_retirement_projection()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let (domains, _, _, mut log) =
        fixture(FaultBackend::new(), true, fixture_scratch.clone()).await?;
    log.blocking_append([ordinary(0), retirement_entry()?])
        .await?;
    let mut value = envelope(b"not-retired".to_vec(), fixture_scratch.clone());
    value.meta.last_log_id = Some(id(3));
    let mut machine = StateMachine::open(
        domains.clone(),
        Arc::new(ClosedBackend::default()),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    machine
        .install_snapshot(
            &value.meta,
            as_snapshot(&value, 1 << 20, &crate::SnapshotBufferOwner::fixture())?.snapshot,
        )
        .await?;
    let view = ControlLog::open(domains.custody().clone(), 1, group())?;
    assert!(view.retirement_seed(1)?.is_none());
    assert!(control::retired_boundary(domains.custody())?.is_none());
    // Physical log repair beneath the snapshot remains legal. Neither a normal
    // overwrite nor a newly appended candidate can create accepted custody.
    log.blocking_append([ordinary(1)]).await?;
    log.blocking_append([retirement_entry()?]).await?;
    log.save_committed(Some(id(1))).await?;
    assert!(view.retirement_seed(1)?.is_none());
    assert!(control::retired_boundary(domains.custody())?.is_none());
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn retired_snapshot_power_loss_never_tears_image_seed_boundary_or_applied_cursor()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &fixture_scratch)?;
    let value = accepted_snapshot(fixture_scratch.clone(), persistent.clone()).await?;
    let bytes = value.encode(64 << 20)?.read_bounded(64 << 20)?;
    let seed = FaultBackend::new();
    let (initial, _, _, _) = fixture_on_disk(
        seed.clone(),
        true,
        fixture_scratch.clone(),
        persistent.clone(),
    )
    .await?;
    let baseline = seed.crash();
    drop(initial);
    let measured_disk = baseline.crash();
    let (domains, _, _, _) = fixture_on_disk(
        measured_disk.clone(),
        false,
        fixture_scratch.clone(),
        persistent.clone(),
    )
    .await?;
    let start = measured_disk.operations();
    persist_snapshot(&domains, &bytes, 1 << 20, &value)?;
    let operations = measured_disk.operations() - start;
    assert!(operations > 10);
    for failure in 0..=operations {
        let disk = baseline.crash();
        let (domains, _, _, _) = fixture_on_disk(
            disk.clone(),
            false,
            fixture_scratch.clone(),
            persistent.clone(),
        )
        .await?;
        disk.fail_after(failure);
        let result = persist_snapshot(&domains, &bytes, 1 << 20, &value);
        let crash = disk.crash();
        disk.disarm();
        drop(domains);
        let (reopened, _, _, _) =
            fixture_on_disk(crash, false, fixture_scratch.clone(), persistent.clone()).await?;
        cleanup_snapshots(reopened.application(), 1 << 20, &BackgroundCommits::Direct)?;
        let image = load_snapshot(reopened.application(), 1 << 20)?;
        let boundary = control::retired_boundary(reopened.custody())?;
        let applied: Option<AppliedCursor> =
            control::load(reopened.custody().store(), META, b"applied")?;
        let retained: Option<RetainedSeed> =
            control::load(reopened.custody().store(), SEEDS, &1u64.to_be_bytes())?;
        assert_eq!(
            image.is_some(),
            boundary.is_some(),
            "boundary torn at {failure}"
        );
        assert_eq!(
            image.is_some(),
            applied.is_some(),
            "cursor torn at {failure}"
        );
        assert_eq!(
            image.is_some(),
            retained.is_some(),
            "seed torn at {failure}"
        );
        if let Some(image) = image {
            validate_snapshot_coverage(&reopened, &image, 1 << 20)?;
            let view = ControlLog::open(reopened.custody().clone(), 1, group())?;
            assert!(view.retirement_seed(1)?.is_some());
        } else {
            assert!(result.is_err());
        }
    }
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn equal_index_different_term_log_and_snapshot_coverage_is_rejected() -> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &fixture_scratch)?;
    let value = accepted_snapshot(fixture_scratch.clone(), persistent.clone()).await?;
    let (domains, _, _, _) = fixture_on_disk(
        FaultBackend::new(),
        true,
        fixture_scratch.clone(),
        persistent.clone(),
    )
    .await?;
    persist_snapshot(
        &domains,
        &value.encode(64 << 20)?.read_bounded(64 << 20)?,
        1 << 20,
        &value,
    )?;
    let wrong = LogId::new(openraft::CommittedLeaderId::new(4, 1), 1);
    domains.custody().store().write_batch(&[WriteOp::put(
        META,
        b"committed",
        serde_json::to_vec(&Some(wrong))?,
    )])?;
    let view = ControlLog::open(domains.custody().clone(), 1, group())?;
    assert!(view.committed().is_err());
    assert!(view.retirement_seed(1).is_err());
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn old_snapshot_capture_cannot_regress_newer_accepted_cursor() -> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &fixture_scratch)?;
    let (domains, _, _, mut log) = fixture_on_disk(
        FaultBackend::new(),
        true,
        fixture_scratch.clone(),
        persistent.clone(),
    )
    .await?;
    let mut machine = StateMachine::open(
        domains.clone(),
        Arc::new(BytesBackend::default()),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    let one = ordinary(1);
    log.blocking_append([one.clone()]).await?;
    log.save_committed(Some(id(1))).await?;
    machine.apply([one]).await?;
    let mut captured = machine.get_snapshot_builder().await;
    let two = ordinary(2);
    log.blocking_append([two.clone()]).await?;
    log.save_committed(Some(id(2))).await?;
    machine.apply([two]).await?;
    let before: AppliedCursor =
        control::load(domains.custody().store(), META, b"applied")?.unwrap();
    let snapshot = captured.build_snapshot().await?;
    assert_eq!(snapshot.meta.last_log_id, Some(id(1)));
    assert_eq!(
        control::load::<AppliedCursor>(domains.custody().store(), META, b"applied")?.unwrap(),
        before
    );
    assert_eq!(before.log_id(), Some(id(2)));
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn published_retirement_projection_substitution_fails_closed_after_reopen()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &fixture_scratch)?;
    let value = accepted_snapshot(fixture_scratch.clone(), persistent.clone()).await?;
    let disk = FaultBackend::new();
    let (domains, _, _, _) = fixture_on_disk(
        disk.clone(),
        true,
        fixture_scratch.clone(),
        persistent.clone(),
    )
    .await?;
    let mut machine = StateMachine::open(
        domains.clone(),
        Arc::new(ClosedBackend::default()),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    let mut older_capture = machine.get_snapshot_builder().await;
    persist_snapshot(
        &domains,
        &value.encode(64 << 20)?.read_bounded(64 << 20)?,
        1 << 20,
        &value,
    )?;
    let mut projection: serde_json::Value = serde_json::from_slice(
        &domains
            .custody()
            .store()
            .get(META, b"snapshot_retirement")?
            .unwrap(),
    )?;
    projection["snapshot_sha256"] = serde_json::Value::String("0".repeat(64));
    domains.custody().store().write_batch(&[WriteOp::put(
        META,
        b"snapshot_retirement",
        serde_json::to_vec(&projection)?,
    )])?;
    assert!(
        older_capture.build_snapshot().await.is_err(),
        "cached newer snapshot cannot bypass custody validation"
    );
    let (reopened, _, _, _) = fixture_on_disk(
        disk.crash(),
        false,
        fixture_scratch.clone(),
        persistent.clone(),
    )
    .await?;
    assert!(
        StateMachine::open(
            reopened.clone(),
            Arc::new(ClosedBackend::default()),
            crate::SnapshotBufferOwner::fixture()
        )
        .await
        .is_err()
    );
    assert!(
        ControlLog::open(reopened.custody().clone(), 1, group())?
            .retirement_seed(1)
            .is_err()
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn retirement_projection_writer_and_reader_share_the_two_megabyte_boundary()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_directory.path(), &scratch)?;
    let (source, _, _, mut log) = fixture_on_disk(
        FaultBackend::new(),
        true,
        scratch.clone(),
        persistent.clone(),
    )
    .await?;
    let first = Entry {
        initialization: None,
        log_id: id(0),
        payload: EntryPayload::Membership(openraft::Membership::new(
            vec![std::collections::BTreeSet::from([1])],
            std::collections::BTreeMap::from([(1, BasicNode::new("local"))]),
        )),
    };
    log.blocking_append([first.clone(), retirement_entry()?])
        .await?;
    log.save_committed(Some(id(1))).await?;
    crate::custody_machine::tests::apply_membership(&source, &first, None)?;
    assert!(ControlLog::open(source.custody().clone(), 1, group())?.recover_retired()?);
    let mut snapshot = crate::custody_machine::capture(source.custody())?;
    snapshot.kind = SnapshotKind::Application;
    snapshot.backend = kasumi_store::SnapshotImage::from_bytes(
        &scratch,
        &serde_json::to_vec(
            &snapshot
                .retirement
                .as_ref()
                .context("retirement absent")?
                .state,
        )?,
    )?;
    let disk = FaultBackend::new();
    let (domains, _, _, _) =
        fixture_on_disk(disk.clone(), true, scratch, persistent.clone()).await?;
    let encoded = snapshot.encode(64 << 20)?;
    persist_snapshot(
        &domains,
        &encoded.read_bounded(64 << 20)?,
        64 << 20,
        &snapshot,
    )?;
    validate_snapshot_coverage(&domains, &snapshot, 64 << 20)?;
    let manifest = domains
        .application()
        .get(SNAPSHOT, b"current")?
        .context("current manifest absent")?;
    let projection = domains
        .custody()
        .store()
        .get(META, b"snapshot_retirement")?
        .context("projection absent")?;

    // The projection and transport header each have a 2 MiB bound, but their
    // fields differ. Exercise the projection's private writer/reader directly
    // instead of requiring a maximum projection to fit a transport header.
    let oversized = crate::snapshot_custody::projection_tests::verify_boundary(
        domains.custody().store(),
        &snapshot,
    )?;
    validate_snapshot_coverage(&domains, &snapshot, 64 << 20)?;
    let mut snapshot_rows_before = Vec::new();
    domains
        .application()
        .read_view()?
        .visit(SNAPSHOT, SNAPSHOT_CHUNK_BYTES, |key, bytes| {
            snapshot_rows_before.push((key.to_vec(), bytes.to_vec()));
            Ok(())
        })?;
    assert!(domains.application().get(SNAPSHOT, b"pending")?.is_none());
    let operations_before = disk.operations();
    // Directly isolate stage_snapshot's metadata preflight using the already
    // valid baseline image. The synthetic oversized metadata is not encoded or
    // presented as a valid incoming transport; refusal must precede any image
    // cleanup, pending manifest, or chunk effect, regardless of its image bytes.
    let error = stage_snapshot(
        &domains,
        &encoded,
        64 << 20,
        &oversized,
        &BackgroundCommits::Direct,
    )
    .err()
    .context("oversized projection reached staging")?;
    assert!(
        error
            .to_string()
            .contains("snapshot retirement projection exceeds byte limit")
    );
    assert_eq!(
        disk.operations(),
        operations_before,
        "preflight entered backend I/O"
    );
    assert_eq!(
        domains.application().get(SNAPSHOT, b"current")?,
        Some(manifest)
    );
    assert!(domains.application().get(SNAPSHOT, b"pending")?.is_none());
    let mut snapshot_rows_after = Vec::new();
    domains
        .application()
        .read_view()?
        .visit(SNAPSHOT, SNAPSHOT_CHUNK_BYTES, |key, bytes| {
            snapshot_rows_after.push((key.to_vec(), bytes.to_vec()));
            Ok(())
        })?;
    assert_eq!(snapshot_rows_after, snapshot_rows_before);
    assert_eq!(
        domains
            .custody()
            .store()
            .get(META, b"snapshot_retirement")?,
        Some(projection)
    );
    validate_snapshot_coverage(&domains, &snapshot, 64 << 20)?;
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "Keep native scratch failure custody in the regression."
)]
async fn original_snapshot_recovers_with_one_envelope_of_scratch_and_authenticates_every_chunk()
-> FixtureResult<()> {
    let memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let writer_dir = kasumi_store::test_utils::private_tempdir()?;
    let writer = kasumi_store::ScratchDisk::fixture(writer_dir.path(), memory.clone());
    let scratch_dir = kasumi_store::test_utils::private_tempdir()?;
    let config = kasumi_store::ScratchDiskConfig {
        directory: scratch_dir.path().to_path_buf(),
        max_bytes: 8 << 20,
        min_free_bytes: 0,
        file_allocation_policy: kasumi_store::FileAllocationPolicy::new(0)?,
        native_cache_bytes: 0,
    };
    let scratch = kasumi_store::ScratchDisk::open_fixture(&config, memory)?;
    let (domains, _, _, _) = fixture(FaultBackend::new(), true, scratch.clone()).await?;
    let body: Vec<u8> = (0..(5 << 20)).map(|n| (n % 251) as u8).collect();
    let original = envelope(body.clone(), writer);
    let encoded = original.encode(16 << 20)?.read_bounded(16 << 20)?;
    persist_snapshot(&domains, &encoded, 16 << 20, &original)?;
    assert_eq!(scratch.snapshot().live_files, 0);

    // The generic stored-envelope path needs the already verified whole image
    // and its decoded backend at once; the original sizing pass needs only one.
    assert!(load_snapshot(domains.application(), 16 << 20).is_err());
    assert_eq!(scratch.snapshot().live_files, 0);
    {
        let recovered = recovery_snapshot_backend(&domains)?;
        assert_eq!(recovered.sha256(), original.backend.sha256());
        assert_eq!(recovered.read_bounded(16 << 20)?, body);
        assert_eq!(scratch.snapshot().live_files, 1);
        assert!(scratch.snapshot().charged_bytes <= config.max_bytes);
    }
    assert_eq!(scratch.snapshot().live_files, 0);

    let restored = Arc::new(BytesBackend::default());
    StateMachine::open(
        domains.clone(),
        restored.clone(),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    assert_eq!(*restored.0.lock().unwrap(), body);
    assert_eq!(scratch.snapshot().live_files, 0);

    let store = domains.application();
    let manifest = load_manifest(store, b"current", 16 << 20)?.context("manifest missing")?;
    assert_eq!(manifest.chunks, 2);
    let key = chunk_key(&manifest, 1);
    let last = store.get(SNAPSHOT, &key)?.context("last chunk missing")?;
    let mut damaged = last.to_vec();
    damaged[0] ^= 1;
    store.write_batch(&[put(SNAPSHOT, &key, damaged)])?;
    assert!(recovery_snapshot_backend(&domains).is_err());
    assert_eq!(scratch.snapshot().live_files, 0);
    store.write_batch(&[delete(SNAPSHOT, key.clone())])?;
    assert!(recovery_snapshot_backend(&domains).is_err());
    assert_eq!(scratch.snapshot().live_files, 0);

    // A matching outer digest must still reach and reject the tampered
    // terminal frame after the backend has been fully written to scratch.
    let mut damaged_tail = last.to_vec();
    *damaged_tail.last_mut().context("empty last chunk")? ^= 1;
    let mut damaged_encoded = encoded.clone();
    *damaged_encoded.last_mut().context("empty envelope")? ^= 1;
    let mut rewritten = manifest.clone();
    rewritten.sha256 = sha256(&damaged_encoded);
    store.write_batch(&[
        put(SNAPSHOT, &key, damaged_tail),
        put(SNAPSHOT, b"current", serde_json::to_vec(&rewritten)?),
    ])?;
    let inner_error = recovery_snapshot_backend(&domains)
        .err()
        .context("damaged terminal digest accepted")?;
    assert!(
        inner_error
            .to_string()
            .contains("snapshot terminal authentication differs")
    );
    assert_eq!(scratch.snapshot().live_files, 0);

    store.write_batch(&[
        put(SNAPSHOT, &key, last.to_vec()),
        put(SNAPSHOT, b"current", serde_json::to_vec(&manifest)?),
    ])?;
    drop(recovery_snapshot_backend(&domains)?);
    let custody = domains.custody().store();
    let mut coverage = load_snapshot_coverage(custody)?.context("control coverage missing")?;
    coverage.backend_sha256 = "0".repeat(64);
    custody.write_batch(&[put(
        META,
        b"snapshot_coverage",
        encode_snapshot_coverage(&coverage)?,
    )])?;
    assert!(recovery_snapshot_backend(&domains).is_err());
    assert_eq!(scratch.snapshot().live_files, 0);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "Preserve typed native failure custody."
)]
async fn receiving_custody_settles_even_the_empty_application_pin() -> FixtureResult<()> {
    let dir = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::fixture(
        dir.path(),
        kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096),
    );
    let persistent_dir = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_dir.path(), &scratch)?;
    let mut closed = accepted_snapshot(scratch.clone(), persistent.clone()).await?;
    closed.kind = SnapshotKind::Custody;
    closed.backend = SnapshotImage::from_bytes(&scratch, &[])?;
    let wire = closed.encode(1 << 20)?.read_bounded(1 << 20)?;
    let (domains, _, _, _) =
        fixture_on_disk(FaultBackend::new(), true, scratch, persistent).await?;
    let mut receiving =
        receive::Receiver::new(StorageHandle::new(domains.clone(), None), 0, 1 << 20)?;
    receiving.write_at(0, &wire)?;
    let cleanup = receiving.cleanup_token();
    let (decoded, sealed) = receiving.finish(&domains)?;
    assert!(decoded.backend.is_empty());
    // A cloned native pin cannot be explicitly closed while another
    // reader exists. The detached empty custody backend can.
    decoded.backend.clone().close()?;
    assert!(domains.application().scan(SNAPSHOT)?.is_empty());
    assert!(sealed.stage(&domains, &decoded).is_err());
    domains.application().seal();
    cleanup.abandon()?;
    assert_eq!(decoded.encode(1 << 20)?.read_bounded(1 << 20)?, wire);
    decoded.backend.close()?;
    domains.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "Preserve typed native failure custody."
)]
async fn custody_transition_fences_pending_transfers_and_reclaims_all_private_chunks()
-> FixtureResult<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let dir = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::fixture(
        dir.path(),
        kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096),
    );
    let persistent_dir = kasumi_store::test_utils::private_tempdir()?;
    let persistent = fixture_persistent(persistent_dir.path(), &scratch)?;
    let mut closed = accepted_snapshot(scratch.clone(), persistent.clone()).await?;
    closed.kind = SnapshotKind::Custody;
    closed.backend = SnapshotImage::from_bytes(&scratch, &[])?;
    let wire = closed.encode(1 << 20)?.read_bounded(1 << 20)?;

    let disk = FaultBackend::new();
    let (domains, app_provider, custody_provider, log) =
        fixture_on_disk(disk.clone(), true, scratch.clone(), persistent).await?;
    let owner = SnapshotBufferOwner::fixture();
    let mut machine = StateMachine::open(
        domains.clone(),
        Arc::new(ClosedBackend::default()),
        owner.clone(),
    )
    .await?;

    let mut closing = machine.begin_receiving_snapshot().await?;
    closing.write_all(&wire).await?;
    closing.shutdown().await?;
    let mut sibling = machine.begin_receiving_snapshot().await?;
    // One full chunk is durable. The paused write would commit a second.
    let tail = [21; 1024];
    let prefix = 2 * SNAPSHOT_CHUNK_BYTES - tail.len();
    sibling.write_all(&vec![19; prefix]).await?;
    let marker = b"receive/\x01";
    let private = load_manifest(domains.application(), marker, 1 << 24)?.unwrap();
    assert_eq!(private.chunks, 1);
    let write = sibling.test_cancel_write(&tail).await;
    let mut sender = SnapshotBuffer::from_stored(
        SnapshotImage::from_bytes(&scratch, b"held application data")?,
        StorageHandle::new(domains.clone(), None),
        &owner,
    )?;
    let read = sender.test_cancel_read().await;

    // Retirement must finish without either queued worker running.
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        machine.install_snapshot(&closed.meta, closing),
    )
    .await??;
    assert!(machine.failed());
    assert!(machine.begin_receiving_snapshot().await.is_err());
    assert!(domains.application().scan(SNAPSHOT)?.is_empty());
    assert_eq!(
        load_snapshot_coverage(domains.custody().store())?
            .unwrap()
            .kind,
        SnapshotKind::Custody
    );

    // Re-poll the exact cancelled operations. A denied write must not
    // re-create the prefix, even briefly while the facade still exists.
    write.send(())?;
    assert!(sibling.write(&tail).await.is_err());
    assert_eq!(sibling.len(), prefix as u64);
    assert!(domains.application().scan(SNAPSHOT)?.is_empty());
    read.send(())?;
    let mut output = [0xa5; 16];
    assert!(sender.read(&mut output).await.is_err());
    assert_eq!(output, [0xa5; 16]);

    let crash = disk.crash();
    app_provider.revoke();
    assert!(domains.application().refresh_lease().await.is_err());
    let probes = app_provider.probe_count();
    drop((sender, sibling, machine, log));
    owner.drain().await?;
    drop(domains);
    let custody = kasumi_store::CustodyStore::open(
        NodeStore::open_with_backend(
            crash,
            kasumi_store::test_utils::storage_admission(),
            scratch,
        )
        .expect("custody-only restart opens the native store"),
        "tenant".into(),
        custody_provider,
    )
    .await?;
    let reopened = crate::custody_machine::load_snapshot(&custody, 1 << 20)?
        .context("missing closed snapshot")?;
    assert_eq!(reopened.meta, closed.meta);
    reopened.backend.close()?;
    assert_eq!(app_provider.probe_count(), probes);
    custody.store().shutdown().await?;
    Ok(())
}
