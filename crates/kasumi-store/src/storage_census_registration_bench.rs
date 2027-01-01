//! cargo test --release -p kasumi-store --lib bench_census_registration -- --ignored --nocapture
use super::*;
use crate::test_utils::TestDiskMemory;
use std::time::{Duration, Instant};

thread_local! {
    static LINEAR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// Only the source of candidates changes. The original linear scan and the
// bitmap scan exercise the same real admission, construction and retirement.
pub(super) fn select_scan<'a>(
    census: &'a StorageCensus,
    mut candidates: impl Iterator<Item = (usize, &'a Slot)>,
) -> impl Iterator<Item = (usize, &'a Slot)> {
    let reference = LINEAR.get();
    let mut all = census.slots.iter().enumerate();
    std::iter::from_fn(move || {
        if reference {
            all.next()
        } else {
            candidates.next()
        }
    })
}

struct Payload<const NATIVE: bool>(usize);
impl<const NATIVE: bool> StoragePayload for Payload<NATIVE> {
    const KIND: StorageOwnerKind = if NATIVE {
        StorageOwnerKind::Database
    } else {
        StorageOwnerKind::Reader
    };

    fn drive(&self) -> bool {
        true
    }
}

// Report the calling thread's CPU time as well as wall time on shared hosts.
fn thread_cpu() -> Duration {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: t is writable for the entire clock_gettime call.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    assert_eq!(status, 0);
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

fn sample<const NATIVE: bool>(
    memory: &Arc<TestDiskMemory>,
    occupied: usize,
    linear: bool,
    count: usize,
) -> (Duration, Duration) {
    let census = memory.storage_census();
    let before = memory.snapshot();
    let mut generation = 0;
    LINEAR.set(linear);
    let start = Instant::now();
    let cpu = thread_cpu();
    for i in 0..count {
        let owner = if NATIVE {
            census
                .register_native(memory.clone(), 0, |_| Payload::<NATIVE>(i))
                .unwrap()
        } else {
            census
                .register(memory.clone(), 0, || Payload::<NATIVE>(i))
                .unwrap()
        };
        // Both scans must return the same slot, payload and disposition.
        // Owner generations are process-wide and must be fresh on each reuse.
        assert_eq!(owner.id().index, occupied);
        assert!(owner.id().generation > generation);
        generation = owner.id().generation;
        assert_eq!(owner.owner().0, i);
        assert_eq!(owner.retire(), StorageCensusDisposition::Retired);
    }
    let elapsed = (thread_cpu() - cpu, start.elapsed());
    LINEAR.set(false);
    let mut expected = before;
    expected.attempts += count as u64;
    assert_eq!(memory.snapshot(), expected);
    assert!(census.occupied_indices().eq(0..occupied));
    elapsed
}

fn compare<const NATIVE: bool>(memory: &Arc<TestDiskMemory>, occupied: usize) {
    const PAIRS: usize = 9;
    const COUNT: usize = 4096;
    let mut linear = [(Duration::ZERO, Duration::ZERO); PAIRS];
    let mut bitmap = linear;
    for reference in [true, false] {
        sample::<NATIVE>(memory, occupied, reference, 256);
    }
    for i in 0..PAIRS {
        for reference in [i % 2 == 0, i % 2 != 0] {
            let times = if reference { &mut linear } else { &mut bitmap };
            times[i] = sample::<NATIVE>(memory, occupied, reference, COUNT);
        }
    }
    let median_ns = |mut times: [Duration; PAIRS]| {
        times.sort_unstable();
        times[PAIRS / 2].as_nanos() as f64 / COUNT as f64
    };
    let old = median_ns(linear.map(|(cpu, _)| cpu));
    let new = median_ns(bitmap.map(|(cpu, _)| cpu));
    let old_wall = median_ns(linear.map(|(_, wall)| wall));
    let new_wall = median_ns(bitmap.map(|(_, wall)| wall));
    let path = if NATIVE { "native" } else { "ordinary" };
    println!(
        "{path} occupied={occupied} pairs={PAIRS} count={COUNT} cpu_linear_ns={old:.1} cpu_bitmap_ns={new:.1} cpu_speedup={:.2}x wall_linear_ns={old_wall:.1} wall_bitmap_ns={new_wall:.1}",
        old / new
    );
}

#[test]
#[ignore = "paired release-mode census registration benchmark"]
fn bench_census_registration() {
    let memory = TestDiskMemory::new(64 << 20, 2049);
    let census = memory.storage_census();
    let mut held = Vec::new();
    for occupied in [0, 1, 16, 64, 256, 1024, 2048] {
        while held.len() < occupied {
            let owner = census
                .register(memory.clone(), 0, || Payload::<false>(held.len()))
                .unwrap();
            assert_eq!(owner.id().index, held.len());
            held.push(owner);
        }
        compare::<false>(&memory, occupied);
        compare::<true>(&memory, occupied);
    }
    for owner in held {
        assert_eq!(owner.retire(), StorageCensusDisposition::Retired);
    }
    assert_eq!(memory.snapshot().live_reservations, 0);
    assert_eq!(memory.snapshot().used_bytes, 0);
    assert_eq!(census.occupied_indices().count(), 0);
}
