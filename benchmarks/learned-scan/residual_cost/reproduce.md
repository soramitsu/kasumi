# Reproduce F148

Use a shell from the Kasumi root with the local Makoto toolchain. The shell assembles shared Makoto sources in a temporary directory and compares files. All generation, learning, decisions, timing, statistics and verification run in native Makoto. The local release builds use unreviewed evidence.

## Assemble and compile

The existing savings benchmark supplies resident executors, work and F146 baselines, calibration parsing and timing. The changes to the shared source connect generators and pass row slices to the planner. The native cost model and the new audits are in the [source directory](../../../crates/kasumi-query/makoto/residual_cost/README.md). Use the archived prices for the replay. Compare the trainer output to those prices separately.

~~~sh
set -e
ulimit -s 32768
export PATH="$PWD/../makoto/target/release:$PATH"
base="$PWD/crates/kasumi-query/makoto"
results="$PWD/benchmarks/learned-scan"
saved="$results/residual_cost"
tmp=$(mktemp -d)
cp -R "$base/residual_cost" "$base/ordering" "$base/savings" "$base/executor" "$base/gate" "$base/scatter" "$base/selector" "$base/intersection" "$base/partition" "$tmp/"
cd "$tmp/residual_cost"
cp "$saved/rates.mkt" fitted.mkt
src=../savings/bench/src/main.mkt
for pkg in fit bench; do
    mkdir -p "$pkg/src"
    sed -e 's/name = "ovfit"/name = "res'"$pkg"'"/' -e 's|savings = { path = ".." }|savings = { path = "../../savings" }|' ../savings/bench/fit.toml > "$pkg/Kamotsu.toml"
done
sed '/^\/\/ Paired comparisons/,$d; /^fn record(id: usize, scenario: usize)/a\
    if scenario >= 140 { return probe_record(id, scenario - 128); }\
    if scenario >= 120 { return pair_record(id, scenario - 120); }\
    if scenario >= 100 { return hold_record(id, scenario - 88); }
' "$src" > prefix.mkt
sed 's/gate_record/pair_record/g;s/gate_query/pair_query/g' ../ordering/train.mkt >> prefix.mkt
cat ../ordering/hold.mkt probe.mkt features.mkt >> prefix.mkt
mkdir -p aggregate/src
cp ../savings/aggregate/Kamotsu.toml aggregate/
sed 's/direct/base/g' ../savings/aggregate/src/main.mkt > aggregate/src/main.mkt
cat prefix.mkt >fit/src/main.mkt
sed -e '/^\/\/ Generate all calibration/,$d' -e 's/448/704/g' -e 's/offset == 192/offset >= 192/g' ../savings/bench/fit.mkt >>fit/src/main.mkt
cat fit.mkt >>fit/src/main.mkt
mkdir -p check/src
cp ../selector/bench/fixtures.toml check/Kamotsu.toml
sed -n '/^fn other_draw(/,/^}/p' ../savings/bench/src/main.mkt > check/src/main.mkt
cat probe.mkt verify.mkt >>check/src/main.mkt
src=../savings/bench/src/main.mkt
dest=bench/src/main.mkt
cat prefix.mkt fitted.mkt policy.mkt > "$dest"
sed -n '/^fn choose(/,/^fn audit(/{ /^fn audit(/!p; }' "$src" |sed -e '/^fn choose(/a\
    rows: \&[[u32;4]], tail: \&[[u32;4]],
' -e 's/^    requires a.len() == 4/    requires rows.len()==50000 \&\& tail.len()==50000 \&\& a.len() == 4/' -e 's/select_plan(\&a/select_plan(\&rows,\&tail,\&a/g;s/choose(\&a/choose(\&rows,\&tail,\&a/g' >> "$dest"
cat audit.mkt >> "$dest"
sed -n '/^fn scenario(/,/^fn main(/{ /^fn main(/!p; }' "$src" | sed -e 's/novel: bool)/novel: bool, held: bool, probe: bool, trace: bool)/' -e 's/let n = if novel/let n = if probe {probe_dimensions(s)} else if held {hold_dimensions(s)} else if novel/' -e 's/if novel { s + 68 }/if probe {s + 128} else if held {s + 88} else if novel { s + 68 }/' -e 's/let q = if novel/let q = if probe {probe_query(j,s)} else if held {hold_query(j,s)} else if novel/' -e '/ok = audit(/s/q, s, j);/q, s, j, trace);/' >> "$dest"
streams=../savings/bench/pair.mkt
sed '/^fn main()/,$d; s/new_/probe_/g; s/s + 68/s + 128/; s/direct/base/g; s/select_plan(\&a/select_plan(\&rows,\&tail,\&a/g' "$streams" >> "$dest"
echo 'fn stream_header() uses io {' >> "$dest"
sed -n '/^    print_str($/,/^    println();/{ p; }' "$streams" | sed 's/direct/base/g' >> "$dest"
echo '}' >> "$dest"
cat entry.mkt >> "$dest"
for pkg in fit bench check stats pairs aggregate; do
    kamotsu --package "$pkg" fmt
    kamotsu --package "$pkg" build --release --unreviewed
done
kamotsu --package ../selector/verify build --release --unreviewed
~~~

## Refit, check and replay

Continue in the same shell, using the archived timing files. The first four training inputs must be supplied in the order shown. The audit checks complete answer bitmaps and work counters. The trace additionally includes driver measurements for queries that did not use the driver.

~~~sh
fit/target/release/resfit "$results/selector/train.csv" "$results/scatter/extra.csv" "$results/savings/calibration.csv" "$results/ordering/train.csv" > again.mkt
cmp again.mkt fitted.mkt
mkdir -p probe
check/target/release/holdout > probe/expected.csv
bench=bench/target/release/resbench
for panel in original shifted spatial new matched probe;do
    case "$panel" in
        original) flag=a ;;
        shifted) flag=b ;;
        spatial) flag=c ;;
        new) flag=d ;;
        matched) flag=e ;;
        probe) flag=f ;;
    esac
    mkdir -p "$panel"
    "$bench" "$flag" > "$panel/choices.csv"
    "$bench" "${flag}t" > "$panel/trace.csv"
    if test "$panel" != probe;then
        cut -d, -f1,2,4,6,8 "$panel/choices.csv" > control.txt
        cut -d, -f1,2,4,6,8 "$results/ordering/$panel/choices.csv" > reference.txt
        cmp control.txt reference.txt
    fi
done
tail -n +2 probe/trace.csv |cut -d, -f1,2,16-18 > now.txt
tail -n +2 probe/expected.csv > reference.txt
cmp now.txt reference.txt
for panel in original probe; do
    cp "$saved/$panel"/pair-[123].csv "$panel/"
done
cp "$saved/probe/raw.csv" probe/
verify=../selector/verify/target/release/routerverify
"$verify" probe/raw.csv > probe/panel-lower.csv
"$verify" probe/raw.csv m > probe/panel-median.csv
"$verify" probe/raw.csv s > probe/stability.csv
"$verify" probe/raw.csv c > probe/counts.txt
for panel in original probe;do
    aggregate/target/release/ovaggregate "$panel/pair-1.csv" "$panel/pair-2.csv" "$panel/pair-3.csv" > "$panel/paired.csv"
done
tail -n +2 probe/choices.csv | cut -d, -f1-3,6 > decisions.txt
tail -n +2 probe/panel-lower.csv | cut -d, -f1-4 > timed.txt
cmp decisions.txt timed.txt
score=stats/target/release/resstats
for q in lower median;do
    set -- "$results/scatter/$q.csv" original/choices.csv \
        "$results/gate/fresh/panel-$q.csv" shifted/choices.csv \
        "$results/executor/unseen/panel-$q.csv" spatial/choices.csv \
        "$results/savings/new/panel-$q.csv" new/choices.csv \
        "$results/ordering/matched/panel-$q.csv" matched/choices.csv
    "$score" "$@" > "archive-$q.csv"
    if test -f "probe/panel-$q.csv"; then
        "$score" "$@" "probe/panel-$q.csv" probe/choices.csv > "$q.csv"
        "$score" "$@" "probe/panel-$q.csv" probe/choices.csv d > "$q-detail.csv"
    fi
done
for q in lower median; do
    pairs/target/release/respair probe/trace.csv "probe/panel-$q.csv" > "probe/effects-$q.csv"
    pairs/target/release/respair probe/trace.csv "probe/panel-$q.csv" d > "probe/effects-$q-detail.csv"
done
for file in original/*.csv shifted/*.csv spatial/*.csv new/*.csv matched/*.csv probe/*.csv probe/counts.txt archive-*.csv lower*.csv median*.csv; do
    cmp "$file" "$saved/$file"
done
~~~

## Fresh timings

In a separate staged build run the refit and audits, then replace the two steps that copy archived pair and raw files with this block. Continue with the native aggregation and verification commands. Omit the final file comparisons to the archive. Host load, CPU frequency, interruptions and resolution of the millisecond timer can change the timing ranks.

~~~sh
bench=bench/target/release/resbench
for i in 1 2 3; do
    date; uptime
    "$bench" p > "original/pair-$i.csv"
    date; uptime
    "$bench" q > "probe/pair-$i.csv"
done
date; uptime
"$bench" m > probe/raw.csv
date; uptime
~~~

## Additional fits and checks

Continue in the same staging directory. These builds share the original training parser, residual traversal and executor suite. The larger model uses all eight executors for competitive multi-field queries. The last program tests the sensitivity of the first model to each price.

~~~sh
cp "$saved/wide/extra.mkt" extra.mkt
mkdir -p more/src across/src
sed 's/resfit/resmore/' fit/Kamotsu.toml > more/Kamotsu.toml
sed 's/resfit/resacross/' fit/Kamotsu.toml > across/Kamotsu.toml
cat wide/windows.mkt > view.mkt
sed -n '/^fn residuals(/,/^}/p' features.mkt | sed -e 's/^fn residuals(/fn window_rows(/' -e '/^    h: /i\
    models: \&[[u32;294]],
' -e '/^    requires n >= 2/s/$/ \&\& models.len()==4/' -e 's/; 128\];/; 192];/' -e 's/let count = intervals(.*/let count = scan_stream(\&models,\&h,n,q,arm,\&mut spans);/' -e 's/k < 128/k < 192/g;s/k <= 128/k <= 192/g;s/k >= 128/k >= 192/g;s/decreases 128 - k/decreases 192 - k/g' >> view.mkt
sed '/^\/\/ Collect exact field/,$d' fit/src/main.mkt > more/src/main.mkt
cat view.mkt >> more/src/main.mkt
sed -e '/^\/\/ Collect exact field/,/^fn gather(/{ /^fn gather(/!d; }' -e '/^        let p = bitmap_inputs/r wide/collect.mkt' -e '/^        let p = bitmap_inputs/,/^        adaptive\[at\] = h;/d' -e '/^    print_str("fn rates/,$d' fit.mkt |sed 's/posts/singles/g;s/drives/joints/g;s/full/uniform/g;s/adaptive/clipped/g' >> more/src/main.mkt
cat wide/emit.mkt >> more/src/main.mkt
main=bench/src/main.mkt
dest=across/src/main.mkt
cat view.mkt extra.mkt wide/rank.mkt > "$dest"
sed '/^    if policy == 0 || n < 2 || !inspect_rows/,$d' "$main" >> "$dest"
cat wide/decision.mkt >> "$dest"
sed -n '/^fn choose(/,/^    let expected = \[work, base/{ /^    let expected = \[work, base/!p; }' "$main" >> "$dest"
cat wide/diagnostic.mkt >> "$dest"
sed -n '/^    let expected = \[work, base/,$p' "$main" |sed 's/let ctrl = \[independent, reads, census\]/let ctrl = [independent, primary, census]/' >> "$dest"
mkdir -p terms/src
sed 's/respair/resterms/' pairs/Kamotsu.toml >terms/Kamotsu.toml
sed '/^\/\/ Strictly lower bitmap/,$d; /let n = if v\[0\] < 16/,/^    }$/c\
        return v[2]>=1 \&\& v[2]<=4 \&\& v[4]<=400000 \&\& v[5]<=1000000000000 \&\& v[6]<=1000000000000 \&\& v[12]<=v[8];\
    }
' pairs/src/main.mkt >terms/src/main.mkt
sed -n '/^fn role(/,/^fn select_plan(/{ /^fn select_plan(/!p; }' policy.mkt >>terms/src/main.mkt
cat fitted.mkt terms.mkt >>terms/src/main.mkt
for pkg in more across terms; do
    kamotsu --package "$pkg" fmt
    kamotsu --package "$pkg" build --release --unreviewed
done
more/target/release/resmore "$results/selector/train.csv" "$results/scatter/extra.csv" "$results/savings/calibration.csv" "$results/ordering/train.csv" > additional.mkt
cmp additional.mkt extra.mkt
across=across/target/release/resacross
for panel in original shifted spatial new matched probe;do
    case "$panel" in
        original) flag=a ;;
        shifted) flag=b ;;
        spatial) flag=c ;;
        new) flag=d ;;
        matched) flag=e ;;
        probe) flag=f ;;
    esac
    mkdir -p "wide/$panel"
    "$across" "$flag" > "wide/$panel/choices.csv"
    tail -n +2 "$panel/choices.csv"|cut -d, -f3 > primary.txt
    tail -n +2 "wide/$panel/choices.csv"|cut -d, -f7 > comparison.txt
    cmp primary.txt comparison.txt
    cut -d, -f1,2,4,6,8,10-15 "$panel/choices.csv" > primary.txt
    cut -d, -f1,2,4,6,8,10-15 "wide/$panel/choices.csv" > comparison.txt
    cmp primary.txt comparison.txt
done
score=stats/target/release/resstats
for q in lower median;do
    set -- "$results/scatter/$q.csv" wide/original/choices.csv \
        "$results/gate/fresh/panel-$q.csv" wide/shifted/choices.csv \
        "$results/executor/unseen/panel-$q.csv" wide/spatial/choices.csv \
        "$results/savings/new/panel-$q.csv" wide/new/choices.csv \
        "$results/ordering/matched/panel-$q.csv" wide/matched/choices.csv
    "$score" "$@" > "wide/archive-$q.csv"
    if test -f "probe/panel-$q.csv"; then
        "$score" "$@" "probe/panel-$q.csv" wide/probe/choices.csv > "wide/$q.csv"
        "$score" "$@" "probe/panel-$q.csv" wide/probe/choices.csv d > "wide/$q-detail.csv"
    fi
done
for q in lower median;do
    terms/target/release/resterms original/trace.csv "$results/scatter/$q.csv" \
        shifted/trace.csv "$results/gate/fresh/panel-$q.csv" \
        spatial/trace.csv "$results/executor/unseen/panel-$q.csv" \
        new/trace.csv "$results/savings/new/panel-$q.csv" \
        matched/trace.csv "$results/ordering/matched/panel-$q.csv" \
        probe/trace.csv "probe/panel-$q.csv" >"terms-$q.csv"
done
cp "$saved/wide/original"/pair-[123].csv wide/original/
aggregate/target/release/ovaggregate wide/original/pair-1.csv wide/original/pair-2.csv wide/original/pair-3.csv >wide/original/paired.csv
for file in wide/*/*.csv wide/*.csv terms-*.csv;do cmp "$file" "$saved/$file";done
~~~

For fresh end-to-end measurements of the eight-plan model replace the final copy of the three raw trials with this block, rerun the aggregation and omit the comparisons to saved timings.

~~~sh
for i in 1 2 3; do
    date; uptime
    across/target/release/resacross p > "wide/original/pair-$i.csv"
done
date; uptime
~~~
