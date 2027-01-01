// cargo test -p kasumi-kv --release --lib forward_scan_benchmark -- --ignored --nocapture
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
#[ignore = "opt-in complete table scan timing comparison"]
fn forward_scan_benchmark() {
    use std::time::{Duration, Instant};

    fn thread_cpu() -> Duration {
        let mut t = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: the clock writes into one live timespec for this call.
        let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
        assert_eq!(status, 0);
        Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
    }

    const ROWS: usize = 8192;
    const RUNS: usize = 7;
    const TABLE: TableDefinition<u64, &[u8]> = TableDefinition::new("records");
    let expected: Vec<[u8; 128]> = (0..ROWS)
        .map(|id| {
            let mut value = [0; 128];
            for (i, word) in value.chunks_exact_mut(8).enumerate() {
                word.copy_from_slice(&((id * 16 + i) as u64).to_be_bytes());
            }
            value
        })
        .collect();
    for byte_limit in [0, 32 << 20] {
        let db = Database::builder(
            Arc::new(UnlimitedAdmission),
            GROUP,
            CacheConfig { byte_limit },
        )
        .create_with_backend(InMemoryGroup::new())
        .unwrap();
        let write = db.begin_write().unwrap();
        {
            let mut table = write.open_table(TABLE).unwrap();
            for (id, value) in expected.iter().enumerate() {
                table.put(id as u64, value).unwrap();
            }
        }
        write.commit().unwrap();
        let read = db.begin_read().unwrap();
        let table = read.open_table(TABLE).unwrap();
        let scan = |stream: bool| {
            let start = Instant::now();
            let cpu = thread_cpu();
            let mut rows = table.iter().unwrap();
            if !stream {
                // Exercise the original seek + owned continuation per row.
                rows.cursor = RangeCursor::Seek;
            }
            for (id, value) in expected.iter().enumerate() {
                let (k, v) = rows.next().unwrap().unwrap();
                assert_eq!(k.value(), id as u64);
                assert_eq!(v.value(), value);
            }
            if stream {
                assert!(matches!(rows.cursor, RangeCursor::Forward(Some(_))));
            }
            assert!(rows.next().is_none());
            drop(rows);
            [thread_cpu() - cpu, start.elapsed()].map(|time| time.as_secs_f64() * 1000.0)
        };
        scan(false);
        scan(true);
        let before = db.cache_stats().unwrap();
        let mut seek = [[0.0; 2]; RUNS];
        let mut stream = [[0.0; 2]; RUNS];
        for i in 0..RUNS {
            if i % 2 == 0 {
                seek[i] = scan(false);
                stream[i] = scan(true);
            } else {
                stream[i] = scan(true);
                seek[i] = scan(false);
            }
        }
        let after = db.cache_stats().unwrap();
        if byte_limit != 0 {
            assert_eq!(before.misses, after.misses);
            assert_eq!(before.uncached_loads, after.uncached_loads);
        }
        eprintln!("cache={byte_limit} rows={ROWS} value_bytes=128");
        for (i, metric) in ["thread_cpu", "wall"].iter().enumerate() {
            let mut old = seek.map(|sample| sample[i]);
            let mut new = stream.map(|sample| sample[i]);
            eprintln!("{metric} seek_ms={old:.3?} stream_ms={new:.3?}");
            old.sort_by(f64::total_cmp);
            new.sort_by(f64::total_cmp);
            let (old, new) = (old[RUNS / 2], new[RUNS / 2]);
            eprintln!(
                "{metric} median seek={old:.3} ms stream={new:.3} ms speedup={:.2}x",
                old / new
            );
        }
        drop((table, read));
        db.close().unwrap();
    }
}

#[test]
fn forward_bounds_and_snapshot_survive_leaf_and_table_boundaries() {
    use Bound::{Excluded, Included, Unbounded};
    use std::ops::RangeBounds;

    for byte_limit in [0, 4 << 20] {
        let db = Database::builder(
            Arc::new(UnlimitedAdmission),
            GROUP,
            CacheConfig { byte_limit },
        )
        .create_with_backend(InMemoryGroup::new())
        .unwrap();
        let adjacent: TableDefinition<u64, u64> = TableDefinition::new("recordsa");
        let write = db.begin_write().unwrap();
        {
            let mut table = write.open_table(INTEGERS).unwrap();
            for key in (0..3000).step_by(2) {
                table.put(key, key + 1).unwrap();
            }
            write.open_table(adjacent).unwrap().put(0, 11).unwrap();
        }
        write.commit().unwrap();
        let read = db.begin_read().unwrap();
        let table = read.open_table(INTEGERS).unwrap();
        for (lower, upper) in [
            (Unbounded, Excluded(0)),
            (Excluded(10), Included(10)),
            (Included(12), Excluded(10)),
            (Included(11), Included(11)),
            (Included(12), Included(12)),
            (Excluded(22), Excluded(2010)),
            (Included(23), Included(2010)),
            (Included(2999), Unbounded),
            (Unbounded, Unbounded),
        ] {
            let mut rows = table
                .range_with_bounds(lower, upper, ScanDirection::Ascending)
                .unwrap();
            for key in (0..3000).step_by(2).filter(|k| (lower, upper).contains(k)) {
                let (k, v) = rows.next().unwrap().unwrap();
                assert_eq!((k.value(), v.value()), (key, key + 1));
            }
            assert!(rows.next().is_none());
            assert!(rows.next().is_none());
        }

        let mut rows = table.range(1..).unwrap();
        assert_eq!(rows.next().unwrap().unwrap().0.value(), 2);
        assert!(matches!(rows.cursor, RangeCursor::Forward(Some(_))));
        drop((table, read));
        let write = db.begin_write().unwrap();
        {
            let mut table = write.open_table(INTEGERS).unwrap();
            table.delete_key(4).unwrap();
            table.put(6, 0).unwrap();
            table.put(2550, 0).unwrap();
            table.put(3000, 0).unwrap();
        }
        write.commit().unwrap();
        for key in (4..3000).step_by(2) {
            let (k, v) = rows.next().unwrap().unwrap();
            assert_eq!((k.value(), v.value()), (key, key + 1));
        }
        assert!(rows.next().is_none());
        drop(rows);
        db.close().unwrap();
    }
}

#[test]
fn forward_buffered_owner_failure_fences_and_ends_the_range() {
    let admission = Arc::new(FailableAdmission::default());
    let db = Database::builder(
        admission.clone(),
        GROUP,
        CacheConfig {
            byte_limit: 1 << 20,
        },
    )
    .create_with_backend(InMemoryGroup::new())
    .unwrap();
    let write = db.begin_write().unwrap();
    {
        let mut table = write.open_table(BYTES).unwrap();
        table.put(b"", b"first").unwrap();
        table.put(b"a", b"second").unwrap();
        table.put(&[0xff; MAX_KEY_BYTES], b"last").unwrap();
    }
    write.commit().unwrap();
    let read = db.begin_read().unwrap();
    let table = read.open_table(BYTES).unwrap();
    let mut rows = table.iter().unwrap();
    assert_eq!(rows.next().unwrap().unwrap().0.value(), b"");
    assert_eq!(
        table
            .range(&[0xff; MAX_KEY_BYTES][..]..)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .1
            .value(),
        b"last"
    );
    admission.failed.store(true, Ordering::Release);
    assert!(matches!(
        rows.next(),
        Some(Err(TableError::Storage(StorageError::Core(error))))
            if matches!(error.rejected_cause(), Some(crate::CoreErrorCause::OwnerFailed))
    ));
    assert!(db.inner.core.is_fenced());
    assert!(rows.next().is_none());
}
