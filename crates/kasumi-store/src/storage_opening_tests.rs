use super::*;
use crate::{
    CATALOG, NativeConstructorFailure, NodeDiskMemoryAdmission, NodeStore, NodeStoreStartFailure,
    RECORDS, ScratchDisk,
    test_utils::{TestDiskMemory, private_tempdir, retry_disk_registry},
};
use std::{
    io::{self, Read},
    sync::atomic::AtomicU64,
    time::{Duration, Instant},
};

// Match AdmittedValue::allocate's exact native workspace request, then the
// Store adapter's retained lease Box. The provider adds its own token below.
fn native_output_bytes(len: usize) -> u64 {
    let native = len
        .checked_add(std::mem::size_of::<kasumi_kv::AdmittedValue>() + 192)
        .unwrap();
    crate::disk_memory::add(
        u64::try_from(native).unwrap(),
        crate::disk_memory::allocation::<crate::DiskMemoryLease>(1).unwrap(),
    )
    .unwrap()
}

#[test]
fn retained_reader_keeps_one_snapshot_and_admitted_bytes_through_close() {
    verify_retained_reader_and_reopen(
        crate::test_utils::node_storage_config()
            .with_directory_page_format(crate::DirectoryPageFormat::Fixed),
        crate::DirectoryPageFormat::Fixed,
    );
}

#[test]
fn compressed_registered_store_reopens_with_default_options() {
    verify_retained_reader_and_reopen(
        crate::test_utils::node_storage_config().into(),
        crate::DirectoryPageFormat::Lz4,
    );
}

fn verify_retained_reader_and_reopen(
    options: NodeStorageCreateOptions,
    format: crate::DirectoryPageFormat,
) {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("retained-reader.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening =
        RegisteredNodeOpening::prepare(&path, ID, disk.clone(), NodeOpeningMode::Create, options)
            .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    opening.publish_ready_after_tables(&tables).unwrap();
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);

    let reader = opening.queue_read().unwrap();
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    assert_eq!(reader.begin(), NodeReadPhase::Active);
    let hash = [7u8; 32];
    assert!(reader.catalog_bytes(hash, 64).unwrap().is_none());
    {
        let state = opening.registration.owner().state.lock();
        let transaction = state.engine.database().unwrap().begin_write().unwrap();
        {
            let mut catalog = transaction.open_table(crate::CATALOG).unwrap();
            catalog
                .insert(hash.as_slice(), b"ciphertext".as_slice())
                .unwrap();
        }
        transaction.commit().unwrap();
    }
    assert!(reader.catalog_bytes(hash, 64).unwrap().is_none());
    let reader_id = reader.id();
    drop(reader);
    let reader = RegisteredNodeRead::retained(memory.clone(), reader_id).unwrap();
    assert_eq!(reader.phase(), NodeReadPhase::Active);
    assert!(reader.catalog_bytes(hash, 64).unwrap().is_none());

    let later = opening.queue_read().unwrap();
    assert_eq!(later.begin(), NodeReadPhase::Active);
    let value = later.catalog_bytes(hash, 64).unwrap().unwrap();
    assert_eq!(value.as_bytes(), b"ciphertext");
    assert_eq!(
        opening.close().unwrap(),
        DatabaseOpenSettlement::WaitingForTransactions
    );
    assert!(opening.queue_read().is_err());
    assert_eq!(
        later.catalog_bytes(hash, 64).unwrap().unwrap().as_bytes(),
        b"ciphertext"
    );
    assert_eq!(reader.finish(), NodeReadPhase::Finished);
    assert_eq!(later.finish(), NodeReadPhase::Finished);
    assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
    assert_eq!(later.retire(), StorageCensusDisposition::Retired);
    drop(value);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);

    let root = std::fs::read(path.join(kasumi_kv::ROOT_FILE_NAME)).unwrap();
    let tags: Vec<_> = root
        .chunks_exact(4096)
        .filter(|slot| slot.starts_with(b"KASUMI-KVROOT005"))
        .map(|slot| &slot[20..24])
        .collect();
    let expected_tag = match format {
        crate::DirectoryPageFormat::Fixed => [0; 4],
        crate::DirectoryPageFormat::Lz4 => *b"LZ4\x01",
    };
    assert_eq!(tags, [expected_tag.as_slice(); 2]);

    let existing = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Existing,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(existing.open(), NodeOpeningPhase::Open);
    let verification = existing.verify_existing_tables().unwrap();
    assert_eq!(verification.phase(), NodeReadPhase::Active);
    assert!(existing.report().existing_tables_verified());
    assert_eq!(
        verification
            .catalog_bytes(hash, 64)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"ciphertext"
    );
    assert_eq!(verification.finish(), NodeReadPhase::Finished);
    assert_eq!(verification.retire(), StorageCensusDisposition::Retired);
    assert_eq!(existing.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(existing.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn native_close_keeps_resources_until_observed_disposal_before_census_retirement() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("observed-native-disposal.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let id = opening.id();
    let actual_owner = std::ptr::from_ref(opening.registration.owner());
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    {
        let report = opening.report();
        assert_eq!(report.engine().settlement(), DatabaseOpenSettlement::Closed);
        assert!(!report.engine().disposal().complete());
        assert!(matches!(
            report.engine().database_close().unwrap().backend(),
            TerminalObservation::Returned(Ok(()))
        ));
    }
    let closed_credit = memory.snapshot();
    // The live facade still owns the actual census payload, so the census
    // cannot retire its control or metadata lease. It can independently drive
    // the native resource disposal and retain that exact positive report.
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    {
        let report = opening.report();
        assert_eq!(
            std::ptr::from_ref(opening.registration.owner()),
            actual_owner
        );
        assert_eq!(
            report.engine().settlement(),
            DatabaseOpenSettlement::Disposed
        );
        assert!(report.engine().disposal().complete());
        assert!(matches!(
            report.engine().database_close().unwrap().backend(),
            TerminalObservation::Returned(Ok(()))
        ));
    }
    let disposed_credit = memory.snapshot();
    assert!(disposed_credit.used_bytes < closed_credit.used_bytes);
    assert!(disposed_credit.live_reservations < closed_credit.live_reservations);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(memory.snapshot(), disposed_credit);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[test]
fn queued_store_writer_does_not_hold_opening_lock_against_close() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("queued-store-writer.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let mut startup = RegisteredNodeStartup::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(startup.advance(), NodeStartupPhase::Ready);
    let opening = std::sync::Arc::new(startup.into_opening().ok().unwrap());
    let first = opening.begin_store_write().unwrap();
    let queued = opening.clone();
    let worker = std::thread::spawn(move || match queued.begin_store_write() {
        Err(kasumi_kv::TransactionError(kasumi_kv::StorageError::DatabaseClosed)) => true,
        Ok(writer) => {
            writer.abort().unwrap();
            false
        }
        Err(_) => false,
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let waiting = loop {
        if let Some(state) = opening.registration.owner().state.try_lock()
            && state
                .engine
                .database()
                .is_some_and(|database| database.active_transactions() > 2)
        {
            break true;
        }
        if Instant::now() >= deadline {
            break false;
        }
        std::thread::yield_now();
    };
    let close = opening.close();
    first.abort().unwrap();
    let second_closed = worker.join().unwrap();
    assert!(
        waiting,
        "queued writer never released the opening state lock"
    );
    assert_eq!(
        close.unwrap(),
        DatabaseOpenSettlement::WaitingForTransactions
    );
    assert!(
        second_closed,
        "queued writer was admitted after close sealed it"
    );
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    let opening = std::sync::Arc::try_unwrap(opening).ok().unwrap();
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn active_reader_finish_waits_for_opening_lock_before_reporting_completion() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-finish-contention.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let mut startup = RegisteredNodeStartup::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(startup.advance(), NodeStartupPhase::Ready);
    let opening = startup.into_opening().ok().unwrap();
    let reader = opening.queue_read().unwrap();
    assert_eq!(reader.begin(), NodeReadPhase::Active);
    let opening_guard = opening.registration.owner().state.lock();
    let (started, received) = std::sync::mpsc::sync_channel(0);
    let worker = std::thread::spawn(move || {
        started.send(()).unwrap();
        let phase = reader.finish();
        (phase, reader)
    });
    received.recv().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert!(
        !worker.is_finished(),
        "reader reported completion before close"
    );
    drop(opening_guard);
    let (phase, reader) = worker.join().unwrap();
    assert_eq!(phase, NodeReadPhase::Finished);
    assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn finished_reader_retirement_waits_for_short_exact_census_contention() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-retirement-contention.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let mut startup = RegisteredNodeStartup::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(startup.advance(), NodeStartupPhase::Ready);
    let opening = startup.into_opening().ok().unwrap();
    let reader = opening.queue_read().unwrap();
    let id = reader.id();
    assert_eq!(reader.begin(), NodeReadPhase::Active);
    assert!(reader.catalog_bytes([7; 32], 64).unwrap().is_none());
    assert_eq!(reader.finish(), NodeReadPhase::Finished);

    let (start, started) = std::sync::mpsc::sync_channel(0);
    let (complete, completed) = std::sync::mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || {
        started.recv().unwrap();
        complete
            .send(reader.retire_until(std::time::Instant::now() + crate::NATIVE_READ_TIMEOUT))
            .unwrap();
    });
    // Hold the actual reader generation's census metadata, not a replacement
    // payload or simulated busy flag. The native transaction is already closed.
    let early = memory
        .storage_census()
        .with_owner_metadata_held_for_test(id, || {
            start.send(()).unwrap();
            completed.recv_timeout(Duration::from_millis(20))
        });
    let disposition = match early {
        Ok(disposition) => disposition,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            completed.recv_timeout(Duration::from_secs(5)).unwrap()
        }
        Err(error) => panic!("retirement worker disconnected: {error}"),
    };
    worker.join().unwrap();
    // Always settle the original generation before reporting a regression.
    let settled = memory.storage_census().drain_owner(id);
    assert!(matches!(
        settled,
        StorageCensusDisposition::Retired | StorageCensusDisposition::Stale
    ));
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
    assert_eq!(
        disposition,
        StorageCensusDisposition::Retired,
        "clean native completion must survive short census metadata contention"
    );
}

#[test]
fn finished_reader_retirement_survives_release_at_last_busy_observation() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-retirement-exact-boundary.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let mut startup = RegisteredNodeStartup::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(startup.advance(), NodeStartupPhase::Ready);
    let opening = startup.into_opening().ok().unwrap();
    let reader = opening.queue_read().unwrap();
    let id = reader.id();
    assert_eq!(reader.begin(), NodeReadPhase::Active);
    assert!(reader.catalog_bytes([7; 32], 64).unwrap().is_none());
    assert_eq!(reader.finish(), NodeReadPhase::Finished);

    let (start, started) = std::sync::mpsc::sync_channel(0);
    let (release, release_requested) = std::sync::mpsc::sync_channel(0);
    let (released, release_observed) = std::sync::mpsc::sync_channel(0);
    let worker = std::thread::spawn(move || {
        started.recv().unwrap();
        let mut busy = 0;
        crate::storage_census::with_metadata_busy_observer_for_test(
            move |actual_id| {
                assert_eq!(actual_id, id);
                busy += 1;
                if busy == 65 {
                    // Initial retirement plus all64 scheduler-count retries
                    // have now observed the actual held metadata lock.
                    release.send(()).unwrap();
                    release_observed
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                }
            },
            || reader.retire_until(std::time::Instant::now() + crate::NATIVE_READ_TIMEOUT),
        )
    });
    memory
        .storage_census()
        .with_owner_metadata_held_for_test(id, || {
            start.send(()).unwrap();
            release_requested
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
        });
    // Acknowledge only after the exact metadata guard has actually dropped.
    released.send(()).unwrap();
    let disposition = worker.join().unwrap();
    let settled = memory.storage_census().drain_owner(id);
    assert!(matches!(
        settled,
        StorageCensusDisposition::Retired | StorageCensusDisposition::Stale
    ));
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    assert!(RegisteredNodeRead::retained(memory.clone(), id).is_none());
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
    assert_eq!(
        disposition,
        StorageCensusDisposition::Retired,
        "an exhausted scheduler count must not reject a now-uncontended clean native read"
    );
}

#[test]
fn finished_reader_retirement_deadline_retains_exact_native_generation() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-retirement-deadline.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let mut startup = RegisteredNodeStartup::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(startup.advance(), NodeStartupPhase::Ready);
    let opening = startup.into_opening().ok().unwrap();
    let reader = opening.queue_read().unwrap();
    let id = reader.id();
    assert_eq!(reader.begin(), NodeReadPhase::Active);
    assert!(reader.catalog_bytes([7; 32], 64).unwrap().is_none());
    assert_eq!(reader.finish(), NodeReadPhase::Finished);
    let (start, started) = std::sync::mpsc::sync_channel(0);
    let (complete, completed) = std::sync::mpsc::sync_channel(0);
    let worker = std::thread::spawn(move || {
        started.recv().unwrap();
        complete
            .send(reader.retire_until(Instant::now() + Duration::from_millis(20)))
            .unwrap();
    });
    memory
        .storage_census()
        .with_owner_metadata_held_for_test(id, || {
            start.send(()).unwrap();
            assert_eq!(
                completed.recv_timeout(Duration::from_secs(2)).unwrap(),
                StorageCensusDisposition::Retained
            );
        });
    worker.join().unwrap();
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retired
    );
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    assert!(RegisteredNodeRead::retained(memory.clone(), id).is_none());
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn inspected_reader_failure_retires_directly_after_successful_close() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-failures.kasumi");
    let (memory, _, _) = PausedRegistrationMemory::new();
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    opening.publish_ready_after_tables(&tables).unwrap();
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);
    let hash = [9u8; 32];
    {
        let state = opening.registration.owner().state.lock();
        let transaction = state.engine.database().unwrap().begin_write().unwrap();
        {
            let mut catalog = transaction.open_table(crate::CATALOG).unwrap();
            catalog
                .insert(hash.as_slice(), b"ciphertext".as_slice())
                .unwrap();
        }
        transaction.commit().unwrap();
    }

    let failed_read = opening.queue_read().unwrap();
    assert_eq!(failed_read.begin(), NodeReadPhase::Active);
    assert!(matches!(
        failed_read.catalog_bytes(hash, 1),
        Err(NodeReadAccessError::Reported)
    ));
    {
        let report = failed_read.report();
        assert!(matches!(
            report.read_failure(),
            TerminalObservation::Returned(Err(kasumi_kv::BoundedReadError::BoundExceeded))
        ));
    }
    assert_eq!(failed_read.finish(), NodeReadPhase::Finished);
    assert_eq!(failed_read.retire(), StorageCensusDisposition::Retired);

    let denied_output = opening.queue_read().unwrap();
    assert_eq!(denied_output.begin(), NodeReadPhase::Active);
    memory.fail_next.store(true, Ordering::Release);
    assert!(matches!(
        denied_output.catalog_bytes(hash, 64),
        Err(NodeReadAccessError::Reported)
    ));
    {
        let report = denied_output.report();
        assert!(matches!(
            report.output_admission(),
            TerminalObservation::Returned(Err(_))
        ));
    }
    assert_eq!(denied_output.finish(), NodeReadPhase::Finished);
    assert_eq!(denied_output.retire(), StorageCensusDisposition::Retired);

    let failed_begin = opening.queue_read().unwrap();
    {
        // Test the queued begin failure after its database became unavailable.
        let mut state = opening.registration.owner().state.lock();
        assert_eq!(
            state.engine.close().settlement(),
            DatabaseOpenSettlement::Closed
        );
    }
    assert_eq!(failed_begin.begin(), NodeReadPhase::Failed);
    {
        let report = failed_begin.report();
        assert!(matches!(
            report.begin(),
            TerminalObservation::Returned(Err(_))
        ));
    }
    assert_eq!(failed_begin.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn failed_reader_finish_waits_for_its_close_attempt_under_opening_contention() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-failed-finish.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    opening.publish_ready_after_tables(&tables).unwrap();
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);
    let hash = [11u8; 32];
    {
        let state = opening.registration.owner().state.lock();
        let transaction = state.engine.database().unwrap().begin_write().unwrap();
        {
            let mut catalog = transaction.open_table(crate::CATALOG).unwrap();
            catalog
                .insert(hash.as_slice(), b"ciphertext".as_slice())
                .unwrap();
        }
        transaction.commit().unwrap();
    }

    let reader = opening.queue_read().unwrap();
    assert_eq!(reader.begin(), NodeReadPhase::Active);
    // A routine bounded-read refusal fails the reader with its transaction
    // still installed.
    assert!(matches!(
        reader.catalog_bytes(hash, 1),
        Err(NodeReadAccessError::Reported)
    ));
    assert_eq!(reader.phase(), NodeReadPhase::Failed);
    // Another opening operation owns the lock when the caller settles.
    let held = opening.registration.owner().state.lock();
    let (entered, started) = std::sync::mpsc::sync_channel(0);
    let worker = std::thread::spawn(move || {
        entered.send(()).unwrap();
        let phase = reader.finish();
        (phase, reader)
    });
    started.recv().unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        !worker.is_finished(),
        "a failed reader reported its phase before its transaction close attempt"
    );
    drop(held);
    let (phase, reader) = worker.join().unwrap();
    assert_eq!(phase, NodeReadPhase::Finished);
    assert!(matches!(
        reader.report().read_failure(),
        TerminalObservation::Returned(Err(kasumi_kv::BoundedReadError::BoundExceeded))
    ));
    assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn owned_reader_point_and_range_bytes_keep_exact_credit_after_close() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-owned-output.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    opening.publish_ready_after_tables(&tables).unwrap();
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);
    let key = b"tenant/row";
    let value = b"encrypted value";
    {
        let state = opening.registration.owner().state.lock();
        let transaction = state.engine.database().unwrap().begin_write().unwrap();
        {
            let mut records = transaction.open_table(crate::RECORDS).unwrap();
            records.insert(key.as_slice(), value.as_slice()).unwrap();
        }
        transaction.commit().unwrap();
    }

    let reader = opening.queue_read().unwrap();
    assert_eq!(reader.begin(), NodeReadPhase::Active);
    let before = memory.snapshot();
    let point = reader.record_bytes(key, 64).unwrap().unwrap();
    let row = reader.next_record(b"tenant/", None, 64).unwrap().unwrap();
    assert_eq!(point.as_bytes(), value);
    assert_eq!(row.key(), key);
    assert_eq!(row.value(), value);
    let native_charge =
        |len: usize| TestDiskMemory::required_reservation_bytes(native_output_bytes(len)).unwrap();
    let point_total = native_charge(value.len());
    // A range row holds only the exact native key and value charges, never a
    // second reservation sized to the caller's maximum key and value bounds.
    let row_total = native_charge(key.len()) + native_charge(value.len());
    let charged = memory.snapshot();
    assert_eq!(
        charged.used_bytes - before.used_bytes,
        point_total + row_total
    );
    assert_eq!(charged.live_reservations - before.live_reservations, 3);

    assert_eq!(reader.finish(), NodeReadPhase::Finished);
    assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
    let held = memory.snapshot();
    drop(row);
    let after_row = memory.snapshot();
    assert_eq!(held.used_bytes - after_row.used_bytes, row_total);
    assert_eq!(held.live_reservations - after_row.live_reservations, 2);
    drop(point);
    let after_point = memory.snapshot();
    assert_eq!(after_row.used_bytes - after_point.used_bytes, point_total);
    assert_eq!(
        after_row.live_reservations - after_point.live_reservations,
        1
    );
}

#[test]
fn range_row_under_a_large_value_bound_needs_only_its_exact_native_credit() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-large-bound.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    opening.publish_ready_after_tables(&tables).unwrap();
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);
    let key = b"tenant/row";
    let value = b"encrypted value";
    {
        let state = opening.registration.owner().state.lock();
        let transaction = state.engine.database().unwrap().begin_write().unwrap();
        {
            let mut records = transaction.open_table(crate::RECORDS).unwrap();
            records.insert(key.as_slice(), value.as_slice()).unwrap();
        }
        transaction.commit().unwrap();
    }

    let reader = opening.queue_read().unwrap();
    assert_eq!(reader.begin(), NodeReadPhase::Active);
    // A restore scan of document bodies passes a 32 MiB value bound. With far
    // less headroom than that bound, a small stored row must still be readable.
    let before_fill = memory.snapshot();
    let headroom = 1 << 20;
    let fill_bytes = (256u64 << 20)
        .checked_sub(before_fill.bookkeeping_bytes + before_fill.used_bytes + headroom)
        .and_then(|available| {
            available.checked_sub(TestDiskMemory::required_reservation_bytes(0).unwrap())
        })
        .expect("the opened reader leaves more than 1 MiB of headroom");
    let fill = memory.clone().reserve_installed(fill_bytes).unwrap();
    let row = reader
        .next_record(b"tenant/", None, 32 << 20)
        .unwrap()
        .expect("stored row");
    assert_eq!(row.key(), key);
    assert_eq!(row.value(), value);
    let cursor = row.into_key();
    assert!(
        reader
            .next_record(b"tenant/", Some(cursor.as_bytes()), 32 << 20)
            .unwrap()
            .is_none()
    );
    drop(cursor);
    drop(fill);
    assert_eq!(reader.finish(), NodeReadPhase::Finished);
    assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn reader_output_admission_panic_is_reported_and_seals_new_work() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-output-panic.kasumi");
    let (memory, _, _) = PausedRegistrationMemory::new();
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    opening.publish_ready_after_tables(&tables).unwrap();
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);

    let reader = opening.queue_read().unwrap();
    assert_eq!(reader.begin(), NodeReadPhase::Active);
    memory.panic_next.store(true, Ordering::Release);
    assert!(matches!(
        reader.catalog_bytes([0; 32], 64),
        Err(NodeReadAccessError::Reported)
    ));
    {
        let report = reader.report();
        let TerminalObservation::Panicked(payload) = report.output_admission() else {
            panic!("original output admission panic was not retained");
        };
        assert_eq!(
            payload.downcast_ref::<&'static str>(),
            Some(&"reader output admission panic")
        );
    }
    assert!(opening.queue_read().is_err());
    let reader_id = reader.id();
    drop(reader);
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    let reader = RegisteredNodeRead::retained(memory.clone(), reader_id)
        .expect("panicked admission retains its exact report after facade drop");
    assert_eq!(reader.phase(), NodeReadPhase::Failed);
    assert!(matches!(
        reader.report().output_admission(),
        TerminalObservation::Panicked(_)
    ));
    assert_eq!(reader.finish(), NodeReadPhase::Finished);
    assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

fn group_image(path: &Path) -> std::collections::BTreeMap<std::ffi::OsString, Vec<u8>> {
    std::fs::read_dir(path)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            assert!(entry.file_type().unwrap().is_file());
            (entry.file_name(), std::fs::read(entry.path()).unwrap())
        })
        .collect()
}

fn header_state(path: &Path) -> u8 {
    let mut bytes = [0; 34];
    std::fs::File::open(path.join(kasumi_kv::ROOT_FILE_NAME))
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes[33]
}

fn disk(path: &Path, memory: &Arc<TestDiskMemory>) -> Arc<NodeDisk> {
    retry_disk_registry(|| NodeDisk::fixture_for_path(path, memory.clone())).unwrap()
}
// Every assertion failure releases the actual serial gate and joins the
// worker; the fixture never leaves a detached accepted writer behind.
struct HeldQueue<'a> {
    serial: Option<MutexGuard<'a, ()>>,
    worker: Option<std::thread::JoinHandle<NodeWriterPhase>>,
}
impl<'a> HeldQueue<'a> {
    fn start(opening: &'a RegisteredNodeOpening, queued: RegisteredNodeTables) -> Self {
        let serial = opening.registration.owner().serial.lock();
        let worker = std::thread::spawn(move || queued.run());
        Self {
            serial: Some(serial),
            worker: Some(worker),
        }
    }
    fn finish(mut self) -> NodeWriterPhase {
        drop(self.serial.take());
        self.worker.take().unwrap().join().unwrap()
    }
}
impl Drop for HeldQueue<'_> {
    fn drop(&mut self) {
        drop(self.serial.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

const ID: Uuid = Uuid::from_u128(0x38a5_c9c5_6a88_41f0_a1a3_a723_fe68_4535);

struct PausedRegistrationMemory {
    census: crate::StorageCensus,
    backing: Arc<TestDiskMemory>,
    pause_next: AtomicBool,
    // A reader now preadmits its independent diagnostic backing before its
    // census owner. Tests naming the owner-admission boundary skip that grant.
    pause_skip: std::sync::atomic::AtomicUsize,
    fail_next: AtomicBool,
    fail_installed_bytes: AtomicU64,
    fail_installed_denials: std::sync::atomic::AtomicUsize,
    // Keep the refusal armed: optional cache work can request the same byte
    // count before the required output. Each test disarms after the operation.
    deny_bytes: AtomicU64,
    deny_installed_next: AtomicBool,
    deny_installed_bytes: AtomicU64,
    deny_installed_skip: std::sync::atomic::AtomicUsize,
    capacity_denials: std::sync::atomic::AtomicUsize,
    panic_next: AtomicBool,
    entered: std::sync::mpsc::Sender<()>,
    resume: Mutex<std::sync::mpsc::Receiver<()>>,
}
impl PausedRegistrationMemory {
    fn new() -> (
        Arc<Self>,
        std::sync::mpsc::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        Self::with_slots(16)
    }

    fn with_slots(
        slots: usize,
    ) -> (
        Arc<Self>,
        std::sync::mpsc::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, observe) = std::sync::mpsc::channel();
        let (resume, release) = std::sync::mpsc::channel();
        let owner = Arc::new(Self {
            census: crate::StorageCensus::allocate(slots).unwrap(),
            backing: TestDiskMemory::new(256 << 20, 4096),
            pause_next: AtomicBool::new(false),
            pause_skip: std::sync::atomic::AtomicUsize::new(0),
            fail_next: AtomicBool::new(false),
            fail_installed_bytes: AtomicU64::new(0),
            fail_installed_denials: std::sync::atomic::AtomicUsize::new(0),
            deny_bytes: AtomicU64::new(0),
            deny_installed_next: AtomicBool::new(false),
            deny_installed_bytes: AtomicU64::new(0),
            deny_installed_skip: std::sync::atomic::AtomicUsize::new(0),
            capacity_denials: std::sync::atomic::AtomicUsize::new(0),
            panic_next: AtomicBool::new(false),
            entered,
            resume: Mutex::new(release),
        });
        let provider: Arc<dyn NodeDiskMemoryAdmission> = owner.clone();
        owner.census.bind_provider(&provider).unwrap();
        (owner, observe, resume)
    }
    fn admit_installed(&self, bytes: u64) -> io::Result<()> {
        // Tests arm this only after queueing the real reader, or target the
        // exact required two-byte native table-tag output (cache uses admit).
        let target = bytes != 0 && self.deny_installed_bytes.load(Ordering::Acquire) == bytes;
        if self.deny_installed_next.swap(false, Ordering::AcqRel)
            || (target
                && self
                    .deny_installed_skip
                    .fetch_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                        left.checked_sub(1)
                    })
                    .is_err())
        {
            self.capacity_denials.fetch_add(1, Ordering::AcqRel);
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        if bytes != 0
            && self
                .fail_installed_bytes
                .compare_exchange(bytes, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            self.fail_installed_denials.fetch_add(1, Ordering::AcqRel);
            return Err(io::ErrorKind::Other.into());
        }
        if bytes != 0 && self.deny_bytes.load(Ordering::Acquire) == bytes {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        if self.panic_next.swap(false, Ordering::AcqRel) {
            panic!("reader output admission panic");
        }
        if self.fail_next.swap(false, Ordering::AcqRel) {
            return Err(io::ErrorKind::Other.into());
        }
        if self
            .pause_skip
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                left.checked_sub(1)
            })
            .is_err()
            && self.pause_next.swap(false, Ordering::AcqRel)
        {
            self.entered.send(()).unwrap();
            self.resume.lock().recv().unwrap();
        }
        Ok(())
    }
}
impl NodeDiskMemoryAdmission for PausedRegistrationMemory {
    fn storage_census(&self) -> &crate::StorageCensus {
        &self.census
    }
    fn reserve_installed(self: Arc<Self>, bytes: u64) -> io::Result<crate::DiskMemoryLease> {
        self.admit_installed(bytes)?;
        self.backing.clone().reserve_installed(bytes)
    }

    fn install_native_constructor(
        self: Arc<Self>,
        install: &mut crate::NativeConstructorInstall<'_>,
    ) -> std::io::Result<()> {
        let provider: Arc<dyn NodeDiskMemoryAdmission> = self.clone();
        let permit = install
            .try_begin_bind(provider)
            .map_err(|_| std::io::ErrorKind::InvalidInput)?;
        let requested_bytes = permit.request_bytes();
        if let Err(error) = self.admit_installed(requested_bytes) {
            return if error.kind() == io::ErrorKind::OutOfMemory {
                Err(permit.refuse_capacity(error))
            } else {
                Err(error)
            };
        }
        let bytes = crate::disk_memory::add(
            requested_bytes,
            crate::DiskMemoryLease::token_allocation_bytes::<crate::DiskMemoryLease>()?,
        )?;
        match self.backing.clone().reserve_installed(bytes) {
            Ok(token) => {
                permit.bind(token);
                Ok(())
            }
            Err(error) if error.kind() == std::io::ErrorKind::OutOfMemory => {
                Err(permit.refuse_capacity(error))
            }
            Err(error) => Err(error),
        }
    }

    fn quote_cache_memory(&self, bytes: u64) -> std::io::Result<kasumi_kv::CacheMemoryQuote> {
        crate::test_utils::cache_memory::disk_quote(self, bytes)
    }
    fn reserve_cache_memory(
        self: Arc<Self>,
        bytes: u64,
    ) -> std::io::Result<kasumi_kv::CacheMemoryLease> {
        crate::test_utils::cache_memory::disk_reserve(self, bytes)
    }
}
impl crate::test_utils::cache_memory::DiskProvider for PausedRegistrationMemory {
    fn backing(&self) -> Arc<dyn NodeDiskMemoryAdmission> {
        self.backing.clone()
    }
    fn admit(&self, bytes: u64) -> std::io::Result<()> {
        let _ = bytes;

        if bytes != 0 && self.deny_bytes.load(Ordering::Acquire) == bytes {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        if self.panic_next.swap(false, Ordering::AcqRel) {
            panic!("reader output admission panic");
        }
        if self.fail_next.swap(false, Ordering::AcqRel) {
            return Err(io::ErrorKind::Other.into());
        }
        if self
            .pause_skip
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                left.checked_sub(1)
            })
            .is_err()
            && self.pause_next.swap(false, Ordering::AcqRel)
        {
            self.entered.send(()).unwrap();
            self.resume.lock().recv().unwrap();
        }
        Ok(())
    }
}

#[test]
fn close_during_table_registration_returns_the_exact_cancelled_request() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("registration-race.kasumi");
    let (memory, entered, resume) = PausedRegistrationMemory::new();
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let opening = Arc::new(
        RegisteredNodeOpening::prepare(
            &path,
            ID,
            disk,
            NodeOpeningMode::Create,
            crate::test_utils::node_storage_config(),
        )
        .unwrap(),
    );
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    memory.pause_next.store(true, Ordering::Release);
    let queued = opening.clone();
    let worker = std::thread::spawn(move || queued.queue_node_tables());
    let observed = entered.recv_timeout(Duration::from_secs(5));
    let close = opening.close();
    let _ = resume.send(());
    let queued = worker.join().unwrap();
    observed.unwrap();
    assert_eq!(close.unwrap(), DatabaseOpenSettlement::Closed);
    let cancelled = queued.expect("registered child lost when close sealed admission");
    let child_id = cancelled.id();
    assert_eq!(cancelled.run(), NodeWriterPhase::Cancelled);
    assert!(matches!(
        cancelled.report().begin(),
        TerminalObservation::NotEntered
    ));
    assert_eq!(memory.storage_census().snapshot().writers, 1);
    let held = RegisteredNodeTables::retained(memory.clone(), child_id)
        .expect("exact cancelled child must remain addressable");
    assert_eq!(cancelled.retire(), StorageCensusDisposition::Retained);
    assert_eq!(held.id(), child_id);
    assert_eq!(held.run(), NodeWriterPhase::Cancelled);
    assert_eq!(held.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().writers, 0);
    assert!(matches!(
        opening.report().ready_publication(),
        TerminalObservation::NotEntered
    ));
    let opening = Arc::try_unwrap(opening).ok().unwrap();
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn close_during_read_registration_returns_the_exact_cancelled_request() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("read-registration-race.kasumi");
    let (memory, entered, resume) = PausedRegistrationMemory::new();
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let opening = Arc::new(
        RegisteredNodeOpening::prepare(
            &path,
            ID,
            disk,
            NodeOpeningMode::Create,
            crate::test_utils::node_storage_config(),
        )
        .unwrap(),
    );
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    opening.publish_ready_after_tables(&tables).unwrap();
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);

    // Skip the independent report reservation so close races the already
    // preclaimed reader owner, not a request that has yet to enter admission.
    memory.pause_skip.store(1, Ordering::Release);
    memory.pause_next.store(true, Ordering::Release);
    let queued = opening.clone();
    let worker = std::thread::spawn(move || queued.queue_read());
    let observed = entered.recv_timeout(Duration::from_secs(5));
    let close = opening.close();
    let _ = resume.send(());
    let queued = worker.join().unwrap();
    observed.unwrap();
    assert_eq!(close.unwrap(), DatabaseOpenSettlement::Closed);
    let cancelled = queued.expect("registered reader lost when close sealed admission");
    let child_id = cancelled.id();
    assert_eq!(cancelled.phase(), NodeReadPhase::Cancelled);
    assert_eq!(cancelled.begin(), NodeReadPhase::Cancelled);
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    let held = RegisteredNodeRead::retained(memory.clone(), child_id)
        .expect("exact cancelled reader must remain addressable");
    assert_eq!(cancelled.retire(), StorageCensusDisposition::Retained);
    assert_eq!(held.id(), child_id);
    assert_eq!(held.begin(), NodeReadPhase::Cancelled);
    assert_eq!(held.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    let opening = Arc::try_unwrap(opening).ok().unwrap();
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn ready_publication_requires_the_exact_committed_disposed_tables_request_once() {
    let first_directory = private_tempdir().unwrap();
    let second_directory = private_tempdir().unwrap();
    let first_path = first_directory.path().join("first.kasumi");
    let second_path = second_directory.path().join("second.kasumi");
    let first_memory = TestDiskMemory::new(256 << 20, 4096);
    let second_memory = TestDiskMemory::new(256 << 20, 4096);
    let first = RegisteredNodeOpening::prepare(
        &first_path,
        ID,
        disk(&first_path, &first_memory),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let second = RegisteredNodeOpening::prepare(
        &second_path,
        ID,
        disk(&second_path, &second_memory),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(first.open(), NodeOpeningPhase::Open);
    assert_eq!(second.open(), NodeOpeningPhase::Open);
    let tables = first.queue_node_tables().unwrap();
    assert!(first.queue_node_tables().is_err());
    assert!(first.publish_ready_after_tables(&tables).is_err());
    assert_eq!(header_state(&first_path), 1);
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    assert!(second.publish_ready_after_tables(&tables).is_err());
    assert_eq!(header_state(&second_path), 1);
    assert!(matches!(
        first.report().ready_publication(),
        TerminalObservation::NotEntered
    ));
    first.publish_ready_after_tables(&tables).unwrap();
    assert_eq!(header_state(&first_path), 2);
    assert!(matches!(
        first.report().ready_publication(),
        TerminalObservation::Returned(Ok(()))
    ));
    assert!(first.publish_ready_after_tables(&tables).is_err());
    assert_eq!(first.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);
    assert_eq!(first.retire(), StorageCensusDisposition::Retired);
    assert_eq!(second.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(second.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn aborted_table_body_is_not_a_ready_publication_proof() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("aborted.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk(&path, &memory),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    {
        let state = opening.registration.owner().state.lock();
        let tx = state.engine.database().unwrap().begin_write().unwrap();
        tx.open_table(kasumi_kv::TableDefinition::<u64, u64>::new(
            "wrapped_keys_v1",
        ))
        .unwrap();
        tx.commit().unwrap();
    }
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    assert_eq!(
        tables.report().terminal().unwrap().operation(),
        Some(kasumi_kv::WriteTerminalOperation::Abort)
    );
    assert!(opening.publish_ready_after_tables(&tables).is_err());
    assert!(matches!(
        opening.report().ready_publication(),
        TerminalObservation::NotEntered
    ));
    assert_eq!(header_state(&path), 1);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

// A failed physical owner must keep both its descriptor and its directory
// available for the installed census to inspect after this test facade ends.
static FAILED_READY_DIRECTORY: std::sync::Mutex<Option<tempfile::TempDir>> =
    std::sync::Mutex::new(None);
#[test]
fn failed_ready_attempt_is_one_shot_and_keeps_the_original_registered_owner() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("failed-ready.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    FAILED_READY_DIRECTORY.lock().unwrap().replace(directory);
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    disk.fail();
    assert!(opening.publish_ready_after_tables(&tables).is_err());
    let original = {
        let report = opening.report();
        let TerminalObservation::Returned(Err(error)) = report.ready_publication() else {
            panic!("expected original Ready failure");
        };
        std::ptr::from_ref(error)
    };
    assert_eq!(header_state(&path), 1);
    assert!(opening.publish_ready_after_tables(&tables).is_err());
    let id = opening.id();
    drop(tables);
    drop(opening);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    let retained = RegisteredNodeOpening::retained(memory.clone(), id).unwrap();
    let report = retained.report();
    let TerminalObservation::Returned(Err(error)) = report.ready_publication() else {
        panic!("original Ready failure lost");
    };
    assert_eq!(std::ptr::from_ref(error), original);
    assert_eq!(memory.storage_census().snapshot().databases, 1);
}

#[test]
fn registered_opening_exists_before_actual_creation_and_abandoned_prepare_has_no_file_effect() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("prepared.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let baseline = memory.snapshot();
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let id = opening.id();
    assert!(!path.exists());
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    assert!(memory.snapshot().used_bytes > baseline.used_bytes);
    assert!(matches!(
        opening.report().acquisition(),
        TerminalObservation::NotEntered
    ));
    drop(opening);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retired
    );
    assert!(!path.exists());
    assert_eq!(memory.storage_census().snapshot().databases, 0);
    assert_eq!(memory.snapshot().used_bytes, baseline.used_bytes);
}

#[test]
fn registered_node_tables_retains_actual_transaction_and_reports_through_physical_close() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("initialized.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    assert!(path.exists());
    assert!(matches!(
        opening.report().opening_outer(),
        TerminalObservation::Returned(Ok(()))
    ));
    let writer = opening.queue_node_tables().unwrap();
    assert_eq!(memory.storage_census().snapshot().writers, 1);
    assert!(matches!(
        writer.report().begin(),
        TerminalObservation::NotEntered
    ));
    assert_eq!(writer.run(), NodeWriterPhase::Finished);
    {
        let report = writer.report();
        assert!(matches!(
            report.begin(),
            TerminalObservation::Returned(Ok(()))
        ));
        assert!(matches!(
            report.body(),
            TerminalObservation::Returned(Ok(()))
        ));
        assert!(matches!(
            report.outer(),
            TerminalObservation::Returned(Ok(()))
        ));
        let terminal = report.terminal().unwrap();
        assert_eq!(
            terminal.operation(),
            Some(kasumi_kv::WriteTerminalOperation::Commit)
        );
        assert!(terminal.disposal_complete());
        assert!(matches!(
            terminal.terminal(),
            TerminalObservation::Returned(Ok(()))
        ));
    }
    {
        let state = opening.registration.owner().state.lock();
        let read = state.engine.database().unwrap().begin_read().unwrap();
        read.open_table(crate::CATALOG).unwrap();
        read.open_table(crate::RECORDS).unwrap();
    }
    let id = opening.id();
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    {
        let report = opening.report();
        assert_eq!(
            report.engine().settlement(),
            DatabaseOpenSettlement::Disposed
        );
        assert!(report.engine().disposal().complete());
    }
    // The returned report's real request owner remains charged after physical
    // close. Only its own actual disposal can remove the writer cell.
    assert_eq!(memory.storage_census().snapshot().writers, 1);
    assert!(writer.report().terminal().unwrap().disposal_complete());
    assert_eq!(writer.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn explicit_close_waits_for_the_actual_reader_then_retries_without_consuming_the_facade() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("reader-close.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let reader = {
        let state = opening.registration.owner().state.lock();
        state.engine.database().unwrap().begin_read().unwrap()
    };
    assert_eq!(
        opening.close().unwrap(),
        DatabaseOpenSettlement::WaitingForTransactions
    );
    assert_eq!(opening.report().state.phase, NodeOpeningPhase::Closing);
    assert!(opening.queue_node_tables().is_err());
    assert_eq!(
        opening.close().unwrap(),
        DatabaseOpenSettlement::WaitingForTransactions
    );
    drop(reader);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(
        opening.report().engine().settlement(),
        DatabaseOpenSettlement::Closed
    );
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn explicit_close_seals_admission_without_waiting_for_a_held_report() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("held-report-close.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let report = opening.report();
    assert_eq!(
        opening.close().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(report);
    assert!(opening.queue_node_tables().is_err());
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn actual_queued_worker_keeps_request_without_blocking_close_and_cancels_after_seal() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("queued.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let writer = opening.queue_node_tables().unwrap();
    let id = writer.id();
    let queued = RegisteredNodeTables {
        registration: writer.registration.clone(),
    };
    let paused = HeldQueue::start(&opening, queued);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !writer.registration.owner().state.is_locked() {
        assert!(
            Instant::now() < deadline,
            "worker never reached serial queue"
        );
        std::thread::yield_now();
    }
    let started = Instant::now();
    assert_eq!(
        memory.storage_census().drain_owner(opening.id()),
        StorageCensusDisposition::Retained
    );
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "close waited for queued writer"
    );
    assert_eq!(memory.storage_census().snapshot().writers, 1);
    assert_eq!(paused.finish(), NodeWriterPhase::Cancelled);
    assert!(matches!(
        writer.report().begin(),
        TerminalObservation::NotEntered
    ));
    drop(writer);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retired
    );
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn actual_body_error_is_retained_before_abort_and_disposal_without_replay() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("body-error.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    {
        // Produce a real incompatible table with the ordinary engine. The
        // NodeTables adapter below takes its actual TableError and abort path.
        let state = opening.registration.owner().state.lock();
        let tx = state.engine.database().unwrap().begin_write().unwrap();
        tx.open_table(kasumi_kv::TableDefinition::<u64, u64>::new(
            "wrapped_keys_v1",
        ))
        .unwrap();
        tx.commit().unwrap();
    }
    let writer = opening.queue_node_tables().unwrap();
    assert_eq!(writer.run(), NodeWriterPhase::Finished);
    let address = {
        let report = writer.report();
        let TerminalObservation::Returned(Err(NodeTablesBodyError::Catalog(error))) = report.body()
        else {
            panic!("expected actual catalog error");
        };
        assert!(report.terminal().unwrap().disposal_complete());
        assert_eq!(
            report.terminal().unwrap().operation(),
            Some(kasumi_kv::WriteTerminalOperation::Abort)
        );
        std::ptr::from_ref(error)
    };
    assert_eq!(writer.run(), NodeWriterPhase::Finished);
    memory.storage_census().drain_owner(opening.id());
    {
        let report = writer.report();
        let TerminalObservation::Returned(Err(NodeTablesBodyError::Catalog(error))) = report.body()
        else {
            panic!("original body error lost");
        };
        assert_eq!(std::ptr::from_ref(error), address);
    }
    assert_eq!(writer.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

// An uncertain transaction is deliberately retained by the exact provider's
// fixed census. Keep fixture path custody too, rather than unlinking under it.
static UNCERTAIN_DIRECTORIES: std::sync::Mutex<[Option<tempfile::TempDir>; 2]> =
    std::sync::Mutex::new([None, None]);
#[test]
fn real_commit_and_abort_failures_keep_actual_request_after_all_facades_cancel() {
    for (index, body_error) in [false, true].into_iter().enumerate() {
        let directory = private_tempdir().unwrap();
        let path = directory.path().join("terminal-failure.kasumi");
        let memory = TestDiskMemory::new(256 << 20, 4096);
        let disk = disk(&path, &memory);
        let opening = RegisteredNodeOpening::prepare(
            &path,
            ID,
            disk,
            NodeOpeningMode::Create,
            crate::test_utils::node_storage_config(),
        )
        .unwrap();
        UNCERTAIN_DIRECTORIES.lock().unwrap()[index] = Some(directory);
        assert_eq!(opening.open(), NodeOpeningPhase::Open);
        if body_error {
            let state = opening.registration.owner().state.lock();
            let tx = state.engine.database().unwrap().begin_write().unwrap();
            tx.open_table(kasumi_kv::TableDefinition::<u64, u64>::new(
                "wrapped_keys_v1",
            ))
            .unwrap();
            tx.commit().unwrap();
        }
        let writer = opening.queue_node_tables().unwrap();
        writer
            .registration
            .owner()
            .state
            .lock()
            .fail_owner_before_terminal = true;
        let id = writer.id();
        assert_eq!(writer.run(), NodeWriterPhase::Disposal);
        let (original, transaction) = {
            let report = writer.report();
            let terminal = report.terminal().unwrap();
            assert_eq!(
                terminal.operation(),
                Some(if body_error {
                    kasumi_kv::WriteTerminalOperation::Abort
                } else {
                    kasumi_kv::WriteTerminalOperation::Commit
                })
            );
            assert_eq!(
                terminal.settlement(),
                kasumi_kv::WriteTerminalSettlement::Retained
            );
            assert!(!terminal.disposal_complete());
            let TerminalObservation::Returned(Err(error)) = terminal.terminal() else {
                panic!("expected actual terminal refusal");
            };
            (
                std::ptr::from_ref(error),
                std::ptr::from_ref(report.state.transaction.as_ref().unwrap()),
            )
        };
        drop(writer);
        drop(opening);
        let held = memory.snapshot();
        let snapshot = memory.storage_census().drain().unwrap();
        assert_eq!(snapshot.databases, 1);
        assert_eq!(snapshot.writers, 1);
        assert_eq!(memory.snapshot(), held);
        let retained = RegisteredNodeTables::retained(memory.clone(), id).unwrap();
        {
            let report = retained.report();
            let terminal = report.terminal().unwrap();
            let TerminalObservation::Returned(Err(error)) = terminal.terminal() else {
                panic!("original terminal failure lost");
            };
            assert_eq!(std::ptr::from_ref(error), original);
            assert_eq!(
                std::ptr::from_ref(report.state.transaction.as_ref().unwrap()),
                transaction
            );
            assert!(!terminal.disposal_complete());
        }
        assert_eq!(retained.retire(), StorageCensusDisposition::Retained);
        let raw = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path.join(kasumi_kv::ROOT_FILE_NAME))
            .unwrap();
        use std::os::fd::AsRawFd;
        // SAFETY: the owned descriptor is live, and nonblocking flock does not
        // mutate its bytes or transfer ownership of the descriptor.
        assert_eq!(
            unsafe { libc::flock(raw.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
            -1
        );
        assert_eq!(io::Error::last_os_error().kind(), io::ErrorKind::WouldBlock);
    }
}

#[test]
fn abandoned_failed_open_keeps_original_after_positive_close_until_explicit_report_release() {
    use std::os::unix::fs::OpenOptionsExt;
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("invalid-envelope.kasumi");
    drop(
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .unwrap(),
    );
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Existing,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::FileAcquisition);
    let original = {
        let report = opening.report();
        let TerminalObservation::Returned(Err(error)) = report.acquisition() else {
            panic!("expected actual envelope rejection");
        };
        std::ptr::from_ref(error)
    };
    let id = opening.id();
    drop(opening);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    let retained = RegisteredNodeOpening::retained(memory.clone(), id).unwrap();
    {
        let report = retained.report();
        assert_eq!(
            report.engine().settlement(),
            DatabaseOpenSettlement::Disposed
        );
        assert!(report.engine().disposal().complete());
        let TerminalObservation::Returned(Err(error)) = report.acquisition() else {
            panic!("original acquisition error lost");
        };
        assert_eq!(std::ptr::from_ref(error), original);
    }
    assert_eq!(retained.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[test]
fn a_new_close_error_is_not_relinquished_by_the_call_that_first_starts_close() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("new-close-error.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let id = opening.id();
    let actual = std::ptr::from_ref(opening.registration.owner());
    let file_owner = {
        let state = opening.registration.owner().state.lock();
        assert!(!state.outcomes_released);
        state
            .file
            .physical()
            .unwrap()
            .retained_file_custody()
            .unwrap()
            .0
    };
    let physical = group_image(&path);
    let admitted = disk.snapshot();
    // Starting close may produce both a shutdown error and a failed backend
    // outcome. The explicit call keeps both originals in the same owner and
    // neither this call nor a later retirement can preauthorize their release.
    disk.fail();
    assert_eq!(
        opening.close().unwrap(),
        DatabaseOpenSettlement::DrainedWithFailure
    );
    assert_eq!(
        opening.close().unwrap(),
        DatabaseOpenSettlement::DrainedWithFailure
    );
    assert_eq!(opening.retire(), StorageCensusDisposition::Retained);
    let retained = RegisteredNodeOpening::retained(memory.clone(), id).unwrap();
    assert_eq!(std::ptr::from_ref(retained.registration.owner()), actual);
    let (original, backend, native) = {
        let report = retained.report();
        assert!(
            !report.state.outcomes_released,
            "first close must invalidate relinquishment before producing either error"
        );
        let engine = report.engine();
        assert_eq!(
            engine.settlement(),
            DatabaseOpenSettlement::DrainedWithFailure
        );
        let close = engine.database_close().unwrap();
        let TerminalObservation::Returned(Err(shutdown)) = close.shutdown() else {
            panic!("new original shutdown failure absent");
        };
        let TerminalObservation::Returned(Err(backend)) = close.backend() else {
            panic!("failed file owner must not produce positive backend close");
        };
        let (owner, native) = report
            .state
            .file
            .physical()
            .unwrap()
            .retained_file_custody()
            .unwrap();
        assert_eq!(owner, file_owner);
        assert!(
            native.is_some(),
            "original file-owner error must remain retained"
        );
        (
            std::ptr::from_ref(shutdown),
            std::ptr::from_ref(backend),
            native,
        )
    };
    assert_eq!(disk.snapshot().open_files, admitted.open_files);
    assert_eq!(disk.snapshot().charged_bytes, admitted.charged_bytes);
    assert_eq!(disk.snapshot().pending_bytes, admitted.pending_bytes);
    assert_eq!(disk.snapshot().phase, crate::NodeDiskPhase::Failed);
    assert!(
        disk.reconcile(&crate::CensusCancellation::default())
            .is_err()
    );
    drop(retained);
    let charged = memory.snapshot();
    for _ in 0..2 {
        assert_eq!(
            memory.storage_census().drain_owner(id),
            StorageCensusDisposition::Retained
        );
        assert_eq!(memory.snapshot(), charged);
        let observed = RegisteredNodeOpening::retained(memory.clone(), id).unwrap();
        assert_eq!(std::ptr::from_ref(observed.registration.owner()), actual);
        assert!(observed.queue_node_tables().is_err());
        {
            let report = observed.report();
            assert!(!report.state.outcomes_released);
            let engine = report.engine();
            assert_eq!(
                engine.settlement(),
                DatabaseOpenSettlement::DrainedWithFailure
            );
            let close = engine.database_close().unwrap();
            let TerminalObservation::Returned(Err(error)) = close.shutdown() else {
                panic!("close original was erased");
            };
            assert_eq!(std::ptr::from_ref(error), original);
            let TerminalObservation::Returned(Err(error)) = close.backend() else {
                panic!("backend close original was erased");
            };
            assert_eq!(std::ptr::from_ref(error), backend);
            assert_eq!(
                report
                    .state
                    .file
                    .physical()
                    .unwrap()
                    .retained_file_custody(),
                Some((file_owner, native))
            );
            assert!(
                report
                    .state
                    .file
                    .physical()
                    .unwrap()
                    .len(kasumi_kv::GroupFile::segment(1))
                    .is_err()
            );
        }
        // Inspecting/relinquishing reports is not proof that the retained
        // physical owner and its error custody have retired.
        assert_eq!(observed.retire(), StorageCensusDisposition::Retained);
        let still_retained = RegisteredNodeOpening::retained(memory.clone(), id).unwrap();
        assert!(
            !still_retained
                .registration
                .owner()
                .state
                .lock()
                .outcomes_released,
            "an unresolved close cannot preserve a blanket future acknowledgement"
        );
        drop(still_retained);
        assert_eq!(memory.snapshot(), charged);
        assert_eq!(disk.snapshot().open_files, admitted.open_files);
        assert_eq!(disk.snapshot().charged_bytes, admitted.charged_bytes);
        assert_eq!(disk.snapshot().pending_bytes, admitted.pending_bytes);
        assert!(
            disk.reconcile(&crate::CensusCancellation::default())
                .is_err()
        );
        let (root, relative) = disk.binding(&path).unwrap();
        assert!(disk.open_file(root, relative).is_err());
        assert_eq!(group_image(&path), physical);
    }
    // Ordinary retirement never acknowledges the failed-close generation.
    // Without explicit recovery the installed owner remains after all facades
    // disappear, even though native closure is now separately proved.
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    assert_eq!(memory.storage_census().snapshot().writers, 0);
    assert_eq!(disk.snapshot().open_files, admitted.open_files);
    assert_eq!(disk.snapshot().phase, crate::NodeDiskPhase::Failed);
}

#[test]
fn queued_relinquishment_seals_the_request_before_another_facade_can_run() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("sealed-queue.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let first = opening.queue_node_tables().unwrap();
    let second = RegisteredNodeTables::retained(memory.clone(), first.id()).unwrap();
    assert_eq!(first.retire(), StorageCensusDisposition::Retained);
    assert_eq!(second.run(), NodeWriterPhase::Cancelled);
    assert!(matches!(
        second.report().begin(),
        TerminalObservation::NotEntered
    ));
    assert!(second.report().terminal().is_none());
    assert_eq!(second.retire(), StorageCensusDisposition::Retired);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn busy_worker_cannot_acknowledge_the_body_error_that_it_has_not_produced_yet() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("busy-report-release.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    {
        let state = opening.registration.owner().state.lock();
        let tx = state.engine.database().unwrap().begin_write().unwrap();
        tx.open_table(kasumi_kv::TableDefinition::<u64, u64>::new(
            "wrapped_keys_v1",
        ))
        .unwrap();
        tx.commit().unwrap();
    }
    let first = opening.queue_node_tables().unwrap();
    let id = first.id();
    let observer = RegisteredNodeTables::retained(memory.clone(), id).unwrap();
    let queued = RegisteredNodeTables::retained(memory.clone(), id).unwrap();
    let paused = HeldQueue::start(&opening, queued);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !observer.registration.owner().state.is_locked() {
        assert!(
            Instant::now() < deadline,
            "worker did not enter the real serial queue"
        );
        std::thread::yield_now();
    }
    let started = Instant::now();
    assert_eq!(first.retire(), StorageCensusDisposition::Retained);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "relinquishment waited for an active worker"
    );
    assert_eq!(paused.finish(), NodeWriterPhase::Finished);
    let original = {
        let report = observer.report();
        let TerminalObservation::Returned(Err(NodeTablesBodyError::Catalog(error))) = report.body()
        else {
            panic!("actual body failure absent");
        };
        assert!(report.terminal().unwrap().disposal_complete());
        std::ptr::from_ref(error)
    };
    drop(observer);
    drop(opening);
    let snapshot = memory.storage_census().drain().unwrap();
    assert_eq!(snapshot.writers, 1);
    let retained = RegisteredNodeTables::retained(memory.clone(), id).unwrap();
    {
        let report = retained.report();
        let TerminalObservation::Returned(Err(NodeTablesBodyError::Catalog(error))) = report.body()
        else {
            panic!("unacknowledged original lost");
        };
        assert_eq!(std::ptr::from_ref(error), original);
    }
    assert_eq!(retained.retire(), StorageCensusDisposition::Retired);
    let final_snapshot = memory.storage_census().drain().unwrap();
    assert_eq!(final_snapshot.writers, 0);
    assert_eq!(final_snapshot.databases, 0);
}

#[test]
fn explicit_failed_close_requires_original_acknowledgement_then_accepted_disk_census_before_retirement()
 {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("explicit-failed-recovery.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    assert!(
        opening
            .report()
            .acknowledge_failed_close(|_| panic!("no outcome exists"))
            .is_err()
    );
    let id = opening.id();
    let physical = group_image(&path);
    let file_count = disk.snapshot().open_files;
    disk.fail();
    assert_eq!(opening.retire(), StorageCensusDisposition::Retained);
    let retained = RegisteredNodeOpening::retained(memory.clone(), id).unwrap();
    let (shutdown, backend, original_native, acknowledgement) = {
        let report = retained.report();
        let engine = report.engine();
        let close = engine.database_close().unwrap();
        let TerminalObservation::Returned(Err(shutdown)) = close.shutdown() else {
            panic!("shutdown error absent")
        };
        let TerminalObservation::Returned(Err(backend)) = close.backend() else {
            panic!("backend error absent")
        };
        let (_, native) = report
            .state
            .file
            .physical()
            .unwrap()
            .retained_file_custody()
            .unwrap();
        let mut seen = None;
        let mut error_count = 0;
        let (ack, allocations) = crate::allocation_tests::measure(|| {
            report.acknowledge_failed_close(|error| {
                seen.get_or_insert(std::ptr::from_ref(error) as usize);
                error_count += 1;
            })
        });
        let ack = ack.unwrap();
        assert_eq!(allocations, 0);
        assert_eq!(seen, native);
        assert_eq!(error_count, file_count);
        assert!(!report.state.outcomes_released);
        (
            std::ptr::from_ref(shutdown),
            std::ptr::from_ref(backend),
            native,
            ack,
        )
    };
    assert!(original_native.is_some());
    let before_transfer = disk.snapshot();
    let (recovery, allocations) =
        crate::allocation_tests::measure(|| retained.recover_failed_close(acknowledgement));
    assert_eq!(recovery.unwrap(), FailedOpeningRecovery::AwaitingDiskCensus);
    assert_eq!(allocations, 0);
    assert_eq!(disk.snapshot().charged_bytes, before_transfer.charged_bytes);
    assert_eq!(disk.snapshot().open_files, file_count);
    {
        let report = retained.report();
        assert_eq!(
            report.engine().settlement(),
            DatabaseOpenSettlement::FailedDisposed
        );
        let engine = report.engine();
        let close = engine.database_close().unwrap();
        let TerminalObservation::Returned(Err(error)) = close.shutdown() else {
            panic!("original shutdown lost")
        };
        assert_eq!(std::ptr::from_ref(error), shutdown);
        let TerminalObservation::Returned(Err(error)) = close.backend() else {
            panic!("original backend lost")
        };
        assert_eq!(std::ptr::from_ref(error), backend);
        assert!(report.acknowledge_failed_close(|_| ()).is_err());
        assert!(
            report
                .state
                .file
                .physical()
                .unwrap()
                .failed_close_witness()
                .is_err()
        );
    }
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    let cancelled = crate::CensusCancellation::default();
    cancelled.cancel();
    assert!(disk.reconcile(&cancelled).is_err());
    assert_eq!(disk.snapshot().open_files, file_count);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    assert_eq!(group_image(&path), physical);
    disk.reconcile(&crate::CensusCancellation::default())
        .unwrap();
    assert_eq!(disk.snapshot().open_files, 0);
    assert_eq!(disk.snapshot().charged_bytes, before_transfer.charged_bytes);
    assert_eq!(disk.snapshot().phase, crate::NodeDiskPhase::Open);
    // The accepted native/namespace census does not erase higher-level errors.
    // The actual facade still prevents StorageCensus from dropping their owner.
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    {
        let report = retained.report();
        let engine = report.engine();
        let close = engine.database_close().unwrap();
        let TerminalObservation::Returned(Err(error)) = close.backend() else {
            panic!("error released before final facade")
        };
        assert_eq!(std::ptr::from_ref(error), backend);
    }
    assert_eq!(retained.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
    assert_eq!(group_image(&path), physical);
}

#[test]
fn failed_acknowledgement_cannot_cross_memory_cores_with_same_census_slot_indices() {
    let first_dir = private_tempdir().unwrap();
    let second_dir = private_tempdir().unwrap();
    let first_path = first_dir.path().join("first.kasumi");
    let second_path = second_dir.path().join("second.kasumi");
    let first_memory = TestDiskMemory::new(256 << 20, 4096);
    let second_memory = TestDiskMemory::new(256 << 20, 4096);
    let first_disk = disk(&first_path, &first_memory);
    let second_disk = disk(&second_path, &second_memory);
    let first = RegisteredNodeOpening::prepare(
        &first_path,
        ID,
        first_disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let second = RegisteredNodeOpening::prepare(
        &second_path,
        ID,
        second_disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(first.open(), NodeOpeningPhase::Open);
    assert_eq!(second.open(), NodeOpeningPhase::Open);
    // Both real owners occupy the same slot position in their own census;
    // process-wide generations keep their public identities distinct.
    assert_eq!(first_memory.storage_census().owner_at(0), Some(first.id()));
    assert_eq!(
        second_memory.storage_census().owner_at(0),
        Some(second.id())
    );
    assert_ne!(first.id(), second.id());
    first_disk.fail();
    second_disk.fail();
    let first_id = first.id();
    let second_id = second.id();
    assert_eq!(first.retire(), StorageCensusDisposition::Retained);
    assert_eq!(second.retire(), StorageCensusDisposition::Retained);
    let first = RegisteredNodeOpening::retained(first_memory.clone(), first_id).unwrap();
    let second = RegisteredNodeOpening::retained(second_memory.clone(), second_id).unwrap();
    let wrong = first.report().acknowledge_failed_close(|_| ()).unwrap();
    let second_custody = second
        .report()
        .state
        .file
        .physical()
        .unwrap()
        .retained_file_custody();
    assert_eq!(
        second.recover_failed_close(wrong).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(
        second.report().engine().settlement(),
        DatabaseOpenSettlement::DrainedWithFailure
    );
    assert_eq!(
        second
            .report()
            .state
            .file
            .physical()
            .unwrap()
            .retained_file_custody(),
        second_custody
    );
    for (opening, disk, memory) in [
        (first, first_disk, first_memory),
        (second, second_disk, second_memory),
    ] {
        let acknowledgement = opening.report().acknowledge_failed_close(|_| ()).unwrap();
        assert_eq!(
            opening.recover_failed_close(acknowledgement).unwrap(),
            FailedOpeningRecovery::AwaitingDiskCensus
        );
        disk.reconcile(&crate::CensusCancellation::default())
            .unwrap();
        assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
        assert_eq!(memory.storage_census().snapshot().databases, 0);
    }
}

#[test]
fn disposed_failed_owner_resumes_after_actual_transfer_contention_without_replaying_disposal() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("transfer-contention.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let id = opening.id();
    disk.fail();
    assert_eq!(opening.retire(), StorageCensusDisposition::Retained);
    let retained = RegisteredNodeOpening::retained(memory.clone(), id).unwrap();
    let acknowledgement = retained.report().acknowledge_failed_close(|_| ()).unwrap();
    let physical_owner = retained
        .report()
        .state
        .file
        .physical()
        .unwrap()
        .retained_file_custody();
    let (start_send, start_receive) = std::sync::mpsc::sync_channel(0);
    let (ready_send, ready_receive) = std::sync::mpsc::sync_channel(0);
    let (release_send, release_receive) = std::sync::mpsc::sync_channel(0);
    std::thread::scope(|scope| {
        let holder_disk = disk.clone();
        let holder = scope.spawn(move || {
            start_receive.recv().unwrap();
            holder_disk.with_state_locked_for_test(|| {
                ready_send.send(()).unwrap();
                let _ = release_receive.recv();
            });
        });
        retained
            .registration
            .owner()
            .state
            .lock()
            .after_failed_disposal = Some(Box::new(move || {
            start_send.send(()).unwrap();
            ready_receive.recv().unwrap();
        }));
        assert_eq!(
            retained.recover_failed_close(acknowledgement).unwrap(),
            FailedOpeningRecovery::PendingTransfer
        );
        let originals = {
            let report = retained.report();
            assert_eq!(
                report.engine().settlement(),
                DatabaseOpenSettlement::FailedDisposed
            );
            assert!(matches!(
                report.engine().failed_disposal(),
                TerminalObservation::Returned(Ok(()))
            ));
            let engine = report.engine();
            let close = engine.database_close().unwrap();
            let TerminalObservation::Returned(Err(shutdown)) = close.shutdown() else {
                panic!("shutdown original missing")
            };
            let TerminalObservation::Returned(Err(backend)) = close.backend() else {
                panic!("backend original missing")
            };
            assert!(!report.state.outcomes_released);
            assert!(report.state.pending_transfer.is_some());
            (std::ptr::from_ref(shutdown), std::ptr::from_ref(backend))
        };
        assert_eq!(
            retained.resume_failed_recovery().unwrap(),
            FailedOpeningRecovery::PendingTransfer
        );
        assert_eq!(
            memory.storage_census().drain_owner(id),
            StorageCensusDisposition::Retained
        );
        release_send.send(()).unwrap();
        holder.join().unwrap();
        assert_eq!(
            retained
                .report()
                .state
                .file
                .physical()
                .unwrap()
                .retained_file_custody(),
            physical_owner
        );
        assert_eq!(
            retained.resume_failed_recovery().unwrap(),
            FailedOpeningRecovery::AwaitingDiskCensus
        );
        let report = retained.report();
        let engine = report.engine();
        let close = engine.database_close().unwrap();
        let TerminalObservation::Returned(Err(shutdown)) = close.shutdown() else {
            panic!("shutdown original changed")
        };
        let TerminalObservation::Returned(Err(backend)) = close.backend() else {
            panic!("backend original changed")
        };
        assert_eq!(
            (std::ptr::from_ref(shutdown), std::ptr::from_ref(backend)),
            originals
        );
        assert!(matches!(
            engine.failed_disposal(),
            TerminalObservation::Returned(Ok(()))
        ));
    });
    disk.reconcile(&crate::CensusCancellation::default())
        .unwrap();
    assert_eq!(retained.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[test]
fn unknown_native_opening_close_vetoes_acknowledgement_and_never_retries_the_handle() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("unknown-native-close.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    let id = opening.id();
    let physical = group_image(&path);
    let file_count = disk.snapshot().open_files;
    // Fence shutdown first so the injected close belongs to backend retirement,
    // rather than a preceding temporary verification walk.
    disk.fail();
    crate::NodeDiskFile::fail_next_native_close(libc::EIO);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retained);
    let attempts = crate::NodeDiskFile::native_close_attempts();
    let retained = RegisteredNodeOpening::retained(memory.clone(), id).unwrap();
    let (backend, native_owner) = {
        let report = retained.report();
        let engine = report.engine();
        assert_eq!(engine.settlement(), DatabaseOpenSettlement::Retained);
        assert_eq!(
            engine.native_disposition(),
            kasumi_kv::BackendNativeDisposition::Retained
        );
        let close = engine.database_close().unwrap();
        let TerminalObservation::Returned(Err(error)) = close.backend() else {
            panic!("original native close error absent")
        };
        assert!(
            report
                .acknowledge_failed_close(|_| panic!("unknown close cannot be acknowledged"))
                .is_err()
        );
        (
            std::ptr::from_ref(error),
            report
                .state
                .file
                .physical()
                .unwrap()
                .retained_file_custody(),
        )
    };
    let charged = disk.snapshot().charged_bytes;
    for _ in 0..2 {
        assert!(retained.resume_failed_recovery().is_err());
        assert_eq!(
            memory.storage_census().drain_owner(id),
            StorageCensusDisposition::Retained
        );
        assert!(
            disk.reconcile(&crate::CensusCancellation::default())
                .is_err()
        );
        let report = retained.report();
        let engine = report.engine();
        let close = engine.database_close().unwrap();
        let TerminalObservation::Returned(Err(error)) = close.backend() else {
            panic!("original error erased")
        };
        assert_eq!(std::ptr::from_ref(error), backend);
        assert_eq!(
            report
                .state
                .file
                .physical()
                .unwrap()
                .retained_file_custody(),
            native_owner
        );
        assert!(matches!(
            engine.failed_disposal(),
            TerminalObservation::NotEntered
        ));
        assert!(!report.state.outcomes_released);
        assert_eq!(crate::NodeDiskFile::native_close_attempts(), attempts);
        assert_eq!(disk.snapshot().charged_bytes, charged);
        assert_eq!(group_image(&path), physical);
    }
    drop(retained);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    assert_eq!(disk.snapshot().open_files, file_count);
    assert_eq!(crate::NodeDiskFile::native_close_attempts(), attempts);
}

#[test]
fn private_opening_arc_is_admitted_before_any_prepared_owner_allocation() {
    use crate::disk_memory::{add, allocation, arc};
    const MAX_BYTES: u64 = 256 << 20;
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("proxy-admission.kasumi");
    let memory = TestDiskMemory::new(MAX_BYTES, 4096);
    let disk = disk(&path, &memory);
    let baseline = memory.snapshot();
    let former_backing = add(
        arc::<DatabaseOwner>().unwrap(),
        add(
            NodeSegmentGroup::prepared_backing_bytes(
                &path,
                crate::test_utils::node_storage_config().cached_files,
            )
            .unwrap(),
            allocation::<Arc<NodeSegmentGroup>>(1).unwrap(),
        )
        .unwrap(),
    )
    .unwrap();
    let former_charge = TestDiskMemory::required_reservation_bytes(former_backing).unwrap();
    let layout = kasumi_kv::Builder::retained_opening_allocation_layout().unwrap();
    let proxy_charge = allocation::<u8>(u64::try_from(layout.size()).unwrap()).unwrap();
    let complete_charge =
        TestDiskMemory::required_reservation_bytes(add(former_backing, proxy_charge).unwrap())
            .unwrap();
    assert!(complete_charge > former_charge);
    let fill_charge = MAX_BYTES - baseline.bookkeeping_bytes - baseline.used_bytes - former_charge;
    let held = memory
        .clone()
        .reserve_installed(fill_charge - TestDiskMemory::required_reservation_bytes(0).unwrap())
        .unwrap();
    let full = memory.snapshot();
    let (denied, allocations) = crate::allocation_tests::measure(|| {
        RegisteredNodeOpening::prepare(
            &path,
            ID,
            disk.clone(),
            NodeOpeningMode::Create,
            crate::test_utils::node_storage_config(),
        )
    });
    let denied = denied
        .err()
        .expect("complete opening backing must be denied");
    assert!(denied.is_capacity_denied());
    denied.with_report(|report| {
        let report = report.expect("preclaimed constructor keeps the original refusal");
        assert!(matches!(
            report.provider(),
            TerminalObservation::Returned(Err(original))
                if original.kind() == io::ErrorKind::OutOfMemory
        ));
        assert!(matches!(
            report.construction(),
            TerminalObservation::NotEntered
        ));
        assert!(!report.has_lease());
        assert!(!report.has_payload());
    });
    assert_eq!(
        allocations, 0,
        "denial precedes group, path, slots, backend and proxy allocations"
    );
    assert_eq!(memory.snapshot().used_bytes, full.used_bytes);
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    assert_eq!(denied.cleanup(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
    assert_eq!(disk.snapshot().open_files, 0);
    assert!(!path.exists());
    drop(held);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let id = opening.id();
    assert_eq!(
        memory.snapshot().used_bytes - baseline.used_bytes,
        complete_charge
    );
    assert!(!path.exists());
    drop(opening);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retired
    );
    assert_eq!(memory.snapshot().used_bytes, baseline.used_bytes);
    assert_eq!(disk.snapshot().open_files, 0);
    assert!(!path.exists());
}

#[test]
fn failed_pre_descriptor_acquisition_retires_the_registered_opening() {
    let directory = private_tempdir().unwrap();
    let configured_path = directory.path().join("configured.kv");
    let outside = private_tempdir().unwrap();
    let outside_path = outside.path().join("outside.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&configured_path, &memory);
    let initial_bytes = memory.snapshot().used_bytes;
    let opening = RegisteredNodeOpening::prepare(
        &outside_path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();

    assert_eq!(opening.open(), NodeOpeningPhase::FileAcquisition);
    assert!(matches!(
        opening.report().acquisition(),
        kasumi_kv::TerminalObservation::Returned(Err(_))
    ));
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
    assert_eq!(memory.snapshot().used_bytes, initial_bytes);
    assert_eq!(disk.snapshot().phase, crate::NodeDiskPhase::Open);
    assert_eq!(disk.snapshot().open_files, 0);
    assert!(!outside_path.exists());
}

#[test]
fn failed_existing_name_acquisition_retires_the_registered_opening() {
    use std::os::unix::fs::PermissionsExt;
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("existing.kv");
    std::fs::write(&path, b"unowned existing bytes").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();

    assert_eq!(opening.open(), NodeOpeningPhase::FileAcquisition);
    assert!(matches!(
        opening.report().acquisition(),
        kasumi_kv::TerminalObservation::Returned(Err(_))
    ));
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
    assert_eq!(disk.snapshot().phase, crate::NodeDiskPhase::Open);
    assert_eq!(disk.snapshot().open_files, 0);
    assert_eq!(std::fs::read(&path).unwrap(), b"unowned existing bytes");
}

// Native shutdown deliberately retains this live facade and its census fee.
// Observe original native disposal before consuming the final facade; only the
// actual Retired receipt allows the original zero-database assertions below.
fn retire_completed_native_node(
    node: NodeStore,
    backing: &TestDiskMemory,
    constructor_token_bytes: u64,
) {
    let id = node.registered_opening_id().unwrap();
    let provider = node.memory().clone();
    let requested = RegisteredNodeOpening::node_request_bytes(
        node.group_path().unwrap(),
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let parent_charge = TestDiskMemory::required_reservation_bytes(
        crate::disk_memory::add(requested, constructor_token_bytes).unwrap(),
    )
    .unwrap();
    let before_retirement = backing.snapshot();
    assert_eq!(provider.storage_census().snapshot().databases, 1);
    assert!(before_retirement.used_bytes >= parent_charge);
    assert!(node.body().db.native_resources_disposed());
    {
        let opening = RegisteredNodeOpening::retained(provider.clone(), id)
            .expect("native shutdown keeps the exact charged parent");
        let report = opening.report();
        assert_eq!(
            report.engine().settlement(),
            DatabaseOpenSettlement::Disposed
        );
        assert!(report.engine().disposal().complete());
    }
    let retirement = node.retire();
    assert_eq!(retirement.id(), id);
    assert_eq!(retirement.disposition(), StorageCensusDisposition::Retired);
    let retired = backing.snapshot();
    assert!(retired.used_bytes <= before_retirement.used_bytes - parent_charge);
    assert!(retired.live_reservations < before_retirement.live_reservations);
    assert_eq!(retired.attempts, before_retirement.attempts);
}

#[tokio::test]
async fn production_node_create_reopen_and_shutdown_use_registered_owner() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-node-cutover.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());

    let node = NodeStore::create_new(
        &path,
        ID,
        disk.clone(),
        scratch.clone(),
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    {
        let tx = node.body().db.begin_read().unwrap();
        tx.open_table(CATALOG).unwrap();
        tx.open_table(RECORDS).unwrap();
    }
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);

    let reopened = NodeStore::open_existing(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    reopened.shutdown().await.unwrap();
    retire_completed_native_node(reopened, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_catalog_read_registers_child_and_retains_original_table_failure() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-catalog-reader.kv");
    let (memory, _, _) = PausedRegistrationMemory::new();
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk.clone(),
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(memory.storage_census().snapshot().readers, 0);

    // Fail the required two-byte type-tag output from check_bytes_table in
    // this opening's first reader, which verifies the required table set.
    // Independent report, reader-cell and native snapshot grants must succeed
    // first; their ordering or sizes do not select this injection boundary.
    let table_output = native_output_bytes(2);
    memory
        .fail_installed_bytes
        .store(table_output, Ordering::Release);
    let failure = node
        .catalog("tenant")
        .err()
        .expect("injected table output admission fails catalog read")
        .downcast::<crate::NodeCatalogReadFailure>()
        .expect("registered catalog failure retains the exact child");
    assert_eq!(memory.fail_installed_bytes.load(Ordering::Acquire), 0);
    assert_eq!(memory.fail_installed_denials.load(Ordering::Acquire), 1);
    {
        let report = failure.reader().report();
        let begin_error = match report.begin() {
            TerminalObservation::Returned(Err(error)) => Some(format!("{error:?}")),
            _ => None,
        };
        assert!(
            matches!(report.begin(), TerminalObservation::Returned(Ok(()))),
            "table injection reached {:?} after native begin {begin_error:?}",
            report.phase()
        );
    }
    assert_eq!(failure.stage(), "begin");
    let reader_id = failure.reader().id();
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    assert!(matches!(
        failure.reader().report().tables(),
        TerminalObservation::Returned(Err(_))
    ));
    drop(failure);
    let reader = RegisteredNodeRead::retained(memory.clone(), reader_id)
        .expect("census kept the failed reader after error facade drop");
    assert_eq!(reader.phase(), NodeReadPhase::Failed);
    assert!(matches!(
        reader.report().tables(),
        TerminalObservation::Returned(Err(_))
    ));
    assert_eq!(reader.finish(), NodeReadPhase::Finished);
    assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
    let opening_id = node.registered_opening_id().unwrap();
    let close = node.shutdown().await.unwrap_err();
    assert_eq!(
        close.completion(),
        kasumi_types::drain::DrainCompletion::Retained
    );
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    let opening = RegisteredNodeOpening::retained(memory.clone(), opening_id).unwrap();
    assert_eq!(
        opening.report().engine().settlement(),
        DatabaseOpenSettlement::DrainedWithFailure
    );
}

#[tokio::test]
async fn readers_of_a_verified_generation_do_not_recheck_the_table_set() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("verified-table-set.kv");
    let (memory, _, _) = PausedRegistrationMemory::new();
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert!(node.catalog("tenant").unwrap().is_none());
    // Tables are never dropped and a table's type never changes, so a reader
    // of an already verified generation requests no type-tag output again.
    let table_output = native_output_bytes(2);
    memory
        .fail_installed_bytes
        .store(table_output, Ordering::Release);
    assert!(node.catalog("tenant").unwrap().is_none());
    assert_eq!(memory.fail_installed_denials.load(Ordering::Acquire), 0);
    assert_eq!(
        memory.fail_installed_bytes.swap(0, Ordering::AcqRel),
        table_output
    );
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    node.shutdown().await.unwrap();
}

#[tokio::test]
async fn queued_production_catalog_reader_is_cancelled_with_registered_custody() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-queued-reader.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let reader = node.body().db.queue_registered_read().unwrap();
    let reader_id = reader.id();
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    node.body().db.stop();
    assert_eq!(reader.begin(), NodeReadPhase::Cancelled);
    drop(reader);
    let reader = RegisteredNodeRead::retained(memory.clone(), reader_id)
        .expect("queued child survives its original facade");
    assert_eq!(reader.phase(), NodeReadPhase::Cancelled);
    assert!(matches!(
        reader.report().begin(),
        TerminalObservation::NotEntered
    ));
    assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_catalog_bounded_failure_retires_when_error_is_dropped() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-catalog-bound.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let oversized = vec![0x5a; crate::MAX_KEY_CATALOG_BYTES + 1];
    let tx = node.body().db.begin_write().unwrap();
    tx.open_table(CATALOG)
        .unwrap()
        .insert(
            crate::tenant_hash("tenant").as_slice(),
            oversized.as_slice(),
        )
        .unwrap();
    tx.commit().unwrap();

    let error = node
        .catalog("tenant")
        .err()
        .unwrap()
        .downcast::<crate::NodeCatalogReadFailure>()
        .expect("catalog bound error retains its original typed report");
    assert_eq!(error.stage(), "catalog bytes");
    let id = error.reader().id();
    assert!(matches!(
        error.reader().report().read_failure(),
        TerminalObservation::Returned(Err(kasumi_kv::BoundedReadError::BoundExceeded))
    ));
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    drop(error);
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    assert!(RegisteredNodeRead::retained(memory.clone(), id).is_none());
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_catalog_output_capacity_failure_retires_when_error_is_dropped() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-catalog-capacity.kv");
    let (memory, _, _) = PausedRegistrationMemory::new();
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let outer_bound =
        crate::disk_memory::allocation::<u8>(u64::try_from(crate::MAX_KEY_CATALOG_BYTES).unwrap())
            .unwrap();
    memory.deny_bytes.store(outer_bound, Ordering::Release);
    let result = node.catalog("tenant");
    assert_eq!(memory.deny_bytes.swap(0, Ordering::AcqRel), outer_bound);
    let error = result
        .err()
        .unwrap()
        .downcast::<crate::NodeCatalogReadFailure>()
        .expect("catalog capacity error retains its original typed report");
    assert_eq!(error.stage(), "catalog bytes");
    let id = error.reader().id();
    assert!(matches!(
        error.reader().report().output_admission(),
        TerminalObservation::Returned(Err(error)) if error.kind() == io::ErrorKind::OutOfMemory
    ));
    drop(error);
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    assert!(RegisteredNodeRead::retained(memory.clone(), id).is_none());
    node.shutdown().await.unwrap();
    retire_completed_native_node(
        node,
        &memory.backing,
        crate::DiskMemoryLease::token_allocation_bytes::<crate::DiskMemoryLease>().unwrap(),
    );
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_catalog_decode_failure_retires_its_clean_registered_reader() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-corrupt-catalog.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let wrapped = crate::WrappedKey {
        provider: "fixture".into(),
        key_ref: "catalog".into(),
        ciphertext: "opaque".into(),
        version: 1,
        context: None,
    };
    let catalog = crate::KeyCatalog {
        format: 1,
        catalog_id: Uuid::from_u128(1),
        tenant: "tenant".into(),
        purpose: crate::StoragePurpose::LocalFixture,
        active: "current".into(),
        keys: std::collections::BTreeMap::from([
            ("index".into(), wrapped.clone()),
            ("current".into(), wrapped),
        ]),
    };
    node.save_catalog("tenant", &catalog).unwrap();
    assert!(
        node.catalog("tenant")
            .unwrap()
            .as_ref()
            .is_some_and(|read| read == &catalog)
    );
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    let tx = node.body().db.begin_write().unwrap();
    tx.open_table(CATALOG)
        .unwrap()
        .insert(crate::tenant_hash("tenant").as_slice(), b"{".as_slice())
        .unwrap();
    tx.commit().unwrap();

    let error = node.catalog("tenant").err().unwrap();
    assert!(format!("{error:#}").contains("invalid key catalog"));
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_pristine_probe_classifies_large_orphan_without_value_admission() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-pristine-read.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let hash = crate::tenant_hash("__kasumi_security");
    let mut key = hash.to_vec();
    key.push(1);
    let oversized_orphan = vec![0x5a; 8 << 20];
    let tx = node.body().db.begin_write().unwrap();
    tx.open_table(RECORDS)
        .unwrap()
        .insert(key.as_slice(), oversized_orphan.as_slice())
        .unwrap();
    tx.commit().unwrap();
    drop(oversized_orphan);
    let before = memory.snapshot();
    assert!(
        node.with_registered_read(|reader| {
            assert!(!reader.catalog_exists(hash)?);
            Ok(reader.record_prefix_exists(&hash)?)
        })
        .unwrap()
    );
    assert_eq!(memory.snapshot().used_bytes, before.used_bytes);
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    let error = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .err()
    .expect("orphan prevents fresh installation");
    assert!(format!("{error:#}").contains("new catalog has orphan physical rows"));
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    node.shutdown().await.unwrap();
}

#[tokio::test]
async fn production_long_lived_view_returns_exact_native_report_after_drop() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-long-view-report.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    store
        .write_batch(&[crate::WriteOp::put("docs", b"key", vec![0x6b; 4096])])
        .unwrap();
    let view = store.read_view().unwrap();
    let id = view.registered_reader_id().unwrap();
    let error = view.get("docs", b"key", 1).unwrap_err();
    let failure = error.downcast::<crate::NodeScopedReadFailure>().unwrap();
    drop(view);
    assert_eq!(failure.reader_id(), id);
    assert!(matches!(
        failure
            .body_error()
            .and_then(|error| error.downcast_ref::<NodeReadAccessError>()),
        Some(NodeReadAccessError::Reported)
    ));
    assert!(matches!(
        failure.report().read_failure(),
        TerminalObservation::Returned(Err(kasumi_kv::BoundedReadError::BoundExceeded))
    ));
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    drop(failure);
    assert!(RegisteredNodeRead::retained(memory.clone(), id).is_none());

    let view = store.read_view().unwrap();
    let id = view.registered_reader_id().unwrap();
    let error = view.visit("docs", 1, |_, _| Ok(())).unwrap_err();
    let failure = error.downcast::<crate::NodeScopedReadFailure>().unwrap();
    drop(view);
    assert_eq!(failure.reader_id(), id);
    assert!(matches!(
        failure.report().read_failure(),
        TerminalObservation::Returned(Err(kasumi_kv::BoundedReadError::BoundExceeded))
    ));
    drop(failure);
    assert!(RegisteredNodeRead::retained(memory.clone(), id).is_none());

    store.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}

#[tokio::test]
async fn production_paired_view_returns_exact_native_report_after_drop() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-paired-view-report.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let stores = crate::TenantStorageSet::initialize_catalogs(
        node.clone(),
        "tenant".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([11; 32])),
        Arc::new(crate::test_utils::LocalKeyProvider::new([12; 32])),
        crate::StorageAccess::fixture(),
    )
    .await
    .unwrap();
    stores
        .application()
        .write_batch(&[crate::WriteOp::put("docs", b"key", vec![0x6b; 4096])])
        .unwrap();
    stores
        .custody()
        .store()
        .write_batch(&[crate::WriteOp::put("docs", b"key", vec![0x6b; 4096])])
        .unwrap();
    for custody in [false, true] {
        let view = stores.read_view().unwrap();
        let id = view.registered_reader_id().unwrap();
        let error = if custody {
            view.custody_get("docs", b"key", 1).unwrap_err()
        } else {
            view.application_get("docs", b"key", 1).unwrap_err()
        };
        let failure = error.downcast::<crate::NodeScopedReadFailure>().unwrap();
        drop(view);
        assert_eq!(failure.reader_id(), id);
        assert!(matches!(
            failure.report().read_failure(),
            TerminalObservation::Returned(Err(kasumi_kv::BoundedReadError::BoundExceeded))
        ));
        assert_eq!(memory.storage_census().snapshot().readers, 1);
        drop(failure);
        assert!(RegisteredNodeRead::retained(memory.clone(), id).is_none());
    }
    stores.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}

#[tokio::test]
async fn production_read_view_keeps_exact_child_until_explicit_close() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-retained-view.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    store
        .write_batch(&[crate::WriteOp::put("docs", b"key", b"value")])
        .unwrap();
    let view = store.read_view().unwrap();
    let id = view.registered_reader_id().unwrap();
    assert_eq!(
        view.get("docs", b"key", 16).unwrap().as_deref(),
        Some(b"value".as_slice())
    );
    let mut visited = 0;
    view.visit("docs", 16, |key, value| {
        assert_eq!((key, value), (b"key".as_slice(), b"value".as_slice()));
        visited += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(visited, 1);
    assert_eq!(
        store.scan("docs").unwrap(),
        vec![(b"key".to_vec(), b"value".to_vec())]
    );
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    store.shutdown().await.unwrap();
    let busy = node.shutdown().await.unwrap_err();
    assert_eq!(
        busy.completion(),
        kasumi_types::drain::DrainCompletion::Retained
    );
    assert!(RegisteredNodeRead::retained(memory.clone(), id).is_some());
    view.close().unwrap();
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    drop(store);
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_delete_needs_no_prior_ciphertext_headroom_and_survives_reopen() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-key-only-delete.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk.clone(),
        scratch.clone(),
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let provider = Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32]));
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        provider.clone(),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    let large_value = vec![0x6b; 8 << 20];
    store
        .write_batch(&[crate::WriteOp::put("docs", b"large", large_value.clone())])
        .unwrap();
    let view = store.read_view().unwrap();
    assert_eq!(
        view.get("docs", b"large", large_value.len())
            .unwrap()
            .as_deref(),
        Some(large_value.as_slice())
    );

    let before_fill = memory.snapshot();
    let reserve_overhead = TestDiskMemory::required_reservation_bytes(0).unwrap();
    let headroom = 4 << 20;
    let fill_bytes = (256u64 << 20)
        .checked_sub(before_fill.bookkeeping_bytes + before_fill.used_bytes + headroom)
        .and_then(|available| available.checked_sub(reserve_overhead))
        .expect("large row and pinned view leave 4 MiB of headroom");
    let fill = memory.clone().reserve_installed(fill_bytes).unwrap();
    let low_headroom = memory.snapshot();
    assert_eq!(
        (256u64 << 20) - low_headroom.bookkeeping_bytes - low_headroom.used_bytes,
        headroom
    );
    store
        .write_batch(&[crate::WriteOp::delete("docs", b"large")])
        .expect("deleting a key must not admit its prior 8 MiB ciphertext");
    assert_eq!(store.get_bounded("docs", b"large", 0).unwrap(), None);
    drop(fill);

    assert_eq!(
        view.get("docs", b"large", large_value.len())
            .unwrap()
            .as_deref(),
        Some(large_value.as_slice())
    );
    view.close().unwrap();
    store.shutdown().await.unwrap();
    drop(store);
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);

    let reopened = NodeStore::open_existing(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let reopened_store = crate::TenantStore::open_existing(
        reopened.clone(),
        "__kasumi_security".into(),
        provider,
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    assert_eq!(
        reopened_store.get_bounded("docs", b"large", 0).unwrap(),
        None
    );
    reopened_store.shutdown().await.unwrap();
    drop(reopened_store);
    reopened.shutdown().await.unwrap();
    retire_completed_native_node(reopened, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_visit_failure_retains_original_registered_report() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-visit-bound.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    store
        .write_batch(&[crate::WriteOp::put("docs", b"key", vec![0x6b; 4096])])
        .unwrap();
    let error = store
        .visit("docs", 1, |_, _| Ok(()))
        .err()
        .unwrap()
        .downcast::<crate::NodeScopedReadFailure>()
        .unwrap();
    let id = error.reader_id();
    assert!(matches!(
        error.report().read_failure(),
        TerminalObservation::Returned(Err(kasumi_kv::BoundedReadError::BoundExceeded))
    ));
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    drop(error);
    assert!(RegisteredNodeRead::retained(memory.clone(), id).is_none());
    store.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}

#[tokio::test]
async fn production_paired_deployment_reads_one_registered_snapshot() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-deployment-read.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let stores = crate::TenantStorageSet::initialize_catalogs_fixture(
        node.clone(),
        "tenant".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([21; 32])),
        Arc::new(crate::test_utils::LocalKeyProvider::new([22; 32])),
    )
    .await
    .unwrap();
    let put = crate::WriteOp::put("engine.deployment", b"mode", b"paired");
    stores
        .write_batch(std::slice::from_ref(&put), std::slice::from_ref(&put))
        .unwrap();
    assert_eq!(
        stores.deployment_binding().unwrap().unwrap().as_bytes(),
        b"paired"
    );
    assert_eq!(
        stores
            .custody()
            .deployment_binding()
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"paired"
    );
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    stores.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}

#[tokio::test]
async fn production_paired_view_keeps_one_registered_generation_until_close() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-paired-view.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let stores = crate::TenantStorageSet::initialize_catalogs_fixture(
        node.clone(),
        "tenant".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([21; 32])),
        Arc::new(crate::test_utils::LocalKeyProvider::new([22; 32])),
    )
    .await
    .unwrap();
    let old = crate::WriteOp::put("docs", b"key", b"old");
    stores
        .write_batch(std::slice::from_ref(&old), std::slice::from_ref(&old))
        .unwrap();
    let view = stores.read_view().unwrap();
    let id = view.registered_reader_id().unwrap();
    let new = crate::WriteOp::put("docs", b"key", b"new");
    stores
        .write_batch(std::slice::from_ref(&new), std::slice::from_ref(&new))
        .unwrap();
    assert_eq!(
        view.application_get("docs", b"key", 16).unwrap().as_deref(),
        Some(b"old".as_slice())
    );
    assert_eq!(
        view.custody_get("docs", b"key", 16).unwrap().as_deref(),
        Some(b"old".as_slice())
    );
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    stores.shutdown().await.unwrap();
    let busy = node.shutdown().await.unwrap_err();
    assert_eq!(
        busy.completion(),
        kasumi_types::drain::DrainCompletion::Retained
    );
    assert!(RegisteredNodeRead::retained(memory.clone(), id).is_some());
    view.close().unwrap();
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    node.shutdown().await.unwrap();
}

#[tokio::test]
async fn production_scoped_body_panic_cannot_auto_retire() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-scoped-panic.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let error = node
        .with_registered_read::<()>(|_| std::panic::panic_any("scoped body panic"))
        .err()
        .unwrap()
        .downcast::<crate::NodeScopedReadFailure>()
        .unwrap();
    assert_eq!(error.stage(), "body panic");
    let id = error.reader_id();
    let original = {
        let report = error.report();
        let TerminalObservation::Panicked(payload) = report.body_panic() else {
            panic!("original scoped body panic missing");
        };
        assert_eq!(payload.downcast_ref::<&str>(), Some(&"scoped body panic"));
        std::ptr::from_ref(payload)
    };
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    drop(error);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    let close = node.shutdown().await.unwrap_err();
    assert_eq!(
        close.completion(),
        kasumi_types::drain::DrainCompletion::Retained
    );
    let retained = RegisteredNodeRead::retained(memory.clone(), id).unwrap();
    {
        let report = retained.report();
        let TerminalObservation::Panicked(payload) = report.body_panic() else {
            panic!("retained scoped body panic missing");
        };
        assert_eq!(std::ptr::from_ref(payload), original);
    }
    assert_eq!(retained.retire(), StorageCensusDisposition::Retired);
    node.shutdown().await.unwrap();
}

#[tokio::test]
async fn production_view_drop_during_unwind_keeps_interrupted_child() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-view-unwind.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    let view = store.read_view().unwrap();
    let id = view.registered_reader_id().unwrap();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _view = view;
        std::panic::panic_any("external view unwind");
    }));
    assert!(caught.is_err());
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    store.shutdown().await.unwrap();
    let close = node.shutdown().await.unwrap_err();
    assert_eq!(
        close.completion(),
        kasumi_types::drain::DrainCompletion::Retained
    );
    let retained = RegisteredNodeRead::retained(memory.clone(), id).unwrap();
    assert!(matches!(
        retained.report().body_panic(),
        TerminalObservation::Entered
    ));
    assert_eq!(retained.retire(), StorageCensusDisposition::Retired);
    node.shutdown().await.unwrap();
}

// The maximum-size synchronous write can exceed the real key lease interval;
// keep the actual renewal worker runnable while that operation owns this thread.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn production_tenant_get_accepts_maximum_writer_value() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-max-point-read.kv");
    let memory = TestDiskMemory::new(1 << 30, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    store
        .write_batch(&[crate::WriteOp::put(
            "docs",
            b"max",
            vec![0x5a; crate::MAX_RECORD],
        )])
        .unwrap();
    let value = store.get("docs", b"max").unwrap().unwrap();
    assert_eq!(value.len(), crate::MAX_RECORD);
    assert!(value.iter().all(|byte| *byte == 0x5a));
    drop(value);
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    store.shutdown().await.unwrap();
    drop(store);
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_record_writer_refuses_unadmitted_live_envelope_peak() -> anyhow::Result<()> {
    let directory = private_tempdir()?;
    let path = directory.path().join("record-writer-low-headroom.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir()?;
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .expect("installed record-writer fixture node startup");
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await?;
    store.write_batch(&[crate::WriteOp::put("docs", b"sentinel", b"kept")])?;

    let value = vec![0x73u8; 1 << 20];
    let before_fill = memory.snapshot();
    // Native staging can admit its one encrypted copy with this headroom.
    // A second, simultaneous store-owned envelope cannot fit.
    let headroom = (value.len() as u64) + (512 << 10);
    let reserve_overhead = TestDiskMemory::required_reservation_bytes(0)?;
    let fill_bytes = (256u64 << 20)
        .checked_sub(before_fill.bookkeeping_bytes + before_fill.used_bytes + headroom)
        .and_then(|available| available.checked_sub(reserve_overhead))
        .expect("startup leaves capacity for a 1 MiB row");
    let fill = memory.clone().reserve_installed(fill_bytes)?;
    let limited = memory.snapshot();
    assert_eq!(
        (256u64 << 20) - limited.bookkeeping_bytes - limited.used_bytes,
        headroom
    );

    let limited_census = memory.storage_census().snapshot();
    let denied = store.write_batch(&[crate::WriteOp::put("docs", b"large", value.clone())]);
    assert!(
        denied.is_err(),
        "record write published without funding its simultaneous resident envelope"
    );
    let after_denial = memory.snapshot();
    assert!(after_denial.used_bytes > limited.used_bytes);
    assert_eq!(
        after_denial.live_reservations,
        limited.live_reservations + 1
    );
    let failure = denied
        .as_ref()
        .unwrap_err()
        .downcast_ref::<crate::NodeScopedWriteFailure>()
        .expect("actual paid record-writer failure facade");
    let writer_id = failure.writer_id();
    assert_eq!(
        memory.storage_census().snapshot().writers,
        limited_census.writers + 1
    );
    let original_address = {
        let report = failure.report();
        assert_eq!(report.phase(), NodeWriterPhase::Finished);
        assert!(matches!(
            report.post_commit(),
            TerminalObservation::NotEntered
        ));
        let terminal = report.terminal().unwrap();
        assert_eq!(
            terminal.operation(),
            Some(kasumi_kv::WriteTerminalOperation::Abort)
        );
        assert_eq!(
            terminal.settlement(),
            kasumi_kv::WriteTerminalSettlement::Settled
        );
        assert!(terminal.disposal_complete());
        let TerminalObservation::Returned(Err(original)) = report.body() else {
            panic!("original record-writer body error absent");
        };
        std::ptr::from_ref(original)
    };
    let retained = RegisteredNodeWrite::retained(memory.clone(), writer_id)
        .expect("same paid writer remains installed while original error is held");
    assert_eq!(retained.id(), writer_id);
    {
        let report = retained.report();
        let TerminalObservation::Returned(Err(original)) = report.body() else {
            panic!("retained record-writer body error absent");
        };
        assert_eq!(std::ptr::from_ref(original), original_address);
    }
    assert_eq!(memory.snapshot(), after_denial);
    drop(retained);
    assert_eq!(memory.snapshot(), after_denial);
    drop(denied);
    let after_denial = memory.snapshot();
    assert_eq!(after_denial.used_bytes, limited.used_bytes);
    assert_eq!(after_denial.live_reservations, limited.live_reservations);
    assert_eq!(memory.storage_census().snapshot(), limited_census);
    assert!(RegisteredNodeWrite::retained(memory.clone(), writer_id).is_none());
    drop(fill);
    assert_eq!(
        store.get("docs", b"sentinel")?.as_deref(),
        Some(b"kept".as_slice())
    );
    assert!(store.get("docs", b"large")?.is_none());
    store.write_batch(&[crate::WriteOp::put("docs", b"large", value)])?;
    assert_eq!(store.get("docs", b"large")?.unwrap().len(), 1 << 20);
    store.shutdown().await?;
    node.shutdown().await?;
    Ok(())
}

#[tokio::test]
async fn production_record_writer_denies_before_output_allocation() -> anyhow::Result<()> {
    let directory = private_tempdir()?;
    let path = directory.path().join("record-writer-output-denial.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir()?;
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .expect("installed record-writer fixture node startup");
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await?;
    let value = vec![0x42u8; 1 << 20];
    let before_fill = memory.snapshot();
    let headroom = 512u64 << 10;
    let reserve_overhead = TestDiskMemory::required_reservation_bytes(0)?;
    let fill_bytes = (256u64 << 20)
        .checked_sub(before_fill.bookkeeping_bytes + before_fill.used_bytes + headroom)
        .and_then(|available| available.checked_sub(reserve_overhead))
        .expect("startup leaves capacity for a 512 KiB probe");
    let fill = memory.clone().reserve_installed(fill_bytes)?;
    let limited = memory.snapshot();
    assert_eq!(
        (256u64 << 20) - limited.bookkeeping_bytes - limited.used_bytes,
        headroom
    );

    let limited_census = memory.storage_census().snapshot();
    let error = store
        .write_batch(&[crate::WriteOp::put("docs", b"large", value.clone())])
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("encrypted record output admission denied"),
        "unexpected refusal: {error:#}"
    );
    let after_denial = memory.snapshot();
    assert!(after_denial.used_bytes > limited.used_bytes);
    assert_eq!(
        after_denial.live_reservations,
        limited.live_reservations + 1
    );
    let failure = error
        .downcast_ref::<crate::NodeScopedWriteFailure>()
        .expect("actual paid record-writer failure facade");
    let writer_id = failure.writer_id();
    assert_eq!(
        memory.storage_census().snapshot().writers,
        limited_census.writers + 1
    );
    let original_address = {
        let report = failure.report();
        assert_eq!(report.phase(), NodeWriterPhase::Finished);
        assert!(matches!(
            report.post_commit(),
            TerminalObservation::NotEntered
        ));
        let terminal = report.terminal().unwrap();
        assert_eq!(
            terminal.operation(),
            Some(kasumi_kv::WriteTerminalOperation::Abort)
        );
        assert_eq!(
            terminal.settlement(),
            kasumi_kv::WriteTerminalSettlement::Settled
        );
        assert!(terminal.disposal_complete());
        let TerminalObservation::Returned(Err(original)) = report.body() else {
            panic!("original record-writer body error absent");
        };
        std::ptr::from_ref(original)
    };
    let retained = RegisteredNodeWrite::retained(memory.clone(), writer_id)
        .expect("same paid writer remains installed while original error is held");
    assert_eq!(retained.id(), writer_id);
    {
        let report = retained.report();
        let TerminalObservation::Returned(Err(original)) = report.body() else {
            panic!("retained record-writer body error absent");
        };
        assert_eq!(std::ptr::from_ref(original), original_address);
    }
    assert_eq!(memory.snapshot(), after_denial);
    drop(retained);
    assert_eq!(memory.snapshot(), after_denial);
    drop(error);
    let after_denial = memory.snapshot();
    assert_eq!(after_denial.used_bytes, limited.used_bytes);
    assert_eq!(after_denial.live_reservations, limited.live_reservations);
    assert_eq!(memory.storage_census().snapshot(), limited_census);
    assert!(RegisteredNodeWrite::retained(memory.clone(), writer_id).is_none());
    drop(fill);
    assert!(store.get("docs", b"large")?.is_none());
    store.write_batch(&[crate::WriteOp::put("docs", b"large", value)])?;
    assert_eq!(store.get("docs", b"large")?.unwrap().len(), 1 << 20);
    store.shutdown().await?;
    node.shutdown().await?;
    Ok(())
}

#[tokio::test]
async fn production_tenant_get_missing_and_tiny_rows_fit_low_headroom() {
    let directory = private_tempdir().unwrap();
    let path = directory
        .path()
        .join("production-low-headroom-point-read.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    store
        .write_batch(&[
            crate::WriteOp::put("docs", b"key", b"x".to_vec()),
            crate::WriteOp::put("docs", b"empty", Vec::new()),
        ])
        .unwrap();

    let before_fill = memory.snapshot();
    let reserve_overhead = TestDiskMemory::required_reservation_bytes(0).unwrap();
    let fill_bytes = (256u64 << 20)
        .checked_sub(before_fill.bookkeeping_bytes + before_fill.used_bytes + (8 << 20))
        .and_then(|available| available.checked_sub(reserve_overhead))
        .expect("startup leaves at least 8 MiB of headroom");
    let fill = memory.clone().reserve_installed(fill_bytes).unwrap();
    let low_headroom = memory.snapshot();
    assert_eq!(
        (256u64 << 20) - low_headroom.bookkeeping_bytes - low_headroom.used_bytes,
        8 << 20
    );
    assert_eq!(store.get("docs", b"missing").unwrap(), None);
    assert_eq!(
        store.get("docs", b"key").unwrap().as_deref(),
        Some(b"x".as_slice())
    );
    assert_eq!(store.get_bounded("docs", b"missing", 0).unwrap(), None);
    assert_eq!(
        store.get_bounded("docs", b"empty", 0).unwrap().as_deref(),
        Some(&[][..])
    );
    let after_reads = memory.snapshot();
    assert_eq!(after_reads.used_bytes, low_headroom.used_bytes);
    assert_eq!(
        after_reads.live_reservations,
        low_headroom.live_reservations
    );
    assert_eq!(memory.storage_census().snapshot().readers, 0);

    drop(fill);
    store.shutdown().await.unwrap();
    drop(store);
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_present_point_row_refuses_insufficient_plaintext_headroom() {
    let directory = private_tempdir().unwrap();
    let path = directory
        .path()
        .join("production-insufficient-plaintext-point-read.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    let value_len = 1 << 20;
    store
        .write_batch(&[crate::WriteOp::put(
            "docs",
            b"capacity",
            vec![0x6b; value_len],
        )])
        .unwrap();

    let before_probe = memory.snapshot();
    let probe = node.body().db.queue_registered_read().unwrap();
    assert_eq!(probe.begin(), NodeReadPhase::Active);
    let with_reader = memory.snapshot();
    let reader_charge = with_reader.used_bytes - before_probe.used_bytes;
    assert_eq!(probe.finish(), NodeReadPhase::Finished);
    assert_eq!(probe.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.snapshot().used_bytes, before_probe.used_bytes);

    let envelope_len = 4 + store.catalog.read().active.len() + 24 + 12 + 4 + 8 + value_len + 16;
    let native_charge =
        TestDiskMemory::required_reservation_bytes(native_output_bytes(envelope_len)).unwrap();
    let duplicate_outer_charge = TestDiskMemory::required_reservation_bytes(
        crate::disk_memory::allocation::<u8>(envelope_len as u64).unwrap(),
    )
    .unwrap();
    let plaintext_len = envelope_len
        .checked_sub(4 + store.catalog.read().active.len() + 40)
        .expect("framed ciphertext contains the authenticated plaintext");
    let plaintext_charge = memory
        .quote_installed(crate::disk_memory::allocation::<u8>(plaintext_len as u64).unwrap())
        .unwrap();
    let headroom = reader_charge + native_charge + duplicate_outer_charge / 2;
    assert!(headroom < reader_charge + native_charge + duplicate_outer_charge);
    assert!(headroom < reader_charge + native_charge + plaintext_charge);
    let reserve_overhead = TestDiskMemory::required_reservation_bytes(0).unwrap();
    let fill_bytes = (256u64 << 20)
        .checked_sub(before_probe.bookkeeping_bytes + before_probe.used_bytes + headroom)
        .and_then(|available| available.checked_sub(reserve_overhead))
        .expect("startup leaves capacity for the native value and reader");
    let fill = memory.clone().reserve_installed(fill_bytes).unwrap();
    let limited = memory.snapshot();
    assert_eq!(
        (256u64 << 20) - limited.bookkeeping_bytes - limited.used_bytes,
        headroom
    );

    let (denied, observed) = crate::test_utils::source_quote_observer::measure(&memory, || {
        store.get_bounded("docs", b"capacity", value_len)
    });
    let original = denied.expect_err("ciphertext-only headroom must refuse unpaid plaintext");
    assert_eq!(
        original.downcast_ref::<io::Error>().unwrap().kind(),
        io::ErrorKind::OutOfMemory
    );
    assert_eq!(original.to_string(), "record plaintext admission denied");
    assert!(!observed.overflow);
    assert_eq!(observed.refused_count, 1);
    assert_eq!(observed.last_refused_bytes, plaintext_charge);
    assert!(observed.requests[..observed.count].contains(&native_charge));
    let after_denial = memory.snapshot();
    assert_eq!(after_denial.used_bytes, limited.used_bytes);
    assert_eq!(after_denial.live_reservations, limited.live_reservations);
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    drop(original);
    let after_read = memory.snapshot();
    assert_eq!(after_read.used_bytes, limited.used_bytes);
    assert_eq!(after_read.live_reservations, limited.live_reservations);
    assert_eq!(memory.storage_census().snapshot().readers, 0);

    drop(fill);
    let before_recovery = memory.snapshot();
    let value = store
        .get_bounded("docs", b"capacity", value_len)
        .unwrap()
        .unwrap();
    assert_eq!(value.len(), value_len);
    assert!(value.iter().all(|byte| *byte == 0x6b));
    drop(value);
    assert_eq!(memory.snapshot().used_bytes, before_recovery.used_bytes);
    assert_eq!(
        memory.snapshot().live_reservations,
        before_recovery.live_reservations
    );
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    store.shutdown().await.unwrap();
    drop(store);
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_present_point_row_uses_native_credit_without_duplicate_outer_charge() {
    let directory = private_tempdir().unwrap();
    let path = directory
        .path()
        .join("production-native-plaintext-point-read.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    let value_len = 1 << 20;
    store
        .write_batch(&[crate::WriteOp::put(
            "docs",
            b"capacity",
            vec![0x6b; value_len],
        )])
        .unwrap();

    let before_probe = memory.snapshot();
    let probe = node.body().db.queue_registered_read().unwrap();
    assert_eq!(probe.begin(), NodeReadPhase::Active);
    let with_reader = memory.snapshot();
    let reader_charge = with_reader.used_bytes - before_probe.used_bytes;
    assert_eq!(probe.finish(), NodeReadPhase::Finished);
    assert_eq!(probe.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.snapshot().used_bytes, before_probe.used_bytes);

    let active_key_id_bytes = store.catalog.read().active.len();
    let envelope_len = crate::encrypted_record_length(
        "docs".len(),
        b"capacity".len(),
        value_len,
        active_key_id_bytes,
    )
    .unwrap();
    let plaintext_len = envelope_len
        .checked_sub(4 + active_key_id_bytes + 40)
        .expect("framed ciphertext contains the authenticated plaintext");
    assert_eq!(
        plaintext_len,
        12 + "docs".len() + b"capacity".len() + value_len
    );
    let requests = kasumi_kv::PointReadRequests::new(envelope_len).unwrap();
    let native = |request| {
        memory
            .quote_installed(
                crate::node_file::segment_group::workspace_provider_request_bytes(request).unwrap(),
            )
            .unwrap()
    };
    let native_charge = native(requests.output_request_bytes());
    assert_eq!(
        native_charge,
        TestDiskMemory::required_reservation_bytes(native_output_bytes(envelope_len)).unwrap()
    );
    let directory_charge =
        native(requests.bounds_request_bytes()) + native(requests.page_request_bytes());
    let plaintext_charge = memory
        .quote_installed(crate::disk_memory::allocation::<u8>(plaintext_len as u64).unwrap())
        .unwrap();
    let duplicate_outer_charge = TestDiskMemory::required_reservation_bytes(
        crate::disk_memory::allocation::<u8>(envelope_len as u64).unwrap(),
    )
    .unwrap();
    let headroom = reader_charge + directory_charge.max(native_charge + plaintext_charge);
    assert_eq!(headroom, reader_charge + native_charge + plaintext_charge);
    assert!(headroom < reader_charge + native_charge + plaintext_charge + duplicate_outer_charge);
    for actual in [
        native(requests.bounds_request_bytes()),
        native(requests.page_request_bytes()),
        native_charge,
        plaintext_charge,
    ] {
        assert_ne!(duplicate_outer_charge, actual);
    }
    let reserve_overhead = TestDiskMemory::required_reservation_bytes(0).unwrap();
    let fill_bytes = (256u64 << 20)
        .checked_sub(before_probe.bookkeeping_bytes + before_probe.used_bytes + headroom)
        .and_then(|available| available.checked_sub(reserve_overhead))
        .expect("startup leaves capacity for the reader, native ciphertext and plaintext");
    let fill = memory.clone().reserve_installed(fill_bytes).unwrap();
    let limited = memory.snapshot();
    assert_eq!(
        (256u64 << 20) - limited.bookkeeping_bytes - limited.used_bytes,
        headroom
    );

    let (value, observed) = crate::test_utils::source_quote_observer::measure(&memory, || {
        store.get_bounded("docs", b"capacity", value_len)
    });
    let value = value.unwrap().unwrap();
    assert!(!observed.overflow);
    assert_eq!(observed.refused_count, 0);
    assert_eq!(observed.peak_bytes, headroom);
    assert!(observed.requests[..observed.count].contains(&native_charge));
    assert!(observed.requests[..observed.count].contains(&plaintext_charge));
    assert!(!observed.requests[..observed.count].contains(&duplicate_outer_charge));
    assert_eq!(
        memory.snapshot().used_bytes,
        limited.used_bytes + plaintext_charge
    );
    assert_eq!(
        memory.snapshot().live_reservations,
        limited.live_reservations + 1
    );
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    assert_eq!(value.len(), value_len);
    assert!(value.iter().all(|byte| *byte == 0x6b));
    drop(value);
    let after_read = memory.snapshot();
    assert_eq!(after_read.used_bytes, limited.used_bytes);
    assert_eq!(after_read.live_reservations, limited.live_reservations);
    assert_eq!(memory.storage_census().snapshot().readers, 0);

    drop(fill);
    store.shutdown().await.unwrap();
    drop(store);
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_tenant_point_read_retires_routine_failures_and_keeps_cancelled_child() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-point-reader.kv");
    let (memory, entered, resume) = PausedRegistrationMemory::new();
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    let store = crate::TenantStore::initialize_catalog(
        node.clone(),
        "__kasumi_security".into(),
        Arc::new(crate::test_utils::LocalKeyProvider::new([42; 32])),
        crate::StorageAccess::security_audit(),
    )
    .await
    .unwrap();
    store
        .write_batch(&[crate::WriteOp::put("docs", b"key", b"payload".to_vec())])
        .unwrap();
    assert_eq!(
        store.get_bounded("docs", b"key", 7).unwrap().as_deref(),
        Some(b"payload".as_slice())
    );
    assert_eq!(memory.storage_census().snapshot().readers, 0);

    // Deny the native exact-length lease before it allocates ciphertext. The
    // registered child must retain the native failure observation.
    let envelope_len = 4 + store.catalog.read().active.len() + 24 + 12 + 4 + 3 + 7 + 16;
    let native_bytes = native_output_bytes(envelope_len);
    let before_denial = memory.backing.snapshot();
    let probe = node.body().db.queue_registered_read().unwrap();
    assert_eq!(probe.begin(), NodeReadPhase::Active);
    let active_reader = memory.backing.snapshot();
    assert!(active_reader.used_bytes > before_denial.used_bytes);
    assert_eq!(probe.finish(), NodeReadPhase::Finished);
    assert_eq!(probe.retire(), StorageCensusDisposition::Retired);
    memory.deny_bytes.store(native_bytes, Ordering::Release);
    let result = store.get("docs", b"key");
    assert_eq!(memory.deny_bytes.swap(0, Ordering::AcqRel), native_bytes);
    let denied = result
        .unwrap_err()
        .downcast::<crate::TenantPointReadFailure>()
        .expect("native output denial must return its registered reader");
    assert_eq!(denied.stage(), "record bytes");
    assert_eq!(denied.reader().phase(), NodeReadPhase::Failed);
    let denied_id = denied.reader().id();
    {
        let report = denied.reader().report();
        assert!(
            matches!(&(report.read_failure()), TerminalObservation::Returned(Err(kasumi_kv::BoundedReadError::Storage(
                kasumi_kv::StorageError::Core(native_error)
            ))) if matches!(native_error.rejected_cause(), Some(kasumi_kv::CoreErrorCause::CapacityDenied)))
        );
        assert!(matches!(
            report.output_admission(),
            TerminalObservation::NotEntered
        ));
    }
    drop(denied);
    let after_denial = memory.backing.snapshot();
    assert_eq!(after_denial.used_bytes, before_denial.used_bytes);
    assert_eq!(
        after_denial.live_reservations,
        before_denial.live_reservations
    );
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    assert!(RegisteredNodeRead::retained(memory.clone(), denied_id).is_none());

    let failure = store
        .get_bounded("docs", b"key", 6)
        .unwrap_err()
        .downcast::<crate::TenantPointReadFailure>()
        .expect("oversized ciphertext must fail through its registered reader");
    assert_eq!(failure.stage(), "record bytes");
    let failed_id = failure.reader().id();
    assert!(matches!(
        failure.reader().report().read_failure(),
        TerminalObservation::Returned(Err(kasumi_kv::BoundedReadError::BoundExceeded))
    ));
    drop(failure);
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    assert!(RegisteredNodeRead::retained(memory.clone(), failed_id).is_none());

    memory.pause_next.store(true, Ordering::Release);
    let worker_store = store.clone();
    let worker = std::thread::spawn(move || {
        worker_store
            .get_bounded("docs", b"key", 7)
            .expect_err("stopped node cannot fall back to a direct read")
    });
    entered.recv_timeout(Duration::from_secs(5)).unwrap();
    node.body().db.stop();
    resume.send(()).unwrap();
    let cancelled = worker
        .join()
        .unwrap()
        .downcast::<crate::TenantPointReadFailure>()
        .expect("queued point reader retains its exact cancelled child");
    assert_eq!(cancelled.stage(), "begin");
    let cancelled_id = cancelled.reader().id();
    assert_eq!(cancelled.reader().phase(), NodeReadPhase::Cancelled);
    drop(cancelled);
    let cancelled = RegisteredNodeRead::retained(memory.clone(), cancelled_id)
        .expect("cancelled point reader survives facade drop");
    assert!(matches!(
        cancelled.report().begin(),
        TerminalObservation::NotEntered
    ));
    assert_eq!(cancelled.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    store.shutdown().await.unwrap();
    drop(store);
    node.shutdown().await.unwrap();
    retire_completed_native_node(
        node,
        &memory.backing,
        crate::DiskMemoryLease::token_allocation_bytes::<crate::DiskMemoryLease>().unwrap(),
    );
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

#[tokio::test]
async fn production_node_post_open_failure_retains_exact_registered_custody() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-node-table-denied.kv");
    let (memory, _, _) = PausedRegistrationMemory::with_slots(1);
    let disk = retry_disk_registry(|| NodeDisk::fixture_for_path(&path, memory.clone())).unwrap();
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());

    let error = NodeStore::create_new(
        &path,
        ID,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .err()
    .expect("child census denial must fail setup");
    let NodeStoreStartFailure::Opening(error) = error else {
        panic!("production failure must retain typed opening custody: {error:?}");
    };
    assert_eq!(error.custody().phase(), NodeStartupPhase::Failed);
    assert!(error.custody().local_error().is_some());
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    assert_eq!(memory.storage_census().snapshot().writers, 0);
    let opening_id = error.opening_id();
    assert_eq!(
        error.custody().opening().report().engine().settlement(),
        DatabaseOpenSettlement::Closed
    );
    drop(error);
    let retained = RegisteredNodeOpening::retained(memory.clone(), opening_id)
        .expect("the exact post-open owner survives facade drop");
    assert_eq!(
        retained.report().engine().settlement(),
        DatabaseOpenSettlement::Closed
    );
    assert!(matches!(
        retained.report().ready_publication(),
        kasumi_kv::TerminalObservation::NotEntered
    ));
}

#[tokio::test]
async fn production_node_rejects_wrong_identity_with_recoverable_failed_opening_id() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("production-node-wrong-id.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());

    let node = NodeStore::create_new(
        &path,
        ID,
        disk.clone(),
        scratch.clone(),
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    node.shutdown().await.unwrap();
    retire_completed_native_node(node, &memory, 0);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
    let other_id = Uuid::from_u128(ID.as_u128() + 1);
    let error = NodeStore::open_existing(
        &path,
        other_id,
        disk,
        scratch,
        crate::test_utils::node_storage_config(),
    )
    .err()
    .unwrap();
    let NodeStoreStartFailure::Opening(error) = error else {
        panic!("wrong identity must retain typed opening custody: {error:?}");
    };
    let opening_id = error.opening_id();
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    assert!(matches!(
        error.custody().opening().report().acquisition(),
        kasumi_kv::TerminalObservation::Returned(Err(_))
    ));
    drop(error);
    let retained = RegisteredNodeOpening::retained(memory.clone(), opening_id)
        .expect("the exact failed opening survives a dropped error facade");
    assert!(matches!(
        retained.report().acquisition(),
        kasumi_kv::TerminalObservation::Returned(Err(_))
    ));
}

#[test]
fn native_storage_policy_is_explicit_and_preserves_large_cache_limits() {
    let large = NodeStorageConfig::new(6_u64 << 30, 64);
    large.validate().unwrap();
    let encoded = serde_json::to_value(large).unwrap();
    assert_eq!(encoded["byte_limit"].as_u64(), Some(6_u64 << 30));
    assert_eq!(
        serde_json::from_value::<NodeStorageConfig>(encoded.clone()).unwrap(),
        large
    );
    for missing in ["byte_limit", "cached_files"] {
        let mut incomplete = encoded.clone();
        incomplete.as_object_mut().unwrap().remove(missing);
        assert!(serde_json::from_value::<NodeStorageConfig>(incomplete).is_err());
    }
    assert!(NodeStorageConfig::new(1, 0).validate().is_err());
    assert!(NodeStorageConfig::new(1, 4097).validate().is_err());
    let directory = private_tempdir().unwrap();
    let config = NodeDisk::fixture_config(directory.path().join("node.kv")).unwrap();
    let mut encoded = serde_json::to_value(config).unwrap();
    encoded.as_object_mut().unwrap().remove("native_storage");
    assert!(serde_json::from_value::<crate::NodeDiskConfig>(encoded).is_err());
}

#[tokio::test]
async fn installed_native_cache_and_descriptor_ceilings_precede_allocation_and_effects() {
    let directory = private_tempdir().unwrap();
    let scratch_directory = private_tempdir().unwrap();
    let path = directory.path().join("bounded-group");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let mut config = NodeDisk::fixture_config(&path).unwrap();
    config.native_storage = NodeStorageConfig::new(512 << 10, 8);
    let disk = retry_disk_registry(|| {
        NodeDisk::open_fixture(
            &config,
            memory.clone(),
            &crate::CensusCancellation::default(),
        )
    })
    .unwrap();
    let baseline = memory.snapshot();
    for denied in [
        NodeStorageConfig::new((512 << 10) + 1, 8),
        NodeStorageConfig::new(0, 9),
    ] {
        let (result, allocations) = crate::allocation_tests::measure(|| {
            RegisteredNodeOpening::prepare(&path, ID, disk.clone(), NodeOpeningMode::Create, denied)
        });
        assert!(
            matches!(result, Err(NativeConstructorFailure::Preclaim(error)) if error.kind() == io::ErrorKind::InvalidInput)
        );
        assert_eq!(allocations, 0);
        assert_eq!(memory.snapshot(), baseline);
        assert!(!path.exists());
    }
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let node = NodeStore::create_new(
        &path,
        ID,
        disk.clone(),
        scratch,
        NodeStorageConfig::new(0, 4),
    )
    .unwrap();
    node.configure_cache(config.native_storage.cache).unwrap();
    let before = node.cache_stats().unwrap();
    assert!(
        matches!(node.configure_cache(kasumi_kv::CacheConfig { byte_limit: (512 << 10) + 1 }), Err(kasumi_kv::StorageError::Io(error)) if error.kind() == io::ErrorKind::InvalidInput)
    );
    assert_eq!(node.cache_stats().unwrap(), before);
    let retained =
        RegisteredNodeOpening::retained(memory.clone(), node.registered_opening_id().unwrap())
            .unwrap();
    assert!(
        retained
            .configure_cache(kasumi_kv::CacheConfig {
                byte_limit: (512 << 10) + 1
            })
            .is_err()
    );
    assert_eq!(retained.cache_stats().unwrap(), before);
    node.configure_cache(kasumi_kv::CacheConfig { byte_limit: 0 })
        .unwrap();
    node.configure_cache(config.native_storage.cache).unwrap();
    drop(retained);
    node.shutdown().await.unwrap();
}

#[path = "routine_read_diagnostics_tests.rs"]
mod routine_read_diagnostics;

// This observer is a prebuilt test fixture allocation, separately charged
// before the actual native constructor starts. Its Drop removes and destroys
// that allocation before refunding the original fixture grant.
type OwnerIdentityObserver = Box<dyn FnMut(&DatabaseOwner)>;
thread_local! {
    static OWNER_IDENTITY_OBSERVER: std::cell::RefCell<Option<OwnerIdentityObserver>> =
        const { std::cell::RefCell::new(None) };
    static OWNER_IDENTITY_BEFORE_PUBLICATION: std::cell::Cell<Option<StorageOwnerId>> =
        const { std::cell::Cell::new(None) };
    static OWNER_IDENTITY_OBSERVATIONS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}
struct OwnerIdentityObserverGrant(Option<crate::DiskMemoryLease>);
impl OwnerIdentityObserverGrant {
    fn install<F: FnMut(&DatabaseOwner) + 'static>(
        memory: &Arc<TestDiskMemory>,
        observe: F,
    ) -> Self {
        let bytes = crate::disk_memory::allocation::<F>(1).unwrap();
        let grant = memory.clone().reserve_installed(bytes).unwrap();
        OWNER_IDENTITY_BEFORE_PUBLICATION.with(|id| id.set(None));
        OWNER_IDENTITY_OBSERVATIONS.with(|count| count.set(0));
        OWNER_IDENTITY_OBSERVER.with(|slot| {
            let mut slot = slot.borrow_mut();
            assert!(slot.is_none(), "one original observer");
            *slot = Some(Box::new(observe));
        });
        Self(Some(grant))
    }
}
impl Drop for OwnerIdentityObserverGrant {
    fn drop(&mut self) {
        let observer = OWNER_IDENTITY_OBSERVER.with(|slot| slot.borrow_mut().take());
        drop(observer);
        drop(self.0.take());
    }
}
pub(super) fn observe_owner_identity_before_publication(owner: &DatabaseOwner) {
    OWNER_IDENTITY_OBSERVER.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(observer) = slot.as_mut() else {
            return;
        };
        let census = owner.provider.storage_census();
        assert!(
            (0..census.snapshot().capacity)
                .any(|index| census.owner_at(index) == Some(owner.census_id))
        );
        assert!(
            RegisteredNodeOpening::retained(owner.provider.clone(), owner.census_id).is_none(),
            "the original actual body is still Constructing, not publicly delivered"
        );
        let state = owner
            .state
            .try_lock()
            .expect("body was initialized outside census metadata");
        assert_eq!(state.phase, NodeOpeningPhase::Prepared);
        assert!(matches!(
            state.acquisition.borrow(),
            kasumi_kv::TerminalObservation::NotEntered
        ));
        drop(state);
        if let Some(node) = &owner.node {
            assert_eq!(node.db.registered_opening_id(), Some(owner.census_id));
        }
        OWNER_IDENTITY_BEFORE_PUBLICATION.with(|id| id.set(Some(owner.census_id)));
        OWNER_IDENTITY_OBSERVATIONS.with(|count| count.set(count.get() + 1));
        observer(owner);
    });
}

#[test]
fn actual_composite_owner_and_node_locator_bind_original_id_before_publication() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("identity-before-publication.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let scratch_directory = private_tempdir().unwrap();
    let scratch = ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let observed_memory = memory.clone();
    let _observer = OwnerIdentityObserverGrant::install(&memory, move |owner| {
        assert!(
            owner.node.is_some(),
            "actual composite body, not a test payload"
        );
        let expected: Arc<dyn NodeDiskMemoryAdmission> = observed_memory.clone();
        assert!(Arc::ptr_eq(&owner.provider, &expected));
    });
    let opening = RegisteredNodeOpening::prepare_node(
        &path,
        ID,
        disk,
        scratch,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(OWNER_IDENTITY_OBSERVATIONS.with(std::cell::Cell::get), 1);
    assert_eq!(
        OWNER_IDENTITY_BEFORE_PUBLICATION.with(std::cell::Cell::get),
        Some(opening.id())
    );
    assert_eq!(
        opening.node_body().db.registered_opening_id(),
        Some(opening.id())
    );
    assert!(
        !path.join(kasumi_kv::ROOT_FILE_NAME).exists(),
        "identity installation made no physical open"
    );
    // This private fixture abandons the original unpromoted node explicitly.
    // The candidate does not bypass its real Preparing lifecycle gate.
    opening.node_body().lifecycle.failed_startup();
    assert_eq!(
        opening.close().unwrap(),
        kasumi_kv::DatabaseOpenSettlement::Closed
    );
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
}

struct OwnerPublicationMetadataHold {
    release: Option<std::sync::mpsc::Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl OwnerPublicationMetadataHold {
    fn finish(mut self) {
        self.release.take().unwrap().send(()).unwrap();
        self.worker.take().unwrap().join().unwrap();
    }
}
impl Drop for OwnerPublicationMetadataHold {
    fn drop(&mut self) {
        // An assertion failure must release the actual metadata observation.
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn constructor_original_receiver_identity(
    memory: &TestDiskMemory,
    failure: &NativeConstructorFailure,
) -> (usize, StorageOwnerId, u64) {
    let id = failure.id().expect("original retained receiver generation");
    // Successful TerminalObservation values do not borrow original Results.
    // The actual fixed census allocation and its issued generation ID identify
    // this receiver; with_report validates that ID and concrete payload type.
    let census = std::ptr::from_ref(memory.storage_census()) as usize;
    failure.with_report(|report| {
        let report = report.expect("same actual fixed constructor receiver");
        let kasumi_kv::TerminalObservation::Returned(provider) = report.provider() else {
            panic!("actual original provider returned");
        };
        let kasumi_kv::TerminalObservation::Returned(construction) = report.construction() else {
            panic!("actual original body construction returned");
        };
        assert!(provider.is_ok() && construction.is_ok());
        assert!(report.has_lease() && report.has_payload());
        assert_eq!(report.protocol(), None);
        assert!(!report.capacity_refused());
        (census, id, report.request_bytes())
    })
}

#[test]
fn actual_direct_opening_failed_delivery_keeps_prebound_identity_and_original_receiver() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("identity-before-failed-delivery.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    // Only prebuilt scheduling channels and a default-stack worker are used;
    // the actual failure is the production publication try_lock below.
    let (identity_send, identity_receive) = std::sync::mpsc::channel();
    let (entered_send, entered_receive) = std::sync::mpsc::channel();
    let (release, resume) = std::sync::mpsc::channel();
    let holding = memory.clone();
    let worker = std::thread::spawn(move || {
        let id = identity_receive
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        holding
            .storage_census()
            .with_owner_metadata_held_for_test(id, || {
                entered_send.send(()).unwrap();
                resume.recv_timeout(Duration::from_secs(5)).unwrap();
            });
    });
    let held = OwnerPublicationMetadataHold {
        release: Some(release),
        worker: Some(worker),
    };
    let observer = OwnerIdentityObserverGrant::install(&memory, move |owner| {
        assert!(
            owner.node.is_none(),
            "direct-opening purpose has no composite node lifecycle"
        );
        identity_send.send(owner.census_id).unwrap();
        entered_receive
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
    });
    let standing = memory.snapshot();
    let failure = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .err()
    .expect("actual original metadata blocks publication");
    let id = failure.id().unwrap();
    assert_eq!(
        OWNER_IDENTITY_BEFORE_PUBLICATION.with(std::cell::Cell::get),
        Some(id)
    );
    assert_eq!(OWNER_IDENTITY_OBSERVATIONS.with(std::cell::Cell::get), 1);
    assert!(!path.join(kasumi_kv::ROOT_FILE_NAME).exists());
    let original = constructor_original_receiver_identity(&memory, &failure);
    assert_eq!(
        memory.snapshot().live_reservations,
        standing.live_reservations + 1
    );
    assert_eq!(failure.cleanup(), StorageCensusDisposition::Retained);
    assert_eq!(
        constructor_original_receiver_identity(&memory, &failure),
        original
    );
    held.finish();
    drop(failure);
    let retained = memory
        .storage_census()
        .retained_native_constructor::<DatabaseOwner>(memory.clone(), id)
        .expect("caller loss leaves the actual fixed receiver");
    assert_eq!(
        constructor_original_receiver_identity(&memory, &retained),
        original
    );
    assert_eq!(
        OWNER_IDENTITY_OBSERVATIONS.with(std::cell::Cell::get),
        1,
        "lookup did not reconstruct the original body"
    );
    assert_eq!(
        memory.snapshot().live_reservations,
        standing.live_reservations + 1
    );
    assert_eq!(retained.cleanup(), StorageCensusDisposition::Retired);
    assert_eq!(retained.cleanup(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
    assert_eq!(memory.snapshot().used_bytes, standing.used_bytes);
    assert_eq!(
        memory.snapshot().live_reservations,
        standing.live_reservations
    );
    assert!(!path.join(kasumi_kv::ROOT_FILE_NAME).exists());
    drop(observer);
}

#[test]
fn installed_read_admission_waits_for_exact_parent_metadata_without_false_unavailability() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("read-parent-admission.kv");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let mut startup = RegisteredNodeStartup::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(startup.advance(), NodeStartupPhase::Ready);
    let opening = startup.into_opening().ok().unwrap();
    let parent_id = opening.id();
    let database = Arc::new(crate::node_database::NodeDatabase::new_registered_locator(
        memory.clone(),
        parent_id,
        "parent admission metadata fixture",
    ));
    let (start, started) = std::sync::mpsc::sync_channel(0);
    let (complete, completed) = std::sync::mpsc::sync_channel(1);
    let worker_database = database.clone();
    let worker = std::thread::spawn(move || {
        started.recv().unwrap();
        complete
            .send(worker_database.queue_registered_read())
            .unwrap();
    });
    let early = memory
        .storage_census()
        .with_owner_metadata_held_for_test(parent_id, || {
            start.send(()).unwrap();
            completed.recv_timeout(Duration::from_millis(20))
        });
    let (escaped_early, result) = match early {
        Ok(result) => (true, result),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => (
            false,
            completed.recv_timeout(Duration::from_secs(5)).unwrap(),
        ),
        Err(error) => panic!("admission worker disconnected: {error}"),
    };
    worker.join().unwrap();
    let error_kind = result.as_ref().err().map(std::io::Error::kind);
    if let Ok(reader) = result {
        assert_eq!(reader.begin(), NodeReadPhase::Active);
        assert!(reader.catalog_bytes([7; 32], 64).unwrap().is_none());
        assert_eq!(reader.finish(), NodeReadPhase::Finished);
        assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
    }
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    database.close().unwrap();
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
    assert_eq!(
        error_kind, None,
        "a census observation must not become a storage failure"
    );
    assert!(
        !escaped_early,
        "admission returned while its exact metadata was unavailable"
    );
}

const MAINTAINED: kasumi_kv::TableDefinition<&[u8], &[u8]> =
    kasumi_kv::TableDefinition::new("maintained");
const MAINTENANCE_STEP: kasumi_kv::MaintenanceBudget = kasumi_kv::MaintenanceBudget {
    units: 64,
    mutations: 1,
};

fn maintained_write(opening: &RegisteredNodeOpening, keys: std::ops::Range<u16>, tag: u8) {
    let state = opening.registration.owner().state.lock();
    let transaction = state.engine.database().unwrap().begin_write().unwrap();
    {
        let mut table = transaction.open_table(MAINTAINED).unwrap();
        for key in keys {
            table
                .insert(key.to_be_bytes().as_slice(), vec![tag; 200].as_slice())
                .unwrap();
        }
    }
    transaction.commit().unwrap();
}

/// One value per commit; eight of them fill more than one 64 MiB segment.
fn maintained_big(opening: &RegisteredNodeOpening, key: u16, tag: u8, bytes: usize) {
    let state = opening.registration.owner().state.lock();
    let transaction = state.engine.database().unwrap().begin_write().unwrap();
    {
        let mut table = transaction.open_table(MAINTAINED).unwrap();
        table
            .insert(key.to_be_bytes().as_slice(), vec![tag; bytes].as_slice())
            .unwrap();
    }
    transaction.commit().unwrap();
}

fn maintained_read(opening: &RegisteredNodeOpening, key: u16) -> Option<Vec<u8>> {
    let state = opening.registration.owner().state.lock();
    let transaction = state.engine.database().unwrap().begin_read().unwrap();
    let table = transaction.open_table(MAINTAINED).unwrap();
    table
        .get(key.to_be_bytes().as_slice())
        .unwrap()
        .map(|value| value.value().to_vec())
}

#[test]
fn registered_opening_maintenance_respects_phase_and_stop() {
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("maintenance-phase.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    // Before the engine is open there is no database to maintain or observe.
    assert!(matches!(
        opening.run_maintenance(MAINTENANCE_STEP),
        Err(kasumi_kv::StorageError::DatabaseClosed)
    ));
    assert!(matches!(
        opening.maintenance_status(),
        Err(kasumi_kv::StorageError::DatabaseClosed)
    ));
    assert!(matches!(
        opening.request_compaction(),
        Err(kasumi_kv::StorageError::DatabaseClosed)
    ));
    assert!(matches!(
        opening.configure_maintenance(kasumi_kv::MaintenancePolicy {
            growth_percent: 150,
            ..kasumi_kv::MaintenancePolicy::default()
        }),
        Err(kasumi_kv::StorageError::DatabaseClosed)
    ));
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    opening
        .configure_maintenance(kasumi_kv::MaintenancePolicy {
            growth_percent: 150,
            ..kasumi_kv::MaintenancePolicy::default()
        })
        .unwrap();
    assert!(
        opening
            .configure_maintenance(kasumi_kv::MaintenancePolicy {
                growth_percent: 100,
                ..kasumi_kv::MaintenancePolicy::default()
            })
            .is_err()
    );
    let status = opening.maintenance_status().unwrap();
    assert_eq!(status.phase, kasumi_kv::StorageCompactionPhase::Idle);
    assert_eq!(status.cycle, 0);
    // Idle steps measure the group; nothing is due on a fresh store.
    let mut idle = false;
    for _ in 0..64 {
        match opening.run_maintenance(MAINTENANCE_STEP).unwrap() {
            kasumi_kv::MaintenanceStep::Ran(progress) => {
                assert_eq!(progress.deferred, None);
                if progress.idle {
                    idle = true;
                    break;
                }
            }
            kasumi_kv::MaintenanceStep::Busy => panic!("no writer holds the gate"),
        }
    }
    assert!(idle);
    assert!(opening.maintenance_status().unwrap().measured);
    // A writer holding the database gate makes the step report Busy.
    let writer = {
        let state = opening.registration.owner().state.lock();
        state
            .engine
            .database()
            .unwrap()
            .transaction_admission()
            .begin_write()
            .unwrap()
    };
    assert_eq!(
        opening.run_maintenance(MAINTENANCE_STEP).unwrap(),
        kasumi_kv::MaintenanceStep::Busy
    );
    writer.abort().unwrap();
    assert!(matches!(
        opening.run_maintenance(MAINTENANCE_STEP).unwrap(),
        kasumi_kv::MaintenanceStep::Ran(_)
    ));
    // Stopping the opening closes every maintenance entry point.
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert!(matches!(
        opening.run_maintenance(MAINTENANCE_STEP),
        Err(kasumi_kv::StorageError::DatabaseClosed)
    ));
    assert!(matches!(
        opening.maintenance_status(),
        Err(kasumi_kv::StorageError::DatabaseClosed)
    ));
    assert!(matches!(
        opening.request_compaction(),
        Err(kasumi_kv::StorageError::DatabaseClosed)
    ));
    assert!(matches!(
        opening.configure_maintenance(kasumi_kv::MaintenancePolicy {
            growth_percent: 150,
            ..kasumi_kv::MaintenancePolicy::default()
        }),
        Err(kasumi_kv::StorageError::DatabaseClosed)
    ));
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);
}

#[test]
fn real_node_segment_group_maintenance_stays_within_transaction_plan() {
    // The installed NodeSegmentGroup enforces every maintenance batch's file
    // creation, growth and writes against its reserved transaction plan. A
    // complete cycle over data from an earlier opening must neither fence
    // nor lose a value.
    let directory = private_tempdir().unwrap();
    let path = directory.path().join("maintenance-plan.kasumi");
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let disk = disk(&path, &memory);
    let opening = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk.clone(),
        NodeOpeningMode::Create,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(opening.open(), NodeOpeningPhase::Open);
    // Complete node initialization so the group can be reopened.
    let tables = opening.queue_node_tables().unwrap();
    assert_eq!(tables.run(), NodeWriterPhase::Finished);
    opening.publish_ready_after_tables(&tables).unwrap();
    assert_eq!(tables.retire(), StorageCensusDisposition::Retired);
    for batch in 0..6u16 {
        maintained_write(&opening, batch * 100..(batch + 1) * 100, batch as u8);
    }
    // Overwrite a third of the rows so some old values are dead.
    maintained_write(&opening, 0..200, 0xee);
    // Large values roll the first 64 MiB segment. Most of the first
    // segment's large values are then overwritten; one stays live there.
    const BIG: usize = 8 << 20;
    for key in 0..9u16 {
        maintained_big(&opening, 1000 + key, key as u8, BIG);
    }
    for key in 0..6u16 {
        maintained_big(&opening, 1000 + key, 0xd0, 16);
    }
    assert!(path.join("0000000000000002.kvseg").exists());
    assert_eq!(opening.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(opening.retire(), StorageCensusDisposition::Retired);

    let existing = RegisteredNodeOpening::prepare(
        &path,
        ID,
        disk,
        NodeOpeningMode::Existing,
        crate::test_utils::node_storage_config(),
    )
    .unwrap();
    assert_eq!(existing.open(), NodeOpeningPhase::Open);
    let verification = existing.verify_existing_tables().unwrap();
    assert_eq!(verification.finish(), NodeReadPhase::Finished);
    assert_eq!(verification.retire(), StorageCensusDisposition::Retired);
    // The first write of this lifetime rolls a fresh arena; everything the
    // earlier opening wrote is now older than the newest files.
    maintained_write(&existing, 600..610, 0x5a);
    existing.request_compaction().unwrap();
    let mut phases = vec![kasumi_kv::StorageCompactionPhase::Idle];
    let mut finished = false;
    for _ in 0..100_000 {
        let kasumi_kv::MaintenanceStep::Ran(progress) =
            existing.run_maintenance(MAINTENANCE_STEP).unwrap()
        else {
            panic!("no writer holds the gate");
        };
        assert_eq!(progress.deferred, None, "{progress:?}");
        if phases.last() != Some(&progress.phase) {
            phases.push(progress.phase);
        }
        if phases.len() > 1 && progress.phase == kasumi_kv::StorageCompactionPhase::Idle {
            finished = true;
            break;
        }
    }
    assert!(finished, "{phases:?}");
    assert_eq!(
        phases,
        [
            kasumi_kv::StorageCompactionPhase::Idle,
            kasumi_kv::StorageCompactionPhase::Evacuating,
            kasumi_kv::StorageCompactionPhase::Reclaiming,
            kasumi_kv::StorageCompactionPhase::Packing,
            kasumi_kv::StorageCompactionPhase::Idle,
        ]
    );
    let status = existing.maintenance_status().unwrap();
    assert_eq!(status.cycle, 1);
    // The live large value and rows in the first segment were relocated.
    assert!(status.relocated_bytes_total >= BIG as u64, "{status:?}");
    assert!(status.reclaimed_files_total >= 2, "{status:?}");
    assert_eq!(status.garbage_files, 0);
    assert_eq!(status.reclaim_invalidations_total, 0);
    assert!(!path.join("0000000000000001.kvseg").exists());
    assert!(!path.join("0000000000000001.kvdir").exists());
    for key in 0..9u16 {
        let expected = if key < 6 {
            vec![0xd0; 16]
        } else {
            vec![key as u8; BIG]
        };
        assert_eq!(
            maintained_read(&existing, 1000 + key),
            Some(expected),
            "{key}"
        );
    }
    for key in 0..610u16 {
        let expected = match key {
            0..200 => 0xee,
            600.. => 0x5a,
            _ => (key / 100) as u8,
        };
        assert_eq!(
            maintained_read(&existing, key),
            Some(vec![expected; 200]),
            "{key}"
        );
    }
    // The owner is not fenced: later writes and a clean close still work.
    maintained_write(&existing, 610..611, 0x77);
    assert_eq!(maintained_read(&existing, 610), Some(vec![0x77; 200]));
    assert_eq!(existing.close().unwrap(), DatabaseOpenSettlement::Closed);
    assert_eq!(existing.retire(), StorageCensusDisposition::Retired);
}

/// The node worker's calls (warm step, warm status, maintenance step and
/// status) wait for the database's locks while a commit holds them. Every
/// tenant's read and write begins, the other status calls and close take the
/// opening's state too, so none of them may wait behind such a call there.
mod worker_calls {
    use super::*;
    use kasumi_kv::{SegmentGroupBackend, TableDefinition};
    use std::sync::atomic::AtomicUsize;

    const TENANT_A: TableDefinition<&[u8], &[u8]> = TableDefinition::new("tenant-a");
    const TENANT_B: TableDefinition<&[u8], &[u8]> = TableDefinition::new("tenant-b");
    const TENANT_B_CATALOG_KEY: [u8; 32] = [0xb5; 32];
    /// Far beyond what any operation below needs, even on a heavily loaded
    /// machine: only an operation stuck behind the paused commit reaches it.
    const STUCK: Duration = Duration::from_secs(30);

    /// A pause point of `GatedBackend`. Once armed, the next call of its kind
    /// reports that it entered and waits until the test releases it.
    #[derive(Default)]
    struct BackendPause {
        armed: AtomicBool,
        /// (entered, released)
        progress: Mutex<(bool, bool)>,
        changed: parking_lot::Condvar,
    }
    impl BackendPause {
        fn arm(&self) {
            self.armed.store(true, Ordering::Release);
        }
        fn pass(&self) {
            if !self.armed.swap(false, Ordering::AcqRel) {
                return;
            }
            let mut progress = self.progress.lock();
            progress.0 = true;
            self.changed.notify_all();
            while !progress.1 {
                self.changed.wait(&mut progress);
            }
        }
        fn entered_within(&self, timeout: Duration) -> bool {
            let deadline = Instant::now() + timeout;
            let mut progress = self.progress.lock();
            while !progress.0 && !self.changed.wait_until(&mut progress, deadline).timed_out() {}
            progress.0
        }
        fn release(&self) {
            self.progress.lock().1 = true;
            self.changed.notify_all();
        }
    }
    /// Releases its pause when dropped, so that a failed assertion never
    /// leaves a database call blocked in the backend.
    struct ReleasePause(Arc<BackendPause>);
    impl Drop for ReleasePause {
        fn drop(&mut self) {
            self.0.release();
        }
    }

    /// Data and root syncs hold both gates. Transaction settlement also
    /// holds the KV state lock while adopting the durable root.
    #[derive(Clone, Default)]
    struct GatedBackend {
        inner: crate::test_utils::FaultBackend,
        root_sync: Arc<BackendPause>,
        data_sync: Arc<BackendPause>,
        settlement: Arc<BackendPause>,
        closes: Arc<AtomicUsize>,
    }
    impl SegmentGroupBackend for GatedBackend {
        fn reserve_transaction(
            &self,
            plan: &kasumi_kv::TransactionSpacePlan,
        ) -> std::result::Result<(), kasumi_kv::TransactionReserveError> {
            self.inner.reserve_transaction(plan)
        }
        fn finish_transaction(&self, group_id: [u8; 16], batch_seq: u64) -> io::Result<()> {
            self.settlement.pass();
            self.inner.finish_transaction(group_id, batch_seq)
        }
        fn cancel_transaction(&self, group_id: [u8; 16], batch_seq: u64) -> io::Result<()> {
            self.inner.cancel_transaction(group_id, batch_seq)
        }
        fn read_root(
            &self,
            slot: kasumi_kv::RootSlot,
            out: &mut [u8; kasumi_kv::ROOT_SLOT_BYTES],
        ) -> io::Result<()> {
            self.inner.read_root(slot, out)
        }
        fn write_root(
            &self,
            slot: kasumi_kv::RootSlot,
            bytes: &[u8; kasumi_kv::ROOT_SLOT_BYTES],
        ) -> io::Result<()> {
            self.inner.write_root(slot, bytes)
        }
        fn sync_root(&self) -> io::Result<()> {
            self.inner.sync_root()?;
            self.root_sync.pass();
            Ok(())
        }
        fn visit_entries(
            &self,
            visitor: &mut dyn FnMut(&std::ffi::OsStr) -> io::Result<()>,
        ) -> io::Result<()> {
            self.inner.visit_entries(visitor)
        }
        fn exists(&self, file: kasumi_kv::GroupFile) -> io::Result<bool> {
            self.inner.exists(file)
        }
        fn create(&self, file: kasumi_kv::GroupFile) -> io::Result<()> {
            self.inner.create(file)
        }
        fn len(&self, file: kasumi_kv::GroupFile) -> io::Result<u64> {
            self.inner.len(file)
        }
        fn read(&self, file: kasumi_kv::GroupFile, at: u64, out: &mut [u8]) -> io::Result<()> {
            self.inner.read(file, at, out)
        }
        fn write(&self, file: kasumi_kv::GroupFile, at: u64, bytes: &[u8]) -> io::Result<()> {
            self.inner.write(file, at, bytes)
        }
        fn set_len(&self, file: kasumi_kv::GroupFile, length: u64) -> io::Result<()> {
            self.inner.set_len(file, length)
        }
        fn sync(&self, file: kasumi_kv::GroupFile) -> io::Result<()> {
            self.data_sync.pass();
            self.inner.sync(file)
        }
        fn unlink(&self, file: kasumi_kv::GroupFile) -> io::Result<()> {
            self.inner.unlink(file)
        }
        fn sync_names(&self) -> io::Result<()> {
            self.inner.sync_names()
        }
        fn close(&self) -> kasumi_kv::BackendCloseOutcome {
            self.closes.fetch_add(1, Ordering::AcqRel);
            self.inner.close()
        }
    }

    struct GatedNode {
        node: NodeStore,
        backend: GatedBackend,
        scratch: Arc<ScratchDisk>,
        _directory: tempfile::TempDir,
    }

    /// A registered node on a `GatedBackend` holding one row of each of two
    /// tenants and a catalog entry of the second. Its writes never run the
    /// inline maintenance step, whose syncs and publications would otherwise
    /// reach the pause points before the commit under test.
    fn gated_node() -> GatedNode {
        let memory = TestDiskMemory::new(256 << 20, 4096);
        let directory = private_tempdir().unwrap();
        let scratch = ScratchDisk::fixture(directory.path(), memory);
        let backend = GatedBackend::default();
        let node = NodeStore::create_with_backend(
            backend.clone(),
            crate::test_utils::storage_admission(),
            scratch.clone(),
        )
        .unwrap();
        node.body()
            .db
            .defer_inline_maintenance(Duration::from_secs(3600))
            .unwrap();
        commit_row(&node, TENANT_A, b"row", b"first");
        commit_row(&node, TENANT_B, b"row", b"first");
        commit_row(&node, CATALOG, &TENANT_B_CATALOG_KEY, b"tenant b catalog");
        GatedNode {
            node,
            backend,
            scratch,
            _directory: directory,
        }
    }

    fn commit_row(
        node: &NodeStore,
        table: TableDefinition<&[u8], &[u8]>,
        key: &[u8],
        value: &[u8],
    ) {
        let transaction = node.body().db.begin_write().unwrap();
        transaction
            .open_table(table)
            .unwrap()
            .insert(key, value)
            .unwrap();
        transaction.commit().unwrap();
    }

    fn read_row(
        node: &NodeStore,
        table: TableDefinition<&[u8], &[u8]>,
        key: &[u8],
    ) -> Option<Vec<u8>> {
        let transaction = node.body().db.begin_read().unwrap();
        let table = transaction.open_table(table).unwrap();
        table.get(key).unwrap().map(|row| row.value().to_vec())
    }

    /// A registered read of the second tenant, as its store reads: begin,
    /// read its catalog entry, finish and retire.
    fn registered_read_of_tenant_b(node: &NodeStore) -> Option<Vec<u8>> {
        let reader = node.body().db.queue_registered_read().unwrap();
        assert_eq!(reader.begin(), NodeReadPhase::Active);
        let entry = reader
            .catalog_bytes(TENANT_B_CATALOG_KEY, 64)
            .unwrap()
            .map(|bytes| bytes.as_bytes().to_vec());
        assert_eq!(reader.finish(), NodeReadPhase::Finished);
        assert_eq!(reader.retire(), StorageCensusDisposition::Retired);
        entry
    }

    /// Transactions and admissions of the node database that are live now.
    fn live_transactions(node: &NodeStore) -> usize {
        let state = node.opening.registration.owner().state.lock();
        state
            .engine
            .database()
            .map_or(0, kasumi_kv::Database::active_transactions)
    }

    /// Whether a database call made on another thread has entered the node's
    /// opening: it holds the opening's state, or an admission of its own
    /// beyond the `baseline` live transactions. The tests run nothing else on
    /// the node meanwhile, so either can only be that call.
    fn entered_opening(node: &NodeStore, baseline: usize) -> bool {
        match node.opening.registration.owner().state.try_lock() {
            None => true,
            Some(state) => state
                .engine
                .database()
                .is_some_and(|database| database.active_transactions() > baseline),
        }
    }

    fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
        let deadline = Instant::now() + STUCK;
        while !condition() {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Run `operation` on a thread of its own and return its result, or fail
    /// once it has waited `STUCK`.
    fn completes<T: Send + 'static>(
        what: &str,
        operation: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(operation());
        });
        match receiver.recv_timeout(STUCK) {
            Ok(value) => value,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                panic!("{what} did not complete while the worker's call waited for the database")
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => panic!("{what} panicked"),
        }
    }

    fn joined<T>(what: &str, handle: std::thread::JoinHandle<T>) -> T {
        wait_until(&format!("{what} did not finish"), || handle.is_finished());
        handle.join().unwrap_or_else(|_| panic!("{what} panicked"))
    }

    /// Tenant A's commit, paused at `pause` on its own thread. Returns once it
    /// is paused there.
    fn paused_commit(gated: &GatedNode, pause: &Arc<BackendPause>) -> std::thread::JoinHandle<()> {
        pause.arm();
        let node = gated.node.clone();
        let committer = std::thread::spawn(move || commit_row(&node, TENANT_A, b"row", b"second"));
        assert!(
            pause.entered_within(STUCK),
            "tenant A's commit never reached its pause point"
        );
        committer
    }

    /// The worker's `call`, made exactly as the node worker makes it, on a
    /// thread of its own. Returns once the call has entered the node's
    /// opening; it cannot get further while the paused commit holds the
    /// database's locks it waits for.
    fn waiting_worker_call<T: Send + 'static>(
        node: &NodeStore,
        call: impl FnOnce(&NodeStore) -> T + Send + 'static,
    ) -> std::thread::JoinHandle<T> {
        let baseline = live_transactions(node);
        let worker = {
            let node = node.clone();
            std::thread::spawn(move || call(&node))
        };
        wait_until("the worker's call never entered the node database", || {
            entered_opening(node, baseline)
        });
        worker
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn every_tenant_reads_and_writes_while_the_worker_waits_for_a_commit_in_publication() {
        let gated = gated_node();
        let node = &gated.node;
        // Tenant A's commit stops halfway through its root publication,
        // holding the write gate and the commit gate.
        let release = ReleasePause(gated.backend.root_sync.clone());
        let committer = paused_commit(&gated, &gated.backend.root_sync);
        // The worker's warm step waits for the commit gate.
        let worker = waiting_worker_call(node, |node| node.body().db.warm_cache_if_needed(1));
        assert!(
            !worker.is_finished(),
            "the warm step passed the commit gate"
        );

        // The other tenant's registered read begins, reads and finishes.
        let entry = completes("a registered read of tenant B", {
            let node = node.clone();
            move || registered_read_of_tenant_b(&node)
        });
        assert_eq!(entry.as_deref(), Some(&b"tenant b catalog"[..]));
        // A read of tenant A reads the root the commit is replacing.
        let row = completes("a read of tenant A", {
            let node = node.clone();
            move || read_row(&node, TENANT_A, b"row")
        });
        assert_eq!(row.as_deref(), Some(&b"first"[..]));
        // The other tenant's write begins: it gets past the opening and is
        // counted as a foreground operation of the database, where it waits
        // for the write gate that every write of the node database waits for
        // while a commit is in progress.
        let activity = completes("a foreground activity sample", {
            let node = node.clone();
            move || node.foreground_activity().unwrap()
        });
        let writer = {
            let node = node.clone();
            std::thread::spawn(move || commit_row(&node, TENANT_B, b"row", b"second"))
        };
        wait_until("tenant B's write did not enter the database", || {
            node.foreground_activity()
                .is_some_and(|counted| counted != activity)
        });
        assert!(!writer.is_finished() && !committer.is_finished() && !worker.is_finished());

        // Once the commit completes, the write and the warm step follow.
        drop(release);
        joined("tenant A's commit", committer);
        joined("tenant B's write", writer);
        joined("the warm step", worker).unwrap();
        assert_eq!(
            read_row(node, TENANT_A, b"row").as_deref(),
            Some(&b"second"[..])
        );
        assert_eq!(
            read_row(node, TENANT_B, b"row").as_deref(),
            Some(&b"second"[..])
        );
        node.shutdown().await.unwrap();
        assert_eq!(gated.backend.closes.load(Ordering::Acquire), 1);
    }

    fn assert_status_calls_answer(node: &NodeStore) {
        // The node's maintenance status and foreground activity, which take
        // no lock of the database, answer; so does a maintenance step, which
        // finds the write gate held and returns at once.
        let status = completes("the storage maintenance status", {
            let node = node.clone();
            move || node.storage_maintenance_status()
        });
        assert_eq!(
            status.unwrap().phase,
            kasumi_kv::StorageCompactionPhase::Idle
        );
        let activity = completes("a foreground activity sample", {
            let node = node.clone();
            move || node.foreground_activity()
        });
        assert!(activity.is_some());
        let step = completes("a maintenance step", {
            let node = node.clone();
            move || {
                node.body()
                    .db
                    .run_maintenance(kasumi_kv::MaintenanceBudget {
                        units: 512,
                        mutations: 1,
                    })
            }
        });
        assert_eq!(step.unwrap(), kasumi_kv::MaintenanceStep::Busy);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn status_calls_answer_while_the_worker_waits_for_a_commit_in_staging() {
        let gated = gated_node();
        let node = &gated.node;
        let release = ReleasePause(gated.backend.data_sync.clone());
        let committer = paused_commit(&gated, &gated.backend.data_sync);
        // A warm step still needs the commit gate. The worker's status
        // read and both tenants' reads only need the selected state.
        let worker = waiting_worker_call(node, |node| node.body().db.warm_cache_if_needed(1));
        assert!(
            !worker.is_finished(),
            "the warm step passed the commit gate"
        );
        completes("the warm status", {
            let node = node.clone();
            move || node.body().db.cache_warmup_status()
        })
        .unwrap();
        let row = completes("a read of tenant A", {
            let node = node.clone();
            move || read_row(&node, TENANT_A, b"row")
        });
        assert_eq!(row.as_deref(), Some(&b"first"[..]));
        let entry = completes("a registered read of tenant B", {
            let node = node.clone();
            move || registered_read_of_tenant_b(&node)
        });
        assert_eq!(entry.as_deref(), Some(&b"tenant b catalog"[..]));
        assert_status_calls_answer(node);
        assert!(!committer.is_finished() && !worker.is_finished());

        drop(release);
        joined("tenant A's commit", committer);
        joined("the warm step", worker).unwrap();
        assert_eq!(
            read_row(node, TENANT_A, b"row").as_deref(),
            Some(&b"second"[..])
        );
        node.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn status_calls_answer_while_the_worker_waits_for_commit_settlement() {
        let gated = gated_node();
        let node = &gated.node;
        // During adoption the commit holds both gates and the KV state
        // lock. The opening must remain available to other status calls.
        let release = ReleasePause(gated.backend.settlement.clone());
        let committer = paused_commit(&gated, &gated.backend.settlement);
        // The worker's warm status read waits for the KV core lock.
        let worker = waiting_worker_call(node, |node| node.body().db.cache_warmup_status());
        assert!(
            !worker.is_finished(),
            "the warm status passed the KV core lock"
        );

        assert_status_calls_answer(node);
        assert!(!committer.is_finished() && !worker.is_finished());

        drop(release);
        joined("tenant A's commit", committer);
        joined("the warm status", worker).unwrap();
        assert_eq!(
            read_row(node, TENANT_A, b"row").as_deref(),
            Some(&b"second"[..])
        );
        node.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn close_seals_without_waiting_for_a_worker_call_and_settles_once_it_returns() {
        let gated = gated_node();
        let node = &gated.node;
        let release = ReleasePause(gated.backend.root_sync.clone());
        let committer = paused_commit(&gated, &gated.backend.root_sync);
        let worker = waiting_worker_call(node, |node| node.body().db.warm_cache_if_needed(1));

        // Close does not wait for the call. It seals the database at once and
        // waits for the call as for any admitted transaction, without
        // entering native close.
        let closed = completes("close", {
            let node = node.clone();
            move || node.opening.close().map_err(|error| error.kind())
        });
        assert_eq!(closed, Ok(DatabaseOpenSettlement::WaitingForTransactions));
        assert_eq!(gated.backend.closes.load(Ordering::Acquire), 0);
        // Sealed: new reads and writes, and the worker's next call, are refused.
        assert!(matches!(
            node.body().db.begin_read(),
            Err(kasumi_kv::TransactionError(
                kasumi_kv::StorageError::DatabaseClosed
            ))
        ));
        assert!(node.body().db.queue_registered_read().is_err());
        assert!(matches!(
            node.body().db.begin_write(),
            Err(kasumi_kv::TransactionError(
                kasumi_kv::StorageError::DatabaseClosed
            ))
        ));
        assert!(matches!(
            node.body().db.cache_warmup_status(),
            Err(kasumi_kv::StorageError::DatabaseClosed)
        ));
        assert_eq!(
            close_again(node),
            Ok(DatabaseOpenSettlement::WaitingForTransactions)
        );
        assert_eq!(gated.backend.closes.load(Ordering::Acquire), 0);

        // The commit, past its staging, completes; the warm step that waited
        // for its gate finds the database sealed.
        drop(release);
        joined("tenant A's commit", committer);
        assert!(matches!(
            joined("the warm step", worker),
            Err(kasumi_kv::StorageError::DatabaseClosed)
        ));
        // With no call left, the same close settles, once.
        assert_eq!(close_again(node), Ok(DatabaseOpenSettlement::Closed));
        assert_eq!(gated.backend.closes.load(Ordering::Acquire), 1);
        node.shutdown().await.unwrap();
        assert_eq!(gated.backend.closes.load(Ordering::Acquire), 1);
        let GatedNode {
            node,
            backend,
            scratch,
            _directory,
        } = gated;
        drop(node);
        // The commit that completed while close waited is durable.
        let reopened = NodeStore::open_with_backend(
            backend.inner.crash(),
            crate::test_utils::storage_admission(),
            scratch,
        )
        .unwrap();
        assert_eq!(
            read_row(&reopened, TENANT_A, b"row").as_deref(),
            Some(&b"second"[..])
        );
        assert_eq!(
            read_row(&reopened, TENANT_B, b"row").as_deref(),
            Some(&b"first"[..])
        );
        reopened.shutdown().await.unwrap();
    }

    fn close_again(node: &NodeStore) -> Result<DatabaseOpenSettlement, io::ErrorKind> {
        node.opening.close().map_err(|error| error.kind())
    }
}
