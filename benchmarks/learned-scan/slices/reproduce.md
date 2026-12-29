# Reproduce the self-organizing scan

Start at the Kasumi repository root. Use the stage S0 Makoto tools identified in [build.txt](build.txt). These are local release rehearsals with proof replay. The benchmark builds in a temporary copy and shares the [F141 fixture and executors](../../../crates/kasumi-query/makoto/partition/bench/src/main.mkt). The single rename lets the wrapper supply additional datasets. Numeric scans, workloads, checks and the reporter are native Makoto.

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
evidence="$PWD/benchmarks/learned-scan/slices"
src="$PWD/crates/kasumi-query/makoto"
work=$(mktemp -d)
export KAMOTSU_EVIDENCE_CACHE="$work/cache"
cp -R "$src/slices" "$src/partition" "$src/intersection" "$work/"
cd "$work/slices"
ulimit -s 32768
mkdir -p bench/src
sed -e '/^\/\/ Audit each bit/,$d' -e 's/^fn record(/fn original(/' \
    ../partition/bench/src/main.mkt > bench/src/main.mkt
cat bench/driver.mkt >> bench/src/main.mkt
kamotsu --package bench fmt
kamotsu check
kamotsu test --native
for part in . checks bench report cover; do
    kamotsu --package "$part" build --release --unreviewed
done
checks/target/release/slicechecks > "$work/checks.txt"
cmp "$work/checks.txt" "$evidence/checks.txt"
run=bench/target/release/slicebench
report=report/target/release/slicereport
"$run" a > "$work/audit.csv"
cmp "$work/audit.csv" "$evidence/audit.csv"
"$report" "$work/audit.csv" "$evidence/results.csv" > "$work/replay.csv"
cmp "$work/replay.csv" "$evidence/summary.csv"
~~~

## Time a new run

~~~sh
"$run" > "$work/results.csv"
"$report" "$work/audit.csv" "$work/results.csv" > "$work/summary.csv"
~~~

The [reporter](../../../crates/kasumi-query/makoto/slices/report/src/main.mkt) checks query counts, rotation order, plane budgets, per-arm work against the audit, and the timed result digests against full scans. The audit compares the actual words. Each timed line measures 12 passes of 32 queries. Seven trials give seven means, sorted to report the second, fourth and sixth values in nanoseconds per query. Reruns will give different times.

## Public-data check

Use the unmodified [Covertype archive](https://archive.ics.uci.edu/static/public/31/covertype.zip) from UCI. The program reads the raw CSV directly. Only the measured counts are saved here.

~~~sh
curl -fLsS https://archive.ics.uci.edu/static/public/31/covertype.zip -o "$work/cover.zip"
unzip -p "$work/cover.zip" covtype.data.gz | gzip -dc > "$work/covtype.data"
echo "0a9371cef7c964b5475d6053cc3e0894a5aa6f65ad1ed3ecb01c45aa96217945  $work/covtype.data" | shasum -a 256 -c -
cover/target/release/slicecover "$work/covtype.data" > "$work/cover.csv"
cmp "$work/cover.csv" "$evidence/cover.csv"
~~~
