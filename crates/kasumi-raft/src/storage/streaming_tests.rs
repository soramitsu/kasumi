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
fn deployed_envelope(snapshot: &SnapshotEnvelope, payload: &[u8]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let header = format!(
        r#"{{"version":2,"kind":{},"meta":{},"retirement":null,"first_membership":null,"initialization_association":null}}"#,
        serde_json::to_string(&snapshot.kind).unwrap(),
        serde_json::to_string(&snapshot.meta).unwrap(),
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
        let deployed = deployed_envelope(&expected, &body);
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
    StateMachine::open(
        reopened.clone(),
        restored.clone(),
        crate::SnapshotBufferOwner::fixture(),
    )
    .await?;
    assert_eq!(*restored.0.lock().unwrap(), *payload);
    assert_eq!(scratch.snapshot().live_files, 0);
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
    reopened.application().seal();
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
