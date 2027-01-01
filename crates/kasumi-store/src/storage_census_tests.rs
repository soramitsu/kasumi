use super::*;
use crate::test_utils::TestDiskMemory;
use std::sync::atomic::{AtomicBool, AtomicUsize};

struct ActualOwner {
    ready: Arc<AtomicBool>,
    drops: Arc<AtomicUsize>,
    memory: Arc<TestDiskMemory>,
}
impl StoragePayload for ActualOwner {
    const KIND: StorageOwnerKind = StorageOwnerKind::Writer;
    fn drive(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }
}
impl Drop for ActualOwner {
    fn drop(&mut self) {
        assert_eq!(self.memory.snapshot().live_reservations, 1);
        assert_eq!(self.memory.storage_census().snapshot().servicing, 1);
        self.drops.fetch_add(1, Ordering::AcqRel);
    }
}
fn fixture_memory(capacity: usize) -> Arc<TestDiskMemory> {
    TestDiskMemory::new(1 << 20, capacity)
}

struct ReadyDatabase;
impl StoragePayload for ReadyDatabase {
    const KIND: StorageOwnerKind = StorageOwnerKind::Database;
    fn drive(&self) -> bool {
        true
    }
}
struct ReadyChild;
impl StoragePayload for ReadyChild {
    const KIND: StorageOwnerKind = StorageOwnerKind::Reader;
    fn drive(&self) -> bool {
        true
    }
}

#[test]
fn denied_child_registration_never_increments_parent_count() {
    let memory = fixture_memory(1);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let parent = memory
        .storage_census()
        .register_native(provider.clone(), 0, |_| ReadyDatabase)
        .unwrap();
    let constructed = AtomicBool::new(false);
    assert!(
        memory
            .storage_census()
            .register_child(provider, 0, &parent, || {
                constructed.store(true, Ordering::Release);
                ReadyChild
            })
            .is_err()
    );
    assert!(!constructed.load(Ordering::Acquire));
    assert_eq!(parent.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.storage_census().snapshot().databases, 0);
    assert_eq!(memory.snapshot().live_reservations, 0);
}

#[test]
fn child_registration_waits_for_parent_metadata_observation() {
    let memory = fixture_memory(2);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let parent = memory
        .storage_census()
        .register_native(provider.clone(), 0, |_| ReadyDatabase)
        .unwrap();
    let metadata = memory.storage_census().slots[parent.id().index]
        .metadata
        .lock()
        .unwrap();
    let (started_tx, started_rx) = std::sync::mpsc::sync_channel(0);
    let (completed_tx, completed_rx) = std::sync::mpsc::channel();
    let worker_memory = memory.clone();
    let worker_parent = parent.clone();
    let worker = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        let child =
            worker_memory
                .storage_census()
                .register_child(provider, 0, &worker_parent, || ReadyChild);
        completed_tx.send(()).unwrap();
        child
    });
    started_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    assert!(matches!(
        completed_rx.recv_timeout(std::time::Duration::from_millis(100)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    drop(metadata);
    completed_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let child = worker.join().unwrap().unwrap();
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    assert_eq!(child.retire(), StorageCensusDisposition::Retired);
    assert_eq!(parent.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.snapshot().live_reservations, 0);
}

#[test]
fn poisoned_parent_metadata_fences_child_registration() {
    let memory = fixture_memory(2);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let parent = memory
        .storage_census()
        .register_native(provider.clone(), 0, |_| ReadyDatabase)
        .unwrap();
    let index = parent.id().index;
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _metadata = memory.storage_census().slots[index]
            .metadata
            .lock()
            .unwrap();
        panic!("poison parent census metadata");
    }));
    let constructed = AtomicBool::new(false);
    let error = memory
        .storage_census()
        .register_child(provider, 0, &parent, || {
            constructed.store(true, Ordering::Release);
            ReadyChild
        })
        .err()
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(!constructed.load(Ordering::Acquire));
    assert!(memory.storage_census().fenced.load(Ordering::Acquire));
    assert_eq!(memory.snapshot().live_reservations, 1);
}

#[test]
fn panicked_child_constructor_retains_parent_and_both_leases() {
    let memory = fixture_memory(2);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let parent = memory
        .storage_census()
        .register_native(provider.clone(), 0, |_| ReadyDatabase)
        .unwrap();
    assert!(
        memory
            .storage_census()
            .register_child::<ReadyChild, _>(provider, 0, &parent, || {
                std::panic::panic_any(177_u64)
            })
            .is_err()
    );
    assert_eq!(parent.retire(), StorageCensusDisposition::Retained);
    assert_eq!(memory.storage_census().snapshot().databases, 1);
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    assert_eq!(memory.snapshot().live_reservations, 2);
}

#[test]
fn fixed_census_is_precharged_and_bound_to_the_exact_provider() {
    let memory = fixture_memory(2);
    assert_eq!(
        memory.snapshot().bookkeeping_bytes,
        TestDiskMemory::required_bookkeeping_bytes(2).unwrap()
    );
    assert_eq!(memory.snapshot().used_bytes, 0);
    assert_eq!(memory.storage_census().snapshot().capacity, 2);
    let foreign = fixture_memory(2);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = foreign.clone();
    let before = foreign.snapshot();
    let built = AtomicBool::new(false);
    let result = memory
        .storage_census()
        .register::<ActualOwner>(provider.clone(), 0, || {
            built.store(true, Ordering::Release);
            unreachable!()
        });
    assert!(result.is_err());
    assert!(!built.load(Ordering::Acquire));
    assert_eq!(foreign.snapshot(), before);
    assert!(memory.storage_census().bind_provider(&provider).is_err());
    assert!(StorageCensus::required_bytes(0).is_err());
    assert!(StorageCensus::required_bytes(usize::MAX).is_err());
}

#[test]
fn facade_cancellation_preserves_actual_owner_and_census_drives_later_retirement() {
    let memory = fixture_memory(1);
    let base = memory.snapshot();
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let ready = Arc::new(AtomicBool::new(false));
    let drops = Arc::new(AtomicUsize::new(0));
    let registration = memory
        .storage_census()
        .register(provider, 0, || ActualOwner {
            ready: ready.clone(),
            drops: drops.clone(),
            memory: memory.clone(),
        })
        .unwrap();
    let id = registration.id();
    let actual = std::ptr::from_ref(registration.owner());
    let held = memory.snapshot();
    assert!(held.used_bytes > base.used_bytes);
    assert_eq!(held.live_reservations, 1);
    drop(registration);
    assert_eq!(memory.storage_census().drain().unwrap().writers, 1);
    assert_eq!(drops.load(Ordering::Acquire), 0);
    assert_eq!(memory.snapshot(), held);
    {
        let metadata = memory.storage_census().slots[id.index]
            .metadata
            .lock()
            .unwrap();
        let Cell::Active { owner, .. } = &metadata.cell else {
            panic!("actual owner missing");
        };
        assert_eq!(Arc::as_ptr(owner).cast::<()>(), actual.cast::<()>());
    }
    ready.store(true, Ordering::Release);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retired
    );
    assert_eq!(drops.load(Ordering::Acquire), 1);
    assert_eq!(memory.snapshot().used_bytes, base.used_bytes);
    assert_eq!(memory.snapshot().live_reservations, 0);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Stale
    );
}

struct PanicOwner {
    cause: Mutex<Option<Panic>>,
    actual: Box<u64>,
    drops: Arc<AtomicUsize>,
}
impl StoragePayload for PanicOwner {
    const KIND: StorageOwnerKind = StorageOwnerKind::Database;
    fn drive(&self) -> bool {
        std::panic::resume_unwind(self.cause.lock().unwrap().take().unwrap())
    }
}
impl Drop for PanicOwner {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::AcqRel);
    }
}

#[test]
fn settlement_unwind_keeps_the_actual_owner_and_exact_original_payload() {
    let memory = fixture_memory(1);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let original = Box::new(717_u64);
    let original_address = std::ptr::from_ref(original.as_ref());
    let drops = Arc::new(AtomicUsize::new(0));
    let registration = memory
        .storage_census()
        .register_native(provider, 0, |_| PanicOwner {
            cause: Mutex::new(Some(original)),
            actual: Box::new(919),
            drops: drops.clone(),
        })
        .unwrap();
    let id = registration.id();
    let actual_address = std::ptr::from_ref(registration.owner().actual.as_ref());
    let owner_address = std::ptr::from_ref(registration.owner());
    let held = memory.snapshot();
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    assert_eq!(
        std::ptr::from_ref(registration.owner().actual.as_ref()),
        actual_address
    );
    assert_eq!(*registration.owner().actual, 919);
    drop(registration);
    assert_eq!(memory.snapshot(), held);
    assert_eq!(drops.load(Ordering::Acquire), 0);
    let observation = memory.storage_census().observation(id).unwrap();
    assert_eq!(observation.phase(), StorageCensusPanicPhase::Drive);
    assert_eq!(
        std::ptr::from_ref(observation.payload().downcast_ref::<u64>().unwrap()),
        original_address
    );
    drop(observation);
    {
        let metadata = memory.storage_census().slots[id.index]
            .metadata
            .lock()
            .unwrap();
        let Cell::Active { owner, .. } = &metadata.cell else {
            panic!("actual owner missing");
        };
        assert_eq!(Arc::as_ptr(owner).cast::<()>(), owner_address.cast::<()>());
    }
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    assert_eq!(memory.storage_census().snapshot().retained_panics, 1);
    assert_eq!(drops.load(Ordering::Acquire), 0);
}

struct DestructorPanic {
    drops: Arc<AtomicUsize>,
}
impl StoragePayload for DestructorPanic {
    const KIND: StorageOwnerKind = StorageOwnerKind::Writer;
    fn drive(&self) -> bool {
        true
    }
}
impl Drop for DestructorPanic {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::AcqRel);
        std::panic::panic_any(123_u64);
    }
}
#[test]
fn payload_destructor_panic_keeps_original_and_charge_and_never_replays() {
    let memory = fixture_memory(1);
    let drops = Arc::new(AtomicUsize::new(0));
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let registration = memory
        .storage_census()
        .register(provider, 0, || DestructorPanic {
            drops: drops.clone(),
        })
        .unwrap();
    let id = registration.id();
    let held = memory.snapshot();
    assert_eq!(registration.retire(), StorageCensusDisposition::Retained);
    assert_eq!(memory.snapshot(), held);
    let observation = memory.storage_census().observation(id).unwrap();
    assert_eq!(
        observation.phase(),
        StorageCensusPanicPhase::PayloadDisposal
    );
    assert_eq!(observation.payload().downcast_ref::<u64>(), Some(&123));
    drop(observation);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retained
    );
    assert_eq!(drops.load(Ordering::Acquire), 1);
}

#[test]
fn hard_capacity_and_byte_denial_precede_owner_construction() {
    let base = TestDiskMemory::required_bookkeeping_bytes(1).unwrap();
    let owner_bytes = disk_memory::arc::<ActualOwner>().unwrap();
    let required = TestDiskMemory::required_reservation_bytes(owner_bytes).unwrap();
    let memory = TestDiskMemory::new(base + required - 1, 1);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let called = AtomicBool::new(false);
    assert!(
        memory
            .storage_census()
            .register::<ActualOwner>(provider, 0, || {
                called.store(true, Ordering::Release);
                unreachable!()
            })
            .is_err()
    );
    assert!(!called.load(Ordering::Acquire));
    assert_eq!(memory.snapshot().bookkeeping_bytes, base);
    assert_eq!(memory.snapshot().used_bytes, 0);
    assert_eq!(memory.storage_census().snapshot().writers, 0);
}

#[test]
fn constructor_unwind_is_classified_before_dispatch_and_keeps_exact_payload() {
    let memory = fixture_memory(1);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let original = Box::new(181_u64);
    let address = std::ptr::from_ref(original.as_ref());
    assert!(
        memory
            .storage_census()
            .register::<ActualOwner>(provider, 0, || { std::panic::resume_unwind(original) })
            .is_err()
    );
    let census = memory.storage_census();
    let snapshot = census.snapshot();
    assert_eq!(snapshot.writers, 1);
    assert_eq!(snapshot.databases, 0);
    assert_eq!(memory.snapshot().live_reservations, 1);
    let id = census.owner_at(0).unwrap();
    let report = census.observation(id).unwrap();
    assert_eq!(report.phase(), StorageCensusPanicPhase::Construction);
    assert_eq!(
        std::ptr::from_ref(report.payload().downcast_ref::<u64>().unwrap()),
        address
    );
    drop(report);
    assert_eq!(census.drain_owner(id), StorageCensusDisposition::Retained);
}

struct ReadyOwner(Arc<AtomicUsize>);
impl StoragePayload for ReadyOwner {
    const KIND: StorageOwnerKind = StorageOwnerKind::Writer;
    fn drive(&self) -> bool {
        true
    }
}
impl Drop for ReadyOwner {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}
#[test]
fn retained_original_observation_never_holds_metadata_or_stalls_another_owner() {
    let memory = fixture_memory(2);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let bad = memory
        .storage_census()
        .register(provider.clone(), 0, || DestructorPanic {
            drops: Arc::new(AtomicUsize::new(0)),
        })
        .unwrap();
    let id = bad.id();
    assert_eq!(bad.retire(), StorageCensusDisposition::Retained);
    let observation = memory.storage_census().observation(id).unwrap();
    let drops = Arc::new(AtomicUsize::new(0));
    let good = memory
        .storage_census()
        .register(provider, 0, || ReadyOwner(drops.clone()))
        .unwrap();
    drop(good);
    let snapshot = memory.storage_census().drain().unwrap();
    assert_eq!(snapshot.writers, 1);
    assert_eq!(snapshot.retained_panics, 1);
    assert_eq!(drops.load(Ordering::Acquire), 1);
    assert_eq!(observation.payload().downcast_ref::<u64>(), Some(&123));
}

struct PausedDrive {
    entered: std::sync::mpsc::Sender<()>,
    resume: Mutex<std::sync::mpsc::Receiver<()>>,
    drops: Arc<AtomicUsize>,
}
impl StoragePayload for PausedDrive {
    const KIND: StorageOwnerKind = StorageOwnerKind::Writer;
    fn drive(&self) -> bool {
        self.entered.send(()).unwrap();
        self.resume.lock().unwrap().recv().unwrap();
        true
    }
}
impl Drop for PausedDrive {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::AcqRel);
    }
}
#[test]
fn post_drive_metadata_contention_keeps_completion_in_fixed_slot_without_waiting() {
    // The synthetic pause positions another thread at the exact post-effect
    // metadata boundary; concrete production drivers use try_lock themselves.
    let memory = fixture_memory(1);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let (entered, observed) = std::sync::mpsc::channel();
    let (resume, receiver) = std::sync::mpsc::channel();
    let drops = Arc::new(AtomicUsize::new(0));
    let registration = memory
        .storage_census()
        .register(provider, 0, || PausedDrive {
            entered,
            resume: Mutex::new(receiver),
            drops: drops.clone(),
        })
        .unwrap();
    let id = registration.id();
    drop(registration);
    let worker_memory = memory.clone();
    let worker = std::thread::spawn(move || worker_memory.storage_census().drain_owner(id));
    observed
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let metadata = memory.storage_census().slots[id.index]
        .metadata
        .lock()
        .unwrap();
    resume.send(()).unwrap();
    assert_eq!(worker.join().unwrap(), StorageCensusDisposition::Retained);
    assert_eq!(
        memory.storage_census().slots[id.index]
            .pending
            .load(Ordering::Acquire),
        DRIVE_SETTLED
    );
    assert!(matches!(
        metadata.cell,
        Cell::Active {
            servicing: true,
            ..
        }
    ));
    assert_eq!(drops.load(Ordering::Acquire), 0);
    assert_eq!(memory.snapshot().live_reservations, 1);
    drop(metadata);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retired
    );
    assert_eq!(drops.load(Ordering::Acquire), 1);
}

#[test]
fn explicit_retirement_does_not_retry_real_retained_payloads() {
    struct HeldPayload(Arc<AtomicUsize>, Arc<AtomicBool>);
    impl StoragePayload for HeldPayload {
        const KIND: StorageOwnerKind = StorageOwnerKind::Reader;
        fn drive(&self) -> bool {
            self.0.fetch_add(1, Ordering::AcqRel);
            self.1.load(Ordering::Acquire)
        }
    }
    let memory = fixture_memory(1);
    let calls = Arc::new(AtomicUsize::new(0));
    let ready = Arc::new(AtomicBool::new(false));
    let owner = memory
        .storage_census()
        .register(memory.clone(), 0, || {
            HeldPayload(calls.clone(), ready.clone())
        })
        .unwrap();
    let id = owner.id();
    let progress = owner.retire_progress();
    assert_eq!(progress, StorageRetirementProgress::Retained);
    let result = memory.storage_census().complete_owner_until(
        id,
        progress,
        std::time::Instant::now() + crate::NATIVE_READ_TIMEOUT,
        StorageCompletionGoal::ReaderRetirement,
        || panic!("real retained is not transient"),
    );
    assert_eq!(result, StorageCensusDisposition::Retained);
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    ready.store(true, Ordering::Release);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retired
    );
    assert_eq!(memory.snapshot().live_reservations, 0);
}

/// A state another thread only inspects is not custody: explicit completion
/// drives the owner again instead of reporting it retained.
#[test]
fn explicit_retirement_waits_for_a_contended_drive() {
    struct Inspected(Arc<AtomicUsize>);
    impl StoragePayload for Inspected {
        const KIND: StorageOwnerKind = StorageOwnerKind::Reader;
        fn drive(&self) -> bool {
            self.drive_observed() == StorageDrive::Settled
        }
        fn drive_observed(&self) -> StorageDrive {
            if self.0.fetch_add(1, Ordering::AcqRel) < 2 {
                StorageDrive::Contended
            } else {
                StorageDrive::Settled
            }
        }
    }
    let memory = fixture_memory(1);
    let drives = Arc::new(AtomicUsize::new(0));
    let owner = memory
        .storage_census()
        .register(memory.clone(), 0, || Inspected(drives.clone()))
        .unwrap();
    let id = owner.id();
    let progress = owner.retire_progress();
    assert_eq!(progress, StorageRetirementProgress::InProgress);
    assert_eq!(drives.load(Ordering::Acquire), 1);
    let mut waits = 0;
    assert_eq!(
        memory.storage_census().complete_owner_until(
            id,
            progress,
            std::time::Instant::now() + crate::NATIVE_READ_TIMEOUT,
            StorageCompletionGoal::ReaderRetirement,
            || waits += 1,
        ),
        StorageCensusDisposition::Retired
    );
    assert_eq!((waits, drives.load(Ordering::Acquire)), (2, 3));
    assert_eq!(memory.storage_census().snapshot().readers, 0);
    assert_eq!(memory.snapshot().live_reservations, 0);
}

/// A drainer that drove the owner before its last facade released it leaves a
/// refusal behind when it loses the metadata lock. The retirement that follows
/// the release reads its own drive, not that one.
#[test]
fn retirement_after_release_ignores_an_earlier_drainers_refusal() {
    struct HeldUntilReleased {
        released: Arc<AtomicBool>,
        entered: std::sync::mpsc::Sender<()>,
        resume: Mutex<std::sync::mpsc::Receiver<()>>,
        drives: Arc<AtomicUsize>,
    }
    impl StoragePayload for HeldUntilReleased {
        const KIND: StorageOwnerKind = StorageOwnerKind::Reader;
        fn drive(&self) -> bool {
            let settled = self.released.load(Ordering::Acquire);
            if self.drives.fetch_add(1, Ordering::AcqRel) == 0 {
                self.entered.send(()).unwrap();
                self.resume.lock().unwrap().recv().unwrap();
            }
            settled
        }
    }
    let memory = fixture_memory(1);
    let (entered, observed) = std::sync::mpsc::channel();
    let (resume, receiver) = std::sync::mpsc::channel();
    let released = Arc::new(AtomicBool::new(false));
    let drives = Arc::new(AtomicUsize::new(0));
    let owner = memory
        .storage_census()
        .register(memory.clone(), 0, || HeldUntilReleased {
            released: released.clone(),
            entered,
            resume: Mutex::new(receiver),
            drives: drives.clone(),
        })
        .unwrap();
    let id = owner.id();
    let worker_memory = memory.clone();
    let worker = std::thread::spawn(move || worker_memory.storage_census().drain_owner(id));
    observed
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    // The drainer has already seen the owner held; it loses the metadata lock
    // and leaves that result in the slot.
    memory
        .storage_census()
        .with_owner_metadata_held_for_test(id, || {
            resume.send(()).unwrap();
            assert_eq!(worker.join().unwrap(), StorageCensusDisposition::Retained);
        });
    assert_eq!(
        memory.storage_census().slots[id.index]
            .pending
            .load(Ordering::Acquire),
        DRIVE_BUSY
    );
    released.store(true, Ordering::Release);
    assert_eq!(owner.retire_progress(), StorageRetirementProgress::Retired);
    assert_eq!(drives.load(Ordering::Acquire), 2);
    assert_eq!(memory.snapshot().live_reservations, 0);
}

#[test]
fn explicit_retirement_distinguishes_poisoned_metadata_from_contention() {
    let memory = fixture_memory(1);
    let owner = memory
        .storage_census()
        .register(memory.clone(), 0, || ReadyChild)
        .unwrap();
    let id = owner.id();
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _guard = memory.storage_census().slots[id.index]
            .metadata
            .lock()
            .unwrap();
        panic!("poison exact retained metadata");
    }));
    let progress = owner.retire_progress();
    assert_eq!(progress, StorageRetirementProgress::Retained);
    assert_eq!(
        memory.storage_census().complete_owner_until(
            id,
            progress,
            std::time::Instant::now() + crate::NATIVE_READ_TIMEOUT,
            StorageCompletionGoal::ReaderRetirement,
            || panic!("poison cannot be waited away")
        ),
        StorageCensusDisposition::Retained
    );
    assert_eq!(memory.snapshot().live_reservations, 1);
}

#[test]
fn explicit_retirement_expiry_does_not_start_another_progress_pass() {
    let memory = fixture_memory(1);
    let owner = memory
        .storage_census()
        .register(memory.clone(), 0, || ReadyChild)
        .unwrap();
    let id = owner.id();
    let progress = memory
        .storage_census()
        .with_owner_metadata_held_for_test(id, || owner.retire_progress());
    assert_eq!(progress, StorageRetirementProgress::MetadataBusy);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1);
    let result = memory.storage_census().complete_owner_until(
        id,
        progress,
        deadline,
        StorageCompletionGoal::ReaderRetirement,
        || {
            while std::time::Instant::now() < deadline {
                std::thread::yield_now();
            }
        },
    );
    assert_eq!(result, StorageCensusDisposition::Retained);
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    assert_eq!(
        memory.storage_census().drain_owner(id),
        StorageCensusDisposition::Retired
    );
    assert_eq!(memory.snapshot().live_reservations, 0);
}

#[test]
fn explicit_retirement_of_exact_generation_never_drives_reused_slot() {
    let memory = fixture_memory(1);
    let owner = memory
        .storage_census()
        .register(memory.clone(), 0, || ReadyChild)
        .unwrap();
    let id = owner.id();
    assert_eq!(owner.retire(), StorageCensusDisposition::Retired);
    let successor = memory
        .storage_census()
        .register(memory.clone(), 0, || ReadyChild)
        .unwrap();
    assert_ne!(id, successor.id());
    let progress = memory.storage_census().retirement_progress(id);
    assert_eq!(progress, StorageRetirementProgress::Stale);
    assert_eq!(
        memory.storage_census().complete_owner_until(
            id,
            progress,
            std::time::Instant::now() + crate::NATIVE_READ_TIMEOUT,
            StorageCompletionGoal::ReaderRetirement,
            || panic!("already retired")
        ),
        StorageCensusDisposition::Retired
    );
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    assert_eq!(successor.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.snapshot().live_reservations, 0);
}

#[test]
fn explicit_admission_lookup_preserves_deadline_and_exact_owner_identity() {
    let memory = fixture_memory(1);
    let owner = memory
        .storage_census()
        .register(memory.clone(), 0, || ReadyChild)
        .unwrap();
    let id = owner.id();
    let blocked = memory
        .storage_census()
        .with_owner_metadata_held_for_test(id, || {
            memory
                .storage_census()
                .admit_retained_until::<ReadyChild>(
                    memory.clone(),
                    id,
                    std::time::Instant::now() + std::time::Duration::from_millis(20),
                )
                .err()
                .unwrap()
                .kind()
        });
    assert_eq!(blocked, io::ErrorKind::TimedOut);
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    let wrong_kind = memory
        .storage_census()
        .admit_retained_until::<ReadyDatabase>(
            memory.clone(),
            id,
            std::time::Instant::now() + crate::NATIVE_READ_TIMEOUT,
        )
        .err()
        .unwrap();
    assert_eq!(wrong_kind.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(owner.retire(), StorageCensusDisposition::Retired);
    let successor = memory
        .storage_census()
        .register(memory.clone(), 0, || ReadyChild)
        .unwrap();
    let stale = memory
        .storage_census()
        .admit_retained_until::<ReadyChild>(
            memory.clone(),
            id,
            std::time::Instant::now() + crate::NATIVE_READ_TIMEOUT,
        )
        .err()
        .unwrap();
    assert_eq!(stale.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(memory.storage_census().snapshot().readers, 1);
    assert_eq!(successor.retire(), StorageCensusDisposition::Retired);
    assert_eq!(memory.snapshot().live_reservations, 0);
}

#[test]
fn explicit_admission_lookup_fences_poison_without_waiting_or_reopening() {
    let memory = fixture_memory(1);
    let owner = memory
        .storage_census()
        .register(memory.clone(), 0, || ReadyChild)
        .unwrap();
    let id = owner.id();
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _guard = memory.storage_census().slots[id.index]
            .metadata
            .lock()
            .unwrap();
        panic!("poison exact admission metadata");
    }));
    let failure = memory
        .storage_census()
        .admit_retained_until::<ReadyChild>(
            memory.clone(),
            id,
            std::time::Instant::now() + crate::NATIVE_READ_TIMEOUT,
        )
        .err()
        .unwrap();
    assert_eq!(failure.kind(), io::ErrorKind::InvalidData);
    assert!(memory.storage_census().fenced.load(Ordering::Acquire));
    assert_eq!(memory.snapshot().live_reservations, 1);
    drop(owner);
    assert_eq!(memory.snapshot().live_reservations, 1);
}

#[test]
fn occupancy_bits_follow_claims_and_vacates_so_sweeps_skip_only_vacant_slots() {
    // Three bitmap words, the last one partial.
    let memory = TestDiskMemory::new(1 << 24, 130);
    let provider: Arc<dyn NodeDiskMemoryAdmission> = memory.clone();
    let census = memory.storage_census();
    assert_eq!(census.occupied_indices().count(), 0);
    let parent = census
        .register_native(provider.clone(), 0, |_| ReadyDatabase)
        .unwrap();
    let mut owners = Vec::new();
    for index in 0..129usize {
        owners.push(if index % 2 == 0 {
            census
                .register_child(provider.clone(), 0, &parent, || ReadyChild)
                .unwrap()
        } else {
            census.register(memory.clone(), 0, || ReadyChild).unwrap()
        });
    }
    let occupied = |census: &StorageCensus| census.occupied_indices().collect::<Vec<_>>();
    assert_eq!(occupied(census), (0..130).collect::<Vec<_>>());
    // Retire a scattered subset; the bits of exactly those slots clear.
    let mut expected: Vec<usize> = (0..130).collect();
    for (at, owner) in owners.into_iter().enumerate() {
        if at % 3 == 0 {
            let index = owner.id().index;
            assert_eq!(owner.retire(), StorageCensusDisposition::Retired);
            expected.retain(|occupied| *occupied != index);
        } else {
            // A dropped facade leaves its cell claimed for the census to retire.
            drop(owner);
        }
    }
    assert_eq!(occupied(census), expected);
    for index in 0..census.capacity() {
        assert_eq!(census.owner_at(index).is_some(), expected.contains(&index));
    }
    for _ in 0..8 {
        if census
            .occupied_indices()
            .all(|index| index == parent.id().index)
        {
            break;
        }
        census.drain();
    }
    assert_eq!(occupied(census), vec![parent.id().index]);
    assert_eq!(parent.retire(), StorageCensusDisposition::Retired);
    assert_eq!(census.occupied_indices().count(), 0);
    assert_eq!(census.snapshot().readers, 0);
    assert_eq!(memory.snapshot().live_reservations, 0);
}

#[test]
fn full_census_refuses_before_construction_then_reuses_lowest_holes_across_words() {
    // Leave byte headroom for all 130 grants so it is the slot limit we hit.
    let memory = TestDiskMemory::new(1 << 24, 130);
    let census = memory.storage_census();
    let vacant = || census.registration_candidates().map(|(i, _)| i);
    assert!(vacant().eq(0..130));
    let parent = census
        .register_native(memory.clone(), 0, |_| ReadyDatabase)
        .unwrap();
    for i in 1..129 {
        // Cancelling the facade keeps this cell and its lease occupied.
        let owner = census.register(memory.clone(), 0, || ReadyChild).unwrap();
        assert_eq!(owner.id().index, i);
    }
    assert!(vacant().eq([129]));
    // The last preclaim fills the bitmap before it asks for its lease. This
    // leaves one grant for ordinary admission to take and then roll back.
    let probe = NativeConstructorProbe::prepare(memory.clone(), 1).unwrap();
    assert_eq!(vacant().next(), None);
    let mut expected = memory.snapshot();
    let native = census
        .register_native::<ReadyDatabase>(memory.clone(), 0, |_| panic!("no receiver available"));
    assert!(matches!(
        native,
        Err(NativeConstructorFailure::Preclaim(e)) if e.kind() == io::ErrorKind::WouldBlock
    ));
    assert_eq!(memory.snapshot(), expected);
    let child = census.register_child::<ReadyChild, _>(memory.clone(), 0, &parent, || {
        panic!("no slot available")
    });
    assert!(matches!(child, Err(e) if e.kind() == io::ErrorKind::WouldBlock));
    expected.attempts += 1;
    assert_eq!(memory.snapshot(), expected);
    assert_eq!(census.child_count_for_test(parent.id()), Some(0));
    assert!(probe.run());
    assert_eq!(probe.cleanup(), StorageCensusDisposition::Retired);

    for index in [128, 127, 64, 63] {
        let id = census.owner_at(index).unwrap();
        assert_eq!(census.drain_owner(id), StorageCensusDisposition::Retired);
    }
    let holes = [63, 64, 127, 128, 129];
    assert!(vacant().eq(holes));
    for index in holes {
        let id = if index % 2 == 0 {
            census
                .register(memory.clone(), 0, || ReadyChild)
                .unwrap()
                .id()
        } else {
            census
                .register_native(memory.clone(), 0, |_| ReadyDatabase)
                .unwrap()
                .id()
        };
        assert_eq!(id.index, index);
        assert_eq!(census.owner_at(index), Some(id));
    }
    assert_eq!(vacant().next(), None);
    assert_eq!(parent.retire(), StorageCensusDisposition::Retired);
    census.drain().unwrap();
    assert!(vacant().eq(0..130));
    assert_eq!(memory.snapshot().live_reservations, 0);
    assert_eq!(memory.snapshot().used_bytes, 0);
}

#[test]
fn registration_skips_poisoned_and_busy_candidates_without_claiming_them() {
    let memory = fixture_memory(4);
    let census = memory.storage_census();
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _guard = census.slots[0].metadata.lock().unwrap();
        panic!("poison vacant metadata");
    }));
    let busy = census.slots[1].metadata.lock().unwrap();
    let receiver = census.slots[2].native_constructor.lock();
    let native = census
        .register_native(memory.clone(), 0, |_| ReadyDatabase)
        .unwrap();
    assert_eq!(native.id().index, 3);
    let ordinary = census.register(memory.clone(), 0, || ReadyChild).unwrap();
    assert_eq!(ordinary.id().index, 2);
    assert!(census.occupied_indices().eq([2, 3]));
    assert!(!census.fenced.load(Ordering::Acquire));
    drop(receiver);
    drop(busy);
    assert_eq!(ordinary.retire(), StorageCensusDisposition::Retired);
    assert_eq!(native.retire(), StorageCensusDisposition::Retired);
    assert_eq!(census.occupied_indices().count(), 0);
    assert_eq!(memory.snapshot().live_reservations, 0);
}

#[test]
fn concurrent_claims_leave_one_exact_owner_and_lease_per_slot() {
    const N: usize = 8;
    let memory = fixture_memory(N);
    let census = memory.storage_census();
    let start = std::sync::Barrier::new(N);
    let mut ids = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..N)
            .map(|i| {
                let memory = memory.clone();
                let start = &start;
                scope.spawn(move || {
                    start.wait();
                    if i % 2 == 0 {
                        census.register(memory, 0, || ReadyChild).unwrap().id()
                    } else {
                        census
                            .register_native(memory, 0, |_| ReadyDatabase)
                            .unwrap()
                            .id()
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });
    ids.sort_unstable_by_key(|id| id.index);
    assert_eq!(memory.snapshot().live_reservations, N);
    assert!(census.occupied_indices().eq(0..N));
    for (i, id) in ids.into_iter().enumerate() {
        assert_eq!(census.owner_at(i), Some(id));
        assert_eq!(census.drain_owner(id), StorageCensusDisposition::Retired);
    }
    assert_eq!(memory.snapshot().live_reservations, 0);
    assert_eq!(memory.snapshot().used_bytes, 0);
    assert_eq!(census.occupied_indices().count(), 0);
}
