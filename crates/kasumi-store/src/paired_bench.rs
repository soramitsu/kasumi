//! Compare identical inputs in one executable. Report time on the calling
//! thread separately from elapsed time on a shared host. The method is that of
//! `kasumi-query/src/paired_bench.rs`.
use std::{cell::Cell, fmt::Debug, hint::black_box, time::Instant};

thread_local! {
    static RUST: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread decodes ordered pages with the Rust reference.
pub(crate) fn rust() -> bool {
    RUST.get()
}

/// Run one synchronous operation with either decoder. The previous choice
/// returns even on unwinding.
pub(crate) fn with_rust<T>(rust: bool, run: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            RUST.set(self.0);
        }
    }
    let _guard = Restore(RUST.replace(rust));
    run()
}

fn thread_ns() -> u64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: t is writable for the entire call. Both supported host
    // platforms implement the per-thread CPU clock.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    assert_eq!(status, 0, "thread CPU clock unavailable");
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

struct Timing {
    cpu: f64,
    wall: f64,
}

fn time<T, U>(cases: &[T], repeats: usize, kernel: &impl Fn(&T) -> U) -> Timing {
    let start = Instant::now();
    let cpu = thread_ns();
    for _ in 0..repeats {
        for sample in cases {
            black_box(kernel(black_box(sample)));
        }
    }
    let elapsed = thread_ns() - cpu;
    let wall = start.elapsed();
    let n = (cases.len() * repeats) as f64;
    assert!(elapsed > 0, "batch shorter than CPU clock resolution");
    Timing {
        cpu: elapsed as f64 / n,
        wall: wall.as_secs_f64() * 1e9 / n,
    }
}

pub(crate) fn compare<T, U: Debug + PartialEq>(
    name: &str,
    cases: &[T],
    repeats: usize,
    makoto: impl Fn(&T) -> U,
    rust: impl Fn(&T) -> U,
) {
    assert!(!cases.is_empty() && repeats > 0);
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(makoto(case), rust(case), "{name} sample {index}");
    }
    let mut pairs = Vec::with_capacity(30);
    for i in 0..34 {
        let pair = if i % 2 == 0 {
            (time(cases, repeats, &makoto), time(cases, repeats, &rust))
        } else {
            let r = time(cases, repeats, &rust);
            (time(cases, repeats, &makoto), r)
        };
        if i >= 4 {
            pairs.push(pair);
        }
    }
    let median = |metric: fn(&(Timing, Timing)) -> f64| {
        let mut values: Vec<_> = pairs.iter().map(metric).collect();
        values.sort_unstable_by(f64::total_cmp);
        let mid = values.len() / 2;
        (values[mid - 1] + values[mid]) / 2.0
    };
    println!(
        "KERNEL {name} pairs={} ops_per_batch={} cpu_makoto_ns={:.3} cpu_rust_ns={:.3} cpu_ratio={:.3} wall_makoto_ns={:.3} wall_rust_ns={:.3} wall_ratio={:.3}",
        pairs.len(),
        cases.len() * repeats,
        median(|(m, _)| m.cpu),
        median(|(_, r)| r.cpu),
        median(|(m, r)| r.cpu / m.cpu),
        median(|(m, _)| m.wall),
        median(|(_, r)| r.wall),
        median(|(m, r)| r.wall / m.wall)
    );
}
