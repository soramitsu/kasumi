use super::*;
use crate::test_utils::FixtureResult;
use kasumi_store::{
    NodeStore,
    test_utils::{FaultBackend, LocalKeyProvider, ManualClock},
};

#[path = "apply_publication_tests.rs"]
mod apply_publication_tests;
#[path = "background_commit_tests.rs"]
mod background_commit_tests;
#[path = "durable_reopen_tests.rs"]
mod durable_reopen_tests;
#[path = "group_ownership_tests.rs"]
mod group_ownership_tests;
#[path = "joint_publication_tests.rs"]
mod joint_publication_tests;
#[path = "receive_tests.rs"]
mod receive_tests;
#[path = "streaming_tests.rs"]
mod streaming_tests;
#[path = "worker_failure_tests.rs"]
mod worker_failure_tests;

#[test]
fn prefixed_journal_encoding_preserves_postcard_sequences_at_length_boundaries() -> Result<()> {
    for len in [0, 1, 127, 128, 16_383, 16_384, 65_536] {
        let data: Vec<_> = (0..len).map(|n| n as u8).collect();
        for command in [
            crate::RaftCommand::application(data.clone()),
            crate::RaftCommand::Custody(data.clone()),
            crate::RaftCommand::Retirement {
                application: data.clone(),
                seed: vec![0, 255],
            },
        ] {
            let entry = Entry::<TypeConfig> {
                log_id: LogId::new(openraft::CommittedLeaderId::new(u64::MAX, 7), u64::MAX),
                payload: EntryPayload::Normal(command),
                initialization: None,
            };
            let mut previous = LOG_FORMAT.to_vec();
            previous.extend(postcard::to_allocvec(&entry)?);
            let encoded = encode_entry(&entry)?;
            assert_eq!(encoded, previous);
            assert_eq!(decode_entry(&encoded)?, entry);
        }
        // Compare the bulk writer directly with the old u8 sequence writer.
        let payload = crate::ApplicationPayload::ingress(data.clone());
        assert_eq!(
            postcard::to_allocvec(&payload)?,
            postcard::to_allocvec(&data)?
        );
    }
    Ok(())
}

struct PreparedFixtureRestore<'a> {
    retirement: Option<crate::RetiredSnapshotState>,
    commit: Box<dyn FnOnce() -> Result<()> + 'a>,
}
impl crate::PreparedStateMachineRestore for PreparedFixtureRestore<'_> {
    fn retirement(&self) -> Option<crate::RetiredSnapshotState> {
        self.retirement.clone()
    }
    fn application_writes(&self) -> &[kasumi_store::WriteOp] {
        &[]
    }
    fn publish(self: Box<Self>) -> Result<()> {
        (self.commit)()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn cancelled_log_future_retains_drain_lease_until_blocking_persistence_finishes()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    use crate::lifetime::StorageDrain;
    use std::{
        future::{Future, poll_fn},
        task::Poll,
        time::Duration,
    };

    let directory = kasumi_store::test_utils::private_tempdir()?;
    let path = directory.path().join("cancelled-persistence.kv");
    let node = NodeStore::create_new_fixture(
        &path,
        kasumi_store::test_utils::NODE_STORE_ID,
        fixture_scratch.memory().clone(),
        fixture_scratch.clone(),
    )?;
    let store = TenantStore::initialize_catalog_fixture_with_clock(
        node.clone(),
        "cancelled-persistence".into(),
        Arc::new(LocalKeyProvider::new([19; 32])),
        Arc::new(ManualClock::new()),
    )
    .await?;
    let (drain, lease) = StorageDrain::new();
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    domains.write_batch(
        &[],
        &crate::initial_storage_identity(1, "cancelled-persistence")?,
    )?;
    let log = LogStore::open_tracked(domains, 1, lease).await?;
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let operation = tokio::spawn(async move {
        log.mutate(move |store| {
            let _ = entered.send(());
            wait.recv_timeout(Duration::from_secs(10))?;
            store.write_batch(&[put("test", b"committed", b"whole-write".to_vec())])
        })
        .await
    });
    tokio::time::timeout(Duration::from_secs(10), ready).await??;
    operation.abort();
    assert!(operation.await.unwrap_err().is_cancelled());
    let mut drained = Box::pin(drain.wait());
    assert!(poll_fn(|cx| Poll::Ready(drained.as_mut().poll(cx).is_pending())).await);
    release.send(())?;
    tokio::time::timeout(Duration::from_secs(10), drained).await?;
    let domains = kasumi_store::test_utils::open_existing_custody_fixture(
        store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    assert_eq!(
        domains
            .custody()
            .store()
            .get("test", b"committed")?
            .unwrap(),
        b"whole-write"
    );
    domains.shutdown().await?;
    drop(domains);
    drop(store);
    // An abandoned response does not detach persistence from its drain lease:
    // the node shuts down whole and its file reopens.
    node.shutdown().await?;
    drop(node);
    let reopened = NodeStore::open_existing_fixture(
        &path,
        kasumi_store::test_utils::NODE_STORE_ID,
        fixture_scratch.memory().clone(),
        fixture_scratch.clone(),
    )?;
    drop(reopened);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "The fixture retains original storage failure ownership."
)]
async fn local_snapshot_reports_fatal_phase_without_logging_clean_capacity_refusal()
-> FixtureResult<()> {
    const CHILD: &str = "KASUMI_FIXTURE_LOCAL_SNAPSHOT_FAILURE";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "storage::tests::local_snapshot_reports_fatal_phase_without_logging_clean_capacity_refusal", "--nocapture"])
            .env(CHILD, "1")
            .output()?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        let events = stderr
            .lines()
            .filter(|line| line.starts_with("Kasumi local storage failure:"))
            .collect::<Vec<_>>();
        assert_eq!(events.len(), 1, "{stderr}");
        assert!(events[0].contains("stage=snapshot_encode_generation"));
        assert!(events[0].contains("io: Some(InvalidData)"));
        assert!(!stderr.contains("private fixture payload"));
        return Ok(());
    }
    let directory = kasumi_store::test_utils::private_tempdir()?;
    let memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch = kasumi_store::ScratchDisk::fixture(directory.path(), memory);
    let stores = kasumi_store::test_utils::initialize_custody_fixture(
        new_fault_store(FaultBackend::new(), scratch).await?,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let mut machine = StateMachine::open(
        stores,
        Arc::new(BytesBackend::default()),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    for kind in [
        std::io::ErrorKind::StorageFull,
        std::io::ErrorKind::InvalidData,
    ] {
        let mut builder = machine.get_snapshot_builder().await;
        let captured = Arc::get_mut(builder.captured.as_mut().unwrap()).unwrap();
        captured.backend = crate::CapturedSnapshot::new(None, move |_| {
            Err(std::io::Error::new(kind, "private fixture payload").into())
        });
        let result = crate::local::LocalSnapshotBuilder::build_local(
            &mut builder,
            &Arc::new(AtomicBool::new(false)),
        )
        .await;
        match kind {
            std::io::ErrorKind::StorageFull => {
                assert!(matches!(result, Ok(crate::local::LocalSnapshot::Deferred)));
                assert!(!machine.failed());
            }
            _ => {
                assert!(matches!(result, Err(openraft::StorageError::IO { .. })));
                assert!(machine.failed());
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct BytesBackend(Mutex<Vec<u8>>);

impl StateMachineBackend for BytesBackend {
    fn close_application(&self) {
        self.0.lock().unwrap().clear();
    }
    fn apply_with_publisher(
        &self,
        _: &crate::AppliedEntryContext,
        input: crate::AppliedInput<'_>,
        publisher: &mut dyn crate::ApplyPublisher,
    ) -> std::result::Result<(), kasumi_store::ScratchOperationFailure> {
        let crate::AppliedInput::Command(bytes) = input else {
            publisher
                .commit(crate::AppliedResponse::application(Vec::new()), &[])
                .map_err(anyhow::Error::from)?;
            return Ok(());
        };
        let mut selected = self.0.lock().unwrap();
        let prepared = bytes.to_vec();
        publisher
            .commit(crate::AppliedResponse::application(bytes.to_vec()), &[])
            .map_err(anyhow::Error::from)?;
        *selected = prepared;
        Ok(())
    }
    fn capture_snapshot(
        &self,
    ) -> std::result::Result<crate::CapturedSnapshot, kasumi_store::ScratchOperationFailure> {
        let data = self.0.lock().unwrap().clone();
        Ok(crate::CapturedSnapshot::new(None, move |writer| {
            writer.write_all(&data)?;
            Ok(())
        }))
    }
    fn validate_snapshot(
        &self,
        bytes: &mut dyn std::io::Read,
    ) -> std::result::Result<
        Option<crate::RetiredSnapshotState>,
        kasumi_store::ScratchOperationFailure,
    > {
        let mut captured = Vec::new();
        bytes.read_to_end(&mut captured)?;
        ensure!(captured != b"invalid", "invalid application snapshot");
        Ok(None)
    }
    fn prepare_restore<'a>(
        &'a self,
        _context: &crate::SnapshotRestoreContext,
        bytes: &mut dyn std::io::Read,
    ) -> std::result::Result<
        Box<dyn crate::PreparedStateMachineRestore + 'a>,
        kasumi_store::ScratchOperationFailure,
    > {
        let mut captured = Vec::new();
        bytes.read_to_end(&mut captured)?;
        self.validate_snapshot(&mut captured.as_slice())?;
        Ok(Box::new(PreparedFixtureRestore {
            retirement: None,
            commit: Box::new(move || {
                *self.0.lock().unwrap() = captured;
                Ok(())
            }),
        }))
    }
}

async fn new_fault_store(
    disk: FaultBackend,
    fixture_scratch: Arc<kasumi_store::ScratchDisk>,
) -> Result<Arc<TenantStore>> {
    TenantStore::initialize_catalog_fixture_with_clock(
        NodeStore::create_with_backend(
            disk,
            kasumi_store::test_utils::storage_admission(),
            fixture_scratch.clone(),
        )
        .expect("explicit synthetic snapshot fixture must open its admitted native node"),
        "snapshot-test".into(),
        Arc::new(LocalKeyProvider::new([7; 32])),
        Arc::new(ManualClock::new()),
    )
    .await
}

async fn existing_fault_store(
    disk: FaultBackend,
    fixture_scratch: Arc<kasumi_store::ScratchDisk>,
) -> Result<Arc<TenantStore>> {
    TenantStore::open_existing_fixture_with_clock(
        NodeStore::open_with_backend(
            disk,
            kasumi_store::test_utils::storage_admission(),
            fixture_scratch.clone(),
        )
        .expect("explicit synthetic snapshot fixture must open its admitted native node"),
        "snapshot-test".into(),
        Arc::new(LocalKeyProvider::new([7; 32])),
        Arc::new(ManualClock::new()),
    )
    .await
}

// Applying an entry plans control point reads through the installed physical
// owner. The same FaultBackend bytes and fault counter still carry every write.
async fn new_fault_store_on_disk(
    disk: FaultBackend,
    fixture_scratch: Arc<kasumi_store::ScratchDisk>,
    persistent: Arc<kasumi_store::NodeDisk>,
) -> Result<Arc<TenantStore>> {
    TenantStore::initialize_catalog_fixture_with_clock(
        NodeStore::create_fixture_backend_on_disk(
            disk,
            kasumi_store::test_utils::storage_admission(),
            persistent,
            fixture_scratch,
        )
        .expect("explicit snapshot fixture must open its backend under installed admission"),
        "snapshot-test".into(),
        Arc::new(LocalKeyProvider::new([7; 32])),
        Arc::new(ManualClock::new()),
    )
    .await
}

async fn existing_fault_store_on_disk(
    disk: FaultBackend,
    fixture_scratch: Arc<kasumi_store::ScratchDisk>,
    persistent: Arc<kasumi_store::NodeDisk>,
) -> Result<Arc<TenantStore>> {
    TenantStore::open_existing_fixture_with_clock(
        NodeStore::open_fixture_backend_on_disk(
            disk,
            kasumi_store::test_utils::storage_admission(),
            persistent,
            fixture_scratch,
        )
        .expect("explicit snapshot fixture must open its backend under installed admission"),
        "snapshot-test".into(),
        Arc::new(LocalKeyProvider::new([7; 32])),
        Arc::new(ManualClock::new()),
    )
    .await
}

#[tokio::test(flavor = "current_thread")]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn applied_metadata_does_not_block_runtime_while_snapshot_capture_holds_state_lock()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    struct PausedSnapshot {
        entered: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        release: Mutex<std::sync::mpsc::Receiver<()>>,
    }
    impl StateMachineBackend for PausedSnapshot {
        fn close_application(&self) {
            // This fixture retains no application state.
        }
        fn apply_with_publisher(
            &self,
            _: &crate::AppliedEntryContext,
            input: crate::AppliedInput<'_>,
            publisher: &mut dyn crate::ApplyPublisher,
        ) -> std::result::Result<(), kasumi_store::ScratchOperationFailure> {
            let crate::AppliedInput::Command(bytes) = input else {
                publisher
                    .commit(crate::AppliedResponse::application(Vec::new()), &[])
                    .map_err(anyhow::Error::from)?;
                return Ok(());
            };
            publisher
                .commit(crate::AppliedResponse::application(bytes.to_vec()), &[])
                .map_err(anyhow::Error::from)?;
            Ok(())
        }
        fn capture_snapshot(
            &self,
        ) -> std::result::Result<crate::CapturedSnapshot, kasumi_store::ScratchOperationFailure>
        {
            self.entered
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(())
                .unwrap();
            // Bound a regression's stall instead of hanging the test runtime.
            let _ = self
                .release
                .lock()
                .unwrap()
                .recv_timeout(std::time::Duration::from_secs(1));
            Ok(crate::CapturedSnapshot::new(None, |writer| {
                writer.write_all(b"consistent-snapshot")?;
                Ok(())
            }))
        }
        fn validate_snapshot(
            &self,
            _: &mut dyn std::io::Read,
        ) -> std::result::Result<
            Option<crate::RetiredSnapshotState>,
            kasumi_store::ScratchOperationFailure,
        > {
            Ok(None)
        }
        fn prepare_restore<'a>(
            &'a self,
            _context: &crate::SnapshotRestoreContext,
            _: &mut dyn std::io::Read,
        ) -> std::result::Result<
            Box<dyn crate::PreparedStateMachineRestore + 'a>,
            kasumi_store::ScratchOperationFailure,
        > {
            Ok(Box::new(PreparedFixtureRestore {
                retirement: None,
                commit: Box::new(|| Ok(())),
            }))
        }
    }
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let mut machine = StateMachine::open(
        kasumi_store::test_utils::initialize_custody_fixture(
            new_fault_store(FaultBackend::new(), fixture_scratch.clone()).await?,
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?,
        Arc::new(PausedSnapshot {
            entered: Mutex::new(Some(entered)),
            release: Mutex::new(wait),
        }),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    let mut capturing = machine.clone();
    let capture = tokio::spawn(async move { capturing.get_snapshot_builder().await });
    ready.await?;
    let start = tokio::time::Instant::now();
    let (metadata, elapsed) = tokio::join!(machine.applied_state(), async {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let elapsed = start.elapsed();
        let _ = release.send(());
        elapsed
    });
    assert!(
        elapsed < std::time::Duration::from_millis(250),
        "metadata lookup blocked the runtime for {elapsed:?}"
    );
    assert_eq!(metadata?.0, None);
    let mut builder = capture.await?;
    let snapshot = builder.build_snapshot().await?;
    let envelope = {
        let image = snapshot.snapshot.into_image()?;
        SnapshotEnvelope::decode(image.disk(), &mut image.reader(), 64 << 20)?
    };
    assert_eq!(envelope.backend.read_bounded(1024)?, b"consistent-snapshot");
    assert_eq!(envelope.meta.last_log_id, None);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn current_snapshot_reads_wait_for_an_in_progress_build() -> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let mut machine = StateMachine::open(
        kasumi_store::test_utils::initialize_custody_fixture(
            new_fault_store(FaultBackend::new(), fixture_scratch.clone()).await?,
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?,
        Arc::new(BytesBackend::default()),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    let installed = envelope(b"installed".to_vec(), fixture_scratch.clone());
    machine
        .install_snapshot(
            &installed.meta,
            Box::new(SnapshotBuffer::from_bytes(
                &fixture_scratch.clone(),
                installed.encode(64 << 20)?.read_bounded(64 << 20)?,
                1024,
                &crate::SnapshotBufferOwner::fixture(),
            )?),
        )
        .await?;
    // A build holds the gate while it publishes a new manifest and deletes
    // its predecessor's chunks; a concurrent read must not observe that.
    let build = machine.snapshot_gate.clone().lock_owned().await;
    let mut reading = machine.clone();
    let read = tokio::spawn(async move {
        reading
            .get_current_snapshot()
            .await
            .map(|snapshot| snapshot.map(|snapshot| snapshot.meta))
    });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(!read.is_finished(), "snapshot read raced the build");
    drop(build);
    assert_eq!(read.await??, Some(installed.meta));
    Ok(())
}

fn envelope(bytes: Vec<u8>, fixture_scratch: Arc<kasumi_store::ScratchDisk>) -> SnapshotEnvelope {
    SnapshotEnvelope {
        version: 2,
        kind: SnapshotKind::Application,
        meta: SnapshotMeta {
            last_log_id: Some(LogId::new(openraft::CommittedLeaderId::new(1, 1), 3)),
            last_membership: StoredMembership::default(),
            snapshot_id: uuid::Uuid::new_v4().to_string(),
        },
        backend: kasumi_store::SnapshotImage::from_bytes(&fixture_scratch.clone(), &bytes).unwrap(),
        retirement: None,
        first_membership: None,
        initialization_association: None,
    }
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn invalid_backend_snapshot_never_replaces_durable_recoverable_state() -> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let disk = FaultBackend::new();
    let store = new_fault_store(disk.clone(), fixture_scratch.clone()).await?;
    let mut machine = StateMachine::open(
        kasumi_store::test_utils::initialize_custody_fixture(
            store.clone(),
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?,
        Arc::new(BytesBackend::default()),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    let valid = envelope(b"valid".to_vec(), fixture_scratch.clone());
    machine
        .install_snapshot(
            &valid.meta,
            Box::new(SnapshotBuffer::from_bytes(
                &fixture_scratch.clone(),
                valid.encode(64 << 20)?.read_bounded(64 << 20)?,
                1024,
                &crate::SnapshotBufferOwner::fixture(),
            )?),
        )
        .await?;
    let invalid = envelope(b"invalid".to_vec(), fixture_scratch.clone());
    assert!(
        machine
            .install_snapshot(
                &invalid.meta,
                Box::new(SnapshotBuffer::from_bytes(
                    &fixture_scratch.clone(),
                    invalid.encode(64 << 20)?.read_bounded(64 << 20)?,
                    1024,
                    &crate::SnapshotBufferOwner::fixture()
                )?)
            )
            .await
            .is_err()
    );
    assert_eq!(
        load_snapshot(&store, 1024)?
            .unwrap()
            .backend
            .read_bounded(1024)?,
        b"valid"
    );
    let restored = Arc::new(BytesBackend::default());
    StateMachine::open(
        kasumi_store::test_utils::open_existing_custody_fixture(
            existing_fault_store(disk.crash(), fixture_scratch.clone()).await?,
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?,
        restored.clone(),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    assert_eq!(*restored.0.lock().unwrap(), b"valid");
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn first_membership_snapshot_install_reopen_and_substitution_are_bound() -> FixtureResult<()>
{
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir()?;
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let disk = FaultBackend::new();
    let store = new_fault_store(disk.clone(), fixture_scratch.clone()).await?;
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let mut machine = StateMachine::open(
        domains.clone(),
        Arc::new(BytesBackend::default()),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;

    let first_id = LogId::new(openraft::CommittedLeaderId::new(1, 1), 1);
    let first_membership = openraft::Membership::new(
        vec![std::collections::BTreeSet::from([1])],
        std::collections::BTreeMap::from([(1, BasicNode::new("first"))]),
    );
    let first_entry = Entry::<TypeConfig> {
        initialization: None,
        log_id: first_id,
        payload: EntryPayload::Membership(first_membership),
    };
    let first_fact = crate::control::FirstAppliedMembership {
        header: LogHeader::build(&first_entry, &encode_entry(&first_entry)?)?.0,
    };
    let later_membership = openraft::Membership::new(
        vec![std::collections::BTreeSet::from([1])],
        std::collections::BTreeMap::from([(1, BasicNode::new("later"))]),
    );
    let mut snapshot = envelope(b"first-snapshot".to_vec(), fixture_scratch.clone());
    snapshot.meta.last_membership = StoredMembership::new(
        Some(LogId::new(openraft::CommittedLeaderId::new(1, 1), 2)),
        later_membership,
    );
    snapshot.first_membership = Some(first_fact.clone());
    snapshot.initialization_association =
        Some(crate::initialization_association::AssociationState::Ordinary {});
    let encoded = snapshot.encode(64 << 20)?;
    let decoded = SnapshotEnvelope::decode(encoded.disk(), &mut encoded.reader(), 64 << 20)?;
    assert_eq!(decoded.first_membership, Some(first_fact.clone()));
    machine
        .install_snapshot(
            &snapshot.meta,
            Box::new(SnapshotBuffer::from_bytes(
                &fixture_scratch,
                encoded.read_bounded(64 << 20)?,
                64 << 20,
                &crate::SnapshotBufferOwner::fixture(),
            )?),
        )
        .await?;
    assert_eq!(
        crate::control::first_applied_membership(domains.custody().store())?,
        Some(first_fact.clone())
    );
    assert_eq!(
        load_snapshot(&store, 64 << 20)?.unwrap().first_membership,
        Some(first_fact.clone())
    );

    let substituted = Entry::<TypeConfig> {
        initialization: None,
        log_id: first_id,
        payload: EntryPayload::Membership(openraft::Membership::new(
            vec![std::collections::BTreeSet::from([1])],
            std::collections::BTreeMap::from([(1, BasicNode::new("substituted"))]),
        )),
    };
    let mut alternate = snapshot.clone();
    alternate.first_membership = Some(crate::control::FirstAppliedMembership {
        header: LogHeader::build(&substituted, &encode_entry(&substituted)?)?.0,
    });
    let alternate_bytes = alternate.encode(64 << 20)?.read_bounded(64 << 20)?;
    assert!(
        machine
            .install_snapshot(
                &alternate.meta,
                Box::new(SnapshotBuffer::from_bytes(
                    &fixture_scratch,
                    alternate_bytes,
                    64 << 20,
                    &crate::SnapshotBufferOwner::fixture(),
                )?),
            )
            .await
            .is_err()
    );
    assert_eq!(
        crate::control::first_applied_membership(domains.custody().store())?,
        Some(first_fact.clone())
    );
    assert_eq!(
        load_snapshot(&store, 64 << 20)?.unwrap().first_membership,
        Some(first_fact.clone())
    );

    let crash = disk.crash();
    drop(machine);
    drop(domains);
    drop(store);
    let reopened_store = existing_fault_store(crash, fixture_scratch).await?;
    let reopened_domains = kasumi_store::test_utils::open_existing_custody_fixture(
        reopened_store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let restored = Arc::new(BytesBackend::default());
    StateMachine::open(
        reopened_domains.clone(),
        restored.clone(),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    assert_eq!(*restored.0.lock().unwrap(), b"first-snapshot");
    assert_eq!(
        crate::control::first_applied_membership(reopened_domains.custody().store())?,
        Some(first_fact.clone())
    );
    assert_eq!(
        load_snapshot(&reopened_store, 64 << 20)?
            .unwrap()
            .first_membership,
        Some(first_fact)
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn snapshots_larger_than_store_record_limit_are_chunked_and_recovered() -> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let dir = kasumi_store::test_utils::private_tempdir()?;
    let store = TenantStore::initialize_catalog_fixture(
        NodeStore::create_new_fixture(
            dir.path().join("large.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
            fixture_scratch.memory().clone(),
            fixture_scratch.clone(),
        )?,
        "large".into(),
        Arc::new(LocalKeyProvider::new([8; 32])),
    )
    .await?;
    let value = envelope(vec![42; 33 * 1024 * 1024], fixture_scratch.clone());
    let bytes = value.encode(64 << 20)?.read_bounded(64 << 20)?;
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    persist_snapshot(&domains, &bytes, 64 * 1024 * 1024, &value)?;
    assert!(
        load_manifest(&store, b"current", 64 * 1024 * 1024)?
            .unwrap()
            .chunks
            > 8
    );
    assert_eq!(
        load_snapshot(&store, 64 * 1024 * 1024)?
            .unwrap()
            .backend
            .sha256(),
        value.backend.sha256()
    );
    assert!(load_snapshot(&store, 1024).is_err());
    assert!(load_manifest(&store, b"pending", 64 * 1024 * 1024)?.is_none());
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn snapshot_install_power_loss_at_every_storage_operation_keeps_whole_old_or_new_snapshot()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let seed = FaultBackend::new();
    let old = envelope(b"old-complete-snapshot".to_vec(), fixture_scratch.clone());
    let mut new = envelope(b"new-complete-snapshot".to_vec(), fixture_scratch.clone());
    new.meta.last_log_id.as_mut().unwrap().index += 1;
    let initial = kasumi_store::test_utils::initialize_custody_fixture(
        new_fault_store(seed.clone(), fixture_scratch.clone()).await?,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    persist_snapshot(
        &initial,
        &old.encode(64 << 20)?.read_bounded(64 << 20)?,
        1024,
        &old,
    )?;
    initial.custody().store().shutdown().await.unwrap();
    drop(initial);
    let bytes = new.encode(64 << 20)?.read_bounded(64 << 20)?;
    let baseline = seed.crash();
    let store = existing_fault_store(baseline.clone(), fixture_scratch.clone()).await?;
    let domains = kasumi_store::test_utils::open_existing_custody_fixture(
        store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let start = baseline.operations();
    persist_snapshot(&domains, &bytes, 1024, &new)?;
    let operations = baseline.operations() - start;
    ensure!(
        operations > 10,
        "fault test must cover chunk, manifest, cleanup writes and syncs"
    );
    for failure in 0..=operations {
        let disk = seed.crash();
        let store = existing_fault_store(disk.clone(), fixture_scratch.clone()).await?;
        let domains = kasumi_store::test_utils::open_existing_custody_fixture(
            store.clone(),
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?;
        disk.fail_after(failure);
        let written = persist_snapshot(&domains, &bytes, 1024, &new);
        let recovered = existing_fault_store(disk.crash(), fixture_scratch.clone()).await?;
        cleanup_snapshots(&recovered, 1024, &BackgroundCommits::Direct)?;
        let restored = load_snapshot(&recovered, 1024)?.context("snapshot lost")?;
        let recovered_domains = kasumi_store::test_utils::open_existing_custody_fixture(
            recovered.clone(),
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?;
        validate_snapshot_coverage(&recovered_domains, &restored, 1024)?;
        assert!(
            restored.backend.sha256() == old.backend.sha256()
                || restored.backend.sha256() == new.backend.sha256(),
            "torn snapshot at storage operation {failure}"
        );
        if written.is_ok() {
            assert_eq!(
                restored.backend.sha256(),
                new.backend.sha256(),
                "acknowledged snapshot lost at operation {failure}"
            );
        }
        assert!(load_manifest(&recovered, b"pending", 1024)?.is_none());
        assert!(load_manifest(&recovered, b"obsolete", 1024)?.is_none());
    }
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn raft_open_rejects_missing_initial_identity_without_publishing_it() -> FixtureResult<()> {
    let memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), memory.clone());
    let directory = kasumi_store::test_utils::private_tempdir()?;
    let node = NodeStore::create_new_fixture(
        directory.path().join("missing-raft-identity.kv"),
        kasumi_store::test_utils::NODE_STORE_ID,
        memory,
        scratch,
    )?;
    let application = TenantStore::initialize_catalog_fixture(
        node.clone(),
        "missing-raft-identity".into(),
        Arc::new(LocalKeyProvider::new([9; 32])),
    )
    .await?;
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        application,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let error = match LogStore::open(domains.clone(), 1).await {
        Ok(_) => return Err(anyhow::anyhow!("Raft open created missing initial identity").into()),
        Err(error) => error,
    };
    assert!(format!("{error:#}").contains("persisted raft node identity is missing"));
    assert!(domains.custody().store().get(META, b"node_id")?.is_none());
    assert!(domains.custody().store().get(META, b"group")?.is_none());
    domains.shutdown().await?;
    node.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn eight_mib_command_uses_compact_log_record_and_replays_after_reopen() -> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    use openraft::storage::{RaftLogStorageExt, StorageHelper};
    let dir = kasumi_store::test_utils::private_tempdir()?;
    let path = dir.path().join("large-command.kv");
    let bytes = vec![171u8; (8 << 20) + (64 << 10)];
    async fn open(
        path: &std::path::Path,
        create: bool,
        fixture_scratch: Arc<kasumi_store::ScratchDisk>,
    ) -> FixtureResult<(NodeStore, Arc<TenantStore>)> {
        let node = (if create {
            NodeStore::create_new_fixture(
                path,
                kasumi_store::test_utils::NODE_STORE_ID,
                fixture_scratch.memory().clone(),
                fixture_scratch.clone(),
            )
        } else {
            NodeStore::open_existing_fixture(
                path,
                kasumi_store::test_utils::NODE_STORE_ID,
                fixture_scratch.memory().clone(),
                fixture_scratch.clone(),
            )
        })?;
        let store = if create {
            TenantStore::initialize_catalog_fixture(
                node.clone(),
                "large-command".into(),
                Arc::new(LocalKeyProvider::new([9; 32])),
            )
            .await?
        } else {
            TenantStore::open_existing_fixture(
                node.clone(),
                "large-command".into(),
                Arc::new(LocalKeyProvider::new([9; 32])),
            )
            .await?
        };
        Ok((node, store))
    }
    {
        let (node, store) = open(&path, true, fixture_scratch.clone()).await?;
        let domains = kasumi_store::test_utils::initialize_custody_fixture(
            store.clone(),
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?;
        domains.write_batch(
            &[],
            &crate::initial_storage_identity(1, "large-command/group")?,
        )?;
        let mut log = LogStore::open(domains.clone(), 1).await?;
        let entry = Entry::<TypeConfig> {
            initialization: None,
            log_id: LogId::new(openraft::CommittedLeaderId::new(1, 1), 0),
            payload: EntryPayload::Normal(crate::RaftCommand::application(bytes.clone())),
        };
        log.blocking_append([entry.clone()]).await?;
        log.save_committed(Some(entry.log_id)).await?;
        let stored = store.get(LOG, &0u64.to_be_bytes())?.unwrap();
        assert!(stored.starts_with(LOG_FORMAT));
        assert!(
            stored.len() < bytes.len() + 128,
            "command must not expand into JSON integer arrays"
        );
        // Reopening the file requires the first node's own shutdown.
        drop(log);
        domains.shutdown().await?;
        node.shutdown().await?;
    }
    let (_node, store) = open(&path, false, fixture_scratch.clone()).await?;
    let mut log = LogStore::open(
        kasumi_store::test_utils::open_existing_custody_fixture(
            store.clone(),
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?,
        1,
    )
    .await?;
    let backend = Arc::new(BytesBackend::default());
    let mut machine = StateMachine::open(
        kasumi_store::test_utils::open_existing_custody_fixture(
            store,
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?,
        backend.clone(),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    StorageHelper::new(&mut log, &mut machine)
        .get_initial_state()
        .await?;
    assert_eq!(*backend.0.lock().unwrap(), bytes);
    Ok(())
}

#[path = "snapshot_custody_tests.rs"]
mod snapshot_custody_tests;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn snapshot_materialization_releases_applied_lock_and_keeps_captured_root()
-> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir().unwrap();
    let fixture_scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    struct PausedWriter {
        bytes: Mutex<Vec<u8>>,
        entered: Arc<Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
        release: Arc<Mutex<std::sync::mpsc::Receiver<()>>>,
    }
    impl StateMachineBackend for PausedWriter {
        fn close_application(&self) {}
        fn apply_with_publisher(
            &self,
            _: &crate::AppliedEntryContext,
            input: crate::AppliedInput<'_>,
            publisher: &mut dyn crate::ApplyPublisher,
        ) -> std::result::Result<(), kasumi_store::ScratchOperationFailure> {
            let crate::AppliedInput::Command(bytes) = input else {
                publisher
                    .commit(crate::AppliedResponse::application(Vec::new()), &[])
                    .map_err(anyhow::Error::from)?;
                return Ok(());
            };
            let mut selected = self.bytes.lock().unwrap();
            let prepared = bytes.to_vec();
            publisher
                .commit(crate::AppliedResponse::application(bytes.to_vec()), &[])
                .map_err(anyhow::Error::from)?;
            *selected = prepared;
            Ok(())
        }
        fn capture_snapshot(
            &self,
        ) -> std::result::Result<crate::CapturedSnapshot, kasumi_store::ScratchOperationFailure>
        {
            let bytes = self.bytes.lock().unwrap().clone();
            let entered = self.entered.clone();
            let release = self.release.clone();
            Ok(crate::CapturedSnapshot::new(None, move |writer| {
                if let Some(sender) = entered.lock().unwrap().take() {
                    sender.send(()).unwrap();
                    release
                        .lock()
                        .unwrap()
                        .recv_timeout(std::time::Duration::from_secs(10))
                        .map_err(anyhow::Error::from)?;
                }
                writer.write_all(&bytes)?;
                Ok(())
            }))
        }
        fn validate_snapshot(
            &self,
            _: &mut dyn Read,
        ) -> std::result::Result<
            Option<crate::RetiredSnapshotState>,
            kasumi_store::ScratchOperationFailure,
        > {
            Ok(None)
        }
        fn prepare_restore<'a>(
            &'a self,
            _context: &crate::SnapshotRestoreContext,
            _: &mut dyn Read,
        ) -> std::result::Result<
            Box<dyn crate::PreparedStateMachineRestore + 'a>,
            kasumi_store::ScratchOperationFailure,
        > {
            Ok(Box::new(PreparedFixtureRestore {
                retirement: None,
                commit: Box::new(|| Ok(())),
            }))
        }
    }
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let backend = Arc::new(PausedWriter {
        bytes: Mutex::new(b"captured-root".to_vec()),
        entered: Arc::new(Mutex::new(Some(entered))),
        release: Arc::new(Mutex::new(wait)),
    });
    let mut machine = StateMachine::open(
        kasumi_store::test_utils::initialize_custody_fixture(
            new_fault_store(FaultBackend::new(), fixture_scratch.clone()).await?,
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?,
        backend.clone(),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    let mut capturing = machine.clone();
    let task = tokio::spawn(async move {
        let mut builder = capturing.get_snapshot_builder().await;
        builder.build_snapshot().await
    });
    tokio::time::timeout(std::time::Duration::from_secs(10), ready).await??;
    tokio::time::timeout(std::time::Duration::from_secs(1), machine.applied_state()).await??;
    // A new generation can publish while the old snapshot is materializing.
    *backend.bytes.lock().unwrap() = b"new-root".to_vec();
    release.send(())?;
    let snapshot = task.await??;
    let envelope = {
        let image = snapshot.snapshot.into_image()?;
        SnapshotEnvelope::decode(image.disk(), &mut image.reader(), 64 << 20)?
    };
    assert_eq!(envelope.backend.read_bounded(1024)?, b"captured-root");
    assert_eq!(*backend.bytes.lock().unwrap(), b"new-root");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn snapshot_storage_metadata_requires_current_writer_bytes_and_v4_id() -> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let directory = kasumi_store::test_utils::private_tempdir()?;
    let store = TenantStore::initialize_catalog_fixture(
        NodeStore::create_new_fixture(
            directory.path().join("manifest.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
            scratch.memory().clone(),
            scratch.clone(),
        )?,
        "manifest".into(),
        Arc::new(LocalKeyProvider::new([8; 32])),
    )
    .await?;
    let manifest = SnapshotManifest {
        version: 1,
        sha256: "11".repeat(32),
        id: uuid::Uuid::new_v4().to_string(),
        bytes: 1,
        chunks: 1,
    };
    let canonical = serde_json::to_vec(&manifest)?;
    store.write_batch(&[put(SNAPSHOT, b"current", canonical.clone())])?;
    assert!(load_manifest(&store, b"current", 1024)?.is_some());

    let mut unknown = canonical.clone();
    assert_eq!(unknown.pop(), Some(b'}'));
    unknown.extend_from_slice(b",\"legacy\":true}");
    let mut noncanonical = vec![b' '];
    noncanonical.extend_from_slice(&canonical);
    for bytes in [unknown, noncanonical] {
        store.write_batch(&[put(SNAPSHOT, b"current", bytes)])?;
        assert!(load_manifest(&store, b"current", 1024).is_err());
    }

    // These are canonical JSON, but the ID is not the writer's exact RFC v4 form.
    for id in [
        uuid::Uuid::parse_str(&manifest.id)?.simple().to_string(),
        format!("{{{}}}", manifest.id),
        uuid::Uuid::nil().to_string(),
        "123e4567-e89b-42d3-0123-426614174000".to_owned(),
    ] {
        assert!(uuid::Uuid::parse_str(&id).is_ok());
        assert!(!current_snapshot_id(&id));
        let mut alternate = manifest.clone();
        alternate.id = id;
        store.write_batch(&[put(SNAPSHOT, b"current", serde_json::to_vec(&alternate)?)])?;
        assert!(load_manifest(&store, b"current", 1024).is_err());
    }

    let coverage = SnapshotCoverage {
        kind: SnapshotKind::Application,
        manifest_id: manifest.id,
        snapshot_sha256: manifest.sha256,
        backend_sha256: "22".repeat(32),
        meta: SnapshotMeta {
            last_log_id: None,
            last_membership: StoredMembership::default(),
            snapshot_id: uuid::Uuid::new_v4().to_string(),
        },
    };
    let canonical = serde_json::to_vec(&coverage)?;
    store.write_batch(&[put(META, b"snapshot_coverage", canonical.clone())])?;
    assert!(load_snapshot_coverage(&store)?.is_some());
    assert!(crate::control::committed_coverage(&store)?.is_none());
    let mut unknown = canonical.clone();
    assert_eq!(unknown.pop(), Some(b'}'));
    unknown.extend_from_slice(b",\"legacy\":true}");
    let mut noncanonical = vec![b' '];
    noncanonical.extend_from_slice(&canonical);
    for bytes in [unknown, noncanonical] {
        store.write_batch(&[put(META, b"snapshot_coverage", bytes)])?;
        assert!(load_snapshot_coverage(&store).is_err());
        assert!(crate::control::committed_coverage(&store).is_err());
    }
    for alias in [
        uuid::Uuid::parse_str(&coverage.meta.snapshot_id)?
            .simple()
            .to_string(),
        uuid::Uuid::nil().to_string(),
    ] {
        let mut alternate = coverage.clone();
        alternate.meta.snapshot_id = alias;
        store.write_batch(&[put(
            META,
            b"snapshot_coverage",
            serde_json::to_vec(&alternate)?,
        )])?;
        assert!(load_snapshot_coverage(&store).is_err());
        assert!(crate::control::committed_coverage(&store).is_err());
    }
    let mut alternate = coverage.clone();
    alternate.manifest_id = uuid::Uuid::nil().to_string();
    store.write_batch(&[put(
        META,
        b"snapshot_coverage",
        serde_json::to_vec(&alternate)?,
    )])?;
    assert!(load_snapshot_coverage(&store).is_err());
    assert!(crate::control::committed_coverage(&store).is_err());

    let mut invalid_digest = coverage.clone();
    invalid_digest.backend_sha256 = "AA".repeat(32);
    store.write_batch(&[put(
        META,
        b"snapshot_coverage",
        serde_json::to_vec(&invalid_digest)?,
    )])?;
    assert!(load_snapshot_coverage(&store).is_err());
    assert!(crate::control::committed_coverage(&store).is_err());

    let mut alternate = envelope(vec![], scratch);
    alternate.meta.snapshot_id = uuid::Uuid::parse_str(&alternate.meta.snapshot_id)?
        .simple()
        .to_string();
    let image = alternate.encode(1 << 20)?;
    assert!(SnapshotEnvelope::decode(image.disk(), &mut image.reader(), 1 << 20).is_err());
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn coverage_writer_refuses_one_byte_past_reader_limit_before_staging() -> FixtureResult<()> {
    let disk_memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let scratch_directory = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::fixture(scratch_directory.path(), disk_memory);
    let directory = kasumi_store::test_utils::private_tempdir()?;
    let store = TenantStore::initialize_catalog_fixture(
        NodeStore::create_new_fixture(
            directory.path().join("coverage-boundary.kv"),
            kasumi_store::test_utils::NODE_STORE_ID,
            scratch.memory().clone(),
            scratch.clone(),
        )?,
        "coverage-boundary".into(),
        Arc::new(LocalKeyProvider::new([8; 32])),
    )
    .await?;
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let membership = |address: String| {
        StoredMembership::new(
            None,
            openraft::Membership::from(std::collections::BTreeMap::from([(
                1u64,
                BasicNode::new(address),
            )])),
        )
    };
    let mut snapshot = envelope(vec![], scratch);
    snapshot.meta.last_membership = membership(String::new());
    // Measure the actual coverage record: transport metadata carries additional
    // authenticated fields and its size difference is not a stable constant.
    let base_coverage = SnapshotCoverage {
        kind: SnapshotKind::Application,
        manifest_id: uuid::Uuid::new_v4().to_string(),
        snapshot_sha256: "0".repeat(64),
        backend_sha256: snapshot.backend.sha256().to_owned(),
        meta: snapshot.meta.clone(),
    };
    let base_coverage_len = encode_snapshot_coverage(&base_coverage)?.len();
    let address_len = MAX_SNAPSHOT_COVERAGE_BYTES
        .checked_sub(base_coverage_len)
        .context("base coverage exceeds record budget")?;
    snapshot.meta.last_membership = membership("x".repeat(address_len));
    let accepted_bytes = snapshot.encode(4 << 20)?.read_bounded(4 << 20)?;
    assert_eq!(
        accepted_bytes[8], 1,
        "first snapshot frame must be metadata"
    );
    let accepted_metadata_len =
        usize::try_from(u64::from_be_bytes(accepted_bytes[9..17].try_into()?))?;
    persist_snapshot(&domains, &accepted_bytes, 4 << 20, &snapshot)?;
    let old_manifest = store.get(SNAPSHOT, b"current")?.context("current absent")?;
    let old_coverage = domains
        .custody()
        .store()
        .get(META, b"snapshot_coverage")?
        .context("coverage absent")?;
    assert_eq!(old_coverage.len(), MAX_SNAPSHOT_COVERAGE_BYTES);
    assert!(load_snapshot_coverage(domains.custody().store())?.is_some());

    let mut oversized = snapshot.clone();
    oversized.meta.last_membership = membership("x".repeat(address_len + 1));
    let oversized_image = oversized.encode(4 << 20)?;
    let oversized_bytes = oversized_image.read_bounded(4 << 20)?;
    assert_eq!(
        usize::try_from(u64::from_be_bytes(oversized_bytes[9..17].try_into()?))?,
        accepted_metadata_len + 1
    );
    let error = stage_snapshot(
        &domains,
        &oversized_image,
        4 << 20,
        &oversized,
        &BackgroundCommits::Direct,
    )
    .err()
    .context("oversized coverage was staged")?;
    assert!(
        error
            .to_string()
            .contains("snapshot coverage exceeds byte limit")
    );
    assert_eq!(store.get(SNAPSHOT, b"current")?, Some(old_manifest));
    assert!(store.get(SNAPSHOT, b"pending")?.is_none());
    assert_eq!(
        domains.custody().store().get(META, b"snapshot_coverage")?,
        Some(old_coverage)
    );
    let mut reopened = StateMachine::open(
        domains,
        Arc::new(BytesBackend::default()),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    assert_eq!(reopened.applied_state().await?.0, snapshot.meta.last_log_id);
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "This fixture returns whole native failure custody; boxing or erasing it would change the ownership behavior under test."
)]
async fn local_journal_and_commit_cursor_share_one_crash_atomic_transaction() -> FixtureResult<()> {
    use openraft::storage::RaftLogStorageExt;
    let memory = kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096);
    let directory = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::fixture(directory.path(), memory);
    let persistent_directory = kasumi_store::test_utils::private_tempdir()?;
    // The installed-disk registry is process-wide: a concurrent test's open
    // holds it, so fixture setup retries its typed contention.
    let persistent = kasumi_store::test_utils::retry_disk_registry(|| {
        kasumi_store::NodeDisk::fixture_for_path(
            persistent_directory.path().join("local-wal.kv"),
            scratch.memory().clone(),
        )
    })?;
    async fn reopen(
        disk: FaultBackend,
        scratch: Arc<kasumi_store::ScratchDisk>,
        persistent: Arc<kasumi_store::NodeDisk>,
        create: bool,
    ) -> FixtureResult<Arc<TenantStorageSet>> {
        let node = if create {
            NodeStore::create_fixture_backend_on_disk(
                disk,
                kasumi_store::test_utils::storage_admission(),
                persistent,
                scratch,
            )?
        } else {
            NodeStore::open_fixture_backend_on_disk(
                disk,
                kasumi_store::test_utils::storage_admission(),
                persistent,
                scratch,
            )?
        };
        let key = Arc::new(LocalKeyProvider::new([7; 32]));
        let application = if create {
            TenantStore::initialize_catalog_fixture_with_clock(
                node,
                "snapshot-test".into(),
                key,
                Arc::new(ManualClock::new()),
            )
            .await?
        } else {
            TenantStore::open_existing_fixture_with_clock(
                node,
                "snapshot-test".into(),
                key,
                Arc::new(ManualClock::new()),
            )
            .await?
        };
        let custody_key = Arc::new(LocalKeyProvider::new([241; 32]));
        let stores = if create {
            kasumi_store::test_utils::initialize_custody_fixture(application, custody_key).await?
        } else {
            kasumi_store::test_utils::open_existing_custody_fixture(application, custody_key)
                .await?
        };
        if create {
            stores.write_batch(&[], &crate::initial_storage_identity(1, "snapshot-test")?)?;
        }
        Ok(stores)
    }
    let seed = FaultBackend::new();
    let initial = reopen(seed.clone(), scratch.clone(), persistent.clone(), true).await?;
    let mut log = LogStore::open(initial.clone(), 1).await?;
    let membership = log
        .append_local(Entry {
            log_id: LogId::default(),
            payload: EntryPayload::Membership(openraft::Membership::from(
                std::collections::BTreeMap::from([(1, crate::BasicNode::new("local"))]),
            )),
            initialization: None,
        })
        .await?;
    assert!(matches!(membership, LocalAppend::Committed));
    let baseline = seed.crash();
    drop(log);
    initial.custody().store().shutdown().await.unwrap();
    drop(initial);
    fn command() -> Entry<TypeConfig> {
        Entry {
            log_id: LogId::new(openraft::CommittedLeaderId::new(1, 1), 1),
            payload: EntryPayload::Normal(crate::RaftCommand::application(
                b"whole-local-command".to_vec(),
            )),
            initialization: None,
        }
    }
    let measured = baseline.crash();
    let stores = reopen(measured.clone(), scratch.clone(), persistent.clone(), false).await?;
    let mut log = LogStore::open(stores.clone(), 1).await?;
    let before = measured.operations();
    let before_syncs = measured.syncs();
    assert!(matches!(
        log.append_local(command()).await?,
        LocalAppend::Committed
    ));
    let operations = measured.operations() - before;
    let local_syncs = measured.syncs() - before_syncs;
    assert!(operations > 0 && local_syncs > 0);
    drop(log);
    stores.custody().store().shutdown().await.unwrap();
    drop(stores);
    let split = baseline.crash();
    let stores = reopen(split.clone(), scratch.clone(), persistent.clone(), false).await?;
    let mut log = LogStore::open(stores.clone(), 1).await?;
    let before_syncs = split.syncs();
    log.blocking_append([command()]).await?;
    log.save_committed(Some(command().log_id)).await?;
    assert!(
        split.syncs() - before_syncs > local_syncs,
        "local commit must remove the separate commit-cursor flush"
    );
    drop(log);
    stores.custody().store().shutdown().await.unwrap();
    drop(stores);
    for failure in 0..=operations {
        let disk = baseline.crash();
        let stores = reopen(disk.clone(), scratch.clone(), persistent.clone(), false).await?;
        let mut log = LogStore::open(stores.clone(), 1).await?;
        disk.fail_after(failure);
        let acknowledged = matches!(
            log.append_local(command()).await,
            Ok(LocalAppend::Committed)
        );
        let crash = disk.crash();
        disk.disarm();
        drop(log);
        stores.custody().store().shutdown().await.unwrap();
        drop(stores);
        let recovered = reopen(crash, scratch.clone(), persistent.clone(), false).await?;
        let mut log = LogStore::open(recovered.clone(), 1).await?;
        let committed = log.read_committed().await?.unwrap();
        let entries = log.try_get_log_entries(0..=1).await?;
        assert_eq!(
            entries.last().unwrap().log_id,
            committed,
            "torn journal/commit at operation {failure}"
        );
        assert!(committed.index == 0 || committed == command().log_id);
        if acknowledged {
            assert_eq!(
                committed,
                command().log_id,
                "acknowledged entry lost at {failure}"
            );
        }
        let backend = Arc::new(BytesBackend::default());
        let mut machine = StateMachine::open(
            recovered.clone(),
            backend.clone(),
            crate::SnapshotBufferOwner::fixture(),
        )
        .await?;
        machine.apply(entries).await?;
        assert_eq!(
            backend.0.lock().unwrap().as_slice(),
            if committed.index == 1 {
                b"whole-local-command".as_slice()
            } else {
                b"".as_slice()
            }
        );
        drop(machine);
        drop(log);
        recovered.custody().store().shutdown().await.unwrap();
    }
    Ok(())
}
