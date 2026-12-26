# Remaining classification budget

In the [cutoff benchmarks](README.md#grouped-count-cost-cutoffs) the
budget calculation runs once per decision. The median paired Rust / Makoto
ratio rose from 0.833 to 0.987, leaving about 1.3% more CPU time
than Rust. The [Makoto source](../../crates/kasumi-query/makoto/cutoff/src/cutoff.mkt)
still rejects input counts outside `1..=8`. The Rust reference assumes
its caller has checked them.

## What changed

The inline emitter now recognizes a checked product followed by a
subtraction from the smaller of an inclusive and an exclusive limit.
It matches the complete helper, its inputs and all four range checks.
For a common power-of-two bound, the bitwise OR of the two decremented
counts must be below that bound. A zero count wraps to the largest word,
so it fails this test.

The [generated function](../../crates/kasumi-query/makoto/cutoff/inline.rs)
computes the product with wrapping arithmetic, as in the source. It
also computes the predecessor of the exclusive limit with wrapping
subtraction. Requiring that limit to exceed the product excludes zero.
Only a positive difference is returned. In a separate optimized ARM64
build, two conditional compares and a final select replaced the branches
for zero and out-of-range inputs.

## Matched measurements

The two builds differ only in the [inline budget function](budget-control.patch).
They share the same 30 fixtures, Rust bindings and generated C. Both
used the initial [whole-collection bounds](bounds.md) implementation.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. The Rust column comes
from the new build. Ratios use the Rust reference in the same build
and pair. The time columns and paired ratios are independent medians.
Ratios above one favor Makoto. The [full suite](README.md) ran separately.

| Operation | Old Makoto ns | New Makoto ns | Rust ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: |
| `cutoff_budget` | 0.986 | 0.840 | 0.824 | 0.833 | 0.987 |
| `cutoff_c_budget` | 1.323 | 1.314 | 0.817 | 0.622 | 0.622 |
| `cutoff_eligible` | 0.821 | 0.507 | 0.509 | 0.882 | 1.003 |
| `cutoff_step` | 0.599 | 0.594 | 0.594 | 1.000 | 1.000 |
| `cutoff_query_in_equal` | 30,880.250 | 31,083.375 | 31,046.875 | 1.004 | 0.997 |
| `cutoff_query_in_over` | 37,312.500 | 37,515.625 | 37,484.375 | 0.990 | 0.996 |
| `cutoff_query_in_discount` | 46,411.375 | 47,802.000 | 47,932.250 | 1.004 | 1.012 |
| `cutoff_query_in_reject` | 71,750.125 | 71,776.125 | 72,739.500 | 0.984 | 0.997 |
| `cutoff_query_joint_ready` | 4,078.125 | 4,093.750 | 4,099.000 | 1.000 | 0.999 |
| `cutoff_query_joint_deferred` | 8,010.375 | 8,177.000 | 8,536.500 | 1.057 | 1.048 |

Individual runs ranged from 0.727–0.851 with the old emitter
and 0.961–0.990 with the new one. Each scalar batch uses
131,072 operations over all 64 admitted count combinations. The
[tests](../../crates/kasumi-query/src/group_counts/cutoff/kernels.rs)
also check invalid counts outside the timed loop.

All 15 complete queries together had paired ratios of
0.984–1.057 and 0.996–1.048 respectively.
Those measurements switch the entire grouped-count path. Changes in
unmodified cases such as eligibility illustrate the effect of code
placement and scheduling on these small measurements.

## Reproduce

Read the [old](budget-control.txt) and [new](budget-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --budget-compiler control`
or `--budget-compiler current`. Add `--clock wall` for elapsed time. To repeat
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
    (cd "$both" && patch -p1) < benchmarks/makoto-port/product-control.patch
    (cd "$both" && patch -p1) < benchmarks/makoto-port/bounds-control.patch
done
(cd "$control" && patch -p1) < benchmarks/makoto-port/budget-control.patch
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
            --lib bench_makoto_cutoff -- --ignored --nocapture --test-threads=1) \
            >"target/budget-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --budget-compiler "$version" target/budget-"$version"-[1-7].log
done
```
