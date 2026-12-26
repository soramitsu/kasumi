# Coverage folds and shared byte offsets

This report describes the 1,006-case milestone. Use
`python3 -B benchmarks/makoto-port/summarize.py --before-eligibility`
for its suite. The [next experiment](eligibility.md) measures the word
scan, checked addition and per-key width checks.

The mixed coverage fold reached **1.025× Rust** after the binding
deferred reading the iterator length. The compiler's new optional
result alone left that fold near 0.97. For the empty-prefix classifier,
the isolated eight-byte decision became much faster. The effect on
a whole classifier call was small compared with run-to-run variation.

Ratios divide Rust thread CPU time by Makoto thread CPU time. Above
one favors Makoto. Each process compared the same inputs, alternated
execution order and kept 30 pairs after four warmups. Tables show the
median of seven process medians unless indicated. The [full suite](README.md#shared-byte-offsets)
ran separately on the same shared Apple M2 Ultra. Absolute timings
varied with system load.

## Builds

| Build | What changed |
| --- | --- |
| prior | Replayed the [914-case build](before-offset.txt) on the two existing families. |
| [control](offset-control.patch) | Ported the offset decisions with the previous inline emitter. The host decoded the sentinel and compared the probe limit with the posting count. |
| [walk](offset-walk.patch) | Used the new checked subtraction, optional decrement and bounded byte scan. Still visited all endpoints at width eight. |
| [shortcut](offset-shortcut.patch) | Returned offset zero immediately at width eight. |
| repeat | Reran the same shortcut executable alongside the final build. |
| current | Checked for a positive resident size before asking for the number of postings. Passed zero on carry to the optional decrement. |

The first experiment cycled through all six orders of control, walk
and shortcut, then repeated the first order. The second alternated
repeat and current. The prior replay provides context for the old
measurements. Use adjacent builds within each experiment to attribute
a change.

## Checked coverage

| Paired CPU ratio | Prior | Control | Walk | Shortcut | Repeat | Current |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `residual_fold_unknown` | 1.000 | 1.000 | 1.001 | 1.000 | 1.001 | 1.082 |
| `residual_fold_zero` | 1.001 | 1.001 | 1.000 | 1.000 | 1.000 | 1.079 |
| `residual_fold_complete` | 0.998 | 0.999 | 1.000 | 1.000 | 1.000 | 0.998 |
| `residual_fold_incomplete` | 0.999 | 0.999 | 1.000 | 1.000 | 1.000 | 0.999 |
| `residual_fold_overflow` | 1.038 | 1.039 | 1.038 | 1.039 | 1.039 | 0.981 |
| `residual_fold_mixed` | 0.971 | 0.970 | 0.969 | 0.969 | 0.969 | 1.025 |

The [mixed fixture](../../crates/kasumi-query/src/group_counts/classify/residual/kernels.rs)
interleaves eight cases including unknown size, zero, overflow, exact
coverage and incomplete coverage. The [binding](../../crates/kasumi-query/src/group_counts/classify/residual.rs)
still stops at the first carry. Once the size is positive, a failed
sum represented by zero cannot pass the equality test. The [proof](../../verification/lean/Kasumi/ClassifierResidual.lean)
establishes the same decision as rejecting the carry immediately.
The isolated overflow case slowed slightly. Complete and incomplete
partitions stayed close to parity.

## Offset decisions

| Paired CPU ratio | Control | Walk | Shortcut | Repeat | Current |
| --- | ---: | ---: | ---: | ---: | ---: |
| `offset_reserve_mixed` | 1.000 | 1.000 | 1.000 | 1.000 | 1.000 |
| `offset_required_mixed` | 1.000 | 1.000 | 1.002 | 1.000 | 1.000 |
| `offset_bound_mixed` | 0.999 | 1.000 | 1.000 | 1.000 | 0.993 |
| `offset_enough_mixed` | 0.999 | 1.000 | 1.000 | 1.000 | 1.000 |
| `offset_common_equal` | 0.170 | 1.000 | 1.000 | 1.000 | 0.994 |
| `offset_common_long` | 1.142 | 1.003 | 1.004 | 1.005 | 1.008 |
| `offset_common_unequal` | 1.607 | 1.144 | 1.144 | 1.146 | 1.189 |
| `offset_common_first` | 4.980 | 1.000 | 1.000 | 0.999 | 0.999 |
| `offset_common_mixed` | 1.200 | 0.971 | 0.972 | 0.973 | 0.971 |
| `offset_interval_short` | 1.000 | 1.001 | 0.962 | 0.960 | 1.006 |
| `offset_interval_eight` | 2.356 | 1.000 | 4.212 | 2.853 | 4.848 |
| `offset_interval_many` | 0.522 | 1.003 | 1.004 | 1.003 | 1.000 |
| `offset_interval_long` | 0.101 | 1.005 | 0.994 | 0.997 | 0.999 |
| `offset_lookup_eight` | 1.008 | 0.995 | 1.003 | 1.019 | 1.018 |
| `offset_only_plan_eight` | 1.003 | 1.000 | 1.005 | 1.005 | 1.005 |
| `offset_only_query_zero` | 1.002 | 1.000 | 1.006 | 1.005 | 1.005 |

The emitter recognizes a loop returning the first differing byte
index or the shorter length. It checks for equality over the bounded
range before scanning for a mismatch. This helped equal slices and
intervals with many matching endpoints. The extra comparison cost
time on the mixed byte fixture. The [92-case table](README.md#shared-byte-offsets)
also reports the scalar C interface and the full classifier paths.

After reserving eight bytes from an eight-byte minimum, the prefix
allowance and the requirement are both zero. No endpoint can change
that answer. Skipping the walk improved the isolated decision from
1.000 to 4.212 in the first experiment. Lookup and query timings
include tree searches, so the gain there was smaller.

## Empty-prefix classifier

| Paired CPU ratio | Prior | Control | Walk | Shortcut | Repeat | Current |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `bins_plan_prefix_empty` | 0.971 | 1.084 | 0.987 | 1.036 | 0.995 | 0.943 |
| `bins_only_plan_prefix_empty` | 1.001 | 1.000 | 1.000 | 1.000 | 1.001 | 1.000 |
| `bins_plan_prefix_partial` | 1.000 | 1.017 | 0.996 | 1.002 | 1.023 | 1.007 |
| `bins_plan_prefix_full` | 0.999 | 1.000 | 0.998 | 0.998 | 0.999 | 0.998 |

The [fixture](../../crates/kasumi-query/src/group_counts/classify/bin_plans.rs)
denies cursor workspace. All 128 eight-byte IDs reach the ordinary
lookup path. The `bins_only` row switches only the prefix counter.
The other row switches the entire grouped-count path. The shortcut
and repeat columns use identical executable bytes.

To check sensitivity to process order, we ran the 18 plan cases in
32 more rounds. Each build occupied every position eight times.
The middle half of the full classifier measurements spans parity
in every build. These samples do not establish a repeatable speedup
for the full empty-prefix call.

| Build | Empty prefix | Middle 50% | Prefix counter alone |
| --- | ---: | ---: | ---: |
| prior | 1.029 | 0.940–1.078 | 1.000 |
| walk | 1.007 | 0.971–1.059 | 1.000 |
| shortcut | 1.003 | 0.952–1.069 | 1.000 |
| current | 0.986 | 0.950–1.038 | 1.001 |

## Reproduce

Read the saved CPU tables from the Kasumi root. Add `--clock wall`
for elapsed times. Supply one successful log per process to analyze
a new run.

```sh
for version in prior control walk shortcut repeat current; do
    python3 -B benchmarks/makoto-port/summarize.py --fold-compiler "$version"
    python3 -B benchmarks/makoto-port/summarize.py --prefix-compiler "$version"
    if [ "$version" != prior ]; then
        python3 -B benchmarks/makoto-port/summarize.py --offset-compiler "$version"
    fi
done
for version in prior walk shortcut current; do
    python3 -B benchmarks/makoto-port/summarize.py --prefix-plans "$version"
done
```

For each version use a separate disposable copy of the Kasumi tree.
The first two patches restore the earlier prefix interface. The third
restores the measured bindings and generated files for that version.
Keep them in place for the build. To repeat the sensitivity check
use the `bench_makoto_bins_plans` filter.

```sh
set -eu
version=control
patch -p1 < benchmarks/makoto-port/matched-control.patch
patch -p1 < benchmarks/makoto-port/short-control.patch
if [ "$version" = current ]; then
    patch -p1 < benchmarks/makoto-port/eligibility-control.patch
else
    patch -p1 < "benchmarks/makoto-port/offset-$version.patch"
fi
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
for part in residual bins offset; do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        "bench_makoto_$part" -- --ignored --nocapture --test-threads=1
done
```
