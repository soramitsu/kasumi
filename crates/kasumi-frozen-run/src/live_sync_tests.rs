//! Interval durability: commits that do not wait for the device, a thread
//! that makes them durable within the interval, and recovery that keeps the
//! longest valid prefix of a WAL written that way.
use super::*;
use crate::live_wal::SYNCS;
use std::{
    cell::Cell,
    fs::{self, OpenOptions},
    io::Write,
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn interval(ms: u64) -> LiveOptions {
    LiveOptions {
        durability: Durability::Interval(Duration::from_millis(ms)),
    }
}

fn wal_path(path: &Path) -> std::path::PathBuf {
    fs::read_dir(path)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|p| p.to_str().unwrap().contains("-wal-"))
        .unwrap()
}

#[test]
fn interval_commits_wait_for_no_device_and_become_durable_within_the_interval() {
    let dir = tempdir().unwrap();
    let mut db = LiveDb::create_with_options(
        dir.path(),
        LIVE_DEFAULT_BUFFER_BYTES,
        BlockCodec::Lz4,
        interval(50),
    )
    .unwrap();
    assert_eq!(
        db.durability(),
        Durability::Interval(Duration::from_millis(50))
    );
    let syncs = SYNCS.with(Cell::get);
    for n in 0..100u32 {
        db.commit(&[WalOp::Put(&n.to_be_bytes(), b"value")])
            .unwrap();
    }
    db.commit_group(&[&[WalOp::Put(b"a", b"1")], &[WalOp::Put(b"b", b"2")]])
        .unwrap();
    assert_eq!(SYNCS.with(Cell::get), syncs, "a commit synchronized");
    assert_eq!(db.sequence(), 102);
    // The background thread synchronizes within the interval.
    let started = Instant::now();
    while db.durable_sequence() < 102 {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "never synchronized"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(db.stats().file_syncs > 1);
    db.commit(&[WalOp::Put(b"c", b"3")]).unwrap();
    assert_eq!(db.sync().unwrap(), 103);
    assert_eq!(db.durable_sequence(), 103);
    drop(db);
    // A clean close leaves a WAL that per-commit recovery accepts.
    let mut db = LiveDb::open(dir.path()).unwrap();
    assert_eq!(db.sequence(), 103);
    assert_eq!(db.get(b"c").unwrap().as_deref(), Some(&b"3"[..]));
    assert_eq!(db.durable_sequence(), 103);
    assert_eq!(db.sync().unwrap(), 103);
}

#[test]
fn interval_flushes_and_checkpoints_keep_every_row_across_reopen() {
    let dir = tempdir().unwrap();
    let mut db = LiveDb::create_with_options(
        dir.path(),
        LIVE_CHECKPOINT_BYTES,
        BlockCodec::Lz4,
        interval(10),
    )
    .unwrap();
    let value = vec![7u8; 4000];
    for n in 0..600u32 {
        db.commit(&[WalOp::Put(&n.to_be_bytes(), &value)]).unwrap();
    }
    assert!(db.stats().checkpoints >= 3);
    db.commit(&[WalOp::Delete(&5u32.to_be_bytes())]).unwrap();
    db.checkpoint().unwrap();
    db.commit(&[WalOp::Put(b"tail", b"t")]).unwrap();
    assert_eq!(db.sync().unwrap(), 602);
    drop(db);
    for options in [LiveOptions::default(), interval(10)] {
        let mut db = LiveDb::open_with(dir.path(), options).unwrap();
        assert_eq!(db.sequence(), 602);
        assert_eq!(db.get(&5u32.to_be_bytes()).unwrap(), None);
        assert_eq!(db.get(&599u32.to_be_bytes()).unwrap(), Some(value.clone()));
        assert_eq!(db.get(b"tail").unwrap().as_deref(), Some(&b"t"[..]));
    }
}

#[test]
fn interval_recovery_keeps_the_valid_prefix_of_a_damaged_wal_and_commit_recovery_refuses() {
    let dir = tempdir().unwrap();
    let mut db = LiveDb::create(dir.path()).unwrap();
    // Where each frame ends.
    let mut ends = vec![db.stats().wal_bytes as usize];
    for n in 0..10u32 {
        db.commit(&[WalOp::Put(&n.to_be_bytes(), &[n as u8; 300])])
            .unwrap();
        ends.push(db.stats().wal_bytes as usize);
    }
    drop(db);
    let wal = wal_path(dir.path());
    let original = fs::read(&wal).unwrap();
    assert_eq!(original.len(), ends[10]);
    // Damage the WAL from frame 8 on in the ways an unsynchronized tail can
    // read after a power loss: zeros, stale bytes, a later frame's bytes, or
    // a frame whose payload did not reach the device.
    let mut torn = original[ends[7]..ends[8]].to_vec();
    let middle = torn.len() / 2;
    torn[middle] ^= 1;
    let damages: [(&str, Vec<u8>); 4] = [
        ("zeros", vec![0; ends[10] - ends[7]]),
        ("stale", vec![0xa5; ends[9] - ends[7] + 17]),
        ("later frame first", original[ends[8]..].to_vec()),
        (
            "damaged payload",
            [torn.as_slice(), &original[ends[8]..]].concat(),
        ),
    ];
    for (name, tail) in damages {
        let mut bytes = original[..ends[7]].to_vec();
        bytes.extend_from_slice(&tail);
        fs::write(&wal, &bytes).unwrap();
        assert!(
            LiveDb::open(dir.path()).is_err(),
            "{name}: commit recovery opened"
        );
        assert_eq!(
            fs::read(&wal).unwrap(),
            bytes,
            "{name}: a refused open changed the WAL"
        );
        let mut db = LiveDb::open_with(dir.path(), interval(1000)).unwrap();
        assert_eq!(db.sequence(), 7, "{name}");
        assert_eq!(db.get(&6u32.to_be_bytes()).unwrap(), Some(vec![6; 300]));
        assert_eq!(db.get(&7u32.to_be_bytes()).unwrap(), None);
        db.commit(&[WalOp::Put(b"after", b"repair")]).unwrap();
        drop(db);
        let mut db = LiveDb::open(dir.path()).unwrap();
        assert_eq!(db.sequence(), 8, "{name}");
        assert_eq!(db.get(b"after").unwrap().as_deref(), Some(&b"repair"[..]));
        drop(db);
        fs::write(&wal, &original).unwrap();
    }
    // A file extended past its last frame without the bytes arriving.
    let mut file = OpenOptions::new().append(true).open(&wal).unwrap();
    file.write_all(&[0; 64]).unwrap();
    drop(file);
    assert!(LiveDb::open(dir.path()).is_err());
    let db = LiveDb::open_with(dir.path(), interval(1000)).unwrap();
    assert_eq!(db.sequence(), 10);
    drop(db);
    assert_eq!(fs::read(&wal).unwrap(), original);
}

#[test]
fn interval_options_are_bounded() {
    let dir = tempdir().unwrap();
    for bad in [
        Duration::ZERO,
        Duration::from_micros(999),
        MAX_SYNC_INTERVAL + Duration::from_millis(1),
    ] {
        let options = LiveOptions {
            durability: Durability::Interval(bad),
        };
        let error = LiveDb::create_with_options(
            dir.path(),
            LIVE_DEFAULT_BUFFER_BYTES,
            BlockCodec::Lz4,
            options,
        )
        .err()
        .unwrap();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        assert!(
            fs::read_dir(dir.path()).unwrap().next().is_none(),
            "a refused create wrote"
        );
    }
}
