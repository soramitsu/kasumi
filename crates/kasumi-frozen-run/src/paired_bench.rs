//! Compare two implementations in one executable. Report time on the calling
//! thread separately from elapsed time on a shared host, keep the core types
//! of a hybrid processor apart, and time Rust against itself as a control. The
//! timing is that of the harness in kasumi-query. Here the two halves of a pair
//! read different inputs from the same distribution, so that neither finds what
//! the other has just read.
use std::{fmt::Debug, hint::black_box, time::Instant};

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

/// What the calling thread has used on one type of core.
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Usage {
    instructions: u64,
    cycles: u64,
    user: u64,
    system: u64,
    energy: u64,
}

/// The usage per core type, fastest type first, where the host reports it.
/// The processor number at both ends of a batch would miss a move in between.
#[cfg(target_os = "macos")]
fn usage() -> Option<[Usage; 2]> {
    // PROC_PIDTHREADCOUNTS and struct proc_threadcounts in XNU's
    // bsd/sys/proc_info_private.h.
    const THREAD_COUNTS: libc::c_int = 34;
    #[derive(Default)]
    #[repr(C)]
    struct Counts {
        types: u16,
        reserved: [u16; 3],
        usage: [Usage; 2],
    }
    let mut counts = Counts::default();
    let size = size_of::<Counts>() as libc::c_int;
    let mut thread = 0;
    // SAFETY: Both pointers are writable for the entire call, and the kernel
    // writes at most `size` bytes of integers.
    let written = unsafe {
        libc::pthread_threadid_np(0, &mut thread);
        libc::proc_pidinfo(
            libc::getpid(),
            THREAD_COUNTS,
            thread,
            (&raw mut counts).cast(),
            size,
        )
    };
    (written == size && counts.types == 2).then_some(counts.usage)
}

#[cfg(not(target_os = "macos"))]
fn usage() -> Option<[Usage; 2]> {
    None
}

/// Where a batch ran. A batch that used both types belongs to neither.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Core {
    Performance,
    Efficiency,
    Mixed,
    Unknown,
}

#[derive(Clone, Copy)]
struct Timing {
    cpu: f64,
    wall: f64,
    cycles: f64,
    instructions: f64,
    core: Core,
}

// Both implementations and the control run this machine code.
#[inline(never)]
fn time<T, U>(cases: &[T], repeats: usize, kernel: &impl Fn(&T) -> U) -> Timing {
    // Read the counters of the core types outside the timed region.
    let before = usage();
    let start = Instant::now();
    let cpu = thread_ns();
    for _ in 0..repeats {
        for sample in cases {
            black_box(kernel(black_box(sample)));
        }
    }
    let elapsed = thread_ns() - cpu;
    let wall = start.elapsed();
    let after = usage();
    let n = (cases.len() * repeats) as f64;
    assert!(elapsed > 0, "batch shorter than CPU clock resolution");
    let mut timing = Timing {
        cpu: elapsed as f64 / n,
        wall: wall.as_secs_f64() * 1e9 / n,
        cycles: 0.0,
        instructions: 0.0,
        core: Core::Unknown,
    };
    if let (Some(before), Some(after)) = (before, after) {
        let used = |field: fn(&Usage) -> u64| {
            [0, 1].map(|core: usize| (field(&after[core]) - field(&before[core])) as f64)
        };
        let [fast, slow] = used(|usage| usage.user + usage.system);
        // Allow for the calls around the loop, not for a preempted batch.
        timing.core = if slow <= 0.01 * (fast + slow) {
            Core::Performance
        } else if fast <= 0.01 * (fast + slow) {
            Core::Efficiency
        } else {
            Core::Mixed
        };
        timing.cycles = used(|usage| usage.cycles).iter().sum::<f64>() / n;
        timing.instructions = used(|usage| usage.instructions).iter().sum::<f64>() / n;
    }
    timing
}

type Pair = (Timing, Timing);

fn median(pairs: &[&Pair], metric: impl Fn(&Pair) -> f64) -> f64 {
    let mut values: Vec<_> = pairs.iter().map(|pair| metric(pair)).collect();
    values.sort_unstable_by(f64::total_cmp);
    match values.len() {
        0 => f64::NAN,
        n => (values[(n - 1) / 2] + values[n / 2]) / 2.0,
    }
}

/// The pairs whose halves both ran on the given type of core.
fn on(pairs: &[Pair], core: Core) -> Vec<&Pair> {
    pairs
        .iter()
        .filter(|(m, r)| m.core == core && r.core == core)
        .collect()
}

/// The order within a pair alternates. Consecutive batches use the two halves of
/// the inputs in turn. Every batch thus finds its inputs as the other
/// implementation left them two batches before.
fn paired<T, U>(
    count: usize,
    inputs: [&[T]; 2],
    repeats: usize,
    select: [&dyn Fn(); 2],
    run: &impl Fn(&T) -> U,
) -> Vec<Pair> {
    let pair = |i: usize| {
        let mut timings = [None; 2];
        for (cases, half) in inputs.into_iter().zip([i % 2, 1 - i % 2]) {
            select[half]();
            timings[half] = Some(time(cases, repeats, run));
        }
        let [a, b] = timings.map(Option::unwrap);
        (a, b)
    };
    (0..4 + count).map(pair).skip(4).collect()
}

/// Time `run` with each implementation that `choose` selects, true for Rust.
/// Both run the same machine code of the loop and the operation. Two closures
/// with equal bodies are compiled separately and differed by 3 percent.
pub(crate) fn compare<T, U: Debug + PartialEq>(
    name: &str,
    cases: &[T],
    repeats: usize,
    choose: impl Fn(bool),
    run: impl Fn(&T) -> U,
) {
    assert!(repeats > 0 && cases.len() >= 2 && cases.len().is_multiple_of(2));
    for (index, case) in cases.iter().enumerate() {
        let [makoto, rust] = [false, true].map(|rust| {
            choose(rust);
            run(case)
        });
        assert_eq!(makoto, rust, "{name} sample {index}");
    }
    let (left, right) = cases.split_at(cases.len() / 2);
    let [makoto, rust] = [false, true].map(|rust| {
        let choose = &choose;
        move || choose(rust)
    });
    let pairs = paired(30, [left, right], repeats, [&makoto, &rust], &run);
    // Time Rust against itself after the pairs and not between them. Code that
    // runs more often finds warmer caches and branch predictors, so a control in
    // between would favor Rust.
    let controls = paired(16, [left, right], repeats, [&rust, &rust], &run);
    let ops = left.len() * repeats;
    let all: Vec<_> = pairs.iter().collect();
    let ratio = |(m, r): &Pair| r.cpu / m.cpu;
    let cores = [("P", Core::Performance), ("E", Core::Efficiency)];
    let [fast, slow] = cores.map(|(_, core)| on(&pairs, core).len());
    let unknown = on(&pairs, Core::Unknown).len();
    println!(
        "KERNEL {name} pairs={} ops_per_batch={ops} cpu_makoto_ns={:.3} cpu_rust_ns={:.3} cpu_ratio={:.3} wall_makoto_ns={:.3} wall_rust_ns={:.3} wall_ratio={:.3} control_pairs={} control_ratio={:.3} performance_pairs={fast} efficiency_pairs={slow} mixed_pairs={}",
        pairs.len(),
        median(&all, |(m, _)| m.cpu),
        median(&all, |(_, r)| r.cpu),
        median(&all, ratio),
        median(&all, |(m, _)| m.wall),
        median(&all, |(_, r)| r.wall),
        median(&all, |(m, r)| r.wall / m.wall),
        controls.len(),
        median(&controls.iter().collect::<Vec<_>>(), ratio),
        pairs.len() - fast - slow - unknown,
    );
    for (label, core) in cores {
        let (pairs, controls) = (on(&pairs, core), on(&controls, core));
        if pairs.is_empty() {
            continue;
        }
        println!(
            "CORE {name} core={label} pairs={} cpu_makoto_ns={:.3} cpu_rust_ns={:.3} cpu_ratio={:.3} control_pairs={} control_ratio={:.3} cycle_ratio={:.3} makoto_instructions={:.1} rust_instructions={:.1}",
            pairs.len(),
            median(&pairs, |(m, _)| m.cpu),
            median(&pairs, |(_, r)| r.cpu),
            median(&pairs, ratio),
            controls.len(),
            median(&controls, ratio),
            median(&pairs, |(m, r)| r.cycles / m.cycles),
            median(&pairs, |(m, _)| m.instructions),
            median(&pairs, |(_, r)| r.instructions),
        );
    }
}
