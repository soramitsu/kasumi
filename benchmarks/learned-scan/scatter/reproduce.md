# Reproduce F143

Start in the Kasumi checkout with the Makoto toolchain in the sibling `makoto` directory. Use a stack limit of at least 8,176 KiB on the reference ARM64 machine. See [build and proof records](build.txt). Shell commands here copy and assemble source files, invoke native programs and compare outputs. All planning, training, timing, auditing and scoring code is Makoto.

## Build in a temporary directory

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
base="$PWD/crates/kasumi-query/makoto"
saved="$PWD/benchmarks/learned-scan/scatter"
prev="$saved/../selector"
tmp=$(mktemp -d)
cp -R "$base/scatter" "$base/selector" "$base/intersection" "$base/partition" "$tmp/"
cd "$tmp/scatter"

for pkg in calibrate fit pair checks; do
    mkdir -p "$pkg/src"
    cp "bench/$pkg.toml" "$pkg/Kamotsu.toml"
    case $pkg in
        calibrate) sed '/^\/\/ At most 16 adjacent/,$d' bench/src/main.mkt ;;
        fit) sed '/^\/\/ Learned solely from/,$d' bench/src/main.mkt ;;
        pair|checks) sed '/^\/\/ Recompute plans/,$d' bench/src/main.mkt ;;
    esac > "$pkg/src/main.mkt"
    cat "bench/$pkg.mkt" >> "$pkg/src/main.mkt"
done
kamotsu --package . test --native
for pkg in . bench calibrate fit checks pair probe compare ../selector/verify ../selector/report; do
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~

The four appended entry points reuse the exact snapshot and executor definitions. The calibration program does not include fitted weights. The fit program has the feature definitions and sees only the two calibration files. The pair and check programs share all pre-execution code with the timed selector.

## Verify coefficients, choices and sampling

~~~sh
fit/target/release/scatfit "$prev/train.csv" "$saved/extra.csv" > fitted.mkt
cmp fitted.mkt "$saved/fitted.mkt"
sed -n '/^fn with_locality(/,/^\/\/ Policy 0 uses/{ /^\/\/ Policy 0 uses/!p; }' bench/src/main.mkt > embedded.mkt
cmp fitted.mkt embedded.mkt
run=bench/target/release/scatbench
"$run" a > choices.csv
"$run" d > features.csv
checks/target/release/scatcheck > checks.csv
for file in choices.csv features.csv checks.csv; do
    cmp "$file" "$saved/$file"
done
~~~

## Recompute statistics from saved batches

~~~sh
verify=../selector/verify/target/release/routerverify
report=../selector/report/target/release/selectorreport
compare=compare/target/release/scattercompare
"$verify" "$saved/raw.csv" > lower.csv
"$verify" "$saved/raw.csv" m > median.csv
"$verify" "$saved/raw.csv" c > counts.txt
"$verify" "$saved/raw.csv" s > stability.csv
cmp counts.txt "$prev/counts.txt"
"$report" lower.csv > summary.csv
"$report" median.csv > sensitivity.csv
for q in lower median; do
    "$compare" "$q.csv" choices.csv > "fresh-$q.csv"
    "$compare" "$q.csv" choices.csv d > "fresh-$q-detail.csv"
    "$compare" "$prev/$q.csv" choices.csv > "archived-$q.csv"
    "$compare" "$prev/$q.csv" choices.csv d > "archived-$q-detail.csv"
done
for file in lower.csv median.csv counts.txt stability.csv summary.csv sensitivity.csv fresh-*.csv archived-*.csv; do
    cmp "$file" "$saved/$file"
done
~~~

## Collect new measurements

Run the programs sequentially on a quiet host. Run the paired comparison three times with the same binary and weights. Each program writes its own raw observations. The paired and probe programs calculate their own order statistics. To score fresh timings, substitute the new `raw.csv` in the verifier commands and skip comparisons with the saved timings.

~~~sh
"$run" > raw.csv
pair/target/release/scatpair > paired.csv
pair/target/release/scatpair > paired-2.csv
pair/target/release/scatpair > paired-3.csv
probe/target/release/scatterprobe > probe.csv
~~~

To replace the extra calibration timings, run the commands below before generating new choices and timings. This yields a different fit. Keep the original training panel fixed for comparison with this experiment.

~~~sh
calibrate/target/release/routerbench > extra.csv
fit/target/release/scatfit "$prev/train.csv" extra.csv > new.mkt
for pkg in bench pair checks; do
    file="$pkg/src/main.mkt"
    sed '/^fn with_locality(/,$d' "$file" > start.mkt
    sed -n '/^\/\/ Policy 0 uses/,$p' "$file" > end.mkt
    cat start.mkt new.mkt end.mkt > "$file"
    kamotsu --package "$pkg" build --release --unreviewed
done
~~~

