//! The live engine without Node: point reads and scans through a read-only
//! handle on the same indexer-shaped rows as
//! `benchmarks/indexer-kv/read-only-node.mjs`, row for row, and per-commit
//! write latency at either durability.
//!
//! live-bench build DIRECTORY ROWS
//! live-bench read DIRECTORY ROWS POINTS CACHE_MIB
//! live-bench write DIRECTORY BLOCKS commit|interval
//!
//! `read` opens the database read-only with a `cache_bytes` budget of
//! CACHE_MIB, scans it once to check the row count, warms the cache with
//! READ_ONLY_WARMUP point reads (default 20,000), times POINTS uniform point
//! reads one call at a time
//! (10% of them absent keys) and two full scans, and prints one JSON line.
//! It reports thread CPU time as well as elapsed time: on a shared machine
//! only the CPU figures compare between runs.
//!
//! `write` creates a database and commits BLOCKS batches of seven rows each,
//! shaped like one indexed block (two documents, two index entries and three
//! counters), one call at a time, with per-commit or interval (1 s)
//! durability. It then times an explicit checkpoint and a final `sync`.
#[cfg(unix)]
mod bench {
    use kasumi_frozen_run::{
        BlockCodec, Durability, LIVE_DEFAULT_BUFFER_BYTES, LiveDb, LiveOptions, ReadOnlyLiveDb,
        ReadOnlyOptions, WalOp,
    };
    use std::{
        io,
        ops::Bound,
        time::{Duration, Instant},
    };

    const COLLECTIONS: [&str; 5] = [
        "accounts",
        "assets",
        "historyElements",
        "networkSnapshots",
        "poolXYKs",
    ];
    const FIELDS: &str = "\u{8a}\u{a2}id\u{a9}blockHeight\u{a9}timestamp\u{a6}amount\u{a5}price\u{a6}volume\u{a7}address";

    fn mix(i: u32) -> u32 {
        (i ^ (i >> 15)).wrapping_mul(0x2c1b_3c6d)
    }

    fn pool() -> Vec<u8> {
        let mut pool = vec![0u8; 16 << 20];
        let mut s = 0x9e37_79b9u32;
        for word in pool.chunks_exact_mut(4) {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            word.copy_from_slice(&s.to_le_bytes());
        }
        pool
    }

    fn base36(mut n: u32) -> String {
        let mut digits = Vec::new();
        loop {
            digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
            n /= 36;
            if n == 0 {
                break;
            }
        }
        digits.reverse();
        String::from_utf8(digits).unwrap()
    }

    /// Row `i` of the Node benchmark: 60% documents, 40% index entries.
    pub fn row(pool: &[u8], i: u32) -> (Vec<u8>, Vec<u8>) {
        let h = mix(i + 1);
        let collection = COLLECTIONS[(i % 5) as usize];
        let id = format!("{h:08x}{}", base36(i));
        if i % 5 < 3 {
            let length = 100 + (mix(h) % 1400) as usize;
            let mut value = vec![0u8; length];
            let structured = length * 4 / 10;
            let fields = FIELDS.as_bytes();
            for at in (0..structured).step_by(fields.len()) {
                let n = fields.len().min(structured - at);
                value[at..at + n].copy_from_slice(&fields[..n]);
            }
            let from = h as usize % (pool.len() - length);
            value[structured..].copy_from_slice(&pool[from..from + length - structured]);
            (format!("d\0{collection}\0{id}").into_bytes(), value)
        } else {
            let mut key = format!("x\0{collection}\0timestamp\0").into_bytes();
            key.extend((1_700_000_000_000u64 + u64::from(h % 100_000_000)).to_be_bytes());
            key.extend(format!("\0{id}").bytes());
            let from = (h % 1024) as usize;
            (key, pool[from..from + (h % 17) as usize].to_vec())
        }
    }

    struct Random(u64);
    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    fn cpu_ns() -> f64 {
        let mut t = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: the out-pointer is a valid timespec for the call.
        unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
        t.tv_sec as f64 * 1e9 + t.tv_nsec as f64
    }

    /// The process's peak resident set, in bytes.
    fn max_rss() -> u64 {
        // SAFETY: an all-zero rusage is valid and the pointer is live for the call.
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        // SAFETY: as above.
        unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
        let rss = usage.ru_maxrss as u64;
        // Linux reports KiB, macOS bytes.
        if cfg!(target_os = "macos") {
            rss
        } else {
            rss << 10
        }
    }

    /// The default malloc zone's bytes in use and bytes it holds (macOS).
    fn heap() -> (u64, u64) {
        #[cfg(target_os = "macos")]
        {
            // SAFETY: an all-zero statistics record is valid to fill.
            let mut stats: libc::malloc_statistics_t = unsafe { std::mem::zeroed() };
            // SAFETY: a null zone asks for every zone's totals.
            unsafe { libc::malloc_zone_statistics(std::ptr::null_mut(), &mut stats) };
            (stats.size_in_use as u64, stats.size_allocated as u64)
        }
        #[cfg(not(target_os = "macos"))]
        (0, 0)
    }

    fn rank(sorted: &[u64], q: f64) -> u64 {
        sorted[((sorted.len() as f64 * q).ceil() as usize).max(1) - 1]
    }

    pub fn build(dir: &str, rows: u32) -> io::Result<()> {
        let pool = pool();
        let start = Instant::now();
        let mut db = LiveDb::create(dir)?;
        let mut first = 0;
        while first < rows {
            let batch: Vec<_> = (first..rows.min(first + 2048))
                .map(|i| row(&pool, i))
                .collect();
            let ops: Vec<_> = batch.iter().map(|(k, v)| WalOp::Put(k, v)).collect();
            db.commit(&ops)?;
            first += 2048;
        }
        db.checkpoint()?;
        println!(
            "{{\"rows\":{rows},\"build_ns\":{}}}",
            start.elapsed().as_nanos()
        );
        Ok(())
    }

    pub fn write(dir: &str, blocks: u32, interval: bool) -> io::Result<()> {
        let pool = pool();
        let durability = if interval {
            Durability::Interval(Duration::from_secs(1))
        } else {
            Durability::Commit
        };
        let mut db = LiveDb::create_with_options(
            dir,
            LIVE_DEFAULT_BUFFER_BYTES,
            BlockCodec::Lz4,
            LiveOptions {
                durability,
                ..LiveOptions::default()
            },
        )?;
        let mut samples = Vec::with_capacity(blocks as usize);
        let (all, cpu) = (Instant::now(), cpu_ns());
        for block in 0..blocks {
            // Two documents and two index entries from the read benchmark's
            // rows, and three counters rewritten by every block.
            let rows: Vec<_> = (0..4)
                .map(|n| row(&pool, block * 5 + [0, 3, 4, 1][n]))
                .collect();
            let count = block.to_be_bytes();
            let mut ops: Vec<_> = rows.iter().map(|(k, v)| WalOp::Put(k, v)).collect();
            for counter in [&b"m\0count"[..], b"m\0index-t", b"m\0index-b"] {
                ops.push(WalOp::Put(counter, &count));
            }
            let start = Instant::now();
            db.commit(&ops)?;
            samples.push(start.elapsed().as_nanos() as u64);
        }
        let (elapsed, cpu) = (all.elapsed().as_nanos(), cpu_ns() - cpu);
        let start = Instant::now();
        db.checkpoint()?;
        let checkpoint_ns = start.elapsed().as_nanos();
        let start = Instant::now();
        db.sync()?;
        let sync_ns = start.elapsed().as_nanos();
        samples.sort_unstable();
        println!(
            "{{\"blocks\":{blocks},\"durability\":\"{}\",\"commit_p50_ns\":{},\"commit_p95_ns\":{},\
             \"commit_p99_ns\":{},\"commit_mean_ns\":{},\"total_ns\":{elapsed},\"cpu_ns\":{cpu:.0},\
             \"checkpoint_ns\":{checkpoint_ns},\"sync_ns\":{sync_ns},\"file_syncs\":{}}}",
            if interval { "interval" } else { "commit" },
            rank(&samples, 0.5),
            rank(&samples, 0.95),
            rank(&samples, 0.99),
            elapsed / u128::from(blocks.max(1)),
            db.stats().file_syncs,
        );
        Ok(())
    }

    pub fn read(dir: &str, rows: u32, points: usize, cache_mib: usize) -> io::Result<()> {
        let pool = pool();
        let start = Instant::now();
        let mut db = ReadOnlyLiveDb::open_with(
            dir,
            ReadOnlyOptions {
                cache_bytes: cache_mib << 20,
                ..ReadOnlyOptions::default()
            },
        )?;
        let open_ns = start.elapsed().as_nanos();
        let scan = |db: &mut ReadOnlyLiveDb| -> io::Result<(u64, u64, f64)> {
            let (start, cpu) = (Instant::now(), cpu_ns());
            let (mut count, mut bytes) = (0u64, 0u64);
            db.visit_forward(Bound::Unbounded, Bound::Unbounded, usize::MAX, |k, v| {
                count += 1;
                bytes += (k.len() + v.len()) as u64;
                Ok(())
            })?;
            assert_eq!(count, u64::from(rows));
            Ok((start.elapsed().as_nanos() as u64, bytes, cpu_ns() - cpu))
        };
        scan(&mut db)?;
        let warmup: usize = std::env::var("READ_ONLY_WARMUP")
            .ok()
            .map_or(20_000, |n| n.parse().expect("READ_ONLY_WARMUP"));
        let mut random = Random(0x1234_5678_9abc_def1);
        let keys: Vec<(Vec<u8>, Option<usize>)> = (0..points + warmup)
            .map(|n| {
                if n % 10 == 9 {
                    (format!("d\0accounts\0absent-{n}").into_bytes(), None)
                } else {
                    let (key, value) = row(&pool, (random.next() % u64::from(rows)) as u32);
                    (key, Some(value.len()))
                }
            })
            .collect();
        let warm_cpu = cpu_ns();
        for (key, _) in &keys[..warmup] {
            db.get_ref(key)?;
        }
        let warm_cpu = cpu_ns() - warm_cpu;
        if std::env::var_os("READ_ONLY_HEAP").is_some() {
            eprintln!(
                "after warm-up: heap {:?} charged {} rss {}",
                heap(),
                db.cache_bytes(),
                max_rss()
            );
        }
        let mut samples = Vec::with_capacity(points);
        let cpu = cpu_ns();
        let all = Instant::now();
        for (key, length) in &keys[warmup..] {
            let start = Instant::now();
            let value = db.get_ref(key)?;
            samples.push(start.elapsed().as_nanos() as u64);
            assert_eq!(value.map(<[u8]>::len), *length);
        }
        let (elapsed, cpu) = (all.elapsed().as_nanos() as f64, cpu_ns() - cpu);
        samples.sort_unstable();
        if std::env::var_os("READ_ONLY_HEAP").is_some() {
            eprintln!(
                "after points: heap {:?} charged {} rss {}",
                heap(),
                db.cache_bytes(),
                max_rss()
            );
        }
        let scans = [scan(&mut db)?, scan(&mut db)?];
        println!(
            "{{\"rows\":{rows},\"points\":{points},\"warmup\":{warmup},\"cache_mib\":{cache_mib},\"open_ns\":{open_ns},\"warmup_cpu_ns\":{warm_cpu:.0},\
             \"point_p50_ns\":{},\"point_p95_ns\":{},\"point_p99_ns\":{},\"point_mean_ns\":{:.0},\
             \"point_cpu_mean_ns\":{:.0},\"scan_ns\":[{},{}],\"scan_cpu_ns\":[{:.0},{:.0}],\
             \"scan_bytes\":{},\"cache_charged_bytes\":{},\"max_rss_bytes\":{}}}",
            rank(&samples, 0.5),
            rank(&samples, 0.95),
            rank(&samples, 0.99),
            elapsed / points as f64,
            cpu / points as f64,
            scans[0].0,
            scans[1].0,
            scans[0].2,
            scans[1].2,
            scans[0].1,
            db.cache_bytes(),
            max_rss(),
        );
        Ok(())
    }
}

#[cfg(unix)]
fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let number = |at: usize| args[at].parse::<usize>().expect("number");
    match args.get(1).map(String::as_str) {
        Some("build") if args.len() == 4 => bench::build(&args[2], number(3) as u32),
        Some("read") if args.len() == 6 => {
            bench::read(&args[2], number(3) as u32, number(4), number(5))
        }
        Some("write") if args.len() == 5 && ["commit", "interval"].contains(&args[4].as_str()) => {
            bench::write(&args[2], number(3) as u32, args[4] == "interval")
        }
        _ => {
            eprintln!(
                "usage: live-bench build DIRECTORY ROWS | read DIRECTORY ROWS POINTS CACHE_MIB \
                 | write DIRECTORY BLOCKS commit|interval"
            );
            std::process::exit(2);
        }
    }
}

#[cfg(not(unix))]
fn main() {}
