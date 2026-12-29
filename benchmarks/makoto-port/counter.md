# Checking the count limit once per probe

The [Makoto step](../../crates/kasumi-query/makoto/winner/src/winner.mkt)
accepts arbitrary counts and limits. A caller that starts below the limit
and stops on the final match never needs the inactive branch. Makoto now
recognizes this conditional increment in checked Core and emits a
[private-field counter](../../crates/kasumi-query/makoto/winner/inline.rs)
alongside the existing inline function. The C export is unchanged.

The constructor checks `count < limit`. Every miss preserves the counter.
A match increments the count and returns a successor only if the new
count remains below the limit. A full page produces the final count
and no successor. The [Lean proof](../../verification/lean/Kasumi/GroupWinner.lean)
connects this sequence to the all-input step and Rust reference.

## What changed between builds

The [control patch](counter-control.patch) calls the old all-input
function from the counter. The other build uses the emitted counter's
step directly. The constructor, input layout, host loop, fixtures and
reference code are the same. In a standalone ARM64 comparison with
`rustc -O`, the active step and the Rust reference each took six
instructions to return the count and stop flag, excluding the return.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. Both builds use the same Rust
reference. The time columns and paired ratios are independent medians.
Scheduling can shift absolute times for both implementations together.
Compare the paired ratios to account for that variation.
Ratios above one favor Makoto. The [full suite](README.md) ran separately.

## One posting

The four `winner_active_*` cases measure a step on a live counter
against the Rust reference on the same state. The paired ratios were
0.677–0.686 with the old guard and 0.998–1.001 with the new
step. Each batch repeats 4,096 states 32 times. The other eight rows
measure the original inline and C entries on raw words. These remain
available for callers without a live counter.

The [previous milestone](before-lowest.txt) measured the inline step on
four raw words at 0.892–0.926. This control uses the new counter wrapper
and a different argument layout. It isolates the step change under the
same calling convention. The previous run and these paired controls
are separate experiments.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `winner_miss` | 0.861 | 1.250 | 0.858 | 1.163 | 0.756 | 0.757 |
| `winner_c_miss` | 0.736 | 1.717 | 0.697 | 1.720 | 0.427 | 0.424 |
| `winner_active_miss` | 0.821 | 1.142 | 0.701 | 0.704 | 0.681 | 1.001 |
| `winner_hit` | 0.819 | 1.049 | 0.763 | 1.040 | 0.718 | 0.724 |
| `winner_c_hit` | 0.737 | 1.723 | 0.715 | 1.716 | 0.438 | 0.414 |
| `winner_active_hit` | 0.724 | 1.235 | 0.695 | 0.696 | 0.686 | 0.998 |
| `winner_stop` | 0.756 | 1.037 | 0.698 | 1.032 | 0.683 | 0.680 |
| `winner_c_stop` | 0.721 | 1.719 | 0.724 | 1.725 | 0.426 | 0.423 |
| `winner_active_stop` | 0.691 | 1.029 | 0.723 | 0.710 | 0.679 | 1.000 |
| `winner_mixed` | 0.736 | 1.038 | 0.770 | 1.040 | 0.705 | 0.729 |
| `winner_c_mixed` | 0.700 | 1.715 | 0.729 | 1.718 | 0.419 | 0.429 |
| `winner_active_mixed` | 0.704 | 1.097 | 0.885 | 0.856 | 0.677 | 1.001 |

## Complete probes

The [16 probes](README.md#whole-prefix-probes) include initial validation
when the collector inspects a prefix. Uniform and over-budget cases
bypass it. Across all 16 cases the paired ratios were 0.980–1.012
in the control and 0.998–1.010 in the new build.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `winner_run_uniform` | 14.852 | 14.750 | 16.128 | 24.623 | 1.007 | 1.008 |
| `winner_run_scan` | 15.050 | 14.903 | 15.162 | 14.989 | 1.010 | 1.010 |
| `winner_run_first` | 56.477 | 56.641 | 58.025 | 57.697 | 1.000 | 1.003 |
| `winner_run_repeat` | 62.176 | 62.256 | 64.533 | 64.777 | 0.999 | 1.000 |
| `winner_run_last` | 73.811 | 73.650 | 168.783 | 166.992 | 1.000 | 1.005 |
| `winner_run_beyond` | 87.076 | 85.205 | 76.416 | 76.498 | 0.980 | 0.998 |
| `winner_run_reverse_last` | 76.660 | 77.475 | 76.334 | 76.336 | 0.987 | 1.000 |
| `winner_run_reverse_beyond` | 75.195 | 76.090 | 77.799 | 77.961 | 0.989 | 1.002 |
| `winner_run_none` | 72.918 | 72.754 | 75.439 | 75.359 | 1.000 | 1.000 |
| `winner_run_stale` | 73.730 | 73.891 | 76.416 | 76.008 | 1.000 | 1.002 |
| `winner_run_cap_last` | 480.629 | 498.695 | 480.469 | 481.117 | 0.995 | 1.001 |
| `winner_run_cap_beyond` | 481.445 | 482.586 | 481.770 | 479.816 | 0.997 | 1.005 |
| `winner_run_cap_reverse` | 466.637 | 471.191 | 469.242 | 468.914 | 0.988 | 0.999 |
| `winner_run_cap_reverse_miss` | 466.148 | 472.656 | 470.375 | 470.863 | 0.985 | 0.999 |
| `winner_run_cap_gate` | 15.091 | 14.928 | 15.126 | 14.999 | 1.012 | 1.009 |
| `winner_run_cap_all` | 477.375 | 479.004 | 502.766 | 644.695 | 0.998 | 0.998 |

## Complete winner queries

The [eight requests](README.md#complete-winner-queries) range from
immediate matches to a full fallback scan. Their paired ratios were
0.988–1.002 in the control and 0.988–1.002 in the new build.
Small differences on this shared host do not establish a query speedup.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `winner_query_high_early` | 2,406.250 | 2,406.250 | 2,354.250 | 2,343.750 | 0.998 | 1.000 |
| `winner_query_high_last` | 3,942.625 | 3,942.625 | 3,911.500 | 3,932.250 | 0.997 | 1.000 |
| `winner_query_high_beyond` | 8,223.875 | 8,302.000 | 8,260.250 | 8,328.125 | 0.991 | 0.993 |
| `winner_query_high_none` | 6,223.875 | 6,312.500 | 6,156.250 | 6,229.250 | 0.988 | 0.988 |
| `winner_query_low_early` | 2,572.875 | 2,567.625 | 2,541.625 | 2,531.250 | 1.002 | 1.000 |
| `winner_query_low_last` | 4,270.875 | 4,260.375 | 4,296.875 | 4,312.500 | 0.999 | 1.002 |
| `winner_query_low_beyond` | 11,536.375 | 11,526.000 | 4,776.000 | 4,776.125 | 1.001 | 1.000 |
| `winner_query_low_none` | 3,869.875 | 3,875.000 | 3,848.875 | 3,864.500 | 1.000 | 0.999 |

## Reproduce

Read the [old](counter-control.txt) and [new](counter-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --counter-compiler control`
or `--counter-compiler current`. Add `--clock wall` for elapsed time. To repeat
the experiment, run these commands from the Kasumi root.

```sh
set -e
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
current=$(mktemp -d)
control=$(mktemp -d)
for both in "$current" "$control"
do
    cp -R Cargo.toml Cargo.lock rust-toolchain.toml crates vendor tests "$both/"
done
(cd "$control" && patch -p1) < benchmarks/makoto-port/counter-control.patch
for run in 1 2 3 4 5 6 7
do
    set -- control current
    if [ $((run % 2)) = 0 ]; then set -- current control; fi
    for version in "$@"
    do
        root="$current"
        if [ "$version" = control ]; then root="$control"; fi
        (cd "$root" && cargo test --release --locked --offline -p kasumi-query \
            --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts \
            --lib bench_makoto_winner -- --ignored --nocapture --test-threads=1) \
            >"target/counter-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --counter-compiler "$version" target/counter-"$version"-[1-7].log
done
```
