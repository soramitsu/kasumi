use super::super::{Files, Head, LIVE_CHECKPOINT_BYTES, LiveDb};
use super::{ReadOnlyLiveDb, ReadOnlyOptions, SequenceBounds};
use crate::{
    WalOp,
    live_levels::node_reads,
    live_wal::{SYNCS, Wal},
    read::BLOCK_READS,
};
use std::{
    cell::Cell,
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    ops::{
        Bound::{self, Excluded, Included, Unbounded},
        RangeBounds,
    },
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};
use tempfile::tempdir;

type Model = BTreeMap<Vec<u8>, Vec<u8>>;
type Batch = Vec<(Vec<u8>, Option<Vec<u8>>)>;

/// A deterministic xorshift generator, so failures reproduce.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Binary keys that include the empty key and both extreme byte values.
fn key(n: u64) -> Vec<u8> {
    match n % 7 {
        0 if n == 0 => Vec::new(),
        0 => vec![0xff; 1 + (n % 3) as usize],
        1 => vec![0, (n >> 8) as u8, n as u8],
        _ => format!("k/{n:05}").into_bytes(),
    }
}

fn random_batch(rng: &mut Rng, keys: u64, value_bytes: u64) -> Batch {
    (0..1 + rng.below(12))
        .map(|_| {
            let k = key(rng.below(keys));
            if rng.below(5) == 0 {
                (k, None)
            } else {
                let len = rng.below(value_bytes) as usize;
                let fill = rng.next() as u8;
                (k, Some(vec![fill; len]))
            }
        })
        .collect()
}

fn commit(db: &mut LiveDb, batch: &Batch) -> u64 {
    let ops: Vec<_> = batch
        .iter()
        .map(|(k, v)| match v {
            Some(v) => WalOp::Put(k, v),
            None => WalOp::Delete(k),
        })
        .collect();
    db.commit(&ops).unwrap()
}

fn apply(model: &mut Model, batch: &Batch) {
    for (k, v) in batch {
        match v {
            Some(v) => model.insert(k.clone(), v.clone()),
            None => model.remove(k),
        };
    }
}

fn rows(db: &mut ReadOnlyLiveDb) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut out = Vec::new();
    db.visit_forward(Unbounded, Unbounded, usize::MAX, |k, v| {
        out.push((k.to_vec(), v.to_vec()));
        Ok(())
    })
    .unwrap();
    out
}

fn writer_rows(db: &mut LiveDb) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut out = Vec::new();
    db.visit_forward(Unbounded, Unbounded, usize::MAX, |k, v| {
        out.push((k.to_vec(), v.to_vec()));
        Ok(())
    })
    .unwrap();
    out
}

fn model_rows(model: &Model) -> Vec<(Vec<u8>, Vec<u8>)> {
    model.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Everything a reader could change under `root`: each entry's type, mode,
/// inode, link count, size, modification and change times, and file bytes.
/// Access times are left out; the mount decides whether reads update them.
type Inventory = BTreeMap<PathBuf, (u32, u64, u64, u64, (i64, i64), (i64, i64), Option<Vec<u8>>)>;

fn inventory(root: &Path) -> Inventory {
    let mut out = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        let meta = fs::symlink_metadata(&path).unwrap();
        let bytes = if meta.is_file() {
            Some(fs::read(&path).unwrap())
        } else {
            if meta.is_dir() {
                for entry in fs::read_dir(&path).unwrap() {
                    pending.push(entry.unwrap().path());
                }
            }
            None
        };
        out.insert(
            path,
            (
                meta.mode(),
                meta.ino(),
                meta.nlink(),
                meta.size(),
                (meta.mtime(), meta.mtime_nsec()),
                (meta.ctime(), meta.ctime_nsec()),
                bytes,
            ),
        );
    }
    out
}

/// Run `read` and require that the tree under `root` did not change at all
/// and that nothing on this thread asked for a file or directory sync.
fn unchanged<T>(root: &Path, read: impl FnOnce() -> T) -> T {
    let before = inventory(root);
    let syncs = SYNCS.with(Cell::get);
    let result = read();
    assert_eq!(SYNCS.with(Cell::get), syncs, "a read-only operation synced");
    assert_eq!(
        inventory(root),
        before,
        "a read-only operation changed files"
    );
    result
}

fn wal_path(dir: &Path) -> PathBuf {
    let mut wal = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().contains("-wal-"));
    let path = wal.next().expect("one WAL");
    assert!(wal.next().is_none());
    path
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

fn through(n: u64) -> ReadOnlyOptions {
    ReadOnlyOptions {
        through_sequence: Some(n),
        ..ReadOnlyOptions::default()
    }
}

#[test]
fn as_of_reads_expose_every_sequence_from_the_checkpoint_to_the_last_frame() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("db");
    let db = LiveDb::create_with_buffer(&path, LIVE_CHECKPOINT_BYTES).unwrap();

    // A fresh database is readable as of zero only.
    drop(db);
    let fresh = unchanged(dir.path(), || {
        let mut fresh = ReadOnlyLiveDb::open_with(&path, through(0)).unwrap();
        assert_eq!(rows(&mut fresh), []);
        let bounds = fresh.sequence_bounds();
        let error = ReadOnlyLiveDb::open_with(&path, through(1)).err().unwrap();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        bounds
    });
    assert_eq!(
        fresh,
        SequenceBounds {
            checkpoint: 0,
            last: 0
        }
    );

    let mut db = LiveDb::open(&path).unwrap();
    let mut rng = Rng(0x5eed_0fa5);
    let mut log: Vec<Batch> = Vec::new();
    for n in 0..150 {
        let batch = if n % 37 == 36 {
            // An empty batch still takes a sequence.
            Vec::new()
        } else {
            random_batch(&mut rng, 300, 6000)
        };
        assert_eq!(commit(&mut db, &batch), n + 1);
        log.push(batch);
        if n == 60 {
            db.checkpoint().unwrap();
        }
    }
    // Leave several frames after the last automatic flush.
    while db.stats().sequence < db.stats().base_sequence + 5 {
        let batch = vec![(b"tail".to_vec(), Some(vec![log.len() as u8]))];
        commit(&mut db, &batch);
        log.push(batch);
    }
    let stats = db.stats();
    // Automatic flushes and the explicit checkpoint both moved the base.
    assert!(stats.checkpoints > 2, "{stats:?}");
    assert!(stats.base_sequence > 61, "{stats:?}");
    let expected = SequenceBounds {
        checkpoint: stats.base_sequence,
        last: stats.sequence,
    };
    drop(db);

    unchanged(dir.path(), || {
        let latest = ReadOnlyLiveDb::open(&path).unwrap();
        assert_eq!(latest.sequence_bounds(), expected);
        assert_eq!(latest.sequence(), expected.last);
        let mut model = Model::new();
        for (index, batch) in log.iter().enumerate() {
            apply(&mut model, batch);
            let sequence = index as u64 + 1;
            if sequence < expected.checkpoint {
                continue;
            }
            let mut view = ReadOnlyLiveDb::open_with(&path, through(sequence)).unwrap();
            assert_eq!(view.sequence(), sequence);
            assert_eq!(view.sequence_bounds(), expected);
            assert_eq!(rows(&mut view), model_rows(&model), "as of {sequence}");
            for n in (0..300).step_by(17) {
                assert_eq!(view.get(&key(n)).unwrap().as_ref(), model.get(&key(n)));
            }
        }

        for (wanted, side) in [
            (expected.checkpoint - 1, "below the checkpoint sequence"),
            (0, "below the checkpoint sequence"),
            (expected.last + 1, "beyond the last complete WAL sequence"),
            (u64::MAX, "beyond the last complete WAL sequence"),
        ] {
            let error = ReadOnlyLiveDb::open_with(&path, through(wanted))
                .err()
                .unwrap();
            assert_eq!(error.kind(), ErrorKind::InvalidInput);
            assert_eq!(
                error.to_string(),
                format!(
                    "through_sequence {wanted} is {side}; this database can be read as of {} through {}",
                    expected.checkpoint, expected.last
                )
            );
        }
    });

    // The writer recovers exactly the state the latest read-only view had.
    let mut model = Model::new();
    log.iter().for_each(|batch| apply(&mut model, batch));
    let mut db = LiveDb::open(&path).unwrap();
    assert_eq!(writer_rows(&mut db), model_rows(&model));
}

#[test]
fn an_incomplete_tail_is_refused_by_default_and_read_as_recovery_would_keep_it() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("source");
    let mut db = LiveDb::create(&source).unwrap();
    let mut rng = Rng(0x7a11);
    let mut model = Model::new();
    for _ in 0..20 {
        let batch = random_batch(&mut rng, 100, 400);
        commit(&mut db, &batch);
        apply(&mut model, &batch);
    }
    db.checkpoint().unwrap();
    for _ in 0..5 {
        let batch = random_batch(&mut rng, 100, 400);
        commit(&mut db, &batch);
        apply(&mut model, &batch);
    }
    let complete_end = db.stats().wal_bytes;
    let kept = db.sequence();
    // The final frame: an incompressible payload so a cut can land in each part.
    let noise: Vec<u8> = (0..3000).map(|_| rng.next() as u8).collect();
    let last_batch: Batch = vec![
        (key(3), Some(noise)),
        (key(4), None),
        (b"new".to_vec(), Some(b"tail".to_vec())),
    ];
    let last = commit(&mut db, &last_batch);
    let full_end = db.stats().wal_bytes;
    assert_eq!(db.stats().base_sequence, 20);
    drop(db);
    let full = fs::read(wal_path(&source)).unwrap();
    assert_eq!(full.len() as u64, full_end);
    assert!(full_end - complete_end > 3000);

    let tolerant = ReadOnlyOptions {
        allow_incomplete_tail: true,
        ..ReadOnlyOptions::default()
    };
    // Into the frame marker, the sequence, the rest of the header, exactly
    // the header, into the payload and one byte short of the trailer.
    let cuts = [1, 6, 30, 40, 41, 300, full_end - complete_end - 1];
    for (n, extra) in cuts.into_iter().enumerate() {
        let copy = dir.path().join(format!("copy-{n}"));
        copy_dir(&source, &copy);
        let cut = (complete_end + extra) as usize;
        fs::write(wal_path(&copy), &full[..cut]).unwrap();

        let view = unchanged(dir.path(), || {
            let strict = ReadOnlyLiveDb::open(&copy).err().unwrap();
            assert_eq!(strict.to_string(), "incomplete WAL in read-only database");
            assert_eq!(
                ReadOnlyLiveDb::open_with(&copy, through(kept))
                    .err()
                    .unwrap()
                    .to_string(),
                "incomplete WAL in read-only database"
            );
            let beyond = ReadOnlyOptions {
                through_sequence: Some(last),
                allow_incomplete_tail: true,
                ..ReadOnlyOptions::default()
            };
            let error = ReadOnlyLiveDb::open_with(&copy, beyond).err().unwrap();
            assert_eq!(error.kind(), ErrorKind::InvalidInput);

            let mut view = ReadOnlyLiveDb::open_with(&copy, tolerant).unwrap();
            assert_eq!(view.sequence(), kept);
            assert_eq!(
                view.sequence_bounds(),
                SequenceBounds {
                    checkpoint: 20,
                    last: kept
                }
            );
            assert_eq!(view.get(b"new").unwrap(), None);
            let earlier = ReadOnlyLiveDb::open_with(
                &copy,
                ReadOnlyOptions {
                    through_sequence: Some(21),
                    allow_incomplete_tail: true,
                    ..ReadOnlyOptions::default()
                },
            )
            .unwrap();
            assert_eq!(earlier.sequence(), 21);
            assert_eq!(earlier.sequence_bounds().last, kept);
            rows(&mut view)
        });
        assert_eq!(view, model_rows(&model), "cut {extra}");

        // A writer's recovery truncates the same frame and keeps the same rows.
        let recovered = dir.path().join(format!("recovered-{n}"));
        copy_dir(&copy, &recovered);
        let mut writer = LiveDb::open(&recovered).unwrap();
        assert_eq!(writer.sequence(), kept);
        assert_eq!(writer_rows(&mut writer), view);
        drop(writer);
        assert_eq!(
            fs::read(wal_path(&recovered)).unwrap(),
            full[..complete_end as usize]
        );
    }

    // The complete log is read in full with or without the option.
    apply(&mut model, &last_batch);
    unchanged(dir.path(), || {
        for options in [ReadOnlyOptions::default(), tolerant] {
            let mut view = ReadOnlyLiveDb::open_with(&source, options).unwrap();
            assert_eq!(view.sequence(), last);
            assert_eq!(rows(&mut view), model_rows(&model));
        }
    });

    // Bytes that do not begin the next frame are damage, not a torn append.
    let foreign = dir.path().join("foreign");
    copy_dir(&source, &foreign);
    let mut bytes = full[..complete_end as usize].to_vec();
    bytes.extend_from_slice(b"XXXX");
    fs::write(wal_path(&foreign), &bytes).unwrap();
    // A torn frame whose sequence is not the next one is damage too.
    let skipped = dir.path().join("skipped");
    copy_dir(&source, &skipped);
    let mut bytes = full[..complete_end as usize + 12].to_vec();
    bytes[complete_end as usize + 4] ^= 1;
    fs::write(wal_path(&skipped), &bytes).unwrap();
    // Checksum bytes that a torn frame already has must match what they
    // cover: in a header cut inside its digest, and after a complete payload.
    let mut torn_checksums = Vec::new();
    for (cut, flip) in [
        (complete_end + 30, complete_end + 26),
        (full_end - 1, full_end - 3),
    ] {
        let copy = dir.path().join(format!("torn-checksum-{cut}"));
        copy_dir(&source, &copy);
        let mut bytes = full[..cut as usize].to_vec();
        bytes[flip as usize] ^= 0x01;
        fs::write(wal_path(&copy), &bytes).unwrap();
        torn_checksums.push(copy);
    }
    // A damaged complete frame before the end fails however it is opened.
    let damaged = dir.path().join("damaged");
    copy_dir(&source, &damaged);
    let mut bytes = full.clone();
    bytes[complete_end as usize - 20] ^= 0x40;
    fs::write(wal_path(&damaged), &bytes).unwrap();
    unchanged(dir.path(), || {
        for broken in [&foreign, &skipped] {
            let error = ReadOnlyLiveDb::open_with(broken, tolerant).err().unwrap();
            assert_eq!(error.to_string(), "unexpected bytes at WAL tail");
        }
        for broken in &torn_checksums {
            let error = ReadOnlyLiveDb::open_with(broken, tolerant).err().unwrap();
            assert_eq!(error.to_string(), "WAL tail checksum mismatch");
        }
        for options in [tolerant, through(20)] {
            let error = ReadOnlyLiveDb::open_with(&damaged, options).err().unwrap();
            assert_eq!(error.to_string(), "WAL payload checksum mismatch");
        }
    });
}

/// Every lower and upper bound around a probe key set, every limit shape and
/// both directions, against the model and against the writer.
fn bounded_scans(
    probes: &[Vec<u8>],
    mut visit: impl FnMut(Bound<&[u8]>, Bound<&[u8]>, usize, bool) -> Vec<(Vec<u8>, Vec<u8>)>,
    model: &Model,
) -> Vec<Vec<(Vec<u8>, Vec<u8>)>> {
    let mut bounds = vec![Unbounded];
    for probe in probes {
        bounds.push(Included(probe.as_slice()));
        bounds.push(Excluded(probe.as_slice()));
    }
    let mut results = Vec::new();
    for &lower in &bounds {
        for &upper in &bounds {
            for limit in [0, 1, 2, 7, usize::MAX] {
                for reverse in [false, true] {
                    // BTreeMap::range refuses inverted bounds, which scans accept.
                    let mut wanted: Vec<_> = model
                        .iter()
                        .filter(|(k, _)| (lower, upper).contains(&k.as_slice()))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                    if reverse {
                        wanted.reverse();
                    }
                    wanted.truncate(limit);
                    let found = visit(lower, upper, limit, reverse);
                    assert_eq!(
                        found, wanted,
                        "lower {lower:?} upper {upper:?} limit {limit} reverse {reverse}"
                    );
                    results.push(found);
                }
            }
        }
    }
    results
}

#[test]
fn reverse_and_forward_visits_match_the_writer_for_every_bound_combination() {
    let dir = tempdir().unwrap();
    // One small single-piece level, then several levels with tombstones and a
    // replayed log on top of them.
    for (name, shapes) in [("single", false), ("layered", true)] {
        let path = dir.path().join(name);
        let mut db = LiveDb::create_with_buffer(&path, LIVE_CHECKPOINT_BYTES).unwrap();
        let mut model = Model::new();
        let mut rng = Rng(0xb0_0d);
        let rounds = if shapes { 120 } else { 6 };
        for n in 0..rounds {
            let batch = random_batch(&mut rng, 160, if shapes { 9000 } else { 64 });
            commit(&mut db, &batch);
            apply(&mut model, &batch);
            if !shapes && n == rounds - 1 {
                db.checkpoint().unwrap();
            }
        }
        if shapes {
            assert!(db.stats().levels > 1, "{:?}", db.stats());
            assert!(db.stats().sequence > db.stats().base_sequence);
        } else {
            assert_eq!(db.stats().sequence, db.stats().base_sequence);
        }
        let mut probes: Vec<Vec<u8>> = vec![Vec::new(), vec![0], b"k/".to_vec(), vec![0xff; 4]];
        probes.extend(model.keys().step_by(29).cloned());
        probes.push(b"k/00050x".to_vec());
        let writer = bounded_scans(
            &probes,
            |lower, upper, limit, reverse| {
                let mut out = Vec::new();
                let emit = |k: &[u8], v: &[u8]| {
                    out.push((k.to_vec(), v.to_vec()));
                    Ok(())
                };
                if reverse {
                    db.visit_reverse(lower, upper, limit, emit).unwrap();
                } else {
                    db.visit_forward(lower, upper, limit, emit).unwrap();
                }
                out
            },
            &model,
        );
        drop(db);
        // Without a cache, with one too small to hold anything, one that
        // keeps evicting and one that holds everything.
        for (cache_bytes, keeps_entries) in
            [(0, false), (1, false), (96 << 10, true), (64 << 20, true)]
        {
            let options = ReadOnlyOptions {
                cache_bytes,
                ..ReadOnlyOptions::default()
            };
            let reader = unchanged(dir.path(), || {
                let mut ro = ReadOnlyLiveDb::open_with(&path, options).unwrap();
                let scans = bounded_scans(
                    &probes,
                    |lower, upper, limit, reverse| {
                        let mut out = Vec::new();
                        let emit = |k: &[u8], v: &[u8]| {
                            out.push((k.to_vec(), v.to_vec()));
                            Ok(())
                        };
                        let count = if reverse {
                            ro.visit_reverse(lower, upper, limit, emit).unwrap()
                        } else {
                            ro.visit_forward(lower, upper, limit, emit).unwrap()
                        };
                        assert_eq!(count, out.len());
                        out
                    },
                    &model,
                );
                for round in 0..2 {
                    for n in 0..170 {
                        let wanted = model.get(&key(n));
                        assert_eq!(ro.get(&key(n)).unwrap().as_ref(), wanted, "round {round}");
                    }
                }
                assert!(ro.cache_bytes() <= cache_bytes);
                assert_eq!(ro.cache_bytes() > 0, keeps_entries);
                scans
            });
            assert_eq!(reader, writer, "cache_bytes {cache_bytes}");
        }
        let reader = unchanged(dir.path(), || {
            let mut ro = ReadOnlyLiveDb::open(&path).unwrap();
            bounded_scans(
                &probes,
                |lower, upper, limit, reverse| {
                    let mut out = Vec::new();
                    let emit = |k: &[u8], v: &[u8]| {
                        out.push((k.to_vec(), v.to_vec()));
                        Ok(())
                    };
                    let count = if reverse {
                        ro.visit_reverse(lower, upper, limit, emit).unwrap()
                    } else {
                        ro.visit_forward(lower, upper, limit, emit).unwrap()
                    };
                    assert_eq!(count, out.len());
                    out
                },
                &model,
            )
        });
        assert_eq!(reader, writer);
    }
}

#[test]
fn a_writer_excludes_readers_and_readers_exclude_a_writer_but_not_each_other() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("db");
    let mut db = LiveDb::create(&path).unwrap();
    db.commit(&[WalOp::Put(b"a", b"1")]).unwrap();
    let refused = ReadOnlyLiveDb::open(&path).err().unwrap();
    assert_eq!(refused.kind(), ErrorKind::WouldBlock);
    assert_eq!(refused.to_string(), "live database is open for writing");
    // The refusal changed nothing while the writer kept its files.
    drop(db);

    unchanged(dir.path(), || {
        let mut first = ReadOnlyLiveDb::open(&path).unwrap();
        let mut second = ReadOnlyLiveDb::open_with(&path, through(1)).unwrap();
        for refused in [
            LiveDb::open(&path).err().unwrap(),
            LiveDb::create(&path).err().unwrap(),
        ] {
            assert_eq!(refused.kind(), ErrorKind::WouldBlock);
        }
        assert_eq!(first.get(b"a").unwrap().unwrap(), b"1");
        assert_eq!(second.get(b"a").unwrap().unwrap(), b"1");
        drop(first);
        // One remaining reader still excludes the writer.
        assert_eq!(
            LiveDb::open(&path).err().unwrap().kind(),
            ErrorKind::WouldBlock
        );
    });
    // The sync counter the read-only checks rely on sees a commit's own
    // synchronization, including a synchronized write on Linux.
    let mut db = LiveDb::open(&path).unwrap();
    let syncs = SYNCS.with(Cell::get);
    assert_eq!(db.commit(&[WalOp::Delete(b"a")]).unwrap(), 2);
    assert!(SYNCS.with(Cell::get) > syncs);
}

#[test]
fn frames_after_the_requested_sequence_still_count_against_the_checkpoint_budget() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("db");
    drop(LiveDb::create_with_buffer(&path, LIVE_CHECKPOINT_BYTES).unwrap());
    let head = Head::read(&Files::lock_shared(&path).unwrap()).unwrap();
    let wal = path.join(head.wal_name());
    // Append past the budget directly; a writer would have flushed instead.
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&wal)
        .unwrap();
    let mut log = Wal::open(file, head.seq, head.binding(), false, |_, _| Ok(())).unwrap();
    let value = vec![7; 200_000];
    let mut ends = Vec::new();
    for _ in 0..4 {
        log.append(&[WalOp::Put(b"k", &value)]).unwrap();
        ends.push(log.len());
    }
    drop(log);
    unchanged(dir.path(), || {
        for options in [ReadOnlyOptions::default(), through(0), through(2)] {
            let error = ReadOnlyLiveDb::open_with(&path, options).err().unwrap();
            assert_eq!(error.to_string(), "live WAL exceeds checkpoint interval");
        }
    });
    assert_eq!(
        LiveDb::open(&path).err().unwrap().to_string(),
        "live WAL exceeds checkpoint interval"
    );
    // Recovery admits the frame that first crosses the budget, so three
    // frames are readable at every sequence.
    fs::OpenOptions::new()
        .write(true)
        .open(&wal)
        .unwrap()
        .set_len(ends[2])
        .unwrap();
    unchanged(dir.path(), || {
        for sequence in 0..=3 {
            let mut view = ReadOnlyLiveDb::open_with(&path, through(sequence)).unwrap();
            assert_eq!(
                view.sequence_bounds(),
                SequenceBounds {
                    checkpoint: 0,
                    last: 3
                }
            );
            assert_eq!(
                view.get(b"k").unwrap(),
                (sequence > 0).then(|| value.clone())
            );
        }
    });
}

#[test]
fn the_replay_charge_is_the_charge_a_commit_applies() {
    let mut rng = Rng(0xc4a6);
    for _ in 0..200 {
        let batch = random_batch(&mut rng, 50, 3000);
        let ops: Vec<_> = batch
            .iter()
            .map(|(k, v)| match v {
                Some(v) => WalOp::Put(k, v),
                None => WalOp::Delete(k),
            })
            .collect();
        let mut delta = super::super::Delta::new();
        assert_eq!(
            super::super::apply(&mut delta, &ops),
            super::super::batch_charge(&ops)
        );
    }
}

/// Restore the modes a test removed so the temporary tree can be deleted.
struct Modes(Vec<(PathBuf, u32)>);
impl Modes {
    fn set(&mut self, path: &Path, mode: u32) {
        let old = fs::metadata(path).unwrap().permissions().mode() & 0o7777;
        self.0.push((path.to_path_buf(), old));
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
}
impl Drop for Modes {
    fn drop(&mut self) {
        for (path, mode) in self.0.drain(..).rev() {
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(mode));
        }
    }
}

#[test]
fn a_read_only_open_needs_no_write_permission_and_never_creates_or_initializes() {
    let dir = tempdir().unwrap();
    let parent = dir.path().join("parent");
    fs::create_dir(&parent).unwrap();
    let path = parent.join("db");
    let mut db = LiveDb::create(&path).unwrap();
    db.commit(&[WalOp::Put(b"a", b"level")]).unwrap();
    db.checkpoint().unwrap();
    db.commit(&[WalOp::Put(b"b", b"log")]).unwrap();
    drop(db);

    // Nothing is created for a missing database, an empty directory or a
    // creation that stopped before its manifest.
    unchanged(dir.path(), || {
        let missing = ReadOnlyLiveDb::open(parent.join("missing")).err().unwrap();
        assert_eq!(missing.kind(), ErrorKind::NotFound);
    });
    assert!(!parent.join("missing").exists());
    let empty = parent.join("empty");
    fs::create_dir(&empty).unwrap();
    let interrupted = parent.join("interrupted");
    fs::create_dir(&interrupted).unwrap();
    let uid = uuid::Uuid::new_v4().simple();
    fs::create_dir(interrupted.join(format!(".kasumi-init-v3-400000-{uid}"))).unwrap();
    unchanged(dir.path(), || {
        for directory in [&empty, &interrupted] {
            let error = ReadOnlyLiveDb::open(directory).err().unwrap();
            assert_eq!(error.kind(), ErrorKind::NotFound);
        }
    });
    // A symbolic link is not followed to a database.
    std::os::unix::fs::symlink(&path, parent.join("link")).unwrap();
    assert!(ReadOnlyLiveDb::open(parent.join("link")).is_err());
    // A trailing separator names the same directory.
    assert!(ReadOnlyLiveDb::open(format!("{}/", path.display())).is_ok());

    if unsafe { libc::geteuid() } == 0 {
        // Permission bits do not bind the superuser.
        return;
    }
    let mut modes = Modes(Vec::new());
    for entry in fs::read_dir(&path).unwrap() {
        modes.set(&entry.unwrap().path(), 0o400);
    }
    modes.set(&path, 0o500);
    modes.set(&parent, 0o555);
    let read = || {
        let mut view = ReadOnlyLiveDb::open(&path).unwrap();
        assert_eq!(view.sequence(), 2);
        assert_eq!(view.get(b"a").unwrap().unwrap(), b"level");
        assert_eq!(view.get(b"b").unwrap().unwrap(), b"log");
        let mut reverse = Vec::new();
        view.visit_reverse(Unbounded, Unbounded, 10, |k, _| {
            reverse.push(k.to_vec());
            Ok(())
        })
        .unwrap();
        assert_eq!(reverse, [b"b".to_vec(), b"a".to_vec()]);
    };
    unchanged(dir.path(), read);
    // Search permission alone on the parent is enough for the reader, though
    // not for a writer, which opens the parent itself.
    let before = inventory(&path);
    modes.set(&parent, 0o111);
    read();
    assert_eq!(
        LiveDb::open(&path).err().unwrap().kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(inventory(&path), before);
    // Without read permission on the manifest the open fails cleanly.
    let manifest = path.join("MANIFEST");
    modes.set(&path, 0o700);
    modes.set(&manifest, 0o000);
    assert_eq!(
        ReadOnlyLiveDb::open(&path).err().unwrap().kind(),
        ErrorKind::PermissionDenied
    );
}

#[test]
fn a_point_read_cache_returns_the_same_rows_and_stays_within_its_budget() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("db");
    let mut db = LiveDb::create(&path).unwrap();
    let mut rng = Rng(0xcac4e);
    let mut model = Model::new();
    // About 24 MiB in one checkpointed level of several pieces, with a few
    // values above the 32 KiB block size, then a newer level and a log tail
    // that shadow and delete some of its rows.
    for first in (0..3000u64).step_by(100) {
        let batch: Batch = (first..first + 100)
            .map(|n| {
                let size = if n % 97 == 0 { 40_000 } else { 8000 };
                let mut value = vec![(n % 251) as u8; size];
                value[..16].copy_from_slice(&rng.next().to_le_bytes().repeat(2));
                (format!("row/{n:06}").into_bytes(), Some(value))
            })
            .collect();
        commit(&mut db, &batch);
        apply(&mut model, &batch);
    }
    db.checkpoint().unwrap();
    for round in 0..2 {
        for _ in 0..40 {
            let batch: Batch = (0..20)
                .map(|_| {
                    let k = format!("row/{:06}", rng.below(3100)).into_bytes();
                    if rng.below(3) == 0 {
                        (k, None)
                    } else {
                        // An empty value must not read as a deletion.
                        (k, Some(vec![1; rng.below(2) as usize * 3000]))
                    }
                })
                .collect();
            commit(&mut db, &batch);
            apply(&mut model, &batch);
        }
        if round == 0 {
            db.checkpoint().unwrap();
            assert_eq!(db.stats().levels, 1);
        }
    }
    drop(db);
    let wanted = model_rows(&model);
    let keys: Vec<Vec<u8>> = (0..3100)
        .map(|n| format!("row/{n:06}").into_bytes())
        .collect();
    for cache_bytes in [0, 1, 6 << 20, 1 << 30] {
        let options = ReadOnlyOptions {
            cache_bytes,
            ..ReadOnlyOptions::default()
        };
        unchanged(dir.path(), || {
            let mut ro = ReadOnlyLiveDb::open_with(&path, options).unwrap();
            for round in 0..2 {
                let mut order = keys.clone();
                for i in (1..order.len()).rev() {
                    order.swap(i, rng.below(i as u64 + 1) as usize);
                }
                for key in &order {
                    assert_eq!(
                        ro.get(key).unwrap().as_ref(),
                        model.get(key),
                        "round {round}"
                    );
                    assert!(ro.cache_bytes() <= cache_bytes);
                }
                assert_eq!(rows(&mut ro), wanted);
                let mut reverse = Vec::new();
                ro.visit_reverse(Unbounded, Unbounded, usize::MAX, |k, v| {
                    reverse.push((k.to_vec(), v.to_vec()));
                    Ok(())
                })
                .unwrap();
                reverse.reverse();
                assert_eq!(reverse, wanted);
            }
            if cache_bytes == 1 << 30 {
                // Everything fits: a third pass reads and hashes no block.
                let before = BLOCK_READS.with(Cell::get);
                for key in &keys {
                    assert_eq!(ro.get(key).unwrap().as_ref(), model.get(key));
                }
                assert_eq!(BLOCK_READS.with(Cell::get), before);
                assert!(ro.cache_bytes() > 0);
            }
        });
    }
}

#[test]
fn overlong_exact_keys_leave_writer_and_read_only_caches_cold() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("db");
    let longest = vec![b'a'; crate::MAX_KEY];
    let overlong = vec![b'a'; crate::MAX_KEY + 1];
    let mut db = LiveDb::create(&path).unwrap();
    db.commit(&[WalOp::Put(&longest, b"hit"), WalOp::Put(b"z", b"end")])
        .unwrap();
    db.checkpoint().unwrap();
    drop(db);

    let cache_bytes = 1 << 20;
    let reads = || (node_reads(), BLOCK_READS.with(Cell::get));
    let mut writer = LiveDb::open_with(
        &path,
        crate::LiveOptions {
            cache_bytes,
            ..Default::default()
        },
    )
    .unwrap();
    let before = (reads(), writer.cache_bytes());
    assert_eq!(writer.get_ref(&overlong).unwrap(), None);
    assert_eq!((reads(), writer.cache_bytes()), before);
    assert_eq!(writer.get_ref(&longest).unwrap(), Some(&b"hit"[..]));
    drop(writer);

    let mut reader = ReadOnlyLiveDb::open_with(
        &path,
        ReadOnlyOptions {
            cache_bytes,
            ..Default::default()
        },
    )
    .unwrap();
    let before = (reads(), reader.cache_bytes());
    assert_eq!(reader.get_ref(&overlong).unwrap(), None);
    assert_eq!((reads(), reader.cache_bytes()), before);
    assert_eq!(reader.get_ref(&longest).unwrap(), Some(&b"hit"[..]));
}

#[test]
fn warm_point_reads_read_no_index_node_and_no_block() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("db");
    let mut db = LiveDb::create(&path).unwrap();
    let mut model = Model::new();
    // Rows above the 32 KiB block size each fill an oversized block of their
    // own; the small rows share ordinary blocks. Together they span pieces.
    let mut rng = Rng(0x0b16);
    for first in (0..240u64).step_by(20) {
        let batch: Batch = (first..first + 20)
            .map(|n| {
                let mut value = vec![(n % 7) as u8; 40_000];
                value[..8].copy_from_slice(&rng.next().to_le_bytes());
                (format!("big/{n:04}").into_bytes(), Some(value))
            })
            .chain((first * 12..first * 12 + 240).map(|n| {
                (
                    format!("small/{n:05}").into_bytes(),
                    Some(vec![(n % 13) as u8; 500]),
                )
            }))
            .collect();
        commit(&mut db, &batch);
        apply(&mut model, &batch);
    }
    db.checkpoint().unwrap();
    drop(db);
    let keys: Vec<Vec<u8>> = model.keys().cloned().collect();
    let reads = |cache_bytes| {
        let options = ReadOnlyOptions {
            cache_bytes,
            ..ReadOnlyOptions::default()
        };
        let mut ro = ReadOnlyLiveDb::open_with(&path, options).unwrap();
        for key in &keys {
            assert_eq!(ro.get(key).unwrap().as_ref(), model.get(key));
        }
        let before = (node_reads(), BLOCK_READS.with(Cell::get));
        // Alternate between pieces, and between oversized and ordinary blocks.
        for _ in 0..3 {
            for key in keys.iter().step_by(37).chain(keys.iter().rev().step_by(53)) {
                assert_eq!(ro.get(key).unwrap().as_ref(), model.get(key));
            }
        }
        (
            node_reads() - before.0,
            BLOCK_READS.with(Cell::get) - before.1,
        )
    };
    assert_eq!(reads(256 << 20), (0, 0));
    // Without the cache the same reads go back to the files.
    let (_, blocks) = reads(0);
    assert!(blocks > 0);
}

/// Counts the heap bytes each thread holds and the most it has held, so a test
/// can bound what one handle allocates. Other threads' tests do not disturb it.
struct ThreadHeap;

std::thread_local! {
    static HEAP: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

fn heap_change(delta: isize) {
    let _ = HEAP.try_with(|heap| {
        let (live, peak) = heap.get();
        heap.set((live + delta, peak.max(live + delta)));
    });
}

// SAFETY: every call is forwarded unchanged to the system allocator.
unsafe impl std::alloc::GlobalAlloc for ThreadHeap {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        heap_change(layout.size() as isize);
        unsafe { std::alloc::System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        heap_change(-(layout.size() as isize));
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        heap_change(layout.size() as isize);
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        heap_change(size as isize - layout.size() as isize);
        unsafe { std::alloc::System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static THREAD_HEAP: ThreadHeap = ThreadHeap;

#[test]
fn a_point_read_cache_bounds_the_heap_its_reads_allocate() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("db");
    let mut db = LiveDb::create(&path).unwrap();
    let mut rng = Rng(0x4ea9);
    // About 40 MiB in one level of about ten 4 MiB pieces.
    for first in (0..5000u64).step_by(100) {
        let batch: Batch = (first..first + 100)
            .map(|n| {
                let mut value = vec![(n % 251) as u8; 8000];
                value[..8].copy_from_slice(&rng.next().to_le_bytes());
                (format!("row/{n:06}").into_bytes(), Some(value))
            })
            .collect();
        commit(&mut db, &batch);
    }
    db.checkpoint().unwrap();
    drop(db);
    let keys: Vec<Vec<u8>> = (0..5000)
        .map(|n| format!("row/{n:06}").into_bytes())
        .collect();
    // What random point reads over every piece allocate beyond what the
    // handle held when opened, at their peak, and what the cache charges.
    let mut growth = |cache_bytes: usize| {
        let options = ReadOnlyOptions {
            cache_bytes,
            ..ReadOnlyOptions::default()
        };
        let mut ro = ReadOnlyLiveDb::open_with(&path, options).unwrap();
        let mut order = keys.clone();
        let (opened, _) = HEAP.with(Cell::get);
        HEAP.with(|heap| heap.set((opened, opened)));
        for round in 0..3u64 {
            for i in (1..order.len()).rev() {
                order.swap(i, (rng.below(i as u64 + 1)) as usize);
            }
            for key in &order {
                assert!(ro.get_ref(key).unwrap().is_some(), "round {round}");
            }
        }
        let (live, peak) = HEAP.with(Cell::get);
        let charged = ro.cache_bytes();
        drop(ro);
        ((live - opened) as usize, (peak - opened) as usize, charged)
    };
    for budget in [1 << 20, 8 << 20, 20 << 20, 64 << 20] {
        let (live, peak, charged) = growth(budget);
        assert!(charged <= budget, "budget {budget}: charged {charged}");
        // What the cache charges is what it keeps; besides it are four
        // working buffers. With this fixture's 8,000-byte values each stays
        // within 64 KiB; for a 64 KiB singleton block the chunk writer can
        // reserve 64 KiB plus one 4 KiB key.
        assert!(
            live <= charged + (256 << 10),
            "budget {budget}: {live} live, {charged} charged"
        );
        assert!(
            peak <= budget + (384 << 10),
            "budget {budget}: peak growth {peak}"
        );
    }
}
