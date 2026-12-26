# Guarded prefix and quotient comparisons

For unlimited requests, the median paired Rust / Makoto thread CPU ratio
moved from **0.656 to 1.000**. Exactly at the half-collection
boundary it moved from **0.963 to 1.001**. The four
half-collection checks together ranged from 0.955–0.968
with byte results and 1.000–1.001 with the Boolean entry.

The [source contracts](../../crates/kasumi-query/makoto/request/src/request.spec.mkt)
and byte ABI stayed fixed. The [control patch](guarded-control.patch)
restores the two old exports and their call sites. It leaves the new
[IN checks](README.md#direct-in-classification), benchmark inputs and
Rust references unchanged. The [earlier executable](guarded-replay.txt)
gave 0.657 for the unlimited case and 0.952 exactly
at half. Use `--guarded-replay` to read those measurements.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. Both builds use the same Rust
reference. The time columns and paired ratios are independent medians.
Scheduling can shift absolute times for both implementations together.
Compare the paired ratios to account for that variation.
Ratios above one favor Makoto. The [full suite](README.md) ran separately.

## What changed

The [binding](../../crates/kasumi-query/src/group_counts/request.rs)
previously branched on the limit in Rust and passed a zero word for
an unlimited request. That already skipped the field read. The new
[inline entry](../../crates/kasumi-query/makoto/request/inline.rs)
instead takes a Boolean flag and a callback for the first field.
An unlimited request returns true without invoking it. A limited
request compares the first eight bytes to the big-endian word from
the checked source. The literal must be nonzero so an absent or
short input, represented by zero, is guaranteed to fail.

The prefix entry inlines the flag and absence checks. It puts the
fixed-width comparison in a separate function. On ARM64 this keeps
the literal out of the unlimited loop and skips the call when there
is no first field. The extra call costs time when a field is present.
Across the three full-width cases the paired ratio changed from
2.926–3.217 to 1.996–2.195. Missing and short fields both measured
1.000, down from 1.293 and 1.776 respectively. The isolated numbers
include iteration and observation of the result. The mix of unlimited
and limited requests determines how much the tradeoff matters.

For the other check, the generated predicate takes the caller's
Boolean directly and tests `flag && n <= rows / 2`. No doubling
of `n` is needed, even for the largest word. Both optimizations check
the short-circuit branches, operands, constants and both result tags.
The numeric exports still accept arbitrary byte flags.

## Field checks and half-collection decisions

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `request_keys_unlimited` | 0.426 | 0.652 | 0.427 | 0.428 | 0.656 | 1.000 |
| `request_keys_none` | 0.652 | 0.504 | 0.652 | 0.651 | 1.293 | 1.000 |
| `request_keys_short` | 1.240 | 0.697 | 1.233 | 1.232 | 1.776 | 1.000 |
| `request_keys_group` | 3.135 | 1.078 | 3.089 | 1.546 | 2.926 | 1.997 |
| `request_keys_value` | 3.430 | 1.069 | 3.387 | 1.540 | 3.217 | 2.195 |
| `request_keys_second` | 3.100 | 0.984 | 3.073 | 1.540 | 3.154 | 1.996 |
| `request_selective_half` | 0.873 | 0.911 | 0.470 | 0.472 | 0.963 | 1.001 |
| `request_selective_over` | 0.799 | 0.954 | 0.470 | 0.472 | 0.955 | 1.000 |
| `request_selective_unranked` | 0.978 | 1.052 | 0.476 | 0.475 | 0.964 | 1.000 |
| `request_selective_mixed` | 0.748 | 0.970 | 0.472 | 0.470 | 0.968 | 1.000 |

Unlimited ratios across the seven processes ranged from
0.637–1.014 with the control to 0.985–1.028 with the
new build. For the half boundary they ranged from 0.601–1.197
to 0.999–1.033. The [previous field-read experiment](binding.md)
documents the earlier unconditional projection.

## Joint-count decisions

The [fixture descriptions](README.md#joint-count-decisions) cover
the two Rust references and the cost thresholds. Rows with `only`
switch just the request decisions. Other rows switch all grouped-count
components to Rust.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `request_plan_empty` | 8.002 | 10.758 | 8.328 | 11.108 | 0.743 | 0.750 |
| `request_only_plan_empty` | 10.214 | 10.797 | 10.520 | 11.171 | 0.943 | 0.944 |
| `request_plan_whole` | 8.014 | 10.784 | 8.324 | 11.122 | 0.743 | 0.750 |
| `request_only_plan_whole` | 10.173 | 10.808 | 10.519 | 11.175 | 0.943 | 0.945 |
| `request_plan_ordered_equal` | 13.931 | 16.734 | 14.195 | 16.973 | 0.833 | 0.837 |
| `request_only_plan_ordered_equal` | 16.091 | 16.699 | 16.386 | 17.004 | 0.963 | 0.963 |
| `request_plan_ordered_over` | 14.511 | 16.973 | 14.855 | 17.315 | 0.856 | 0.858 |
| `request_only_plan_ordered_over` | 16.683 | 17.037 | 17.013 | 17.320 | 0.982 | 0.982 |
| `request_plan_classify_ready` | 20.987 | 23.783 | 21.694 | 23.851 | 0.883 | 0.909 |
| `request_only_plan_classify_ready` | 23.162 | 23.788 | 23.773 | 23.817 | 0.973 | 1.000 |
| `request_plan_classify_deferred` | 21.015 | 23.772 | 21.651 | 23.796 | 0.883 | 0.909 |
| `request_only_plan_classify_deferred` | 23.095 | 23.710 | 23.856 | 23.904 | 0.974 | 1.000 |
| `request_plan_count_first` | 24.148 | 24.227 | 24.271 | 24.601 | 1.000 | 0.988 |
| `request_only_plan_count_first` | 26.243 | 24.045 | 26.334 | 24.435 | 1.089 | 1.077 |
| `request_plan_group_first` | 17.259 | 17.332 | 17.029 | 18.009 | 0.999 | 0.948 |
| `request_only_plan_group_first` | 19.380 | 17.235 | 19.174 | 17.940 | 1.126 | 1.069 |
| `request_plan_unsupported` | 21.342 | 20.994 | 21.041 | 21.965 | 1.016 | 0.958 |
| `request_only_plan_unsupported` | 23.889 | 20.985 | 23.518 | 22.057 | 1.132 | 1.071 |
| `request_plan_saturated` | 13.851 | 17.934 | 14.208 | 18.524 | 0.785 | 0.795 |
| `request_only_plan_saturated` | 16.029 | 18.017 | 16.382 | 17.989 | 0.906 | 0.921 |

## Complete requests

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `request_query_joint_ready` | 4,052.250 | 4,062.500 | 4,057.375 | 4,057.375 | 1.000 | 0.998 |
| `request_only_query_joint_ready` | 4,109.375 | 4,130.250 | 4,348.875 | 4,323.000 | 1.001 | 0.997 |
| `request_query_joint_count` | 2,724.000 | 2,729.000 | 2,682.375 | 2,687.500 | 1.000 | 1.000 |
| `request_only_query_joint_count` | 2,765.625 | 2,760.250 | 2,692.625 | 2,682.375 | 1.004 | 1.000 |
| `request_query_joint_group` | 13,036.500 | 13,072.875 | 12,901.125 | 12,921.875 | 1.000 | 1.000 |
| `request_only_query_joint_group` | 13,041.625 | 13,093.750 | 12,953.250 | 12,989.500 | 1.000 | 1.002 |
| `request_query_joint_deferred` | 8,375.000 | 8,010.500 | 8,765.625 | 8,213.625 | 1.044 | 1.064 |
| `request_only_query_joint_deferred` | 8,182.250 | 8,401.125 | 8,192.750 | 8,203.125 | 0.997 | 1.001 |
| `request_query_joint_ordered` | 2,291.750 | 2,302.000 | 2,276.125 | 2,296.875 | 1.000 | 0.995 |
| `request_only_query_joint_ordered` | 2,343.750 | 2,338.625 | 2,322.875 | 2,322.875 | 0.996 | 1.000 |
| `request_query_selective_unlimited` | 62,656.125 | 62,322.875 | 63,286.500 | 62,859.375 | 1.005 | 1.004 |
| `request_only_query_selective_unlimited` | 62,442.750 | 62,416.625 | 63,328.000 | 63,192.750 | 0.999 | 1.002 |
| `request_query_selective_count` | 53,083.250 | 52,703.125 | 54,093.750 | 53,698.000 | 1.006 | 1.005 |
| `request_only_query_selective_count` | 53,036.375 | 52,989.500 | 54,177.125 | 53,979.125 | 1.000 | 1.000 |
| `request_query_selective_group` | 40,927.125 | 40,776.000 | 41,130.250 | 41,130.125 | 1.000 | 1.000 |
| `request_only_query_selective_group` | 40,989.625 | 41,041.625 | 41,323.000 | 41,666.750 | 1.000 | 0.999 |

## Other scalar checks

These rows include the unchanged numeric and C exports. The
`request_ranks` rows use a prepared word. The prefix helper is timed
above with complete sort fields.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `request_ranks_unlimited` | 0.475 | 0.471 | 0.497 | 0.524 | 1.006 | 0.992 |
| `request_c_ranks_unlimited` | 0.467 | 0.924 | 0.469 | 0.924 | 0.506 | 0.506 |
| `request_ranks_group` | 0.505 | 0.794 | 0.474 | 0.472 | 1.001 | 1.001 |
| `request_c_ranks_group` | 0.488 | 0.926 | 0.473 | 0.929 | 0.510 | 0.508 |
| `request_ranks_value` | 0.668 | 0.601 | 0.472 | 0.472 | 1.001 | 1.000 |
| `request_c_ranks_value` | 0.470 | 0.928 | 0.474 | 0.940 | 0.507 | 0.506 |
| `request_ranks_mixed` | 0.476 | 0.471 | 0.475 | 0.477 | 1.008 | 1.001 |
| `request_c_ranks_mixed` | 0.470 | 0.927 | 0.469 | 0.924 | 0.506 | 0.507 |
| `request_complete_zero` | 0.475 | 0.474 | 0.466 | 0.468 | 1.000 | 1.000 |
| `request_c_complete_zero` | 0.472 | 1.243 | 0.466 | 0.923 | 0.380 | 0.504 |
| `request_complete_whole` | 0.468 | 0.469 | 0.467 | 0.467 | 1.001 | 1.000 |
| `request_c_complete_whole` | 0.467 | 1.234 | 0.467 | 0.927 | 0.379 | 0.505 |
| `request_complete_partial` | 0.469 | 0.473 | 0.471 | 0.471 | 0.999 | 1.000 |
| `request_c_complete_partial` | 0.468 | 1.236 | 0.466 | 0.924 | 0.379 | 0.504 |
| `request_complete_mixed` | 0.466 | 0.466 | 0.473 | 0.474 | 1.000 | 1.002 |
| `request_c_complete_mixed` | 0.467 | 1.233 | 0.473 | 0.935 | 0.378 | 0.505 |
| `request_within_equal` | 0.402 | 0.403 | 0.397 | 0.397 | 1.000 | 1.000 |
| `request_c_within_equal` | 0.410 | 0.929 | 0.402 | 0.931 | 0.438 | 0.434 |
| `request_within_over` | 0.402 | 0.404 | 0.720 | 0.590 | 1.000 | 1.001 |
| `request_c_within_over` | 0.400 | 0.927 | 0.423 | 1.011 | 0.433 | 0.436 |
| `request_within_mixed` | 0.398 | 0.398 | 0.400 | 0.399 | 1.000 | 1.001 |
| `request_c_within_mixed` | 0.398 | 0.924 | 0.700 | 0.945 | 0.431 | 0.716 |
| `request_c_selective_half` | 0.897 | 0.922 | 1.036 | 0.937 | 0.957 | 0.960 |
| `request_c_selective_over` | 0.869 | 0.926 | 0.965 | 0.928 | 0.929 | 0.960 |
| `request_c_selective_unranked` | 0.886 | 0.925 | 0.814 | 0.926 | 0.956 | 0.857 |
| `request_c_selective_mixed` | 0.696 | 0.924 | 0.867 | 0.927 | 0.655 | 0.926 |

## Reproduce

Read the [old](guarded-control.txt) and [new](guarded-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --guarded-compiler control`
or `--guarded-compiler current`. Add `--clock wall` for elapsed time. To repeat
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
(cd "$control" && patch -p1) < benchmarks/makoto-port/guarded-control.patch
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
            --lib -- --ignored --nocapture --test-threads=1 bench_makoto_request) \
            >"target/guarded-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --guarded-compiler "$version" target/guarded-"$version"-[1-7].log
done
```
