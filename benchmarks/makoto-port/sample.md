# Eight-seed sampling

The [sampling decisions](../../crates/kasumi-query/makoto/sample/README.md)
measured **1.000–1.001× Rust** across six grouped queries when
only sampling changed. A [separate repeat](sample-replay.txt) gave
0.999–1.002×. The [original full suite](before-totals.txt) used the
same executable. The [current tables](README.md#eight-seed-sampling) include 24 scalar cases,
16 posting walks and 12 complete queries.

The first eight seeds determine whether to keep reading in posting
order. A single run that saves a read ends sampling for the entire
query. If no run saves a read, the collector sorts the eight saved IDs
and skips them during a global merge. The collector starts this sample
only if at least one result could remain after the eight reads.

| Decision | Full suite | Focused repeat |
| --- | ---: | ---: |
| Start above eight | 0.999–1.001 | 1.000 |
| Record or stop | 1.000 | 1.000 |
| Sample full | 0.999–1.000 | 1.000 |
| C start | 0.455–0.457 | 0.456–0.457 |
| C record | 0.505 | 0.505–0.619 |
| C full | 0.457–0.458 | 0.456–0.457 |
| Walk, sampling only | 0.999–1.000 | 1.000–1.002 |
| Walk, all operations | 0.997–1.007 | 0.997–1.010 |
| Query, sampling only | 1.000–1.001 | 0.999–1.002 |
| Query, all operations | 1.000–1.002 | 1.000–1.002 |

Each cell is the range of median paired Rust / Makoto thread CPU ratios
across four scalar distributions, eight walks or six queries. Above one
favors Makoto. The [harness](../../crates/kasumi-query/src/paired_bench.rs)
checks outputs, warms up on four pairs and times 30 pairs in alternating
order. Each suite used seven processes. The full suite ran up to three
single-threaded processes at a time. The focused repeat ran the seven
processes sequentially on the same shared host. Elapsed measurements
include scheduling delays.

## Reference and coverage

The Rust scalar reference uses the same total interface as the
[generated code](../../crates/kasumi-query/makoto/sample/inline.rs).
Recording a singleton returns the new length. A hit or a full buffer
returns zero. The Rust host retains the previous length on a stop.
[An independent copy of the original loop](../../crates/kasumi-query/src/group_counts/runs/sample/kernels.rs)
checks every pattern of singleton and longer runs in the first eight
positions, including later singletons after an early hit.
[The proof](../../verification/lean/Kasumi/GroupSample.lean) assumes a
stream of completed, positive runs. The query checks include actual
dictionary lookups, the eight-ID merge, read order and candidate limits.

The run and query fixtures use the [balanced test selectors](schedule.md#benchmark-selectors).
The [earlier 1,344 cases](before-sample.txt) predate the sampling port.
The new posting walk returns all saved IDs as well as counts and pending
opportunities. Its extra output changes the work in the timing loop.
Use within-build pairs to compare implementations.

## Reproduce

Use the [full suite instructions](README.md#reproduce) for the published
build. To repeat these 52 measurements separately in the Kasumi root,
run the following.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_sample -- --ignored --nocapture --test-threads=1 \
        >"target/sample-$i.log" 2>&1
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --sample target/sample-[1-7].log
python3 -B "$summary" --before-totals | grep '^| sample_'
python3 -B "$summary" --sample
python3 -B "$summary" --sample-replay
python3 -B "$summary" --sample-replay --clock wall
```

On an Apple M2 Ultra with macOS 27.3, rustc 1.97.1 and LLVM 22.1.6
emitted one body for each pair of standalone functions. The three Rust
symbols alias the corresponding inline Makoto symbols. The [C timings](README.md#sampling-decisions)
also include the external call. Inspect the standalone code with this command.

```sh
set -eu
mkdir -p target/sample
cat > target/sample/steps.rs <<'RS'
#[allow(dead_code)]
mod inline {
    include!("../../crates/kasumi-query/makoto/sample/inline.rs");
}
#[unsafe(no_mangle)]
pub fn rust_start(n: usize) -> bool { n > 8 }
#[unsafe(no_mangle)]
pub fn makoto_start(n: usize) -> bool {
    inline::predicate_makoto_6kasumi_6sample_start(n as u64)
}
#[unsafe(no_mangle)]
pub fn rust_record(len: usize, run: u64) -> usize {
    if run > 1 || len >= 8 { 0 } else { len + 1 }
}
#[unsafe(no_mangle)]
pub fn makoto_record(len: usize, run: u64) -> usize {
    inline::makoto_6kasumi_6sample_record(len as u64, run) as usize
}
#[unsafe(no_mangle)]
pub fn rust_full(len: usize) -> bool { len == 8 }
#[unsafe(no_mangle)]
pub fn makoto_full(len: usize) -> bool {
    inline::predicate_makoto_6kasumi_6sample_full(len as u64)
}
RS
rustc --edition 2024 -O --crate-type lib --emit asm target/sample/steps.rs -o target/sample/steps.s
cat target/sample/steps.s
```
