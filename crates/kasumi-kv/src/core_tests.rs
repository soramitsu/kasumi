use super::*;
use crate::group::InMemoryGroup;
use std::sync::atomic::AtomicU64;

const GROUP: [u8; 16] = [0x63; 16];

struct Admission {
    failed: AtomicBool,
    panic_check: AtomicBool,
    checks_before_panic: AtomicUsize,
    panic_reserve: AtomicBool,
    notifications: AtomicUsize,
    limit: AtomicU64,
    deny_cache_growth: AtomicBool,
    cache_denials: AtomicUsize,
    admission_pause: std::sync::OnceLock<std::sync::Barrier>,
}
impl Admission {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            failed: AtomicBool::new(false),
            panic_check: AtomicBool::new(false),
            checks_before_panic: AtomicUsize::new(0),
            panic_reserve: AtomicBool::new(false),
            notifications: AtomicUsize::new(0),
            limit: AtomicU64::new(u64::MAX),
            deny_cache_growth: AtomicBool::new(false),
            cache_denials: AtomicUsize::new(0),
            admission_pause: Default::default(),
        })
    }
}
impl StorageAdmission for Admission {
    fn check_owner(&self) -> Result<(), OwnerFailed> {
        if self.panic_check.load(Ordering::Acquire) {
            let skipped =
                self.checks_before_panic
                    .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
            assert!(skipped.is_ok(), "owner check payload");
        }
        if self.failed.load(Ordering::Acquire) {
            Err(OwnerFailed)
        } else {
            Ok(())
        }
    }
    fn reserve_workspace(&self, bytes: u64) -> Result<Box<dyn ResidentLease>, AdmissionError> {
        assert!(
            !self.panic_reserve.load(Ordering::Acquire),
            "workspace admission payload"
        );
        self.check_owner()
            .map_err(|_| AdmissionError::OwnerFailed)?;
        if bytes == PreparedPointRead::shell_request_bytes()
            && let Some(pause) = self.admission_pause.get()
        {
            pause.wait();
            pause.wait();
        }
        if bytes > self.limit.load(Ordering::Acquire) {
            Err(AdmissionError::CapacityDenied)
        } else {
            Ok(Box::new(()))
        }
    }
    fn reserve_growth(&self, _: u64, _: u64) -> Result<(), AdmissionError> {
        Ok(())
    }
    fn settle_growth(&self, _: u64) -> Result<(), OwnerFailed> {
        Ok(())
    }
    fn owner_failed(&self) {
        self.notifications.fetch_add(1, Ordering::AcqRel);
    }

    crate::cache_test::cache_memory_methods!(crate::cache_test);
}
impl crate::cache_test::Provider for Admission {
    fn acquire_cache(&self, bytes: u64, first: bool) -> Result<(), crate::AdmissionError> {
        if !first && self.deny_cache_growth.load(Ordering::Acquire) {
            self.cache_denials.fetch_add(1, Ordering::AcqRel);
            return Err(AdmissionError::CapacityDenied);
        }
        if bytes > self.limit.load(Ordering::Acquire) {
            Err(AdmissionError::CapacityDenied)
        } else {
            Ok(())
        }
    }
}

fn core(group: InMemoryGroup, admission: Arc<Admission>) -> Core {
    Core::create_with_backend(
        group,
        admission,
        GROUP,
        CacheConfig {
            byte_limit: 4 << 20,
        },
    )
    .unwrap()
}
fn seed(core: &Core) {
    core.commit(&[
        Operation::create_table("rows"),
        Operation::put("rows", b"a", b"old"),
    ])
    .unwrap();
}

#[test]
fn explicit_run_reports_capacity_deferral_without_spinning() {
    let admission = Admission::new();
    let c = core(InMemoryGroup::new(), admission.clone());
    c.commit(&[
        Operation::create_table("rows"),
        Operation::put("rows", b"a", vec![7; 4096]),
    ])
    .unwrap();
    c.seal_files_for_test().unwrap();
    c.request_compaction().unwrap();
    // Every maintenance batch needs its fixed abort/replay workspace; refuse
    // it. One explicit call reports the deferral instead of retrying.
    admission.limit.store(
        crate::segment::maintenance_workspace_bytes() - 1,
        Ordering::Release,
    );
    let budget = crate::MaintenanceBudget {
        units: 1 << 20,
        mutations: 1 << 20,
    };
    let first = c.run_maintenance(budget).unwrap();
    assert_eq!(first.deferred, Some(crate::MaintenanceDeferral::Capacity));
    assert_eq!(first.phase, crate::StorageCompactionPhase::Evacuating);
    assert!(first.units < 8, "{first:?}");
    assert!(!c.is_fenced());
    // Within the backoff an explicit call does no work and returns at once.
    let backed_off = c.run_maintenance(budget).unwrap();
    assert_eq!((backed_off.units, backed_off.mutations), (0, 0));
    assert_eq!(
        backed_off.deferred,
        Some(crate::MaintenanceDeferral::Capacity)
    );
    let status = c.maintenance_status().unwrap();
    assert_eq!(status.capacity_deferrals_total, 1);
    assert_eq!(
        status.last_deferral,
        Some(crate::MaintenanceDeferral::Capacity)
    );
    admission.limit.store(u64::MAX, Ordering::Release);
    let cycle = c.complete_cycle_for_test().unwrap();
    assert_eq!(cycle.relocated_bytes, 4096);
    let current = c.snapshot().unwrap();
    assert_eq!(
        c.get_admitted(&current, "rows", b"a", 4096)
            .unwrap()
            .unwrap()
            .as_bytes(),
        vec![7; 4096]
    );
    assert!(!c.is_fenced());
    assert_eq!(c.maintenance_status().unwrap().last_deferral, None);
}

#[test]
fn request_clears_a_deferral_backoff_and_starts_a_cycle_below_the_growth_threshold() {
    let admission = Admission::new();
    let c = core(InMemoryGroup::new(), admission.clone());
    c.commit(&[
        Operation::create_table("rows"),
        Operation::put("rows", b"a", vec![7; 4096]),
    ])
    .unwrap();
    c.seal_files_for_test().unwrap();
    let budget = crate::MaintenanceBudget {
        units: 1 << 20,
        mutations: 1 << 20,
    };
    // Nothing is due below the growth threshold.
    let idle = c.run_maintenance(budget).unwrap();
    assert!(idle.idle, "{idle:?}");
    let before = c.maintenance_status().unwrap();
    assert!(before.measured);
    assert_eq!(
        (before.phase, before.cycle),
        (crate::StorageCompactionPhase::Idle, 0)
    );
    assert!(
        before.segment_bytes + before.arena_bytes < before.trigger_bytes,
        "{before:?}"
    );
    // A requested cycle whose workspace is refused defers and backs off.
    c.request_compaction().unwrap();
    admission.limit.store(
        crate::segment::maintenance_workspace_bytes() - 1,
        Ordering::Release,
    );
    let deferred = c.run_maintenance(budget).unwrap();
    assert_eq!(
        deferred.deferred,
        Some(crate::MaintenanceDeferral::Capacity)
    );
    admission.limit.store(u64::MAX, Ordering::Release);
    let skipped = c.run_maintenance(budget).unwrap();
    assert_eq!((skipped.units, skipped.mutations), (0, 0));
    assert_eq!(skipped.deferred, Some(crate::MaintenanceDeferral::Capacity));
    // A new request clears the backoff: the very next step runs.
    c.request_compaction().unwrap();
    let resumed = c.run_maintenance(budget).unwrap();
    assert_eq!(resumed.deferred, None, "{resumed:?}");
    assert!(resumed.units + resumed.mutations > 0, "{resumed:?}");
    let mut finished = c.maintenance_status().unwrap();
    for _ in 0..1_000 {
        if finished.phase == crate::StorageCompactionPhase::Idle {
            break;
        }
        assert_eq!(c.run_maintenance(budget).unwrap().deferred, None);
        finished = c.maintenance_status().unwrap();
    }
    assert_eq!(
        (finished.phase, finished.cycle),
        (crate::StorageCompactionPhase::Idle, 1)
    );
    assert!(!finished.requested);
    // Below the new threshold, a request alone starts the next cycle.
    c.commit(&[Operation::put("rows", b"b", vec![8; 4096])])
        .unwrap();
    c.seal_files_for_test().unwrap();
    let measured = c.run_maintenance(budget).unwrap();
    assert!(measured.idle, "{measured:?}");
    let below = c.maintenance_status().unwrap();
    assert!(
        below.segment_bytes + below.arena_bytes < below.trigger_bytes,
        "{below:?}"
    );
    c.request_compaction().unwrap();
    let started = c.run_maintenance(crate::MaintenanceBudget {
        units: 1,
        mutations: 1,
    });
    assert_eq!(started.unwrap().deferred, None);
    let cycle = c.maintenance_status().unwrap();
    assert!(
        cycle.cycle == 2 || cycle.phase != crate::StorageCompactionPhase::Idle,
        "{cycle:?}"
    );
}

#[test]
fn maintenance_status_is_published_by_each_step_and_read_without_the_state_lock() {
    let c = core(InMemoryGroup::new(), Admission::new());
    c.commit(&[
        Operation::create_table("rows"),
        Operation::put("rows", b"a", vec![7; 4096]),
    ])
    .unwrap();
    c.seal_files_for_test().unwrap();
    let computed = || {
        c.shared
            .run(CoreError::panicked, |state| {
                state.disk()?.maintenance_status()
            })
            .unwrap()
    };
    assert_eq!(c.maintenance_status().unwrap(), computed());
    c.request_compaction().unwrap();
    assert!(c.maintenance_status().unwrap().requested);
    let budget = crate::MaintenanceBudget {
        units: 64,
        mutations: 1,
    };
    let progress = c.run_maintenance(budget).unwrap();
    let published = c.maintenance_status().unwrap();
    assert_eq!(published.phase, progress.phase);
    assert_eq!(published, computed());
    // Hold the state lock as a running step or commit does: the published
    // status is still read at once.
    let guard = c.shared.lock_state().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| sender.send(c.maintenance_status()).unwrap());
        let read = receiver.recv_timeout(std::time::Duration::from_secs(10));
        drop(guard);
        assert_eq!(
            read.expect("the status read waited for the state lock")
                .unwrap(),
            published
        );
    });
    let cycle = c.complete_cycle_for_test().unwrap();
    assert_eq!(cycle.relocated_bytes, 4096);
    assert_eq!(c.maintenance_status().unwrap(), computed());
}

#[test]
fn strict_create_rejects_existing_group_and_open_requires_exact_incarnation() {
    let group = InMemoryGroup::new();
    let c = core(group.clone(), Admission::new());
    seed(&c);
    let crash = group.crash();
    assert!(matches!(&(Core::create_with_backend(
            crash.clone(),
            Admission::new(),
            GROUP,
            CacheConfig::default()
        )), Err(native_error) if matches!(native_error.original_error().and_then(CoreError::rejected_cause), Some(crate::CoreErrorCause::InvalidInput(_)))));
    assert_eq!(crash.close_attempts(), 1);
    let crash = group.crash();
    assert!(matches!(&(Core::open_with_backend(
            crash.clone(),
            Admission::new(),
            [3; 16],
            CacheConfig::default()
        )), Err(native_error) if matches!(native_error.original_error().and_then(CoreError::rejected_cause), Some(crate::CoreErrorCause::Corrupt(_)))));
    assert_eq!(crash.close_attempts(), 1);
    let reopened = Core::open_with_backend(
        group.crash(),
        Admission::new(),
        GROUP,
        CacheConfig::default(),
    )
    .unwrap();
    let pin = reopened.snapshot().unwrap();
    assert_eq!(
        reopened
            .get_admitted(&pin, "rows", b"a", 3)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"old"
    );
}

#[test]
fn snapshot_root_survives_overwrite_delete_and_later_table_birth() {
    let c = core(InMemoryGroup::new(), Admission::new());
    seed(&c);
    let before = c.snapshot().unwrap();
    c.commit(&[
        Operation::put("rows", b"a", b"new"),
        Operation::create_table("later"),
        Operation::put("rows", b"b", b"insert"),
    ])
    .unwrap();
    let middle = c.snapshot().unwrap();
    c.commit(&[Operation::delete("rows", b"a")]).unwrap();
    assert_eq!(
        c.get_admitted(&before, "rows", b"a", 3)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"old"
    );
    assert_eq!(
        c.get_admitted(&middle, "rows", b"a", 3)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"new"
    );
    assert!(!before.table_exists("later").unwrap());
    assert!(middle.table_exists("later").unwrap());
    assert!(!c.key_exists(&c.snapshot().unwrap(), "rows", b"a").unwrap());
    c.seal_files_for_test().unwrap();
    assert!(c.complete_cycle_for_test().unwrap().relocated_bytes > 0);
    assert_eq!(
        c.get_admitted(&before, "rows", b"a", 3)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"old"
    );
}

#[test]
fn lower_bound_iteration_is_not_a_prefix_scan() {
    let c = core(InMemoryGroup::new(), Admission::new());
    c.commit(&[
        Operation::create_table("rows"),
        Operation::put("rows", b"b", b"1"),
        Operation::put("rows", b"z", b"2"),
        Operation::create_table("zz"),
        Operation::put("zz", b"a", b"3"),
    ])
    .unwrap();
    let pin = c.snapshot().unwrap();
    assert_eq!(
        pin.next_key_admitted("rows", b"c", None)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"z"
    );
    assert!(
        c.next_admitted(&pin, "rows", b"c", None, 3)
            .unwrap()
            .is_none()
    );
    assert!(
        pin.next_key_admitted("rows", b"", Some(b"z"))
            .unwrap()
            .is_none()
    );
    assert!(
        matches!(&(pin.next_key_admitted("missing", b"", None)), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::MissingTable)))
    );
}

#[test]
fn snapshot_belongs_to_exact_owner_even_with_same_group_id() {
    let a = core(InMemoryGroup::new(), Admission::new());
    let b = core(InMemoryGroup::new(), Admission::new());
    seed(&a);
    seed(&b);
    let pin = a.snapshot().unwrap();
    assert!(
        matches!(&(b.get_admitted(&pin, "rows", b"a", 3)), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::InvalidInput(_))))
    );
    assert!(!b.is_fenced());
}

#[test]
fn cache_hit_still_obeys_owner_and_read_bound() {
    let admission = Admission::new();
    let c = core(InMemoryGroup::new(), admission.clone());
    seed(&c);
    let pin = c.snapshot().unwrap();
    assert!(
        matches!(&(c.get_admitted(&pin, "rows", b"a", 2)), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::InvalidInput(_))))
    );
    assert!(!c.is_fenced());
    c.get_admitted(&pin, "rows", b"a", 3).unwrap();
    admission.failed.store(true, Ordering::Release);
    assert!(
        matches!(&(c.get_admitted(&pin, "rows", b"a", 3)), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::OwnerFailed)))
    );
    admission.failed.store(false, Ordering::Release);
    assert!(
        matches!(&(c.generation()), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::OwnerFailed)))
    );
    assert_eq!(admission.notifications.load(Ordering::Acquire), 1);
}

#[test]
fn poisoned_state_fences_once_and_still_drains_exact_backend() {
    let admission = Admission::new();
    let group = InMemoryGroup::new();
    let c = core(group.clone(), admission.clone());
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _guard = c.shared.state.as_ref().unwrap().lock().unwrap();
        panic!("state holder");
    }));
    for result in [
        c.check_owner(),
        c.check_read_owner(),
        c.reserve_workspace(1).map(drop),
    ] {
        assert!(matches!(
            result.unwrap_err().rejected_cause(),
            Some(crate::CoreErrorCause::OwnerFailed)
        ));
    }
    assert!(
        matches!(&(c.generation()), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::OwnerFailed)))
    );
    assert!(
        matches!(&(c.snapshot()), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::OwnerFailed)))
    );
    assert_eq!(admission.notifications.load(Ordering::Acquire), 1);
    assert_eq!(
        c.close().native_disposition(),
        BackendNativeDisposition::Drained
    );
    assert_eq!(group.close_attempts(), 1);
}

#[test]
fn point_workspace_allocation_does_not_wait_for_staging_or_bypass_close() {
    let c = core(InMemoryGroup::new(), Admission::new());
    let pin = c.snapshot().unwrap();
    let before = c.foreground_activity();
    let guard = c.hold_state_for_test();
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| send.send(pin.prepare_point_read(8192)).unwrap());
        let prepared = recv.recv_timeout(std::time::Duration::from_secs(10));
        drop(guard);
        assert_eq!(
            prepared
                .expect("workspace waited for disk state")
                .unwrap()
                .capacity(),
            8192
        );
    });
    assert_eq!(c.foreground_activity(), before + 1);
    assert_eq!(c.close().entry(), BackendCloseEntry::NotEntered);
    assert!(matches!(
        pin.prepare_point_read(0).err().unwrap().rejected_cause(),
        Some(crate::CoreErrorCause::Closed)
    ));
    drop(pin);
    c.close().into_result().unwrap();
    assert!(matches!(
        c.prepare_point_read(0).err().unwrap().rejected_cause(),
        Some(crate::CoreErrorCause::Closed)
    ));
}

#[test]
fn close_cannot_drain_during_pinned_or_unpinned_point_admission() {
    for pinned in [false, true] {
        let admission = Admission::new();
        let group = InMemoryGroup::new();
        let c = core(group.clone(), admission.clone());
        let pin = pinned.then(|| c.snapshot().unwrap());
        let pause = admission
            .admission_pause
            .get_or_init(|| std::sync::Barrier::new(2));
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| match &pin {
                Some(pin) => pin.prepare_point_read(64),
                None => c.prepare_point_read(64),
            });
            pause.wait();
            let entry = c.close().entry();
            pause.wait();
            assert_eq!(entry, BackendCloseEntry::NotEntered);
            assert_eq!(group.close_attempts(), 0);
            assert!(matches!(
                worker.join().unwrap().err().unwrap().rejected_cause(),
                Some(crate::CoreErrorCause::Closed)
            ));
        });
        drop(pin);
        c.close().into_result().unwrap();
        assert_eq!(group.close_attempts(), 1);
        assert!(!c.is_fenced());
    }
}

#[test]
fn provider_only_panics_keep_the_original_payload_and_fence_without_poisoning_state() {
    type Operation = fn(&Core, &ReadSnapshot) -> Result<(), CoreError>;
    let reserve: Operation = |core, _| core.reserve_workspace(1).map(drop);
    let point: Operation = |_, pin| pin.prepare_point_read(64).map(drop);

    for (operation, in_reservation) in [
        ((|core, _| core.check_owner()) as Operation, false),
        ((|core, _| core.check_read_owner()) as Operation, false),
        (point, false),
        (point, true),
        (reserve, false),
        (reserve, true),
    ] {
        let admission = Admission::new();
        let group = InMemoryGroup::new();
        let c = core(group.clone(), admission.clone());
        let pin = c.snapshot().unwrap();
        if in_reservation {
            admission.panic_reserve.store(true, Ordering::Release);
        } else {
            admission.panic_check.store(true, Ordering::Release);
        }
        let error = operation(&c, &pin).unwrap_err();
        drop(pin);
        let Some(crate::CoreErrorCause::Panicked(original)) = error.rejected_cause() else {
            panic!("provider panic was not retained: {error:?}");
        };
        original.with_payload(|payload| {
            assert_eq!(
                payload.downcast_ref::<&str>().copied(),
                Some(if in_reservation {
                    "workspace admission payload"
                } else {
                    "owner check payload"
                })
            );
        });
        assert!(!c.shared.state.as_ref().unwrap().is_poisoned());
        assert!(c.is_fenced());
        assert_eq!(admission.notifications.load(Ordering::Acquire), 1);
        admission.panic_check.store(false, Ordering::Release);
        admission.panic_reserve.store(false, Ordering::Release);
        assert!(matches!(
            c.check_owner().unwrap_err().rejected_cause(),
            Some(crate::CoreErrorCause::OwnerFailed)
        ));
        assert_eq!(admission.notifications.load(Ordering::Acquire), 1);
        c.close().into_result().unwrap();
        assert_eq!(group.close_attempts(), 1);
    }
}

#[test]
fn provider_only_cleanup_checks_still_allow_a_closed_healthy_owner() {
    let admission = Admission::new();
    let c = core(InMemoryGroup::new(), admission.clone());
    c.close().into_result().unwrap();
    c.check_owner().unwrap();
    for result in [c.check_read_owner(), c.reserve_workspace(1).map(drop)] {
        assert!(matches!(
            result.unwrap_err().rejected_cause(),
            Some(crate::CoreErrorCause::Closed)
        ));
    }
    admission.failed.store(true, Ordering::Release);
    assert!(matches!(
        c.check_owner().unwrap_err().rejected_cause(),
        Some(crate::CoreErrorCause::OwnerFailed)
    ));
    assert_eq!(admission.notifications.load(Ordering::Acquire), 1);
}

#[test]
fn close_waits_for_snapshot_clones_and_retries_only_not_entered() {
    let group = InMemoryGroup::new();
    let c = core(group.clone(), Admission::new());
    let pin = c.snapshot().unwrap();
    let clone = pin.clone();
    assert_eq!(c.close().entry(), BackendCloseEntry::NotEntered);
    assert_eq!(group.close_attempts(), 0);
    assert!(
        matches!(&(c.snapshot()), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::Closed)))
    );
    drop(pin);
    drop(clone);
    group.close_not_entered_once();
    assert_eq!(c.close().entry(), BackendCloseEntry::NotEntered);
    assert_eq!(
        c.close().native_disposition(),
        BackendNativeDisposition::Drained
    );
    let attempts = group.close_attempts();
    assert_eq!(
        c.close().native_disposition(),
        BackendNativeDisposition::Drained
    );
    assert_eq!(group.close_attempts(), attempts);
}

#[test]
fn constructor_retains_uncertain_close_and_does_not_repeat_it() {
    let group = InMemoryGroup::new();
    group.fail_close(io::ErrorKind::Other);
    let admission = Admission::new();
    admission.limit.store(0, Ordering::Release);
    let Err(mut original) =
        Core::create_with_backend(group.clone(), admission, GROUP, CacheConfig::default())
    else {
        panic!("expected retained opening failure")
    };
    let failure = &mut original;
    assert!(matches!(
        (failure.original_error().expect("original opening error")).rejected_cause(),
        Some(crate::CoreErrorCause::CapacityDenied)
    ));
    assert_eq!(
        failure.close_report().unwrap().native_disposition(),
        BackendNativeDisposition::Retained
    );
    failure.retry_close();
    assert_eq!(group.close_attempts(), 1);
}

#[test]
fn constructor_retries_the_same_owner_after_proven_no_close_entry() {
    let group = InMemoryGroup::new();
    group.close_not_entered_once();
    let admission = Admission::new();
    admission.limit.store(0, Ordering::Release);
    let Err(mut original) =
        Core::create_with_backend(group.clone(), admission, GROUP, CacheConfig::default())
    else {
        panic!("expected retained opening failure")
    };
    let failure = &mut original;
    assert_eq!(
        failure.close_report().unwrap().entry(),
        BackendCloseEntry::NotEntered
    );
    assert_eq!(
        failure.retry_close().unwrap().native_disposition(),
        BackendNativeDisposition::Drained
    );
    assert_eq!(group.close_attempts(), 2);
    assert_eq!(
        failure.close_report().unwrap().entry(),
        BackendCloseEntry::NotEntered,
        "first original outcome survives a distinct successful retry"
    );
    assert!(failure.dispose().complete());
    let original = original
        .into_disposed_error()
        .expect("positive disposal permits only original cause extraction");
    assert!(original.is_capacity_denied());
}

#[test]
fn snapshot_limit_denial_does_not_leak_close_count_or_fence() {
    let group = InMemoryGroup::new();
    let c = core(group.clone(), Admission::new());
    let pins: Vec<_> = (0..256).map(|_| c.snapshot().unwrap()).collect();
    assert!(
        matches!(&(c.snapshot()), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::CapacityDenied)))
    );
    assert!(!c.is_fenced());
    drop(pins);
    c.close().into_result().unwrap();
    assert_eq!(group.close_attempts(), 1);
}

struct OutputBudget {
    live: Arc<AtomicU64>,
    limit: AtomicU64,
    denials: AtomicUsize,
    notifications: AtomicUsize,
}

struct OutputLease {
    live: Arc<AtomicU64>,
    bytes: u64,
}
impl Drop for OutputLease {
    fn drop(&mut self) {
        self.live.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}
impl OutputBudget {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            live: Arc::new(AtomicU64::new(0)),
            limit: AtomicU64::new(u64::MAX),
            denials: AtomicUsize::new(0),
            notifications: AtomicUsize::new(0),
        })
    }
    fn live(&self) -> u64 {
        self.live.load(Ordering::Acquire)
    }
}
impl StorageAdmission for OutputBudget {
    fn check_owner(&self) -> Result<(), OwnerFailed> {
        Ok(())
    }
    fn reserve_workspace(&self, bytes: u64) -> Result<Box<dyn ResidentLease>, AdmissionError> {
        let result = self
            .live
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |live| {
                live.checked_add(bytes)
                    .filter(|next| *next <= self.limit.load(Ordering::Acquire))
            });
        if result.is_err() {
            self.denials.fetch_add(1, Ordering::AcqRel);
            return Err(AdmissionError::CapacityDenied);
        }
        Ok(Box::new(OutputLease {
            live: self.live.clone(),
            bytes,
        }))
    }
    fn reserve_growth(&self, _: u64, _: u64) -> Result<(), AdmissionError> {
        Ok(())
    }
    fn settle_growth(&self, _: u64) -> Result<(), OwnerFailed> {
        Ok(())
    }
    fn owner_failed(&self) {
        self.notifications.fetch_add(1, Ordering::AcqRel);
    }

    crate::cache_test::cache_memory_methods!(crate::cache_test);
}
impl crate::cache_test::Provider for OutputBudget {
    fn acquire_cache(&self, bytes: u64, first: bool) -> Result<(), crate::AdmissionError> {
        let _ = first;
        self.live
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |live| {
                live.checked_add(bytes)
                    .filter(|next| *next <= self.limit.load(Ordering::Acquire))
            })
            .map_err(|_| {
                self.denials.fetch_add(1, Ordering::AcqRel);
                AdmissionError::CapacityDenied
            })?;
        Ok(())
    }
    fn release_cache(&self, bytes: u64, last: bool) {
        let _ = (bytes, last);
        self.live.fetch_sub(bytes, Ordering::AcqRel);
    }
}

#[test]
fn public_output_fits_one_buffer_and_retains_its_charge_after_native_close() {
    const VALUE_BYTES: usize = 512 << 10;
    for cache_bytes in [0, 4 << 20] {
        let admission = OutputBudget::new();
        let group = InMemoryGroup::new();
        let c = Core::create_with_backend(
            group.clone(),
            admission.clone(),
            GROUP,
            CacheConfig {
                byte_limit: cache_bytes,
            },
        )
        .unwrap();
        c.commit(&[
            Operation::create_table("rows"),
            Operation::put("rows", b"large", vec![0x79; VALUE_BYTES]),
        ])
        .unwrap();
        let pin = c.snapshot().unwrap();
        let baseline = admission.live();
        // Directory lookups fit in this headroom, as does the required output.
        // A second value-sized allocation cannot fit once output is reserved.
        admission
            .limit
            .store(baseline + VALUE_BYTES as u64 + 4096, Ordering::Release);
        admission.denials.store(0, Ordering::Release);
        let output = c
            .get_admitted(&pin, "rows", b"large", VALUE_BYTES)
            .unwrap()
            .unwrap();
        assert_eq!(output.as_bytes().len(), VALUE_BYTES);
        assert!(output.as_bytes().iter().all(|byte| *byte == 0x79));
        let output_charge = admission.live() - baseline;
        assert!(output_charge >= VALUE_BYTES as u64);
        assert!(output_charge <= VALUE_BYTES as u64 + 4096);
        assert_eq!(admission.notifications.load(Ordering::Acquire), 0);
        assert!(!c.is_fenced());
        if cache_bytes == 0 {
            assert_eq!(
                admission.denials.load(Ordering::Acquire),
                0,
                "direct output needs no redundant temporary value admission"
            );
            assert_eq!(c.cache_stats().unwrap().entries, 0);
        } else {
            assert_eq!(
                admission.denials.load(Ordering::Acquire),
                0,
                "a hot read needs no second payload allocation"
            );
            assert!(c.cache_stats().unwrap().hits > 0);
        }
        drop(pin);
        c.close().into_result().unwrap();
        assert_eq!(group.close_attempts(), 1);
        assert!(
            admission.live() > output_charge,
            "close still owns its native control and grants"
        );
        let mut disposal = c.into_disposal();
        assert!(
            disposal.dispose().complete(),
            "actual native owner disposal incomplete"
        );
        drop(disposal);
        assert_eq!(
            group.close_attempts(),
            1,
            "disposal must not replay backend close"
        );
        assert_eq!(
            admission.live(),
            output_charge,
            "only returned bytes retain admission after owner drain"
        );
        assert_eq!(output.as_bytes()[VALUE_BYTES - 1], 0x79);
        drop(output);
        assert_eq!(admission.live(), 0);
    }
}

#[test]
fn closed_snapshot_result_does_not_reenter_a_poisoned_state() {
    let group = InMemoryGroup::new();
    let admission = Admission::new();
    let c = core(group.clone(), admission.clone());
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _guard = c.shared.state.as_ref().unwrap().lock().unwrap();
        panic!("interrupted state holder");
    }));
    c.close().into_result().unwrap();
    assert!(
        matches!(&(c.snapshot()), Err(native_error) if matches!(native_error.rejected_cause(), Some(crate::CoreErrorCause::Closed)))
    );
    // Unlike snapshot's explicit stopped fast path, these provider operations
    // have always observed a poisoned owner before checking closed state.
    for result in [
        c.check_owner(),
        c.check_read_owner(),
        c.reserve_workspace(1).map(drop),
    ] {
        assert!(matches!(
            result.unwrap_err().rejected_cause(),
            Some(crate::CoreErrorCause::OwnerFailed)
        ));
    }
    assert_eq!(admission.notifications.load(Ordering::Acquire), 1);
    assert_eq!(group.close_attempts(), 1);
}

#[test]
fn maintenance_phase_publication_does_not_report_a_fabricated_commit() {
    let group = InMemoryGroup::new();
    let c = core(group.clone(), Admission::new());
    seed(&c);
    c.seal_files_for_test().unwrap();
    let before = c.committed_position().unwrap().unwrap();
    let generation = c.generation().unwrap();
    let files = group.entries().unwrap();
    c.request_compaction().unwrap();
    // One mutation: the cycle's beginning is a root publication only. No
    // file is created and no batch is committed or reported.
    let progress = c
        .run_maintenance(crate::MaintenanceBudget {
            units: 1,
            mutations: 1,
        })
        .unwrap();
    assert!(progress.phase_changed);
    assert_eq!(progress.phase, crate::StorageCompactionPhase::Evacuating);
    assert_eq!(group.entries().unwrap(), files, "beginning created a file");
    assert_eq!(c.generation().unwrap(), generation);
    assert_eq!(c.committed_position().unwrap(), Some(before));
    let pin = c.snapshot().unwrap();
    assert_eq!(
        c.get_admitted(&pin, "rows", b"a", 3)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"old"
    );
    drop(pin);
    c.close().into_result().unwrap();

    let reopened = Core::open_with_backend(
        group.crash(),
        Admission::new(),
        GROUP,
        CacheConfig::default(),
    )
    .unwrap();
    assert_eq!(reopened.generation().unwrap(), generation);
    assert_eq!(reopened.committed_position().unwrap(), Some(before));
    assert_eq!(
        reopened.maintenance_status().unwrap().phase,
        crate::StorageCompactionPhase::Evacuating
    );
    reopened
        .commit(&[Operation::put("rows", b"a", b"new")])
        .unwrap();
    assert!(reopened.generation().unwrap() > generation);
    assert_ne!(reopened.committed_position().unwrap(), Some(before));
    let pin = reopened.snapshot().unwrap();
    assert_eq!(
        reopened
            .get_admitted(&pin, "rows", b"a", 3)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"new"
    );
}

#[path = "core_flush_tests.rs"]
mod flush;
