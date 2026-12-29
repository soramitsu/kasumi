# Remaining matches with both Rust references

Across eight complete requests the paired CPU ratios were
0.991–1.011 against the original Rust subtraction and 0.989–1.012
against the checked Rust subtraction. The page that skips 122 postings
in reverse tie order had ratios of 0.970 and 0.985, respectively.
The measurements show a small, repeatable cost on the skip-heavy pages.
They cannot establish how much of it comes from subtraction. Those
pages count only four postings, and both builds also run the existing
frontier and heap decisions.

## What the control measures

The [current Rust path](../../crates/kasumi-query/src/group_counts/remaining.rs)
uses `checked_sub` and the [Makoto path](../../crates/kasumi-query/makoto/remaining/README.md)
checks the bound before subtracting. Both signal an error if an
intersection exceeds the upper bound. The [test-only patch](remaining-control.patch)
restores the previous Rust operation on valid inputs, wrapping the
result in `Some` for the shared interface. It omits the two invalid
subtraction timings. Makoto keeps its guard throughout. Run the control
only on the indicated valid-input benchmarks.

Seven pairs of processes alternated which build ran first. The
[502-case suite](before-direction.txt) ran separately. Use
`--before-direction` to reproduce its summary.
The same [harness](README.md#method-and-limitations) checks equal
results, discards four warm-up pairs and measures 30 pairs per case.
Each table entry is the median across seven runs of that run's median
paired Rust / Makoto thread CPU ratio. Above one favors Makoto.
Separate builds can also change code placement. The shared host
introduces additional variation, especially for subnanosecond operations.

## Scalar decisions

The partial subtraction ratio against checked Rust ranged from
0.634–1.102 across the focused runs and 0.812–1.008
in the full suite. Its medians differ enough that the isolated timings
do not support a precise cost estimate. The rows marked `c` include a
call to the generated C function. Kasumi uses inline Rust generated
from the same Makoto source.

| Operation | Original Rust / Makoto | Checked Rust / Makoto | Full suite, checked Rust / Makoto |
| --- | ---: | ---: | ---: |
| `remaining_empty_zero` | 1.000 | 1.000 | 1.000 |
| `remaining_c_empty_zero` | 0.509 | 0.457 | 0.887 |
| `remaining_empty_nonzero` | 1.000 | 0.999 | 0.999 |
| `remaining_c_empty_nonzero` | 0.457 | 0.903 | 0.885 |
| `remaining_empty_mixed` | 1.000 | 1.000 | 1.000 |
| `remaining_c_empty_mixed` | 0.459 | 0.459 | 0.458 |
| `remaining_consume_zero` | 1.028 | 0.998 | 1.002 |
| `remaining_c_consume_zero` | 0.413 | 0.402 | 0.403 |
| `remaining_consume_partial` | 1.022 | 0.897 | 1.000 |
| `remaining_c_consume_partial` | 0.413 | 0.402 | 0.403 |
| `remaining_consume_last` | 1.027 | 0.999 | 0.999 |
| `remaining_c_consume_last` | 0.413 | 0.403 | 0.403 |
| `remaining_consume_mixed` | 1.028 | 0.999 | 1.000 |
| `remaining_c_consume_mixed` | 0.413 | 0.402 | 0.403 |

## Page collectors

In the full suite the skip case ranged from 0.982–0.986
in forward tie order and 0.984–0.990 in reverse tie order.

| Operation | Original Rust / Makoto | Checked Rust / Makoto | Full suite, checked Rust / Makoto |
| --- | ---: | ---: | ---: |
| `remaining_page_high_dense` | 1.004 | 1.000 | 0.998 |
| `remaining_page_high_sparse` | 1.002 | 0.998 | 1.000 |
| `remaining_page_high_stop` | 1.005 | 1.001 | 1.002 |
| `remaining_page_low_dense` | 0.981 | 0.990 | 0.990 |
| `remaining_page_low_sparse` | 0.986 | 0.996 | 1.001 |
| `remaining_page_low_stop` | 1.005 | 1.002 | 1.002 |
| `remaining_page_high_skip` | 0.985 | 0.985 | 0.984 |
| `remaining_page_high_skip_reverse` | 0.970 | 0.985 | 0.987 |

## Complete queries

| Operation | Original Rust / Makoto | Checked Rust / Makoto | Full suite, checked Rust / Makoto |
| --- | ---: | ---: | ---: |
| `remaining_query_early_low` | 0.992 | 0.992 | 0.991 |
| `remaining_query_early_high` | 0.992 | 0.991 | 0.992 |
| `remaining_query_skip_high` | 0.991 | 0.989 | 0.990 |
| `remaining_query_early_low_reverse` | 0.991 | 0.991 | 0.993 |
| `remaining_query_early_high_reverse` | 0.992 | 0.991 | 0.991 |
| `remaining_query_skip_high_reverse` | 0.991 | 0.991 | 0.991 |
| `remaining_query_dense_high` | 1.010 | 1.012 | 1.010 |
| `remaining_query_dense_low_reverse` | 1.011 | 1.011 | 1.011 |

## Reproduce

Read the [control](remaining-control.txt) and [checked reference](remaining-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --remaining-rust control`
or `--remaining-rust current`. Add `--clock wall` for elapsed time. To repeat
the experiment with the same flags, run these commands from the Kasumi root.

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
(cd "$control" && patch -p1) < benchmarks/makoto-port/remaining-control.patch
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
            --lib bench_makoto_remaining -- --ignored --nocapture --test-threads=1) \
            >"target/remaining-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --remaining-rust "$version" target/remaining-"$version"-[1-7].log
done
```
