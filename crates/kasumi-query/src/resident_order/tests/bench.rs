//! cargo test -p kasumi-query --release --lib bench_resident_order -- --ignored --nocapture
use super::*;
use std::time::Instant;

// Wall time includes scheduling delays on shared hosts.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn cpu_ms() -> f64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: t is writable for the duration of clock_gettime.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    assert_eq!(status, 0);
    t.tv_sec as f64 * 1e3 + t.tv_nsec as f64 * 1e-6
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn cpu_ms() -> f64 {
    f64::NAN
}

#[test]
#[ignore = "paired release-mode indexed sort benchmark"]
fn bench_resident_order() {
    const PAIRS: usize = 11;
    const PAGE: usize = 16;
    for (count, distinct, direction) in [
        (1_024, 1_024, Direction::Desc),
        (50_000, 32, Direction::Asc),
        (50_000, 50_000, Direction::Desc),
    ] {
        let rows = collection(
            &[("/n", ScalarType::Number)],
            (0..count).map(|i| json!({"n":(i*7919)%distinct, "label": format!("invoice-{i:05}")})),
        );
        let source = Source::new(&rows);
        let mut query = QueryRequest::new("docs").limit(PAGE).select(["/label"]);
        query.sort.push(Sort {
            field: "/n".into(),
            direction,
        });
        let bound = PageBound {
            rows: PAGE,
            bytes: Limits::default().max_result_bytes,
        };
        let token = QueryCancellation::default();
        let mut samples = [[[0.0; PAIRS]; 2]; 2];
        let mut peak = [0; 2];
        let mut expected = None;
        // Warm both paths, then alternate which runs first. Each invocation
        // includes reserving and retaining every remaining ID, version and score.
        for pair in 0..=PAIRS {
            for plan in [pair % 2, 1 - pair % 2] {
                let mut memory = query_memory();
                let mut run = || {
                    let cpu = cpu_ms();
                    let start = Instant::now();
                    let output = page(&source, &query, bound, count, &token, &mut memory).unwrap();
                    let wall = start.elapsed().as_secs_f64() * 1e3;
                    (wall, cpu_ms() - cpu, output)
                };
                let (wall, cpu, result) = if plan == 0 { reference(run) } else { run() };
                assert_eq!(
                    source.reads.get(),
                    if plan == 0 { count + PAGE } else { PAGE }
                );
                assert_eq!(result.0.rows.len(), PAGE);
                assert_eq!(result.1.len(), count - PAGE);
                if let Some(previous) = &expected {
                    assert_eq!(&result, previous);
                } else {
                    expected = Some(result);
                }
                peak[plan] = memory.peak_bytes();
                if pair != 0 {
                    samples[plan][0][pair - 1] = wall;
                    samples[plan][1][pair - 1] = cpu;
                }
            }
        }
        let [[old_wall, old_cpu], [new_wall, new_cpu]] = samples.map(|plan| {
            plan.map(|mut times| {
                times.sort_by(f64::total_cmp);
                times[PAIRS / 2]
            })
        });
        eprintln!(
            "rows={count} distinct={distinct} {direction:?} page={PAGE} pairs={PAIRS} median_ms document_wall={old_wall:.3} indexed_wall={new_wall:.3} wall_ratio={:.2} document_cpu={old_cpu:.3} indexed_cpu={new_cpu:.3} cpu_ratio={:.2} peak_bytes={peak:?}",
            old_wall / new_wall,
            old_cpu / new_cpu
        );
    }
}
