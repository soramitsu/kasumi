//! Compare identical inputs in one executable. Report time on the calling
//! thread separately from elapsed time on a shared host, keep the core types
//! of a hybrid processor apart, and time Rust against itself as a control.
use std::{fmt::Debug, hint::black_box, time::Instant};

// Each synchronous fixture changes one implementation at a time. Keep
// selectors local to the test thread and restore them even on unwinding.
#[cfg(any(
    feature = "learned-scan",
    feature = "makoto-exact",
    feature = "makoto-rank",
    feature = "makoto-counts",
    feature = "makoto-topk",
    feature = "makoto-predicate",
    feature = "makoto-joint"
))]
mod query {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Component {
        #[cfg(feature = "learned-scan")]
        Learned,
        #[cfg(feature = "makoto-exact")]
        Arithmetic,
        #[cfg(feature = "makoto-rank")]
        Ranking,
        #[cfg(feature = "makoto-counts")]
        Counts,
        // Keep every other grouped-count operation on its Makoto path.
        #[cfg(feature = "makoto-counts")]
        CountDirection,
        #[cfg(feature = "makoto-counts")]
        CountRequest,
        #[cfg(feature = "makoto-counts")]
        CountIntake,
        #[cfg(feature = "makoto-counts")]
        CountTally,
        #[cfg(feature = "makoto-counts")]
        CountHistogram,
        #[cfg(feature = "makoto-counts")]
        CountPrefix,
        #[cfg(feature = "makoto-counts")]
        CountRemaining,
        #[cfg(feature = "makoto-counts")]
        CountResidual,
        #[cfg(feature = "makoto-counts")]
        CountOffset,
        #[cfg(feature = "makoto-counts")]
        CountEligibility,
        #[cfg(feature = "makoto-counts")]
        CountTiny,
        #[cfg(feature = "makoto-counts")]
        CountShort,
        #[cfg(feature = "makoto-counts")]
        CountShared,
        #[cfg(feature = "makoto-counts")]
        CountTail,
        #[cfg(feature = "makoto-counts")]
        CountSchedule,
        #[cfg(feature = "makoto-counts")]
        CountSeed,
        #[cfg(feature = "makoto-counts")]
        CountSample,
        #[cfg(feature = "makoto-counts")]
        CountBin,
        #[cfg(feature = "makoto-counts")]
        CountMixed,
        #[cfg(feature = "makoto-counts")]
        CountRun,
        #[cfg(feature = "makoto-counts")]
        CountOrdinal,
        #[cfg(feature = "makoto-counts")]
        CountPartition,
        #[cfg(feature = "makoto-counts")]
        CountPrepaid,
        #[cfg(feature = "makoto-counts")]
        CountPageSort,
        #[cfg(feature = "makoto-counts")]
        CountSparseCutoff,
        #[cfg(feature = "makoto-counts")]
        CountSparseSingle,
        #[cfg(feature = "makoto-counts")]
        CountSparseBelow,
        #[cfg(feature = "makoto-counts")]
        CountSparseMultiple,
        #[cfg(feature = "makoto-counts")]
        CountPostingBounds,
        #[cfg(feature = "makoto-counts")]
        CountPostingRepeated,
        #[cfg(feature = "makoto-counts")]
        CountPostingScalar,
        #[cfg(feature = "makoto-counts")]
        CountPostingEqual,
        #[cfg(feature = "makoto-counts")]
        CountPostingCutoff,
        #[cfg(feature = "makoto-counts")]
        CountPostingCoverage,
        #[cfg(feature = "makoto-counts")]
        CountPageFull,
        #[cfg(feature = "makoto-counts")]
        CountPageResume,
        #[cfg(feature = "makoto-counts")]
        CountProbeNonempty,
        #[cfg(feature = "makoto-counts")]
        CountProbeSize,
        #[cfg(feature = "makoto-counts")]
        CountRangeVisit,
        #[cfg(feature = "makoto-counts")]
        CountRangeRows,
        #[cfg(feature = "makoto-counts")]
        CountRangeValues,
        #[cfg(feature = "makoto-counts")]
        CountRangeLimit,
        #[cfg(feature = "makoto-counts")]
        CountRowBatch,
        #[cfg(feature = "makoto-counts")]
        CountRowSum,
        #[cfg(feature = "makoto-counts")]
        CountRowLimit,
        #[cfg(feature = "makoto-counts")]
        CountRowRoute,
        #[cfg(feature = "makoto-counts")]
        CountRowEdge,
        #[cfg(feature = "makoto-counts")]
        CountRowPresent,
        #[cfg(feature = "makoto-counts")]
        CountRowOutside,
        #[cfg(feature = "makoto-counts")]
        CountRowNet,
        #[cfg(feature = "makoto-counts")]
        CountCandidateEstimate,
        #[cfg(feature = "makoto-counts")]
        CountCandidateReplace,
        #[cfg(feature = "makoto-counts")]
        CountCandidateShorter,
        #[cfg(feature = "makoto-counts")]
        CountCandidateLimit,
        #[cfg(feature = "makoto-counts")]
        CountBooleanSwap,
        #[cfg(feature = "makoto-counts")]
        CountBooleanWalk,
        #[cfg(feature = "makoto-counts")]
        CountBooleanLimit,
        #[cfg(feature = "makoto-counts")]
        CountBooleanMinus,
        #[cfg(feature = "makoto-counts")]
        CountBooleanHalf,
        #[cfg(feature = "makoto-counts")]
        CountBooleanStop,
        #[cfg(feature = "makoto-counts")]
        CountNarrowCutoff,
        #[cfg(feature = "makoto-counts")]
        CountNarrowEstimate,
        #[cfg(feature = "makoto-counts")]
        CountEstimateLimit,
        #[cfg(feature = "makoto-counts")]
        CountEstimateAdd,
        #[cfg(feature = "makoto-counts")]
        CountEstimateStop,
        #[cfg(feature = "makoto-counts")]
        CountEstimateBroad,
        #[cfg(feature = "makoto-counts")]
        CountCardMin,
        #[cfg(feature = "makoto-counts")]
        CountCardSum,
        #[cfg(feature = "makoto-counts")]
        CountCardCap,
        #[cfg(feature = "makoto-counts")]
        CountCardList,
        #[cfg(feature = "makoto-counts")]
        CountCardRoute,
        #[cfg(feature = "makoto-counts")]
        CountCardMissing,
        #[cfg(feature = "makoto-counts")]
        CountCardAbsent,
        #[cfg(feature = "makoto-counts")]
        CountConjunctPass,
        #[cfg(feature = "makoto-counts")]
        CountConjunctBudget,
        #[cfg(feature = "makoto-counts")]
        CountConjunctCompare,
        #[cfg(feature = "makoto-counts")]
        CountStoredStop,
        #[cfg(feature = "makoto-counts")]
        CountStoredAdopt,
        #[cfg(feature = "makoto-counts")]
        CountStoredLimit,
        #[cfg(feature = "makoto-counts")]
        CountLeafLimit,
        #[cfg(feature = "makoto-counts")]
        CountLeafMode,
        #[cfg(feature = "makoto-counts")]
        CountLeafOrder,
        #[cfg(feature = "makoto-counts")]
        CountLeafPartial,
        #[cfg(feature = "makoto-counts")]
        CountPrimarySet,
        #[cfg(feature = "makoto-counts")]
        CountPrimaryList,
        #[cfg(feature = "makoto-counts")]
        CountPrimaryGrow,
        #[cfg(feature = "makoto-counts")]
        CountPrimaryFinish,
        #[cfg(feature = "makoto-counts")]
        CountPrimaryUniverse,
        #[cfg(feature = "makoto-counts")]
        CountPrimaryResident,
        #[cfg(feature = "makoto-topk")]
        TopK,
        #[cfg(feature = "makoto-predicate")]
        Predicate,
        #[cfg(feature = "makoto-joint")]
        Joint,
    }

    thread_local! {
        static RUST: std::cell::Cell<Option<Component>> = const { std::cell::Cell::new(None) };
    }

    // Read once when choosing among several components. Short-circuiting
    // multiple use_rust() calls can charge just one side for an extra read.
    pub(crate) fn reference() -> Option<Component> {
        RUST.get()
    }

    impl Component {
        pub(crate) fn use_rust(self) -> bool {
            reference() == Some(self)
        }

        pub(crate) fn with_rust<T>(self, rust: bool, run: impl FnOnce() -> T) -> T {
            struct Restore(Option<Component>);
            impl Drop for Restore {
                fn drop(&mut self) {
                    RUST.set(self.0);
                }
            }
            let _guard = Restore(RUST.replace(rust.then_some(self)));
            run()
        }

        /// Time one operation with this component in Makoto and in Rust.
        #[cfg(any(
            feature = "learned-scan",
            feature = "makoto-exact",
            feature = "makoto-counts",
            feature = "makoto-topk"
        ))]
        pub(crate) fn compare<T, U: std::fmt::Debug + PartialEq>(
            self,
            name: &str,
            cases: &[T],
            repeats: usize,
            run: impl Fn(&T) -> U,
        ) {
            super::compare_inputs(name, cases, repeats, [false, true], |&rust, case| {
                self.with_rust(rust, || run(case))
            });
        }
    }
}
#[cfg(any(
    feature = "learned-scan",
    feature = "makoto-exact",
    feature = "makoto-rank",
    feature = "makoto-counts",
    feature = "makoto-topk",
    feature = "makoto-predicate",
    feature = "makoto-joint"
))]
pub(crate) use query::Component::*;
#[cfg(feature = "makoto-counts")]
pub(crate) use query::{Component, reference};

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

// Both halves are called from one place. Equal code at another depth of the
// stack took 4 percent longer in one query.
fn paired(count: usize, halves: [&dyn Fn() -> Timing; 2]) -> Vec<Pair> {
    let pair = |i: usize| {
        let mut timings = [None; 2];
        for half in [i % 2, 1 - i % 2] {
            timings[half] = Some(halves[half]());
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
    makoto: impl Fn() -> Timing,
    rust: impl Fn() -> Timing,
    control: impl Fn() -> Timing,
) {
    let pairs = paired(30, [&makoto, &rust]);
    let controls = paired(15, [&control, &rust]);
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
#[cfg(any(
    feature = "learned-scan",
    feature = "makoto-tuples",
    feature = "makoto-decimal",
    feature = "makoto-exact",
    feature = "makoto-rank",
    feature = "makoto-counts",
    feature = "makoto-topk"
))]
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
    measure(
        name,
        cases.len() * repeats,
        || time::<0, _, _>(cases, repeats, &makoto),
        || time::<0, _, _>(cases, repeats, &rust),
        || time::<1, _, _>(cases, repeats, &rust),
    );
}

/// Time one operation with Makoto and with Rust chosen by its input. Both
/// run the same machine code of the loop and the operation. Two closures
/// with equal bodies are compiled separately and differed by 3 percent.
#[cfg(any(
    feature = "learned-scan",
    feature = "makoto-exact",
    feature = "makoto-counts",
    feature = "makoto-topk",
    feature = "makoto-predicate",
    feature = "makoto-joint"
))]
pub(crate) fn compare_inputs<S, T, U: Debug + PartialEq>(
    name: &str,
    cases: &[T],
    repeats: usize,
    [makoto, rust]: [S; 2],
    run: impl Fn(&S, &T) -> U,
) {
    assert!(!cases.is_empty() && repeats > 0);
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(
            run(&makoto, case),
            run(&rust, case),
            "{name} sample {index}"
        );
    }
    let timed = |input: &S| {
        // Hide which input this is, so that no copy is specialized for it.
        let input = black_box(input);
        time::<0, _, _>(cases, repeats, &|case: &T| run(input, case))
    };
    measure(
        name,
        cases.len() * repeats,
        || timed(&makoto),
        || timed(&rust),
        || timed(&rust),
    );
}
