# Reproduce F144

From Kasumi, use the Makoto toolchain in the sibling `makoto` checkout. The reference stack limit was 8,176 KiB. See the [native build record](build.txt). All training, selection, checking, timing and statistics run in Makoto. Shell commands stage identical entry points in a temporary directory and compare files.

## Build

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
base="$PWD/crates/kasumi-query/makoto"
saved="$PWD/benchmarks/learned-scan/gate"
f143="$saved/../scatter"
f142="$saved/../selector"
tmp=$(mktemp -d)
cp -R "$base/gate" "$base/scatter" "$base/selector" "$base/intersection" "$base/partition" "$tmp/"
cd "$tmp/gate"
mkdir -p original fresh check/src fixtures/src
for pkg in train pair screen decisiontime; do
    mkdir -p "$pkg/src"
    cp "bench/$pkg.toml" "$pkg/Kamotsu.toml"
done
src=bench/src/main.mkt
sed '/^\/\/ F144 independent test/,$d;s/fresh_record(id, scenario - 20)/gate_record(id, scenario - 32)/' "$src" > train/src/main.mkt
cat bench/train.mkt >> train/src/main.mkt
for pkg in pair screen; do
    sed '/^\/\/ Recompute plans/,$d' "$src" > "$pkg/src/main.mkt"
    cat "bench/$pkg.mkt" >> "$pkg/src/main.mkt"
done
sed '/^fn scenario(/,$d' screen/src/main.mkt > decisiontime/src/main.mkt
cat bench/decisiontime.mkt >> decisiontime/src/main.mkt
cp score/check.toml check/Kamotsu.toml
sed '/^fn times100(/,$d' score/src/main.mkt > check/src/main.mkt
cat score/check.mkt >> check/src/main.mkt

cp ../selector/bench/fixtures.toml fixtures/Kamotsu.toml
sed -n '/^fn other_draw(/,/^}/p' "$src" > fixtures/src/main.mkt
sed -n '/^\/\/ F144 independent test/,/^fn learned(/{ /^fn learned(/!p; }' "$src" >> fixtures/src/main.mkt
sed 's/other_/fresh_/g' ../selector/bench/fixtures.mkt >> fixtures/src/main.mkt
kamotsu --package fixtures fmt
kamotsu --package . test --native
for pkg in . train fit bench pair score check screen decisiontime aggregate fixtures ../selector/verify ../selector/report; do
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~

## Check the fit, choices and interval bounds

~~~sh
fit/target/release/gatefit "$saved/training.csv" > trained.mkt
sed -n '/^fn learned(/,/^\/\/ Policies 0,/{ /^\/\/ Policies 0,/!p; }' "$src" > embedded.mkt
cmp trained.mkt embedded.mkt
cmp trained.mkt "$saved/trained.mkt"
sed -n '/^fn with_locality(/,/^\/\/ Policy 0 uses/{ /^\/\/ Policy 0 uses/!p; }' "$src" > base-model.mkt
cmp base-model.mkt "$f143/fitted.mkt"
run=bench/target/release/gatebench
"$run" a > original/choices.csv
"$run" b > fresh/choices.csv
screen/target/release/gatescreen > screen.csv
fixtures/target/release/holdout > fresh/oracle.txt
for file in original/choices.csv fresh/choices.csv screen.csv fresh/oracle.txt; do
    cmp "$file" "$saved/$file"
done
~~~

## Replay the saved evidence

~~~sh
verify=../selector/verify/target/release/routerverify
report=../selector/report/target/release/selectorreport
score=score/target/release/gatescore
check=check/target/release/gatecheck
aggregate=aggregate/target/release/gateaggregate
"$verify" "$saved/fresh/raw.csv" > fresh/panel-lower.csv
"$verify" "$saved/fresh/raw.csv" m > fresh/panel-median.csv
"$verify" "$saved/fresh/raw.csv" s > fresh/stability.csv
"$verify" "$saved/fresh/raw.csv" c > fresh/counts.txt
cmp fresh/counts.txt fresh/oracle.txt
"$report" fresh/panel-lower.csv > fresh/summary.csv
"$report" fresh/panel-median.csv > fresh/sensitivity.csv
for q in lower median; do
    "$score" "$f143/$q.csv" original/choices.csv > "original/$q.csv"
    "$score" "$f143/$q.csv" original/choices.csv d > "original/$q-detail.csv"
    "$check" "$f143/$q.csv" original/choices.csv > "original/diagnostic-$q.csv"
    "$score" "$f142/$q.csv" original/choices.csv > "original/earlier-$q.csv"
    "$score" "$f142/$q.csv" original/choices.csv d > "original/earlier-$q-detail.csv"
    "$check" "$f142/$q.csv" original/choices.csv > "original/diagnostic-earlier-$q.csv"
    "$score" "fresh/panel-$q.csv" fresh/choices.csv > "fresh/$q.csv"
    "$score" "fresh/panel-$q.csv" fresh/choices.csv d > "fresh/$q-detail.csv"
    "$check" "fresh/panel-$q.csv" fresh/choices.csv > "fresh/diagnostic-$q.csv"
done
for suite in original fresh; do
    "$aggregate" "$saved/$suite/pair-1.csv" "$saved/$suite/pair-2.csv" "$saved/$suite/pair-3.csv" > "$suite/paired.csv"
done
for file in original/*.csv fresh/*.csv fresh/counts.txt; do
    cmp "$file" "$saved/$file"
done
~~~

## Collect new timings

Run these sequentially on an otherwise quiet host. The first loop is the primary comparison of policies. The next program measures individual executors on the fresh panel, and the final one measures the decision alone. To measure fixed executors again on the original panel, run `"$run"` without arguments. For new data, substitute the new files in the replay steps above and skip comparisons with archived times.

~~~sh
for i in 1 2 3; do
    pair/target/release/gatepair > "original/pair-$i.csv"
    pair/target/release/gatepair f > "fresh/pair-$i.csv"
done
"$run" f > fresh/raw.csv
decisiontime/target/release/gatetime > decisiontime.csv
~~~

To learn a new tree, use the following in a separate staged copy before auditing choices and collecting measurements. Keep the raw training data and replacement trees together.

~~~sh
train/target/release/gatetrain > training.csv
fit/target/release/gatefit training.csv > new.mkt
for pkg in bench pair screen decisiontime; do
    file="$pkg/src/main.mkt"
    sed '/^fn learned(/,$d' "$file" > start.mkt
    sed -n '/^\/\/ Policies 0,/,$p' "$file" > end.mkt
    cat start.mkt new.mkt end.mkt > "$file"
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~
