# Common byte scans, overflow and per-key word eligibility

This report describes the 1,054-case milestone. Read the full results
with `python3 -B benchmarks/makoto-port/summarize.py --before-tiny`.
The [next experiment](tiny.md) changes common-prefix scans and adds
tiny-key decisions.

Mixed byte scans measured **2.306× Rust** with the new emitter.
The checked sum and an early return on carry measured **1.001× Rust**
on overflow. The same coverage fold on mixed inputs measured
1.002× Rust. These are component measurements. The [full suite](README.md#per-key-word-eligibility)
includes the cost of classification and complete grouped queries.

Ratios are Rust thread CPU time divided by Makoto thread CPU time.
Above one favors Makoto. Each process alternated the order of the two
implementations, discarded four warmups and measured 30 batch pairs.
Each table entry is the median of seven process medians. This was
a shared Apple M2 Ultra. Both implementations ran in the same executable
for each pair. The separate full suite ran in two single-threaded
processes at a time, with one process for the last run.

## Common byte scans

| Paired CPU ratio | Prior | Control | Inline trial | Current |
| --- | ---: | ---: | ---: | ---: |
| `offset_common_empty` | 1.000 | 1.000 | 0.994 | 1.000 |
| `offset_common_unequal` | 1.146 | 1.149 | 1.000 | 1.163 |
| `offset_common_first` | 1.000 | 0.996 | 1.086 | 0.962 |
| `offset_common_threshold` | 0.997 | 0.999 | 0.872 | 0.999 |
| `offset_common_equal` | 0.995 | 0.999 | 0.900 | 0.996 |
| `offset_common_long` | 1.004 | 1.000 | 4.564 | 5.376 |
| `offset_common_utf8` | 1.000 | 1.001 | 0.883 | 1.000 |
| `offset_common_mixed` | 0.971 | 0.971 | 2.289 | 2.306 |
| `offset_interval_empty` | 1.239 | 0.938 | 0.749 | 1.000 |
| `offset_interval_single` | 1.045 | 0.980 | 0.853 | 1.000 |
| `offset_interval_many` | 1.000 | 0.998 | 0.779 | 0.999 |
| `offset_interval_threshold` | 1.029 | 0.995 | 0.791 | 0.999 |
| `offset_interval_below` | 0.996 | 0.991 | 0.870 | 0.999 |
| `offset_interval_utf8` | 1.000 | 0.987 | 0.847 | 0.997 |
| `offset_interval_long` | 0.999 | 1.000 | 0.934 | 0.997 |

The emitter checks that the loop starts at zero, advances one byte
under both length guards and returns the cursor on both exits.
The previous implementation tested bounded slice equality and then
located a mismatch one byte at a time.

The first word implementation handled full words inside the inline
entry. It improved mixed scans but dropped the walk over four
256-key postings to 0.779. The current version keeps bounded
equality first and locates short mismatches directly. For unequal ranges
of 16 bytes or more, a separate helper compares complete little-endian
words and scans the tail. This brought the same walk to 0.999.
The seven mixed-scan ratios ranged from 2.091 to 2.337. The fixture
includes a mismatch at byte 255, so its speedup depends on the
frequency of long common prefixes. A mismatch at the first byte
was slower, with a ratio of 0.962.

The [proof](../../verification/lean/Kasumi/ClassifierOffset.lean)
connects the trailing zero count of the word XOR to the first differing
byte and checks the start of the short tail. Tests cover unaligned
starts. The [binding](../../crates/kasumi-query/src/group_counts/classify/offset.rs)
retains safe slices. The scalar C entry is unchanged.

## Coverage folds

| Paired CPU ratio | Prior | Control | Checked sum only | Early return | Current |
| --- | ---: | ---: | ---: | ---: | ---: |
| `residual_fold_unknown` | 1.123 | 1.091 | 1.117 | 1.085 | 1.065 |
| `residual_fold_zero` | 1.079 | 1.052 | 1.071 | 1.075 | 1.090 |
| `residual_fold_complete` | 0.999 | 0.999 | 1.000 | 1.000 | 1.001 |
| `residual_fold_incomplete` | 0.998 | 0.999 | 0.999 | 0.999 | 1.000 |
| `residual_fold_overflow` | 0.981 | 0.982 | 0.981 | 1.039 | 1.001 |
| `residual_fold_mixed` | 1.023 | 1.024 | 1.023 | 1.003 | 1.002 |

The compiler recognizes unsigned saturating addition and also emits
a checked result. With the checked entry alone the overflow ratio
was 0.981. In the same paired experiment, returning immediately
on a failed sum raised that to 1.039. The mixed ratio moved
from 1.023 to 1.003. This isolates the effect of returning early
in [the binding](../../crates/kasumi-query/src/group_counts/classify/residual.rs).
The previous path also stopped reading lengths on carry, then used zero
in the probe-limit comparison. The current path skips that comparison.

The [checked sum](../../verification/lean/Kasumi/GroupHistogram.lean)
accepts an exact maximum, rejects overflow and preserves the saturating
result if the caller substitutes the maximum on failure. The [coverage proof](../../verification/lean/Kasumi/ClassifierResidual.lean)
requires disjoint resident postings and accurate lengths. The [fixtures](../../crates/kasumi-query/src/group_counts/classify/residual/kernels.rs)
check how many lengths were consumed, including when the wrapped total
would incorrectly allow an inferred hit.

## Per-key decisions

| Paired CPU ratio | Control | Current |
| --- | ---: | ---: |
| `eligibility_exact_mixed` | 0.999 | 1.000 |
| `eligibility_fits_mixed` | 1.000 | 0.999 |
| `eligibility_lookup_mixed` | 1.009 | 1.002 |
| `eligibility_lookup_short` | 0.997 | 0.998 |
| `eligibility_only_plan_ties` | 0.999 | 0.998 |
| `eligibility_only_plan_short` | 1.017 | 0.982 |
| `eligibility_only_query_ties` | 1.003 | 0.995 |
| `eligibility_only_query_switch` | 1.006 | 0.986 |

Both builds port the exact width and available byte checks. Switching
only those decisions gave 0.994–1.003 for six membership passes,
0.982–1.003 for six classifier calls and 0.986–1.006 for six queries.
Each comparison uses the original Rust path on the same keys.
The [48-case table](README.md#per-key-word-eligibility) also includes
C calls and a second set of references switching all grouped-count
operations. The [source and contracts](../../crates/kasumi-query/makoto/eligibility/README.md)
describe the individual width guarantees.

## Reproduce

The control and current builds alternated first position across seven
rounds. The prior column replays the previous 1,006-case binary on the
two existing families. The inline trial ran separately with the control.
The two middle coverage columns compare the checked sum with and without
the early return over seven rounds in alternating order. Both builds
used the inline word scan. The early-return column uses the same
executable as the inline trial. The full suite is an independent sample.

| Version | Source |
| --- | --- |
| control | [Previous emitter and coverage binding](eligibility-control.patch) with the new per-key tests |
| inline | [First word scan](eligibility-inline.patch) with checked addition and early return |
| projection | [First scan and checked sum](eligibility-projection.patch) with zero on overflow |
| current | [Original bounded equality scan](tiny-control.patch), with a separate helper for long mismatches |
| prior | [Previous milestone](before-eligibility.txt) |

Read the archived tables from the Kasumi root. Add `--clock wall` for
elapsed times. Supply one successful process log per run to analyze
new measurements.

```sh
for version in prior control inline current; do
    python3 -B benchmarks/makoto-port/summarize.py --scan-compiler "$version"
done
for version in prior control projection repeat current; do
    python3 -B benchmarks/makoto-port/summarize.py --sum-compiler "$version"
done
for version in control current; do
    python3 -B benchmarks/makoto-port/summarize.py --eligibility-compiler "$version"
done
```

To build a comparison, start from a fresh disposable copy for each
version. First restore the previous prefix interface, then apply
the selected comparison patch. Keep the generated code in place. The
`repeat` column uses the `inline` build. Run each filter in a separate
process. Use `--offset`, `--residual` or `--eligibility` to inspect a
single family.

```sh
set -eu
version=control
patch -p1 < benchmarks/makoto-port/matched-control.patch
patch -p1 < benchmarks/makoto-port/short-control.patch
if [ "$version" = current ]; then
    patch -p1 < benchmarks/makoto-port/tiny-control.patch
else
    patch -p1 < "benchmarks/makoto-port/eligibility-$version.patch"
fi
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_TARGET_DIR="$PWD/target"
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
for part in residual offset eligibility; do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        "bench_makoto_$part" -- --ignored --nocapture --test-threads=1
done
```
