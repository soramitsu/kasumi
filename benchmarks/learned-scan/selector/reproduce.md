# Reproducing F142

Run from the Kasumi checkout. The [build record](build.txt) identifies the Kamotsu toolchain and proof profile. The reference machine has an 8,176 KiB stack limit. The benchmark reserves arrays for four fields and all candidate access paths. Use a comparable or larger stack.

The executable and reports use native Makoto. These shell commands stage temporary copies, reuse Makoto source across entry points, invoke the compiler, run binaries and compare files. No external statistical or timing program is needed.

## Build and run the frozen selector

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
src="$PWD/crates/kasumi-query/makoto"
saved="$PWD/benchmarks/learned-scan/selector"
tmp=$(mktemp -d)
cp -R "$src/selector" "$src/intersection" "$src/partition" "$tmp/"
cd "$tmp/selector"
kamotsu --package . test --native
for pkg in . checks bench verify report; do
    kamotsu --package "$pkg" build --release --unreviewed
done
checks/target/release/routechecks > "$tmp/checks.txt"
cmp "$tmp/checks.txt" "$saved/checks.txt"
run=bench/target/release/holdout
verify=verify/target/release/routerverify
report=report/target/release/selectorreport
"$run" a > "$tmp/predictions.csv"
cmp "$tmp/predictions.csv" "$saved/predictions.csv"
~~~

The audit is deterministic and runs without timers. It checks computed counts against the actual plan counters, all 1,563 bitmap words against the full scan, and both decisions against their score vectors. The first 96 queries are calibration examples. The final 128 are held out.

## Recalculate the report from saved batches

~~~sh
"$verify" "$saved/raw.csv" > "$tmp/lower.csv"
"$verify" "$saved/raw.csv" m > "$tmp/median.csv"
"$verify" "$saved/raw.csv" c > "$tmp/counts.txt"
"$verify" "$saved/raw.csv" s > "$tmp/stability.csv"
"$report" "$tmp/lower.csv" > "$tmp/summary.csv"
"$report" "$tmp/median.csv" > "$tmp/sensitivity.csv"
for file in lower.csv median.csv counts.txt stability.csv summary.csv sensitivity.csv; do
    cmp "$tmp/$file" "$saved/$file"
done
~~~

To measure fresh timings run `"$run" > "$tmp/raw.csv"` and use that file as input to the four verifier commands. Omit the timing comparisons with the saved data. Plan choices, match counts and executor work should still agree.

## Rebuild the calibration model and independent oracle

The companion entry points share the exact benchmark functions. The calibration binary only runs the eight fixed executors. Its disabled selector is never called. This prevents any need for an existing model to collect training data.

~~~sh
for pkg in fit fixtures calibrate; do
    mkdir -p "$pkg/src"
    cp "bench/$pkg.toml" "$pkg/Kamotsu.toml"
done
source_file=bench/src/main.mkt
sed -n '/^\/\/ Holdouts 12/,/^\/\/ Use all twelve/{ /^\/\/ Use all twelve/!p; }' "$source_file" > fixtures/src/main.mkt
cat bench/fixtures.mkt >> fixtures/src/main.mkt

sed '/^\/\/ Pre-execution features/,$d' "$source_file" > calibrate/src/main.mkt
cat bench/disabled.mkt >> calibrate/src/main.mkt
sed -n '/^\/\/ Recompute plans/,/^\/\/ Independent work/{ /^\/\/ Independent work/!p; }' "$source_file" >> calibrate/src/main.mkt
cat bench/calibrate.mkt >> calibrate/src/main.mkt

sed -e '/^\/\/ Third and fifth/,/^\/\/ Pre-execution features/{ /^\/\/ Pre-execution features/!d; }' \
    -e '/^\/\/ Learned solely/,$d' "$source_file" > fit/src/main.mkt
cat bench/fit.mkt >> fit/src/main.mkt

for pkg in fit fixtures calibrate; do
    kamotsu --package "$pkg" build --release --unreviewed
done
fixtures/target/release/holdout > "$tmp/independent.txt"
cmp "$tmp/independent.txt" "$saved/counts.txt"
fit/target/release/trainmodel "$saved/train.csv" > "$tmp/fitted.mkt"
cmp "$tmp/fitted.mkt" "$saved/fitted.mkt"
sed -n '/^\/\/ Learned solely/,/^}/p' "$source_file" > "$tmp/embedded.mkt"
cmp "$tmp/fitted.mkt" "$tmp/embedded.mkt"
~~~

## Recalibrate on this host

Run the following in the same disposable checkout after building the packages above. The fit command recreates features from the calibration snapshots and uses the third of nine sorted batch averages for each target. It validates both timing statistics and the list of query and plan numbers. The new coefficients replace only the frozen function in the temporary executable.

~~~sh
calibrate/target/release/routerbench > "$tmp/train.csv"
fit/target/release/trainmodel "$tmp/train.csv" > "$tmp/weights.mkt"
sed '/^\/\/ Learned solely/,$d' "$source_file" > "$tmp/updated.mkt"
cat "$tmp/weights.mkt" >> "$tmp/updated.mkt"
sed -n '/^fn choose(/,$p' "$source_file" >> "$tmp/updated.mkt"
cp "$tmp/updated.mkt" "$source_file"
kamotsu --package bench build --release --unreviewed
"$run" a > "$tmp/new-predictions.csv"
"$run" > "$tmp/new-raw.csv"
"$verify" "$tmp/new-raw.csv" > "$tmp/new-lower.csv"
"$report" "$tmp/new-lower.csv" > "$tmp/new-summary.csv"
~~~
