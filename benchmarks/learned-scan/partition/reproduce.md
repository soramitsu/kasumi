# Reproduce F141

Start in the Kasumi root. The [build record](build.txt) identifies Kamotsu and the native targets. The test machine was an Apple M2 Ultra with an 8,176 KiB stack limit. Use a comparable or larger stack for the benchmark's fixed arrays. The programs, checks, calculations and report generator are native Makoto. The shell commands below make temporary package copies, assemble shared Makoto source, invoke the tools and compare outputs.

## Build and test

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
src="$PWD/crates/kasumi-query/makoto"
evidence="$PWD/benchmarks/learned-scan/partition"
work=$(mktemp -d)
cp -R "$src/partition" "$src/intersection" "$work/"
cd "$work/partition"
kamotsu --package . check
kamotsu --package . test --native
kamotsu --package guard test --native

# Reuse the exact fixture, executor and oracle in the supplementary checks.
for part in fixtures layout recheck; do
    mkdir -p "$part/src"
    cp "bench/$part.toml" "$part/Kamotsu.toml"
done
sed '/^\/\/ Synthetic numeric event bodies/,$d' bench/src/main.mkt > fixtures/src/main.mkt
cat bench/fixtures.mkt >> fixtures/src/main.mkt
sed '/^\/\/ Pairs of inclusive/,$d' bench/src/main.mkt > layout/src/main.mkt
sed -n '/^fn column(/,/^}/p' bench/src/main.mkt >> layout/src/main.mkt
cat bench/layout.mkt >> layout/src/main.mkt
sed '/^\/\/ A sample is/,$d' bench/src/main.mkt > recheck/src/main.mkt
sed -n '/^fn median(/,/^}/p' bench/src/main.mkt >> recheck/src/main.mkt
cat bench/recheck.mkt >> recheck/src/main.mkt

for part in . checks guard fixtures layout recheck bench report; do
    kamotsu --package "$part" build --release --unreviewed
done

checks/target/release/partchecks > "$work/checks.txt"
fixtures/target/release/morefixtures > "$work/counts.txt"
layout/target/release/partlayout > "$work/layout.csv"
run=bench/target/release/partbench
report=report/target/release/partitionreport
"$run" a > "$work/audit.csv"
for file in checks.txt counts.txt layout.csv audit.csv; do
    cmp "$work/$file" "$evidence/$file"
done

# Check all 1,280 old observations, ignoring the expanded column label.
grep -E '^[0-7],[0-9]+,[0-4],' "$work/audit.csv" > "$work/controls.csv"
tail -n +2 "$evidence/../intersection/audit.csv" > "$work/f140.csv"
cmp "$work/controls.csv" "$work/f140.csv"
~~~

## Replay the saved measurements

~~~sh
"$report" "$work/audit.csv" "$evidence/results.csv" "$evidence/results2.csv" \
    "$evidence/results3.csv" "$evidence/setup.csv" > "$work/replayed.csv"
cmp "$work/replayed.csv" "$evidence/summary.csv"

recheck/target/release/partrecheck > "$work/recheck.csv"
cut -d, -f1-7 "$work/recheck.csv" > "$work/guard.csv"
cut -d, -f1-7 "$evidence/recheck.csv" > "$work/expected.csv"
cmp "$work/guard.csv" "$work/expected.csv"
~~~

## Measure again

~~~sh
"$run" > "$work/results.csv"
"$run" > "$work/results2.csv"
"$run" > "$work/results3.csv"
"$run" b > "$work/setup.csv"
"$report" "$work/audit.csv" "$work/results.csv" "$work/results2.csv" \
    "$work/results3.csv" "$work/setup.csv" > "$work/summary.csv"
~~~

The report checks scenario and plan order, match counts, the four work counters, trial durations, batch counts and medians. The guard replay compares every bitmap before recording the chosen layout, then measures construction. Expect elapsed times, batch sizes and rolling digests to vary.

## Reading the files

* [audit.csv](audit.csv) gives 32 queries for each workload. Plan numbers are defined in [the results](README.md). `rows` counts predicate reads from the resident rows. `postings_or_accepted` counts index entries visited for arms 3–4 or IDs emitted from full containment for arms 5–7. It is zero for arms 0–2. A fallback on arm 7 discards the learned restriction and retains the partition checks. `windows` counts planned spans for arms 0–2 or non-rejected pieces after clipping for arms 5–7.
* [results.csv](results.csv), [results2.csv](results2.csv) and [results3.csv](results3.csv) record work per 32 queries and seven pairs of elapsed milliseconds and full passes. Query times are rounded to the nearest nanosecond per query within each batch. [setup.csv](setup.csv) uses the same convention per complete build.
* [summary.csv](summary.csv) lists read savings in basis points relative to the named plan. A zero reference reports zero and the raw counts remain available. Each `x100` value is 100 times the named median divided by the adaptive median. The last three columns count runs where the adaptive median beats the specified comparison. `payback` is the extra build time divided by the per-query saving, rounded up. Blank means no per-query saving. Zero means no extra construction cost at the observed medians.
* [layout.csv](layout.csv) reports min/max leaf sizes and the aggregate objective in units of 2⁻³². A wide leaf spans at least half the root range on every active axis. [recheck.csv](recheck.csv) records the selected arm, measured reads and direct accepts for guarded and guarded-plus-intersection plans, then the guarded build measurements.
