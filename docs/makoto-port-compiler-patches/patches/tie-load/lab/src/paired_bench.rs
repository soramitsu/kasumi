//! time/compare copied verbatim from kasumi-query/src/paired_bench.rs
use std::{fmt::Debug, hint::black_box, time::Instant};
pub(crate) fn thread_ns() -> u64 {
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

pub(crate) struct Timing {
    pub(crate) cpu: f64,
    pub(crate) wall: f64,
    pub(crate) core: char,
}

unsafe extern "C" { fn pthread_cpu_number_np(cpu: *mut usize) -> i32; }
/// Apple M2 Ultra: logical CPUs 0-3 and 12-15 are efficiency cores (ioreg cluster-type).
pub(crate) fn core() -> char {
    let mut n = 0;
    // SAFETY: n is writable for the call.
    assert_eq!(unsafe { pthread_cpu_number_np(&mut n) }, 0);
    if n % 12 < 4 { 'E' } else { 'P' }
}
/// The core type of a batch, or 'x' when it ended on the other type.
pub(crate) fn same(a: char) -> char { if core() == a { a } else { 'x' } }

fn time<T, U>(cases: &[T], repeats: usize, kernel: &impl Fn(&T) -> U) -> Timing {
    let kind = core();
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
        core: same(kind),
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
    report(name, cases.len() * repeats, &pairs);
}

pub(crate) fn report(name: &str, ops: usize, pairs: &[(Timing, Timing)]) {
    let median = |metric: fn(&(Timing, Timing)) -> f64| {
        let mut values: Vec<_> = pairs.iter().map(metric).collect();
        values.sort_unstable_by(f64::total_cmp);
        let mid = values.len() / 2;
        (values[mid - 1] + values[mid]) / 2.0
    };
    println!(
        "KERNEL {name} pairs={} ops_per_batch={} cpu_makoto_ns={:.3} cpu_rust_ns={:.3} cpu_ratio={:.3} wall_makoto_ns={:.3} wall_rust_ns={:.3} wall_ratio={:.3}",
        pairs.len(),
        ops,
        median(|(m, _)| m.cpu),
        median(|(_, r)| r.cpu),
        median(|(m, r)| r.cpu / m.cpu),
        median(|(m, _)| m.wall),
        median(|(_, r)| r.wall),
        median(|(m, r)| r.wall / m.wall)
    );
    for core in ['P', 'E'] {
        let on: Vec<_> = pairs.iter().filter(|(m, r)| m.core == core && r.core == core).collect();
        if on.is_empty() { continue; }
        let mid = |f: fn(&(Timing, Timing)) -> f64| {
            let mut v: Vec<_> = on.iter().map(|p| f(p)).collect();
            v.sort_unstable_by(f64::total_cmp);
            (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
        };
        println!("CORE {name} core={core} pairs={} cpu_makoto_ns={:.3} cpu_rust_ns={:.3} cpu_ratio={:.3}",
            on.len(), mid(|(m, _)| m.cpu), mid(|(_, r)| r.cpu), mid(|(m, r)| r.cpu / m.cpu));
    }
}
