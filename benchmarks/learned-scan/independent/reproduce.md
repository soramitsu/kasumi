# Reproduce the independent planner experiment

Run the blocks from the Kasumi root in one shell with the local Makoto toolchain. All workload generation, fitting, planning, timing, validation and statistics use native Makoto. The shell stages the shared executor suite and compares artifacts. The programs use the [F148 snapshot and rates](../residual_cost/reproduce.md). `indbench` changes the winning partition summary to retain the residual row count and passes the eight counters into each policy call. Temporary packages keep generated files out of the source tree.

For the small, standalone planner only, run `../makoto/target/release/kamotsu --package crates/kasumi-query/makoto/independent test --native`. The full replay below uses local unreviewed builds.

## Build

~~~sh
set -e
ulimit -s 32768
export PATH="$PWD/../makoto/target/release:$PATH"
base="$PWD/crates/kasumi-query/makoto"
results="$PWD/benchmarks/learned-scan"
saved="$results/residual_cost"
evidence="$results/independent"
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
kamotsu --package bench fmt
cp -R "$base/independent" "$tmp/"
cd "$tmp/independent"
cp "$saved/wide/extra.mkt" .
sed -n '/^\/\/ Rounded expected/,/^\/\/ A checked boundary/{ /^\/\/ A checked boundary/!p; }' src/prior.mkt > shared.mkt
cat ordering.mkt shared.mkt wide.mkt > estimate.mkt
mkdir -p check/src
cp ../selector/bench/fixtures.toml check/Kamotsu.toml
sed -n '/^fn other_draw(/,/^}/p' ../residual_cost/bench/src/main.mkt >check/src/main.mkt
cat depend.mkt verify.mkt >>check/src/main.mkt
set -e
src=../residual_cost/bench/src/main.mkt
dest=bench/src/main.mkt
mkdir -p bench/src
sed 's/resbench/indbench/' ../residual_cost/bench/Kamotsu.toml >bench/Kamotsu.toml
sed '/^fn quick_boxes(/,$d; /^fn record(id: usize, scenario: usize)/a\
    if scenario >= 160 {return depend_record(id,scenario-148);}
' "$src" >"$dest"
cat bodies.mkt >>"$dest"
sed -n '/^fn quick(/,/^fn choose(/{ /^fn choose(/!p; }' "$src" | sed -e 's/let mut early = equal\[1\]/let mut bodies = equal[1]/;s/early = early | full\[1\];/if id==6 {bodies=full[1];}/;s/early = early | pair\[2\];/if id==6 {bodies=pair[2];}/;s/\[id, early,/[id, bodies,/;s/\[id, 1, least/[id, 0, least/;s/^fn select_plan(/fn predecessor(/' >>"$dest"
cat depend.mkt extra.mkt >>"$dest"
sed -n '/^fn expand_search(/,$p' ../residual_cost/wide/rank.mkt >>"$dest"
cat estimate.mkt dispatch.mkt audit.mkt >>"$dest"
sed -n '/^fn choose(/,/^fn audit(/{ /^fn audit(/!p; }
    /^fn verify_arms(/,/^}/p
    /^fn scenario(/,/^fn main(/{ /^fn main(/!p; }' "$src" | sed -E '
/^fn one\(/,/^}/s/meta/counters/g
/^fn (choose|sample|one|verify_arms|pair_validate|pair_batch)\(/a\
    meta:[u32;8],
s/(select_plan|sample|choose|one|audit|pair_validate)\(\&rows/\1(meta,\&rows/g
/^(    select_plan|                let timed = pair_batch)\($/a\
    meta,
' | sed '
/^\/\/ a\.\.f audit/d
/^\/\/ m times all plans on probe/d
/^fn scenario(/,/^}/{
    s/    trace: bool,/    extra: bool, setup: bool, trace: bool,/
    s/let n = if probe/let n = if extra {depend_dimensions(s)} else if probe/
    s/^        if probe {/        if extra {s+148} else if probe {/
    s/let q = if probe/let q = if extra {depend_query(j,s)} else if probe/
    /let mut j = 0usize;/i\
    let meta=ordering_counts(\&a,\&b,n);\
    if setup {return setup_cost(s,n,\&a,\&b,meta);}
}
/^fn pair_layout(/,/^}/{
    s/probe_/depend_/g
    s/s + 128/s + 148/
    /let mut queries =/i\
    let meta=ordering_counts(\&a,\&b,n);
}
' >>"$dest"
cat entry.mkt >>"$dest"
kamotsu --package bench fmt
set -e
mkdir -p train/src
sed 's/indbench/indfit/' bench/Kamotsu.toml >train/Kamotsu.toml
sed '/^fn select_plan(/,$d' bench/src/main.mkt >train/src/main.mkt
sed -n '/^fn load_clock_row(/,/^fn gather(/{ /^fn gather(/!p; }' ../residual_cost/fit/src/main.mkt >>train/src/main.mkt
cat calibration.mkt >>train/src/main.mkt
sed -n '/^fn loss(/,$p' ../residual_cost/fit.mkt | sed 's/fn rates() -> \[\[u32; 8\]; 7\]/fn refit_rates() -> [[u32; 8]; 4]/;/emit_rates(fit_prices.*false, true/d' >>train/src/main.mkt
kamotsu --package train fmt
mkdir -p refit
cp "$evidence/refit/rates.mkt" refit/
set -e
mkdir -p rerun/src
sed 's/indbench/indrefit/' bench/Kamotsu.toml >rerun/Kamotsu.toml
sed '/^fn independent(/,/^}/s/let w = rates();/let w = refit_rates();/' bench/src/main.mkt > rerun/src/main.mkt
cat refit/rates.mkt >>rerun/src/main.mkt
kamotsu --package rerun fmt
kamotsu --package . test --native
for pkg in bench train rerun stats effects amortize check ../selector/verify ../residual_cost/aggregate;do
    kamotsu --package "$pkg" fmt
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~

## Recompute the choices

The controls check against the recorded F148 executor IDs, including the index-sampled independence diagnostic. The refit changes the rates inside the independent decision, including its random-permutation variant. The other model prices stay fixed. The refit replay checks the unchanged controls and feature counts.

~~~sh
bench=bench/target/release/indbench
score=$PWD/stats/target/release/indstats
verify=$PWD/../selector/verify/target/release/routerverify
aggregate=$PWD/../residual_cost/aggregate/target/release/ovaggregate
effects=$PWD/effects/target/release/indeffects
amort=$PWD/amortize/target/release/indamort
mkdir -p original depend
check/target/release/holdout >depend/expected.csv
cmp depend/expected.csv "$evidence/depend/expected.csv"
train/target/release/indfit "$results/selector/train.csv" "$results/scatter/extra.csv" "$results/savings/calibration.csv" "$results/ordering/train.csv" > refit/rebuilt.mkt
cmp refit/rebuilt.mkt refit/rates.mkt
for panel in original shifted spatial new matched probe depend;do
    case "$panel" in
        original) flag=a ;;
        shifted) flag=b ;;
        spatial) flag=c ;;
        new) flag=d ;;
        matched) flag=e ;;
        probe) flag=f ;;
        depend) flag=g ;;
    esac
    mkdir -p "$panel"
    "$bench" "$flag" > "$panel/choices.csv"
    if test "$panel" != depend;then
        tail -n +2 "$panel/choices.csv" |cut -d, -f1,2,4-7 > control.txt
        tail -n +2 "$results/residual_cost/$panel/choices.csv" |cut -d, -f1-3,5,6,8 > reference.txt
        cmp control.txt reference.txt
    fi
    echo "$panel verified"
done
"$bench" gt > depend/trace.csv
cmp depend/trace.csv "$evidence/depend/trace.csv"
(
cd refit
bench=../rerun/target/release/indrefit
for panel in original shifted spatial new matched probe depend;do
    case "$panel" in
        original) flag=a ;;
        shifted) flag=b ;;
        spatial) flag=c ;;
        new) flag=d ;;
        matched) flag=e ;;
        probe) flag=f ;;
        depend) flag=g ;;
    esac
    mkdir -p "$panel"
    "$bench" "$flag" > "$panel/choices.csv"
    cut -d, -f1,2,4-8,10-15 "$panel/choices.csv" > control.txt
    cut -d, -f1,2,4-8,10-15 "../$panel/choices.csv" > reference.txt
    cmp control.txt reference.txt
done
)
~~~

## Use the saved measurements or collect new ones

For the original measurements, copy the paired timings, setup costs and fresh executor timings.

~~~sh
for panel in original depend;do
    cp "$evidence/$panel"/pair-*.csv "$evidence/$panel/setup.csv" "$panel/"
done
cp "$evidence/depend/raw.csv" depend/
~~~

For new timings, **replace the preceding copy block** with the following commands. Six historical panels always use their archived fixed clocks. Snapshot counter timings for the new run are saved separately.

~~~sh
(
bench=bench/target/release/indbench
for i in 1 2 3;do
    date;uptime
    "$bench" p > "original/pair-$i.csv"
done
date;uptime
"$bench" as > original/setup.csv
date;uptime
"$bench" gs > depend/setup.csv
date;uptime
"$bench" m > depend/raw.csv
for i in 1 2 3;do
    date;uptime
    "$bench" q > "depend/pair-$i.csv"
done
date;uptime
) >host.txt
~~~

## Validate and score

The [scoring conventions](../../../crates/kasumi-query/makoto/independent/stats/README.md) and [paired comparison rules](../../../crates/kasumi-query/makoto/independent/effects/README.md) document the output schemas. The refit outputs put the new weights in method 0 and method 5. Method 4 retains the F148 wide rates.

~~~sh
for panel in original depend;do
    "$aggregate" "$panel/pair-1.csv" "$panel/pair-2.csv" "$panel/pair-3.csv" > "$panel/paired.csv"
    "$amort" "$panel/setup.csv" "$panel/pair-1.csv" "$panel/pair-2.csv" "$panel/pair-3.csv" > "$panel/amortization.csv"
done
"$verify" depend/raw.csv > depend/panel-lower.csv
"$verify" depend/raw.csv m > depend/panel-median.csv
"$verify" depend/raw.csv s > depend/stability.csv
"$verify" depend/raw.csv c > depend/counts.txt
tail -n +2 depend/choices.csv |cut -d, -f1-3,6 > now.txt
tail -n +2 depend/panel-lower.csv |cut -d, -f1-4 > timed.txt
cmp now.txt timed.txt
tail -n +2 depend/expected.csv > ref.txt
grep '^[0-9]*,[0-9]*,0,' depend/raw.csv |cut -d, -f1,2,6 > now.txt
cmp ref.txt now.txt
for q in lower median; do
    "$effects" "depend/panel-$q.csv" depend/trace.csv > "depend/effects-$q.csv"
done
score_fixed() {
for q in lower median;do
    set -- "$results/scatter/$q.csv" original/choices.csv \
        "$results/gate/fresh/panel-$q.csv" shifted/choices.csv \
        "$results/executor/unseen/panel-$q.csv" spatial/choices.csv \
        "$results/savings/new/panel-$q.csv" new/choices.csv \
        "$results/ordering/matched/panel-$q.csv" matched/choices.csv \
        "$results/residual_cost/probe/panel-$q.csv" probe/choices.csv
    "$score" "$@" > "archive-$q.csv"
    if test -f "$paneldir/panel-$q.csv";then
        "$score" "$@" "$paneldir/panel-$q.csv" depend/choices.csv > "$q.csv"
        "$score" "$@" "$paneldir/panel-$q.csv" depend/choices.csv d > "$q-detail.csv"
    fi
done
}
paneldir=$PWD/depend
score_fixed
(cd refit && score_fixed)
~~~
