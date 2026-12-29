# Reverse tie order and native Boolean predicates

**The matched builds gave the same median ratio for the slowest page
from the previous run.** That page scans 128 postings backwards and
replaces the heap root 62 times. The earlier gap reproduced on the
saved executable. Rebuilding with the old predicates and the new
admission code also brought the ratio close to one. These runs
cannot attribute the change to the Boolean optimization.

| Build | Median paired ratio | Range across runs |
| --- | ---: | ---: |
| Previous suite | 0.967 | 0.960–0.979 |
| Previous executable, rerun | 0.971 | 0.968–1.002 |
| Current collector, byte results | 0.998 | 0.996–1.004 |
| Current collector, Boolean results | 0.998 | 0.992–1.001 |
| [Full suite at the time of the comparison](before-remaining.txt) | 0.998 | 0.992–1.002 |

A ratio of 1.000 is parity. Compare [previous data](before-admission.txt)
with the [rerun](lowest-replay.txt) using `--before-admission` and
`--lowest-replay` respectively. The latter uses the retained release
test executable from the previous milestone with the filter
`bench_makoto_lowest`. Only the two current matched builds hold the
surrounding code and test list fixed.

## What changed

For a direct integer comparison returning one or zero, the Makoto
release emitter can now expose the comparison as a Rust Boolean.
The [binding](../../crates/kasumi-query/src/group_counts/lowest.rs)
uses it for stopping at a cutoff of one and strictly improving a
priority. Both byte result functions and the C interface remain
available. The [control patch](predicate-control.patch) restores
the previous generated file and the two byte-to-Boolean conversions.

Disassembling the direct page collector with `llvm-objdump` gave 577
ARM64 instructions in each executable. In the two matched builds, only
31 call displacements and four data address offsets differed. Both
already used direct comparisons and conditional branches. Neither
needed a conversion in the hot loop. This makes code placement a
possible factor in the archived result. The measurements do not
establish the cause.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. Both builds use the same Rust
reference. The time columns and paired ratios are independent medians.
Scheduling can shift absolute times for both implementations together.
Compare the paired ratios to account for that variation.
Ratios above one favor Makoto. The 470-case suite ran separately.
Use `--before-remaining` to reproduce its summary.

## Lowest-count decisions

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `lowest_stop_one` | 0.425 | 0.425 | 0.947 | 0.921 | 1.001 | 1.000 |
| `lowest_c_stop_one` | 0.425 | 0.929 | 0.423 | 0.924 | 0.458 | 0.458 |
| `lowest_stop_continue` | 0.422 | 0.422 | 0.702 | 0.782 | 1.000 | 1.001 |
| `lowest_c_stop_continue` | 0.728 | 0.958 | 1.128 | 1.244 | 0.777 | 0.899 |
| `lowest_stop_mixed` | 0.427 | 0.428 | 0.423 | 0.424 | 1.000 | 1.001 |
| `lowest_c_stop_mixed` | 0.430 | 0.935 | 0.590 | 0.933 | 0.460 | 0.593 |
| `lowest_replace_smaller` | 0.406 | 0.476 | 0.400 | 0.400 | 0.999 | 0.999 |
| `lowest_c_replace_smaller` | 0.535 | 0.945 | 0.557 | 0.927 | 0.578 | 0.581 |
| `lowest_replace_tie` | 0.413 | 0.444 | 1.131 | 1.131 | 1.000 | 1.000 |
| `lowest_c_replace_tie` | 0.778 | 0.946 | 0.738 | 0.933 | 0.771 | 0.774 |
| `lowest_replace_larger` | 1.135 | 1.135 | 0.404 | 0.405 | 1.000 | 1.000 |
| `lowest_c_replace_larger` | 0.408 | 0.925 | 0.554 | 0.923 | 0.435 | 0.599 |
| `lowest_replace_mixed` | 0.482 | 0.469 | 0.521 | 0.465 | 1.000 | 1.000 |
| `lowest_c_replace_mixed` | 0.778 | 1.048 | 1.126 | 1.248 | 0.739 | 0.861 |

## Lowest-count pages

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `lowest_page_ties` | 1,292.312 | 1,287.438 | 1,317.375 | 1,319.984 | 1.000 | 0.999 |
| `lowest_page_ties_reverse` | 2,701.500 | 2,707.680 | 1,361.984 | 1,361.656 | 1.000 | 1.000 |
| `lowest_page_replace` | 1,618.500 | 1,611.000 | 1,619.469 | 1,632.812 | 1.001 | 1.000 |
| `lowest_page_replace_reverse` | 1,653.641 | 1,656.578 | 1,653.320 | 1,661.461 | 0.998 | 0.998 |
| `lowest_page_early` | 689.781 | 691.078 | 709.633 | 739.258 | 1.002 | 1.000 |
| `lowest_page_early_reverse` | 756.836 | 760.742 | 804.039 | 806.641 | 0.998 | 0.997 |
| `lowest_page_late` | 1,315.102 | 1,316.406 | 1,333.000 | 1,329.430 | 0.998 | 1.002 |
| `lowest_page_late_reverse` | 2,700.188 | 2,485.352 | 1,370.445 | 1,371.414 | 0.999 | 0.998 |

## Lowest-count requests

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `lowest_query_ties` | 4,364.500 | 4,364.500 | 4,354.250 | 4,338.500 | 0.999 | 1.000 |
| `lowest_query_ties_reverse` | 4,697.875 | 4,677.125 | 4,635.500 | 4,656.375 | 0.999 | 1.000 |
| `lowest_query_replace` | 4,854.250 | 4,864.750 | 4,979.000 | 5,031.250 | 1.002 | 0.999 |
| `lowest_query_replace_reverse` | 4,968.750 | 4,958.250 | 4,901.125 | 4,927.125 | 1.002 | 0.999 |
| `lowest_query_early` | 4,250.000 | 4,260.375 | 4,276.125 | 4,281.250 | 1.000 | 0.997 |
| `lowest_query_early_reverse` | 4,645.750 | 4,635.500 | 4,656.250 | 4,666.750 | 0.999 | 1.001 |
| `lowest_query_late` | 4,546.875 | 4,541.625 | 4,468.750 | 4,489.625 | 1.001 | 1.000 |
| `lowest_query_late_reverse` | 10,755.250 | 10,781.250 | 4,630.125 | 4,645.875 | 0.999 | 0.998 |

## Admission and growth

The admission algorithm is identical in both builds. Its full-heap
comparison reuses the same strict predicate as the lowest-count path.
The following measurements also check the effects of rebuilding on
the unchanged admission and capacity functions.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `admission_zero` | 1.470 | 1.470 | 1.164 | 1.247 | 0.999 | 1.000 |
| `admission_c_zero` | 0.570 | 1.542 | 0.570 | 1.542 | 0.370 | 0.370 |
| `admission_insert` | 0.925 | 0.971 | 1.071 | 0.995 | 1.000 | 1.000 |
| `admission_c_insert` | 0.575 | 1.553 | 0.569 | 1.540 | 0.371 | 0.370 |
| `admission_compare` | 0.569 | 0.569 | 0.678 | 0.746 | 1.000 | 1.001 |
| `admission_c_compare` | 0.570 | 1.544 | 0.586 | 1.549 | 0.370 | 0.370 |
| `admission_mixed` | 0.575 | 0.574 | 1.474 | 1.474 | 1.000 | 1.000 |
| `admission_c_mixed` | 0.576 | 1.553 | 0.953 | 1.594 | 0.371 | 0.515 |
| `admission_grow_first` | 0.683 | 0.466 | 0.684 | 0.472 | 1.464 | 1.454 |
| `admission_c_grow_first` | 0.686 | 1.238 | 0.692 | 1.238 | 0.555 | 0.555 |
| `admission_grow_double` | 0.685 | 0.625 | 0.685 | 0.627 | 1.095 | 1.095 |
| `admission_c_grow_double` | 0.690 | 1.251 | 0.685 | 1.248 | 0.554 | 0.556 |
| `admission_grow_clip` | 0.684 | 0.624 | 0.684 | 0.625 | 1.097 | 1.096 |
| `admission_c_grow_clip` | 0.689 | 1.257 | 0.683 | 1.236 | 0.555 | 0.553 |
| `admission_grow_wide` | 1.548 | 1.162 | 0.925 | 0.635 | 1.408 | 1.482 |
| `admission_c_grow_wide` | 0.926 | 1.234 | 1.579 | 1.419 | 0.751 | 0.752 |
| `admission_grow_mixed` | 0.711 | 0.621 | 0.709 | 0.602 | 1.179 | 1.182 |
| `admission_c_grow_mixed` | 0.715 | 1.245 | 0.709 | 1.232 | 0.575 | 0.574 |

## Admission pages

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `admission_page_high_sparse` | 1,423.828 | 1,416.664 | 1,422.195 | 1,416.016 | 1.002 | 1.002 |
| `admission_page_low_sparse` | 1,451.492 | 1,448.891 | 1,443.352 | 1,446.289 | 0.999 | 1.000 |
| `admission_page_high_ties` | 3,318.031 | 3,283.531 | 3,319.328 | 3,309.250 | 1.003 | 1.002 |
| `admission_page_low_ties` | 3,514.008 | 3,546.219 | 3,516.602 | 3,553.383 | 0.991 | 0.992 |
| `admission_page_high_replace` | 4,181.641 | 4,154.945 | 4,166.672 | 4,180.344 | 1.000 | 0.996 |
| `admission_page_low_replace` | 4,212.891 | 4,241.211 | 4,243.164 | 4,266.273 | 0.990 | 0.996 |
| `admission_page_high_growth` | 5,047.523 | 5,007.492 | 4,983.398 | 4,954.430 | 1.006 | 1.004 |
| `admission_page_low_growth` | 6,133.789 | 6,136.719 | 6,131.836 | 6,167.320 | 0.998 | 0.998 |

## Admission requests

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `admission_query_ties_high` | 59,177.125 | 59,047.000 | 60,171.750 | 59,599.000 | 1.005 | 1.009 |
| `admission_query_ties_low_reverse` | 61,474.000 | 61,015.625 | 61,739.625 | 61,083.375 | 1.009 | 1.009 |
| `admission_query_ramp_high` | 61,427.125 | 60,744.750 | 61,421.875 | 60,979.125 | 1.006 | 1.009 |
| `admission_query_ramp_low_reverse` | 61,010.500 | 60,390.625 | 61,223.875 | 60,286.500 | 1.009 | 1.010 |
| `admission_query_ramp_high_reverse` | 55,901.000 | 55,458.250 | 56,255.125 | 55,604.125 | 1.008 | 1.009 |
| `admission_query_ramp_low` | 60,635.500 | 60,395.875 | 60,708.375 | 60,171.750 | 1.001 | 1.009 |
| `admission_query_sparse_high` | 54,244.875 | 53,703.000 | 54,494.625 | 53,974.000 | 1.011 | 1.010 |
| `admission_query_sparse_low_reverse` | 54,281.125 | 53,750.000 | 55,916.750 | 55,036.500 | 1.009 | 1.011 |

## Reproduce

Read the [old](predicate-control.txt) and [new](predicate-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --predicate-compiler control`
or `--predicate-compiler current`. Add `--clock wall` for elapsed time. To repeat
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
(cd "$control" && patch -p1) < benchmarks/makoto-port/predicate-control.patch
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
            --lib -- --ignored --nocapture --test-threads=1 bench_makoto_lowest bench_makoto_admission) \
            >"target/predicate-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --predicate-compiler "$version" target/predicate-"$version"-[1-7].log
done
```

On Apple Silicon, run the following in the same shell to compare the
instructions for the direct collector. It uses the next symbol as the
end of the function. The last command counts changed instruction words
by mnemonic. Inspect the two disassemblies for differences in operands.
Compiler versions and link layout can affect these counts.

```sh
for version in control current
do
    root="$current"
    if [ "$version" = control ]; then root="$control"; fi
    exe=$(sed -nE 's/^ +Running unittests src\/lib.rs \((.*)\)$/\1/p' \
        "target/predicate-$version-1.log" | tail -1)
    test -n "$exe"
    set -- $(nm -n "$root/$exe" | awk '/lowest_pages.*whole_lowest/ {print $1; getline; print $1}')
    test "$#" -eq 2
    xcrun llvm-objdump -d --start-address="0x$1" --stop-address="0x$2" "$root/$exe" \
        > "target/predicate-$version.s"
    awk '/^[0-9a-f]+:/ {print $2, $3}' "target/predicate-$version.s" \
        > "target/predicate-$version.words"
done
wc -l target/predicate-*.words
paste target/predicate-control.words target/predicate-current.words |
    awk '$1 != $3 {print $2, $4}' | sort | uniq -c
```
