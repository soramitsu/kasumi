//! cargo test -p kasumi-query --release --lib bench_resident_aggregates -- --ignored --nocapture
use super::*;
use std::{hint::black_box, time::Instant};

// Separate time on the query thread from scheduling delays on a shared host.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn thread_us() -> f64 {
    let mut clock = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: clock is writable for the duration of the call.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut clock) };
    assert_eq!(status, 0);
    clock.tv_sec as f64 * 1e6 + clock.tv_nsec as f64 / 1e3
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn thread_us() -> f64 {
    f64::NAN
}

#[test]
#[ignore = "paired release-mode whole-collection aggregate benchmark"]
fn bench_resident_aggregates() {
    const ROWS: usize = 50_000;
    const PAIRS: usize = 11;
    let rows = fixture((0..ROWS).map(|i| {
        let mut body = json!({
            "seq": i,
            "n": i % (ROWS / 4),
            "d": format!("{}.125", (i % 32) as i64 - 16),
        });
        match i % 4 {
            0 => body["tags"] = json!(["a", "b", "a"]),
            1 => body["tags"] = json!([]),
            2 => body["tags"] = Value::Null,
            _ => {}
        }
        body
    }));
    let indexes = QueryIndexes::build_fixture(&rows).unwrap();
    let limits = Limits::default();
    let base = QueryRequest::new("docs");
    let totals = |path: &str| {
        base.clone()
            .aggregate("sum", Aggregation::sum(path))
            .aggregate("avg", Aggregation::avg(path, 3))
    };
    for (name, query, batch, reads) in [
        (
            "count_array",
            base.clone().aggregate("n", Aggregation::count_of("/tags")),
            2048,
            0,
        ),
        (
            "extrema_50000",
            base.clone()
                .aggregate("min", Aggregation::min("/seq"))
                .aggregate("max", Aggregation::max("/seq")),
            1024,
            0,
        ),
        ("totals_32", totals("/d"), 512, 0),
        ("totals_12500", totals("/n"), 4, 0),
        ("fallback_50000", totals("/seq"), 1, ROWS),
    ] {
        // Compare complete serialized responses and verify reads outside timing.
        let response = compare(&indexes, &rows, &query, reads);
        let sample = |runs: usize| {
            let start = Instant::now();
            let cpu = thread_us();
            for _ in 0..runs {
                black_box(
                    indexes
                        .execute_fixture(&rows, black_box(&query), &limits)
                        .unwrap(),
                );
            }
            [thread_us() - cpu, start.elapsed().as_secs_f64() * 1e6].map(|t| t / runs as f64)
        };
        let mut scan = [[0.0; 2]; PAIRS];
        let mut planned = [[0.0; 2]; PAIRS];
        for i in 0..PAIRS {
            if i % 2 == 0 {
                scan[i] = documents(|| sample(1));
                planned[i] = sample(batch);
            } else {
                planned[i] = sample(batch);
                scan[i] = documents(|| sample(1));
            }
        }
        let medians = |samples: [[f64; 2]; PAIRS]| {
            [0, 1].map(|clock| {
                let mut values = samples.map(|pair| pair[clock]);
                values.sort_by(f64::total_cmp);
                values[PAIRS / 2]
            })
        };
        let [before, before_wall] = medians(scan);
        let [after, after_wall] = medians(planned);
        eprintln!(
            "{name} rows={ROWS} pairs={PAIRS} batch={batch} reads={reads} scan_cpu_us={before:.3} planned_cpu_us={after:.3} cpu_ratio={:.2} scan_wall_us={before_wall:.3} planned_wall_us={after_wall:.3} values={}",
            before / after,
            response.aggregates[0]["values"]
        );
    }
}
