# Array rejection in the guarded range predicate

Testing the filter kind first reduced the median Makoto time for a
string array from **0.594 to 0.424 ns** and a number
array from **0.592 to 0.424 ns**. The paired Rust / Makoto
ratio for each moved from 0.717 to 1.000.
The mixed case went from 1.505 to 1.000. The branch helps
predictable rejections and gives up the previous advantage on a mixture
of scalar and array inputs.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. Both builds use the same Rust
reference. The time columns and paired ratios are independent medians.
Scheduling can shift absolute times for both implementations together.
Compare the paired ratios to account for that variation.
Ratios above one favor Makoto. The [full suite](README.md) ran separately.

## What changed

The [Makoto source](../../crates/kasumi-query/makoto/intake/src/intake.mkt)
checks an inclusive interval, a zero byte flag and a nonzero length.
The release inline emitter can generate a Boolean entry when it recognizes
the three short-circuit steps and exact result tags. All operands are
parameters and unsigned literals. The flag test can safely move before
the word comparisons. The original byte export accepts all 256 flags.
The [binding](../../crates/kasumi-query/src/group_counts/intake.rs)
passes a Boolean derived from the filter kind.

In the control executable, the ARM64 timing loop for the byte result
loaded both sizes on every iteration. The Rust loop read the kind first
and branched past both loads for arrays. The final executable shares
that shorter loop between the two inline implementations. A trial that
kept the range test first also shared a loop, but retained both loads.
Comparing absolute times to the control distinguishes those outcomes.

The [control patch](range-control.patch) restores the previous entry
and call site. It leaves the tally, fixtures and Rust references in
place. A separate [replay](range-replay.txt) of the previous executable
gave ratios of 0.717 and 0.717 for the two array checks.
Use `--range-replay` to read those 66 measurements.

## Dictionary decisions

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `intake_dictionary_zero` | 0.654 | 0.618 | 0.621 | 0.620 | 1.035 | 1.000 |
| `intake_dictionary_one` | 0.619 | 0.593 | 0.617 | 0.618 | 1.044 | 1.000 |
| `intake_dictionary_eight` | 0.619 | 0.595 | 0.617 | 0.617 | 1.041 | 1.000 |
| `intake_dictionary_nine` | 0.619 | 0.594 | 0.618 | 0.618 | 1.043 | 1.000 |
| `intake_dictionary_string_array` | 0.425 | 0.594 | 0.424 | 0.424 | 0.717 | 1.000 |
| `intake_dictionary_number_array` | 0.424 | 0.592 | 0.424 | 0.424 | 0.717 | 1.000 |
| `intake_dictionary_no_ids` | 0.623 | 0.597 | 0.622 | 0.621 | 1.041 | 1.000 |
| `intake_dictionary_mixed` | 0.897 | 0.595 | 0.996 | 1.179 | 1.505 | 1.000 |

Across the seven processes, paired ratios ranged from 0.711–0.718
to a new range of 0.999–1.001 for string arrays. For number arrays the
ranges were 0.707–0.717 and 0.999–1.000 respectively.
The measured subnanosecond throughput includes looping and observing
each Boolean result. Absolute times vary when threads switch cores.

## Direct classifier calls

The [fixtures](README.md#direct-classifier-calls) include overlapping
postings for both array kinds. Rows with `only` switch the two eligibility
checks. Other rows switch all grouped-count operations to Rust.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `intake_plan_no_operands` | 14.404 | 16.622 | 14.099 | 15.808 | 0.866 | 0.896 |
| `intake_only_plan_no_operands` | 16.724 | 16.708 | 15.706 | 15.696 | 0.999 | 1.000 |
| `intake_plan_one` | 14.465 | 16.642 | 14.425 | 16.322 | 0.866 | 0.881 |
| `intake_only_plan_one` | 16.719 | 16.739 | 15.747 | 15.767 | 1.000 | 0.999 |
| `intake_plan_pair` | 2,145.875 | 2,005.219 | 2,147.156 | 2,022.125 | 1.065 | 1.055 |
| `intake_only_plan_pair` | 2,028.625 | 2,023.438 | 2,009.094 | 2,016.938 | 1.000 | 1.000 |
| `intake_plan_eight` | 8,673.188 | 7,746.125 | 8,691.438 | 7,796.875 | 1.116 | 1.112 |
| `intake_only_plan_eight` | 8,063.812 | 10,005.219 | 7,759.125 | 7,757.812 | 1.000 | 1.000 |
| `intake_plan_nine` | 14.384 | 16.724 | 17.929 | 17.599 | 0.863 | 0.880 |
| `intake_only_plan_nine` | 16.622 | 16.627 | 15.676 | 15.686 | 1.000 | 0.999 |
| `intake_plan_repeated` | 2,338.562 | 2,153.656 | 2,264.312 | 2,154.938 | 1.065 | 1.043 |
| `intake_only_plan_repeated` | 2,195.312 | 2,188.812 | 2,143.250 | 2,145.812 | 1.000 | 1.000 |
| `intake_plan_single_posting` | 249.512 | 264.891 | 260.496 | 272.785 | 0.948 | 0.961 |
| `intake_only_plan_single_posting` | 263.672 | 263.184 | 263.104 | 263.590 | 1.001 | 1.000 |
| `intake_plan_group_first` | 19.653 | 25.675 | 19.135 | 22.293 | 0.773 | 0.859 |
| `intake_only_plan_group_first` | 25.548 | 25.533 | 21.901 | 21.942 | 1.000 | 1.000 |
| `intake_plan_nine_values` | 52.424 | 62.032 | 49.937 | 56.808 | 0.846 | 0.880 |
| `intake_only_plan_nine_values` | 62.332 | 62.256 | 56.549 | 56.539 | 0.999 | 1.000 |
| `intake_plan_string_array` | 53.131 | 63.578 | 50.003 | 56.727 | 0.838 | 0.882 |
| `intake_only_plan_string_array` | 62.836 | 63.360 | 56.793 | 56.854 | 0.992 | 1.000 |
| `intake_plan_number_array` | 46.636 | 57.205 | 43.742 | 50.532 | 0.818 | 0.866 |
| `intake_only_plan_number_array` | 58.029 | 57.963 | 50.441 | 50.481 | 0.991 | 1.000 |
| `intake_plan_no_ids` | 52.770 | 62.632 | 49.906 | 56.580 | 0.847 | 0.880 |
| `intake_only_plan_no_ids` | 62.220 | 62.332 | 56.625 | 56.549 | 1.001 | 1.000 |

## Complete requests

Public IN requests on array fields fail validation before reaching the
classifier. These [queries](README.md#complete-in-queries) measure the
effect on scalar filters, including accepted plans and fallbacks.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `intake_query_one` | 11,734.375 | 11,687.500 | 11,520.750 | 11,515.500 | 1.000 | 0.998 |
| `intake_only_query_one` | 11,500.000 | 11,541.625 | 27,474.000 | 27,520.875 | 1.000 | 0.999 |
| `intake_query_two` | 13,453.000 | 12,171.875 | 13,416.750 | 12,348.875 | 1.104 | 1.086 |
| `intake_only_query_two` | 12,208.375 | 12,218.750 | 12,416.625 | 12,385.500 | 0.999 | 0.999 |
| `intake_query_eight` | 8,979.250 | 8,802.125 | 8,974.000 | 8,828.125 | 1.020 | 1.013 |
| `intake_only_query_eight` | 8,822.875 | 8,791.750 | 8,781.250 | 8,781.250 | 1.000 | 1.001 |
| `intake_query_nine` | 15,625.000 | 15,677.250 | 15,671.875 | 15,671.875 | 1.002 | 0.999 |
| `intake_only_query_nine` | 15,541.750 | 15,578.125 | 15,588.500 | 15,567.625 | 1.000 | 1.001 |
| `intake_query_duplicate_missing` | 14,093.750 | 12,781.250 | 13,963.625 | 12,947.875 | 1.092 | 1.080 |
| `intake_only_query_duplicate_missing` | 12,812.500 | 12,828.000 | 12,901.000 | 12,906.250 | 0.999 | 1.000 |
| `intake_query_single_hit` | 12,744.750 | 12,750.000 | 12,729.250 | 12,755.125 | 0.999 | 0.999 |
| `intake_only_query_single_hit` | 12,770.750 | 12,770.750 | 12,734.375 | 12,729.250 | 1.000 | 1.000 |
| `intake_query_dictionary_nine` | 29,739.500 | 29,765.625 | 29,791.625 | 29,802.000 | 1.000 | 1.001 |
| `intake_only_query_dictionary_nine` | 29,854.250 | 29,822.875 | 30,098.875 | 30,036.500 | 1.001 | 0.999 |
| `intake_query_group_first` | 25,421.875 | 25,463.500 | 28,192.750 | 26,364.625 | 1.000 | 1.002 |
| `intake_only_query_group_first` | 25,432.250 | 25,416.625 | 25,359.375 | 25,380.125 | 1.001 | 1.000 |

## Unchanged scalar and C entries

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `intake_operands_one` | 0.411 | 0.411 | 1.153 | 1.153 | 1.000 | 1.001 |
| `intake_c_operands_one` | 0.409 | 0.922 | 0.412 | 0.923 | 0.443 | 0.445 |
| `intake_operands_two` | 0.482 | 0.472 | 0.411 | 0.412 | 1.000 | 1.000 |
| `intake_c_operands_two` | 0.409 | 0.923 | 0.409 | 0.924 | 0.444 | 0.443 |
| `intake_operands_eight` | 0.410 | 0.410 | 0.410 | 0.409 | 1.000 | 0.999 |
| `intake_c_operands_eight` | 0.410 | 0.925 | 0.411 | 0.924 | 0.443 | 0.445 |
| `intake_operands_nine` | 0.409 | 0.409 | 0.410 | 0.410 | 1.000 | 1.000 |
| `intake_c_operands_nine` | 0.409 | 0.923 | 0.409 | 0.923 | 0.443 | 0.443 |
| `intake_operands_mixed` | 0.426 | 0.489 | 0.408 | 0.408 | 1.000 | 1.000 |
| `intake_c_operands_mixed` | 0.409 | 0.923 | 0.409 | 0.923 | 0.444 | 0.444 |
| `intake_c_dictionary_zero` | 0.627 | 1.164 | 0.621 | 1.162 | 0.546 | 0.544 |
| `intake_c_dictionary_one` | 0.619 | 1.145 | 0.617 | 1.144 | 0.543 | 0.540 |
| `intake_c_dictionary_eight` | 0.618 | 1.147 | 0.618 | 1.145 | 0.542 | 0.541 |
| `intake_c_dictionary_nine` | 0.618 | 1.139 | 0.618 | 1.140 | 0.543 | 0.543 |
| `intake_c_dictionary_string_array` | 0.424 | 1.149 | 0.432 | 1.153 | 0.372 | 0.375 |
| `intake_c_dictionary_number_array` | 0.431 | 1.174 | 0.424 | 1.161 | 0.374 | 0.373 |
| `intake_c_dictionary_no_ids` | 0.621 | 1.158 | 0.621 | 1.156 | 0.544 | 0.544 |
| `intake_c_dictionary_mixed` | 0.895 | 1.144 | 0.896 | 1.151 | 0.784 | 0.784 |

## Reproduce

Read the [old](range-control.txt) and [new](range-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --range-compiler control`
or `--range-compiler current`. Add `--clock wall` for elapsed time. To repeat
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
(cd "$control" && patch -p1) < benchmarks/makoto-port/range-control.patch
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
            --lib -- --ignored --nocapture --test-threads=1 bench_makoto_intake) \
            >"target/range-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --range-compiler "$version" target/range-"$version"-[1-7].log
done
```
