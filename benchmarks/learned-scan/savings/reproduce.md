# Reproduce F146

Run these sections in one shell from the Kasumi root. The shell stages shared source fragments in a temporary directory, invokes Kamotsu and compares outputs. The trainer, selector, meters, executors and reports use native Makoto throughout. Use the sibling toolchain and see the [build record](build.txt) for the exact version.

## Stage the native programs

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
base="$PWD/crates/kasumi-query/makoto"
saved="$PWD/benchmarks/learned-scan/savings"
results="$saved/.."
tmp=$(mktemp -d)
cp -R "$base/savings" "$base/executor" "$base/gate" "$base/scatter" "$base/selector" "$base/intersection" "$base/partition" "$tmp/"
cd "$tmp/savings"
mkdir -p original shifted spatial new checker/src isolate/src
for pkg in measure fit price lean pair stratify conditional retest; do
    mkdir -p "$pkg/src"
    cp "bench/$pkg.toml" "$pkg/Kamotsu.toml"
done
src=bench/src/main.mkt
sed '/^    if scenario >= 80 {/,/^    }/d; /^    if scenario >= 60 {/,/^    }/d; /^\/\/ F145 independent panel/,$d' "$src" > training.mkt
sed -n '/^\/\/ Work for a fixed/,/^fn strategy(/{ /^fn strategy(/!p; }' "$src" > features.mkt
sed -n '/^fn strategy(/,/^\/\/ Verify the specialization/{ /^\/\/ Verify the specialization/!p; }' "$src" > decisions.mkt
sed -n '/^fn batches(/,/^\/\/ Paired comparisons/{ /^\/\/ Paired comparisons/!p; }' "$src" > fees.mkt
cmp decisions.mkt "$saved/decisions.mkt"
cmp fees.mkt "$saved/fees.mkt"

cat training.mkt ../executor/bench/measure.mkt > measure/src/main.mkt
cat training.mkt features.mkt bench/fit.mkt > fit/src/main.mkt
cat training.mkt features.mkt decisions.mkt bench/price.mkt > price/src/main.mkt
sed -n '/^\/\/ Verify the specialization/,/^fn batches(/{ /^fn batches(/!p; }' "$src" > reduced.mkt
cat training.mkt features.mkt decisions.mkt reduced.mkt bench/lean.mkt > lean/src/main.mkt
sed '/^fn choose(/,$d' "$src" > pair/src/main.mkt
cat bench/pair.mkt >> pair/src/main.mkt

sed '/^fn emit(/,$d' fit/src/main.mkt > stratify/src/main.mkt
cat bench/stratify.mkt >> stratify/src/main.mkt
sed -n '/^fn main()/,$p' fit/src/main.mkt >> stratify/src/main.mkt
sed '/^fn strategy(/,$d' "$src" > conditional/src/main.mkt
cat "$saved/separate.mkt" >> conditional/src/main.mkt
sed '/^fn meter(/,$d; s/proposal(x, strategy())/proposal(x, by_work(work))/' bench/price.mkt >> conditional/src/main.mkt
cat "$saved/charge.mkt" >> conditional/src/main.mkt
sed -n '/^\/\/ Paired comparisons/,$p' "$src" | sed '/let complete = inspect(/,/^    }$/d; s/!compatible() || prices(batches())/prices(batches())/;s/if len > 0 \&\& !checking .*/if !checking {/' >> conditional/src/main.mkt
kamotsu --package conditional fmt
sed '/^fn choose(/,$d' conditional/src/main.mkt > retest/src/main.mkt
sed 's/!compatible() || prices(batches())/prices(batches())/' bench/pair.mkt >> retest/src/main.mkt

cp ../selector/bench/fixtures.toml checker/Kamotsu.toml
sed -n '/^fn other_draw(/,/^}/p' "$src" > checker/src/main.mkt
sed -n '/^\/\/ F146 independent panel/,/^\/\/ Work for a fixed/{ /^\/\/ Work for a fixed/!p; }' "$src" >> checker/src/main.mkt
sed 's/other_/new_/g' ../selector/bench/fixtures.mkt >> checker/src/main.mkt
kamotsu --package checker fmt
cp aggregate/isolate.toml isolate/Kamotsu.toml
sed '/^\/\/ The pooled row/,$d' aggregate/src/main.mkt > isolate/src/main.mkt
sed -n '/^\/\/ Both files/,/^fn column(/{ /^fn column(/!p; }' score/src/main.mkt | sed 's/^fn parse(/fn parse_choices(/' >> isolate/src/main.mkt
cat aggregate/isolate.mkt >> isolate/src/main.mkt
~~~

## Build and verify

~~~sh
kamotsu --package . test --native
for pkg in . measure fit price lean bench pair stratify conditional retest score aggregate isolate checker ../selector/verify ../selector/report; do
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~

## Refit from archived clocks and check the full answers

~~~sh
fit/target/release/ovfit "$results/selector/train.csv" "$results/scatter/extra.csv" "$saved/calibration.csv" > fitted.mkt
cmp fitted.mkt decisions.mkt
stratify/target/release/ovstratify "$results/selector/train.csv" "$results/scatter/extra.csv" "$saved/calibration.csv" > separate.mkt
cmp separate.mkt "$saved/separate.mkt"
checker/target/release/holdout > new/oracle.txt
cmp new/oracle.txt "$saved/new/oracle.txt"
for panel in original shifted spatial new; do
    case "$panel" in
        original) cmd=a ;;
        shifted) cmd=b ;;
        spatial) cmd=c ;;
        new) cmd=d ;;
    esac
    bench/target/release/ovbench "$cmd" > "$panel/choices.csv"
    conditional/target/release/ovconditional "$cmd" > "$panel/conditional.csv"
    for method in choices conditional; do
        sourcefile="$panel/$method.csv"
        cmp "$sourcefile" "$saved/$sourcefile"
        tail -n +2 "$sourcefile" | cut -d, -f3 > paid.txt
        tail -n +2 "$sourcefile" | cut -d, -f7 > free.txt
        cmp paid.txt free.txt
    done
    cut -d, -f1,2,4-6,8,13 "$panel/choices.csv" > same.txt
    cut -d, -f1,2,4-6,8,13 "$panel/conditional.csv" > control.txt
    cmp same.txt control.txt
    if test "$panel" != new; then
        hist="$panel"
        if test "$panel" = spatial; then hist=unseen; fi
        tail -n +2 "$panel/choices.csv" | cut -d, -f4-6 > now.txt
        tail -n +2 "$results/executor/$hist/choices.csv" | cut -d, -f3,5,6 > prior.txt
        cmp now.txt prior.txt
    fi
done
~~~

The paid and zero-charge choices agree for these saved inputs. A new calibration can legitimately change that check.

## Replay every report

~~~sh
score=score/target/release/scores
aggregate=aggregate/target/release/ovaggregate
isolate=isolate/target/release/isolate
verify=../selector/verify/target/release/routerverify
report=../selector/report/target/release/selectorreport
raw="$saved/new/raw.csv"
"$verify" "$raw" > new/panel-lower.csv
"$verify" "$raw" m > new/panel-median.csv
"$verify" "$raw" s > new/stability.csv
"$verify" "$raw" c > new/counts.txt
cmp new/oracle.txt new/counts.txt
tail -n +2 new/choices.csv | cut -d, -f1,2,3,6 > expected.txt
for q in lower median; do
    tail -n +2 "new/panel-$q.csv" | cut -d, -f1-4 > checked.txt
    cmp expected.txt checked.txt
    for panel in original shifted spatial new; do
        case "$panel" in
            original) file="$results/scatter/$q.csv" ;;
            shifted) file="$results/gate/fresh/panel-$q.csv" ;;
            spatial) file="$results/executor/unseen/panel-$q.csv" ;;
            new) file="new/panel-$q.csv" ;;
        esac
        "$score" "$file" "$panel/choices.csv" > "$panel/$q.csv"
        "$score" "$file" "$panel/choices.csv" d > "$panel/$q-detail.csv"
        "$score" "$file" "$panel/conditional.csv" > "$panel/conditional-$q.csv"
        "$score" "$file" "$panel/conditional.csv" d > "$panel/conditional-$q-detail.csv"
    done
    "$score" "$results/selector/$q.csv" original/choices.csv > "original/earlier-$q.csv"
done
"$score" "$results/selector/lower.csv" original/conditional.csv > original/conditional-earlier-lower.csv
"$report" new/panel-lower.csv > new/summary.csv
"$report" new/panel-median.csv > new/sensitivity.csv
mkdir -p retest
for panel in original shifted spatial new retest; do
    picks="$panel/choices.csv"
    if test "$panel" = retest; then picks=original/conditional.csv; fi
    "$aggregate" "$saved/$panel/pair-1.csv" "$saved/$panel/pair-2.csv" "$saved/$panel/pair-3.csv" > "$panel/paired.csv"
    "$isolate" "$saved/$panel/pair-1.csv" "$saved/$panel/pair-2.csv" "$saved/$panel/pair-3.csv" "$picks" > "$panel/isolation.csv"
done
for file in original/*.csv shifted/*.csv spatial/*.csv new/*.csv new/*.txt retest/*.csv; do
    cmp "$file" "$saved/$file"
done
~~~

## Run fresh timings

Use a quiet machine if possible. These commands run measurements sequentially. In the report section above substitute the new timing files for the corresponding archived inputs and omit comparisons with archived outputs.

~~~sh
for i in 1 2 3; do
    pair/target/release/ovpair > "original/pair-$i.csv"
    pair/target/release/ovpair f > "shifted/pair-$i.csv"
    pair/target/release/ovpair u > "spatial/pair-$i.csv"
    pair/target/release/ovpair n > "new/pair-$i.csv"
done
bench/target/release/ovbench n > new/raw.csv
for i in 1 2 3; do
    retest/target/release/ovretest > "retest/pair-$i.csv"
done
~~~

To retime the 256 newer calibration cases or either inspection cost, use the following commands in the staged copy. The two meters use the frozen shared tree. Each produces Makoto with all raw batches, digests and the four prices. Remeasuring them does not change binaries already built.

~~~sh
measure/target/release/ovmeasure > calibration.csv
price/target/release/ovprice > full-prices.mkt
lean/target/release/ovlean > reduced-prices.mkt
~~~

A different training run must keep its own parameters and compatible feature set. Refit with the new calibration file and rebuild the meter and benchmark with the resulting constants before timing. The reduced feature implementation checks which splits it can support at startup.
