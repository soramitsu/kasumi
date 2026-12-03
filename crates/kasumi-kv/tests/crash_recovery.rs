use kasumi_kv as cache_types;
#[path = "../src/cache_test.rs"]
mod cache_test;

use kasumi_kv::group::InMemoryGroup;
use kasumi_kv::{
    AdmissionError, BackendCloseOutcome, BackendNativeDisposition, CacheConfig, Core, CoreError,
    Database, DirectoryPageFormat, GroupFile, MaintenanceBudget, MaintenancePolicy, Operation,
    OwnerFailed, ROOT_SLOT_BYTES, ResidentLease, RootSlot, SegmentGroupBackend, StorageAdmission,
    StorageCompactionPhase, StorageError, TableDefinition, TransactionError,
};
use std::ffi::OsStr;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct UnlimitedAdmission;

impl StorageAdmission for UnlimitedAdmission {
    fn check_owner(&self) -> Result<(), OwnerFailed> {
        Ok(())
    }

    fn reserve_workspace(&self, _bytes: u64) -> Result<Box<dyn ResidentLease>, AdmissionError> {
        Ok(Box::new(()))
    }

    fn reserve_growth(&self, _current: u64, _requested: u64) -> Result<(), AdmissionError> {
        Ok(())
    }

    fn settle_growth(&self, _actual: u64) -> Result<(), OwnerFailed> {
        Ok(())
    }

    fn owner_failed(&self) {}

    fn quote_cache_memory(
        &self,
        bytes: u64,
    ) -> Result<kasumi_kv::CacheMemoryQuote, kasumi_kv::AdmissionError> {
        cache_test::quote::<Self>(bytes)
    }
    fn reserve_cache_memory(
        self: std::sync::Arc<Self>,
        bytes: u64,
    ) -> Result<kasumi_kv::CacheMemoryLease, kasumi_kv::AdmissionError> {
        cache_test::reserve(self, bytes)
    }
}
impl cache_test::Provider for UnlimitedAdmission {
    fn acquire_cache(&self, bytes: u64, first: bool) -> Result<(), kasumi_kv::AdmissionError> {
        let _ = first;
        let _ = bytes;
        Ok(())
    }
    fn release_cache(&self, bytes: u64, last: bool) {
        let _ = (bytes, last);
    }
}

#[derive(Clone, Copy)]
enum FailureMode {
    Before,
    After,
    TornDurable,
}

struct Fault {
    ordinal: usize,
    mode: FailureMode,
}

#[derive(Default)]
struct Image {
    group: InMemoryGroup,
    effects: usize,
    fault: Option<Fault>,
}

#[derive(Clone, Default)]
struct CrashBackend(Arc<Mutex<Image>>);

impl CrashBackend {
    fn crash(&self) -> Self {
        Self(Arc::new(Mutex::new(Image {
            group: self.0.lock().unwrap().group.crash(),
            ..Image::default()
        })))
    }
    fn inject(&self, ordinal: usize, mode: FailureMode) {
        let mut image = self.0.lock().unwrap();
        image.effects = 0;
        image.fault = Some(Fault { ordinal, mode });
    }
    fn effects(&self) -> usize {
        self.0.lock().unwrap().effects
    }
    fn corrupt_volatile(&self, needle: &[u8]) {
        let image = self.0.lock().unwrap();
        for name in image.group.entries().unwrap() {
            let Some(file) = name.to_str().and_then(GroupFile::parse_name) else {
                continue;
            };
            let mut bytes = vec![0; image.group.len(file).unwrap() as usize];
            image.group.read(file, 0, &mut bytes).unwrap();
            if let Some(at) = bytes
                .windows(needle.len())
                .position(|window| window == needle)
            {
                image
                    .group
                    .write(file, at as u64, &[bytes[at] ^ 0x80])
                    .unwrap();
                return;
            }
        }
        panic!("payload not present");
    }
    fn effect(
        &self,
        work: impl FnOnce(&InMemoryGroup) -> io::Result<()>,
        tear: impl FnOnce(&InMemoryGroup) -> InMemoryGroup,
    ) -> io::Result<()> {
        let mut image = self.0.lock().unwrap();
        image.effects += 1;
        let fault = image
            .fault
            .as_ref()
            .filter(|f| f.ordinal == image.effects)
            .map(|f| f.mode);
        if matches!(fault, Some(FailureMode::Before)) {
            return Err(io::ErrorKind::Other.into());
        }
        work(&image.group)?;
        if matches!(fault, Some(FailureMode::TornDurable)) {
            image.group = tear(&image.group);
        }
        if fault.is_some() {
            Err(io::ErrorKind::Other.into())
        } else {
            Ok(())
        }
    }
}
impl SegmentGroupBackend for CrashBackend {
    fn reserve_transaction(
        &self,
        plan: &kasumi_kv::TransactionSpacePlan,
    ) -> std::result::Result<(), kasumi_kv::TransactionReserveError> {
        self.0.lock().unwrap().group.reserve_transaction(plan)
    }
    fn finish_transaction(&self, group_id: [u8; 16], batch_seq: u64) -> std::io::Result<()> {
        self.0
            .lock()
            .unwrap()
            .group
            .finish_transaction(group_id, batch_seq)
    }
    fn cancel_transaction(&self, group_id: [u8; 16], batch_seq: u64) -> std::io::Result<()> {
        self.0
            .lock()
            .unwrap()
            .group
            .cancel_transaction(group_id, batch_seq)
    }

    fn read_root(&self, slot: RootSlot, out: &mut [u8; ROOT_SLOT_BYTES]) -> io::Result<()> {
        self.0.lock().unwrap().group.read_root(slot, out)
    }
    fn write_root(&self, slot: RootSlot, bytes: &[u8; ROOT_SLOT_BYTES]) -> io::Result<()> {
        self.effect(
            |g| g.write_root(slot, bytes),
            |g| g.crash_torn_root(slot, ROOT_SLOT_BYTES / 2),
        )
    }
    fn sync_root(&self) -> io::Result<()> {
        self.effect(|g| g.sync_root(), InMemoryGroup::crash)
    }
    fn visit_entries(&self, visitor: &mut dyn FnMut(&OsStr) -> io::Result<()>) -> io::Result<()> {
        self.0.lock().unwrap().group.visit_entries(visitor)
    }
    fn exists(&self, file: GroupFile) -> io::Result<bool> {
        self.0.lock().unwrap().group.exists(file)
    }
    fn create(&self, file: GroupFile) -> io::Result<()> {
        self.effect(|g| g.create(file), InMemoryGroup::crash)
    }
    fn len(&self, file: GroupFile) -> io::Result<u64> {
        self.0.lock().unwrap().group.len(file)
    }
    fn read(&self, file: GroupFile, at: u64, out: &mut [u8]) -> io::Result<()> {
        self.0.lock().unwrap().group.read(file, at, out)
    }
    fn write(&self, file: GroupFile, at: u64, bytes: &[u8]) -> io::Result<()> {
        self.effect(
            |g| g.write(file, at, bytes),
            |g| g.crash_torn(file, bytes.len() / 2),
        )
    }
    fn set_len(&self, file: GroupFile, length: u64) -> io::Result<()> {
        self.effect(|g| g.set_len(file, length), InMemoryGroup::crash)
    }
    fn sync(&self, file: GroupFile) -> io::Result<()> {
        self.effect(|g| g.sync(file), InMemoryGroup::crash)
    }
    fn unlink(&self, file: GroupFile) -> io::Result<()> {
        self.effect(|g| g.unlink(file), InMemoryGroup::crash)
    }
    fn sync_names(&self) -> io::Result<()> {
        self.effect(|g| g.sync_names(), InMemoryGroup::crash)
    }
    fn close(&self) -> BackendCloseOutcome {
        self.0.lock().unwrap().group.close()
    }
}
const GROUP: [u8; 16] = [0x51; 16];

fn admission() -> Arc<dyn StorageAdmission> {
    Arc::new(UnlimitedAdmission)
}

#[derive(Default)]
struct CheckpointAdmission {
    calls: AtomicUsize,
    fail_at: AtomicUsize,
}

struct SlotAdmission {
    live: Arc<AtomicUsize>,
    limit: AtomicUsize,
}

struct SlotLease(Arc<AtomicUsize>);

impl Drop for SlotLease {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl SlotAdmission {
    fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            live: Arc::new(AtomicUsize::new(0)),
            limit: AtomicUsize::new(limit),
        })
    }
}

impl StorageAdmission for SlotAdmission {
    fn check_owner(&self) -> Result<(), OwnerFailed> {
        Ok(())
    }

    fn reserve_workspace(&self, _bytes: u64) -> Result<Box<dyn ResidentLease>, AdmissionError> {
        let mut observed = self.live.load(Ordering::Acquire);
        loop {
            if observed >= self.limit.load(Ordering::Acquire) {
                return Err(AdmissionError::CapacityDenied);
            }
            match self.live.compare_exchange(
                observed,
                observed + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Ok(Box::new(SlotLease(self.live.clone())));
                }
                Err(actual) => observed = actual,
            }
        }
    }

    fn reserve_growth(&self, _current: u64, _requested: u64) -> Result<(), AdmissionError> {
        Ok(())
    }

    fn settle_growth(&self, _actual: u64) -> Result<(), OwnerFailed> {
        Ok(())
    }

    fn owner_failed(&self) {}

    fn quote_cache_memory(
        &self,
        bytes: u64,
    ) -> Result<kasumi_kv::CacheMemoryQuote, kasumi_kv::AdmissionError> {
        cache_test::quote::<Self>(bytes)
    }
    fn reserve_cache_memory(
        self: std::sync::Arc<Self>,
        bytes: u64,
    ) -> Result<kasumi_kv::CacheMemoryLease, kasumi_kv::AdmissionError> {
        cache_test::reserve(self, bytes)
    }
}
impl cache_test::Provider for SlotAdmission {
    fn acquire_cache(&self, bytes: u64, first: bool) -> Result<(), kasumi_kv::AdmissionError> {
        let _ = first;
        let _ = bytes;
        if first {
            self.live
                .fetch_update(Ordering::AcqRel, Ordering::Acquire, |live| {
                    live.checked_add(1)
                        .filter(|next| *next <= self.limit.load(Ordering::Acquire))
                })
                .map_err(|_| AdmissionError::CapacityDenied)?;
        }
        Ok(())
    }
    fn release_cache(&self, bytes: u64, last: bool) {
        let _ = (bytes, last);
        if last {
            self.live.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

impl StorageAdmission for CheckpointAdmission {
    fn check_owner(&self) -> Result<(), OwnerFailed> {
        Ok(())
    }

    fn reserve_workspace(&self, _bytes: u64) -> Result<Box<dyn ResidentLease>, AdmissionError> {
        let call = self.calls.fetch_add(1, Ordering::AcqRel) + 1;
        let fail_at = self.fail_at.load(Ordering::Acquire);
        if fail_at != 0 && call >= fail_at {
            Err(AdmissionError::CapacityDenied)
        } else {
            Ok(Box::new(()))
        }
    }

    fn reserve_growth(&self, _current: u64, _requested: u64) -> Result<(), AdmissionError> {
        Ok(())
    }

    fn settle_growth(&self, _actual: u64) -> Result<(), OwnerFailed> {
        Ok(())
    }

    fn owner_failed(&self) {}

    fn quote_cache_memory(
        &self,
        bytes: u64,
    ) -> Result<kasumi_kv::CacheMemoryQuote, kasumi_kv::AdmissionError> {
        cache_test::quote::<Self>(bytes)
    }
    fn reserve_cache_memory(
        self: std::sync::Arc<Self>,
        bytes: u64,
    ) -> Result<kasumi_kv::CacheMemoryLease, kasumi_kv::AdmissionError> {
        cache_test::reserve(self, bytes)
    }
}
impl cache_test::Provider for CheckpointAdmission {
    fn acquire_cache(&self, bytes: u64, first: bool) -> Result<(), kasumi_kv::AdmissionError> {
        let _ = first;
        let _ = bytes;
        let call = self.calls.fetch_add(1, Ordering::AcqRel) + 1;
        let fail_at = self.fail_at.load(Ordering::Acquire);
        if fail_at != 0 && call >= fail_at {
            Err(AdmissionError::CapacityDenied)
        } else {
            Ok(())
        }
    }
    fn release_cache(&self, bytes: u64, last: bool) {
        let _ = (bytes, last);
    }
}

fn baseline() -> (Core, CrashBackend) {
    baseline_with_format(DirectoryPageFormat::Fixed)
}

fn baseline_with_format(format: DirectoryPageFormat) -> (Core, CrashBackend) {
    let backend = CrashBackend::default();
    let core = Core::create_with_backend_and_format(
        backend.clone(),
        admission(),
        GROUP,
        CacheConfig::default(),
        format,
    )
    .unwrap();
    core.commit(&[
        Operation::create_table("items"),
        Operation::put("items", b"a", b"old-a"),
        Operation::put("items", b"b", b"old-b"),
    ])
    .unwrap();
    (core, backend)
}

fn replacement() -> [Operation; 3] {
    [
        Operation::put("items", b"a", b"new-a"),
        Operation::delete("items", b"b"),
        Operation::put("items", b"c", b"new-c"),
    ]
}

fn read(core: &Core, key: &[u8]) -> Option<Vec<u8>> {
    let view = core.snapshot().unwrap();
    core.get_admitted(&view, "items", key, 16)
        .unwrap()
        .map(|value| value.as_bytes().to_vec())
}

#[test]
fn every_failed_commit_effect_recovers_a_whole_generation() {
    verify_failed_commit_effects(0, DirectoryPageFormat::Fixed);
}

#[test]
fn cached_reads_never_expose_any_failed_commit_effect() {
    verify_failed_commit_effects(64 << 10, DirectoryPageFormat::Fixed);
}

#[test]
fn packed_commits_recover_whole_generations_at_each_failure_boundary() {
    verify_failed_commit_effects(64 << 10, DirectoryPageFormat::Lz4);
}

fn prime_cache(core: &Core, byte_limit: u64) {
    core.configure_cache(CacheConfig { byte_limit }).unwrap();
    if byte_limit != 0 {
        loop {
            let progress = core.warm_cache(4).unwrap();
            if progress.complete {
                assert!(progress.fully_resident);
                break;
            }
        }
    }
}

fn verify_failed_commit_effects(cache_bytes: u64, format: DirectoryPageFormat) {
    // Force the same commit to split the leaf and append more rows to its
    // right sibling. Inject faults at both leaf writes and their new root.
    let tail = b"defgh".map(|byte| vec![byte; 4096]);
    let mut batch = Vec::from(replacement());
    batch.extend(
        tail.iter()
            .map(|key| Operation::put("items", key.as_slice(), [key[0]])),
    );
    let (counting_core, counting_backend) = baseline_with_format(format);
    prime_cache(&counting_core, cache_bytes);
    counting_backend.inject(usize::MAX, FailureMode::Before);
    counting_core.commit(&batch).unwrap();
    let effect_count = counting_backend.effects();
    assert!(
        effect_count > 10,
        "expected to cover segment, directory and root effects"
    );

    for ordinal in 1..=effect_count {
        for mode in [
            FailureMode::Before,
            FailureMode::After,
            FailureMode::TornDurable,
        ] {
            let (core, backend) = baseline_with_format(format);
            prime_cache(&core, cache_bytes);
            let snapshot = core.snapshot().unwrap();
            backend.inject(ordinal, mode);
            assert!(matches!(
                core.commit(&batch),
                Err(original) if original.is_unknown_commit()
                    || matches!(original.rejected_cause(), Some(kasumi_kv::CoreErrorCause::Io(_)))
            ));
            assert!(
                matches!(&(core.get_admitted(&snapshot, "items", b"a", 16)), Err(native_error) if matches!(native_error.rejected_cause(), Some(kasumi_kv::CoreErrorCause::OwnerFailed)))
            );
            let reopened = Core::open_with_backend(
                backend.crash(),
                admission(),
                GROUP,
                CacheConfig::default(),
            )
            .unwrap();
            let observed = (
                read(&reopened, b"a"),
                read(&reopened, b"b"),
                read(&reopened, b"c"),
            );
            let old = (Some(b"old-a".to_vec()), Some(b"old-b".to_vec()), None);
            let new = (Some(b"new-a".to_vec()), None, Some(b"new-c".to_vec()));
            assert!(
                observed == old || observed == new,
                "partial batch after effect {ordinal}: {observed:?}"
            );
            for key in &tail {
                assert_eq!(
                    read(&reopened, key),
                    (observed == new).then(|| vec![key[0]])
                );
            }
        }
    }
}

#[test]
fn closing_wakes_a_queued_writer_even_while_another_writer_is_held() {
    let database = Arc::new(
        Database::builder(admission(), GROUP, CacheConfig::default())
            .create_with_backend(CrashBackend::default())
            .unwrap(),
    );
    let held_writer = database.begin_write().unwrap();
    let (started_tx, started_rx) = mpsc::channel();
    let (finished_tx, finished_rx) = mpsc::channel();
    let queued_database = database.clone();
    let queued = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        finished_tx.send(queued_database.begin_write()).unwrap();
    });
    started_rx.recv().unwrap();
    assert_eq!(
        database.close_native().native_disposition(),
        BackendNativeDisposition::Retained
    );
    let result = finished_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("queued writer should wake when close starts");
    assert!(matches!(
        result,
        Err(TransactionError(StorageError::DatabaseClosed))
    ));
    queued.join().unwrap();
    drop(held_writer);
    assert_eq!(
        database.close_native().native_disposition(),
        BackendNativeDisposition::Drained
    );
}

fn minimum_read_limit<T>(
    admission: &SlotAdmission,
    baseline: usize,
    mut read: impl FnMut() -> Result<T, kasumi_kv::BoundedReadError>,
) {
    for limit in baseline + 1..=baseline + 32 {
        admission.limit.store(limit, Ordering::Release);
        match read() {
            Ok(output) => {
                drop(output);
                assert_eq!(admission.live.load(Ordering::Acquire), baseline);
                return;
            }
            Err(error) => assert!(
                matches!(&(error), kasumi_kv::BoundedReadError::Storage(StorageError::Core(native_error)) if matches!(native_error.rejected_cause(), Some(kasumi_kv::CoreErrorCause::CapacityDenied)))
            ),
        }
        assert_eq!(admission.live.load(Ordering::Acquire), baseline);
    }
    panic!("bounded read required more than 32 transient admission slots");
}

#[test]
fn retained_raw_read_keeps_its_output_admitted_until_drop() {
    const ITEMS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("items");
    let admission = SlotAdmission::new(128);
    let database = Database::builder(admission.clone(), GROUP, CacheConfig::default())
        .create_with_backend(CrashBackend::default())
        .unwrap();
    let write = database.begin_write().unwrap();
    write
        .open_table(ITEMS)
        .unwrap()
        .insert(b"key", b"value")
        .unwrap();
    write.commit().unwrap();

    let retained = database.retain();
    let reader = retained.database().unwrap().begin_read_retained().unwrap();
    let baseline = admission.live.load(Ordering::Acquire);
    // Find required headroom, excluding optional cache-copy allocations that
    // can fall back to the admitted output. Retention must consume this same
    // capacity and dropping outputs must make the identical read possible.
    minimum_read_limit(&admission, baseline, || reader.get_bytes(ITEMS, b"key", 16));

    let first = reader.get_bytes(ITEMS, b"key", 16).unwrap().unwrap();
    assert_eq!(first.as_bytes(), b"value");
    assert_eq!(admission.live.load(Ordering::Acquire), baseline + 1);
    assert!(reader.get_bytes(ITEMS, b"key", 16).is_err());
    drop(first);
    assert_eq!(admission.live.load(Ordering::Acquire), baseline);
    assert_eq!(
        reader
            .get_bytes(ITEMS, b"key", 16)
            .unwrap()
            .unwrap()
            .as_bytes(),
        b"value"
    );

    minimum_read_limit(&admission, baseline, || {
        reader.next_bytes(ITEMS, b"", None, 16)
    });
    let row = reader.next_bytes(ITEMS, b"", None, 16).unwrap().unwrap();
    assert_eq!(row.key.as_bytes(), b"key");
    assert_eq!(row.value.as_bytes(), b"value");
    assert_eq!(admission.live.load(Ordering::Acquire), baseline + 2);
    assert!(reader.next_bytes(ITEMS, b"", None, 16).is_err());
    drop(row);
    assert_eq!(admission.live.load(Ordering::Acquire), baseline);
}

#[test]
fn detected_corruption_fences_preexisting_snapshots() {
    let (core, backend) = baseline();
    let view = core.snapshot().unwrap();
    backend.corrupt_volatile(b"old-a");
    assert!(
        matches!(&(core.get_admitted(&view, "items", b"a", 16)), Err(native_error) if matches!(native_error.rejected_cause(), Some(kasumi_kv::CoreErrorCause::Corrupt(_))))
    );
    assert!(
        matches!(&(core.get_admitted(&view, "items", b"b", 16)), Err(native_error) if matches!(native_error.rejected_cause(), Some(kasumi_kv::CoreErrorCause::OwnerFailed)))
    );
}

#[test]
fn batch_workspace_denial_leaves_all_published_versions_unchanged() {
    let backend = CrashBackend::default();
    let admission = Arc::new(CheckpointAdmission::default());
    let core = Core::create_with_backend(
        backend.clone(),
        admission.clone(),
        GROUP,
        CacheConfig::default(),
    )
    .unwrap();
    core.commit(&[
        Operation::create_table("items"),
        Operation::put("items", b"a", b"old-a"),
    ])
    .unwrap();
    let generation = core.generation().unwrap();
    let end = core.committed_position().unwrap();
    let effects = backend.effects();
    let start = admission.calls.load(Ordering::Acquire);
    // Value-location and rollback workspace are both admitted before effects.
    // Deny the second reservation and verify no prepared bytes escape.
    admission.fail_at.store(start + 2, Ordering::Release);
    let mut batch = vec![
        Operation::put("items", b"a", b"middle"),
        Operation::put("items", b"a", b"new-a"),
    ];
    for index in 0..140u16 {
        batch.push(Operation::put(
            "items",
            format!("b{index:04}").into_bytes(),
            b"new-b",
        ));
    }
    assert!(
        matches!(&(core.commit(&batch)), Err(native_error) if matches!(native_error.rejected_cause(), Some(kasumi_kv::CoreErrorCause::CapacityDenied)))
    );
    assert!(admission.calls.load(Ordering::Acquire) >= start + 2);
    assert_eq!(backend.effects(), effects);
    assert_eq!(core.generation().unwrap(), generation);
    assert_eq!(core.committed_position().unwrap(), end);
    admission.fail_at.store(0, Ordering::Release);
    assert_eq!(read(&core, b"a"), Some(b"old-a".to_vec()));
    assert_eq!(read(&core, b"b0000"), None);

    core.commit(&batch).unwrap();
    assert_eq!(read(&core, b"a"), Some(b"new-a".to_vec()));
    assert_eq!(read(&core, b"b0000"), Some(b"new-b".to_vec()));
    assert_eq!(read(&core, b"b0139"), Some(b"new-b".to_vec()));
    let reopened =
        Core::open_with_backend(backend.crash(), admission, GROUP, CacheConfig::default()).unwrap();
    assert_eq!(read(&reopened, b"a"), Some(b"new-a".to_vec()));
    assert_eq!(read(&reopened, b"b0000"), Some(b"new-b".to_vec()));
    assert_eq!(read(&reopened, b"b0139"), Some(b"new-b".to_vec()));
}

/// Rows whose pages predate a reopen: the original arena is older than the
/// one the churn after reopen writes, so a cycle rewrites and reclaims it.
fn aged(format: DirectoryPageFormat) -> (Core, CrashBackend) {
    let (core, backend) = baseline_with_format(format);
    let mut rows = Vec::new();
    for index in 0..400u16 {
        rows.push(Operation::put(
            "items",
            format!("k{index:04}").into_bytes(),
            vec![index as u8; 12],
        ));
    }
    core.commit(&rows).unwrap();
    let closed = core.close();
    closed.into_result().unwrap();
    let backend = backend.crash();
    let core = Core::open_with_backend(backend.clone(), admission(), GROUP, CacheConfig::default())
        .unwrap();
    core.commit(&replacement()).unwrap();
    core.commit(&[
        Operation::put("items", b"a", b"last-a"),
        Operation::put("items", b"c", b"last-c"),
        Operation::put("items", b"temporary", b"scratch"),
    ])
    .unwrap();
    core.commit(&[Operation::delete("items", b"temporary")])
        .unwrap();
    (core, backend)
}

const STEP: MaintenanceBudget = MaintenanceBudget {
    units: 64,
    mutations: 1,
};

/// Request and finish one maintenance cycle through the public step.
fn maintain(core: &Core) -> Result<(), CoreError> {
    let start = core.maintenance_status()?.cycle;
    core.request_compaction()?;
    for _ in 0..100_000 {
        let progress = core.run_maintenance(STEP)?;
        assert_eq!(progress.deferred, None);
        let status = core.maintenance_status()?;
        if status.phase == StorageCompactionPhase::Idle && status.cycle > start {
            return Ok(());
        }
    }
    panic!("bounded maintenance cycle did not finish");
}

/// Finish a resumed cycle, or run a new one, after reopen.
fn finish_after_reopen(core: &Core) {
    if core.maintenance_status().unwrap().phase == StorageCompactionPhase::Idle {
        maintain(core).unwrap();
        return;
    }
    for _ in 0..100_000 {
        core.run_maintenance(STEP).unwrap();
        if core.maintenance_status().unwrap().phase == StorageCompactionPhase::Idle {
            return;
        }
    }
    panic!("resumed maintenance cycle did not finish");
}

fn assert_aged_values(core: &Core, ordinal: usize) {
    assert_eq!(read(core, b"a"), Some(b"last-a".to_vec()), "{ordinal}");
    assert_eq!(read(core, b"b"), None, "{ordinal}");
    assert_eq!(read(core, b"c"), Some(b"last-c".to_vec()), "{ordinal}");
    assert_eq!(read(core, b"temporary"), None, "{ordinal}");
    for index in [0u16, 1, 199, 399] {
        assert_eq!(
            read(core, format!("k{index:04}").as_bytes()),
            Some(vec![index as u8; 12]),
            "{ordinal}"
        );
    }
}

#[test]
fn every_failed_maintenance_effect_reopens_all_live_values() {
    verify_failed_maintenance_effects(0, DirectoryPageFormat::Fixed);
}

#[test]
fn cached_maintenance_is_safe_at_every_failed_effect() {
    // The aged fixture's 400 rows span several directory leaves; the cache is
    // sized to keep that whole working set resident, which prime_cache
    // asserts before any fault is injected.
    verify_failed_maintenance_effects(1 << 20, DirectoryPageFormat::Fixed);
}

#[test]
fn packed_maintenance_recovers_rewritten_pages_and_reclaims_old_arenas_after_every_fault() {
    verify_failed_maintenance_effects(1 << 20, DirectoryPageFormat::Lz4);
}

fn verify_failed_maintenance_effects(cache_bytes: u64, format: DirectoryPageFormat) {
    let (counting_core, counting_backend) = aged(format);
    prime_cache(&counting_core, cache_bytes);
    counting_backend.inject(usize::MAX, FailureMode::Before);
    maintain(&counting_core).unwrap();
    let effect_count = counting_backend.effects();
    assert!(
        effect_count > 10,
        "expected phase, directory, root, unlink and forget effects"
    );
    assert!(
        !counting_backend
            .0
            .lock()
            .unwrap()
            .group
            .exists(GroupFile::directory(1))
            .unwrap()
    );

    for ordinal in 1..=effect_count {
        for mode in [
            FailureMode::Before,
            FailureMode::After,
            FailureMode::TornDurable,
        ] {
            let (core, backend) = aged(format);
            prime_cache(&core, cache_bytes);
            backend.inject(ordinal, mode);
            assert!(maintain(&core).is_err());
            assert!(core.is_fenced());
            let restarted = backend.crash();
            let reopened = Core::open_with_backend(
                restarted.clone(),
                admission(),
                GROUP,
                CacheConfig::default(),
            )
            .unwrap_or_else(|error| panic!("reopen after effect {ordinal} failed: {error}"));
            assert_aged_values(&reopened, ordinal);
            // Recorded garbage was re-proved at reopen; resumed maintenance
            // reaches Idle with the old arena gone and nothing recorded.
            finish_after_reopen(&reopened);
            assert_aged_values(&reopened, ordinal);
            let status = reopened.maintenance_status().unwrap();
            assert_eq!(status.garbage_files, 0, "{ordinal}");
            assert!(
                !restarted
                    .0
                    .lock()
                    .unwrap()
                    .group
                    .exists(GroupFile::directory(1))
                    .unwrap(),
                "effect {ordinal}: the old arena survived"
            );
        }
    }
}

/// A facade table beside the untyped Core table "items": the facade refuses
/// to open a table that has no recorded type.
const MAINTAINED_ITEMS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("maintained");

fn read_maintained(core: &Core, key: &[u8]) -> Option<Vec<u8>> {
    let view = core.snapshot().unwrap();
    if !view.table_exists(MAINTAINED_ITEMS.name()).unwrap() {
        return None;
    }
    core.get_admitted(&view, MAINTAINED_ITEMS.name(), key, 16)
        .unwrap()
        .map(|value| value.as_bytes().to_vec())
}

/// Database writes whose inline maintenance runs a requested cycle. Each
/// acknowledged write must survive any later failed effect.
fn inline_writes(database: &Database, writes: &mut Vec<(Vec<u8>, Vec<u8>)>) -> Result<(), String> {
    for index in 0..24u16 {
        let key = format!("w{index:03}").into_bytes();
        let value = vec![index as u8; 12];
        let writer = database.begin_write().map_err(|error| error.to_string())?;
        {
            let mut table = writer
                .open_table(MAINTAINED_ITEMS)
                .map_err(|error| error.to_string())?;
            table
                .insert(key.as_slice(), value.as_slice())
                .map_err(|error| error.to_string())?;
        }
        writer.commit().map_err(|error| error.to_string())?;
        writes.push((key, value));
    }
    Ok(())
}

fn aged_database() -> (Database, CrashBackend) {
    let (core, backend) = aged(DirectoryPageFormat::Fixed);
    core.close().into_result().unwrap();
    let backend = backend.crash();
    let database = Database::builder(admission(), GROUP, CacheConfig::default())
        .open_with_backend(backend.clone())
        .unwrap();
    database
        .configure_maintenance(MaintenancePolicy {
            inline_units: 8,
            inline_mutations: 1,
            ..MaintenancePolicy::default()
        })
        .unwrap();
    database.request_compaction().unwrap();
    (database, backend)
}

#[test]
fn every_failed_inline_maintenance_effect_under_interleaved_writes_reopens() {
    let (database, counting) = aged_database();
    counting.inject(usize::MAX, FailureMode::Before);
    let mut writes = Vec::new();
    inline_writes(&database, &mut writes).unwrap();
    let status = database.maintenance_status().unwrap();
    assert!(status.cycle >= 1, "{status:?}");
    let effect_count = counting.effects();
    assert!(effect_count > 24 * 4);

    for ordinal in 1..=effect_count {
        for mode in [
            FailureMode::Before,
            FailureMode::After,
            FailureMode::TornDurable,
        ] {
            let (database, backend) = aged_database();
            backend.inject(ordinal, mode);
            let mut acknowledged = Vec::new();
            assert!(
                inline_writes(&database, &mut acknowledged).is_err(),
                "effect {ordinal} was not reached"
            );
            drop(database);
            let reopened = Core::open_with_backend(
                backend.crash(),
                admission(),
                GROUP,
                CacheConfig::default(),
            )
            .unwrap_or_else(|error| panic!("reopen after effect {ordinal} failed: {error}"));
            assert_aged_values(&reopened, ordinal);
            for (key, value) in &acknowledged {
                assert_eq!(
                    read_maintained(&reopened, key).as_ref(),
                    Some(value),
                    "{ordinal}"
                );
            }
            finish_after_reopen(&reopened);
            assert_eq!(reopened.maintenance_status().unwrap().garbage_files, 0);
        }
    }
}

/// CRC-32C (Castagnoli), as the root slot checksum uses.
fn crc32c(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0x82f6_3b78
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[test]
fn retired_root_formats_are_rejected_on_open_without_rewriting() {
    for magic in [b"KASUMI-KVROOT003", b"KASUMI-KVROOT004"] {
        let group = InMemoryGroup::new();
        let core =
            Core::create_with_backend(group.clone(), admission(), GROUP, CacheConfig::default())
                .unwrap();
        core.commit(&[Operation::create_table("items")]).unwrap();
        core.close().into_result().unwrap();
        let crashed = group.crash();
        // Checksum-valid slots that carry the retired magic.
        let mut originals = Vec::new();
        for slot in [RootSlot::A, RootSlot::B] {
            crashed.with_durable_root(slot, |bytes| {
                assert_eq!(&bytes[..16], b"KASUMI-KVROOT005");
                bytes[..16].copy_from_slice(magic);
                let checksum = crc32c(&bytes[..ROOT_SLOT_BYTES - 4]);
                bytes[ROOT_SLOT_BYTES - 4..].copy_from_slice(&checksum.to_le_bytes());
                let mut original = [0; ROOT_SLOT_BYTES];
                original.copy_from_slice(bytes);
                originals.push((slot, original));
            });
        }
        let failure = match Core::open_with_backend(
            crashed.clone(),
            admission(),
            GROUP,
            CacheConfig::default(),
        ) {
            Ok(_) => panic!("a retired root store opened"),
            Err(failure) => failure,
        };
        assert!(
            matches!(
                failure.original_error().and_then(CoreError::rejected_cause),
                Some(kasumi_kv::CoreErrorCause::Corrupt(
                    "retired root format is unsupported"
                ))
            ),
            "{failure}"
        );
        // Nothing was rewritten: both durable slots still carry the retired
        // image. The refused open closed its handle, so read a restart image.
        let after = crashed.crash();
        for (slot, original) in originals {
            let mut bytes = [0; ROOT_SLOT_BYTES];
            after.read_root(slot, &mut bytes).unwrap();
            assert_eq!(bytes, original);
        }
    }
}

#[test]
fn many_live_keys_share_bounded_admission_slots_and_reopen() {
    let backend = CrashBackend::default();
    let admission = SlotAdmission::new(128);
    let core = Core::create_with_backend(
        backend.clone(),
        admission.clone(),
        GROUP,
        CacheConfig::default(),
    )
    .unwrap();
    core.commit(&[Operation::create_table("items")]).unwrap();
    let mut operations = Vec::new();
    for index in 0..500u16 {
        operations.push(Operation::put(
            "items",
            format!("{index:04}").into_bytes(),
            vec![index as u8],
        ));
    }
    core.commit(&operations).unwrap();
    assert!(admission.live.load(Ordering::Acquire) <= 128);
    let crash = backend.crash();
    let closed = core.close();
    assert_eq!(
        closed.native_disposition(),
        BackendNativeDisposition::Drained
    );
    closed.into_result().unwrap();
    let mut disposal = core.into_disposal();
    assert!(disposal.dispose().complete());
    drop(disposal);
    assert_eq!(admission.live.load(Ordering::Acquire), 0);

    let reopened = Core::open_with_backend(
        crash,
        SlotAdmission::new(128),
        GROUP,
        CacheConfig::default(),
    )
    .unwrap();
    for index in [0u16, 249, 499] {
        assert_eq!(
            read(&reopened, format!("{index:04}").as_bytes()),
            Some(vec![index as u8])
        );
    }
}
