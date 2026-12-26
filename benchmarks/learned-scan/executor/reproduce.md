# Reproduce F145

Run the following sections in one shell from the Kasumi root. Use the Makoto toolchain from the sibling checkout. The [build record](build.txt) includes hardware and stage information. The shell assembles entry points, invokes native programs and compares their output. All training, selection, execution, timing and statistical calculations run in Makoto.

## Build the native programs

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
base="$PWD/crates/kasumi-query/makoto"
saved="$PWD/benchmarks/learned-scan/executor"
f142="$saved/../selector"
f143="$saved/../scatter"
f144="$saved/../gate"
tmp=$(mktemp -d)
cp -R "$base/executor" "$base/gate" "$base/scatter" "$base/selector" "$base/intersection" "$base/partition" "$tmp/"
cd "$tmp/executor"
mkdir -p original shifted unseen oracle/src consistency/src
for pkg in measure fit pair ablate; do
    mkdir -p "$pkg/src"
    cp "bench/$pkg.toml" "$pkg/Kamotsu.toml"
done
src=bench/src/main.mkt
sed '/^    if scenario >= 60 {/,/^    }/d; /^\/\/ F145 independent panel/,$d' "$src" > calibration.mkt
for pkg in fit measure; do
    cat calibration.mkt "bench/$pkg.mkt" > "$pkg/src/main.mkt"
done
sed '/^fn choose(/,$d' "$src" > pair/src/main.mkt
cat bench/pair.mkt >> pair/src/main.mkt
sed '/^fn audit(/,$d' "$src" > ablate/src/main.mkt
cat bench/ablate.mkt >> ablate/src/main.mkt

cp score/consistency.toml consistency/Kamotsu.toml
sed '/^fn times100(/,$d' score/src/main.mkt > consistency/src/main.mkt
cat score/consistency.mkt >> consistency/src/main.mkt
cp ../selector/bench/fixtures.toml oracle/Kamotsu.toml
sed -n '/^fn other_draw(/,/^}/p' "$src" > oracle/src/main.mkt
sed -n '/^\/\/ F145 independent panel/,/^fn plain_weights(/{ /^fn plain_weights(/!p; }' "$src" >> oracle/src/main.mkt
sed 's/other_/unseen_/g' ../selector/bench/fixtures.mkt >> oracle/src/main.mkt
kamotsu --package oracle fmt
kamotsu --package . test --native
for pkg in . measure fit bench pair ablate aggregate score consistency oracle ../selector/verify ../selector/report; do
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~

## Refit and check every choice

~~~sh
fit/target/release/pickfit "$f142/train.csv" "$f143/extra.csv" "$saved/calibration.csv" > trained.mkt
sed -n '/^fn plain_weights(/,/^\/\/ Pair order /{ /^\/\/ Pair order /!p; }' "$src" > embedded.mkt
cmp trained.mkt embedded.mkt
cmp trained.mkt "$saved/trained.mkt"
run=bench/target/release/pickbench
variant=ablate/target/release/pickablate
"$run" a > original/choices.csv
"$run" b > shifted/choices.csv
"$run" c > unseen/choices.csv
"$variant" a > original/variants.csv
"$variant" b > shifted/variants.csv
"$variant" c > unseen/variants.csv
oracle/target/release/holdout > unseen/oracle.txt
for suite in original shifted; do
    hist=original
    if test "$suite" = shifted; then hist=fresh; fi
    tail -n +2 "$suite/choices.csv" | cut -d, -f1,2,4-6 > now.txt
    tail -n +2 "$f144/$hist/choices.csv" | cut -d, -f1-3,5,6 > prior.txt
    cmp now.txt prior.txt
    tail -n +2 "$suite/choices.csv" | cut -d, -f8 > now.txt
    tail -n +2 "$f144/$hist/choices.csv" | cut -d, -f4 > prior.txt
    cmp now.txt prior.txt
done
~~~

## Recompute results from the archived batches

~~~sh
verify=../selector/verify/target/release/routerverify
report=../selector/report/target/release/selectorreport
score=score/target/release/pickscore
aggregate=aggregate/target/release/pickaggregate
cons=consistency/target/release/pickconsistency
raw="$saved/unseen/raw.csv"
"$verify" "$raw" > unseen/panel-lower.csv
"$verify" "$raw" m > unseen/panel-median.csv
"$verify" "$raw" s > unseen/stability.csv
"$verify" "$raw" c > unseen/counts.txt
cmp unseen/counts.txt unseen/oracle.txt
tail -n +2 unseen/choices.csv | cut -d, -f1,2,3,6 > expected.txt
for q in lower median; do
    tail -n +2 "unseen/panel-$q.csv" | cut -d, -f1-4 > measured.txt
    cmp expected.txt measured.txt
done
"$report" unseen/panel-lower.csv > unseen/summary.csv
"$report" unseen/panel-median.csv > unseen/sensitivity.csv
for q in lower median; do
    "$cons" "$f142/$q.csv" "$f143/$q.csv" original/choices.csv > "original/archives-$q.csv"
    for suite in original shifted unseen; do
        case "$suite" in
            original) fixed="$f143/$q.csv" ;;
            shifted) fixed="$f144/fresh/panel-$q.csv" ;;
            unseen) fixed="unseen/panel-$q.csv" ;;
        esac
        "$score" "$fixed" "$suite/choices.csv" > "$suite/$q.csv"
        "$score" "$fixed" "$suite/choices.csv" d > "$suite/$q-detail.csv"
        "$score" "$fixed" "$suite/variants.csv" > "$suite/variants-$q.csv"
    done
    "$score" "$f142/$q.csv" original/choices.csv > "original/earlier-$q.csv"
    "$score" "$f142/$q.csv" original/choices.csv d > "original/earlier-$q-detail.csv"
done
for suite in original shifted unseen; do
    case "$suite" in
        original) root="$f143/" ;;
        shifted) root="$f144/fresh/panel-" ;;
        unseen) root="unseen/panel-" ;;
    esac
    "$cons" "${root}lower.csv" "${root}median.csv" "$suite/choices.csv" > "$suite/orders.csv"
    "$aggregate" "$saved/$suite/pair-1.csv" "$saved/$suite/pair-2.csv" "$saved/$suite/pair-3.csv" > "$suite/paired.csv"
done
for file in original/*.csv shifted/*.csv unseen/*.csv unseen/*.txt; do
    cmp "$file" "$saved/$file"
done
~~~

## Collect new timings

Use a quiet host if available. These commands run the primary paired benchmark first. Substitute the new raw files in the scoring section above, skipping the comparisons against archived files. A fresh timing run need not reproduce the same durations.

~~~sh
for i in 1 2 3; do
    pair/target/release/pickpair > "original/pair-$i.csv"
    pair/target/release/pickpair f > "shifted/pair-$i.csv"
    pair/target/release/pickpair u > "unseen/pair-$i.csv"
done
"$run" u > unseen/raw.csv
~~~

For new training data, in a separate staged copy use the following before running the checks and collecting new timings. Preserve the new constants and calibration data together. Update the previous calibration inputs too if measuring a new machine. This changes the model, so skip comparisons to archived output.

~~~sh
measure/target/release/pickmeasure > calibration.csv
fit/target/release/pickfit "$f142/train.csv" "$f143/extra.csv" calibration.csv > new.mkt
for pkg in bench pair ablate; do
    file="$pkg/src/main.mkt"
    sed '/^fn plain_weights(/,$d' "$file" > start.mkt
    sed -n '/^\/\/ Pair order /,$p' "$file" > end.mkt
    cat start.mkt new.mkt end.mkt > "$file"
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~
