# Reproduce the online comparison

The algorithms, workload generators, parser, oracle, elapsed timing and statistics all run in native Makoto. Shell commands below stage existing source files, invoke the tools and compare outputs. The supplemental CPU measurements use macOS process accounting. Build in a temporary copy. The [build record](ready/build.txt) identifies the S0 toolchain. These are unreviewed local release builds with proof replay.

## Build

Start at the Kasumi root. The driver shares F141's executors, the previous bit-slice experiment's generated workloads and Covertype reader, and F142's additional layouts. The rename lets the extended row generator call the original one.

~~~sh
set -e
export PATH="$PWD/../makoto/target/release:$PATH"
ev="$PWD/benchmarks/learned-scan/slices/race"
src="$PWD/crates/kasumi-query/makoto"
work=$(mktemp -d)
export KAMOTSU_EVIDENCE_CACHE="$work/cache"
ulimit -s 32768
cp -R "$src/slices" "$src/partition" "$src/intersection" "$work/"
cd "$work/slices"
mkdir -p race/src
{
  sed -e '/^\/\/ Audit each bit/,$d' -e 's/^fn record(/fn original(/' ../partition/bench/src/main.mkt
  sed '/^\/\/ A pass of 32/,$d' bench/driver.mkt
  sed '/^fn column(/,$d' cover/src/main.mkt
  sed -n '/^fn other_dimensions(/,/^\/\/ Use all twelve original layouts/{ /^\/\/ Use all twelve original layouts/!p; }' "$src/selector/bench/src/main.mkt"
  cat race/driver.mkt
} > race/src/main.mkt
kamotsu --package race fmt
mkdir -p race/points/src
{
  sed -e '/^\/\/ Audit each bit/,$d' -e 's/^fn record(/fn original(/' ../partition/bench/src/main.mkt
  sed '/^\/\/ A pass of 32/,$d' bench/driver.mkt
  sed '/^\/\/ Prepare identical requests/,$d' race/driver.mkt
  sed -n '/^fn race_arg(/,/^}/p' race/driver.mkt
  cat race/points/driver.mkt
} > race/points/src/main.mkt
kamotsu --package race/points fmt
mkdir -p race/sweep/src
{
  sed -e '/^fn load(/,/^}/d' -e '/^fn write_work(/,$d' race/src/main.mkt
  sed -n '/^fn race_arg(/,/^}/p' race/driver.mkt
  sed '/^fn measure(/,$d' race/points/driver.mkt
  cat race/sweep/driver.mkt
} > race/sweep/src/main.mkt
kamotsu --package race/sweep fmt
mkdir -p race/column/src
{
  sed '/^\/\/ The same executor call/,$d' race/sweep/src/main.mkt
  cat race/column/driver.mkt
} > race/column/src/main.mkt
kamotsu --package race/column fmt
mkdir -p shuffle/src
cp race/Kamotsu.toml shuffle/Kamotsu.toml
{
  sed '/^fn main(/,$d' race/src/main.mkt
  cat race/shuffled.mkt
} > shuffle/src/main.mkt
kamotsu --package shuffle fmt
mkdir -p pilot/src
cp race/points/report/Kamotsu.toml pilot/
{
  sed '/^\/\/ Recompute the fixed pass/,$d' race/points/report/src/main.mkt
  sed -n '/^fn read_user(/,/^}/p' race/points/report/src/main.mkt
  cat "$ev/packed/trials/pilot.mkt"
} > pilot/src/main.mkt
kamotsu --package pilot fmt
kamotsu --package pilot build --release --unreviewed
mkdir -p detail/src
cp race/points/report/Kamotsu.toml detail/
{
  sed '/^\/\/ Recompute the fixed pass/,$d' race/points/report/src/main.mkt
  sed -n '/^fn read_user(/,/^}/p' race/points/report/src/main.mkt
  cat "$ev/block-masks/trials/compare.mkt"
} > detail/src/main.mkt
kamotsu --package detail fmt
kamotsu --package detail build --release --unreviewed
mkdir -p sample/src
cp race/points/report/Kamotsu.toml sample/
{
  sed '/^\/\/ Recompute the fixed pass/,$d' race/points/report/src/main.mkt
  sed -n '/^fn read_user(/,/^}/p' race/points/report/src/main.mkt |
    sed 's/fn read_user(times: \&mut \[u64\])/fn read_user(times: \&mut [u64], expected: usize)/;s/count == 24/count == expected/'
  cat "$ev/ready/trials/compare.mkt"
} > sample/src/main.mkt
kamotsu --package sample fmt
kamotsu --package sample build --release --unreviewed
kamotsu --package online check
kamotsu --package online test --native
kamotsu --package column check
kamotsu --package column test --native
kamotsu --package column/checks build --release --unreviewed
kamotsu --package race/column build --release --unreviewed
kamotsu --package online/checks build --release --unreviewed
kamotsu --package race build --release --unreviewed
kamotsu --package race/report build --release --unreviewed
kamotsu --package race/points build --release --unreviewed
kamotsu --package race/points/report build --release --unreviewed
kamotsu --package race/sweep build --release --unreviewed
kamotsu --package shuffle build --release --unreviewed
online/checks/target/release/onlinechecks > checks.txt
cmp checks.txt "$ev/fused/checks.txt"
column/checks/target/release/columnchecks > columnchecks.txt
cmp columnchecks.txt "$ev/ready/checks.txt"
sample=sample/target/release/pointreport
compare=detail/target/release/pointreport
pilot=pilot/target/release/pointreport
columnbench=race/column/target/release/columnbench
run=race/target/release/slicerace
report=race/report/target/release/racereport
points=race/points/target/release/pointbench
summary=race/points/report/target/release/pointreport
sweep=race/sweep/target/release/sweep
shuffle=shuffle/target/release/slicerace
~~~

## Inputs and validation

Use the unchanged [UCI Covertype archive](https://archive.ics.uci.edu/static/public/31/covertype.zip). Only the main suite's scenarios 15 and 16 read the file.

~~~sh
curl -fLsS https://archive.ics.uci.edu/static/public/31/covertype.zip -o "$work/cover.zip"
unzip -p "$work/cover.zip" covtype.data.gz | gzip -dc > "$work/covtype.data"
cov="$work/covtype.data"
echo "0a9371cef7c964b5475d6053cc3e0894a5aa6f65ad1ed3ecb01c45aa96217945  $cov" | shasum -a 256 -c -
"$run" "$cov" 0 > audit.csv
"$run" "$cov" 0 18 25 > holdout.csv
cmp audit.csv "$ev/groups/audit.csv"
cmp holdout.csv "$ev/groups/holdout/audit.csv"
"$points" 0 > points-audit.csv
cmp points-audit.csv "$ev/groups/points/audit.csv"
d="$ev/ready"
"$summary" "$d/points/row.csv" points-audit.csv d "$d/points/row.time" > replay.csv
cmp replay.csv "$d/points/row-summary.csv"
for group in probes control; do
  case "$group" in
    probes) forward=r; reverse=R ;;
    control) forward=p; reverse=P ;;
  esac
  "$summary" "$d/$group/first.csv" points-audit.csv "$forward" "$d/$group/first.time" > replay.csv
  cmp replay.csv "$d/$group/first-summary.csv"
  "$summary" "$d/$group/repeat.csv" points-audit.csv "$reverse" "$d/$group/repeat.time" > replay.csv
  cmp replay.csv "$d/$group/repeat-summary.csv"
done
for trial in trials/filters trials/prefix trials/skew grid/trial offsets/trial; do
  out="$d/$trial-summary.csv"
  case "$trial" in
    trials/filters) flag=f ;;
    trials/prefix) flag=p ;;
    trials/skew) flag=s ;;
    grid/trial) flag=g; out="$d/grid/summary.csv" ;;
    offsets/trial) flag=o; out="$d/offsets/summary.csv" ;;
  esac
  "$sample" "$d/$trial.csv" audit.csv "$flag" "$d/$trial.time" > replay.csv
  cmp replay.csv "$out"
done
for d in "$ev/ready" "$ev/ready/equality"; do
  for part in . holdout; do
    audit="$ev/groups/$part/audit.csv"
    for rev in . repeat; do
      "$report" "$audit" "$d/$rev/$part/results.csv" > replay.csv
      cmp replay.csv "$d/$rev/$part/summary.csv"
      "$report" "$audit" "$d/$rev/$part/results.csv" t > replay.csv
      cmp replay.csv "$d/$rev/$part/tally.csv"
    done
    "$report" "$audit" "$d/$part/results.csv" r "$d/repeat/$part/results.csv" > replay.csv
    cmp replay.csv "$d/$part/combined.csv"
    "$report" "$audit" "$d/$part/results.csv" rt "$d/repeat/$part/results.csv" > replay.csv
    cmp replay.csv "$d/$part/combined-tally.csv"
  done
done
d="$ev/block-masks"
cut -d, -f1-4,7-10 "$d/events/day.csv" > saved-day.csv
cut -d, -f1-4,7-10 "$ev/groups/events/day.csv" > checked-day.csv
cmp saved-day.csv checked-day.csv
"$summary" "$d/points/row.csv" points-audit.csv d "$d/points/row.time" > replay.csv
cmp replay.csv "$d/points/row-summary.csv"
for group in masks control; do
  case "$group" in
    masks) forward=t; reverse=T ;;
    control) forward=p; reverse=P ;;
  esac
  "$summary" "$d/$group/first.csv" points-audit.csv "$forward" "$d/$group/first.time" > replay.csv
  cmp replay.csv "$d/$group/first-summary.csv"
  "$summary" "$d/$group/repeat.csv" points-audit.csv "$reverse" "$d/$group/repeat.time" > replay.csv
  cmp replay.csv "$d/$group/repeat-summary.csv"
done
for test in short direct prefix; do
  "$compare" "$d/trials/$test.csv" audit.csv x "$d/trials/$test.time" > replay.csv
  cmp replay.csv "$d/trials/$test-summary.csv"
done
for part in . holdout; do
  audit="$ev/groups/$part/audit.csv"
  for rev in . repeat; do
    "$report" "$audit" "$d/$rev/$part/results.csv" > replay.csv
    cmp replay.csv "$d/$rev/$part/summary.csv"
    "$report" "$audit" "$d/$rev/$part/results.csv" t > replay.csv
    cmp replay.csv "$d/$rev/$part/tally.csv"
  done
  "$report" "$audit" "$d/$part/results.csv" r "$d/repeat/$part/results.csv" > replay.csv
  cmp replay.csv "$d/$part/combined.csv"
  "$report" "$audit" "$d/$part/results.csv" rt "$d/repeat/$part/results.csv" > replay.csv
  cmp replay.csv "$d/$part/combined-tally.csv"
done
d="$ev/packed"
"$summary" "$d/points/row.csv" points-audit.csv d "$d/points/row.time" > replay.csv
cmp replay.csv "$d/points/row-summary.csv"
for group in paired tags; do
  case "$group" in
    paired) forward=b; reverse=B ;;
    tags) forward=p; reverse=P ;;
  esac
  "$summary" "$d/$group/first.csv" points-audit.csv "$forward" "$d/$group/first.time" > replay.csv
  cmp replay.csv "$d/$group/first-summary.csv"
  "$summary" "$d/$group/repeat.csv" points-audit.csv "$reverse" "$d/$group/repeat.time" > replay.csv
  cmp replay.csv "$d/$group/repeat-summary.csv"
done
"$pilot" "$d/trials/results.csv" points-audit.csv x "$d/trials/process.time" > replay.csv
cmp replay.csv "$d/trials/summary.csv"
"$pilot" "$d/trials/row.csv" points-audit.csv x "$d/trials/row.time" > replay.csv
cmp replay.csv "$d/trials/row-summary.csv"
for part in . holdout; do
  audit="$ev/groups/$part/audit.csv"
  for rev in . repeat; do
    "$report" "$audit" "$d/$rev/$part/results.csv" > replay.csv
    cmp replay.csv "$d/$rev/$part/summary.csv"
    "$report" "$audit" "$d/$rev/$part/results.csv" t > replay.csv
    cmp replay.csv "$d/$rev/$part/tally.csv"
  done
  "$report" "$audit" "$d/$part/results.csv" r "$d/repeat/$part/results.csv" > replay.csv
  cmp replay.csv "$d/$part/combined.csv"
  "$report" "$audit" "$d/$part/results.csv" rt "$d/repeat/$part/results.csv" > replay.csv
  cmp replay.csv "$d/$part/combined-tally.csv"
done
for rev in column retained; do
  d="$ev/$rev/columns"
  "$summary" "$d/first.csv" points-audit.csv c "$d/first.time" > replay.csv
  cmp replay.csv "$d/first-summary.csv"
  "$summary" "$d/repeat.csv" points-audit.csv C "$d/repeat.time" > replay.csv
  cmp replay.csv "$d/repeat-summary.csv"
  d="$ev/$rev/points"
  "$summary" "$d/row.csv" points-audit.csv d "$d/row.time" > replay.csv
  cmp replay.csv "$d/row-summary.csv"
  for part in . holdout; do
    d="$ev/$rev/$part"
    audit="$ev/groups/$part/audit.csv"
    "$report" "$audit" "$d/results.csv" > replay.csv
    cmp replay.csv "$d/summary.csv"
    "$report" "$audit" "$d/results.csv" t > replay.csv
    cmp replay.csv "$d/tally.csv"
  done
done
d="$ev/retained/fast"
"$summary" "$d/first.csv" points-audit.csv p "$d/first.time" > replay.csv
cmp replay.csv "$d/first-summary.csv"
"$summary" "$d/repeat.csv" points-audit.csv P "$d/repeat.time" > replay.csv
cmp replay.csv "$d/repeat-summary.csv"
d="$ev/retained/adaptive"
"$summary" "$d/first.csv" points-audit.csv a "$d/first.time" > replay.csv
cmp replay.csv "$d/first-summary.csv"
"$summary" "$d/repeat.csv" points-audit.csv A "$d/repeat.time" > replay.csv
cmp replay.csv "$d/repeat-summary.csv"
for rev in opening fused; do
  d="$ev/$rev/points"
  "$summary" "$d/cold.csv" points-audit.csv o "$d/cold.time" > replay.csv
  cmp replay.csv "$d/cold-summary.csv"
  "$summary" "$d/1.csv" points-audit.csv d "$d/1.time" > replay.csv
  cmp replay.csv "$d/1-summary.csv"
done
d="$ev/fused/points"
"$summary" "$d/repeat.csv" points-audit.csv d "$d/repeat.time" > replay.csv
cmp replay.csv "$d/repeat-summary.csv"
"$summary" "$d/small.csv" "$d/small-audit.csv" f "$d/small.time" > replay.csv
cmp replay.csv "$d/small-summary.csv"
for mode in 0 1; do
  d="$ev/groups/points"
  "$summary" "$d/$mode.csv" points-audit.csv d "$d/$mode.time" > replay.csv
  cmp replay.csv "$d/$mode-summary.csv"
done
cmp points-audit.csv "$ev/one-pass/points/audit.csv"
"$summary" "$ev/one-pass/points/prefixes.csv" points-audit.csv > prefix-summary.csv
cmp prefix-summary.csv "$ev/one-pass/points/prefix-summary.csv"
for part in points prior; do
  d="$ev/one-pass/$part"
  baseline=one-pass
  if test "$part" = prior; then baseline=deferred; fi
  "$summary" "$d/sweep.csv" "$ev/$baseline/points/audit.csv" s > replay.csv
  cmp replay.csv "$d/summary.csv"
  "$summary" "$d/two.csv" "$ev/$baseline/audit.csv" 2 > replay.csv
  cmp replay.csv "$d/two-summary.csv"
done
"$summary" "$ev/deferred/points/sweep.csv" "$ev/deferred/points/audit.csv" s > replay.csv
cmp replay.csv "$ev/deferred/points/summary.csv"
earlier="$ev/equality/points/audit.csv"
"$summary" "$ev/deferred/prior/sweep.csv" "$earlier" s > replay.csv
cmp replay.csv "$ev/deferred/prior/summary.csv"
for part in before after; do
  "$summary" "$ev/cold/$part/sweep.csv" "$earlier" s > replay.csv
  cmp replay.csv "$ev/cold/$part/summary.csv"
done
for part in fused fused/holdout opening opening/holdout groups groups/holdout one-pass one-pass/holdout deferred deferred/holdout cold cold/holdout; do
  d="$ev/$part"
  case "$part" in
    fused*) audit="$ev/groups${part#fused}/audit.csv" ;;
    opening*) audit="$ev/groups${part#opening}/audit.csv" ;;
    cold*) audit="$ev/equality${part#cold}/audit.csv" ;;
    *) audit="$d/audit.csv" ;;
  esac
  for sample in first repeat; do
    "$report" "$audit" "$d/$sample.csv" > replay.csv
    cmp replay.csv "$d/$sample-summary.csv"
    "$report" "$audit" "$d/$sample.csv" t > replay.csv
    cmp replay.csv "$d/$sample-tally.csv"
  done
  "$report" "$audit" "$d/first.csv" r "$d/repeat.csv" > replay.csv
  cmp replay.csv "$d/summary.csv"
  "$report" "$audit" "$d/first.csv" rt "$d/repeat.csv" > replay.csv
  cmp replay.csv "$d/tally.csv"
done
for part in points repeat; do
  "$summary" "$ev/equality/$part/results.csv" "$earlier" > points-replay.csv
  cmp points-replay.csv "$ev/equality/$part/summary.csv"
done
for s in 0 5 17; do
  "$run" "$cov" 0 "$s" "$s" > "single-audit-$s.csv"
  if test "$s" = 5; then
    cmp single-audit-5.csv "$ev/one-pass/late/audit.csv"
    "$report" single-audit-5.csv "$ev/one-pass/late/results.csv" p > replay.csv
    cmp replay.csv "$ev/one-pass/late/summary.csv"
    continue
  fi
  for part in precision repeat; do
    "$report" "$ev/equality/precision/audit-$s.csv" "$ev/equality/$part/results-$s.csv" p > replay.csv
    cmp replay.csv "$ev/equality/$part/summary-$s.csv"
  done
done
for part in equality equality/holdout . holdout pilot before-density before-density/repeat before-density/holdout; do
  "$report" "$ev/$part/audit.csv" "$ev/$part/results.csv" > replay.csv
  cmp replay.csv "$ev/$part/summary.csv"
  "$report" "$ev/$part/audit.csv" "$ev/$part/results.csv" t > replay-tally.csv
  cmp replay-tally.csv "$ev/$part/tally.csv"
done
~~~

## Time fresh runs

~~~sh
"$run" "$cov" 18 > results.csv
"$report" audit.csv results.csv > summary.csv
"$report" audit.csv results.csv t > tally.csv
"$run" "$cov" 18 18 25 > held-results.csv
"$report" holdout.csv held-results.csv > held-summary.csv
"$report" holdout.csv held-results.csv t > held-tally.csv
"$run" "$cov" 18 > repeat.csv
"$run" "$cov" 18 18 25 > held-repeat.csv
"$report" audit.csv results.csv r repeat.csv > combined.csv
"$report" audit.csv results.csv rt repeat.csv > combined-tally.csv
"$report" holdout.csv held-results.csv r held-repeat.csv > held-combined.csv
"$report" holdout.csv held-results.csv rt held-repeat.csv > held-combined-tally.csv
~~~

Use `r` for pooled medians or `rt` for pooled counts. Both files must contain the same number of trials (1–49 per group) and matching pass schedules. Each run independently numbers its trials from zero. Both runs must match the same audit. The reporter pools raw trials before computing the medians.

## Time 32 distinct random keys and isolate the consumer

Use the same [sweep](../../../../crates/kasumi-query/makoto/slices/race/sweep/driver.mkt) executable for all processes. The optional fifth argument selects the original evaluation order (0, default) or the mathematically equivalent zero-block shortcut (1). Each process checks its answers against a raw scan and its digest against the serial recurrence. Each selector pass issues one request at a time with fresh directory state. Arm 0 is a separate diagnostic over already materialized masks. Its time never enters the comparison. Run these supplemental commands on macOS with decimal process times in seconds.

~~~sh
mkdir -p points
for mode in 0 1; do
  echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > "points/$mode.csv"
  : > "points/$mode.time"
done
for trial in 1 2 3 4 5 6; do
  case "$trial" in
    1) set -- 3 4 8 ;;
    2) set -- 4 8 3 ;;
    3) set -- 8 3 4 ;;
    4) set -- 3 8 4 ;;
    5) set -- 8 4 3 ;;
    6) set -- 4 3 8 ;;
  esac
  for arm in "$@" 0; do
    for idx in 0 1; do
      mode=$(((idx+trial+arm)%2))
      /usr/bin/time -lp "$sweep" 17 32 "$arm" 14 "$mode" >> "points/$mode.csv" 2>> "points/$mode.time"
    done
  done
done
for mode in 0 1; do
  "$summary" "points/$mode.csv" points-audit.csv d "points/$mode.time" > "points/$mode-summary.csv"
done
~~~

The [reporter](../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt) checks the 24 entries, arm schedule, 16,384 passes, digest, counters and means. Keep each timing log in order with its matching CSV. The raw `mean_ns` column is per request. Mode `d` reports nanoseconds for a whole sequence of 32 queries. Columns beginning with `user_` include startup, setup, a posting build and the oracle once per process, amortized across all passes. The process counters have 0.01 s resolution. Only native elapsed times appear in the 33-workload scores.

The opening queries provide a separate estimate of how much of a sequence is spent on the first call. Reverse prefix order in alternate rounds. Each process uses the same number of empty starts and the same blocked checksum.

~~~sh
echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > points/opening.csv
: > points/opening.time
for trial in 1 2 3 4; do
  case "$trial" in
    1|3) set -- 1 2 32 ;;
    2|4) set -- 32 2 1 ;;
  esac
  for n in "$@"; do
    /usr/bin/time -lp "$sweep" 17 "$n" 8 14 1 >> points/opening.csv 2>> points/opening.time
  done
done
~~~

## Build a read-only index on the first scan

The [read-only study](ready/README.md) uses the full runs and holdouts above. For the independent point diagnostics and experimental builds, follow the [measurement instructions](ready/reproduce.md) in the staged directory.

## Build an index without bucket heads

For this section and all older column builds below, first apply `patch -p1 < "$ev/ready/trials/previous.patch"` once in a separate copy of the staged `slices` directory. Rebuild `race/column` there. Start any further historical patches from that copy. Keep the current reporting tools.

The [block-mask study](block-masks/README.md) uses the two full runs above, including the holdouts and pooled reports. For the longer diagnostic use mode 1 alone in the six-order row test. Store the data as `points/row.csv`, `points/row.time` and `points/row-summary.csv` under the study directory. The column tests below start in the staged `slices` directory. They use the same empty state, blocked consumer and point audit. Use macOS decimal process times and keep the timing records in CSV order.

Modes 12 and 13 convert saved tags to block masks on request two. Modes 8 and 9 convert them to links. The controls retain tags or build packed chains immediately. Odd modes include the projection from rows inside every timed pass. The uppercase flags check the mirrored order. Each report gives nanoseconds per sequence.

~~~sh
for group in masks control; do
  mkdir -p "$group"
  case "$group" in
    masks) forward=t; reverse=T ;;
    control) forward=p; reverse=P ;;
  esac
  for run in first repeat; do
    echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > "$group/$run.csv"
    : > "$group/$run.time"
    for trial in 1 2 3; do
      case "$run-$trial" in
        first-1|first-3|repeat-2) set -- 1-0 1-1 1-2 1-3 32-0 32-1 32-2 32-3 ;;
        *) set -- 32-3 32-2 32-1 32-0 1-3 1-2 1-1 1-0 ;;
      esac
      for item in "$@"; do
        n=${item%-*}
        case "$group" in
          masks)
            mode=$((12 + ${item#*-}))
            if test "$mode" -ge 14; then mode=$((mode - 6)); fi ;;
          control) mode=$((4 + ${item#*-})) ;;
        esac
        case "$n-$mode" in
          1-6|1-7|32-6|32-7) power=13 ;;
          32-4|32-5) power=10 ;;
          32-*) power=12 ;;
          *) power=15 ;;
        esac
        /usr/bin/time -lp "$columnbench" "$n" "$mode" "$power" >> "$group/$run.csv" 2>> "$group/$run.time"
      done
    done
    flag="$forward"
    if test "$run" = repeat; then flag="$reverse"; fi
    "$summary" "$group/$run.csv" points-audit.csv "$flag" "$group/$run.time" > "$group/$run-summary.csv"
  done
done
~~~

### Measure two and eight keys

Run these prefixes through the same column executable. The [native pilot reporter](block-masks/trials/compare.mkt) checks every schedule, row and setup count, mean and digest. It compares the serial audit checkpoint at the end of each prefix with the blocked checksum. The final two tests below use the same reporter.

~~~sh
mkdir -p trials
echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > trials/prefix.csv
: > trials/prefix.time
for trial in 1 2 3; do
  case "$trial" in
    2) set -- 8-6 8-8 8-4 8-12 2-6 2-8 2-4 2-12 ;;
    *) set -- 2-12 2-4 2-8 2-6 8-12 8-4 8-8 8-6 ;;
  esac
  for item in "$@"; do
    /usr/bin/time -lp "$columnbench" "${item%-*}" "${item#*-}" 12 >> trials/prefix.csv 2>> trials/prefix.time
  done
done
"$compare" trials/prefix.csv audit.csv x trials/prefix.time > trials/prefix-summary.csv
~~~

### Measure direct marks and short tags

Use a fresh copy of the build tree for each exploratory change. The controls and variations other than `masks` use the previous driver and library. The previous patch also restores the earlier test suite. The mark and page trials use mode 6. The short variants use mode 4. The interval for the byte marks is 256 keys and the page bitmap covers 64 blocks of 128 keys. Only the short-tag variants use the additional check patch.

~~~sh
trialdir="$ev/block-masks/trials"
cp "$columnbench" "$work/masks.bin"
for plan in control marks page bytes loc64 code64; do
  here="$work/pilot-$plan"
  mkdir -p "$here/slices/race"
  cp -R ../partition ../intersection "$here/"
  cp -R online column "$here/slices/"
  cp -R race/column "$here/slices/race/"
  (
    cd "$here/slices"
    patch -p1 < "$trialdir/previous.patch"
    case "$plan" in
      marks|page) patch -p1 < "$trialdir/$plan.patch" ;;
      bytes|loc64|code64)
        patch -p1 < "$trialdir/bytes.patch"
        if test "$plan" != bytes; then patch -p1 < "$trialdir/$plan.patch"; fi
        patch -p1 < "$trialdir/checks.patch"
        kamotsu --package column/checks build --release --unreviewed
        column/checks/target/release/columnchecks > short-checks.txt
        cmp short-checks.txt "$trialdir/short-checks.txt" ;;
    esac
    kamotsu --package race/column build --release --unreviewed
    cp race/column/target/release/columnbench "$work/$plan.bin"
  )
done
mkdir -p trials
for series in direct short; do
  echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > "trials/$series.csv"
  : > "trials/$series.time"
  for trial in 1 2 3; do
    case "$series-$trial" in
      direct-2) set -- 32-masks 32-page 32-marks 32-control 1-masks 1-page 1-marks 1-control ;;
      direct-*) set -- 1-control 1-marks 1-page 1-masks 32-control 32-marks 32-page 32-masks ;;
      short-2) set -- 32-code64 32-loc64 32-bytes 32-control 1-code64 1-loc64 1-bytes 1-control ;;
      short-*) set -- 1-control 1-bytes 1-loc64 1-code64 32-control 32-bytes 32-loc64 32-code64 ;;
    esac
    for item in "$@"; do
      n=${item%-*}
      plan=${item#*-}
      case "$series-$n-$plan" in
        short-1-*) mode=4; power=15 ;;
        short-32-*) mode=4; power=10 ;;
        direct-*-masks) mode=12; power=12 ;;
        *) mode=6; power=12 ;;
      esac
      /usr/bin/time -lp "$work/$plan.bin" "$n" "$mode" "$power" >> "trials/$series.csv" 2>> "trials/$series.time"
    done
  done
  "$compare" "trials/$series.csv" audit.csv x "trials/$series.time" > "trials/$series-summary.csv"
done
~~~

### Compare two page sizes

The wider pages are an isolated follow-up to the direct trials. Start again with the current column driver. Apply the page change only in the temporary copy. The 256-key and 512-key versions share a checksum. Their candidate counts differ.

~~~sh
here="$work/pilot-wide"
mkdir -p "$here/slices/race"
cp -R ../partition ../intersection "$here/"
cp -R online column "$here/slices/"
cp -R race/column "$here/slices/race/"
(
  cd "$here/slices"
  patch -p1 < "$ev/block-masks/trials/wide.patch"
  kamotsu --package race/column build --release --unreviewed
  cp race/column/target/release/columnbench "$work/wide.bin"
)
cp "$columnbench" "$work/masks.bin"
mkdir -p trials
(
  cd trials
  echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > wide.csv
  : > wide.time
  for trial in 1 2 3; do
    case "$trial" in
      2) set -- 32-wide 32-masks 1-wide 1-masks ;;
      *) set -- 1-masks 1-wide 32-masks 32-wide ;;
    esac
    for item in "$@"; do
      n=${item%-*}
      plan=${item#*-}
      /usr/bin/time -lp "$work/$plan.bin" "$n" 12 12 >> wide.csv 2>> wide.time
    done
  done
  cut -d, -f1-4,7-10 wide.csv > fresh-wide.csv
  cut -d, -f1-4,7-10 "$ev/block-masks/trials/wide.csv" > saved-wide.csv
  cmp fresh-wide.csv saved-wide.csv
)
~~~

## Collect the first answer while writing packed links

For an exact rebuild of the [packed comparison](packed/README.md) first restore its column driver and library with `patch -p1 < "$ev/block-masks/trials/previous.patch"` in a separate staged copy. Rebuild `race/column` in that copy. The comparison uses this earlier column driver and two 18-trial runs of the unmodified row selector. Save the second set of row files under `repeat` and generate the pooled reports above. For the long comparison on the original rows, run the six rotations of the diagnostic above with mode 1 alone. Save that set as `points/row.csv`, `points/row.time` and `points/row-summary.csv`.

In the schedule below, modes 10 and 11 collect the first answers during insertion. Modes 6 and 7 build the same links and then traverse the requested chains. Modes 4 and 5 retain tags. The odd modes copy the keys from the rows in every timed sequence. Run the commands on macOS with decimal process times. The native reports check for zero first-request rereads by the fused path and require the same total visits on later requests for the two link builders.

~~~sh
for group in paired tags; do
  mkdir -p "$group"
  case "$group" in
    paired) offset=10; forward=b; reverse=B ;;
    tags) offset=4; forward=p; reverse=P ;;
  esac
  for run in first repeat; do
    echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > "$group/$run.csv"
    : > "$group/$run.time"
    for trial in 1 2 3; do
      case "$run-$trial" in
        first-1|first-3|repeat-2) set -- 1-0 1-1 1-2 1-3 32-0 32-1 32-2 32-3 ;;
        *) set -- 32-3 32-2 32-1 32-0 1-3 1-2 1-1 1-0 ;;
      esac
      for item in "$@"; do
        n=${item%-*}
        mode=$((offset + ${item#*-}))
        if test "$mode" -ge 12; then mode=$((mode - 6)); fi
        case "$n-$mode" in
          1-4|1-5) power=15 ;;
          32-4|32-5) power=10 ;;
          *) power=13 ;;
        esac
        /usr/bin/time -lp "$columnbench" "$n" "$mode" "$power" >> "$group/$run.csv" 2>> "$group/$run.time"
      done
    done
    flag="$forward"
    if test "$run" = repeat; then flag="$reverse"; fi
    "$summary" "$group/$run.csv" points-audit.csv "$flag" "$group/$run.time" > "$group/$run-summary.csv"
  done
done
~~~

### Isolated alternatives

Use a fresh temporary workspace from the build step. The exploratory trials used the [previous column builder](retained/README.md) as their reference. The first two patches restore that source and its generated driver. Apply all patches to temporary copies only. The column trials use mode 6 in each copy. The row trials use the ordinary sweep with a 40-slot budget. The [pilot report](packed/trials/pilot.mkt) verifies the arm, schedule, per-plan visit counts, build charges, mean times and audit digest. It uses the same clock parser as the main diagnostic.

~~~sh
cp "$sweep" "$work/control.bin"
for variant in packed mins batch wide row8; do
  here="$work/$variant"
  mkdir -p "$here/slices/race"
  cp -R ../partition ../intersection "$here/"
  cp -R online column "$here/slices/"
  cp -R race/column race/sweep "$here/slices/race/"
  (
    cd "$here/slices"
    if test "$variant" = row8; then
      patch -p1 < "$ev/packed/trials/row8.patch"
      kamotsu --package race/sweep build --release --unreviewed
      cp race/sweep/target/release/sweep "$work/row8.bin"
    else
      patch -p1 < "$ev/block-masks/trials/previous.patch"
      patch -p1 < "$ev/packed/trials/original.patch"
      if test "$variant" != packed; then
        patch -p1 < "$ev/packed/trials/$variant.patch"
      fi
      kamotsu --package race/column build --release --unreviewed
      cp race/column/target/release/columnbench "$work/$variant.bin"
    fi
  )
done
mkdir -p trials
echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > trials/results.csv
: > trials/process.time
for round in 1 2 3; do
  case "$round" in
    2) set -- 32-wide 32-batch 32-mins 32-packed 1-wide 1-batch 1-mins 1-packed ;;
    *) set -- 1-packed 1-mins 1-batch 1-wide 32-packed 32-mins 32-batch 32-wide ;;
  esac
  for item in "$@"; do
    n=${item%-*}
    testbin=${item#*-}
    /usr/bin/time -lp "$work/$testbin.bin" "$n" 6 13 >> trials/results.csv 2>> trials/process.time
  done
done
echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > trials/row.csv
: > trials/row.time
for round in 1 2 3 4 5 6; do
  case "$round" in
    2|4|6) set -- 32-row8 32-control 1-row8 1-control ;;
    *) set -- 1-control 1-row8 32-control 32-row8 ;;
  esac
  for item in "$@"; do
    n=${item%-*}
    testbin=${item#*-}
    /usr/bin/time -lp "$work/$testbin.bin" 17 "$n" 8 13 1 40 >> trials/row.csv 2>> trials/row.time
  done
done
"$pilot" trials/results.csv points-audit.csv x trials/process.time > trials/summary.csv
"$pilot" trials/row.csv points-audit.csv x trials/row.time > trials/row-summary.csv
~~~

The timed row pilot exercises point keys only. To check its transitions to other predicates, apply the follow-up patch in the temporary row copy. It corrects the slot counts for unrestricted requests and eviction, then tests both sides of the 21-slot threshold.

~~~sh
(
  cd "$work/row8/slices"
  patch -p1 < "$ev/packed/trials/row8-checks.patch"
  kamotsu --package online/checks build --release --unreviewed
  online/checks/target/release/onlinechecks > row8-checks.txt
  cmp row8-checks.txt "$ev/packed/trials/row8-checks.txt"
)
~~~

## Compare rows and raw columns

The [retained index experiment](retained/README.md) uses the same 32 scenario 17 requests and blocked consumer as the row sweep. To repeat the row numbers use the long diagnostic above with mode 1 alone. Run the standard 33 workloads once for the separate row comparison. The two input modes in the [column driver](../../../../crates/kasumi-query/makoto/slices/race/column/driver.mkt) either start with contiguous keys in ID order or copy the field out of the original rows on each timed pass. Neither starts with a ready index. The last argument is the base-two logarithm of independent starts.

~~~sh
for group in fast columns adaptive; do
  mkdir -p "$group"
  case "$group" in
    fast) offset=4; forward=p; reverse=P ;;
    columns) offset=0; forward=c; reverse=C ;;
    adaptive) offset=8; forward=a; reverse=A ;;
  esac
  for run in first repeat; do
    echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > "$group/$run.csv"
    : > "$group/$run.time"
    for trial in 1 2 3; do
      case "$run-$trial" in
        first-1|first-3|repeat-2) set -- 1-0 1-1 1-2 1-3 32-0 32-1 32-2 32-3 ;;
        *) set -- 32-3 32-2 32-1 32-0 1-3 1-2 1-1 1-0 ;;
      esac
      for item in "$@"; do
        n=${item%-*}
        mode=$((offset + ${item#*-}))
        if test "$mode" -ge 10; then mode=$((mode - 4)); fi
        case "$n-$mode" in
          1-0|1-1|1-4|1-5|1-8|1-9) power=15 ;;
          32-0|32-1|32-4|32-5) power=10 ;;
          *) power=13 ;;
        esac
        /usr/bin/time -lp "$columnbench" "$n" "$mode" "$power" >> "$group/$run.csv" 2>> "$group/$run.time"
      done
    done
    flag="$forward"
    if test "$run" = repeat; then flag="$reverse"; fi
    "$summary" "$group/$run.csv" points-audit.csv "$flag" "$group/$run.time" > "$group/$run-summary.csv"
  done
done
~~~

The `columns` group compares scans and folded links. The `fast` group compares retained tags and packed links. The `adaptive` group compares conversion on request two against immediate construction of packed links. The reporter flags `c`, `p` and `a` expect forward, reverse, forward order for these groups. The uppercase variants expect the mirrored order. Each invocation checks the schedule, pass counts, setup visits, matching candidate totals, mean times and mask digests against the original point checkpoints. The report gives nanoseconds per complete sequence. CPU measurements include startup and preflight once per process. Keep the CPU lines in the same order as the CSV data.

The first two groups were measured before adding adaptive lookup. To match that build exactly, use a separate copy of the staged packages. In its `slices` directory apply `patch -p1 < "$ev/block-masks/trials/previous.patch"`, then `patch -p1 < "$ev/packed/trials/original.patch"`, followed by `patch -p1 < "$ev/retained/before-adaptive.patch"`. Then rebuild `race/column` and run just `fast` and `columns` with that executable. The patch covers the generated driver and the library. Use the current reporter for every group. It also replays the [earlier raw-column results](column/README.md).

To reproduce an isolated [row experiment](column/trials/), copy the staged packages to a fresh directory for each variant. Apply `patch online/src/online.mkt < "$ev/column/trials/$v.patch"` from the copy of `slices` and rebuild `race/sweep`. The unmodified baseline and each variant use matching process arguments. Run `"$sweep" 17 1 8 14 1 0` for the minimum-XOR scan in four alternating pairs. The other variants use `"$sweep" 17 "$n" 8 "$power" 1 40` for one and 32 requests, reversing prefix order in alternate rounds. The four-row and page variants use four rounds at power 13. The tagged variant uses two at power 12. Capture each process with `/usr/bin/time -lp` as above. Each trial file contains data rows in process order, without a header.

## Compare first lookup and full sequence

The optional sixth argument to the sweep controls the number of available slots from 0 through 40. The default is 40. The 33-workload race always uses 40. For the [current comparison](fused/README.md), run the long diagnostic above twice with mode 1 alone. Keep the four processes per rotation in the same order. Save each set of CSV, time and summary files separately under the stems `1` and `repeat`. Restore the [previous selector](opening/README.md) in a separate copy with the same sweep driver.

~~~sh
mkdir -p original/slices/online original/slices/race/sweep
cp -R ../intersection ../partition original/
cp -R online/src online/Kamotsu.toml original/slices/online/
cp -R race/sweep/src race/sweep/Kamotsu.toml original/slices/race/sweep/
(
  cd original/slices
  patch online/src/online.mkt < "$ev/fused/previous.patch"
  kamotsu --package race/sweep build --release --unreviewed
)
prior="original/slices/$sweep"
mkdir -p points
echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > points/cold.csv
: > points/cold.time
for trial in 1 2 3 4; do
  case "$trial" in
    1|3) set -- prior-1 current-1 scan-1 prior-32 current-32 scan-32 ;;
    2|4) set -- scan-32 current-32 prior-32 scan-1 current-1 prior-1 ;;
  esac
  for item in "$@"; do
    n=${item#*-}
    tool="$sweep"
    power=14
    slots=40
    case "$item" in
      prior-*) tool="$prior" ;;
      scan-1) slots=0 ;;
      scan-32) slots=0; power=10 ;;
    esac
    /usr/bin/time -lp "$tool" 17 "$n" 8 "$power" 1 "$slots" >> points/cold.csv 2>> points/cold.time
  done
done
"$summary" points/cold.csv points-audit.csv o points/cold.time > points/cold-summary.csv
~~~

The [reporter](../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt) checks each row against the first or 32nd checkpoint, its schedule, the visit counts and the expected digest. It normalizes elapsed and process times per full sequence before taking medians. Keep the raw lines in order. The two directory builds have identical work counters, so the labels for those cases rely on the invocation order. The scan uses 1,024 starts for 32 requests and 16,384 starts for one request. All directory measurements use 16,384 starts.

### Compare a smaller workspace

Each executable first produces one preflight per prefix with 16 slots. The two revisions visit different numbers of candidates. Mode `f` requires the preflights to agree on the digest for each prefix. It checks the four alternating rounds against these preflights, including the count of 100,192 construction visits throughout each sequence.

~~~sh
echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > points/small-audit.csv
for n in 1 2 32; do
  for tool in "$prior" "$sweep"; do
    "$tool" 17 "$n" 8 0 1 16 >> points/small-audit.csv
  done
done
echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > points/small.csv
: > points/small.time
for trial in 1 2 3 4; do
  case "$trial" in
    1|3) set -- prior-1 current-1 prior-2 current-2 prior-32 current-32 ;;
    2|4) set -- current-32 prior-32 current-2 prior-2 current-1 prior-1 ;;
  esac
  for item in "$@"; do
    n=${item#*-}
    tool="$sweep"
    power=13
    case "$item" in prior-*) tool="$prior" ;; esac
    if test "$n" = 32; then power=11; fi
    /usr/bin/time -lp "$tool" 17 "$n" 8 "$power" 1 16 >> points/small.csv 2>> points/small.time
  done
done
"$summary" points/small.csv points/small-audit.csv f points/small.time > points/small-summary.csv
~~~

### Compare ways of extracting the first answer

Apply these [two experimental patches](fused/comparisons/) separately to the previous selector. The page-based variant (`m2`) collects matches immediately after writing each page. The extra-head variant (`iso`) routes matches into a separate chain. Neither includes the new smaller workspace implementation. The driver uses 40 slots and 8,192 empty starts. Keep the CPU counters in file order.

~~~sh
mkdir -p variants
cp "$prior" variants/prior
for v in m2 iso; do
  mkdir -p "$v/slices/online" "$v/slices/race/sweep"
  cp -R ../intersection ../partition "$v/"
  cp -R original/slices/online/src online/Kamotsu.toml "$v/slices/online/"
  cp -R race/sweep/src race/sweep/Kamotsu.toml "$v/slices/race/sweep/"
  (
    cd "$v/slices"
    patch online/src/online.mkt < "$ev/fused/comparisons/$v.patch"
    kamotsu --package race/sweep build --release --unreviewed
  )
  cp "$v/slices/$sweep" "variants/$v"
done
mkdir -p comparisons
for v in prior m2 iso; do
  echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > "comparisons/$v.csv"
  : > "comparisons/$v.time"
done
for round in 1 2 3 4; do
  case "$round" in
    1|3) set -- prior m2 iso; first=1; second=32 ;;
    2|4) set -- iso m2 prior; first=32; second=1 ;;
  esac
  for v in "$@"; do
    for n in "$first" "$second"; do
      /usr/bin/time -lp "variants/$v" 17 "$n" 8 13 1 >> "comparisons/$v.csv" 2>> "comparisons/$v.time"
    done
  done
done
~~~

### Compare earlier experimental point directories

These optional patches apply only in scratch copies. Use the 100,000-row random point fixture with its two equal banks and point queries only. The archive records two opposite orders of the four executables. Each CSV has a matching process log in file order. The flat variant allocates its own 16-bit workspace instead of using bitmap slots.

~~~sh
mkdir -p bins
(
  cd original/slices
  patch online/src/online.mkt < "$ev/opening/previous.patch"
  patch race/sweep/src/main.mkt < "$ev/opening/previous-sweep.patch"
  kamotsu --package race/sweep build --release --unreviewed
)
cp "$prior" bins/prior
for v in short wide flat; do
  mkdir -p "$v/slices/online" "$v/slices/race/sweep"
  cp -R ../intersection ../partition "$v/"
  cp -R online/src online/Kamotsu.toml "$v/slices/online/"
  cp -R race/sweep/src race/sweep/Kamotsu.toml "$v/slices/race/sweep/"
  (
    cd "$v/slices"
    patch online/src/online.mkt < "$ev/fused/previous.patch"
    if test "$v" = flat; then
      patch race/sweep/src/main.mkt < "$ev/opening/trials/flat.patch"
    else
      patch online/src/online.mkt < "$ev/opening/previous.patch"
      patch race/sweep/src/main.mkt < "$ev/opening/previous-sweep.patch"
      patch online/src/online.mkt < "$ev/opening/trials/$v.patch"
    fi
    kamotsu --package race/sweep build --release --unreviewed
  )
  cp "$v/slices/$sweep" "bins/$v"
done
mkdir -p trials
for v in prior short wide flat; do
  echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > "trials/$v.csv"
  : > "trials/$v.time"
done
for round in 1 2; do
  case "$round" in
    1) set -- prior short wide flat; first=1; second=32 ;;
    2) set -- flat wide short prior; first=32; second=1 ;;
  esac
  for v in "$@"; do
    for n in "$first" "$second"; do
      /usr/bin/time -lp "bins/$v" 17 "$n" 8 13 1 >> "trials/$v.csv" 2>> "trials/$v.time"
    done
  done
done
~~~

## Repeat late events, noisy bursts and scattered ticks

Each column after elapsed milliseconds records an audit total common to the three plans. These longer runs have 512 independent starts per process. The last argument selects the scenario. Scenarios 5 and 9 have 32 queries and scenario 22 has 16. The latest study repeated scenario 9 and the single-day case in the section below.

~~~sh
mkdir -p events
for s in 5 9 22; do
  echo 'phase,arm,passes,ms,hits,rows,build_rows,planes,evicted,bitmap_postings,driver_postings,driver_rows,digest' > "events/$s.csv"
  : > "events/$s.time"
done
for trial in 1 2 3; do
  case "$trial" in
    1) set -- 3 4 8 ;;
    2) set -- 8 3 4 ;;
    3) set -- 4 8 3 ;;
  esac
  for s in 5 9 22; do
    for arm in "$@"; do
      /usr/bin/time -lp "$shuffle" 0 "$arm" 9 "$s" >> "events/$s.csv" 2>> "events/$s.time"
    done
  done
done
for s in 5 9 22; do
  cut -d, -f1-3,5-13 "events/$s.csv" > fresh.csv
  study=groups
  if test "$s" = 9; then study=fused; fi
  cut -d, -f1-3,5-13 "$ev/$study/events/$s.csv" > saved.csv
  cmp fresh.csv saved.csv
done
~~~

## Isolate changes to the selector

Both releases below run identical benchmark sources. They use the blocked checksum for random points and the original serial checksum for the two event workloads. The four pairs for each workload alternate which release goes first. The previous selector has a different layout for scattered ticks. Its visit counts differ, but its final masks must agree.

~~~sh
mkdir -p prior/slices/online prior/slices/shuffle prior/slices/race/sweep paired
cp -R ../intersection ../partition prior/
cp -R online/src online/Kamotsu.toml prior/slices/online/
cp -R shuffle/src shuffle/Kamotsu.toml prior/slices/shuffle/
cp -R race/sweep/src race/sweep/Kamotsu.toml prior/slices/race/sweep/
(
  cd prior/slices
  patch online/src/online.mkt < "$ev/fused/previous.patch"
  patch online/src/online.mkt < "$ev/opening/previous.patch"
  patch online/src/online.mkt < "$ev/groups/previous.patch"
  kamotsu --package shuffle build --release --unreviewed
  kamotsu --package race/sweep build --release --unreviewed
)
for variant in prior current; do
  echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > "paired/$variant-17.csv"
  for s in 5 22; do
    echo 'phase,arm,passes,ms,hits,rows,build_rows,planes,evicted,bitmap_postings,driver_postings,driver_rows,digest' > "paired/$variant-$s.csv"
  done
  for s in 5 17 22; do
    : > "paired/$variant-$s.time"
  done
done
for trial in 1 2 3 4; do
  for s in 5 17 22; do
    for idx in 0 1; do
      variant=current
      prefix=.
      if test "$(((trial+idx+s)%2))" = 1; then
        variant=prior
        prefix=prior/slices
      fi
      out="paired/$variant-$s"
      if test "$s" = 17; then
        /usr/bin/time -lp "$prefix/$sweep" 17 32 8 14 1 >> "$out.csv" 2>> "$out.time"
      else
        /usr/bin/time -lp "$prefix/$shuffle" 0 8 10 "$s" >> "$out.csv" 2>> "$out.time"
      fi
    done
  done
done
cut -d, -f1-4,7-10 paired/current-17.csv > current-work.csv
cut -d, -f1-4,7-10 paired/prior-17.csv > prior-work.csv
cmp current-work.csv prior-work.csv
for s in 5 22; do
  cut -d, -f1-3,5,10-13 "paired/current-$s.csv" > current-work.csv
  cut -d, -f1-3,5,10-13 "paired/prior-$s.csv" > prior-work.csv
  cmp current-work.csv prior-work.csv
done
~~~

## Reproduce the earlier cold equality sweep

Continue from the `prior` copy in the preceding section. Save its one-pass executable before stepping back to the deferred selector. The current and one-pass point audits are identical.

The [sweep driver](../../../../crates/kasumi-query/makoto/slices/race/sweep/driver.mkt) takes scenario, sequence length, plan and base-two logarithm of fresh passes. Each run preflights all three plans. The online timer includes all organization and consumes every bitmap word. The posting plans start with the same sorted index ready. The native report uses elapsed time. The optional macOS `time` command also records whole-process CPU counters, including fixture setup, the preflight and one posting build per process.

~~~sh
mkdir -p current
cp "prior/slices/$sweep" current/sweep
(
  cd prior/slices
  patch online/src/online.mkt < "$ev/one-pass/previous.patch"
  kamotsu --package race/sweep build --release --unreviewed
)
for variant in current prior; do
  for size in sweep two; do
    echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > "$variant/$size.csv"
    : > "$variant/$size.time"
  done
done
for trial in 1 2 3; do
  case "$trial" in
    1) set -- 3 4 8 ;;
    2) set -- 8 3 4 ;;
    3) set -- 4 8 3 ;;
  esac
  for s in 0 17; do
    for n in 1 2 32; do
      if test "$s" = 0 && test "$n" = 2; then continue; fi
      size=sweep
      if test "$n" = 2; then size=two; fi
      for arm in "$@"; do
        power=12
        if test "$arm" != 8; then
          if test "$n" = 1; then power=17; fi
          if test "$n" = 2; then power=16; fi
        fi
        for idx in 0 1; do
          variant=current
          if test "$(((trial+arm+idx)%2))" = 1; then variant=prior; fi
          binary="current/sweep"
          if test "$variant" = prior; then binary="prior/slices/$sweep"; fi
          /usr/bin/time -lp "$binary" "$s" "$n" "$arm" "$power" >> "$variant/$size.csv" 2>> "$variant/$size.time"
        done
      done
    done
  done
done
"$summary" current/sweep.csv points-audit.csv s > current/summary.csv
"$summary" current/two.csv audit.csv 2 > current/two-summary.csv
"$summary" prior/sweep.csv "$ev/deferred/points/audit.csv" s > prior/summary.csv
"$summary" prior/two.csv "$ev/deferred/audit.csv" 2 > prior/two-summary.csv
~~~

Plan 3 uses posting bitmaps, 4 uses the shortest posting slice and 8 uses the online selector. Each measurement alternates which version goes first. The reporter checks the schedule, the three plan orders, the normalized means, work counts and the serial digest. Mode `s` checks the one- and 32-key batches against the point audit. Mode `2` checks the two distinct random keys against the first two scenario 17 records in the 800-query main audit.

The patched `prior/slices` copy above reproduces the [deferred selector](deferred/README.md). To restore the [older paged directory](cold/README.md), apply `patch online/src/online.mkt < "$ev/deferred/previous.patch"` inside that copy. For the earlier equality revision also apply `patch online/src/online.mkt < "$ev/cold/before/selector.patch"`. Rebuild the sweep and use the corresponding `"$ev/equality/points/audit.csv"`. The current checks expect the new layout.

## Repeat single-day and shuffled events in longer batches

For the [block-mask comparison](block-masks/README.md) run only the day commands in this section. The [shuffled driver](../../../../crates/kasumi-query/makoto/slices/race/shuffled.mkt) defaults to scenario 6. The sweep covers scenario 0 with the original serial checksum. Each process verifies all three arms against a scan. Keep these follow-ups separate from the original workload counts.

~~~sh
mkdir -p events
echo 'scenario,queries,arm,passes,ms,mean_ns,rows,build_rows,postings,digest' > events/day.csv
echo 'phase,arm,passes,ms,hits,rows,build_rows,planes,evicted,bitmap_postings,driver_postings,driver_rows,digest' > events/6.csv
: > events/day.time
: > events/6.time
for trial in 1 2 3; do
  case "$trial" in
    1) set -- 3 4 8 ;;
    2) set -- 8 3 4 ;;
    3) set -- 4 8 3 ;;
  esac
  for arm in "$@"; do
    /usr/bin/time -lp "$sweep" 0 32 "$arm" 12 >> events/day.csv 2>> events/day.time
  done
  for phase in 0 1; do
    for arm in "$@"; do
      /usr/bin/time -lp "$shuffle" "$phase" "$arm" 9 >> events/6.csv 2>> events/6.time
    done
  done
done
cut -d, -f1-3,5-13 events/6.csv > fresh-shuffle.csv
cut -d, -f1-3,5-13 "$ev/groups/events/6.csv" > saved-shuffle.csv
cmp fresh-shuffle.csv saved-shuffle.csv
cut -d, -f1-4,7-10 events/day.csv > fresh-day.csv
cut -d, -f1-4,7-10 "$ev/groups/events/day.csv" > saved-day.csv
cmp fresh-day.csv saved-day.csv
~~~

## Longer batches for short workloads

~~~sh
for s in 0 5 17; do
  "$run" "$cov" 18 "$s" "$s" 96 > "single-results-$s.csv"
  "$report" "single-audit-$s.csv" "single-results-$s.csv" p > "single-summary-$s.csv"
done
"$points" 12 > points-results.csv
"$summary" points-results.csv points-audit.csv > points-summary.csv
~~~

The arguments after the data path are trials, first scenario, last scenario, and an optional uniform number of passes per trial. Zero trials requests a per-query audit. Timings vary. The reporter expects a complete main or held-out suite with the same number of trials per group, in scenario order. Each trial verifies the work counters and final mask digest. The per-query audit compares all words directly against a full scan.

Use `p` to report a single 32-query case for day equality (0), late events (5) or random points (17). These supplemental runs use 96 fresh passes per trial, three times the default for those cases. Without `p` a single case is rejected as an incomplete suite. The [late-event diagnostic](one-pass/late/summary.csv) uses this schedule. The other two cases in the [earlier equality study](equality/README.md) used the same schedule on an earlier implementation.

The point benchmark takes the trial count as its first argument. Zero audits both 2,048-request sequences. The reporter accepts 1–24 trials, all six sequence lengths, and both checksum methods. The `repeat` directory contains a second run of the two single cases and the point benchmark with the same settings and audits. See the [point measurements](equality/README.md) for the timing schedule.

The `column` folder contains the latest row run plus the separate raw-column comparison. The row selector is the same release as `fused`. These studies and `opening` use audit files identical to those in `groups`, which introduced the second level of block bounds. The `one-pass` folder covers the first single-pass point directory and `deferred` covers its two-scan predecessor. The earlier `cold` runs share their audit files with `equality`, which predates the paged builder and the two-mask filter. Earlier runs at the root of this folder used the compact directory and no clustered result cache. The `before-density` runs computed a certain interior only for one or two active filters. The pilot predates the specialized point path and the single-field block optimization. Use the saved audits to replay earlier reports because their work counters can differ.
