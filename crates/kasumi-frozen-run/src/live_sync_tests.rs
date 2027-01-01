//! Writer options: interval durability, with commits that do not wait for
//! the device and a thread that makes them durable; recovery that keeps the
//! longest valid prefix of a damaged WAL; and a writer's point-read cache.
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
        ..LiveOptions::default()
    }
}

fn valid_prefix(options: LiveOptions) -> LiveOptions {
    LiveOptions {
        recovery: Recovery::ValidPrefix,
        ..options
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
fn valid_prefix_recovery_keeps_the_valid_prefix_of_a_damaged_wal_and_strict_recovery_refuses() {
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
            "{name}: strict recovery opened"
        );
        // Writing with interval durability does not imply discarding.
        assert!(LiveDb::open_with(dir.path(), interval(1000)).is_err());
        assert_eq!(
            fs::read(&wal).unwrap(),
            bytes,
            "{name}: a refused open changed the WAL"
        );
        let mut db = LiveDb::open_with(dir.path(), valid_prefix(interval(1000))).unwrap();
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
    let db = LiveDb::open_with(dir.path(), valid_prefix(LiveOptions::default())).unwrap();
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
            ..LiveOptions::default()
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

#[test]
fn a_writer_point_read_cache_returns_what_the_levels_return_across_flushes() {
    let dir = tempdir().unwrap();
    let path = dir.path();
    let value = |n: u32, round: u32| vec![(n ^ round) as u8; 200 + (n % 7) as usize * 300];
    let mut plain = LiveDb::create_with_buffer(path.join("plain"), LIVE_CHECKPOINT_BYTES).unwrap();
    let mut cached = LiveDb::create_with_options(
        path.join("cached"),
        LIVE_CHECKPOINT_BYTES,
        BlockCodec::Lz4,
        LiveOptions {
            cache_bytes: 1 << 20,
            ..LiveOptions::default()
        },
    )
    .unwrap();
    let mut rng = 0x2545_f491_u32;
    for round in 0..4u32 {
        for db in [&mut plain, &mut cached] {
            for n in 0..1500u32 {
                let (key, owned) = (n.to_be_bytes(), value(n, round));
                let op = if (n + round) % 11 == 0 {
                    WalOp::Delete(&key)
                } else {
                    WalOp::Put(&key, &owned)
                };
                db.commit(&[op]).unwrap();
            }
            if round == 2 {
                db.checkpoint().unwrap();
            }
        }
        assert!(cached.stats().checkpoints > 0);
        for _ in 0..3000 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            let key = (rng % 1600).to_be_bytes();
            assert_eq!(cached.get(&key).unwrap(), plain.get(&key).unwrap());
        }
        assert!(cached.cache_bytes() > 0 && cached.cache_bytes() <= 1 << 20);
    }
    // Once their blocks are cached, reads of the levels read no file.
    cached.checkpoint().unwrap();
    for n in 0..64u32 {
        cached.get(&n.to_be_bytes()).unwrap();
    }
    let warm = crate::read::BLOCK_READS.with(Cell::get);
    for n in 0..64u32 {
        assert_eq!(
            cached.get(&n.to_be_bytes()).unwrap(),
            plain.get(&n.to_be_bytes()).unwrap()
        );
    }
    let plain_reads = crate::read::BLOCK_READS.with(Cell::get);
    for n in 0..64u32 {
        cached.get(&n.to_be_bytes()).unwrap();
    }
    assert_eq!(crate::read::BLOCK_READS.with(Cell::get), plain_reads);
    assert!(plain_reads >= warm);
}

#[test]
fn a_checkpoint_that_fails_with_a_warm_cache_leaves_exactly_the_acknowledged_state() {
    // Before the manifest rename (the level file name is taken) and after the
    // level splice, when the replaced WAL cannot be removed. Either way the
    // fenced handle refuses reads, and a reopen, with or without a cache,
    // returns every acknowledged commit and nothing older.
    for cut in ["before rename", "after rename", "after splice"] {
        let dir = tempdir().unwrap();
        let options = LiveOptions {
            cache_bytes: 4 << 20,
            ..LiveOptions::default()
        };
        let mut db = LiveDb::create_with_options(
            dir.path(),
            LIVE_CHECKPOINT_BYTES,
            BlockCodec::Lz4,
            options,
        )
        .unwrap();
        let mut model = std::collections::BTreeMap::new();
        let value = |n: u32, round: u32| vec![(n * 7 + round) as u8; 300 + (n % 5) as usize * 200];
        for n in 0..1200u32 {
            let (key, owned) = (n.to_be_bytes(), value(n, 0));
            db.commit(&[WalOp::Put(&key, &owned)]).unwrap();
            model.insert(key.to_vec(), owned);
        }
        db.checkpoint().unwrap();
        // Warm the cache on the published level.
        for n in 0..1200u32 {
            assert_eq!(
                db.get(&n.to_be_bytes()).unwrap().as_deref(),
                Some(&value(n, 0)[..])
            );
        }
        // Warm: reading every key again reads no block from its file.
        let reads = crate::read::BLOCK_READS.with(Cell::get);
        for n in 0..1200u32 {
            db.get(&n.to_be_bytes()).unwrap();
        }
        assert_eq!(
            crate::read::BLOCK_READS.with(Cell::get),
            reads,
            "the cache is cold"
        );
        // Overwrite and delete rows the cache holds, then fail a checkpoint.
        for n in (0..1200u32).step_by(3) {
            let key = n.to_be_bytes();
            if n % 2 == 0 {
                db.commit(&[WalOp::Delete(&key)]).unwrap();
                model.remove(&key[..]);
            } else {
                let owned = value(n, 1);
                db.commit(&[WalOp::Put(&key, &owned)]).unwrap();
                model.insert(key.to_vec(), owned);
            }
        }
        let acknowledged = db.sequence();
        if cut == "after splice" {
            crate::live_files::FAIL_NEXT_REMOVE.set(true);
        } else if cut == "after rename" {
            crate::live_files::FAIL_AFTER_RENAME.set(true);
        } else {
            for tier in 0..4 {
                let name = crate::live_files::Files::name(
                    &db.head.id,
                    &format!("run-{}-{tier}", db.sequence()),
                );
                fs::File::create(dir.path().join(name)).unwrap();
            }
        }
        assert!(db.checkpoint().is_err(), "{cut}");
        assert!(
            !crate::live_files::FAIL_NEXT_REMOVE.get()
                && !crate::live_files::FAIL_AFTER_RENAME.get()
        );
        assert!(
            db.get(&0u32.to_be_bytes()).is_err(),
            "a fenced writer served a read"
        );
        assert!(db.get_ref(&[0; crate::MAX_KEY + 1]).is_err());
        drop(db);
        for options in [LiveOptions::default(), options] {
            let mut reopened = LiveDb::open_with(dir.path(), options).unwrap();
            assert_eq!(reopened.sequence(), acknowledged, "{cut}");
            for n in 0..1200u32 {
                let key = n.to_be_bytes();
                assert_eq!(
                    reopened.get(&key).unwrap().as_deref(),
                    model.get(&key[..]).map(Vec::as_slice),
                    "{cut}, key {n}"
                );
            }
        }
    }
}

#[test]
fn a_warm_base_survives_automatic_flushes_but_newer_writes_win() {
    let dir = tempdir().unwrap();
    let mut db = LiveDb::create_with_options(
        dir.path(),
        LIVE_CHECKPOINT_BYTES,
        BlockCodec::Lz4,
        LiveOptions {
            cache_bytes: 1 << 20,
            ..LiveOptions::default()
        },
    )
    .unwrap();
    let keys: &[&[u8]] = &[b"\0", b"delete", b"empty", b"value"];
    db.load_sorted_with_filter(
        keys.iter().map(|k| Ok((k.to_vec(), b"base".to_vec()))),
        keys.len() as u64,
    )
    .unwrap();
    for key in keys {
        assert_eq!(db.get_ref(key).unwrap(), Some(b"base".as_slice()));
    }
    let padding = vec![7; LIVE_CHECKPOINT_BYTES as usize];
    for round in 1..=8u8 {
        // Alternate a delete with a resurrection. Check both the unflushed
        // delta and the published replacement, including equal-length splices.
        let deleted = round % 2 == 1;
        db.commit(&[
            if deleted {
                WalOp::Delete(b"delete")
            } else {
                WalOp::Put(b"delete", b"back")
            },
            WalOp::Put(b"empty", b""),
            WalOp::Put(b"value", &[round]),
        ])
        .unwrap();
        for flush in [false, true] {
            if flush {
                db.commit(&[WalOp::Put(b"z", &padding)]).unwrap();
                assert_eq!(db.stats().base_sequence, db.sequence());
                let reads = crate::read::BLOCK_READS.with(Cell::get);
                assert_eq!(db.get_ref(b"\0").unwrap(), Some(b"base".as_slice()));
                assert_eq!(crate::read::BLOCK_READS.with(Cell::get), reads);
            }
            assert_eq!(
                db.get_ref(b"delete").unwrap(),
                (!deleted).then_some(b"back".as_slice())
            );
            assert_eq!(db.get_ref(b"empty").unwrap(), Some(b"".as_slice()));
            assert_eq!(db.get_ref(b"value").unwrap(), Some(&[round][..]));
            assert_eq!(db.get_ref(b"absent").unwrap(), None);
            assert!(db.cache_bytes() <= 1 << 20);
        }
    }
    db.checkpoint().unwrap();
    let reads = crate::read::BLOCK_READS.with(Cell::get);
    assert_eq!(db.get_ref(b"\0").unwrap(), Some(b"base".as_slice()));
    assert!(crate::read::BLOCK_READS.with(Cell::get) > reads);
    assert_eq!(db.get_ref(b"value").unwrap(), Some(&[8][..]));
}

/// cargo test --release -p kasumi-frozen-run --lib bench_warm_base_flush -- --ignored --nocapture
#[test]
#[ignore = "paired writer cache timings with durable automatic flushes"]
fn bench_warm_base_flush() {
    const ROWS: u32 = 1 << 17;
    const CACHE: usize = 64 << 20;
    fn value(n: u32) -> [u8; 256] {
        let mut state = u64::from(n) + 1;
        let mut bytes = [0; 256];
        for word in bytes.chunks_exact_mut(8) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            word.copy_from_slice(&state.to_le_bytes());
        }
        bytes
    }
    fn cpu_ns() -> u64 {
        let mut t = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: the out-pointer is valid for the call.
        assert_eq!(
            unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) },
            0
        );
        t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
    }
    let dir = tempdir().unwrap();
    let hot: Vec<_> = (0..4096u32)
        .map(|i| {
            let n = i.wrapping_mul(0x9e37_79b1) % ROWS;
            (n.to_be_bytes(), value(n))
        })
        .collect();
    let read = |db: &mut LiveDb| {
        for (key, expected) in &hot {
            assert_eq!(db.get_ref(key).unwrap(), Some(expected.as_slice()));
        }
    };
    let mut writers = ["reset", "retain"].map(|name| {
        let mut db = LiveDb::create_with_options(
            dir.path().join(name),
            LIVE_CHECKPOINT_BYTES,
            BlockCodec::Lz4,
            LiveOptions {
                cache_bytes: CACHE,
                ..LiveOptions::default()
            },
        )
        .unwrap();
        db.load_sorted((0..ROWS).map(|n| Ok((n.to_be_bytes().to_vec(), value(n).to_vec()))))
            .unwrap();
        read(&mut db);
        (name, db)
    });
    let keys: Vec<_> = (ROWS..ROWS + 1024).map(u32::to_be_bytes).collect();
    eprintln!(
        "mode round flush_wall_ns flush_cpu_ns reads_wall_ns reads_cpu_ns block_reads charged_bytes"
    );
    for round in 1..=32u8 {
        let changed = [round; 256];
        let batch: Vec<_> = keys.iter().map(|key| WalOp::Put(key, &changed)).collect();
        // Balance first/second position for both prepends and binary carries.
        if round % 2 == 1 {
            writers.reverse();
        }
        for (name, db) in &mut writers {
            let start = Instant::now();
            let cpu = cpu_ns();
            if *name == "reset" {
                // Nothing reads the cache before this commit publishes, so
                // this leaves it as empty as clearing it on publication.
                db.cache.reset(db.levels.len());
            }
            let seq = db.commit(&batch).unwrap();
            let flush_cpu = cpu_ns() - cpu;
            let flush_wall = start.elapsed().as_nanos();
            assert_eq!(seq, 1 + u64::from(round));
            assert_eq!(db.stats().base_sequence, seq);
            let before = crate::read::BLOCK_READS.with(Cell::get);
            let start = Instant::now();
            let cpu = cpu_ns();
            read(db);
            let reads_cpu = cpu_ns() - cpu;
            let reads_wall = start.elapsed().as_nanos();
            let blocks = crate::read::BLOCK_READS.with(Cell::get) - before;
            assert_eq!(blocks == 0, *name == "retain");
            // Warm the new tier outside the timer, exercising retirement too.
            for key in keys.iter().step_by(64) {
                assert_eq!(db.get_ref(key).unwrap(), Some(changed.as_slice()));
            }
            assert!(db.cache_bytes() <= CACHE);
            eprintln!(
                "{name} {round} {flush_wall} {flush_cpu} {reads_wall} {reads_cpu} {blocks} {}",
                db.cache_bytes()
            );
        }
    }
}
