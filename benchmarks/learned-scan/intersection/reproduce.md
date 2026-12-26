# Reproducing the native intersection benchmark

Start in the Kasumi root with the Makoto 0.2 development tools available in the sibling Makoto checkout. The [recorded Kamotsu build](build.txt) identifies the toolchain. The test machine was an Apple M2 Ultra with a stack limit of 8,176 KiB. The in-memory benchmark uses large fixed arrays.

The commands below create disposable package copies. The logic for the library, tests, index construction, benchmark, timing and reports is native Makoto. The shell assembles source files, invokes the tools and compares outputs.

## Library and checks

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
src="$PWD/crates/kasumi-query/makoto/intersection"
evidence="$PWD/benchmarks/learned-scan/intersection"
work=$(mktemp -d)
cp -R "$src" "$work/lib"
cd "$work/lib"
kamotsu --package . check
kamotsu --package . test --native
kamotsu --package . build --release --unreviewed
kamotsu --package checks build --release --unreviewed
checks/target/release/scanchecks > "$work/checks.txt"
cmp "$work/checks.txt" "$evidence/checks.txt"
~~~

The two negative proof checks are reproducible by changing one line at a time in a separate copy of the library and running `kamotsu --package . check`. In `classify`, replace `id <= both[1]` with `id < both[1]` for the first mutation. In a clean copy remove `!listed[3] &&` from the fourth rejection condition. Both checks should report an open postcondition for `windows::classify`.

## Calibration

The validation program shares the benchmark's actual fixture, field model, indexes and execution functions. Replace the audit and timing section with the [validation entry point](../../../crates/kasumi-query/makoto/intersection/bench/validation.mkt) in a temporary sibling package.

~~~sh
mkdir -p validation/src
cp bench/validation.toml validation/Kamotsu.toml
sed '/^\/\/ Audit each bit/,$d' bench/src/main.mkt > validation/src/main.mkt
cat bench/validation.mkt >> validation/src/main.mkt
kamotsu --package validation build --release --unreviewed
validation/target/release/scanvalidation > "$work/validation.txt"
cmp "$work/validation.txt" "$evidence/validation.txt"
~~~

The first section of validation.txt gives the original single-day, three-day and out-of-domain queries. The record generator is checked against the sequential arrival and delay calculation. Model checks cover merge ties, stale exceptions, the 16-slot boundary, outlier thresholds, unsigned limits and 14,400 coverage probes. The posting checks compare 684 result sets against direct scans. The validation binary exits nonzero if a check fails.

## Work and timings

~~~sh
kamotsu --package bench build --release --unreviewed
kamotsu --package report build --release --unreviewed
run=bench/target/release/scanbench
report=report/target/release/scanreport
"$run" a > "$work/audit.csv"
cmp "$work/audit.csv" "$evidence/audit.csv"
"$report" "$work/audit.csv" "$evidence/results.csv" "$evidence/results2.csv" "$evidence/results3.csv" > "$work/archived.csv"
cmp "$work/archived.csv" "$evidence/summary.csv"
"$run" > "$work/results.csv"
"$run" > "$work/results2.csv"
"$run" > "$work/results3.csv"
"$report" "$work/audit.csv" "$work/results.csv" "$work/results2.csv" "$work/results3.csv" > "$work/summary.csv"
cat "$work/summary.csv"
~~~

The deterministic audit and the archived summary should match byte for byte. New timings vary. Each row in a run records per-32-query work, the median batch mean in nanoseconds, a digest and seven elapsed-millisecond and pass-count pairs. A pass is 32 complete ID queries. Digests depend on repetition count. The correctness criterion compares the full bitmap outside the timer.

In summary.csv, saved_bp gives basis points of record reads avoided relative to the single-prediction control. A speedup of 177 in a column ending in x100 means that the control median was 1.77 times the joint median. The timing columns give the sixth, eleventh and sixteenth ordered observations among 21 batch means, in nanoseconds per query. See [the benchmark report](README.md) for scenario and path numbers.
