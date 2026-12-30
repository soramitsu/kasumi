// Production backup/restore futures exceed the default layout-query depth.
#![recursion_limit = "256"]

use kasumi_engine::test_utils::{SnapshotFixture, reserved_payload_bytes};
mod common;
use kasumi_engine::{Database, SecurityAudit};
use kasumi_store::{
    BackupDestination, FilesystemBackupDestination, NodeStore, TenantStore,
    test_utils::LocalKeyProvider,
};
use kasumi_types::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::Arc};

fn context() -> RequestContext {
    RequestContext {
        authorization: kasumi_types::RequestAuthorization::service_identity(),
        tenant: "checkpoint".into(),
        principal: "owner".into(),
        scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin]),
        request_id: "backup-proof-test".into(),
    }
}
/// A setup batch can miss the production 10 s write deadline on a loaded host
/// and still commit. Resolve it as the error instructs: let the original settle,
/// then repeat the same idempotency key, which replays its stored receipt.
async fn mutate_resolved(db: &Database, batch: MutationBatch) -> WriteReceipt {
    let window = tokio::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        match db.mutate(context(), batch.clone()).await {
            Ok(receipt) => return receipt,
            Err(error)
                if error.code == ErrorCode::UnknownOutcome
                    && error.message.starts_with("write deadline exceeded")
                    && tokio::time::Instant::now() < window =>
            {
                eprintln!(
                    "fixture resolves setup batch {} after a missed write deadline",
                    batch.idempotency_key
                );
                while db.fixture_running_proposals() != 0 && tokio::time::Instant::now() < window {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }
            Err(error) => panic!("setup batch {} rejected: {error:?}", batch.idempotency_key),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn captured_and_historical_backup_verification_fit_fixed_production_workspace() {
    let maximum = 480 << 20;
    let fixture = Fixture::with_admission(
        Limits {
            max_batch_bytes: 1 << 20,
            max_result_bytes: 1 << 20,
            ..Limits::default()
        },
        kasumi_engine::admission::AdmissionConfig {
            max_inflight_bytes: Some(maximum),
            ..Default::default()
        },
        true,
    )
    .await;
    for index in 0..40 {
        let id = format!("large-{index}");
        mutate_resolved(
            &fixture.db,
            MutationBatch {
                idempotency_key: id.clone(),
                read_set: vec![],
                operations: vec![Mutation::Put {
                    collection: "journal".into(),
                    id,
                    body: json!({"payload": "x".repeat(768 << 10)}),
                    expected: Precondition::Absent,
                }],
            },
        )
        .await;
    }
    let resident = fixture
        .db
        .engine()
        .fixture_snapshot(fixture.store.scratch_disk())
        .unwrap()
        .len();
    // Both production archival lanes and the service ledger are installed.
    // The former proportional verifier cannot fit alongside those same reserves.
    assert!(fixture.db.audit_maintenance_status().is_some());
    assert!(resident * 3 + (256 << 20) + 2 * AuditRetentionBudget::MAINTENANCE_BYTES > maximum);
    let production_payload = fixture.production_payload_baseline().await;
    let proof = fixture
        .db
        .backup_checkpoint_named(context(), "approved", uuid::Uuid::new_v4())
        .await
        .unwrap();
    assert_eq!(proof.checkpoint().tenant, "checkpoint");
    let published_payload = fixture.settled_payload().await;
    assert!(
        published_payload >= production_payload
            && published_payload - production_payload <= 1 << 20,
        "committed proof metadata stays bounded independently of the backup payload"
    );
    let independently_verified = fixture
        .db
        .verify_backup_checkpoint_named(context(), "approved", proof.checkpoint().backup_id)
        .await
        .unwrap();
    assert_eq!(independently_verified.checkpoint(), proof.checkpoint());
    assert_eq!(fixture.settled_payload().await, published_payload);
    fixture.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn restore_hands_off_verified_workspace_with_production_and_destination_reserves() {
    let fixture = Fixture::with_admission(
        Limits::default(),
        kasumi_engine::admission::AdmissionConfig {
            max_inflight_bytes: Some(640 << 20),
            ..Default::default()
        },
        true,
    )
    .await;
    fixture.write("retained").await;
    let checkpoint = fixture
        .db
        .backup_checkpoint_named(context(), "approved", uuid::Uuid::new_v4())
        .await
        .unwrap()
        .checkpoint()
        .clone();
    let admission = fixture.audit.admission().clone();
    assert!(fixture.db.audit_maintenance_status().is_some());
    let production_payload = fixture.production_payload_baseline().await;
    // Keep the real service/tenant maintenance pools plus the native destination
    // charge installed throughout verification, materialization and publication.
    let destination_workspace = admission.reserve(128 << 20, None).unwrap();
    let previous_verification = admission.reserve(128 << 20, None).unwrap();
    assert!(
        admission.reserve((64 << 20) + 1, None).is_err(),
        "the previous additive materialization strategy must not fit"
    );
    drop(previous_verification);
    let node = fixture
        .physical
        .storage
        .create_new(
            fixture.directory.path().join("restore-budget.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )
        .unwrap();
    // A shut down node keeps its census registration until its last facade
    // is retired.
    let mut node_retirement = node.clone().retire();
    let target = TenantStore::initialize_catalog_fixture(
        node.clone(),
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0xD8; 32])),
    )
    .await
    .unwrap();
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        target.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await
    .unwrap();
    let document_backing = document_backing_bytes(&target, &admission).await;
    let source = kasumi_engine::RestoreSource {
        destination_alias: "approved".into(),
        destination: fixture.destination.clone(),
        keys: Arc::new(LocalKeyProvider::new([0xD8; 32])),
        timeout_ms: 60_000,
    };
    let restored = kasumi_engine::restore_local(
        &source,
        domains.clone(),
        common::local_restore_request(context(), &checkpoint, uuid::Uuid::new_v4()),
        admission.clone(),
        fixture.audit.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        restored.engine().generation().unwrap().state.document_count,
        1
    );
    let proposal_metadata = Database::fixture_proposal_metadata_bytes().unwrap();
    let expected_live = production_payload
        + (128 << 20)
        + snapshot_owner_bytes()
        + proposal_metadata
        + document_backing;
    let restored_payload = fixture.settled_payload().await;
    assert!(
        restored_payload >= expected_live && restored_payload - expected_live <= 1 << 20,
        "target node metadata remains bounded: restored={restored_payload} expected={expected_live} baseline={production_payload} proposal={proposal_metadata} snapshot={:?}",
        admission.snapshot(),
    );
    let restore_metadata = restored_payload - expected_live;
    let settled = settled_admission(&admission).await;
    assert_eq!(
        settled.reserved_bytes - settled.bookkeeping_bytes - settled.resident_reserved_bytes,
        128 << 20,
        "only the held destination operation remains; materialization has fully retired"
    );
    // Restore's mandatory audit proposal installs its own fixed registry. A
    // successful drain releases that registry and retires the selected
    // application source (its Cell, retained decode workspace and the selected
    // reader's native leases) while the group facade stays live.
    restored.shutdown().await.unwrap();
    let selected_source = (restored_payload - proposal_metadata)
        .checked_sub(fixture.settled_payload().await)
        .expect("drain releases the proposal registry");
    assert!(
        selected_source >= document_backing && selected_source - document_backing <= 1 << 20,
        "drain retires both document tables and the bounded selected source: released={selected_source} tables={document_backing}"
    );
    domains.custody().store().shutdown().await.unwrap();
    target.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(restored);
    drop(domains);
    drop(target);
    drop(node);
    assert_eq!(
        node_retirement.retry(),
        kasumi_store::StorageCensusDisposition::Retired
    );
    let (before_reopen_payload, before_reopen_reservations) = fixture.settled().await;
    assert_eq!(
        before_reopen_payload,
        production_payload + (128 << 20),
        "restore retains nothing once its node is retired"
    );
    let node = fixture
        .physical
        .storage
        .open_existing(
            fixture.directory.path().join("restore-budget.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )
        .unwrap();
    let mut node_retirement = node.clone().retire();
    let (before_catalog_open, before_catalog_reservations) = fixture.settled().await;
    // Reopening each decoded catalog retains its typed allocation charge with
    // its owner. The restored catalog's shape can differ from the source.
    let target = TenantStore::open_existing_fixture(
        node.clone(),
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0xD8; 32])),
    )
    .await
    .unwrap();
    let (after_application_catalog, reservations) = fixture.settled().await;
    let application_catalog_charge = after_application_catalog
        .checked_sub(before_catalog_open)
        .expect("application catalog charge cannot reduce installed memory");
    assert!(application_catalog_charge > 0 && application_catalog_charge <= 1 << 20);
    assert_eq!(reservations, before_catalog_reservations + 1);
    let domains = kasumi_store::test_utils::open_existing_custody_fixture(
        target,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await
    .unwrap();
    let (after_custody_catalog, reservations) = fixture.settled().await;
    let custody_catalog_charge = after_custody_catalog
        .checked_sub(after_application_catalog)
        .expect("custody catalog charge cannot reduce installed memory");
    assert!(custody_catalog_charge > 0 && custody_catalog_charge <= 1 << 20);
    assert_eq!(reservations, before_catalog_reservations + 2);
    let reopened =
        kasumi_engine::open_local(domains, policy(), Limits::default(), fixture.audit.clone())
            .await
            .unwrap();
    assert_eq!(
        reopened.engine().generation().unwrap().state.document_count,
        1
    );
    // Reopening selects the same source shape the restored database retained.
    assert_eq!(
        fixture.settled_payload().await,
        production_payload
            + (128 << 20)
            + snapshot_owner_bytes()
            + document_backing
            + restore_metadata
            + application_catalog_charge
            + custody_catalog_charge
    );
    reopened.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(reopened);
    drop(node);
    assert_eq!(
        node_retirement.retry(),
        kasumi_store::StorageCensusDisposition::Retired
    );
    assert_eq!(
        fixture.settled().await,
        (before_reopen_payload, before_reopen_reservations)
    );
    drop(destination_workspace);
    assert_eq!(fixture.settled_payload().await, production_payload);
    fixture.close().await;
}

#[tokio::test]
async fn cancelled_restore_publication_keeps_storage_and_workspace_until_write_drains() {
    use std::sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    };
    type Pause = (
        tokio::sync::oneshot::Sender<()>,
        std::sync::mpsc::Receiver<()>,
    );
    #[derive(Clone, Debug)]
    struct PausedBackend {
        inner: kasumi_store::test_utils::FaultBackend,
        pause: Arc<Mutex<Option<Pause>>>,
        blocked: Arc<AtomicBool>,
    }
    impl PausedBackend {
        fn crash(&self) -> Self {
            Self {
                inner: self.inner.crash(),
                pause: Arc::new(Mutex::new(None)),
                blocked: Arc::new(AtomicBool::new(false)),
            }
        }
    }
    impl kasumi_kv::SegmentGroupBackend for PausedBackend {
        fn reserve_transaction(
            &self,
            plan: &kasumi_kv::TransactionSpacePlan,
        ) -> std::result::Result<(), kasumi_kv::TransactionReserveError> {
            self.inner.reserve_transaction(plan)
        }
        fn finish_transaction(&self, group_id: [u8; 16], batch_seq: u64) -> std::io::Result<()> {
            self.inner.finish_transaction(group_id, batch_seq)
        }
        fn cancel_transaction(&self, group_id: [u8; 16], batch_seq: u64) -> std::io::Result<()> {
            self.inner.cancel_transaction(group_id, batch_seq)
        }

        fn read_root(
            &self,
            slot: kasumi_kv::RootSlot,
            out: &mut [u8; kasumi_kv::ROOT_SLOT_BYTES],
        ) -> std::io::Result<()> {
            self.inner.read_root(slot, out)
        }
        fn write_root(
            &self,
            slot: kasumi_kv::RootSlot,
            bytes: &[u8; kasumi_kv::ROOT_SLOT_BYTES],
        ) -> std::io::Result<()> {
            self.inner.write_root(slot, bytes)
        }
        fn sync_root(&self) -> std::io::Result<()> {
            self.inner.sync_root()
        }
        fn visit_entries(
            &self,
            visitor: &mut dyn FnMut(&std::ffi::OsStr) -> std::io::Result<()>,
        ) -> std::io::Result<()> {
            self.inner.visit_entries(visitor)
        }
        fn exists(&self, file: kasumi_kv::GroupFile) -> std::io::Result<bool> {
            self.inner.exists(file)
        }
        fn create(&self, file: kasumi_kv::GroupFile) -> std::io::Result<()> {
            self.inner.create(file)
        }
        fn len(&self, file: kasumi_kv::GroupFile) -> std::io::Result<u64> {
            self.inner.len(file)
        }
        fn read(
            &self,
            file: kasumi_kv::GroupFile,
            offset: u64,
            bytes: &mut [u8],
        ) -> std::io::Result<()> {
            self.inner.read(file, offset, bytes)
        }
        fn set_len(&self, file: kasumi_kv::GroupFile, length: u64) -> std::io::Result<()> {
            self.inner.set_len(file, length)
        }
        fn sync(&self, file: kasumi_kv::GroupFile) -> std::io::Result<()> {
            self.inner.sync(file)
        }
        fn write(
            &self,
            file: kasumi_kv::GroupFile,
            offset: u64,
            bytes: &[u8],
        ) -> std::io::Result<()> {
            let pause = self.pause.lock().unwrap().take();
            if let Some((started, release)) = pause {
                self.blocked.store(true, Ordering::SeqCst);
                let _ = started.send(());
                // A regression to synchronous runtime I/O must fail instead of
                // hanging the test process indefinitely.
                let result = release.recv_timeout(std::time::Duration::from_secs(5));
                self.blocked.store(false, Ordering::SeqCst);
                result.map_err(std::io::Error::other)?;
            }
            self.inner.write(file, offset, bytes)
        }
        fn unlink(&self, file: kasumi_kv::GroupFile) -> std::io::Result<()> {
            self.inner.unlink(file)
        }
        fn sync_names(&self) -> std::io::Result<()> {
            self.inner.sync_names()
        }
        fn close(&self) -> kasumi_kv::BackendCloseOutcome {
            self.inner.close()
        }
    }
    let fixture = Fixture::with_admission(Limits::default(), Default::default(), true).await;
    fixture.write("retained").await;
    let checkpoint = fixture
        .db
        .backup_checkpoint_named(context(), "approved", uuid::Uuid::new_v4())
        .await
        .unwrap()
        .checkpoint()
        .clone();
    let admission = fixture.audit.admission().clone();
    let production_payload = fixture.production_payload_baseline().await;
    let backend = PausedBackend {
        inner: kasumi_store::test_utils::FaultBackend::new(),
        pause: Arc::new(Mutex::new(None)),
        blocked: Arc::new(AtomicBool::new(false)),
    };
    let node = NodeStore::create_fixture_backend_on_disk(
        backend.clone(),
        kasumi_store::test_utils::storage_admission(),
        fixture.physical.storage.persistent.clone(),
        fixture.store.scratch_disk().clone(),
    )
    .unwrap();
    // A node keeps its census registration until it is shut down and its last
    // facade is retired; the target below holds another facade.
    let mut node_retirement = node.clone().retire();
    let target = TenantStore::initialize_catalog_fixture(
        node.clone(),
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0xD8; 32])),
    )
    .await
    .unwrap();
    let weak = Arc::downgrade(&target);
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        target,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await
    .unwrap();
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    *backend.pause.lock().unwrap() = Some((started_tx, release_rx));
    let source = kasumi_engine::RestoreSource {
        destination_alias: "approved".into(),
        destination: fixture.destination.clone(),
        keys: Arc::new(LocalKeyProvider::new([0xD8; 32])),
        timeout_ms: 30_000,
    };
    let audit = fixture.audit.clone();
    let owned_admission = admission.clone();
    let request = common::local_restore_request(context(), &checkpoint, uuid::Uuid::new_v4());
    let mut task = tokio::spawn(async move {
        kasumi_engine::restore_local(&source, domains, request, owned_admission, audit).await
    });
    // The paused backend keeps `started_tx` until a write takes it, so a
    // restore that ends before publication must fail this test, not hang it.
    tokio::select! {
        started = started_rx => started.unwrap(),
        outcome = &mut task => panic!(
            "restore ended before its publication write: {:?}",
            outcome.map(|result| result.err().map(|error| format!("{error:#}")))
        ),
        _ = tokio::time::sleep(std::time::Duration::from_secs(120)) => {
            panic!("restore reached no publication write within 120 s")
        }
    }
    assert!(
        backend.blocked.load(Ordering::SeqCst),
        "publication blocked the async executor"
    );
    // This is a single-thread runtime; this timer can run only if the storage
    // write belongs to a separate owned worker.
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    assert!(backend.blocked.load(Ordering::SeqCst));
    task.abort();
    assert!(matches!(task.await, Err(error) if error.is_cancelled()));
    assert!(weak.upgrade().is_some());
    assert!(fixture.reserved_payload() > production_payload);
    assert!(admission.snapshot().inflight_operations > 0);
    release_tx.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        // Publication destroys its stores before its final workspace charge.
        // Wait for that same operation's ledger retirement as well as the last
        // storage facade; target disposal alone is not worker completion.
        while weak.upgrade().is_some() || admission.snapshot().inflight_operations != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    // Only the test's own node remains; the drained restore kept nothing else.
    node.shutdown().await.unwrap();
    drop(node);
    assert_eq!(
        node_retirement.retry(),
        kasumi_store::StorageCensusDisposition::Retired
    );
    assert_eq!(fixture.settled_payload().await, production_payload);
    // Cancellation before the final manifest cannot publish a partial genesis.
    let node = NodeStore::open_fixture_backend_on_disk(
        backend.crash(),
        kasumi_store::test_utils::storage_admission(),
        fixture.physical.storage.persistent.clone(),
        fixture.store.scratch_disk().clone(),
    )
    .unwrap();
    let reopened = TenantStore::open_existing_fixture(
        node,
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0xD8; 32])),
    )
    .await
    .unwrap();
    assert!(
        reopened
            .get("engine.bootstrap", b"manifest")
            .unwrap()
            .is_none()
    );
    reopened.shutdown().await.unwrap();
    fixture.close().await;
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
/// The restored database is a standalone group: its owner admits only the
/// local transfer cells.
fn snapshot_owner_bytes() -> u64 {
    kasumi_raft::SnapshotBufferOwner::required_bytes_for(
        kasumi_raft::LOCAL_SNAPSHOT_BUFFER_CELLS,
        kasumi_raft::SNAPSHOT_BUFFER_SLOTS,
    )
    .unwrap()
}

/// Each unpublished bootstrap document source owns two full encrypted native
/// groups, including their fixed directory/pin indexes, 256 descriptor slots,
/// and both prepaid transaction-file vectors. Use the actual native constructor
/// and exact installed governor to price those owners; optional page/value
/// cache credit is excluded and stays within the existing residual allowance.
async fn document_backing_bytes(
    store: &TenantStore,
    admission: &Arc<kasumi_engine::admission::NodeAdmission>,
) -> u64 {
    let disk = store.scratch_disk();
    let before = settled_admission(admission).await;
    let census = disk.memory().storage_census().snapshot();
    let tables = [
        kasumi_store::EncryptedTable::new(disk, 128 << 20, disk.native_cache_config())
            .unwrap_or_else(|original| std::panic::panic_any(original)),
        kasumi_store::EncryptedTable::new(disk, 128 << 20, disk.native_cache_config())
            .unwrap_or_else(|original| std::panic::panic_any(original)),
    ];
    let installed = settled_admission(admission).await;
    let fixed = installed
        .resident_reserved_bytes_by_origin
        .other_ordinary
        .checked_sub(before.resident_reserved_bytes_by_origin.other_ordinary)
        .expect("two native scratch groups retain their fixed owners");
    assert!(fixed > 0);
    let active = disk.memory().storage_census().snapshot();
    assert_eq!(active.databases, census.databases + 2);
    assert_eq!(active.segment_groups, census.segment_groups + 2);
    for table in &tables {
        table
            .close()
            .unwrap_or_else(|original| std::panic::panic_any(original));
    }
    drop(tables);
    let retired = settled_admission(admission).await;
    assert_eq!(
        retired.resident_reserved_bytes,
        before.resident_reserved_bytes
    );
    assert_eq!(retired.live_reservations, before.live_reservations);
    let retired = disk.memory().storage_census().snapshot();
    assert_eq!(retired.databases, census.databases);
    assert_eq!(retired.segment_groups, census.segment_groups);
    assert_eq!(retired.retained_panics, census.retained_panics);
    fixed
        + kasumi_engine::admission::MemoryCore::required_installed_reservation_bytes(64 << 10)
            .unwrap()
}

/// Retain one actual coherent observation from two maintenance periods. The
/// ordering prefers completed operation/native work; it never constructs an
/// imaginary snapshot from independent minima of different counters.
async fn settled_admission(
    admission: &kasumi_engine::admission::NodeAdmission,
) -> kasumi_engine::admission::AdmissionSnapshot {
    let quietness = |sample: &kasumi_engine::admission::AdmissionSnapshot| {
        (
            sample.inflight_operations,
            sample.resident_reserved_bytes_by_origin.other_ordinary,
            sample.live_reservations,
            sample.resident_reserved_bytes,
        )
    };
    let mut settled = admission.snapshot();
    let until = tokio::time::Instant::now() + std::time::Duration::from_millis(500);
    while tokio::time::Instant::now() < until {
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        let sample = admission.snapshot();
        if quietness(&sample) < quietness(&settled) {
            settled = sample;
        }
    }
    settled
}

struct Fixture {
    directory: tempfile::TempDir,
    physical: common::PhysicalFixture,
    db: Arc<Database>,
    audit: Arc<SecurityAudit>,
    store: Arc<TenantStore>,
    node: NodeStore,
    destination: Arc<FilesystemBackupDestination>,
}
impl Fixture {
    fn reserved_payload(&self) -> u64 {
        reserved_payload_bytes(self.audit.admission())
            .checked_sub(self.physical.initial_disk_metadata_bytes)
            .expect("actual installed disk metadata remains charged")
    }
    /// At a boundary with no concurrent fixture request, drain actual audit
    /// jobs and pause retention only for one coherent accounting census. The
    /// guard drops before the caller starts another API request or shutdown.
    async fn settled(&self) -> (u64, usize) {
        let _quiescent = self.audit.quiescent_jobs_for_test().await;
        let snapshot = self.audit.admission().snapshot();
        let payload = snapshot
            .reserved_bytes
            .checked_sub(snapshot.bookkeeping_bytes)
            .expect("admission bookkeeping exceeds its total charge")
            .checked_sub(self.physical.initial_disk_metadata_bytes)
            .expect("actual installed disk metadata remains charged");
        (payload, snapshot.live_reservations)
    }
    async fn settled_payload(&self) -> u64 {
        self.settled().await.0
    }
    async fn production_payload_baseline(&self) -> u64 {
        let bytes = self.settled_payload().await;
        assert!(
            bytes >= 3 * AuditRetentionBudget::MAINTENANCE_BYTES + snapshot_owner_bytes(),
            "production maintenance lanes and the serving snapshot inventory stay charged"
        );
        bytes
    }
    async fn new() -> Self {
        Self::with_limits(Limits::default()).await
    }
    async fn with_limits(limits: Limits) -> Self {
        Self::with_admission(limits, Default::default(), false).await
    }
    async fn with_admission(
        limits: Limits,
        config: kasumi_engine::admission::AdmissionConfig,
        production: bool,
    ) -> Self {
        Self::bounded(limits, config, production, 256 << 30).await
    }

    async fn bounded(
        limits: Limits,
        config: kasumi_engine::admission::AdmissionConfig,
        production: bool,
        scratch: u64,
    ) -> Self {
        let directory = kasumi_store::test_utils::private_tempdir().unwrap();
        let config = kasumi_engine::test_utils::admission_config_with_bookkeeping(config).unwrap();
        let physical = common::PhysicalFixture::with_scratch_limit(
            &directory.path().join("node.kv"),
            config,
            scratch,
        );
        let admission = physical.storage.admission.clone();
        let node = physical
            .storage
            .create_new(
                directory.path().join("node.kv"),
                kasumi_store::test_utils::NODE_STORE_ID,
            )
            .unwrap();
        let audit = common::security_audit(node.clone(), admission.clone()).await;
        let store = TenantStore::initialize_catalog_fixture(
            node.clone(),
            "checkpoint".into(),
            Arc::new(LocalKeyProvider::new([0xD8; 32])),
        )
        .await
        .unwrap();
        let stores = kasumi_store::test_utils::initialize_custody_fixture(
            store.clone(),
            std::sync::Arc::new(kasumi_store::test_utils::LocalKeyProvider::new([241; 32])),
        )
        .await
        .unwrap();
        let db = if production {
            kasumi_engine::open_local(stores, policy(), limits, audit.clone())
                .await
                .unwrap()
        } else {
            kasumi_engine::test_utils::open_fixture(stores, policy(), limits, audit.clone())
                .await
                .unwrap()
        };
        db.administer(
            context(),
            Operation::CreateCollection(CollectionDefinition {
                name: "journal".into(),
                write_mode: CollectionWriteMode::AppendOnly,
                retention_class: CollectionRetentionClass::ArchivableHistory,
                schema: json!({"type":"object"}),
                indexes: vec![],
                strict_read_audit: false,
            }),
        )
        .await
        .unwrap();
        let destination = Arc::new(
            FilesystemBackupDestination::new(
                directory.path().join("backups"),
                16 << 20,
                physical.storage.persistent.clone(),
            )
            .unwrap(),
        );
        db.install_archive_destination("approved".into(), destination.clone())
            .unwrap();
        Self {
            directory,
            physical,
            db,
            audit,
            store,
            node,
            destination,
        }
    }
    async fn write(&self, id: &str) -> WriteReceipt {
        self.db
            .mutate(
                context(),
                MutationBatch {
                    idempotency_key: id.into(),
                    read_set: vec![],
                    operations: vec![Mutation::Put {
                        collection: "journal".into(),
                        id: id.into(),
                        body: serde_json::from_str(
                            r#"{"amount":90071992547409931234567890.123456789}"#,
                        )
                        .unwrap(),
                        expected: Precondition::Absent,
                    }],
                },
            )
            .await
            .unwrap()
    }
    async fn close(&self) {
        self.db.shutdown().await.unwrap();
        self.audit.shutdown().await.unwrap();
        self.node.shutdown().await.unwrap();
    }
}

#[tokio::test]
async fn checkpoint_binds_actual_generation_complete_graph_keys_and_encrypted_restart() {
    let fixture = Fixture::new().await;
    let first = fixture.write("first").await;
    fixture
        .db
        .archive_history(
            context(),
            ArchiveHistory {
                archive_id: "period-one".into(),
                collection: "journal".into(),
                cutoff_revision: first.revision,
                destination: "approved".into(),
            },
        )
        .await
        .unwrap();
    let first_proof = fixture
        .db
        .backup_checkpoint(
            context(),
            fixture.destination.as_ref(),
            uuid::Uuid::new_v4(),
        )
        .await
        .unwrap();
    fixture.store.rotate_data_key().await.unwrap();
    let second = fixture.write("second").await;
    let snapshot = fixture
        .db
        .engine()
        .fixture_snapshot(fixture.store.scratch_disk())
        .unwrap();
    let state = fixture.db.engine().generation().unwrap();
    let revision = state.state.revision;
    let incarnation = state.state.incarnation.clone();
    drop(state);
    let proof = fixture
        .db
        .backup_checkpoint_named(context(), "approved", uuid::Uuid::new_v4())
        .await
        .unwrap();
    assert_eq!(proof.tenant(), "checkpoint");
    assert_eq!(proof.source_incarnation(), incarnation);
    assert_eq!(proof.revision(), revision);
    assert!(proof.revision() >= second.revision);
    assert_eq!(proof.resident_sha256(), snapshot.sha256());
    let bytes = fixture
        .destination
        .session_get(
            proof.backup_id(),
            kasumi_store::BackupSessionSlot::Object(proof.backup_id()),
            8 << 20,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        proof.manifest_ciphertext_sha256(),
        hex::encode(Sha256::digest(&bytes))
    );
    assert_ne!(
        first_proof.key_lineage_digest(),
        proof.key_lineage_digest(),
        "rotation changes actual wrapped-key dependencies"
    );
    let verified = fixture
        .db
        .verify_backup_checkpoint_named(context(), "approved", proof.backup_id())
        .await
        .unwrap();
    assert_eq!(verified.checkpoint(), proof.checkpoint());
    // Mutating live state never changes the identity of an already published backup.
    fixture.write("third").await;
    assert_eq!(
        fixture
            .db
            .verify_backup_checkpoint(context(), fixture.destination.as_ref(), proof.backup_id())
            .await
            .unwrap()
            .checkpoint(),
        proof.checkpoint()
    );
    let path = fixture.directory.path().join("node.kv");
    let destination = fixture.destination.clone();
    fixture.close().await;
    let Fixture {
        directory,
        physical,
        db,
        audit,
        store,
        node,
        ..
    } = fixture;
    drop(db);
    drop(audit);
    drop(store);
    drop(node);
    let node = physical
        .storage
        .open_existing(&path, kasumi_store::test_utils::NODE_STORE_ID)
        .unwrap();
    let audit =
        common::existing_security_audit(node.clone(), physical.storage.admission.clone()).await;
    let store = TenantStore::open_existing_fixture(
        node.clone(),
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0xD8; 32])),
    )
    .await
    .unwrap();
    let db = kasumi_engine::test_utils::open_fixture(
        kasumi_store::test_utils::open_existing_custody_fixture(
            store,
            std::sync::Arc::new(kasumi_store::test_utils::LocalKeyProvider::new([241; 32])),
        )
        .await
        .unwrap(),
        policy(),
        Limits::default(),
        audit.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        db.verify_backup_checkpoint(context(), destination.as_ref(), proof.backup_id())
            .await
            .unwrap()
            .checkpoint(),
        proof.checkpoint()
    );
    db.shutdown().await.unwrap();
    audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop(db);
    drop(audit);
    drop(directory);
}

#[derive(Clone, Copy)]
enum ObjectReadFault {
    Missing,
    Corrupt,
    CorruptReplay,
    PauseReplay,
}

// Model one faulty remote response without mutating an enrolled local file.
// The healthy destination still performs its original bounded read; only the
// selected session/object response changes, and all other errors propagate.
struct FaultyObjectRead {
    inner: Arc<FilesystemBackupDestination>,
    session: uuid::Uuid,
    object: uuid::Uuid,
    fault: ObjectReadFault,
    paused: tokio::sync::Notify,
    reads: std::sync::atomic::AtomicUsize,
}
impl FaultyObjectRead {
    fn new(
        inner: Arc<FilesystemBackupDestination>,
        session: uuid::Uuid,
        object: uuid::Uuid,
        fault: ObjectReadFault,
    ) -> Self {
        Self {
            inner,
            session,
            object,
            fault,
            paused: Default::default(),
            reads: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    fn assert_read(&self) {
        assert!(self.reads.swap(0, std::sync::atomic::Ordering::Relaxed) > 0);
    }
}
#[async_trait::async_trait]
impl BackupDestination for FaultyObjectRead {
    fn namespace_binding(&self) -> anyhow::Result<kasumi_types::BackupNamespaceBinding> {
        self.inner.namespace_binding()
    }
    async fn put(&self, id: uuid::Uuid, bytes: kasumi_store::BackupUpload) -> anyhow::Result<()> {
        self.inner.put(id, bytes).await
    }
    async fn get(&self, id: uuid::Uuid, limit: usize) -> anyhow::Result<Vec<u8>> {
        self.inner.get(id, limit).await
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
        limit: usize,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        let mut value = self.inner.session_get(session, slot, limit).await?;
        if session == self.session && slot == kasumi_store::BackupSessionSlot::Object(self.object) {
            let bytes = value
                .as_mut()
                .ok_or_else(|| anyhow::anyhow!("fault fixture object is missing"))?;
            let last = bytes
                .last_mut()
                .ok_or_else(|| anyhow::anyhow!("fault fixture object is empty"))?;
            let prior = self
                .reads
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            match self.fault {
                ObjectReadFault::Missing => value = None,
                ObjectReadFault::CorruptReplay | ObjectReadFault::PauseReplay if prior == 0 => {}
                ObjectReadFault::PauseReplay => {
                    self.paused.notify_one();
                    std::future::pending::<()>().await;
                }
                ObjectReadFault::Corrupt | ObjectReadFault::CorruptReplay => *last ^= 1,
            }
        }
        Ok(value)
    }
}

async fn first_chunk(fixture: &Fixture, session: uuid::Uuid) -> uuid::Uuid {
    let manifest = fixture
        .destination
        .session_get(
            session,
            kasumi_store::BackupSessionSlot::Object(session),
            8 << 20,
        )
        .await
        .unwrap();
    let manifest = manifest.unwrap();
    let contents = fixture
        .store
        .decrypt_backup_object(&manifest, session, 4 << 20)
        .await
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&contents.snapshot).unwrap();
    let page_id = uuid::Uuid::parse_str(value["last_page"]["object_id"].as_str().unwrap()).unwrap();
    let encrypted_page = fixture
        .destination
        .session_get(
            session,
            kasumi_store::BackupSessionSlot::Object(page_id),
            8 << 20,
        )
        .await
        .unwrap()
        .unwrap();
    let page = fixture
        .store
        .decrypt_backup_object(&encrypted_page, page_id, 4 << 20)
        .await
        .unwrap();
    let page: serde_json::Value = serde_json::from_slice(&page.snapshot).unwrap();
    let resident = page["chunks"][0]["object_id"].as_str().unwrap();
    uuid::Uuid::parse_str(resident).unwrap()
}

fn replay_body(index: usize) -> serde_json::Value {
    let text: String = (0..16)
        .map(|part| format!("r{index:03x}{part:04x}").repeat(6 << 10))
        .collect();
    json!({"payload":text})
}

fn assert_replayed_documents(db: &Database, count: usize) {
    let generation = db.engine().generation().unwrap();
    assert_eq!(generation.state.document_count as usize, count);
    for index in 0..36 {
        let document = kasumi_engine::test_utils::fixture_document(
            &generation,
            "journal",
            &format!("oversized-{index}"),
        )
        .unwrap();
        assert_eq!(document.body, replay_body(index));
    }
    assert!(
        !generation.state.collections["journal"]
            .documents
            .contains_key("newer")
    );
    if count == 37 {
        let document =
            kasumi_engine::test_utils::fixture_document(&generation, "journal", "after-recovery")
                .unwrap();
        assert_eq!(document.body, json!({"new":true}));
    }
}

async fn replay_restore_and_reopen(fixture: &Fixture, checkpoint: &FullBackupCheckpoint) {
    let path = fixture.directory.path().join("streaming-restore.kv");
    let storage = &fixture.physical.storage;
    let node = storage
        .create_new(path.clone(), kasumi_store::test_utils::NODE_STORE_ID)
        .unwrap();
    let mut retirement = node.clone().retire();
    let app_keys = Arc::new(LocalKeyProvider::new([0xD8; 32]));
    let raft_keys = Arc::new(LocalKeyProvider::new([241; 32]));
    let target = TenantStore::initialize_catalog_fixture(
        node.clone(),
        "checkpoint".into(),
        app_keys.clone(),
    )
    .await
    .unwrap();
    let domains =
        kasumi_store::test_utils::initialize_custody_fixture(target.clone(), raft_keys.clone())
            .await
            .unwrap();
    let source = kasumi_engine::RestoreSource {
        destination_alias: "approved".into(),
        destination: fixture.destination.clone(),
        keys: app_keys.clone(),
        timeout_ms: 60_000,
    };
    let restored = Box::pin(kasumi_engine::restore_local(
        &source,
        domains.clone(),
        common::local_restore_request(context(), checkpoint, uuid::Uuid::new_v4()),
        fixture.audit.admission().clone(),
        fixture.audit.clone(),
    ))
    .await
    .unwrap();
    drop(source);
    assert_replayed_documents(&restored, 36);
    assert!(restored.engine().generation().unwrap().state.suspended);
    restored.complete_restore(context()).await.unwrap();
    restored
        .administer(context(), Operation::Suspend(false))
        .await
        .unwrap();
    assert_eq!(
        restored
            .get(&context(), "journal", "oversized-35")
            .await
            .unwrap()
            .unwrap()
            .body,
        replay_body(35)
    );
    mutate_resolved(
        &restored,
        MutationBatch {
            idempotency_key: "after-recovery".into(),
            read_set: vec![],
            operations: vec![Mutation::Put {
                collection: "journal".into(),
                id: "after-recovery".into(),
                body: json!({"new":true}),
                expected: Precondition::Absent,
            }],
        },
    )
    .await;
    assert_replayed_documents(&restored, 37);
    restored.shutdown().await.unwrap();
    domains.custody().store().shutdown().await.unwrap();
    target.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop((restored, domains, target, node));
    assert_eq!(
        retirement.retry(),
        kasumi_store::StorageCensusDisposition::Retired
    );
    let node = storage
        .open_existing(path, kasumi_store::test_utils::NODE_STORE_ID)
        .unwrap();
    let mut retirement = node.clone().retire();
    let target = TenantStore::open_existing_fixture(node.clone(), "checkpoint".into(), app_keys)
        .await
        .unwrap();
    let domains = kasumi_store::test_utils::open_existing_custody_fixture(target, raft_keys)
        .await
        .unwrap();
    let reopened = Box::pin(kasumi_engine::open_local(
        domains,
        policy(),
        Limits::default(),
        fixture.audit.clone(),
    ))
    .await
    .unwrap();
    assert_replayed_documents(&reopened, 37);
    assert_eq!(
        reopened
            .get(&context(), "journal", "oversized-0")
            .await
            .unwrap()
            .unwrap()
            .body,
        replay_body(0)
    );
    reopened.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    drop((reopened, node));
    assert_eq!(
        retirement.retry(),
        kasumi_store::StorageCensusDisposition::Retired
    );
}

// The replay reader cannot occupy the only executor or the sole blocking
// slot needed by the real filesystem destination's session_get.
#[test]
fn historical_verification_replays_a_larger_image_and_rejects_changed_rereads() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap()
        .block_on(Box::pin(exercise_replay()));
}

async fn exercise_replay() {
    let fixture = Fixture::bounded(
        Limits {
            max_batch_bytes: 1 << 20,
            max_result_bytes: 1 << 20,
            ..Limits::default()
        },
        Default::default(),
        true,
        24 << 20,
    )
    .await;
    for index in 0..36 {
        let id = format!("oversized-{index}");
        mutate_resolved(
            &fixture.db,
            MutationBatch {
                idempotency_key: id.clone(),
                read_set: vec![],
                operations: vec![Mutation::Put {
                    collection: "journal".into(),
                    id,
                    body: replay_body(index),
                    expected: Precondition::Absent,
                }],
            },
        )
        .await;
    }
    let proof = fixture
        .db
        .backup_checkpoint_named(context(), "approved", uuid::Uuid::new_v4())
        .await
        .unwrap();
    let session = proof.backup_id();
    fixture.write("newer").await;
    let disk = fixture.store.scratch_disk();
    let before = disk.snapshot();
    assert!(before.max_bytes < 36 * (768 << 10));
    let resident = first_chunk(&fixture, session).await;
    // Drop the verifier with an outstanding second-pass request. Its
    // reader must release its resources and leave no failed child behind.
    let paused = FaultyObjectRead::new(
        fixture.destination.clone(),
        session,
        resident,
        ObjectReadFault::PauseReplay,
    );
    tokio::select! {
        result = Box::pin(fixture.db.verify_backup_checkpoint(context(), &paused, session)) => {
            panic!("verification finished before the second read: {:?}", result.err());
        }
        _ = paused.paused.notified() => {}
    }
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        fixture.audit.admission().drain_blocking_children(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(paused.reads.load(std::sync::atomic::Ordering::Relaxed), 2);
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert_eq!(disk.snapshot().live_files, before.live_files);
    let fault = FaultyObjectRead::new(
        fixture.destination.clone(),
        session,
        resident,
        ObjectReadFault::CorruptReplay,
    );
    let failure = fixture
        .db
        .verify_backup_checkpoint(context(), &fault, session)
        .await
        .unwrap_err();
    assert_eq!(fault.reads.load(std::sync::atomic::Ordering::Relaxed), 2);
    assert_eq!(
        failure.operation_error().unwrap().code,
        ErrorCode::Corruption
    );
    assert_eq!(disk.snapshot().live_files, before.live_files);
    let verified = fixture
        .db
        .verify_backup_checkpoint_named(context(), "approved", session)
        .await
        .unwrap();
    assert_eq!(verified.checkpoint(), proof.checkpoint());
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert_eq!(disk.snapshot().live_files, before.live_files);
    Box::pin(replay_restore_and_reopen(&fixture, proof.checkpoint())).await;
    assert_eq!(disk.snapshot().charged_bytes, before.charged_bytes);
    assert_eq!(disk.snapshot().live_files, before.live_files);
    fixture.close().await;
}

#[tokio::test]
async fn missing_corrupt_resident_or_cold_dependency_and_history_subset_never_yield_proof() {
    let fixture = Fixture::new().await;
    let receipt = fixture.write("cold").await;
    fixture
        .db
        .archive_history(
            context(),
            ArchiveHistory {
                archive_id: "period".into(),
                collection: "journal".into(),
                cutoff_revision: receipt.revision,
                destination: "approved".into(),
            },
        )
        .await
        .unwrap();
    let archive = fixture
        .db
        .engine()
        .generation()
        .unwrap()
        .state
        .history_archives["period"]
        .clone();
    let proof = fixture
        .db
        .backup_checkpoint(
            context(),
            fixture.destination.as_ref(),
            uuid::Uuid::new_v4(),
        )
        .await
        .unwrap();
    assert_eq!(
        fixture
            .db
            .verify_backup_checkpoint(
                context(),
                fixture.destination.as_ref(),
                uuid::Uuid::parse_str(&archive.manifest_object_id).unwrap()
            )
            .await
            .unwrap_err()
            .operation_error()
            .expect("ordinary backup checkpoint original")
            .code,
        ErrorCode::NotFound
    );
    let resident = first_chunk(&fixture, proof.backup_id()).await;
    for object in [
        resident,
        uuid::Uuid::parse_str(&archive.manifest.chunks[0].object_id).unwrap(),
    ] {
        for (fault, expected) in [
            (ObjectReadFault::Missing, ErrorCode::Unavailable),
            (ObjectReadFault::Corrupt, ErrorCode::Corruption),
        ] {
            let destination = FaultyObjectRead::new(
                fixture.destination.clone(),
                proof.backup_id(),
                object,
                fault,
            );
            assert_eq!(
                fixture
                    .db
                    .verify_backup_checkpoint(context(), &destination, proof.backup_id())
                    .await
                    .unwrap_err()
                    .operation_error()
                    .expect("ordinary backup checkpoint original")
                    .code,
                expected
            );
            destination.assert_read();
        }
    }
    assert_eq!(
        fixture
            .db
            .verify_backup_checkpoint(context(), fixture.destination.as_ref(), proof.backup_id())
            .await
            .unwrap()
            .checkpoint(),
        proof.checkpoint()
    );
    fixture.close().await;
}

struct PausedRead {
    destination: Arc<FilesystemBackupDestination>,
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
}
#[async_trait::async_trait]
impl BackupDestination for PausedRead {
    fn namespace_binding(&self) -> anyhow::Result<kasumi_types::BackupNamespaceBinding> {
        self.destination.namespace_binding()
    }
    async fn session_put(
        &self,
        session: uuid::Uuid,
        slot: kasumi_store::BackupSessionSlot,
        bytes: kasumi_store::BackupUpload,
    ) -> anyhow::Result<()> {
        kasumi_store::BackupDestination::session_put(
            self.destination.as_ref(),
            session,
            slot,
            bytes,
        )
        .await
    }
    async fn session_get(
        &self,
        session: uuid::Uuid,
        slot: kasumi_store::BackupSessionSlot,
        limit: usize,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        if matches!(slot, kasumi_store::BackupSessionSlot::Object(_)) {
            self.entered.notify_one();
            self.release.notified().await;
        }
        kasumi_store::BackupDestination::session_get(
            self.destination.as_ref(),
            session,
            slot,
            limit,
        )
        .await
    }

    async fn put(&self, id: uuid::Uuid, bytes: kasumi_store::BackupUpload) -> anyhow::Result<()> {
        self.destination.put(id, bytes).await
    }
    async fn get(&self, id: uuid::Uuid, limit: usize) -> anyhow::Result<Vec<u8>> {
        self.entered.notify_one();
        self.release.notified().await;
        self.destination.get(id, limit).await
    }
}
#[tokio::test]
async fn verification_requires_current_global_admin_and_rechecks_policy_during_readback() {
    let fixture = Fixture::new().await;
    let proof = fixture
        .db
        .backup_checkpoint(
            context(),
            fixture.destination.as_ref(),
            uuid::Uuid::new_v4(),
        )
        .await
        .unwrap();
    let mut read_only = context();
    read_only.scopes = BTreeSet::from([Action::Read]);
    assert_eq!(
        fixture
            .db
            .verify_backup_checkpoint(read_only, fixture.destination.as_ref(), proof.backup_id())
            .await
            .unwrap_err()
            .operation_error()
            .expect("ordinary backup checkpoint original")
            .code,
        ErrorCode::Forbidden
    );
    let fence = fixture
        .db
        .backup_checkpoint_response_fence(&context(), &proof)
        .unwrap();
    let paused = Arc::new(PausedRead {
        destination: fixture.destination.clone(),
        entered: Default::default(),
        release: Default::default(),
    });
    let task = tokio::spawn({
        let db = fixture.db.clone();
        let paused = paused.clone();
        async move {
            db.verify_backup_checkpoint(context(), paused.as_ref(), proof.backup_id())
                .await
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), paused.entered.notified())
        .await
        .unwrap();
    fixture
        .db
        .administer(
            context(),
            Operation::SetPolicy(Policy {
                grants: vec![Grant {
                    principal: "replacement".into(),
                    collection: None,
                    actions: BTreeSet::from([Action::Admin]),
                }],
                strict_read_audit: true,
            }),
        )
        .await
        .unwrap();
    assert_eq!(fence.check().unwrap_err().code, ErrorCode::Conflict);
    drop(fence);
    paused.release.notify_one();
    assert!(matches!(
        task.await
            .unwrap()
            .unwrap_err()
            .operation_error()
            .expect("ordinary backup verification original")
            .code,
        ErrorCode::Conflict | ErrorCode::Forbidden
    ));
    fixture.close().await;
}

#[tokio::test]
async fn shutdown_cancels_pending_checkpoint_read_and_releases_database_work() {
    let fixture = Fixture::new().await;
    let proof = fixture
        .db
        .backup_checkpoint(
            context(),
            fixture.destination.as_ref(),
            uuid::Uuid::new_v4(),
        )
        .await
        .unwrap();
    let paused = Arc::new(PausedRead {
        destination: fixture.destination.clone(),
        entered: Default::default(),
        release: Default::default(),
    });
    let task = tokio::spawn({
        let db = fixture.db.clone();
        let paused = paused.clone();
        async move {
            db.verify_backup_checkpoint(context(), paused.as_ref(), proof.backup_id())
                .await
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), paused.entered.notified())
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), fixture.db.shutdown())
        .await
        .unwrap()
        .unwrap();
    assert!(task.await.unwrap().is_err());
    fixture.audit.shutdown().await.unwrap();
}

struct SessionFault {
    inner: Arc<FilesystemBackupDestination>,
    fail_objects: bool,
    fail_outcome: bool,
    lose_outcome_ack: bool,
}
#[async_trait::async_trait]
impl BackupDestination for SessionFault {
    fn namespace_binding(&self) -> anyhow::Result<kasumi_types::BackupNamespaceBinding> {
        self.inner.namespace_binding()
    }
    async fn put(&self, id: uuid::Uuid, bytes: kasumi_store::BackupUpload) -> anyhow::Result<()> {
        self.inner.put(id, bytes).await
    }
    async fn get(&self, id: uuid::Uuid, limit: usize) -> anyhow::Result<Vec<u8>> {
        self.inner.get(id, limit).await
    }
    async fn session_get(
        &self,
        session: uuid::Uuid,
        slot: kasumi_store::BackupSessionSlot,
        limit: usize,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        self.inner.session_get(session, slot, limit).await
    }
    async fn session_put(
        &self,
        session: uuid::Uuid,
        slot: kasumi_store::BackupSessionSlot,
        bytes: kasumi_store::BackupUpload,
    ) -> anyhow::Result<()> {
        if (self.fail_objects && matches!(slot, kasumi_store::BackupSessionSlot::Object(_)))
            || (self.fail_outcome && matches!(slot, kasumi_store::BackupSessionSlot::Outcome))
        {
            anyhow::bail!("injected publication failure");
        }
        self.inner.session_put(session, slot, bytes).await?;
        if self.lose_outcome_ack && matches!(slot, kasumi_store::BackupSessionSlot::Outcome) {
            anyhow::bail!("completion committed but acknowledgement lost");
        }
        Ok(())
    }
}

#[tokio::test]
async fn pending_outcome_retry_proves_original_checkpoint_after_a_new_write() {
    let fixture = Fixture::new().await;
    fixture.write("before-publication").await;
    let session = uuid::Uuid::new_v4();
    let fault = SessionFault {
        inner: fixture.destination.clone(),
        fail_objects: false,
        fail_outcome: true,
        lose_outcome_ack: false,
    };
    let failure = fixture
        .db
        .backup_checkpoint(context(), &fault, session)
        .await
        .unwrap_err();
    let error = failure.operation_error().unwrap();
    assert_eq!(error.code, ErrorCode::UnknownOutcome);
    assert!(!error.has_physical_source());
    let pending = fixture
        .db
        .backup_session_status(
            context(),
            BackupSessionRequest {
                destination: "approved".into(),
                session_id: session,
            },
        )
        .await
        .unwrap();
    assert!(pending.outcome.is_none());
    assert_eq!(pending.intent.session_id, session);

    // The current source has advanced. Resolving the original publication
    // must prove its original revision, even after the client lost the reply.
    fixture.write("after-publication").await;
    let proof = fixture
        .db
        .backup_checkpoint(context(), fixture.destination.as_ref(), session)
        .await
        .unwrap();
    assert_eq!(proof.backup_id(), session);
    assert_eq!(
        proof.source_incarnation(),
        pending.intent.source_incarnation
    );
    assert_eq!(proof.revision(), pending.intent.revision);
    let verified = fixture
        .db
        .verify_backup_checkpoint_named(context(), "approved", session)
        .await
        .unwrap();
    assert_eq!(proof.checkpoint(), verified.checkpoint());
    fixture.close().await;
}

#[tokio::test]
async fn durable_session_resolves_lost_ack_and_never_reclaims_completed_graph() {
    let fixture = Fixture::new().await;
    fixture.write("before-backup").await;
    let session = uuid::Uuid::new_v4();
    let fault = SessionFault {
        inner: fixture.destination.clone(),
        fail_objects: false,
        fail_outcome: false,
        lose_outcome_ack: true,
    };
    let proof = fixture
        .db
        .backup_checkpoint(context(), &fault, session)
        .await
        .unwrap();
    fixture.write("after-backup").await;
    let retry = fixture
        .db
        .backup_checkpoint_named(context(), "approved", session)
        .await
        .unwrap();
    assert_eq!(proof.checkpoint(), retry.checkpoint());
    let status = fixture
        .db
        .abort_backup_session(
            context(),
            AbortBackupSession {
                destination: "approved".into(),
                session_id: session,
                reason: "operator reconciliation".into(),
            },
        )
        .await
        .unwrap();
    assert!(
        matches!(status.outcome, Some(BackupSessionOutcome::Complete { checkpoint, .. }) if checkpoint == *proof.checkpoint())
    );
    let error = fixture
        .db
        .cleanup_backup_session(
            context(),
            CleanupBackupSession {
                destination: "approved".into(),
                session_id: session,
                max_objects: 1,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    fixture
        .db
        .verify_backup_checkpoint_named(context(), "approved", session)
        .await
        .unwrap();
    fixture.close().await;
}

#[tokio::test]
async fn aborted_session_cleanup_is_bounded_and_catches_late_uploads() {
    let fixture = Fixture::new().await;
    let session = uuid::Uuid::new_v4();
    let fault = SessionFault {
        inner: fixture.destination.clone(),
        fail_objects: true,
        fail_outcome: false,
        lose_outcome_ack: false,
    };
    let error = fixture
        .db
        .backup_checkpoint(context(), &fault, session)
        .await
        .unwrap_err();
    assert_eq!(
        error
            .operation_error()
            .expect("ordinary backup publication original")
            .code,
        ErrorCode::UnknownOutcome
    );
    let status = fixture
        .db
        .abort_backup_session(
            context(),
            AbortBackupSession {
                destination: "approved".into(),
                session_id: session,
                reason: "failed upload".into(),
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        status.outcome,
        Some(BackupSessionOutcome::Aborted { .. })
    ));
    for _ in 0..3 {
        fixture
            .destination
            .session_put(
                session,
                kasumi_store::BackupSessionSlot::Object(uuid::Uuid::new_v4()),
                kasumi_store::BackupUpload::received(vec![12; 100]),
            )
            .await
            .unwrap();
    }
    let request = CleanupBackupSession {
        destination: "approved".into(),
        session_id: session,
        max_objects: 2,
    };
    let first = fixture
        .db
        .cleanup_backup_session(context(), request.clone())
        .await
        .unwrap();
    assert_eq!(first.deleted_objects, 2);
    assert!(first.more_objects_observed);
    assert_eq!(
        fixture
            .db
            .cleanup_backup_session(context(), request.clone())
            .await
            .unwrap()
            .deleted_objects,
        1
    );
    fixture
        .destination
        .session_put(
            session,
            kasumi_store::BackupSessionSlot::Object(uuid::Uuid::new_v4()),
            kasumi_store::BackupUpload::received(vec![13; 100]),
        )
        .await
        .unwrap();
    assert_eq!(
        fixture
            .db
            .cleanup_backup_session(context(), request.clone())
            .await
            .unwrap()
            .deleted_objects,
        1
    );
    assert_eq!(
        fixture
            .db
            .cleanup_backup_session(context(), request)
            .await
            .unwrap()
            .deleted_objects,
        0
    );
    let status = fixture
        .db
        .backup_session_status(
            context(),
            BackupSessionRequest {
                destination: "approved".into(),
                session_id: session,
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        status.outcome,
        Some(BackupSessionOutcome::Aborted { .. })
    ));
    assert_eq!(
        fixture
            .db
            .backup_checkpoint_named(context(), "approved", session)
            .await
            .unwrap_err()
            .operation_error()
            .expect("ordinary backup checkpoint original")
            .code,
        ErrorCode::Conflict
    );
    fixture.close().await;
}

#[tokio::test]
async fn abort_resolves_published_root_before_considering_cleanup() {
    let fixture = Fixture::new().await;
    let session = uuid::Uuid::new_v4();
    let fault = SessionFault {
        inner: fixture.destination.clone(),
        fail_objects: false,
        fail_outcome: true,
        lose_outcome_ack: false,
    };
    assert_eq!(
        fixture
            .db
            .backup_checkpoint(context(), &fault, session)
            .await
            .unwrap_err()
            .operation_error()
            .expect("ordinary backup checkpoint original")
            .code,
        ErrorCode::UnknownOutcome
    );
    assert_eq!(
        fixture
            .db
            .verify_backup_checkpoint_named(context(), "approved", session)
            .await
            .unwrap_err()
            .operation_error()
            .expect("ordinary backup checkpoint original")
            .code,
        ErrorCode::UnknownOutcome
    );
    let status = fixture
        .db
        .abort_backup_session(
            context(),
            AbortBackupSession {
                destination: "approved".into(),
                session_id: session,
                reason: "resolve interrupted completion".into(),
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        status.outcome,
        Some(BackupSessionOutcome::Complete { .. })
    ));
    fixture
        .db
        .verify_backup_checkpoint_named(context(), "approved", session)
        .await
        .unwrap();
    fixture.close().await;
}

#[tokio::test]
async fn local_restore_binds_exact_source_purpose_even_without_cold_archives() {
    let fixture = Fixture::new().await;
    let proof = fixture
        .db
        .backup_checkpoint_named(context(), "approved", uuid::Uuid::new_v4())
        .await
        .unwrap();
    let node = fixture
        .physical
        .storage
        .create_new(
            fixture.directory.path().join("restore.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )
        .unwrap();
    let target = TenantStore::initialize_catalog_fixture(
        node.clone(),
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0xD8; 32])),
    )
    .await
    .unwrap();
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        target,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await
    .unwrap();
    let source = kasumi_engine::RestoreSource {
        destination_alias: "approved".into(),
        destination: fixture.destination.clone(),
        keys: Arc::new(LocalKeyProvider::new([0xD8; 32])),
        timeout_ms: 60_000,
    };
    let request =
        common::local_restore_request(context(), proof.checkpoint(), uuid::Uuid::new_v4());
    let mut wrong =
        common::local_restore_request(context(), proof.checkpoint(), request.target_incarnation);
    wrong.source_purpose = kasumi_store::StoragePurpose::Standalone {
        installation_id: uuid::Uuid::new_v4(),
        tenant: "checkpoint".into(),
        incarnation: uuid::Uuid::parse_str(proof.source_incarnation()).unwrap(),
    };
    let error = kasumi_engine::restore_local(
        &source,
        domains.clone(),
        wrong,
        fixture.audit.admission().clone(),
        fixture.audit.clone(),
    )
    .await
    .err()
    .unwrap();
    assert!(format!("{error:#}").contains("local backup source purpose differs"));
    let restored = kasumi_engine::restore_local(
        &source,
        domains,
        request,
        fixture.audit.admission().clone(),
        fixture.audit.clone(),
    )
    .await
    .unwrap();
    restored.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    fixture.close().await;
}

/// Restore phase boundaries emitted on the test's own thread, each with the
/// payload the node ledger charged at that instant.
#[derive(Clone)]
struct PhasePayloads {
    admission: Arc<kasumi_engine::admission::NodeAdmission>,
    observed: Arc<std::sync::Mutex<Vec<(String, String, u64)>>>,
    early_escrow: Arc<std::sync::atomic::AtomicU64>,
}
impl PhasePayloads {
    fn at(&self, phase: &str, event: &str) -> u64 {
        self.observed
            .lock()
            .unwrap()
            .iter()
            .find(|(name, kind, _)| name == phase && kind == event)
            .unwrap_or_else(|| panic!("{phase} {event} was not observed"))
            .2
    }
}
impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for PhasePayloads {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        #[derive(Default)]
        struct Fields {
            phase: String,
            event: String,
        }
        impl tracing::field::Visit for Fields {
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                match field.name() {
                    "phase" => self.phase = value.into(),
                    "event" => self.event = value.into(),
                    _ => {}
                }
            }
            fn record_debug(&mut self, _: &tracing::field::Field, _: &dyn std::fmt::Debug) {}
        }
        let mut fields = Fields::default();
        event.record(&mut fields);
        if fields.phase == "restore.load_authorized" && fields.event == "restore_phase_started" {
            self.early_escrow.store(
                self.admission
                    .snapshot()
                    .resident_reserved_bytes_by_origin
                    .audit_maintenance,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        let payload = reserved_payload_bytes(&self.admission);
        self.observed
            .lock()
            .unwrap()
            .push((fields.phase, fields.event, payload));
    }
}

#[tokio::test]
async fn local_restore_releases_materialization_workspace_before_its_mandatory_audit() {
    use tracing_subscriber::layer::SubscriberExt;
    let fixture = Fixture::new().await;
    fixture.write("retained").await;
    let checkpoint = fixture
        .db
        .backup_checkpoint_named(context(), "approved", uuid::Uuid::new_v4())
        .await
        .unwrap()
        .checkpoint()
        .clone();
    let node = fixture
        .physical
        .storage
        .create_new(
            fixture.directory.path().join("restore-audit.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )
        .unwrap();
    let target = TenantStore::initialize_catalog_fixture(
        node.clone(),
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0xD8; 32])),
    )
    .await
    .unwrap();
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        target,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await
    .unwrap();
    let source = kasumi_engine::RestoreSource {
        destination_alias: "approved".into(),
        destination: fixture.destination.clone(),
        keys: Arc::new(LocalKeyProvider::new([0xD8; 32])),
        timeout_ms: 60_000,
    };
    let phases = PhasePayloads {
        early_escrow: Default::default(),
        admission: fixture.audit.admission().clone(),
        observed: Default::default(),
    };
    let dispatch = tracing::Dispatch::new(
        tracing_subscriber::registry()
            .with(tracing_subscriber::filter::filter_fn(|metadata| {
                metadata.target() == "kasumi_engine::restore_phase"
            }))
            .with(phases.clone()),
    );
    let restored = {
        // This current-thread runtime polls the restore on this thread.
        let _phases = tracing::dispatcher::set_default(&dispatch);
        kasumi_engine::restore_local(
            &source,
            domains,
            common::local_restore_request(context(), &checkpoint, uuid::Uuid::new_v4()),
            fixture.audit.admission().clone(),
            fixture.audit.clone(),
        )
        .await
        .unwrap()
    };
    // The mandatory audit admits a proposal workspace and a source grant that
    // must leave the cache-work reserve and installed protection free. The
    // started database owns the restored engine, so the materialization
    // workspace, with its fixed 64 MiB floor, is released between these two
    // adjacent phase events; background work moves the ledger far less.
    assert_eq!(
        phases
            .early_escrow
            .load(std::sync::atomic::Ordering::Relaxed),
        2 * AuditRetentionBudget::MAINTENANCE_BYTES,
        "target audit escrow must be charged before reading the graph",
    );
    let started = phases.at("restore.start_prepared", "restore_phase_ended");
    let audited = phases.at("restore.maintenance_audit", "restore_phase_started");
    assert!(
        started.saturating_sub(audited) >= 32 << 20,
        "materialization workspace still charged for the audit: {started} -> {audited}"
    );
    restored.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
    fixture.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn archived_audit_backup_is_self_contained_and_source_unavailable_restore_preserves_exact_chain()
 {
    let fixture = Fixture::with_limits(Limits {
        audit_retention: AuditRetentionBudget {
            hot_bytes: 128 << 10,
            archive_bytes: 8 << 20,
        },
        ..Limits::default()
    })
    .await;
    for round in 0..2 {
        while {
            let generation = fixture.db.engine().generation().unwrap();
            generation.state.audit_retention.hot_bytes
                < generation.state.limits.audit_retention.starts_at()
        } {
            let revision = fixture.db.engine().generation().unwrap().state.revision;
            let command = Command {
                context: context(),
                timestamp_ms: 1_000,
                operation: Operation::Audit(AuditEvent {
                    event_id: format!("{round}/{revision}/{}", "x".repeat(2_000)),
                    principal: "owner".into(),
                    action: "read".into(),
                    request_id: context().request_id,
                    timestamp_ms: 1_000,
                    data_revision: Some(revision),
                    outcome: "authorized_release".into(),
                    collection: None,
                }),
            };
            let result = fixture
                .db
                .raft_group()
                .write(kasumi_raft::ApplicationProposal::generated(
                    serde_json::to_vec(&command).unwrap(),
                ))
                .await
                .unwrap();
            serde_json::from_slice::<Result<WriteReceipt>>(&result)
                .unwrap()
                .unwrap();
        }
        let engine = fixture.db.engine().clone();
        let command = tokio::task::spawn_blocking(move || engine.prepare_audit_prune())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let result = fixture
            .db
            .raft_group()
            .write(kasumi_raft::ApplicationProposal::stored(command))
            .await
            .unwrap();
        serde_json::from_slice::<Result<()>>(&result)
            .unwrap()
            .unwrap();
    }
    let retained = fixture
        .db
        .engine()
        .generation()
        .unwrap()
        .state
        .audit_retention
        .clone();
    assert_eq!(retained.archive_segments, 2);
    let proof = fixture
        .db
        .backup_checkpoint_named(context(), "approved", uuid::Uuid::new_v4())
        .await
        .unwrap();
    let head = retained.archive_head.as_ref().unwrap();
    let objects =
        kasumi_store::BackupSessionObjects::new(fixture.destination.as_ref(), proof.backup_id())
            .unwrap();
    let ciphertext = objects
        .get(head.object.object_id, MAX_AUDIT_SEGMENT_BYTES)
        .await
        .unwrap();
    assert_eq!(
        hex::encode(Sha256::digest(&ciphertext)),
        head.object.ciphertext_sha256
    );
    let missing = Arc::new(FaultyObjectRead::new(
        fixture.destination.clone(),
        proof.backup_id(),
        head.object.object_id,
        ObjectReadFault::Missing,
    ));
    assert!(
        fixture
            .db
            .verify_backup_checkpoint(context(), missing.as_ref(), proof.backup_id())
            .await
            .is_err()
    );
    missing.assert_read();
    // Restore must neither consult a live source quorum nor its local cache.
    fixture.close().await;
    let target_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let target_physical = common::PhysicalFixture::new(
        &target_directory.path().join("target.kv"),
        Default::default(),
    );
    let node = target_physical
        .storage
        .create_new(
            target_directory.path().join("target.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )
        .unwrap();
    let target_audit =
        common::security_audit(node.clone(), target_physical.storage.admission.clone()).await;
    let target = TenantStore::initialize_catalog_fixture(
        node.clone(),
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0xD8; 32])),
    )
    .await
    .unwrap();
    // Assemble the target domains without any tenant audit placement; the
    // placement is installed explicitly only after a rejected restore below.
    let custody = TenantStore::initialize_catalog_fixture(
        node.clone(),
        kasumi_store::CustodyStore::catalog_name("checkpoint"),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await
    .unwrap();
    let domains = kasumi_store::test_utils::with_domains(target.clone(), custody).unwrap();
    let source = kasumi_engine::RestoreSource {
        destination_alias: "approved".into(),
        destination: missing.clone(),
        keys: Arc::new(LocalKeyProvider::new([0xD8; 32])),
        timeout_ms: 60_000,
    };
    let target_incarnation = uuid::Uuid::new_v4();
    assert!(
        kasumi_engine::restore_local(
            &source,
            domains.clone(),
            common::local_restore_request(context(), proof.checkpoint(), target_incarnation),
            target_audit.admission().clone(),
            target_audit.clone()
        )
        .await
        .is_err()
    );
    missing.assert_read();
    assert!(target.scan("engine.bootstrap").unwrap().is_empty());
    let corrupt = Arc::new(FaultyObjectRead::new(
        fixture.destination.clone(),
        proof.backup_id(),
        head.object.object_id,
        ObjectReadFault::Corrupt,
    ));
    let source = kasumi_engine::RestoreSource {
        destination: corrupt.clone(),
        ..source
    };
    assert!(
        kasumi_engine::restore_local(
            &source,
            domains.clone(),
            common::local_restore_request(context(), proof.checkpoint(), target_incarnation),
            target_audit.admission().clone(),
            target_audit.clone(),
        )
        .await
        .is_err()
    );
    corrupt.assert_read();
    assert!(target.scan("engine.bootstrap").unwrap().is_empty());
    // A later healthy response resolves the remote fault without replacing an
    // enrolled inode or changing the authenticated completed backup graph.
    let source = kasumi_engine::RestoreSource {
        destination: fixture.destination.clone(),
        ..source
    };
    // Source verification alone is insufficient: an independently installed
    // target provider must also retain every original historical archive key.
    let wrong_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let wrong_physical =
        common::PhysicalFixture::new(&wrong_directory.path().join("wrong.kv"), Default::default());
    let wrong_node = wrong_physical
        .storage
        .create_new(
            wrong_directory.path().join("wrong.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )
        .unwrap();
    let wrong_audit =
        common::security_audit(wrong_node.clone(), wrong_physical.storage.admission.clone()).await;
    let wrong_store = TenantStore::initialize_catalog_fixture(
        wrong_node.clone(),
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0x47; 32])),
    )
    .await
    .unwrap();
    let wrong_domains = kasumi_store::test_utils::initialize_custody_fixture(
        wrong_store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await
    .unwrap();
    assert!(
        kasumi_engine::restore_local(
            &source,
            wrong_domains,
            common::local_restore_request(context(), proof.checkpoint(), uuid::Uuid::new_v4()),
            wrong_audit.admission().clone(),
            wrong_audit.clone(),
        )
        .await
        .is_err()
    );
    assert!(wrong_store.scan("engine.bootstrap").unwrap().is_empty());
    wrong_store.shutdown().await.unwrap();
    wrong_audit.shutdown().await.unwrap();
    wrong_node.shutdown().await.unwrap();
    // A healthy source still cannot restore archived audit dependencies into
    // a target whose placement was never installed: nothing is published and
    // no default placement is selected.
    let unplaced = kasumi_engine::restore_local(
        &source,
        domains.clone(),
        common::local_restore_request(context(), proof.checkpoint(), target_incarnation),
        target_audit.admission().clone(),
        target_audit.clone(),
    )
    .await
    .err()
    .unwrap();
    assert!(
        unplaced
            .operation_error()
            .is_some_and(|error| error.code == ErrorCode::Unavailable)
            || unplaced.source_error().is_some_and(|source| {
                source.chain().any(|cause| {
                    cause
                        .downcast_ref::<Error>()
                        .is_some_and(|error| error.code == ErrorCode::Unavailable)
                })
            }),
        "{unplaced:#}"
    );
    assert!(target.scan("engine.bootstrap").unwrap().is_empty());
    assert!(target.scan("engine.audit.placement").unwrap().is_empty());
    assert!(
        !target_directory
            .path()
            .join("tenant-audit-archives")
            .exists()
    );
    target.install_fixture_tenant_audit_archive().unwrap();
    let restored = kasumi_engine::restore_local(
        &source,
        domains,
        common::local_restore_request(context(), proof.checkpoint(), target_incarnation),
        target_audit.admission().clone(),
        target_audit.clone(),
    )
    .await
    .unwrap();
    let after = restored
        .engine()
        .generation()
        .unwrap()
        .state
        .audit_retention
        .clone();
    assert_eq!(after.archive_head, retained.archive_head);
    assert_eq!(after.archive_segments, retained.archive_segments);
    assert_eq!(
        target
            .tenant_audit_archive()
            .unwrap()
            .cache()
            .read_blocking(&head.object)
            .unwrap(),
        ciphertext
    );
    let copied = restored
        .backup_checkpoint_named(context(), "approved", uuid::Uuid::new_v4())
        .await
        .unwrap();
    restored
        .verify_backup_checkpoint_named(context(), "approved", copied.backup_id())
        .await
        .unwrap();
    restored.shutdown().await.unwrap();
    target_audit.shutdown().await.unwrap();
    drop(restored);
    drop(target);
    drop(target_audit);
    node.shutdown().await.unwrap();
    drop(node);
    assert_eq!(target_physical.storage.persistent.snapshot().open_files, 0);
    target_physical.storage.persistent.pause().unwrap();
    let cache_path = target_directory
        .path()
        .join("tenant-audit-archives")
        .join(format!("{}.audit", head.object.object_id));
    std::fs::remove_file(&cache_path).unwrap();
    target_physical
        .storage
        .persistent
        .reconcile(&kasumi_store::CensusCancellation::default())
        .unwrap();
    let node = target_physical
        .storage
        .open_existing(
            target_directory.path().join("target.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
        )
        .unwrap();
    let reopened_audit =
        common::existing_security_audit(node.clone(), target_physical.storage.admission.clone())
            .await;
    let reopened_store = TenantStore::open_existing_fixture(
        node.clone(),
        "checkpoint".into(),
        Arc::new(LocalKeyProvider::new([0xD8; 32])),
    )
    .await
    .unwrap();
    let reopened_domains = kasumi_store::test_utils::open_existing_custody_fixture(
        reopened_store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await
    .unwrap();
    // The custody fixture reinstalled the placement on its reopened domain;
    // this separately opened store instance installs its own explicitly.
    reopened_store
        .install_fixture_tenant_audit_archive()
        .unwrap();
    assert!(
        kasumi_engine::open_local(
            reopened_domains.clone(),
            policy(),
            Limits::default(),
            reopened_audit.clone()
        )
        .await
        .is_err(),
        "missing original bootstrap dependency must prevent serving after restart"
    );
    reopened_store
        .tenant_audit_archive()
        .unwrap()
        .cache()
        .publish_blocking(
            &reopened_store
                .copy_audit_segment(head.clone(), &ciphertext)
                .unwrap(),
        )
        .unwrap();
    let reopened = kasumi_engine::open_local(
        reopened_domains,
        policy(),
        Limits::default(),
        reopened_audit.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        reopened
            .engine()
            .generation()
            .unwrap()
            .state
            .audit_retention
            .archive_head,
        retained.archive_head
    );
    let portable = reopened
        .engine()
        .snapshot(target_physical.storage.admission.clone(), 60_000)
        .await
        .unwrap();
    let prepared = reopened
        .engine()
        .prepare_snapshot_restore(portable, target_physical.storage.admission.clone(), 60_000)
        .await
        .unwrap();
    assert_eq!(prepared.incarnation(), target_incarnation.to_string());
    reopened.shutdown().await.unwrap();
    reopened_audit.shutdown().await.unwrap();
    node.shutdown().await.unwrap();
}
