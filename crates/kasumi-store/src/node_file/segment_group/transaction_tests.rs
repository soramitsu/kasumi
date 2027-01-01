use super::*;
use crate::{
    NodeDiskMemoryAdmission, NodeDiskPhase,
    test_utils::{TestDiskMemory, private_tempdir, retry_disk_registry},
};
use kasumi_kv::{Core, FileSpaceRange, Operation, TransactionReserveError, TransactionSpacePlan};

const ID: Uuid = Uuid::from_u128(0x11eebbaaddcc112211eebbaaddcc1122);
const GROUP: [u8; 16] = [0x61; 16];
fn fixture() -> (
    tempfile::TempDir,
    Arc<TestDiskMemory>,
    Arc<NodeDisk>,
    Arc<NodeSegmentGroup>,
    Core,
) {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("group");
    let memory = TestDiskMemory::new(256 << 20, 64);
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let group = NodeSegmentGroup::retained_prepared(&path, ID, disk.clone(), 1);
    group.acquire_prepared(&NodeOpeningMode::Create).unwrap();
    let core = Core::create_with_backend(
        group.clone(),
        group.clone(),
        GROUP,
        kasumi_kv::CacheConfig::default(),
    )
    .unwrap();
    group.publish_ready().unwrap();
    (directory, memory, disk, group, core)
}
/// After the first commits created the files, every commit orders its
/// operation records, directory pages, preparation and commit records and
/// first root copy, and flushes the device once, with the second root copy.
/// Settling the touched files and finishing the transaction repeat nothing.
#[test]
fn steady_state_commits_flush_the_device_once_each() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("group");
    let memory = TestDiskMemory::new(256 << 20, 64);
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let group = NodeSegmentGroup::retained_prepared(&path, ID, disk.clone(), 4);
    group.acquire_prepared(&NodeOpeningMode::Create).unwrap();
    let core = Core::create_with_backend(
        group.clone(),
        group.clone(),
        GROUP,
        kasumi_kv::CacheConfig::default(),
    )
    .unwrap();
    group.publish_ready().unwrap();
    core.commit(&[
        Operation::create_table("items"),
        Operation::put("items", b"key", b"first"),
    ])
    .unwrap();
    core.commit(&[Operation::put("items", b"key", b"second")])
        .unwrap();
    let before = disk.physical_synchronizations();
    for round in 0..4u8 {
        core.commit(&[Operation::put("items", b"key", [round; 32])])
            .unwrap();
    }
    let after = disk.physical_synchronizations();
    let synchronized = (after.0 - before.0, after.1 - before.1);
    if cfg!(target_vendor = "apple") {
        assert_eq!(synchronized, (4 * 5, 4));
    } else {
        assert_eq!(synchronized, (0, 4 * 6));
    }
    let view = core.snapshot().unwrap();
    let value = core.get_admitted(&view, "items", b"key", 64).unwrap();
    assert_eq!(value.unwrap().as_bytes(), [3; 32]);
}

fn plan(count: u64) -> TransactionSpacePlan {
    TransactionSpacePlan {
        group_id: GROUP,
        root_generation: 1,
        batch_seq: 1,
        maintenance: false,
        segment: None,
        directory: None,
        new_segments: FileSpaceRange {
            first_id: 1,
            count,
            minimum_len: 64,
            full_len: 128,
            last_len: 128,
            total_len: count * 128,
        },
        new_directories: FileSpaceRange::default(),
    }
}
fn retire_failed(group: &NodeSegmentGroup, disk: &NodeDisk) {
    let outcome = group.close();
    assert_eq!(
        outcome.native_disposition(),
        BackendNativeDisposition::Drained
    );
    if outcome.into_result().is_err() {
        let witness = group.failed_close_witness().unwrap();
        assert!(group.transfer_failed(&witness).unwrap());
    }
    disk.reconcile(&CensusCancellation::default()).unwrap();
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Open);
}

fn root_images(group: &NodeSegmentGroup) -> [[u8; ROOT_SLOT_BYTES]; 2] {
    let mut images = [[0; ROOT_SLOT_BYTES]; 2];
    group.read_root(RootSlot::A, &mut images[0]).unwrap();
    group.read_root(RootSlot::B, &mut images[1]).unwrap();
    images
}

#[test]
fn claim_transfers_actual_group_files_through_one_descriptor_cache_without_new_admission() {
    let (_directory, memory, disk, group, core) = fixture();
    let before = disk.snapshot();
    let plan = plan(3);
    group.reserve_transaction(&plan).unwrap();
    let promised = disk.snapshot().charged_bytes;
    let attempts = memory.snapshot().attempts;
    for id in 1..=3 {
        let file = GroupFile::segment(id);
        group.create(file).unwrap();
        group.write(file, 0, &[id as u8; 128]).unwrap();
        group.sync(file).unwrap();
        assert!(disk.snapshot().charged_bytes <= promised);
        assert_eq!(group.cached_files(), 1);
        assert_eq!(disk.snapshot().open_files, before.open_files + 1);
    }
    assert_eq!(memory.snapshot().attempts, attempts);
    assert!(group.cancel_transaction(GROUP, 1).is_err());
    group.finish_transaction(GROUP, 1).unwrap();
    assert_eq!(memory.snapshot().attempts, attempts);
    assert_eq!(
        disk.snapshot().persistent_files,
        before.persistent_files + 3
    );
    assert!(disk.snapshot().charged_bytes <= promised);
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Open);
    for id in 1..=3 {
        let mut bytes = [0; 128];
        group.read(GroupFile::segment(id), 0, &mut bytes).unwrap();
        assert_eq!(bytes, [id as u8; 128]);
    }
    assert!(core.close().into_result().is_ok());
    let mut disposal = core.into_disposal();
    assert!(disposal.dispose().complete());
}

#[test]
fn warmed_transaction_write_checks_the_exact_file_once_for_growth_and_overwrite() {
    let (_directory, _, disk, group, core) = fixture();
    group.reserve_transaction(&plan(1)).unwrap();
    let file = GroupFile::segment(1);
    group.create(file).unwrap();
    group.write(file, 0, &[0; 64]).unwrap();
    let charged = disk.snapshot().charged_bytes;
    let before = NodeDiskFile::descriptor_verifications_for_test();
    group.write(file, 64, &[1; 64]).unwrap();
    assert_eq!(
        NodeDiskFile::descriptor_verifications_for_test() - before,
        1
    );
    let before = NodeDiskFile::descriptor_verifications_for_test();
    group.write(file, 63, &[2, 3]).unwrap();
    assert_eq!(
        NodeDiskFile::descriptor_verifications_for_test() - before,
        1
    );
    assert_eq!(disk.snapshot().charged_bytes, charged);
    let before = NodeDiskFile::descriptor_verifications_for_test();
    group.sync(file).unwrap();
    assert_eq!(
        NodeDiskFile::descriptor_verifications_for_test() - before,
        2
    );
    let before = NodeDiskFile::descriptor_verifications_for_test();
    group.sync(file).unwrap();
    assert_eq!(
        NodeDiskFile::descriptor_verifications_for_test() - before,
        1
    );
    group.finish_transaction(GROUP, 1).unwrap();
    let mut data = [0; 128];
    group.read(file, 0, &mut data).unwrap();
    assert_eq!(data[..63], [0; 63]);
    assert_eq!(data[63..65], [2, 3]);
    assert_eq!(data[65..], [1; 63]);
    core.close().into_result().unwrap();
    assert!(core.into_disposal().dispose().complete());
}

#[test]
fn warmed_read_checks_the_range_and_reads_with_one_descriptor_verification() {
    let (_directory, _, disk, group, core) = fixture();
    let file = GroupFile::segment(1);
    group.reserve_transaction(&plan(1)).unwrap();
    group.create(file).unwrap();
    group.write(file, 0, &[7; 64]).unwrap();
    group.sync(file).unwrap();
    group.finish_transaction(GROUP, 1).unwrap();

    let mut data = [9; 2];
    for (at, len) in [(63, 2), (64, 1), (65, 0)] {
        let before = NodeDiskFile::descriptor_verifications_for_test();
        assert_eq!(
            group.read(file, at, &mut data[..len]).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert_eq!(
            NodeDiskFile::descriptor_verifications_for_test() - before,
            1
        );
        assert_eq!(data, [9; 2]);
    }
    group.read(file, 64, &mut []).unwrap();
    let before = NodeDiskFile::descriptor_verifications_for_test();
    group.read(file, 62, &mut data).unwrap();
    assert_eq!(
        NodeDiskFile::descriptor_verifications_for_test() - before,
        1
    );
    assert_eq!(data, [7; 2]);
    // A prefix read reports the complete logical file length without
    // rechecking the descriptor or exposing the envelope's size.
    let before = NodeDiskFile::descriptor_verifications_for_test();
    assert_eq!(group.read_with_len(file, 0, &mut data).unwrap(), Some(64));
    assert_eq!(
        NodeDiskFile::descriptor_verifications_for_test() - before,
        1
    );
    assert_eq!(group.read_with_len(file, 64, &mut []).unwrap(), Some(64));
    assert_eq!(
        group.read_with_len(file, 65, &mut []).unwrap_err().kind(),
        io::ErrorKind::UnexpectedEof
    );
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Open);
    core.close().into_result().unwrap();
    assert!(core.into_disposal().dispose().complete());
}

#[test]
fn warmed_read_fences_external_truncation_before_reporting_a_range_miss() {
    let (directory, _, disk, group, core) = fixture();
    let file = GroupFile::segment(1);
    group.reserve_transaction(&plan(1)).unwrap();
    group.create(file).unwrap();
    group.write(file, 0, &[7; 64]).unwrap();
    group.sync(file).unwrap();
    group.finish_transaction(GROUP, 1).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(directory.path().join("group").join(file.file_name()))
        .unwrap()
        .set_len(HEADER_BYTES as u64 + 63)
        .unwrap();

    let mut data = [9; 2];
    assert_eq!(
        group.read(file, 62, &mut data).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(data, [9; 2]);
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Failed);
    retire_failed(&group, &disk);
    let _ = core.close();
}

#[test]
fn warmed_transaction_rejects_changed_eof_before_transferring_or_writing() {
    use std::io::Write;

    let (directory, _, disk, group, core) = fixture();
    let file = GroupFile::segment(1);
    group.reserve_transaction(&plan(1)).unwrap();
    group.create(file).unwrap();
    group.write(file, 0, &[7; 64]).unwrap();
    let promised = disk.snapshot().charged_bytes;
    let path = directory.path().join("group").join(file.file_name());
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(&[9])
        .unwrap();
    let original = std::fs::read(&path).unwrap();
    assert_eq!(
        group.write(file, 64, &[8; 64]).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(disk.snapshot().charged_bytes, promised);
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Failed);
    assert!(group.finish_transaction(GROUP, 1).is_err());
    retire_failed(&group, &disk);
    let _ = core.close();
}

#[test]
fn metadata_shortage_precedes_root_or_file_effects_and_targeted_retry_works() {
    let (_directory, memory, disk, group, core) = fixture();
    let images = root_images(&group);
    let before = disk.snapshot();
    // Saturate actual metadata registrations; limits are unchanged. The first
    // failed request is the concrete root-image validation workspace grant.
    let mut held = Vec::new();
    while memory.snapshot().live_reservations < 64 {
        held.push(memory.clone().reserve_installed(1).unwrap());
    }
    let attempts = memory.snapshot().attempts;
    assert!(matches!(
        group.reserve_transaction(&plan(1)),
        Err(TransactionReserveError::CapacityDenied)
    ));
    assert_eq!(memory.snapshot().attempts, attempts + 1);
    assert_eq!(root_images(&group), images);
    assert!(!group.exists(GroupFile::segment(1)).unwrap());
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Open);
    drop(held);
    group.reserve_transaction(&plan(1)).unwrap();
    group.cancel_transaction(GROUP, 1).unwrap();
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert!(core.close().into_result().is_ok());
    let mut disposal = core.into_disposal();
    assert!(disposal.dispose().complete());
}

#[test]
fn stale_generation_foreign_incarnation_and_wrong_terminal_identity_are_rejected() {
    let (_directory, _memory, disk, group, core) = fixture();
    let before = disk.snapshot();
    let mut stale = plan(1);
    stale.root_generation += 1;
    assert!(matches!(
        group.reserve_transaction(&stale),
        Err(TransactionReserveError::Failed(_))
    ));
    stale = plan(1);
    stale.group_id[0] ^= 1;
    assert!(matches!(
        group.reserve_transaction(&stale),
        Err(TransactionReserveError::Failed(_))
    ));
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    group.reserve_transaction(&plan(1)).unwrap();
    assert!(group.finish_transaction(GROUP, 2).is_err());
    assert!(group.cancel_transaction([0; 16], 1).is_err());
    assert!(group.reserve_transaction(&plan(1)).is_err());
    group.cancel_transaction(GROUP, 1).unwrap();
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert!(core.close().into_result().is_ok());
    let mut disposal = core.into_disposal();
    assert!(disposal.dispose().complete());
}

#[test]
fn incomplete_envelope_or_native_minimum_cannot_finish_and_refund_a_claim() {
    for written in [0, 1] {
        let (_directory, _memory, disk, group, core) = fixture();
        group.reserve_transaction(&plan(2)).unwrap();
        let promised = disk.snapshot().charged_bytes;
        group.create(GroupFile::segment(1)).unwrap();
        if written != 0 {
            group.write(GroupFile::segment(1), 0, &[9]).unwrap();
        }
        let error = group.finish_transaction(GROUP, 1).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(disk.snapshot().phase, NodeDiskPhase::Failed);
        assert_eq!(disk.snapshot().charged_bytes, promised);
        assert!(group.state.read().open().unwrap().transaction.is_some());
        assert!(group.cancel_transaction(GROUP, 1).is_err());
        // Existing failed-group descriptor custody is the only cleanup path.
        // Close must never turn the retained physical promise into a refund.
        let _outcome = group.close();
        assert_eq!(disk.snapshot().charged_bytes, promised);
        retire_failed(&group, &disk);
        assert_eq!(
            core.close().native_disposition(),
            kasumi_kv::BackendNativeDisposition::Drained
        );
        let mut disposal = core.into_disposal();
        assert!(disposal.dispose().complete());
    }
}

#[test]
fn plan_overrun_keeps_original_promise_and_forbids_any_retry_effect() {
    let (_directory, _memory, disk, group, core) = fixture();
    let mut bounded = plan(2);
    bounded.new_segments.total_len = 192;
    group.reserve_transaction(&bounded).unwrap();
    let promised = disk.snapshot().charged_bytes;
    group.create(GroupFile::segment(1)).unwrap();
    group.write(GroupFile::segment(1), 0, &[1; 128]).unwrap();
    group.create(GroupFile::segment(2)).unwrap();
    let original = group
        .write(GroupFile::segment(2), 0, &[2; 128])
        .unwrap_err();
    assert_eq!(original.kind(), io::ErrorKind::InvalidData);
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Failed);
    assert_eq!(disk.snapshot().charged_bytes, promised);
    assert!(group.finish_transaction(GROUP, 1).is_err());
    assert!(group.write(GroupFile::segment(2), 0, &[2; 64]).is_err());
    let _outcome = group.close();
    assert_eq!(disk.snapshot().charged_bytes, promised);
    retire_failed(&group, &disk);
    assert_eq!(
        core.close().native_disposition(),
        kasumi_kv::BackendNativeDisposition::Drained
    );
    let mut disposal = core.into_disposal();
    assert!(disposal.dispose().complete());
}

#[test]
fn caller_lowered_native_minimum_is_refused_before_root_or_file_effects() {
    let (_directory, memory, disk, group, core) = fixture();
    let images = root_images(&group);
    let before = disk.snapshot();
    let resident = memory.snapshot();
    let mut malformed = plan(1);
    // Scalar shape alone accepts this. The canonical native validator must
    // reject a caller attempting to turn one byte into a complete segment.
    malformed.new_segments.minimum_len = 1;
    malformed.validate().unwrap();
    let failure = group.reserve_transaction(&malformed).unwrap_err();
    assert!(matches!(failure, TransactionReserveError::Failed(_)));
    assert_eq!(root_images(&group), images);
    assert!(!group.exists(GroupFile::segment(1)).unwrap());
    assert!(group.state.read().open().unwrap().transaction.is_none());
    let after = disk.snapshot();
    assert_eq!(after.phase, NodeDiskPhase::Open);
    assert_eq!(after.charged_bytes, before.charged_bytes);
    assert_eq!(after.persistent_files, before.persistent_files);
    assert_eq!(after.open_files, before.open_files);
    assert_eq!(memory.snapshot().used_bytes, resident.used_bytes);
    group.check_owner().unwrap();
    // The malformed request neither installed a claim nor poisoned admission.
    group.reserve_transaction(&plan(1)).unwrap();
    group.cancel_transaction(GROUP, 1).unwrap();
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert!(core.close().into_result().is_ok());
    let mut disposal = core.into_disposal();
    assert!(disposal.dispose().complete());
}

#[test]
fn protected_root_corruption_fences_the_owner_and_retains_the_native_source() {
    let (_directory, _memory, disk, group, core) = fixture();
    let corrupt = [0xff; ROOT_SLOT_BYTES];
    group.write_root(RootSlot::A, &corrupt).unwrap();
    group.write_root(RootSlot::B, &corrupt).unwrap();
    group.sync_root().unwrap();
    assert_eq!(root_images(&group), [corrupt; 2]);
    let before = disk.snapshot();
    assert_eq!(before.phase, NodeDiskPhase::Open);
    assert!(!group.failed.load(Ordering::Acquire));

    let original = match group.reserve_transaction(&plan(1)) {
        Err(TransactionReserveError::Failed(error)) => error,
        outcome => panic!("actual corrupt root must retain a native failure: {outcome:?}"),
    };
    let native = || {
        original
            .get_ref()
            .unwrap()
            .downcast_ref::<kasumi_kv::CoreError>()
    };
    assert!(
        matches!(&(native()), Some(native_error) if matches!(native_error.rejected_cause(), Some(kasumi_kv::CoreErrorCause::Corrupt("no intact root slot"))))
    );
    assert!(group.failed.load(Ordering::Acquire));
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Failed);
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert!(group.state.read().open().unwrap().transaction.is_none());
    assert!(group.create(GroupFile::segment(1)).is_err());
    assert!(
        group
            .write_root(RootSlot::A, &[0; ROOT_SLOT_BYTES])
            .is_err()
    );
    assert!(group.reserve_transaction(&plan(1)).is_err());

    retire_failed(&group, &disk);
    assert!(
        matches!(&(native()), Some(native_error) if matches!(native_error.rejected_cause(), Some(kasumi_kv::CoreErrorCause::Corrupt("no intact root slot"))))
    );
    assert_eq!(
        core.close().native_disposition(),
        kasumi_kv::BackendNativeDisposition::Drained
    );
    let mut disposal = core.into_disposal();
    assert!(disposal.dispose().complete());
}

#[test]
fn namespace_epoch_exhaustion_refuses_the_whole_range_before_claim_admission() {
    let (_directory, memory, disk, group, core) = fixture();
    let images = root_images(&group);
    let before = disk.snapshot();
    let attempts = memory.snapshot().attempts;
    {
        let mut guard = group.state.write();
        let (resources, _) = guard.open_mut().unwrap();
        resources.namespace_epoch = u64::MAX - 1;
    }
    assert!(matches!(
        group.reserve_transaction(&plan(2)),
        Err(TransactionReserveError::CapacityDenied)
    ));
    assert_eq!(memory.snapshot().attempts, attempts);
    assert_eq!(root_images(&group), images);
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert_eq!(disk.snapshot().pending_bytes, before.pending_bytes);
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Open);
    assert!(!group.failed.load(Ordering::Acquire));
    assert!(group.state.read().open().unwrap().transaction.is_none());
    assert!(!group.exists(GroupFile::segment(1)).unwrap());
    assert!(!group.exists(GroupFile::segment(2)).unwrap());

    // One remaining epoch is sufficient for exactly one real file. This also
    // proves the rejected range left no stale claim or unhealthy owner.
    group.reserve_transaction(&plan(1)).unwrap();
    group.create(GroupFile::segment(1)).unwrap();
    group.write(GroupFile::segment(1), 0, &[1; 128]).unwrap();
    group.finish_transaction(GROUP, 1).unwrap();
    assert_eq!(group.state.read().open().unwrap().namespace_epoch, u64::MAX);
    assert_eq!(disk.snapshot().phase, NodeDiskPhase::Open);
    assert!(core.close().into_result().is_ok());
    let mut disposal = core.into_disposal();
    assert!(disposal.dispose().complete());
}

#[test]
fn compaction_plans_reserve_as_maintenance_work() {
    // Only maintenance work may use the owner's maintenance reserve; ordinary
    // commits leave it free so that a full store can still compact.
    let ordinary = plan(1);
    assert!(matches!(
        super::transaction::space_work(&ordinary),
        DiskWork::Foreground
    ));
    let compaction = TransactionSpacePlan {
        maintenance: true,
        ..ordinary
    };
    assert!(matches!(
        super::transaction::space_work(&compaction),
        DiskWork::Maintenance
    ));
}
