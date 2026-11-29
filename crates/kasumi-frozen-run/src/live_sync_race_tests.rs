use super::*;
use crate::{BlockCodec, Durability, LIVE_CHECKPOINT_BYTES, LiveDb, LiveOptions, WalOp};
use std::{
    cell::Cell,
    os::unix::fs::MetadataExt,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};
use tempfile::tempdir;

// The foreground write has reached the WAL but has not been acknowledged.
thread_local! {
    static AFTER_WRITE: Cell<Option<Box<dyn FnOnce()>>> = const { Cell::new(None) };
}

pub(super) fn after_write() {
    if let Some(hook) = AFTER_WRITE.take() {
        hook();
    }
}

const TIMEOUT: Duration = Duration::from_secs(20);

// Pause the next device sync after it captures its WAL descriptor and sequence.
fn gate_sync(shared: &Shared) -> (Receiver<u64>, Sender<io::Result<()>>) {
    let (arrived, arrival) = channel();
    let (resume, resumed) = channel();
    shared.lock().next_sync = Some(Box::new(move |file| {
        arrived.send(file.metadata()?.ino()).unwrap();
        resumed.recv_timeout(TIMEOUT).unwrap()?;
        sync_durable(file)
    }));
    (arrival, resume)
}

#[test]
fn sync_failure_freezes_watermark_and_rejects_inflight_ack() {
    for operation in ["commit", "group", "checkpoint"] {
        let dir = tempdir().unwrap();
        let mut db = LiveDb::create_with_options(
            dir.path(),
            LIVE_CHECKPOINT_BYTES,
            BlockCodec::Lz4,
            LiveOptions {
                durability: Durability::Interval(Duration::from_millis(1)),
                ..LiveOptions::default()
            },
        )
        .unwrap();
        db.commit(&[WalOp::Put(b"confirmed", b"yes")]).unwrap();
        assert_eq!(db.sync().unwrap(), 1);
        let shared = db.syncer.as_ref().unwrap().shared.clone();
        let (worker_entered, fail_worker) = gate_sync(&shared);
        db.commit(&[WalOp::Put(b"pending", b"yes")]).unwrap();
        worker_entered.recv_timeout(TIMEOUT).unwrap();

        // Queue an explicit barrier behind the worker's device call. Release
        // the worker only after the foreground operation records its write.
        let barrier = shared.clone();
        let (starting, started) = channel();
        let explicit = thread::spawn(move || {
            starting.send(()).unwrap();
            barrier.sync()
        });
        started.recv_timeout(TIMEOUT).unwrap();
        AFTER_WRITE.set(Some(Box::new(move || {
            fail_worker
                .send(Err(io::Error::from_raw_os_error(libc::EIO)))
                .unwrap();
            assert!(explicit.join().unwrap().is_err());
        })));

        let result = match operation {
            "commit" => db.commit(&[WalOp::Put(b"a", b"v")]).map(|_| ()),
            "group" => db
                .commit_group(&[&[], &[WalOp::Put(b"a", b"v")]])
                .map(|_| ()),
            _ => db.checkpoint(),
        };
        assert!(result.is_err(), "{operation} acknowledged after EIO");
        assert_eq!(db.durable_sequence(), 1);
        let syncs = shared.lock().syncs;
        assert!(db.get(b"confirmed").is_err());
        assert!(db.commit(&[]).is_err());
        assert!(db.sync().is_err());
        drop(db);
        assert!(shared.sync().is_err());
        assert_eq!(shared.lock().durable, 1);
        assert_eq!(shared.lock().syncs, syncs);
        // This test's handle on the worker state still holds the directory.
        drop(shared);
        let mut reopened = LiveDb::open(dir.path()).unwrap();
        assert_eq!(
            reopened.get(b"confirmed").unwrap().as_deref(),
            Some(&b"yes"[..])
        );
    }
}

#[test]
fn rotation_during_sync_preserves_durable_prefix() {
    for append_after_rotation in [false, true] {
        let dir = tempdir().unwrap();
        let mut db = LiveDb::create_with_options(
            dir.path(),
            LIVE_CHECKPOINT_BYTES,
            BlockCodec::Lz4,
            LiveOptions {
                durability: Durability::Interval(MAX_SYNC_INTERVAL),
                ..LiveOptions::default()
            },
        )
        .unwrap();
        db.load_sorted([Ok((b"a".to_vec(), b"base".to_vec()))])
            .unwrap();
        assert_eq!(db.sync().unwrap(), 1);
        let large = vec![0; LIVE_CHECKPOINT_BYTES as usize];
        db.commit(&[WalOp::Put(b"b", &large)]).unwrap();
        assert_eq!((db.stats().base_sequence, db.stats().levels), (2, 2));

        let shared = db.syncer.as_ref().unwrap().shared.clone();
        let (entered, resume) = gate_sync(&shared);
        let first = thread::spawn(move || shared.sync());
        let old_inode = entered.recv_timeout(TIMEOUT).unwrap();
        db.checkpoint().unwrap();
        assert_eq!((db.stats().base_sequence, db.stats().levels), (2, 1));
        let new_inode = db.wal.duplicate().unwrap().metadata().unwrap().ino();
        assert_ne!(old_inode, new_inode);
        let expected = if append_after_rotation {
            db.commit(&[WalOp::Put(b"later", b"v")]).unwrap()
        } else {
            2
        };
        assert_eq!(db.durable_sequence(), 1);
        resume.send(Ok(())).unwrap();
        assert_eq!(first.join().unwrap().unwrap(), 2);
        assert_eq!(db.durable_sequence(), 2);

        // Even at the same sequence the rotated WAL requires a device
        // barrier. Authenticate the descriptor passed to that barrier.
        let shared = &db.syncer.as_ref().unwrap().shared;
        let (entered, resume) = gate_sync(shared);
        resume.send(Ok(())).unwrap();
        assert_eq!(db.sync().unwrap(), expected);
        assert_eq!(entered.recv_timeout(TIMEOUT).unwrap(), new_inode);
        assert_eq!(db.durable_sequence(), expected);
    }
}

#[test]
fn a_fenced_checkpoint_stops_a_finishing_sync_from_advancing_the_watermark() {
    let dir = tempdir().unwrap();
    let mut db = LiveDb::create_with_options(
        dir.path(),
        LIVE_CHECKPOINT_BYTES,
        BlockCodec::Lz4,
        LiveOptions {
            // Long enough that only the explicit barrier below synchronizes.
            durability: Durability::Interval(MAX_SYNC_INTERVAL),
            ..LiveOptions::default()
        },
    )
    .unwrap();
    db.commit(&[WalOp::Put(b"confirmed", b"yes")]).unwrap();
    assert_eq!(db.sync().unwrap(), 1);
    let shared = db.syncer.as_ref().unwrap().shared.clone();
    let (entered, resume) = gate_sync(&shared);
    db.commit(&[WalOp::Put(b"pending", b"yes")]).unwrap();
    let barrier = shared.clone();
    let explicit = thread::spawn(move || barrier.sync());
    entered.recv_timeout(TIMEOUT).unwrap();

    // Take every name the checkpoint's level file could have, so the flush
    // fails after it has fenced the writer while the barrier is in the device.
    for tier in 0..4 {
        let name =
            crate::live_files::Files::name(&db.head.id, &format!("run-{}-{tier}", db.sequence()));
        std::fs::File::create(dir.path().join(name)).unwrap();
    }
    assert!(db.checkpoint().is_err());
    resume.send(Ok(())).unwrap();
    assert!(
        explicit.join().unwrap().is_err(),
        "a synchronization finishing after the fence was counted"
    );
    assert_eq!(db.durable_sequence(), 1);
    assert_eq!(shared.lock().durable, 1);
    assert!(db.sync().is_err());
    assert!(db.commit(&[]).is_err());
    drop(db);
    drop(shared);
    // The frame written before the failure is still there to recover.
    let mut reopened = LiveDb::open(dir.path()).unwrap();
    assert_eq!(
        reopened.get(b"confirmed").unwrap().as_deref(),
        Some(&b"yes"[..])
    );
}

#[test]
fn a_failed_append_stops_a_finishing_sync_and_the_final_sync_on_drop() {
    for group in [false, true] {
        let dir = tempdir().unwrap();
        let mut db = LiveDb::create_with_options(
            dir.path(),
            LIVE_CHECKPOINT_BYTES,
            BlockCodec::Lz4,
            LiveOptions {
                durability: Durability::Interval(MAX_SYNC_INTERVAL),
                ..LiveOptions::default()
            },
        )
        .unwrap();
        db.commit(&[WalOp::Put(b"confirmed", b"yes")]).unwrap();
        assert_eq!(db.sync().unwrap(), 1);
        let shared = db.syncer.as_ref().unwrap().shared.clone();
        let (entered, resume) = gate_sync(&shared);
        // Written but not yet durable; a barrier for it waits in the device.
        db.commit(&[WalOp::Put(b"pending", b"yes")]).unwrap();
        let barrier = shared.clone();
        let explicit = thread::spawn(move || barrier.sync());
        entered.recv_timeout(TIMEOUT).unwrap();

        crate::live_wal::FAIL_NEXT_WRITE.set(true);
        let failed = if group {
            // Two batches: a single one is committed as an ordinary commit.
            db.commit_group(&[&[WalOp::Put(b"a", b"v")], &[WalOp::Put(b"b", b"v")]])
                .map(drop)
        } else {
            db.commit(&[WalOp::Put(b"a", b"v")]).map(drop)
        };
        assert!(failed.is_err(), "group {group}");
        assert!(
            !crate::live_wal::FAIL_NEXT_WRITE.get(),
            "the injected write ran"
        );
        resume.send(Ok(())).unwrap();
        assert!(
            explicit.join().unwrap().is_err(),
            "group {group}: a synchronization finishing after the failed write was counted"
        );
        assert_eq!(db.durable_sequence(), 1);
        let (syncs, device) = (shared.lock().syncs, crate::live_wal::SYNCS.with(Cell::get));
        drop(db);
        assert_eq!(
            (shared.lock().syncs, crate::live_wal::SYNCS.with(Cell::get)),
            (syncs, device),
            "group {group}: drop synchronized after the failure"
        );
        assert_eq!(shared.lock().durable, 1);
        drop(shared);
        let mut reopened = LiveDb::open(dir.path()).unwrap();
        assert_eq!(
            reopened.get(b"confirmed").unwrap().as_deref(),
            Some(&b"yes"[..])
        );
    }
}
