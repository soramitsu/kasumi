# Reproduce the read-only index measurements

Start in the temporary `slices` directory from the [build and validation steps](../reproduce.md#build). Keep the release executables there. The archive replay in those steps checks the recorded results without retiming. For new data, use the same machine for the paired runs and keep the CPU log in CSV order. The shell only selects builds, invokes processes and compares files. All selectors, workloads, elapsed timers, scan oracles and report calculations use native Makoto.

## Repeat the workloads

Follow [Time fresh runs](../reproduce.md#time-fresh-runs) with the original row selector. Save the second run under `repeat`, the eight held-out workloads under `holdout` in each run and the pooled reports under the first run. For the separate [long row comparison](../reproduce.md#time-32-distinct-random-keys-and-isolate-the-consumer) run only the six rotations with the blocked consumer, mode 1. The point reporter uses flag `d`.

## Repeat the column tests

Use each archived CSV as a process schedule. The first four fields give the scenario, sequence length, driver arm and number of independent starts. The driver takes the sequence length, arm minus nine and base-two logarithm of the start count. It regenerates the input and computes its own reference bitmaps. None of the old answers or timings reach the executable.

~~~sh
d="$ev/ready"
mkdir -p ready
column_schedule() {
  input=$1
  name=$2
  executable=$3
  head -1 "$input" > "ready/$name.csv"
  : > "ready/$name.time"
  tail -n +2 "$input" | while IFS=, read -r scenario n arm passes rest; do
    case "$passes" in
      64) power=6 ;;
      1024) power=10 ;;
      4096) power=12 ;;
      8192) power=13 ;;
      16384) power=14 ;;
      32768) power=15 ;;
      *) exit 1 ;;
    esac
    /usr/bin/time -lp "$executable" "$n" "$((arm - 9))" "$power" \
      >> "ready/$name.csv" 2>> "ready/$name.time"
  done
}
for group in probes control; do
  for rev in first repeat; do
    case "$group-$rev" in
      probes-first) flag=r ;;
      probes-repeat) flag=R ;;
      control-first) flag=p ;;
      control-repeat) flag=P ;;
    esac
    name="$group-$rev"
    column_schedule "$d/$group/$rev.csv" "$name" "$columnbench"
    "$summary" "ready/$name.csv" points-audit.csv "$flag" "ready/$name.time" > "ready/$name-summary.csv"
  done
done
column_schedule "$d/trials/prefix.csv" prefix "$columnbench"
"$sample" ready/prefix.csv audit.csv p ready/prefix.time > ready/prefix-summary.csv
~~~

The paired runs use three rounds each. The second round reverses the order and the repeat mirrors the first run. Modes 14 and 15 call `capture` and then `probe`. Modes 4 and 5 use the earlier tag reader. Modes 6 and 7 build packed links. Odd modes extract the column from rows on every pass.

## Isolated builds

Use a separate clean copy of the staged directory for each build. Keep the relative paths to the other packages. Apply each patch with `patch -p1 < "$d/path/to/file.patch"` from that copy's `slices` directory. For each column build run `kamotsu --package race/column build --release --unreviewed`. Save the resulting `race/column/target/release/columnbench` executable under the indicated name in the original staged directory's `ready` folder.

| Name | Patches in order |
|---|---|
| skew | `trials/skew.patch` |
| standard | `trials/previous.patch` |
| `lanes`, `sum`, `or` | `trials/previous.patch`, then the corresponding `trials/lanes.patch`, `trials/sum.patch` or `trials/or.patch` |
| grid | `trials/previous.patch`, `grid/grid.patch`, `grid/grid-checks.patch` |
| offsets | `trials/previous.patch`, `offsets/offsets.patch` |

For the grid and offsets, build and run `column/checks` in the same copy. Compare its output to `grid/grid-checks.txt` or `offsets/checks.txt`. The grid build uses its own mode 14. Offset and packed builds both use mode 6. The filter experiments all use mode 4. Their process order distinguishes the plans. From the original staged directory run the following commands.

~~~sh
column_schedule "$d/trials/skew.csv" skew ready/skew
column_schedule "$d/grid/trial.csv" grid ready/grid
for name in filters offsets; do
  head -1 "$d/trials/filters.csv" > "ready/$name.csv"
  : > "ready/$name.time"
  for trial in 1 2 3; do
    case "$name-$trial" in
      filters-2) set -- 32-or 32-sum 32-lanes 32-standard 1-or 1-sum 1-lanes 1-standard ;;
      filters-*) set -- 1-standard 1-lanes 1-sum 1-or 32-standard 32-lanes 32-sum 32-or ;;
      offsets-2) set -- 32-tags 32-packed 32-offsets 1-tags 1-packed 1-offsets ;;
      offsets-*) set -- 1-offsets 1-packed 1-tags 32-offsets 32-packed 32-tags ;;
    esac
    for item in "$@"; do
      n=${item%-*}
      build=${item#*-}
      mode=4
      power=15
      if test "$n" = 32; then power=12; fi
      case "$build" in
        packed) build=standard; mode=6; power=12 ;;
        offsets) mode=6; power=12 ;;
        tags) build=standard; if test "$n" = 32; then power=10; fi ;;
      esac
      /usr/bin/time -lp "ready/$build" "$n" "$mode" "$power" \
        >> "ready/$name.csv" 2>> "ready/$name.time"
    done
  done
done
for name in filters skew grid offsets; do
  case "$name" in
    filters) flag=f ;;
    skew) flag=s ;;
    grid) flag=g ;;
    offsets) flag=o ;;
  esac
  "$sample" "ready/$name.csv" audit.csv "$flag" "ready/$name.time" > "ready/$name-summary.csv"
done
~~~

## Single-day alternative

In a clean staged copy apply only `equality/eq.patch`. Build `online/checks`, `race` and `race/sweep` as above. Compare the checks with `equality/eq-check.txt`, verify the same suite audits and repeat both full runs and the held-out sets. Set `eqsweep` to the absolute path to this copy's sweep binary. In the original staging directory keep `sweep` set to the original executable. The index files record rotation number and plan. Both processes use the serial checksum and 40 slots.

~~~sh
for name in paired rotations; do
  power=12
  if test "$name" = paired; then power=13; fi
  head -1 "$d/equality/$name.csv" > "ready/$name.csv"
  : > "ready/$name.time"
  while read -r trial plan; do
    case "$plan" in
      eq) executable="$eqsweep"; arm=8 ;;
      ctl) executable="$sweep"; arm=8 ;;
      3|4) executable="$sweep"; arm="$plan" ;;
    esac
    /usr/bin/time -lp "$executable" 0 32 "$arm" "$power" \
      >> "ready/$name.csv" 2>> "ready/$name.time"
  done < "$d/equality/$name.index"
  cut -d, -f1-4,7-10 "ready/$name.csv" > checked.csv
  cut -d, -f1-4,7-10 "$d/equality/$name.csv" > saved.csv
  cmp checked.csv saved.csv
done
~~~
