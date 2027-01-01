# Eight-byte suffix lookup in the classifier

This experiment predates the [test selector correction](residual.md).
The original timings include unequal per-hit test overhead. The current
binding uses the native ordering entry for single words.

Using Rust for the suffix comparison alone left a substantial gap.
For explicit hits the paired ratio changed from 0.897 to 0.898, and
for the paired tail from 0.909 to 0.932. The full-prefix control was
within 0.1% of parity in both builds. This experiment leaves the
source of the remaining classifier cost open.

The [bin update timings](README.md#prefix-and-remaining-candidate-bins)
compare the new arithmetic and the entire grouped-count path separately.
In the latter comparison, a cursor that consumes only part of a stream
leaves IDs for repeated tree lookups.

The [one-line diagnostic patch](bins-suffix.patch) selects the Rust
comparison for `SuffixId` in a disposable copy of Kasumi. The normal
Makoto path uses an unsigned rank tag for a single word, then converts
the tag to Rust ordering. The diagnostic build compares that word
directly in Rust. Both builds use the new Makoto bin arithmetic.
The production source keeps the original choice.

## Results

The table gives median paired Rust / Makoto thread CPU ratios over
seven alternating pairs of processes on the same host as the
[full suite](README.md#method-and-limitations). Each process measured
30 pairs per case. Higher than one favors the Makoto path. The second
column uses the unmodified build. The last uses Rust suffix lookup
on both sides. Rebuilding can change inlining and code layout.

| Classifier call | Current | Rust suffix lookup |
| --- | ---: | ---: |
| `bins_plan_prefix_empty` | 0.918 | 0.904 |
| `bins_plan_prefix_partial` | 0.933 | 0.937 |
| `bins_plan_prefix_full` | 0.999 | 1.000 |
| `bins_plan_prefix_pair` | 0.999 | 0.998 |
| `bins_plan_remaining_explicit` | 0.897 | 0.898 |
| `bins_plan_remaining_residual` | 0.919 | 0.930 |
| `bins_plan_remaining_missing` | 0.947 | 0.948 |
| `bins_plan_remaining_incomplete` | 0.973 | 0.974 |
| `bins_plan_remaining_pair` | 0.909 | 0.932 |

| Complete query | Current | Rust suffix lookup |
| --- | ---: | ---: |
| `bins_query_prefix_full` | 0.994 | 0.994 |
| `bins_query_prefix_partial` | 0.956 | 0.986 |
| `bins_query_prefix_pair` | 0.989 | 0.989 |
| `bins_query_remaining_explicit` | 1.056 | 1.045 |
| `bins_query_remaining_residual` | 1.067 | 1.075 |
| `bins_query_remaining_pair` | 0.990 | 0.985 |

The direct cases all use eight-byte IDs. After a full prefix there
are no tail lookups. Empty and partial prefixes exercise the suffix
path, as do the five remaining-ID cases. Complete queries also include
filtering, planning and response construction. The two 62-ID tails
take the short-key path and skip the suffix specialization.

In the same runs the component-only classifier ratios were
0.999–1.002 in the unmodified build and
1.000–1.002 in the diagnostic build. Component-only
query ratios were 0.999–1.001 and
1.000–1.000, respectively.

## Reproduce

Read all 40 cases for each build with
`python3 -B benchmarks/makoto-port/summarize.py --bins-suffix current`
or `--bins-suffix rust`. The raw data are in
[current](bins-suffix-current.txt) and [Rust suffix](bins-suffix-rust.txt).
Run these commands from the Kasumi root.

```sh
set -e
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
current=$(mktemp -d)
suffix=$(mktemp -d)
for root in "$current" "$suffix"
do
    cp -R Cargo.toml Cargo.lock rust-toolchain.toml crates vendor tests "$root/"
done
(cd "$suffix" && patch -p1) < benchmarks/makoto-port/bins-suffix.patch
for run in 1 2 3 4 5 6 7
do
    set -- current rust
    if [ $((run % 2)) = 0 ]; then set -- rust current; fi
    for version in "$@"
    do
        root="$current"
        if [ "$version" = rust ]; then root="$suffix"; fi
        (cd "$root" && cargo test --release --locked --offline -p kasumi-query \
            --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts \
            --lib bench_makoto_bins -- --ignored --nocapture --test-threads=1) \
            >"target/bins-$version-$run.log" 2>&1
    done
done
for version in current rust
do
    python3 -B benchmarks/makoto-port/summarize.py --bins-suffix "$version" target/bins-"$version"-[1-7].log
done
```
