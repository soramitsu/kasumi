use super::*;
use crate::snapshot_codec::StreamingSnapshot;
use std::io::{Seek, SeekFrom};
use std::sync::atomic::AtomicUsize;

const LIMIT: u64 = 64 << 20;

fn logical(
    meta: SnapshotMeta<u64, BasicNode>,
    backend: crate::CapturedSnapshot,
) -> LogicalSnapshot {
    LogicalSnapshot {
        meta,
        backend,
        retirement: None,
        first_membership: None,
        initialization_association: None,
    }
}

fn fixture() -> (tempfile::TempDir, Arc<kasumi_store::ScratchDisk>) {
    let dir = kasumi_store::test_utils::private_tempdir().unwrap();
    let disk = kasumi_store::ScratchDisk::fixture(
        dir.path(),
        kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096),
    );
    (dir, disk)
}

// Independent description of the deployed, retirement-free application form.
// Both production encoders share Frames, so comparing them alone cannot catch
// an accidental change to a tag, length, count or digest boundary.
fn deployed_envelope(meta: &SnapshotMeta<u64, BasicNode>, payload: &[u8]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let header = format!(
        r#"{{"version":2,"kind":{},"meta":{},"retirement":null,"first_membership":null,"initialization_association":null}}"#,
        serde_json::to_string(&SnapshotKind::Application).unwrap(),
        serde_json::to_string(meta).unwrap(),
    );
    let mut bytes = b"KASUMIS3".to_vec();
    bytes.push(1);
    bytes.extend_from_slice(&(header.len() as u64).to_be_bytes());
    bytes.extend_from_slice(header.as_bytes());
    for chunk in payload.chunks(65_536) {
        bytes.push(4);
        bytes.extend_from_slice(&(chunk.len() as u64).to_be_bytes());
        bytes.extend_from_slice(chunk);
    }
    let digest = Sha256::digest(&bytes);
    bytes.push(5);
    let length = payload.len() as u64;
    for count in [length, length.div_ceil(65_536), 0, 0] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    bytes.extend_from_slice(&digest);
    bytes
}

#[test]
#[allow(
    clippy::result_large_err,
    reason = "These tests retain native scratch failures."
)]
fn streaming_producer_preserves_frames_after_partial_writes_flushes_and_stops() -> FixtureResult<()>
{
    let (_directory, scratch) = fixture();
    for size in [0, 1, 65_535, 65_536, 65_537, 2 * 65_536 + 71] {
        let body: Vec<_> = (0..size).map(|i| (i % 239) as u8).collect();
        let expected = envelope(body.clone(), scratch.clone());
        let image = expected.encode(LIMIT)?;
        let deployed = deployed_envelope(&expected.meta, &body);
        let backend = crate::CapturedSnapshot::new(None, move |out| {
            for segment in body.chunks(113) {
                out.write_all(segment)?;
                out.flush()?;
            }
            Ok(())
        });
        let stream = StreamingSnapshot {
            meta: &expected.meta,
            backend: &backend,
            retirement: None,
            first_membership: None,
            initialization_association: None,
        };
        let mut actual = Vec::new();
        let digest = stream.encode(&mut actual, image.len(), || Ok(()))?;
        assert_eq!(image.read_bounded(LIMIT as usize)?, actual);
        assert_eq!(actual, deployed);
        assert_eq!(digest.sha256, image.sha256());
        assert_eq!(digest.backend_sha256, expected.backend.sha256());
        assert_eq!(digest.backend_len, size as u64);
        assert_eq!(digest.len, image.len());
        assert!(
            stream
                .encode(&mut io::sink(), image.len() - 1, || Ok(()))
                .is_err()
        );
        let stopped = stream
            .encode(&mut io::sink(), LIMIT, || Err(PrivateCaptureStopped.into()))
            .unwrap_err();
        assert!(stopped_private_capture(&stopped));
    }
    Ok(())
}

#[tokio::test]
#[allow(clippy::result_large_err, reason = "Preserve native scratch failures.")]
async fn detached_application_transfers_recheck_both_grants_after_cancelled_reads()
-> FixtureResult<()> {
    use tokio::io::AsyncReadExt;
    for current in [false, true] {
        let (_directory, disk) = fixture();
        let domains = kasumi_store::test_utils::initialize_custody_fixture(
            new_fault_store(FaultBackend::new(), disk.clone()).await?,
            Arc::new(LocalKeyProvider::new([241; 32])),
        )
        .await?;
        let owner = SnapshotBufferOwner::fixture();
        let backend = Arc::new(BytesBackend(Mutex::new(vec![73; 32 << 10])));
        let mut machine = StateMachine::open(domains.clone(), backend, owner.clone()).await?;
        let mut transfer = machine
            .get_snapshot_builder()
            .await
            .build_snapshot()
            .await?;
        if current {
            drop(transfer);
            transfer = machine
                .get_current_snapshot()
                .await?
                .context("current transfer absent")?;
        }
        assert!(
            disk.snapshot().charged_bytes > 0,
            "expected a detached transfer"
        );
        transfer.snapshot.test_cancel_read().await.send(()).unwrap();
        let mut prefix = [0; 8];
        transfer.snapshot.read_exact(&mut prefix).await?;
        assert_eq!(&prefix, b"KASUMIS3");
        if current {
            domains.application().seal();
        } else {
            domains.custody().store().seal();
        }
        let mut withheld = [0; 8];
        assert!(transfer.snapshot.read_exact(&mut withheld).await.is_err());
        assert_eq!(withheld, [0; 8]);
        drop(transfer);
        drop(machine);
        assert!(owner.drain().await.is_err());
        assert_eq!(disk.snapshot().charged_bytes, 0);
        domains.shutdown().await?;
    }
    Ok(())
}

struct StreamingBackend {
    bytes: BytesBackend,
    passes: Arc<AtomicUsize>,
}

impl StateMachineBackend for StreamingBackend {
    fn capture_snapshot(&self) -> Result<crate::CapturedSnapshot, ScratchOperationFailure> {
        let source = self.bytes.capture_snapshot()?;
        let passes = self.passes.clone();
        Ok(crate::CapturedSnapshot::new(None, move |out| {
            passes.fetch_add(1, Ordering::SeqCst);
            source.write(out)
        })
        .with_streaming_capture())
    }
    fn apply_with_publisher(
        &self,
        position: &crate::AppliedEntryContext,
        input: crate::AppliedInput<'_>,
        publisher: &mut dyn crate::ApplyPublisher,
    ) -> Result<(), ScratchOperationFailure> {
        self.bytes.apply_with_publisher(position, input, publisher)
    }
    fn validate_snapshot(
        &self,
        bytes: &mut dyn Read,
    ) -> Result<Option<crate::RetiredSnapshotState>, ScratchOperationFailure> {
        self.bytes.validate_snapshot(bytes)
    }
    fn prepare_restore<'a>(
        &'a self,
        context: &crate::SnapshotRestoreContext,
        bytes: &mut dyn Read,
    ) -> Result<Box<dyn crate::PreparedStateMachineRestore + 'a>, ScratchOperationFailure> {
        self.bytes.prepare_restore(context, bytes)
    }
    fn close_application(&self) {
        self.bytes.close_application();
    }
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "These tests retain native scratch failures."
)]
async fn fresh_raft_snapshot_streams_publishes_and_transfers_beyond_scratch() -> FixtureResult<()> {
    let directory = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::isolated_fixture(
        directory.path(),
        1 << 20,
        kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096),
    );
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        new_fault_store(FaultBackend::new(), scratch.clone()).await?,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let payload: Vec<_> = (0..SNAPSHOT_CHUNK_BYTES + 73_231)
        .map(|i| (i % 251) as u8)
        .collect();
    assert!(payload.len() as u64 > 4 * scratch.snapshot().max_bytes);
    let passes = Arc::new(AtomicUsize::new(0));
    let backend = Arc::new(StreamingBackend {
        bytes: BytesBackend(Mutex::new(payload.clone())),
        passes: passes.clone(),
    });
    let owner = crate::SnapshotBufferOwner::fixture();
    let mut machine = StateMachine::open(domains.clone(), backend, owner.clone()).await?;
    assert!(machine.get_current_snapshot().await?.is_none());
    let mut fresh = machine
        .get_snapshot_builder()
        .await
        .build_snapshot()
        .await?;
    assert_eq!(passes.load(Ordering::SeqCst), 2);
    assert_eq!(scratch.snapshot().charged_bytes, 0);
    let expected = deployed_envelope(&fresh.meta, &payload);
    let mut wire = Vec::new();
    tokio::io::AsyncReadExt::read_to_end(&mut fresh.snapshot, &mut wire).await?;
    assert_eq!(wire, expected);
    let coverage = load_snapshot_coverage(domains.custody().store())?.unwrap();
    assert_eq!(coverage.meta, fresh.meta);
    assert_eq!(coverage.backend_sha256, sha256(&payload));
    assert_eq!(coverage.snapshot_sha256, sha256(&wire));
    assert!(load_manifest(domains.application(), b"pending", LIMIT)?.is_none());
    drop(fresh);

    let reused = machine
        .get_snapshot_builder()
        .await
        .build_snapshot()
        .await?;
    assert_eq!(reused.meta, coverage.meta);
    assert_eq!(passes.load(Ordering::SeqCst), 2);
    drop(reused);

    // Feed the builder a later capture that changes between its two passes.
    // Consensus must receive an error, even though the prior image is sound.
    let mut next = coverage.meta.clone();
    next.snapshot_id = uuid::Uuid::new_v4().to_string();
    next.last_log_id = Some(LogId::new(openraft::CommittedLeaderId::new(1, 1), 1));
    let runs = passes.clone();
    let changed = crate::CapturedSnapshot::new(None, move |out| {
        let pass = runs.fetch_add(1, Ordering::SeqCst);
        out.write_all(&[pass as u8])?;
        Ok(())
    })
    .with_streaming_capture();
    let mut builder = SnapshotBuilder {
        machine: machine.clone(),
        captured: Ok(Arc::new(logical(next, changed))),
    };
    assert!(builder.build_snapshot().await.is_err());
    assert_eq!(passes.load(Ordering::SeqCst), 4);
    assert!(machine.failed());
    assert!(load_snapshot_coverage(domains.custody().store())?.as_ref() == Some(&coverage));
    assert_eq!(
        load_manifest(domains.application(), b"current", LIMIT)?
            .unwrap()
            .id,
        coverage.manifest_id
    );
    drop(builder);
    drop(machine);
    owner.drain().await?;
    assert_eq!(scratch.snapshot().charged_bytes, 0);
    domains.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "These tests retain native scratch failures."
)]
async fn streaming_snapshot_publishes_and_reopens_beyond_the_entire_scratch_volume()
-> FixtureResult<()> {
    let (_directory, reference) = fixture();
    let directory = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::isolated_fixture(
        directory.path(),
        1 << 20,
        kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096),
    );
    let disk = FaultBackend::new();
    let provider = || Arc::new(LocalKeyProvider::new([241; 32]));
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        new_fault_store(disk.clone(), scratch.clone()).await?,
        provider(),
    )
    .await?;
    let payload = Arc::new(
        (0..SNAPSHOT_CHUNK_BYTES + 73_231)
            .map(|i| (i % 251) as u8)
            .collect::<Vec<_>>(),
    );
    let original = envelope(payload.as_ref().clone(), reference);
    let image = original.encode(LIMIT)?;
    let passes = Arc::new(AtomicUsize::new(0));
    let runs = passes.clone();
    let source = payload.clone();
    let captured = logical(
        original.meta.clone(),
        crate::CapturedSnapshot::new(None, move |out| {
            let step = if runs.fetch_add(1, Ordering::SeqCst) == 0 {
                512
            } else {
                88_777
            };
            for part in source.chunks(step) {
                out.write_all(part)?;
            }
            Ok(())
        }),
    );
    let pending = streaming::stage(&domains, &captured, LIMIT, &BackgroundCommits::Direct)?;
    assert_eq!(passes.load(Ordering::SeqCst), 2);
    assert!(load_manifest(domains.application(), b"current", LIMIT)?.is_none());
    assert_eq!(pending.coverage.snapshot_sha256, image.sha256());
    assert_eq!(pending.coverage.backend_sha256, original.backend.sha256());
    publish_staged(&domains, pending, None, None, None, None)?;
    domains.custody().store().shutdown().await.unwrap();
    drop(domains);
    let reopened = kasumi_store::test_utils::open_existing_custody_fixture(
        existing_fault_store(disk.crash(), scratch.clone()).await?,
        provider(),
    )
    .await?;
    // Two chunks in each of the manifest and decoder passes, then the
    // independent digest of the pinned payload. Stop inside every pass.
    for stop in [2, 4, 6] {
        let calls = std::cell::Cell::new(0);
        let stopped = original_snapshot::load_while(&reopened, LIMIT, &|| {
            calls.set(calls.get() + 1);
            if calls.get() == stop {
                return Err(PrivateCaptureStopped.into());
            }
            Ok(())
        });
        let Err(error) = stopped else {
            panic!("current snapshot verification ignored cancellation")
        };
        assert!(stopped_private_capture(&error));
        assert_eq!(calls.get(), stop);
        assert_eq!(scratch.snapshot().live_files, 0);
    }
    // The public recovery admission path must forward the same check
    // through manifest, envelope and pinned backend authentication.
    for stop in [2, 4, 6] {
        let calls = std::cell::Cell::new(0);
        let stopped = recovery_snapshot_backend_while(&reopened, &|| {
            calls.set(calls.get() + 1);
            if calls.get() == stop {
                return Err(PrivateCaptureStopped.into());
            }
            Ok(())
        });
        let Err(error) = stopped else {
            panic!("recovery admission ignored cancellation")
        };
        assert!(stopped_private_capture(&error));
        assert_eq!(calls.get(), stop);
        assert_eq!(scratch.snapshot().live_files, 0);
    }
    let restored = Arc::new(BytesBackend::default());
    let owner = crate::SnapshotBufferOwner::fixture();
    let (drain, lease) = crate::lifetime::StorageDrain::new();
    let mut machine = StateMachine::open_tracked(
        reopened.clone(),
        restored.clone(),
        RaftLimits::default(),
        lease,
        owner.clone(),
    )
    .await?;
    assert_eq!(*restored.0.lock().unwrap(), *payload);
    assert_eq!(scratch.snapshot().live_files, 0);

    // Raft::new asks for the current snapshot even when it consumes only
    // the metadata. The same API must also supply the original transfer
    // bytes, including its header and terminal digest, without a spool.
    let mut current = machine
        .get_current_snapshot()
        .await?
        .context("current transfer missing")?;
    assert_eq!(current.meta, original.meta);
    assert_eq!(current.snapshot.len(), image.len());
    let mut wire = Vec::new();
    tokio::io::AsyncReadExt::read_to_end(&mut current.snapshot, &mut wire).await?;
    assert_eq!(wire, image.read_bounded(LIMIT as usize)?);
    assert_eq!(scratch.snapshot().live_files, 0);
    // An explicit in-process move detaches under the receiver's own
    // scratch limit. No native source pin can become a receiver image.
    let receiving = kasumi_store::test_utils::initialize_custody_fixture(
        new_fault_store(FaultBackend::new(), image.disk().clone()).await?,
        provider(),
    )
    .await?;
    let follower = Arc::new(BytesBackend::default());
    let receiving_owner = crate::SnapshotBufferOwner::fixture();
    let mut receiver =
        StateMachine::open(receiving.clone(), follower.clone(), receiving_owner.clone()).await?;
    receiver
        .install_snapshot(&current.meta, current.snapshot)
        .await?;
    assert_eq!(*follower.0.lock().unwrap(), *payload);
    assert_eq!(scratch.snapshot().charged_bytes, 0);
    drop(receiver);
    receiving_owner.drain().await?;
    receiving.custody().store().shutdown().await.unwrap();

    // At the same applied position a build must return this existing
    // snapshot, without trying to spool a fresh backend or envelope.
    let mut covering = machine
        .get_snapshot_builder()
        .await
        .build_snapshot()
        .await?;
    assert_eq!(covering.meta, original.meta);
    let start = SNAPSHOT_CHUNK_BYTES - 1024;
    tokio::io::AsyncSeekExt::seek(&mut covering.snapshot, SeekFrom::Start(start as u64)).await?;
    let mut boundary = [0; 2048];
    tokio::io::AsyncReadExt::read_exact(&mut covering.snapshot, &mut boundary).await?;
    assert_eq!(boundary, wire[start..start + boundary.len()]);
    drop(covering);
    assert_eq!(scratch.snapshot().charged_bytes, 0);
    let selected =
        original_snapshot::load(&reopened, LIMIT)?.context("published snapshot missing")?;
    assert_eq!(selected.meta, original.meta);
    assert_eq!(selected.backend, original.backend);
    let mut reader = selected.backend.reader();
    let mut other = selected.backend.reader();
    let mut observed = [0; 2048];
    for offset in [65_535, SNAPSHOT_CHUNK_BYTES - 1024, 13, 65_536] {
        reader.seek(SeekFrom::Start(offset as u64))?;
        reader.read_exact(&mut observed)?;
        assert_eq!(observed, payload[offset..offset + observed.len()]);
    }
    assert_eq!(other.stream_position()?, 0);
    assert_eq!(selected.backend.read_bounded(payload.len())?, *payload);
    assert_eq!(scratch.snapshot().charged_bytes, 0);
    assert!(selected.backend.clone().close().is_err());
    // Prime the first chunk in one reader, revoke access, then try the same
    // cached bytes through a clone without touching a new chunk.
    reader.rewind()?;
    reader.read_exact(&mut observed)?;
    // Release must not depend on another admission or an owner drain.
    let (abandoned, lease) = crate::lifetime::StorageDrain::new();
    let mut cancelled = original_snapshot::transfer(
        &StorageHandle::new(reopened.clone(), Some(lease)),
        LIMIT,
        &owner,
        |_| Ok(true),
    )?
    .context("cancelled transfer missing")?;
    let release = cancelled.snapshot.test_cancel_read().await;
    drop(cancelled);
    release.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), abandoned.wait()).await?;

    let mut cached = machine
        .get_current_snapshot()
        .await?
        .context("current transfer missing")?;
    // A change in the live root must invalidate a new selection and
    // leave the already authenticated transfer on its own original root.
    let manifest = load_manifest(reopened.application(), b"current", LIMIT)?.unwrap();
    let mut corrupt = wire[..SNAPSHOT_CHUNK_BYTES].to_vec();
    corrupt[0] ^= 1;
    reopened.application().write_batch(&[WriteOp::put(
        SNAPSHOT,
        chunk_key(&manifest, 0),
        corrupt,
    )])?;
    assert!(machine.get_current_snapshot().await.is_err());
    // The cancelled 8 KiB read will leave a plaintext remainder after
    // this 2 KiB retry. Revocation must fence even that joined remainder.
    cached
        .snapshot
        .contend_snapshot_release(reopened.custody().store())
        .await?;
    tokio::io::AsyncReadExt::read_exact(&mut cached.snapshot, &mut observed).await?;
    assert_eq!(observed, wire[..observed.len()]);
    // A successful wait cannot grant later release. Seal between the
    // worker's check and the next poll of the already joined bytes.
    cached
        .snapshot
        .contend_snapshot_release(reopened.application())
        .await?;
    drop(machine);
    let mut drained = Box::pin(drain.wait());
    std::future::poll_fn(|cx| {
        assert!(std::future::Future::poll(drained.as_mut(), cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    reopened.application().seal();
    assert!(
        tokio::io::AsyncReadExt::read_exact(&mut cached.snapshot, &mut observed)
            .await
            .is_err()
    );
    assert!(owner.drain().await.is_err());
    tokio::time::timeout(std::time::Duration::from_secs(5), drained).await?;
    drop(cached);
    assert!(other.read_exact(&mut observed).is_err());
    drop(reader);
    drop(other);
    let failure = selected.backend.close().unwrap_err();
    assert!(failure.is::<kasumi_store::KeyAccessDenied>());
    reopened.custody().store().shutdown().await.unwrap();
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "These tests retain native scratch failures."
)]
async fn streaming_mismatch_never_selects_new_chunks_or_escapes_the_pending_manifest()
-> FixtureResult<()> {
    let (_directory, scratch) = fixture();
    let provider = || Arc::new(LocalKeyProvider::new([241; 32]));
    let old = envelope(b"old".to_vec(), scratch.clone());
    let encoded = old.encode(LIMIT)?.read_bounded(LIMIT as usize)?;
    for changed in [b"bad".as_slice(), b"", b"larger"] {
        let disk = FaultBackend::new();
        let domains = kasumi_store::test_utils::initialize_custody_fixture(
            new_fault_store(disk.clone(), scratch.clone()).await?,
            provider(),
        )
        .await?;
        persist_snapshot(&domains, &encoded, LIMIT, &old)?;
        let previous = load_manifest(domains.application(), b"current", LIMIT)?
            .context("prior snapshot missing")?;
        let mut next = envelope(b"new".to_vec(), scratch.clone());
        next.meta.last_log_id.as_mut().unwrap().index += 1;
        // Commit a complete chunk before replay changes the suffix.
        let prefix = vec![0x5a; SNAPSHOT_CHUNK_BYTES];
        let second = AtomicBool::new(false);
        let captured = logical(
            next.meta,
            crate::CapturedSnapshot::new(None, move |out| {
                out.write_all(&prefix)?;
                out.write_all(if second.swap(true, Ordering::SeqCst) {
                    changed
                } else {
                    b"new"
                })?;
                Ok(())
            }),
        );
        let Err(error) = streaming::stage(&domains, &captured, LIMIT, &BackgroundCommits::Direct)
        else {
            panic!("changed snapshot staged successfully");
        };
        assert!(!crate::capacity_refusal::scratch_refused(&error));
        assert_eq!(
            error.to_string(),
            if changed.len() > 3 {
                "snapshot grew beyond its pending manifest"
            } else {
                "captured snapshot changed while staging"
            }
        );
        // Capture the durable image before shutdown or any cleanup.
        let crash = disk.crash();
        domains.shutdown().await?;
        drop(domains);
        let reopened = kasumi_store::test_utils::open_existing_custody_fixture(
            existing_fault_store(crash, scratch.clone()).await?,
            provider(),
        )
        .await?;
        let store = reopened.application();
        let pending = load_manifest(store, b"pending", LIMIT)?.context("cleanup marker missing")?;
        assert_eq!(pending.chunks, 2);
        assert_ne!(pending.id, previous.id);
        assert!(load_manifest(store, b"current", LIMIT)?.as_ref() == Some(&previous));
        assert_eq!(
            store
                .get(SNAPSHOT, &chunk_key(&pending, 0))?
                .context("lost staged chunk")?
                .len(),
            SNAPSHOT_CHUNK_BYTES
        );
        for index in 1..=pending.chunks {
            assert!(store.get(SNAPSHOT, &chunk_key(&pending, index))?.is_none());
        }
        let restored = Arc::new(BytesBackend::default());
        StateMachine::open(
            reopened.clone(),
            restored.clone(),
            crate::SnapshotBufferOwner::fixture(),
        )
        .await?;
        assert_eq!(*restored.0.lock().unwrap(), b"old");
        assert!(load_manifest(store, b"pending", LIMIT)?.is_none());
        assert!(store.get(SNAPSHOT, &chunk_key(&pending, 0))?.is_none());
        assert!(load_manifest(store, b"current", LIMIT)?.as_ref() == Some(&previous));
        assert_eq!(
            original_snapshot::load(&reopened, LIMIT)?.unwrap().backend,
            old.backend
        );
        reopened.shutdown().await?;
    }
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "These tests retain native scratch failures."
)]
async fn streaming_staging_error_survives_a_later_producer_admission_refusal() -> FixtureResult<()>
{
    let (_directory, scratch) = fixture();
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        new_fault_store(FaultBackend::new(), scratch.clone()).await?,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let second = AtomicBool::new(false);
    let oversized = vec![0x5a; 64 << 10];
    let captured = logical(
        envelope(vec![], scratch).meta,
        crate::CapturedSnapshot::new(None, move |out| {
            if !second.swap(true, Ordering::SeqCst) {
                return Ok(());
            }
            // Force a frame into the bounded writer before returning an
            // unrelated admission failure in place of its I/O error.
            assert!(out.write_all(&oversized).is_err());
            Err(kasumi_store::ScratchAdmissionRefusal::Busy.into())
        }),
    );
    let Err(error) = streaming::stage(&domains, &captured, LIMIT, &BackgroundCommits::Direct)
    else {
        panic!("failed staging write accepted");
    };
    let error = crate::capacity_refusal::take_scratch(error)
        .expect_err("staging failure was deferred as an admission refusal");
    assert_eq!(
        error.to_string(),
        "snapshot grew beyond its pending manifest"
    );
    let store = domains.application();
    assert!(load_manifest(store, b"current", LIMIT)?.is_none());
    assert!(load_manifest(store, b"pending", LIMIT)?.is_some());
    cleanup_snapshots(store, LIMIT, &BackgroundCommits::Direct)?;
    assert!(load_manifest(store, b"pending", LIMIT)?.is_none());
    domains.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "Keep the original native snapshot failures."
)]
async fn raft_receive_retries_and_reopens_a_snapshot_beyond_scratch() -> FixtureResult<()> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
    let directory = kasumi_store::test_utils::private_tempdir()?;
    let scratch = kasumi_store::ScratchDisk::isolated_fixture(
        directory.path(),
        1 << 20,
        kasumi_store::test_utils::TestDiskMemory::new(256 << 20, 4096),
    );
    let provider = || Arc::new(LocalKeyProvider::new([241; 32]));
    let disk = FaultBackend::new();
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        new_fault_store(disk.clone(), scratch.clone()).await?,
        provider(),
    )
    .await?;
    let payload: Vec<_> = (0..SNAPSHOT_CHUNK_BYTES + 73_231)
        .map(|i| (i % 251) as u8)
        .collect();
    let (_directory, reference) = fixture();
    let meta = envelope(payload.clone(), reference).meta;
    let wire = deployed_envelope(&meta, &payload);
    assert!(wire.len() as u64 > 4 * scratch.snapshot().max_bytes);
    let split = SNAPSHOT_CHUNK_BYTES + 123;
    let retry = SNAPSHOT_CHUNK_BYTES - 8192;

    // A committed prefix is private. Neither closing a transfer nor a
    // crash makes it a selected snapshot. Conflicting retry bytes fail.
    let owner = crate::SnapshotBufferOwner::fixture();
    let mut machine = StateMachine::open(
        domains.clone(),
        Arc::new(BytesBackend::default()),
        owner.clone(),
    )
    .await?;
    let mut interrupted = machine.begin_receiving_snapshot().await?;
    assert!(interrupted.seek(SeekFrom::Start(1)).await.is_err());
    interrupted.write_all(&wire[..split]).await?;
    interrupted.seek(SeekFrom::Start(retry as u64)).await?;
    let mut mismatch = wire[retry..split].to_vec();
    mismatch[0] ^= 1;
    assert!(interrupted.write_all(&mismatch).await.is_err());
    assert!(interrupted.shutdown().await.is_err());
    drop(interrupted);
    drop(machine);
    assert!(owner.drain().await.is_err());
    assert!(load_manifest(domains.application(), b"current", LIMIT)?.is_none());
    assert!(load_snapshot_coverage(domains.custody().store())?.is_none());
    domains.shutdown().await?;
    drop(domains);
    let disk = disk.crash();
    let domains = kasumi_store::test_utils::open_existing_custody_fixture(
        existing_fault_store(disk.clone(), scratch.clone()).await?,
        provider(),
    )
    .await?;
    let owner = crate::SnapshotBufferOwner::fixture();
    let backend = Arc::new(BytesBackend::default());
    let mut machine = StateMachine::open(domains.clone(), backend.clone(), owner.clone()).await?;
    assert!(machine.get_current_snapshot().await?.is_none());
    assert!(backend.0.lock().unwrap().is_empty());
    // A cancelled higher slot must release its prefix without reuse.
    let lower = machine.begin_receiving_snapshot().await?;
    let mut abandoned = machine.begin_receiving_snapshot().await?;
    abandoned.write_all(&wire[..split]).await?;
    let marker = b"receive/\x01";
    let private = load_manifest(domains.application(), marker, LIMIT)?
        .context("expected committed private prefix")?;
    drop(abandoned);
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while load_manifest(domains.application(), marker, LIMIT)
            .unwrap()
            .is_some()
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await?;
    assert!(
        domains
            .application()
            .get(SNAPSHOT, &chunk_key(&private, 0))?
            .is_none()
    );
    drop(lower);

    let mut transfer = machine.begin_receiving_snapshot().await?;
    transfer.write_all(&wire[..split]).await?;
    transfer.seek(SeekFrom::Start(retry as u64)).await?;
    // The first retried write straddles persisted chunks, an in-memory
    // tail, and bytes never observed before.
    transfer.write_all(&wire[retry..]).await?;
    assert_eq!(transfer.len(), wire.len() as u64);
    transfer.shutdown().await?;
    assert!(load_manifest(domains.application(), b"current", LIMIT)?.is_none());
    assert_eq!(scratch.snapshot().charged_bytes, 0);
    machine.install_snapshot(&meta, transfer).await?;
    assert_eq!(*backend.0.lock().unwrap(), payload);
    assert_eq!(scratch.snapshot().charged_bytes, 0);

    // Reject valid wire bytes offered under the wrong identity after
    // finish, before adoption. Keep the previous generation intact.
    let installed = load_manifest(domains.application(), b"current", LIMIT)?.unwrap();
    let mut wrong = meta.clone();
    wrong.snapshot_id.push_str("-wrong");
    let mut rejected = machine.begin_receiving_snapshot().await?;
    rejected.write_all(&wire).await?;
    rejected.shutdown().await?;
    assert!(machine.install_snapshot(&wrong, rejected).await.is_err());
    assert!(machine.failed());
    assert!(load_manifest(domains.application(), b"current", LIMIT)?.as_ref() == Some(&installed));
    for slot in 0..crate::SNAPSHOT_BUFFER_SLOTS {
        let mut key = *b"receive/\0";
        key[8] = slot as u8;
        assert!(load_manifest(domains.application(), &key, LIMIT)?.is_none());
    }
    drop(machine);
    owner.drain().await?;
    domains.shutdown().await?;
    drop(domains);

    let domains = kasumi_store::test_utils::open_existing_custody_fixture(
        existing_fault_store(disk.crash(), scratch.clone()).await?,
        provider(),
    )
    .await?;
    let owner = crate::SnapshotBufferOwner::fixture();
    let backend = Arc::new(BytesBackend::default());
    let mut machine = StateMachine::open(domains.clone(), backend.clone(), owner.clone()).await?;
    assert_eq!(*backend.0.lock().unwrap(), payload);
    let mut current = machine
        .get_current_snapshot()
        .await?
        .context("installed snapshot absent")?;
    assert_eq!(current.meta, meta);
    let mut actual = Vec::new();
    current.snapshot.read_to_end(&mut actual).await?;
    assert_eq!(actual, wire);
    drop(current);
    drop(machine);
    owner.drain().await?;
    domains.shutdown().await?;
    assert_eq!(scratch.snapshot().charged_bytes, 0);
    Ok(())
}
