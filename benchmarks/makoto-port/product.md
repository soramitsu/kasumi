# Eliminating the zero test in a widened product

The [pair counter](../../crates/kasumi-query/makoto/bounds/src/bounds.mkt)
computes `n × (n − 1) / 2` in 128 bits. Its source returns zero early so
the checked subtraction is safe. For this exact pattern the Makoto inline
release emitter can drop the test. The predecessor wraps at zero, but
the other factor is zero. Every positive 64-bit input gives an exact
product. A valid constant right shift preserves zero.

The two builds differ only in [two copies of the generated helper](product-control.patch).
One feeds the pair export and the other feeds the bounds calculation.
The Rust reference, C export, division guard, rounding guard and
[winner logic](../../crates/kasumi-query/makoto/winner/README.md) are
identical. In a standalone ARM64 build of the bounds function the change
removed a comparison and two conditional selects on the product words.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. Both builds use the same Rust
reference. The time columns and paired ratios are independent medians.
Scheduling can shift absolute times for both implementations together,
as in `bounds_pairs`. Compare the ratios within each build to account
for that variation.
Ratios above one favor Makoto. The [full suite](README.md) ran separately.

## Pair counts and bounds

On balanced partitions the paired ratio moved from 0.945
to 1.059. With a stale maximum it moved from 0.952
to 1.059. The seven new ratios fell in the ranges
1.058–1.061 and 1.057–1.065, respectively.
The uniform shortcut skips the product. Its ratio was 1.001
before and 1.003 after. The [fixture descriptions](README.md#pair-counts-and-bounds)
explain the partition shapes.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `bounds_pairs` | 0.919 | 1.075 | 0.689 | 0.623 | 1.106 | 1.105 |
| `bounds_c_pairs` | 0.686 | 1.923 | 0.691 | 1.934 | 0.357 | 0.358 |
| `bounds_uniform` | 1.388 | 1.384 | 1.389 | 1.385 | 1.001 | 1.003 |
| `bounds_c_uniform` | 1.384 | 2.159 | 1.382 | 2.140 | 0.628 | 0.643 |
| `bounds_stale` | 2.269 | 2.392 | 2.266 | 2.136 | 0.952 | 1.059 |
| `bounds_c_stale` | 2.260 | 3.059 | 2.262 | 3.054 | 0.739 | 0.739 |
| `bounds_balanced` | 2.261 | 2.389 | 2.258 | 2.135 | 0.945 | 1.059 |
| `bounds_c_balanced` | 2.275 | 3.070 | 2.258 | 3.058 | 0.741 | 0.739 |
| `bounds_almost` | 2.272 | 2.296 | 2.271 | 2.123 | 0.989 | 1.073 |
| `bounds_c_almost` | 2.283 | 3.003 | 2.280 | 3.009 | 0.756 | 0.756 |
| `bounds_skew` | 2.282 | 2.308 | 2.275 | 2.119 | 0.987 | 1.074 |
| `bounds_c_skew` | 2.285 | 3.013 | 2.275 | 3.008 | 0.755 | 0.756 |
| `bounds_wide` | 2.310 | 2.428 | 2.314 | 2.190 | 0.951 | 1.057 |
| `bounds_c_wide` | 2.314 | 3.071 | 2.325 | 3.090 | 0.753 | 0.752 |
| `bounds_mixed` | 2.226 | 2.294 | 2.200 | 2.101 | 0.978 | 1.064 |
| `bounds_c_mixed` | 2.257 | 3.503 | 2.226 | 3.392 | 0.624 | 0.646 |

## Ranked pages

Each page computes the bounds once. Across the 14 cases, the ratios
were 0.982–1.002 before and 0.998–1.003 after.
Both paths also build the winner map.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `bounds_page_uniform_high` | 726.242 | 727.867 | 718.422 | 714.844 | 1.002 | 1.002 |
| `bounds_page_uniform_low` | 772.789 | 771.156 | 781.578 | 787.758 | 0.996 | 1.000 |
| `bounds_page_stale_uniform` | 733.398 | 732.750 | 718.750 | 720.367 | 1.001 | 1.002 |
| `bounds_page_balanced_high` | 797.531 | 799.805 | 786.789 | 784.828 | 0.998 | 1.001 |
| `bounds_page_balanced_low` | 829.430 | 829.430 | 857.422 | 860.031 | 0.998 | 1.002 |
| `bounds_page_balanced_miss` | 1,553.062 | 1,563.148 | 1,578.133 | 1,568.039 | 0.998 | 0.998 |
| `bounds_page_balanced_scan` | 2,803.383 | 2,847.320 | 2,686.523 | 2,680.008 | 0.985 | 1.001 |
| `bounds_page_stale_high` | 792.641 | 800.125 | 803.711 | 801.430 | 1.000 | 1.000 |
| `bounds_page_stale_low` | 845.055 | 844.078 | 2,019.531 | 2,010.102 | 1.000 | 1.003 |
| `bounds_page_almost_high` | 2,363.609 | 2,405.922 | 2,257.164 | 2,264.977 | 0.982 | 0.998 |
| `bounds_page_almost_low` | 1,233.070 | 1,236.336 | 1,212.570 | 1,216.789 | 1.000 | 1.000 |
| `bounds_page_skew_high` | 519.531 | 518.555 | 503.906 | 500.656 | 0.999 | 0.999 |
| `bounds_page_skew_low` | 1,314.453 | 1,326.820 | 544.266 | 543.953 | 0.999 | 1.001 |
| `bounds_page_skew_miss` | 2,536.781 | 2,583.016 | 2,474.930 | 2,459.305 | 0.986 | 0.999 |

## Complete queries

The same fixtures as complete queries gave ratios of
0.982–1.002 before and 0.990–1.000 after.
These results do not establish an end-to-end speedup.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `bounds_query_uniform_high` | 3,942.625 | 4,114.500 | 3,666.500 | 3,640.625 | 1.002 | 0.999 |
| `bounds_query_uniform_low` | 4,208.375 | 4,239.625 | 4,000.000 | 4,000.000 | 1.000 | 1.000 |
| `bounds_query_stale_uniform` | 3,770.750 | 3,765.625 | 3,677.125 | 3,671.750 | 0.999 | 1.000 |
| `bounds_query_balanced_high` | 3,864.500 | 3,822.875 | 3,849.000 | 3,864.500 | 1.001 | 1.000 |
| `bounds_query_balanced_low` | 9,802.125 | 9,791.750 | 4,156.250 | 4,161.375 | 1.001 | 0.998 |
| `bounds_query_balanced_miss` | 10,718.750 | 10,630.250 | 4,625.000 | 4,619.750 | 1.000 | 0.999 |
| `bounds_query_balanced_scan` | 6,343.750 | 6,416.750 | 6,239.625 | 6,281.250 | 0.988 | 0.992 |
| `bounds_query_stale_high` | 3,750.000 | 3,760.500 | 3,838.625 | 3,838.500 | 0.997 | 1.000 |
| `bounds_query_stale_low` | 4,073.000 | 4,057.375 | 4,135.375 | 4,145.875 | 0.999 | 1.000 |
| `bounds_query_almost_high` | 4,198.000 | 4,281.250 | 4,114.625 | 4,156.250 | 0.982 | 0.990 |
| `bounds_query_almost_low` | 7,218.750 | 7,208.250 | 3,260.500 | 3,270.875 | 1.000 | 1.000 |
| `bounds_query_skew_high` | 2,437.500 | 2,447.875 | 2,406.250 | 2,406.250 | 0.999 | 1.000 |
| `bounds_query_skew_low` | 2,588.625 | 2,578.125 | 2,562.500 | 2,562.500 | 0.998 | 0.997 |
| `bounds_query_skew_miss` | 5,057.375 | 5,140.500 | 4,916.500 | 4,948.000 | 0.986 | 0.993 |

## Reproduce

Read the [old](product-control.txt) and [new](product-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --product-compiler control`
or `--product-compiler current`. Add `--clock wall` for elapsed time. To repeat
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
(cd "$control" && patch -p1) < benchmarks/makoto-port/product-control.patch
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
            >"target/product-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --product-compiler "$version" target/product-"$version"-[1-7].log
done
```
