# Scalar addition and increment with a carry result

The four individual additions measured **1.000–1.002**
and the four increments **0.999–1.001** in paired
Rust / Makoto thread CPU ratios. The mixed increment moved from
0.979 in the control to 0.999 with the carry result.
The mixed addition went from 1.025 to 1.000.
The earlier deficit for mixed addition did not reproduce consistently.
A separate [assembly check](#check-the-generated-instructions) found
identical code for both implementations of each operation.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. Both builds use the same Rust
reference. The time columns and paired ratios are independent medians.
Scheduling can shift absolute times for both implementations together.
Compare the paired ratios to account for that variation.
Ratios above one favor Makoto. The [full suite](README.md) ran separately.

## Why the low word is enough

The [source functions](../../crates/kasumi-query/makoto/histogram/src/histogram.mkt)
saturate for arbitrary inputs. The inline compiler recognizes the exact
unsigned saturation guard, the maximum return and the ordinary sum.
It also recognizes a wrapper that passes a literal second operand
to the same helper and returns its result unchanged.

Each additional [inline entry](../../crates/kasumi-query/makoto/histogram/inline.rs)
returns the low word and a Boolean carry. Taking the maximum word on carry
and the low word otherwise recovers the original result. The generated C
and ordinary Rust entries continue to saturate. The [posting tally](../../crates/kasumi-query/src/group_counts/tally.rs)
still uses the ordinary entry before admission.

The [histogram binding](../../crates/kasumi-query/src/group_counts/histogram.rs)
checks the carry in debug builds. The [outer loop](../../verification/lean/Kasumi/GroupHistogram.lean)
is bounded by the admitted match count. The [cursor proof](../../verification/lean/Kasumi/ClassifierBins.lean)
bounds updates in a single stream by its length, and in a pair by the
accepted combined length. Each verified prefix consumes candidates before
ordinary lookup starts. With a valid ordinal and one probe per unconsumed
candidate the mathematical sum fits. Release builds can discard the carry
without changing any reachable result.

The [control patch](carry-control.patch) restores the previous generated
definitions and saturating calls for both classifier sites and the outer
histogram. It restores the old export tests for compatibility. The 52
timed cases, inputs, Rust references and batch sizes are unchanged.
See the [fixtures](README.md#partial-histogram-merges-and-singleton-increments)
for full details.

## Scalar comparisons

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `histogram_add_zero` | 0.623 | 0.610 | 0.614 | 0.485 | 0.970 | 1.001 |
| `histogram_increment_zero` | 0.504 | 0.482 | 0.470 | 0.469 | 0.976 | 1.001 |
| `histogram_add_ordinary` | 0.468 | 0.454 | 0.627 | 0.570 | 1.027 | 1.000 |
| `histogram_increment_ordinary` | 0.477 | 0.480 | 0.473 | 0.472 | 1.003 | 1.000 |
| `histogram_add_limit` | 0.567 | 0.476 | 0.469 | 0.467 | 1.026 | 1.002 |
| `histogram_increment_limit` | 0.609 | 0.484 | 0.470 | 0.469 | 1.194 | 1.001 |
| `histogram_add_mixed` | 0.488 | 0.476 | 0.468 | 0.467 | 1.025 | 1.000 |
| `histogram_increment_mixed` | 0.470 | 0.507 | 0.471 | 0.471 | 0.979 | 0.999 |

The [previous suite](before-bins.txt) and [replay](carry-replay.txt)
use the same earlier executable. Run
`python3 -B benchmarks/makoto-port/summarize.py --carry-replay` to inspect
the replay. The ranges show seven process medians each. The last column
comes from the new 844-case run. All entries are Rust / Makoto ratios.

| Operation | Previous | Replay | Replay range | Control range | Current range | Full suite |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `histogram_add_zero` | 1.025 | 1.029 | 0.978–1.713 | 0.833–1.376 | 0.999–1.137 | 0.999 |
| `histogram_increment_zero` | 0.993 | 0.980 | 0.968–1.327 | 0.934–1.880 | 1.000–1.006 | 0.999 |
| `histogram_add_ordinary` | 0.963 | 0.968 | 0.606–1.168 | 0.587–1.032 | 0.996–1.013 | 1.000 |
| `histogram_increment_ordinary` | 0.977 | 0.978 | 0.578–1.156 | 0.846–1.341 | 0.996–1.001 | 1.000 |
| `histogram_add_limit` | 0.973 | 1.027 | 0.649–1.478 | 0.919–1.257 | 1.000–1.020 | 1.000 |
| `histogram_increment_limit` | 0.975 | 0.978 | 0.965–1.054 | 1.056–1.457 | 0.995–1.002 | 1.000 |
| `histogram_add_mixed` | 0.952 | 1.020 | 0.692–1.124 | 0.760–1.029 | 0.998–1.001 | 1.000 |
| `histogram_increment_mixed` | 0.976 | 0.987 | 0.931–1.413 | 0.689–1.503 | 0.969–1.001 | 1.000 |

## Array updates

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `histogram_merge_empty` | 3.735 | 5.566 | 2.959 | 2.970 | 0.999 | 1.000 |
| `histogram_merge_sparse` | 2.972 | 3.041 | 3.047 | 3.057 | 1.003 | 0.999 |
| `histogram_merge_dense` | 3.103 | 3.113 | 2.975 | 2.967 | 1.000 | 1.000 |
| `histogram_merge_skewed` | 3.081 | 3.091 | 3.010 | 2.995 | 0.998 | 1.001 |
| `histogram_merge_limit` | 3.084 | 3.084 | 3.153 | 3.156 | 0.999 | 1.000 |
| `histogram_singleton_first` | 3.153 | 3.000 | 3.889 | 3.653 | 1.043 | 0.999 |
| `histogram_singleton_last` | 2.719 | 2.727 | 3.628 | 2.934 | 1.004 | 1.002 |
| `histogram_singleton_mixed` | 3.373 | 3.440 | 3.401 | 3.444 | 0.998 | 0.992 |

## Classifier calls

Rows with `histogram_only` switch only the outer histogram operations
to Rust. The other rows switch all grouped-count operations together.
The [new classifier cases](README.md#prefix-and-remaining-candidate-bins)
isolate the prefix and remaining-candidate updates inside the cursor.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `histogram_plan_many` | 4,235.719 | 4,050.781 | 4,216.156 | 3,937.469 | 1.049 | 1.050 |
| `histogram_only_plan_many` | 4,072.906 | 4,058.594 | 3,951.812 | 3,949.188 | 1.002 | 1.000 |
| `histogram_plan_singles` | 2,046.906 | 2,091.156 | 2,031.250 | 2,076.812 | 0.976 | 0.977 |
| `histogram_only_plan_singles` | 2,093.750 | 2,093.750 | 2,143.188 | 2,141.906 | 0.999 | 1.001 |
| `histogram_plan_mixed` | 4,993.500 | 4,712.219 | 4,765.625 | 4,559.875 | 1.043 | 1.048 |
| `histogram_only_plan_mixed` | 4,673.188 | 4,671.844 | 4,602.875 | 4,595.062 | 1.000 | 1.000 |
| `histogram_plan_missing` | 1,240.875 | 1,270.812 | 1,231.812 | 1,256.531 | 0.980 | 0.980 |
| `histogram_only_plan_missing` | 1,286.438 | 1,286.438 | 1,265.625 | 1,266.906 | 1.000 | 1.002 |
| `histogram_plan_full` | 9,998.688 | 9,204.438 | 9,639.312 | 9,199.219 | 1.069 | 1.039 |
| `histogram_only_plan_full` | 9,097.656 | 9,071.625 | 9,044.281 | 9,039.062 | 1.000 | 0.999 |
| `histogram_plan_skewed` | 1,976.562 | 1,968.719 | 2,018.250 | 2,045.562 | 0.999 | 0.986 |
| `histogram_only_plan_skewed` | 1,945.312 | 1,934.938 | 2,041.688 | 2,039.062 | 1.004 | 1.000 |
| `histogram_plan_repeated` | 5,059.906 | 4,863.250 | 4,989.562 | 4,765.625 | 1.044 | 1.046 |
| `histogram_only_plan_repeated` | 4,852.844 | 4,855.469 | 5,002.562 | 4,988.281 | 1.000 | 1.000 |
| `histogram_plan_pair` | 13,246.094 | 13,768.219 | 12,776.062 | 13,311.219 | 0.961 | 0.957 |
| `histogram_only_plan_pair` | 14,067.688 | 13,954.406 | 13,872.375 | 13,872.406 | 1.001 | 1.000 |

## Complete queries

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `histogram_query_three_many` | 15,578.125 | 14,843.750 | 15,385.500 | 14,776.125 | 1.055 | 1.047 |
| `histogram_only_query_three_many` | 15,369.750 | 15,380.250 | 14,546.875 | 14,552.000 | 1.000 | 1.000 |
| `histogram_query_eight_many` | 15,322.875 | 14,609.500 | 14,927.250 | 14,479.250 | 1.046 | 1.037 |
| `histogram_only_query_eight_many` | 14,604.250 | 14,557.250 | 14,427.000 | 14,406.250 | 1.000 | 1.000 |
| `histogram_query_mixed` | 10,802.125 | 10,442.750 | 10,640.500 | 10,244.875 | 1.035 | 1.033 |
| `histogram_only_query_mixed` | 10,411.375 | 10,401.125 | 10,260.250 | 10,296.875 | 1.001 | 1.000 |
| `histogram_query_mixed_reverse` | 10,692.750 | 10,291.750 | 10,510.375 | 10,218.750 | 1.035 | 1.033 |
| `histogram_only_query_mixed_reverse` | 10,489.500 | 10,572.875 | 10,390.625 | 10,474.000 | 0.998 | 1.000 |
| `histogram_query_singletons` | 5,234.375 | 5,302.125 | 5,255.250 | 5,270.875 | 0.992 | 0.993 |
| `histogram_only_query_singletons` | 5,338.500 | 5,349.000 | 5,385.250 | 5,364.750 | 1.002 | 1.001 |
| `histogram_query_skewed` | 9,651.125 | 9,770.750 | 8,947.875 | 9,067.750 | 0.988 | 0.983 |
| `histogram_only_query_skewed` | 9,661.375 | 9,645.875 | 9,062.500 | 9,021.000 | 1.000 | 1.001 |

## C calls

The C entries are unchanged. Both builds include the call overhead.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `histogram_c_add_zero` | 0.469 | 1.053 | 0.488 | 1.053 | 0.444 | 0.444 |
| `histogram_c_increment_zero` | 0.494 | 1.053 | 0.469 | 1.056 | 0.451 | 0.447 |
| `histogram_c_add_ordinary` | 0.471 | 1.053 | 0.467 | 1.056 | 0.446 | 0.442 |
| `histogram_c_increment_ordinary` | 0.610 | 1.052 | 0.495 | 1.106 | 0.607 | 0.449 |
| `histogram_c_add_limit` | 0.522 | 1.050 | 0.497 | 1.055 | 0.472 | 0.446 |
| `histogram_c_increment_limit` | 0.496 | 1.107 | 0.470 | 1.052 | 0.448 | 0.448 |
| `histogram_c_add_mixed` | 0.465 | 1.050 | 1.100 | 1.251 | 0.443 | 0.840 |
| `histogram_c_increment_mixed` | 0.498 | 1.110 | 0.604 | 1.108 | 0.448 | 0.544 |

## Check the generated instructions

Run this probe from the Kasumi root. It compiles the production bin
updates twice, with Rust and Makoto selected at compile time. On the
benchmark host (ARM64, Rust 1.97.1) both assembly files were identical.
Each operation loads the bin, adds the run length or one, stores the
result and returns. Targets and compilers can change these instructions.

```sh
set -eu
mkdir -p target
probe=$(mktemp -d "$PWD/target/bin-arithmetic.XXXXXX")
cat > "$probe/updates.rs" <<'RS'
#![allow(dead_code)]
mod classify {
    pub(super) const MAX_VALUES: usize = 8;
}
#[path = "../../crates/kasumi-query/src/group_counts/histogram.rs"]
mod histogram;

#[unsafe(no_mangle)]
pub fn run(bin: &mut usize, length: usize) {
    histogram::prefix(bin, length);
}
#[unsafe(no_mangle)]
pub fn hit(bin: &mut usize) {
    histogram::hits()(bin);
}
RS
rustc --edition=2024 -O --crate-type=lib --emit=asm "$probe/updates.rs" -o "$probe/rust.s"
rustc --edition=2024 -O --crate-type=lib --emit=asm "$probe/updates.rs" -o "$probe/makoto.s" \
    --cfg 'feature="makoto-counts"'
diff -u "$probe/rust.s" "$probe/makoto.s"
```

## Reproduce the timing comparison

Read the [old](carry-control.txt) and [new](carry-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --carry-compiler control`
or `--carry-compiler current`. Add `--clock wall` for elapsed time. To repeat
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
(cd "$control" && patch -p1) < benchmarks/makoto-port/carry-control.patch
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
            --lib -- --ignored --nocapture --test-threads=1 bench_makoto_histogram) \
            >"target/carry-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --carry-compiler "$version" target/carry-"$version"-[1-7].log
done
```
