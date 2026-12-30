use super::*;
use kasumi_store::test_utils::TestDiskMemory;

const LIMIT: u64 = 32 << 20;
const FIRST: &[u8] = b"receive/\0";
const SECOND: &[u8] = b"receive/\x01";
const WIDTH: usize = SNAPSHOT_CHUNK_BYTES;

fn receiver(target: &Arc<TenantStorageSet>, slot: usize) -> Result<receive::Receiver> {
    receive::Receiver::new(StorageHandle::new(target.clone(), None), slot, LIMIT)
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "Preserve typed native failure custody."
)]
async fn receiving_retries_and_adopts_the_authenticated_private_chunks() -> FixtureResult<()> {
    let reference = kasumi_store::test_utils::private_tempdir()?;
    let disk =
        kasumi_store::ScratchDisk::fixture(reference.path(), TestDiskMemory::new(256 << 20, 4096));
    let payload: Vec<_> = (0..WIDTH + 1729).map(|i| (i % 251) as u8).collect();
    let original = envelope(payload.clone(), disk);
    let bytes = original.encode(LIMIT)?.read_bounded(LIMIT as usize)?;
    let dir = kasumi_store::test_utils::private_tempdir()?;
    let memory = TestDiskMemory::new(256 << 20, 4096);
    let scratch = kasumi_store::ScratchDisk::isolated_fixture(dir.path(), 1 << 20, memory.clone());
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        new_fault_store(FaultBackend::new(), scratch.clone()).await?,
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let store = domains.application();
    assert!(receiver(&domains, crate::SNAPSHOT_BUFFER_SLOTS).is_err());
    let mut rpc = receiver(&domains, 0)?;
    assert!(rpc.write_at(1, b"gap").is_err());
    let baseline = memory.snapshot().used_bytes;
    rpc.write_at(0, &bytes[..73])?;
    assert!(memory.snapshot().used_bytes >= baseline + WIDTH as u64);
    assert!(load_manifest(store, FIRST, LIMIT)?.is_none());
    rpc.write_at(73, &bytes[73..WIDTH + 200])?;
    let prefix = load_manifest(store, FIRST, LIMIT)?.context("missing prefix")?;
    assert_eq!(prefix.bytes, WIDTH as u64);
    assert_eq!(prefix.sha256, sha256(&bytes[..WIDTH]));
    assert!(load_manifest(store, b"pending", LIMIT)?.is_none());
    assert!(load_manifest(store, b"current", LIMIT)?.is_none());

    let offset = WIDTH - 53;
    let mut mismatch = bytes[offset..].to_vec();
    mismatch[81] ^= 1;
    assert!(rpc.write_at(offset as u64, &mismatch).is_err());
    mismatch[0] ^= 1;
    assert!(rpc.write_at(offset as u64, &mismatch).is_err());
    let mut sample = [0; 512];
    assert_eq!(rpc.read_at(offset as u64, &mut sample)?, 253);
    assert_eq!(sample[..253], bytes[offset..WIDTH + 200]);
    rpc.write_at(offset as u64, &bytes[offset..])?;
    rpc.write_at(offset as u64, &bytes[offset..])?;
    assert_eq!(rpc.read_at(offset as u64, &mut sample)?, sample.len());
    assert_eq!(sample, bytes[offset..offset + sample.len()]);

    let cleanup = rpc.cleanup_token();
    let (snapshot, sealed) = rpc.finish(&domains)?;
    assert_eq!(snapshot.meta, original.meta);
    assert_eq!(snapshot.backend.read_bounded(payload.len())?, payload);
    assert_eq!(scratch.snapshot().charged_bytes, 0);
    let complete = load_manifest(store, FIRST, LIMIT)?.context("missing sealed marker")?;
    assert_eq!(complete.sha256, sha256(&bytes));
    assert_eq!(complete.id, prefix.id);
    let pending = sealed.stage(&domains, &snapshot)?;
    cleanup.abandon()?;
    assert!(load_manifest(store, FIRST, LIMIT)?.is_none());
    assert!(load_manifest(store, b"pending", LIMIT)?.as_ref() == Some(&complete));
    assert!(load_manifest(store, b"current", LIMIT)?.is_none());
    publish_snapshot(&domains, pending, &snapshot, None)?;
    snapshot.backend.close()?;
    assert!(load_manifest(store, b"current", LIMIT)?.as_ref() == Some(&complete));
    let selected =
        original_snapshot::load(&domains, LIMIT)?.context("missing selected snapshot")?;
    assert_eq!(selected.backend, original.backend);
    selected.backend.close()?;
    assert_eq!(scratch.snapshot().charged_bytes, 0);

    // A malformed cleanup cursor can never delete the selected generation.
    store.write_batch(&[put(SNAPSHOT, FIRST, serde_json::to_vec(&complete)?)])?;
    assert!(receive::recover(&domains, LIMIT).is_err());
    assert!(receiver(&domains, 0)?.write_at(0, b"new").is_err());
    assert!(store.get(SNAPSHOT, &chunk_key(&complete, 0))?.is_some());
    domains.shutdown().await.unwrap();
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "Preserve typed native failure custody."
)]
async fn receiving_abandonment_is_private_across_reuse_corruption_and_restart() -> FixtureResult<()>
{
    let dir = kasumi_store::test_utils::private_tempdir()?;
    let scratch =
        kasumi_store::ScratchDisk::fixture(dir.path(), TestDiskMemory::new(256 << 20, 4096));
    let disk = FaultBackend::new();
    let provider = || Arc::new(LocalKeyProvider::new([241; 32]));
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        new_fault_store(disk.clone(), scratch.clone()).await?,
        provider(),
    )
    .await?;
    let store = domains.application();
    let original = envelope(vec![44; WIDTH], scratch.clone());
    let bytes = original.encode(LIMIT)?.read_bounded(LIMIT as usize)?;
    let mut one = receiver(&domains, 0)?;
    one.write_at(0, &bytes)?;
    let first = load_manifest(store, FIRST, LIMIT)?.unwrap();
    let stale = one.cleanup_token();
    drop(one);
    let mut two = receiver(&domains, 1)?;
    two.write_at(0, &bytes)?;
    let second = load_manifest(store, SECOND, LIMIT)?.unwrap();
    assert_ne!(first.id, second.id);
    let mut reuse = receiver(&domains, 0)?;
    reuse.write_at(0, &bytes)?;
    assert!(store.get(SNAPSHOT, &chunk_key(&first, 0))?.is_none());
    assert!(load_manifest(store, SECOND, LIMIT)?.as_ref() == Some(&second));
    let next = load_manifest(store, FIRST, LIMIT)?.unwrap();
    stale.abandon()?;
    assert!(load_manifest(store, FIRST, LIMIT)?.as_ref() == Some(&next));
    let mut corrupt = bytes[..WIDTH].to_vec();
    corrupt[WIDTH - 1] ^= 1;
    store.write_batch(&[put(SNAPSHOT, &chunk_key(&next, 0), corrupt)])?;
    assert!(reuse.finish(&domains).is_err());
    let rejected = two.cleanup_token();
    let (mut snapshot, sealed) = two.finish(&domains)?;
    snapshot.meta.snapshot_id = uuid::Uuid::new_v4().to_string();
    assert!(sealed.stage(&domains, &snapshot).is_err());
    snapshot.backend.close()?;
    rejected.abandon()?;
    assert!(load_manifest(store, SECOND, LIMIT)?.is_none());
    assert!(store.get(SNAPSHOT, &chunk_key(&second, 0))?.is_none());
    assert!(load_manifest(store, b"pending", LIMIT)?.is_none());
    assert!(load_manifest(store, b"current", LIMIT)?.is_none());
    // Crash after the private-to-pending move, while an independent
    // abandoned slot is still private. Both must be reclaimable on open.
    let mut pending = receiver(&domains, 2)?;
    pending.write_at(0, &bytes)?;
    let (snapshot, sealed) = pending.finish(&domains)?;
    let _staged = sealed.stage(&domains, &snapshot)?;
    snapshot.backend.close()?;
    assert!(load_manifest(store, b"pending", LIMIT)?.is_some());
    assert!(load_manifest(store, b"receive/\x02", LIMIT)?.is_none());
    let crashed = disk.crash();
    domains.shutdown().await.unwrap();
    drop(domains);

    let reopened = kasumi_store::test_utils::open_existing_custody_fixture(
        existing_fault_store(crashed, scratch.clone()).await?,
        provider(),
    )
    .await?;
    let owner = SnapshotBufferOwner::fixture();
    let machine = StateMachine::open(
        reopened.clone(),
        Arc::new(BytesBackend::default()),
        owner.clone(),
    )
    .await?;
    assert!(reopened.application().scan(SNAPSHOT)?.is_empty());
    drop(machine);
    owner.drain().await?;
    reopened.shutdown().await.unwrap();
    Ok(())
}

#[tokio::test]
#[allow(
    clippy::result_large_err,
    reason = "Preserve typed native failure custody."
)]
async fn receiving_abandon_handles_high_slot_and_ambiguous_commit() -> FixtureResult<()> {
    let dir = kasumi_store::test_utils::private_tempdir()?;
    let scratch =
        kasumi_store::ScratchDisk::fixture(dir.path(), TestDiskMemory::new(256 << 20, 4096));
    let disk = FaultBackend::new();
    let clock = Arc::new(ManualClock::new());
    let store = TenantStore::initialize_catalog_fixture_with_clock(
        NodeStore::create_with_backend(
            disk.clone(),
            kasumi_store::test_utils::storage_admission(),
            scratch,
        )
        .expect("receiver fixture opens"),
        "incoming".into(),
        Arc::new(LocalKeyProvider::new([7; 32])),
        clock.clone(),
    )
    .await?;
    let domains = kasumi_store::test_utils::initialize_custody_fixture(
        store.clone(),
        Arc::new(LocalKeyProvider::new([241; 32])),
    )
    .await?;
    let slot = crate::SNAPSHOT_BUFFER_SLOTS - 1;
    let mut rpc = receiver(&domains, slot)?;
    let chunk = vec![11; WIDTH];
    rpc.write_at(0, &chunk)?;
    // The second commit is durable but its acknowledgement was lost.
    disk.advance_clock_on_next_sync(clock, kasumi_store::MAX_KEY_LEASE);
    let error = rpc.write_at(WIDTH as u64, &chunk).unwrap_err();
    assert!(error.to_string().contains("outcome unknown"));
    store.refresh_lease().await?;
    let mut key = *b"receive/\0";
    key[8] = slot as u8;
    let manifest = load_manifest(&store, &key, LIMIT)?.unwrap();
    assert_eq!(manifest.chunks, 2);
    rpc.abandon()?;
    assert!(store.scan(SNAPSHOT)?.is_empty());

    // A previously memory-only tail may be committed by finish before
    // decoding fails. The pre-finish token must cover that prefix too.
    let mut malformed = receiver(&domains, slot)?;
    malformed.write_at(0, b"not a snapshot")?;
    let cleanup = malformed.cleanup_token();
    assert!(malformed.finish(&domains).is_err());
    assert!(load_manifest(&store, &key, LIMIT)?.is_some());
    cleanup.abandon()?;
    assert!(store.scan(SNAPSHOT)?.is_empty());
    domains.shutdown().await?;
    Ok(())
}
