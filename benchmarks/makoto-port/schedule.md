# Posting run scheduling and seed accounting

The [Makoto probe](../../crates/kasumi-query/makoto/schedule/src/schedule.mkt)
reached **1.000× Rust** after changing the order of its two
conditions. The first version measured 0.915–0.921×. Across six complete
queries, switching only the schedule gave 0.999–1.002× and switching
only the seed increment gave 0.999–1.000× in the full suite.

These are paired Rust / Makoto thread CPU time ratios on an Apple M2
Ultra running macOS 27.3 with rustc 1.97.1 and LLVM 22.1.6. Above one
favors Makoto. Each cell gives the range of case medians across four
input distributions, eight posting walks or six queries. The
[harness](../../crates/kasumi-query/src/paired_bench.rs) compares outputs
before timing, discards four warmup pairs and alternates order across
30 measured pairs. Each case uses seven processes per build. The host
was heavily loaded. Small differences can come from scheduling or
code layout. These queries use resident documents.

| Component | Zero first | Bits first | Balanced selectors | Full suite |
| --- | ---: | ---: | ---: | ---: |
| Probe | 0.915–0.921 | 1.000 | 1.000 | 1.000 |
| Advance or reset | 0.998–1.004 | 0.994–1.003 | 0.991–1.004 | 0.998–1.002 |
| Add the seed | 1.000 | 1.000 | 0.999–1.000 | 1.000 |
| C probe | 0.460–0.461 | 0.460–0.461 | 0.460–0.461 | 0.460–0.461 |
| C advance | 0.625–0.628 | 0.613–0.675 | 0.614–0.624 | 0.582–0.615 |
| C seed | 0.448–0.458 | 0.446–0.463 | 0.446–0.586 | 0.446–0.658 |
| Walk, schedule only | 0.978–1.015 | 0.984–1.030 | 0.985–1.000 | 0.987–1.000 |
| Walk, seed only | 1.000–1.002 | 0.998–1.003 | 0.985–1.000 | 0.985–1.000 |
| Walk, all operations | 0.828–1.144 | 0.816–1.032 | 0.985–1.223 | 0.986–1.202 |
| Query, schedule only | 1.000 | 1.000–1.001 | 0.999–1.001 | 0.999–1.002 |
| Query, seed only | 0.999–1.001 | 1.000 | 1.000–1.001 | 0.999–1.000 |
| Query, all operations | 0.888–1.000 | 0.876–1.000 | 0.996–1.003 | 0.999–1.004 |

The first two columns use the same test harness. The third changes
only test dispatch. The last column is the [1,344-case suite](before-sample.txt)
at this milestone. The [latest suite](README.md#posting-run-scheduling)
also exercises the ported sampling decisions and retains the sampled
IDs in the walk result.

## Probe order

A power of two has exactly one set bit. Clearing the lowest set bit
therefore leaves zero. The test also accepts zero unless it has a
separate nonzero condition. Testing the bits first is safe at zero
because subtraction wraps. The [contract](../../crates/kasumi-query/makoto/schedule/src/schedule.spec.mkt)
and [Lean check](../../verification/lean/Kasumi/GroupSchedule.lean)
cover this boundary and the saturation of the opportunity counter.

In the original build ARM64 used a separate comparison and select
for zero. In the revised version rustc emits the same instructions
for each pair of standalone Rust and inline Makoto operations. In
the assembly below it aliases all three Rust symbols to their Makoto
counterparts. This comparison isolates scalar code generation. It
does not measure dictionary lookup or posting iteration.

## Benchmark selectors

One ID has no tail. Neither path can perform a probe or add a seed
to a verified tail. Yet the all-operations comparison on this case
changed from 0.816 to 0.985 when we changed only the test
selectors. The long query changed from 0.876 to 0.996.

The previous test harness could short-circuit after reading one
thread-local setting on the Rust side. It read the setting again
on the Makoto side. [The harness](../../crates/kasumi-query/src/paired_bench.rs)
now exposes the selected component in one read. The schedule, tail
increment and membership checks each use that value for all their
choices. Production builds omit these selectors.

## Reproduce

Read the [zero-first](schedule-control.txt), [bits-first](schedule-selector.txt)
and [balanced](schedule-replay.txt) runs with the commands below. Add
`--clock wall` to see elapsed time.

```sh
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --schedule-control
python3 -B "$summary" --schedule-selector
python3 -B "$summary" --schedule-replay
python3 -B "$summary" --before-sample
python3 -B "$summary" --schedule
```

To repeat the comparison on the current tree, use three disposable
copies with independent Cargo targets. Apply [the selector patch](schedule-selector.patch)
with `patch -p1 < benchmarks/makoto-port/schedule-selector.patch` in
the first two copies. In the first copy also apply [the zero-first
probe](schedule-control.patch) with
`patch -p1 < benchmarks/makoto-port/schedule-control.patch` and regenerate
the schedule with `--write` using the [Makoto tools](../../crates/kasumi-query/makoto/README.md#reproduce).
The patches are diagnostic. The Lean source checks track the current
code. Run these commands in each copy.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_schedule -- --ignored --nocapture --test-threads=1 \
        >"target/schedule-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --schedule target/schedule-[1-7].log
```

To inspect the optimized standalone operations, run this in the
unmodified copy.

```sh
set -eu
mkdir -p target/schedule
cat > target/schedule/steps.rs <<'RS'
mod inline {
    include!("../../crates/kasumi-query/makoto/schedule/inline.rs");
}
#[unsafe(no_mangle)]
pub fn rust_probe(q: usize) -> bool { q.is_power_of_two() }
#[unsafe(no_mangle)]
pub fn makoto_probe(q: usize) -> bool {
    inline::makoto_6kasumi_8schedule_probe(q as u64) != 0
}
#[unsafe(no_mangle)]
pub fn rust_advance(q: usize, run: u64) -> usize {
    if run == 1 { q.saturating_add(1) } else { 1 }
}
#[unsafe(no_mangle)]
pub fn makoto_advance(q: usize, run: u64) -> usize {
    inline::makoto_6kasumi_8schedule_advance(q as u64, run) as usize
}
#[unsafe(no_mangle)]
pub fn rust_seed(tail: u64) -> u64 { tail + 1 }
#[unsafe(no_mangle)]
pub fn makoto_seed(tail: u64) -> u64 { inline::makoto_6kasumi_8schedule_seed(tail) }
RS
rustc --edition 2024 -O --crate-type lib --emit asm target/schedule/steps.rs -o target/schedule/steps.s
cat target/schedule/steps.s
```
