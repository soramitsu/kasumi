# Reproduce F147

Use a single shell from the Kasumi root. The shell stages the shared native source, invokes the compiler and compares outputs. All learning, sampling, execution, timing and statistics are native Makoto. The new files extend the F146 benchmark. Build in a temporary directory to keep derived code and binaries outside the repository.

## Assemble

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
base="$PWD/crates/kasumi-query/makoto"
results="$PWD/benchmarks/learned-scan"
saved="$results/ordering"
tmp=$(mktemp -d)
cp -R "$base/ordering" "$base/savings" "$base/executor" "$base/gate" "$base/scatter" "$base/selector" "$base/intersection" "$base/partition" "$tmp/"
cd "$tmp/ordering"
mkdir -p original shifted spatial new matched
src=../savings/bench/src/main.mkt
for pkg in measure fit bench; do
    mkdir -p "$pkg/src"
    sed -e 's/name = "ovfit"/name = "order'"$pkg"'"/' -e 's|savings = { path = ".." }|savings = { path = "../../savings" }|' ../savings/bench/fit.toml > "$pkg/Kamotsu.toml"
done
sed '/^    if scenario >= 80 {/,/^    }/d; /^    if scenario >= 60 {/,/^    }/d; /^\/\/ Separate training data/,$d' "$src" > prefix.mkt
cat prefix.mkt train.mkt > trainprefix.mkt
cat trainprefix.mkt > measure/src/main.mkt
sed 's/let n = 1 + s \/ 4;/let n = group_size(s);/' ../executor/bench/measure.mkt >> measure/src/main.mkt
cat trainprefix.mkt > fit/src/main.mkt
sed -n '/^\/\/ Work for a fixed/,/^\/\/ Paired comparisons/{ /^\/\/ Paired comparisons/!p; }' "$src" >> fit/src/main.mkt
sed '/^\/\/ Generate all calibration/,$d' ../savings/bench/fit.mkt >> fit/src/main.mkt
cat order.mkt learn.mkt >> fit/src/main.mkt
mkdir -p aggregate/src
cp ../savings/aggregate/Kamotsu.toml aggregate/
sed 's/direct/base/g' ../savings/aggregate/src/main.mkt > aggregate/src/main.mkt
mkdir -p cohorts/src
sed 's/orderstats/ordercohorts/' stats/Kamotsu.toml > cohorts/Kamotsu.toml
sed '/^\/\/ Inclusive thresholds/,$d' stats/src/main.mkt > cohorts/src/main.mkt
cat cohorts.mkt >> cohorts/src/main.mkt
cp "$saved/forest.mkt" forest.mkt
sed '/^\/\/ Paired comparisons/,$d; /^fn record(id: usize, scenario: usize)/a\
    if scenario >= 100 { return hold_record(id, scenario - 88); }
' "$src" > bench/src/main.mkt
cat hold.mkt order.mkt policy.mkt forest.mkt >> bench/src/main.mkt
sed -n '/^fn choose(/,/^fn audit(/{ /^fn audit(/!p; }' "$src" >> bench/src/main.mkt
cat audit.mkt >> bench/src/main.mkt
sed -n '/^fn scenario(/,/^fn main(/{ /^fn main(/!p; }' "$src" | sed -e 's/novel: bool)/novel: bool, held: bool, trace: bool)/' -e 's/let n = if novel/let n = if held {hold_dimensions(s)} else if novel/' -e 's/if novel { s + 68 }/if held {s + 88} else if novel { s + 68 }/' -e 's/let q = if novel/let q = if held {hold_query(j,s)} else if novel/' -e '/ok = audit(/s/q, s, j);/q, s, j, trace);/' >> bench/src/main.mkt
streams=../savings/bench/pair.mkt
sed '/^fn main()/,$d; s/new_/hold_/g; s/s + 68/s + 88/; s/direct/base/g' "$streams" >> bench/src/main.mkt
echo 'fn stream_header() uses io {' >> bench/src/main.mkt
sed -n '/^    print_str($/,/^    println();/{ p; }' "$streams" | sed 's/direct/base/g' >> bench/src/main.mkt
echo '}' >> bench/src/main.mkt
cat entry.mkt >> bench/src/main.mkt

for pkg in oracle inverse; do
    mkdir -p "$pkg/src"
    cp ../selector/bench/fixtures.toml "$pkg/Kamotsu.toml"
    sed -n '/^fn other_draw(/,/^}/p' "$src" > "$pkg/src/main.mkt"
    cat hold.mkt >> "$pkg/src/main.mkt"
done
sed 's/other_/hold_/g' ../selector/bench/fixtures.mkt >> oracle/src/main.mkt
cat verify-pairs.mkt >> inverse/src/main.mkt
for pkg in measure fit stats cohorts aggregate bench oracle inverse; do
    kamotsu --package "$pkg" fmt
done
~~~

## Build

~~~sh
for pkg in measure fit stats cohorts aggregate bench oracle inverse ../selector/verify; do
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~

The [build record](build.txt) describes the local rehearsal. The saved parameters are compiled into the benchmark. Refit separately to check they came from the archived clocks.

## Refit and check decisions

~~~sh
fit/target/release/orderfit "$saved/train.csv" > again.mkt
cmp again.mkt forest.mkt
oracle/target/release/holdout > matched/expected.txt
inverse/target/release/holdout > matched/matched.txt
cmp matched/expected.txt "$saved/matched/expected.txt"
cmp matched/matched.txt "$saved/matched/matched.txt"
bench=bench/target/release/orderbench
for panel in original shifted spatial new matched; do
    case "$panel" in
        original) cmd=a ;;
        shifted) cmd=b ;;
        spatial) cmd=c ;;
        new) cmd=d ;;
        matched) cmd=e ;;
    esac
    "$bench" "$cmd" > "$panel/choices.csv"
    "$bench" "${cmd}t" > "$panel/trace.csv"
    if test "$panel" != matched; then
        tail -n +2 "$panel/choices.csv" | cut -d, -f1,2,4,6,8,10,11 > now.txt
        tail -n +2 "$results/savings/$panel/choices.csv" | cut -d, -f1,2,3,6,8,11,12 > prior.txt
        cmp now.txt prior.txt
    fi
done
~~~

## Verify the clocks and recompute results

~~~sh
verify=../selector/verify/target/release/routerverify
raw="$saved/matched/raw.csv"
"$verify" "$raw" > matched/panel-lower.csv
"$verify" "$raw" m > matched/panel-median.csv
"$verify" "$raw" s > matched/stability.csv
"$verify" "$raw" c > matched/counts.txt
cmp matched/expected.txt matched/counts.txt
tail -n +2 matched/choices.csv | cut -d, -f1-3,6 > expected.txt
score=stats/target/release/orderstats
for q in lower median; do
    tail -n +2 "matched/panel-$q.csv" | cut -d, -f1-4 > measured.txt
    cmp expected.txt measured.txt
    for panel in original shifted spatial new matched; do
        case "$panel" in
            original) file="$results/scatter/$q.csv" ;;
            shifted) file="$results/gate/fresh/panel-$q.csv" ;;
            spatial) file="$results/executor/unseen/panel-$q.csv" ;;
            new) file="$results/savings/new/panel-$q.csv" ;;
            matched) file="matched/panel-$q.csv" ;;
        esac
        "$score" "$file" "$panel/choices.csv" > "$panel/$q.csv"
        "$score" "$file" "$panel/choices.csv" d > "$panel/$q-detail.csv"
    done
    cohorts/target/release/ordercohorts "$results/scatter/$q.csv" original/choices.csv "$results/gate/fresh/panel-$q.csv" shifted/choices.csv "$results/executor/unseen/panel-$q.csv" spatial/choices.csv "$results/savings/new/panel-$q.csv" new/choices.csv "matched/panel-$q.csv" matched/choices.csv > "cohorts-$q.csv"
done
for panel in original matched; do
    aggregate/target/release/ovaggregate "$saved/$panel/pair-1.csv" "$saved/$panel/pair-2.csv" "$saved/$panel/pair-3.csv" > "$panel/paired.csv"
done
for file in original/*.csv shifted/*.csv spatial/*.csv new/*.csv matched/*.csv matched/counts.txt cohorts-*.csv; do
    cmp "$file" "$saved/$file"
done
~~~

## Fresh measurements

Use a quiet machine if possible. Run the paid streams first. In the verification section above use the new input files in place of the saved timings and skip comparisons to archived outputs. Changing training clocks can also change model structure. To benchmark a new fit, substitute the refitted forest for the saved one during assembly and rebuild the benchmark.

~~~sh
for i in 1 2 3; do
    "$bench" p > "original/pair-$i.csv"
    "$bench" q > "matched/pair-$i.csv"
done
"$bench" m > matched/raw.csv
measure/target/release/ordermeasure > recalibration.csv
fit/target/release/orderfit recalibration.csv > alternative.mkt
~~~

## Additional fit by starting executor

Run in the same staged directory after the primary reports. The second build replaces only the selector, the extra diagnostic column and the fitted parameters. Its audit compares early stopping to the full feature calculation on every case.

~~~sh
mkdir -p cutoff/src compact/src
sed 's/orderfit/ordercut/' fit/Kamotsu.toml > cutoff/Kamotsu.toml
sed 's/orderfit/ordercompact/' fit/Kamotsu.toml > compact/Kamotsu.toml
sed '/^fn totals(/,$d' fit/src/main.mkt > cutoff/src/main.mkt
cat threshold.mkt >> cutoff/src/main.mkt
sed -n '/^fn main()/,$p' fit/src/main.mkt |sed 's/forest(\&x, \&gain, \&live, 16);/emit_thresholds(\&x, \&gain, \&live, true);/;s/forest(\&x, \&gain, \&live, 8);/emit_thresholds(\&x, \&gain, \&live, false);/' >> cutoff/src/main.mkt
cp "$saved/limits.mkt" limits.mkt
sed '/^\/\/ Paired comparisons/,$d; /^fn record(id: usize, scenario: usize)/a\
    if scenario >= 100 { return hold_record(id, scenario - 88); }
' "$src" > compact/src/main.mkt
cat hold.mkt order.mkt >> compact/src/main.mkt
sed -n '/^fn accept_offer(/,$p' policy.mkt | sed 's/let x = signals(\&a, \&b, n, cuts, info, true);/let short = shortcut(\&a, \&b, cuts, info);/;s/accept_offer(work, base, order_vote(x))/accept_offer(work, base, short[0])/' >> compact/src/main.mkt
cat limits.mkt early.mkt >> compact/src/main.mkt
sed -n '/^fn choose(/,/^fn audit(/{ /^fn audit(/!p; }' "$src" >> compact/src/main.mkt
sed '/let votes = order_vote(x);/a\
    let check = shortcut(\&a, \&b, cuts, info); if check[0] != votes || check[1] > 16 { return false; }
s/column(blind as u64);/column(blind as u64); column(if offer {check[1] as u64} else {0u64});/' audit.mkt >> compact/src/main.mkt
sed -n '/^fn scenario(/,/^fn main(/{ /^fn main(/!p; }' "$src" | sed -e 's/novel: bool)/novel: bool, held: bool, trace: bool)/' -e 's/let n = if novel/let n = if held {hold_dimensions(s)} else if novel/' -e 's/if novel { s + 68 }/if held {s + 88} else if novel { s + 68 }/' -e 's/let q = if novel/let q = if held {hold_query(j,s)} else if novel/' -e '/ok = audit(/s/q, s, j);/q, s, j, trace);/' >> compact/src/main.mkt
streams=../savings/bench/pair.mkt
sed '/^fn main()/,$d; s/new_/hold_/g; s/s + 68/s + 88/; s/direct/base/g' "$streams" >> compact/src/main.mkt
echo 'fn stream_header() uses io {' >> compact/src/main.mkt
sed -n '/^    print_str($/,/^    println();/{ p; }' "$streams" | sed 's/direct/base/g' >> compact/src/main.mkt
echo '}' >> compact/src/main.mkt
sed "s/votes,blind_votes/accept8,blind8,pairs/" entry.mkt >> compact/src/main.mkt
for pkg in cutoff compact; do
    kamotsu --package "$pkg" fmt
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~

~~~sh
cutoff/target/release/ordercut "$saved/train.csv" > refitted.mkt
cmp refitted.mkt limits.mkt
short=compact/target/release/ordercompact
mkdir -p compact-run
for panel in original shifted spatial new matched; do
    case "$panel" in
        original) cmd=a ;;
        shifted) cmd=b ;;
        spatial) cmd=c ;;
        new) cmd=d ;;
        matched) cmd=e ;;
    esac
    mkdir -p "compact-run/$panel"
    "$short" "$cmd" > "compact-run/$panel/choices.csv"
    "$short" "${cmd}t" > "compact-run/$panel/trace.csv"
    cut -d, -f1,2,4,6,8-11,15 "$panel/choices.csv" > base.txt
    cut -d, -f1,2,4,6,8-11,15 "compact-run/$panel/choices.csv" > control.txt
    cmp base.txt control.txt
    cut -d, -f1-18 "$panel/trace.csv" > base.txt
    cut -d, -f1-18 "compact-run/$panel/trace.csv" > control.txt
    cmp base.txt control.txt
done
~~~

~~~sh
score=stats/target/release/orderstats
for q in lower median; do
    for panel in original shifted spatial new matched; do
        case "$panel" in
            original) file="$results/scatter/$q.csv" ;;
            shifted) file="$results/gate/fresh/panel-$q.csv" ;;
            spatial) file="$results/executor/unseen/panel-$q.csv" ;;
            new) file="$results/savings/new/panel-$q.csv" ;;
            matched) file="matched/panel-$q.csv" ;;
        esac
        "$score" "$file" "compact-run/$panel/choices.csv" > "compact-run/$panel/$q.csv"
        "$score" "$file" "compact-run/$panel/choices.csv" d > "compact-run/$panel/$q-detail.csv"
    done
    cohorts/target/release/ordercohorts "$results/scatter/$q.csv" compact-run/original/choices.csv "$results/gate/fresh/panel-$q.csv" compact-run/shifted/choices.csv "$results/executor/unseen/panel-$q.csv" compact-run/spatial/choices.csv "$results/savings/new/panel-$q.csv" compact-run/new/choices.csv "matched/panel-$q.csv" compact-run/matched/choices.csv > "compact-run/cohorts-$q.csv"
done
controls="$saved/compact-run/original"
aggregate/target/release/ovaggregate "$controls/pair-1.csv" "$controls/pair-2.csv" "$controls/pair-3.csv" > compact-run/original/paired.csv
for file in compact-run/*/*.csv compact-run/cohorts-*.csv; do
    cmp "$file" "$saved/$file"
done
~~~

For the additional warm runs use `"$short" p` three times, redirecting to individual trial files. Use the identical assembled inputs for the three controls.

## Diagnostic with all adjacent ranks

The [full crossing calculation](../../../crates/kasumi-query/makoto/ordering/census.mkt) is a diagnostic only. It adds a comparison against the exact fraction in the slot normally assigned to the model without order features. It does not change the measured selector. In the all-ranks reports, method 0 uses the sampled threshold and method 2 uses the full fraction.

~~~sh
mkdir -p census/src
sed 's/ordercompact/ordercensus/' compact/Kamotsu.toml > census/Kamotsu.toml
cat census.mkt > census/src/main.mkt
sed -e '/^    let mut hidden = x;/,/^    let blind = blind_vote(hidden);/c\
    let d = info[6] as usize; if d >= n {return false;}\
    let population = census(\&a, \&b, d, cuts[2*d], cuts[2*d+1], work, offer);\
    let blind = population[0];
' -e 's/ || blind_vote(x) != blind//' -e '/column(if offer { check\[1\]/a\
        column(population[1] as u64); column(population[2] as u64);
' -e 's/accept8,blind8,pairs/accept8,census8,pairs,crossings,edges/' -e '/let checking = op >= 97/a\
    if !checking {return 1;}
' compact/src/main.mkt >> census/src/main.mkt
kamotsu --package census fmt
kamotsu --package census build --release --unreviewed
census=census/target/release/ordercensus
for panel in original shifted spatial new matched; do
    case "$panel" in
        original) cmd=a ;;
        shifted) cmd=b ;;
        spatial) cmd=c ;;
        new) cmd=d ;;
        matched) cmd=e ;;
    esac
    mkdir -p "all-ranks/$panel"
    "$census" "$cmd" > "all-ranks/$panel/choices.csv"
    "$census" "${cmd}t" > "all-ranks/$panel/trace.csv"
    cut -d, -f1-4,6-12,14-15 "compact-run/$panel/choices.csv" > base.txt
    cut -d, -f1-4,6-12,14-15 "all-ranks/$panel/choices.csv" > control.txt
    cmp base.txt control.txt
    cut -d, -f1-19,21 "compact-run/$panel/trace.csv" > base.txt
    cut -d, -f1-19,21 "all-ranks/$panel/trace.csv" > control.txt
    cmp base.txt control.txt
done
for q in lower median; do
    cohorts/target/release/ordercohorts "$results/scatter/$q.csv" all-ranks/original/choices.csv "$results/gate/fresh/panel-$q.csv" all-ranks/shifted/choices.csv "$results/executor/unseen/panel-$q.csv" all-ranks/spatial/choices.csv "$results/savings/new/panel-$q.csv" all-ranks/new/choices.csv "matched/panel-$q.csv" all-ranks/matched/choices.csv > "all-ranks/cohorts-$q.csv"
done
for file in all-ranks/*/*.csv all-ranks/cohorts-*.csv; do
    cmp "$file" "$saved/$file"
done
~~~
