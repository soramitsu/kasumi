//! Compare identical inputs in one executable. Report time on the calling
//! thread separately from elapsed time on a shared host, keep the core types
//! of a hybrid processor apart, and time Rust against itself as a control. The
//! same harness is in kasumi-query. Here each pair can also time another part
//! of a long list of inputs. A batch then stays short enough to finish on one
//! core of a loaded host.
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

// One machine-code copy of the loop for each value of COPY. An inlined loop
// would be compiled again for every call, with other registers and addresses.
#[inline(never)]
fn time<const COPY: u8, T, U>(cases: &[T], repeats: usize, kernel: &impl Fn(&T) -> U) -> Timing {
    // Distinguish the copies, so that they are not merged into one.
    black_box(COPY);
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

/// The part of the inputs that pair `i` times. The number of parts is odd, so
/// that each part is timed in both orders.
fn part<T>(cases: &[T], parts: usize, i: usize) -> &[T] {
    let size = cases.len() / parts;
    &cases[i % parts * size..][..size]
}

// Both halves are called from one place. Equal code at another depth of the
// stack took 4 percent longer in one query. Each half runs right after an
// untimed or timed batch of the other one with the same inputs. Without the
// first of these the second half alone found the inputs in the cache, and the
// ratios of one read were 1.2 in one order and 1.6 in the other.
fn paired(count: usize, halves: [&dyn Fn(usize) -> Timing; 2]) -> Vec<Pair> {
    let pair = |i: usize| {
        let mut timings = [None; 2];
        halves[1 - i % 2](i);
        for half in [i % 2, 1 - i % 2] {
            timings[half] = Some(halves[half](i));
        }
        let [a, b] = timings.map(Option::unwrap);
        (a, b)
    };
    (0..4 + count).map(pair).skip(4).collect()
}

// Time Rust against itself after the pairs and not between them. Code that
// runs more often finds warmer caches and branch predictors, so a control in
// between would favor Rust.
fn measure(
    name: &str,
    ops: usize,
    makoto: impl Fn(usize) -> Timing,
    rust: impl Fn(usize) -> Timing,
    control: impl Fn(usize) -> Timing,
) {
    let pairs = paired(30, [&makoto, &rust]);
    let controls = paired(16, [&control, &rust]);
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

/// Time two different operations. The control runs the Rust one in a second
/// copy of the loop, which shows what the placement of equal code changes.
pub(crate) fn compare<T, U: Debug + PartialEq>(
    name: &str,
    cases: &[T],
    [parts, repeats]: [usize; 2],
    makoto: impl Fn(&T) -> U,
    rust: impl Fn(&T) -> U,
) {
    assert!(repeats > 0 && parts % 2 == 1 && cases.len() / parts * parts == cases.len());
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(makoto(case), rust(case), "{name} sample {index}");
    }
    measure(
        name,
        cases.len() / parts * repeats,
        |i| time::<0, _, _>(part(cases, parts, i), repeats, &makoto),
        |i| time::<0, _, _>(part(cases, parts, i), repeats, &rust),
        |i| time::<1, _, _>(part(cases, parts, i), repeats, &rust),
    );
}

/// Time one operation with Makoto and with Rust chosen by its input. Both
/// run the same machine code of the loop and the operation. Two closures
/// with equal bodies are compiled separately and differed by 3 percent.
pub(crate) fn compare_inputs<S, T, U: Debug + PartialEq>(
    name: &str,
    cases: &[T],
    [parts, repeats]: [usize; 2],
    [makoto, rust]: [S; 2],
    run: impl Fn(&S, &T) -> U,
) {
    assert!(repeats > 0 && parts % 2 == 1 && cases.len() / parts * parts == cases.len());
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(
            run(&makoto, case),
            run(&rust, case),
            "{name} sample {index}"
        );
    }
    let timed = |input: &S, i: usize| {
        // Hide which input this is, so that no copy is specialized for it.
        let input = black_box(input);
        time::<0, _, _>(part(cases, parts, i), repeats, &|case: &T| run(input, case))
    };
    measure(
        name,
        cases.len() / parts * repeats,
        |i| timed(&makoto, i),
        |i| timed(&rust, i),
        |i| timed(&rust, i),
    );
}
