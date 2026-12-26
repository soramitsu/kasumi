# Reproduce F150

The [standalone library and demo](../../../crates/kasumi-query/makoto/joint_cost/README.md) can be built directly. To replay the benchmark, run the blocks below in one shell from the Kasumi root. The shell stages shared Makoto sources and compares files. The planners, index summaries, validation, workload generation, timing and analysis all run in native Makoto.

## Assemble and build

The first step uses lines 18–109 of [F149's build instructions](../independent/reproduce.md) from the copy of the residual-cost sources through the second benchmark format. The resulting source supplies all eight executors, the previous policies and their timing harness. The new code passes a read-only grid into the planner, adds an independent strip check and substitutes the three challenger policies. The larger model reserves 1,024 more counters. The amortization check uses 16 snapshot builds and 16 queries per batch. All release builds are local and unreviewed.

~~~sh
set -e
ulimit -s 32768
export PATH="$PWD/../makoto/target/release:$PATH"
base="$PWD/crates/kasumi-query/makoto"
results="$PWD/benchmarks/learned-scan"
saved="$results/residual_cost"
evidence="$results/joint_cost"
tmp=$(mktemp -d)
# Reuse F149's two assembly steps through the second bench format.
sed -n '18,109p' "$results/independent/reproduce.md" > "$tmp/previous.sh"
. "$tmp/previous.sh"
test -s "$tmp/independent/bench/src/main.mkt"
cp -R "$base/joint_cost" "$tmp/"
cd "$tmp/joint_cost"
mkdir -p check/src
cp ../selector/bench/fixtures.toml check/Kamotsu.toml
sed -n '/^fn other_draw(/,/^}/p' ../independent/bench/src/main.mkt >check/src/main.mkt
cat fresh.mkt verify.mkt >>check/src/main.mkt
set -e
src=../independent/bench/src/main.mkt
dest=bench/src/main.mkt
mkdir -p bench/src
sed 's/indbench/jointbench/' ../independent/bench/Kamotsu.toml > bench/Kamotsu.toml
sed '/^fn all_independent(/,$d;/^fn record(id: usize, scenario: usize)/a\
    if scenario >= 180 {return freshjoint_record(id,scenario-168);}
' "$src" >"$dest"
cat fresh.mkt >>"$dest"
sed -n '/^\/\/ Fixed snapshot/,/^\/\/ Construct from/{ /^\/\/ Construct from/!p; }' src/joint.mkt >>"$dest"
sed -n '/^\/\/ A pair table/,/^\/\/ Public boundary/{ /^\/\/ Public boundary/!p; }' src/joint.mkt >>"$dest"
cat wide.mkt dispatch.mkt validate.mkt audit.mkt >>"$dest"
sed -n '/^fn choose(/,/^\/\/ a through g/{ /^\/\/ a through g/!p; }' "$src" | sed -E '
/^fn (choose|sample|one|verify_arms|pair_validate|pair_batch)\(/a\
    grid: \&[u16],
/^fn (choose|sample|one|verify_arms|pair_validate|pair_batch)\(/,/^\{/ {
    /^    requires rows.len\(\)/i\
    requires grid.len()==6144
}
s/(select_plan|sample|choose|one|audit|pair_validate)\(meta,/\1(\&grid,meta,/g
/^ +meta,$/i\
    \&grid,
' |sed '
/^    let meta = ordering_counts/a\
    let mut grid=[0u16;6144];\
    let built=build_grid(\&a,\&b,n,\&mut grid);if !built {return false;}
/^fn scenario(/,/^}/{
    s/    extra: bool,/    extra: bool, cross:bool,/
    s/let n = if extra/let n = if cross {freshjoint_dimensions(s)} else if extra/
    s/^        if extra {/        if cross {s+168} else if extra {/
    s/let q = if extra/let q = if cross {freshjoint_query(j,s)} else if extra/
    s/return setup_cost(s, n, \&a, \&b, meta);/return setup_cost(s,n,\&a,\&b,meta,\&grid);/
    /let mut j = 0usize;/i\
    if checking \&\& !verify_grid(\&a,\&b,n,\&grid) {return false;}
}
/^fn pair_layout(/,/^}/{
    s/unseen_dimensions(s)/freshjoint_dimensions(s)/
    s/s + 48/s + 168/
    s/unseen_query(i, s)/freshjoint_query(i, s)/
}
' >> "$dest"
cat entry.mkt >>"$dest"
kamotsu --package bench fmt
set -e
mkdir -p larger/src
sed 's/jointbench/jointhalves/' bench/Kamotsu.toml >larger/Kamotsu.toml
sed '
s/== 6144/== 7168/g
s/\[0u16; 6144\]/[0u16; 7168]/g
/^fn build_grid(/,/^}/{
    s/6144/7168/g
    /integrate_pairs(\&mut grid);/a\
    collect_halves(\&left,n,\&mut grid);\
    collect_halves(\&right,n,\&mut grid);
}
/^fn same_grid(/,/^}/s/6144/7168/g
s/let dist = outcomes(p);/let dist = conditioned(\&grid,cuts,n,d,k,p);/
' bench/src/main.mkt > larger/src/main.mkt
cat halves/mixture.mkt >> larger/src/main.mkt
mkdir -p amortize/src
cp ../independent/amortize/Kamotsu.toml amortize/
sed 's/128/16/g; s/\* 2048;/\* 256;/' ../independent/amortize/src/main.mkt > amortize/src/main.mkt
for pkg in larger check amortize example;do kamotsu --package "$pkg" fmt;done
kamotsu --package . test --native
for pkg in bench larger check stats errors amortize example ../selector/verify ../residual_cost/aggregate;do
    kamotsu --package "$pkg" build --release --unreviewed
done
example/target/release/jointdemo
~~~

## Check the queries and regenerate choices

The first seven panels must reproduce the work, sampled and independent choices. The checker compares each fixed executor with the full scan. The traces retain driver estimates even if a gate would not request that estimate during execution.

~~~sh
bench=bench/target/release/jointbench
aggregate=$PWD/../residual_cost/aggregate/target/release/ovaggregate
verify=$PWD/../selector/verify/target/release/routerverify
score=$PWD/stats/target/release/jointstats
errors=$PWD/errors/target/release/jointerrors
amort=$PWD/amortize/target/release/indamort
mkdir -p fresh
check/target/release/holdout >fresh/expected.csv
cmp fresh/expected.csv "$evidence/fresh/expected.csv"
audit_panels() {
for panel in original shifted spatial new matched probe depend fresh;do
    case "$panel" in
        original) flag=a ;;
        shifted) flag=b ;;
        spatial) flag=c ;;
        new) flag=d ;;
        matched) flag=e ;;
        probe) flag=f ;;
        depend) flag=g ;;
        fresh) flag=h ;;
    esac
    mkdir -p "$panel"
    "$bench" "$flag" >"$panel/choices.csv"
    if test "$panel" != fresh;then
        tail -n +2 "$panel/choices.csv"|cut -d, -f1,2,4,6,7,10-12 >now.txt
        tail -n +2 "$results/independent/$panel/choices.csv"|cut -d, -f1,2,4,6,7,10-12 >ref.txt
        cmp now.txt ref.txt
        tail -n +2 "$panel/choices.csv"|cut -d, -f5 >now.txt
        tail -n +2 "$results/independent/$panel/choices.csv"|cut -d, -f3 >ref.txt
        cmp now.txt ref.txt
    fi
    echo "verified $panel"
done
"$bench" gt > depend/trace.csv
"$bench" ht > fresh/trace.csv
"$bench" at > original/trace.csv
tail -n +2 fresh/trace.csv|cut -d, -f1,2,13 >now.txt
tail -n +2 fresh/expected.csv >ref.txt
cmp now.txt ref.txt
tail -n +2 depend/trace.csv|cut -d, -f1-6,11-15,17 >now.txt
tail -n +2 "$results/independent/depend/trace.csv"|cut -d, -f1-6,11-16 >ref.txt
cmp now.txt ref.txt
}
audit_panels
mkdir -p halves/fresh
cp fresh/expected.csv halves/fresh/
(
    cd halves
    bench=../larger/target/release/jointhalves
    audit_panels
)
~~~

## Use saved clocks or run the timing experiment

For an exact replay, use the measured timings.

~~~sh
for panel in original depend fresh;do
    cp "$evidence/$panel"/pair-*.csv "$evidence/$panel/setup.csv" "$panel/"
done
cp "$evidence/fresh/raw.csv" fresh/
~~~

For new measurements, **replace the copy block above** with the following commands. The original seven fixed timing panels stay unchanged.

~~~sh
(
for run in 1 2 3;do
    date;uptime
    "$bench" p >"original/pair-$run.csv"
done
date;uptime
"$bench" as >original/setup.csv
date;uptime
"$bench" gs >depend/setup.csv
date;uptime
"$bench" hs >fresh/setup.csv
date;uptime
"$bench" m >fresh/raw.csv
for run in 1 2 3;do
    date;uptime
    "$bench" q >"depend/pair-$run.csv"
    date;uptime
    "$bench" r >"fresh/pair-$run.csv"
done
date;uptime
) >host.txt
~~~

## Score

[Fixed choices](../../../crates/kasumi-query/makoto/joint_cost/stats/README.md) and [driver estimates](../../../crates/kasumi-query/makoto/joint_cost/errors/README.md) use separate scorers. Files in the halves directory refer to the larger model, with the same column names and method IDs.

~~~sh
"$verify" fresh/raw.csv > fresh/panel-lower.csv
"$verify" fresh/raw.csv m > fresh/panel-median.csv
"$verify" fresh/raw.csv s > fresh/stability.csv
"$verify" fresh/raw.csv c > fresh/counts.txt
tail -n +2 fresh/choices.csv |cut -d, -f1-3,6 > now.txt
tail -n +2 fresh/panel-lower.csv |cut -d, -f1-4 > timed.txt
cmp now.txt timed.txt
tail -n +2 fresh/expected.csv > ref.txt
grep '^[0-9]*,[0-9]*,0,' fresh/raw.csv |cut -d, -f1,2,6 > now.txt
cmp ref.txt now.txt
for panel in original depend fresh;do
    "$aggregate" "$panel/pair-1.csv" "$panel/pair-2.csv" "$panel/pair-3.csv" > "$panel/paired.csv"
    "$amort" "$panel/setup.csv" "$panel/pair-1.csv" "$panel/pair-2.csv" "$panel/pair-3.csv" > "$panel/amortization.csv"
done
score_panels() {
for q in lower median;do
    set -- "$results/scatter/$q.csv" original/choices.csv \
        "$results/gate/fresh/panel-$q.csv" shifted/choices.csv \
        "$results/executor/unseen/panel-$q.csv" spatial/choices.csv \
        "$results/savings/new/panel-$q.csv" new/choices.csv \
        "$results/ordering/matched/panel-$q.csv" matched/choices.csv \
        "$results/residual_cost/probe/panel-$q.csv" probe/choices.csv
    "$score" "$@" > "first-six-$q.csv"
    set -- "$@" "$results/independent/depend/panel-$q.csv" depend/choices.csv
    "$score" "$@" > "archive-$q.csv"
    if test -f "fresh/panel-$q.csv";then
        "$score" "$@" "fresh/panel-$q.csv" fresh/choices.csv > "$q.csv"
        "$score" "$@" "fresh/panel-$q.csv" fresh/choices.csv d > "$q-detail.csv"
    fi
done
for q in lower median;do
    "$errors" "$results/scatter/$q.csv" original/trace.csv >"original/errors-$q.csv"
    "$errors" "$results/independent/depend/panel-$q.csv" depend/trace.csv p >"depend/errors-$q.csv"
    if test -f "fresh/panel-$q.csv";then
        "$errors" "fresh/panel-$q.csv" fresh/trace.csv p >"fresh/errors-$q.csv"
    fi
done
}
score_panels
cp fresh/panel-*.csv halves/fresh/
(cd halves && score_panels)
~~~

The main timing files use the labels in the [method](design.md). Reference 0 is F149 independent, reference 1 is F148 sampled and reference 3 is work. The joint policy being evaluated is the paid column. In the fresh fixed timings the planned selector is joint and the baseline is the original work rule.
