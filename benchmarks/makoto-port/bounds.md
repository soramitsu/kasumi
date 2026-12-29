# Saturating subtraction in whole-collection count bounds

The [first bounds implementation](bounds-control.patch) used a helper
that returned `a - b` when `a > b` and zero otherwise. Makoto now
recognizes this complete unsigned operation and emits
`a.saturating_sub(b)` for types through 64 bits. The [Makoto source](../../crates/kasumi-query/makoto/bounds/src/bounds.mkt)
and [generated C](../../crates/kasumi-query/makoto/bounds/bounds.c) are unchanged.

The [inline helper](../../crates/kasumi-query/makoto/bounds/inline.rs)
is used twice, first to count other postings, then to subtract their
capacity from the row count. In an optimized ARM64 build, the new
sequence through the first two decisions matched the Rust reference.
The unequal case still divides the row count by the number of groups,
computes a 128-bit pair total and checks whether the upper endpoint
needs rounding.

## Matched measurements

The two builds differ only in the helper above. Both contain the
[budget optimization](budget.md) and execute the same 44 fixtures.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. The Rust column comes
from the new build. Ratios use the Rust reference in the same build
and pair. The time columns and paired ratios are independent medians.
Ratios above one favor Makoto. The [full suite](README.md) ran separately.

| Operation | Old Makoto ns | New Makoto ns | Rust ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: |
| `bounds_pairs` | 0.621 | 0.624 | 0.689 | 1.107 | 1.109 |
| `bounds_uniform` | 1.753 | 1.393 | 1.391 | 0.794 | 1.002 |
| `bounds_stale` | 2.658 | 2.397 | 2.254 | 0.851 | 0.940 |
| `bounds_balanced` | 2.657 | 2.393 | 2.257 | 0.851 | 0.940 |
| `bounds_almost` | 2.600 | 2.295 | 2.267 | 0.876 | 0.990 |
| `bounds_skew` | 2.593 | 2.296 | 2.270 | 0.876 | 0.989 |
| `bounds_wide` | 2.674 | 2.433 | 2.312 | 0.865 | 0.949 |
| `bounds_mixed` | 2.601 | 2.224 | 2.179 | 0.843 | 0.977 |
| `bounds_page_stale_uniform` | 715.164 | 731.773 | 729.172 | 1.004 | 1.000 |
| `bounds_page_balanced_miss` | 1,539.711 | 1,511.391 | 1,516.602 | 1.002 | 0.999 |
| `bounds_query_stale_uniform` | 3,843.750 | 3,771.000 | 3,760.375 | 0.999 | 0.999 |
| `bounds_query_balanced_miss` | 4,656.250 | 4,640.750 | 4,609.375 | 1.000 | 0.998 |

For the mixed inputs, individual runs ranged from
0.842–0.855 with the old emitter to 0.975–0.981 with the new one.
The 14 page ratios were 0.983–1.005 and
0.985–1.005 respectively. The corresponding complete query ranges
were 0.991–1.000 and 0.990–1.000. The collector uses
the bounds once per request. These measurements include the rest of
the grouped-count path, including iterator and ranking work.

## Reproduce

Read the [old](bounds-control.txt) and [new](bounds-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --bounds-compiler control`
or `--bounds-compiler current`. Add `--clock wall` for elapsed time. To repeat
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
done
(cd "$control" && patch -p1) < benchmarks/makoto-port/bounds-control.patch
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
            --lib bench_makoto_bounds -- --ignored --nocapture --test-threads=1) \
            >"target/bounds-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --bounds-compiler "$version" target/bounds-"$version"-[1-7].log
done
```
