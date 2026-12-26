# Two-byte matches in the Makoto inline emitter

The individual group-key tie decision moved from a paired Rust / Makoto
CPU ratio of **0.737 to 1.000**. The mixed case moved from
0.911 to 1.000. The end marker went from 1.324 to 1.000.
The corresponding mixed walk over resolved keys measured
1.168 and 1.169. Each walk examines the leading count only once
on the Makoto path.

The [source](../../crates/kasumi-query/makoto/direction/src/direction.mkt)
returns zero for any count alias. Of the other keys, only a descending
group returns two. All others return one. The release emitter recognizes
the early equality return followed by two short-circuit byte equalities.
It checks the parameter modes, literal values, temporary assignments,
branches and return, and requires distinct first-byte tags. It can then
emit a [single match](../../crates/kasumi-query/makoto/direction/inline.rs).
The C ABI, source contracts and Rust reference are unchanged.

The [control patch](tie-control.patch) restores the earlier generated
Rust for that one function. Both builds contain the new request code.
The [earlier executable](tie-replay.txt) gave 0.736 for the group
case on this host. Use `--tie-replay` to read its measurements. The
tables below use the matched builds. The [scalar tests](../../crates/kasumi-query/src/group_counts/direction/kernels.rs)
check every byte pair, including tags outside the planner's input range.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. Both builds use the same Rust
reference. The time columns and paired ratios are independent medians.
Scheduling can shift absolute times for both implementations together.
Compare the paired ratios to account for that variation.
Ratios above one favor Makoto. The [full suite](README.md) ran separately.

## Inline tie decisions

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `direction_tie_group` | 0.470 | 0.637 | 0.470 | 0.470 | 0.737 | 1.000 |
| `direction_tie_mixed` | 0.804 | 0.884 | 0.804 | 0.804 | 0.911 | 1.000 |
| `direction_tie_alias` | 0.614 | 0.616 | 0.615 | 0.615 | 0.996 | 1.000 |
| `direction_tie_end` | 0.617 | 0.466 | 0.616 | 0.616 | 1.324 | 1.000 |

The group ratios ranged from 0.735–0.942 in the control to
0.999–1.001 in the new build across seven runs. The mixed case
ranged from 0.895–0.911 to 1.000–1.001. These tiny
operations include loop and measurement overhead.

## Resolved sort lists

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `direction_keys_empty` | 0.484 | 0.501 | 0.482 | 0.502 | 0.967 | 0.964 |
| `direction_keys_group_first` | 0.585 | 0.584 | 0.580 | 0.579 | 1.000 | 1.000 |
| `direction_keys_default` | 1.237 | 0.932 | 1.237 | 0.932 | 1.328 | 1.328 |
| `direction_keys_reverse` | 1.353 | 1.012 | 1.355 | 1.012 | 1.339 | 1.339 |
| `direction_keys_aliases` | 2.465 | 2.158 | 2.465 | 2.159 | 1.142 | 1.142 |
| `direction_keys_conflict` | 2.160 | 1.202 | 2.157 | 1.200 | 1.797 | 1.796 |
| `direction_keys_long` | 14.235 | 11.048 | 14.232 | 11.041 | 1.287 | 1.317 |
| `direction_keys_mixed` | 3.298 | 2.827 | 3.298 | 2.831 | 1.168 | 1.169 |

## Page selection and complete queries

The [fixture descriptions](README.md#count-sort-eligibility-and-tie-direction)
explain both references. Rows containing `only` change only the resolved
sort walk. Other rows switch all grouped-count operations to Rust.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `direction_page_high_default` | 3,259.438 | 3,276.047 | 3,241.203 | 3,253.258 | 0.997 | 0.998 |
| `direction_only_page_high_default` | 3,275.062 | 3,277.992 | 3,259.109 | 3,257.812 | 1.000 | 1.000 |
| `direction_page_low_alias` | 3,276.695 | 3,320.305 | 3,261.719 | 3,305.664 | 0.988 | 0.989 |
| `direction_only_page_low_alias` | 3,337.234 | 3,337.891 | 3,308.266 | 3,309.242 | 1.000 | 0.999 |
| `direction_page_high_alias_reverse` | 3,428.062 | 3,431.961 | 3,375.969 | 3,403.000 | 0.998 | 0.994 |
| `direction_only_page_high_alias_reverse` | 3,423.180 | 3,422.195 | 3,405.922 | 3,411.453 | 1.000 | 0.999 |
| `direction_page_high_conflict` | 3,309.891 | 3,298.828 | 3,259.109 | 3,252.281 | 0.999 | 0.999 |
| `direction_only_page_high_conflict` | 3,277.023 | 3,279.297 | 3,259.438 | 3,255.859 | 1.000 | 1.000 |
| `direction_page_low_conflict_reverse` | 3,464.836 | 3,523.109 | 3,414.719 | 3,460.617 | 0.988 | 0.988 |
| `direction_only_page_low_conflict_reverse` | 3,536.781 | 3,533.203 | 3,461.578 | 3,458.984 | 1.000 | 1.000 |
| `direction_page_group_first` | 31,597.008 | 31,600.578 | 31,366.867 | 31,359.703 | 0.999 | 1.000 |
| `direction_only_page_group_first` | 31,865.234 | 31,804.367 | 31,420.906 | 31,428.062 | 1.000 | 1.000 |
| `direction_page_group_only` | 815.102 | 814.453 | 759.766 | 763.352 | 0.999 | 0.998 |
| `direction_only_page_group_only` | 813.797 | 817.703 | 770.180 | 768.883 | 0.998 | 1.001 |
| `direction_page_budget` | 31,897.133 | 31,909.836 | 31,464.844 | 31,457.039 | 1.000 | 1.000 |
| `direction_only_page_budget` | 31,876.305 | 31,905.266 | 31,415.367 | 31,419.914 | 1.000 | 1.000 |

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `direction_query_default_high` | 52,260.375 | 53,000.000 | 51,781.125 | 52,395.875 | 0.986 | 0.986 |
| `direction_only_query_default_high` | 52,817.625 | 52,854.250 | 52,489.625 | 52,520.875 | 1.001 | 1.000 |
| `direction_query_default_low` | 54,354.250 | 55,151.125 | 54,083.250 | 54,869.875 | 0.985 | 0.986 |
| `direction_only_query_default_low` | 55,416.750 | 55,463.500 | 54,828.125 | 54,817.750 | 1.000 | 1.000 |
| `direction_query_aliases_high` | 52,119.750 | 52,895.875 | 51,833.500 | 52,625.000 | 0.986 | 0.986 |
| `direction_only_query_aliases_high` | 52,781.250 | 52,817.625 | 52,614.500 | 52,526.125 | 1.000 | 1.001 |
| `direction_query_aliases_low` | 54,562.500 | 55,348.875 | 54,458.250 | 55,276.000 | 0.986 | 0.985 |
| `direction_only_query_aliases_low` | 55,427.125 | 55,354.250 | 55,208.375 | 55,140.500 | 1.000 | 1.000 |
| `direction_query_conflict_high` | 52,177.125 | 52,927.000 | 51,640.625 | 52,442.750 | 0.986 | 0.985 |
| `direction_only_query_conflict_high` | 52,802.125 | 52,849.000 | 52,588.500 | 52,619.875 | 1.000 | 1.000 |
| `direction_query_conflict_low` | 54,552.125 | 55,411.375 | 54,270.875 | 55,083.375 | 0.985 | 0.985 |
| `direction_only_query_conflict_low` | 55,661.500 | 55,609.500 | 55,099.000 | 55,130.250 | 1.000 | 1.000 |
| `direction_query_group_first` | 289,661.500 | 289,171.875 | 289,270.875 | 289,182.250 | 1.000 | 1.001 |
| `direction_only_query_group_first` | 289,541.750 | 289,031.125 | 292,099.000 | 291,385.375 | 1.001 | 1.001 |
| `direction_query_full_limit` | 65,385.500 | 66,182.375 | 64,494.875 | 65,265.750 | 0.988 | 0.988 |
| `direction_only_query_full_limit` | 65,927.000 | 65,854.250 | 65,953.125 | 66,088.625 | 1.000 | 0.999 |

## Unchanged leading-key and C functions

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `direction_lead_end` | 0.554 | 0.555 | 1.471 | 1.471 | 1.000 | 1.000 |
| `direction_c_lead_end` | 0.555 | 0.922 | 0.560 | 0.923 | 0.602 | 0.605 |
| `direction_c_tie_end` | 0.617 | 1.229 | 0.617 | 1.229 | 0.502 | 0.502 |
| `direction_lead_group` | 0.555 | 0.554 | 0.556 | 0.555 | 1.000 | 1.001 |
| `direction_c_lead_group` | 0.558 | 0.923 | 0.555 | 0.922 | 0.605 | 0.601 |
| `direction_c_tie_group` | 0.469 | 1.643 | 0.469 | 1.641 | 0.286 | 0.286 |
| `direction_lead_alias` | 0.555 | 0.555 | 0.562 | 0.558 | 1.001 | 1.001 |
| `direction_c_lead_alias` | 0.558 | 0.922 | 0.559 | 0.922 | 0.605 | 0.605 |
| `direction_c_tie_alias` | 0.614 | 1.229 | 0.614 | 1.230 | 0.500 | 0.500 |
| `direction_lead_mixed` | 0.554 | 0.554 | 0.555 | 0.556 | 1.000 | 1.002 |
| `direction_c_lead_mixed` | 0.835 | 0.925 | 0.560 | 0.923 | 0.845 | 0.607 |
| `direction_c_tie_mixed` | 0.803 | 1.820 | 0.803 | 1.831 | 0.441 | 0.441 |

## Reproduce

Read the [old](tie-control.txt) and [new](tie-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --tie-compiler control`
or `--tie-compiler current`. Add `--clock wall` for elapsed time. To repeat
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
(cd "$control" && patch -p1) < benchmarks/makoto-port/tie-control.patch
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
            --lib -- --ignored --nocapture --test-threads=1 bench_makoto_direction) \
            >"target/tie-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --tie-compiler "$version" target/tie-"$version"-[1-7].log
done
```
