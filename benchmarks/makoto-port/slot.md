# Combined posting update with a checked slot

The four standalone updates, including slot validation, measured
**1.180–1.454** in paired Rust / Makoto thread CPU ratios.
The control measured 0.993–1.300. The mixed case moved
from 1.300 to 1.243. Its run ranges crossed parity in both builds.
The earlier deficit did not reproduce consistently. The large variation
between runs makes a speedup hard to establish.

With a previously checked slot the ratios were **1.000–1.001**.
The optimized update then has the same arithmetic as Rust. With only
the tally switched, full classifier calls gave 0.999–1.000
and complete queries 0.998–1.001.

Seven pairs of processes alternated which build ran first on a shared
Apple M2 Ultra. Within each process the [harness](README.md#method-and-limitations)
used four warm-up pairs and 30 measured pairs per case. Times are
median thread CPU nanoseconds per operation. Both builds use the same Rust
reference. The time columns and paired ratios are independent medians.
Scheduling can shift absolute times for both implementations together.
Compare the paired ratios to account for that variation.
Ratios above one favor Makoto. The [full suite](README.md) ran separately.

## What changed

The [source](../../crates/kasumi-query/makoto/tally/src/tally.mkt)
leaves a full count unchanged. The [generated code](../../crates/kasumi-query/makoto/tally/inline.rs)
now also offers a slot with a private index. The inline emitter requires
an unsigned argument, an inclusive comparison against a positive literal,
the unchanged return at or above that bound and an increment by exactly
one otherwise. The total Rust and C entries retain the full domain.

The [binding](../../crates/kasumi-query/src/group_counts/tally.rs) creates
the slot after the indexed write, which has already checked the same
bound. The constructor accepts precisely indices zero through seven.
Its successor fits even for the last slot. The second result remains
a saturating addition of two 64-bit words. The [proof](../../verification/lean/Kasumi/GroupIntake.lean)
relates this transition to the distinct posting count.

The [control patch](slot-control.patch) restores the previous generated
entry, host binding and tests. All 52 shared cases use the same inputs,
batch sizes and Rust references. The new tests also include four prepared
cases interleaved with the original ones. The [standalone test](../../crates/kasumi-query/src/group_counts/tally/kernels.rs)
uses 4,096 triples repeated 32 times. The Rust reference increments
unconditionally, as in the original loop. The Makoto path includes
the constructor and its failure branch in every raw update.

In the arm64 release binary the old loop uses a compare and conditional
increment (`cinc`). The new raw loop checks the bound with `cmp` and
`b.hs` before an ordinary `add`. A validated slot needs only the
`add`, followed by `adds` and `csinv` for saturation. Both prepared
closures share a timing loop in this build. This describes the observed
binary. Inlining and loop layout can change with the build.

## Standalone update

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tally_step_first` | 0.852 | 0.926 | 0.805 | 0.544 | 0.993 | 1.454 |
| `tally_step_last` | 0.823 | 0.920 | 0.790 | 0.545 | 0.993 | 1.180 |
| `tally_step_overflow` | 1.290 | 1.414 | 0.854 | 0.653 | 1.027 | 1.385 |
| `tally_step_mixed` | 0.845 | 0.579 | 0.896 | 0.544 | 1.300 | 1.243 |

The [previous suite](before-histogram.txt) and [replay](slot-replay.txt)
use the same older executable. Run
`python3 -B benchmarks/makoto-port/summarize.py --slot-replay` to inspect it.
The control and current columns below show the ranges across seven
processes in the matched experiment. The final column gives the median
from the new 804-case suite. All entries are Rust / Makoto ratios.

| Operation | Previous | Replay | Replay range | Control range | Current range | Full suite |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tally_step_first` | 0.892 | 1.053 | 0.509–1.423 | 0.725–1.473 | 0.870–1.633 | 1.277 |
| `tally_step_last` | 1.029 | 0.878 | 0.814–1.323 | 0.665–1.441 | 0.975–1.684 | 1.098 |
| `tally_step_overflow` | 0.890 | 1.220 | 0.823–1.776 | 0.820–1.567 | 0.630–1.631 | 1.341 |
| `tally_step_mixed` | 0.985 | 1.027 | 0.816–1.321 | 0.697–1.475 | 0.863–1.667 | 1.095 |

## Update after validation

Both sides receive the same array of slots constructed before timing.
This measures the cost of using an existing slot. It excludes the check
that the raw measurements include.

| Operation | Rust ns | Makoto ns | Paired ratio | Run range | Full suite |
| --- | ---: | ---: | ---: | ---: | ---: |
| `tally_prepared_first` | 0.468 | 0.468 | 1.000 | 0.919–1.002 | 1.001 |
| `tally_prepared_last` | 0.467 | 0.468 | 1.000 | 0.997–1.001 | 0.999 |
| `tally_prepared_overflow` | 0.821 | 0.794 | 1.001 | 0.891–1.047 | 1.000 |
| `tally_prepared_mixed` | 0.468 | 0.468 | 1.000 | 0.942–1.036 | 1.000 |

## Classifier calls

Rows with `tally_only` change just the posting counters. Other rows
switch all grouped-count components. The [fixture descriptions](README.md#counting-distinct-postings-in-the-classifier)
cover the calls and queries.

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tally_plan_missing` | 181.152 | 187.744 | 182.457 | 189.373 | 0.965 | 0.966 |
| `tally_only_plan_missing` | 187.824 | 187.744 | 189.291 | 189.699 | 1.000 | 1.000 |
| `tally_plan_repeated` | 339.518 | 351.156 | 659.504 | 676.270 | 0.975 | 0.974 |
| `tally_only_plan_repeated` | 353.354 | 353.844 | 347.086 | 346.842 | 1.000 | 0.999 |
| `tally_plan_uneven` | 3,417.969 | 3,041.625 | 3,420.562 | 3,092.469 | 1.111 | 1.097 |
| `tally_only_plan_uneven` | 3,069.031 | 3,079.438 | 3,080.750 | 3,072.906 | 1.000 | 1.000 |
| `tally_plan_singleton` | 537.750 | 539.062 | 541.688 | 533.875 | 0.993 | 0.998 |
| `tally_only_plan_singleton` | 533.875 | 531.250 | 527.344 | 528.625 | 1.000 | 1.000 |
| `tally_plan_interleaved` | 1,985.719 | 1,897.125 | 1,953.125 | 1,893.250 | 1.042 | 1.035 |
| `tally_only_plan_interleaved` | 1,886.719 | 1,886.719 | 1,917.969 | 1,912.781 | 1.000 | 1.000 |
| `tally_plan_capacity` | 7,766.906 | 7,089.844 | 7,661.469 | 7,042.969 | 1.083 | 1.078 |
| `tally_only_plan_capacity` | 7,052.062 | 7,065.094 | 7,003.906 | 7,001.312 | 0.999 | 1.000 |
| `tally_plan_late_new` | 4,398.438 | 3,966.156 | 4,360.656 | 3,975.281 | 1.093 | 1.092 |
| `tally_only_plan_late_new` | 3,964.875 | 3,958.344 | 3,946.625 | 3,963.562 | 1.001 | 0.999 |
| `tally_plan_late_error` | 586.750 | 611.816 | 590.414 | 618.977 | 0.957 | 0.954 |
| `tally_only_plan_late_error` | 610.189 | 609.133 | 629.719 | 623.943 | 1.000 | 1.000 |

## Complete queries

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tally_query_pair_small_first` | 15,239.625 | 15,234.375 | 15,015.625 | 15,067.750 | 1.002 | 1.002 |
| `tally_only_query_pair_small_first` | 15,171.875 | 15,166.625 | 15,046.875 | 15,083.375 | 1.000 | 0.998 |
| `tally_query_pair_large_first` | 15,197.875 | 15,171.750 | 15,020.875 | 14,927.000 | 1.001 | 1.005 |
| `tally_only_query_pair_large_first` | 15,072.875 | 15,047.000 | 15,005.125 | 15,010.500 | 1.000 | 1.001 |
| `tally_query_duplicate_missing` | 11,692.750 | 10,890.750 | 11,354.000 | 10,682.375 | 1.072 | 1.066 |
| `tally_only_query_duplicate_missing` | 10,979.250 | 10,932.250 | 10,739.625 | 10,750.000 | 1.000 | 0.999 |
| `tally_query_eight_skewed` | 13,114.625 | 12,333.250 | 12,885.500 | 12,031.250 | 1.069 | 1.068 |
| `tally_only_query_eight_skewed` | 12,323.000 | 12,307.375 | 12,109.375 | 12,130.125 | 1.000 | 1.001 |
| `tally_query_eight_reverse` | 13,135.500 | 12,312.500 | 12,942.625 | 12,177.125 | 1.068 | 1.063 |
| `tally_only_query_eight_reverse` | 12,265.625 | 12,239.750 | 12,161.500 | 12,130.125 | 1.001 | 1.000 |
| `tally_query_singleton_deferred` | 12,333.375 | 12,349.000 | 12,213.625 | 12,182.375 | 1.000 | 0.998 |
| `tally_only_query_singleton_deferred` | 12,322.875 | 12,322.875 | 12,145.875 | 12,125.000 | 1.000 | 1.001 |

## Individual exports

| Operation | Old Rust ns | Old Makoto ns | New Rust ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tally_advance_first` | 0.422 | 0.420 | 0.428 | 0.427 | 1.002 | 1.001 |
| `tally_c_advance_first` | 0.423 | 0.924 | 0.425 | 0.927 | 0.458 | 0.458 |
| `tally_advance_last` | 0.423 | 0.422 | 0.429 | 0.428 | 1.000 | 1.001 |
| `tally_c_advance_last` | 0.422 | 0.923 | 0.422 | 0.924 | 0.457 | 0.457 |
| `tally_advance_full` | 0.422 | 0.421 | 0.422 | 0.422 | 1.000 | 1.000 |
| `tally_c_advance_full` | 0.422 | 0.922 | 0.422 | 0.925 | 0.457 | 0.458 |
| `tally_advance_mixed` | 0.422 | 0.422 | 0.425 | 0.426 | 0.999 | 0.999 |
| `tally_c_advance_mixed` | 0.422 | 0.922 | 0.422 | 0.923 | 0.457 | 0.457 |
| `tally_accumulate_empty` | 0.399 | 0.399 | 0.398 | 0.398 | 1.000 | 1.000 |
| `tally_c_accumulate_empty` | 0.397 | 0.922 | 0.397 | 0.923 | 0.430 | 0.430 |
| `tally_accumulate_ordinary` | 0.412 | 0.408 | 0.397 | 0.397 | 1.000 | 1.001 |
| `tally_c_accumulate_ordinary` | 0.402 | 0.922 | 0.498 | 0.925 | 0.431 | 0.540 |
| `tally_accumulate_limit` | 0.398 | 0.397 | 0.400 | 0.400 | 1.000 | 0.999 |
| `tally_c_accumulate_limit` | 0.397 | 0.923 | 0.410 | 0.923 | 0.429 | 0.445 |
| `tally_accumulate_overflow` | 0.398 | 0.398 | 0.404 | 0.401 | 0.999 | 1.000 |
| `tally_c_accumulate_overflow` | 0.474 | 0.925 | 0.484 | 0.924 | 0.515 | 0.525 |
| `tally_accumulate_saturated` | 0.400 | 0.399 | 0.417 | 0.418 | 1.000 | 1.000 |
| `tally_c_accumulate_saturated` | 0.399 | 0.923 | 0.406 | 0.930 | 0.430 | 0.435 |
| `tally_accumulate_mixed` | 0.398 | 0.397 | 0.401 | 0.401 | 1.001 | 1.000 |
| `tally_c_accumulate_mixed` | 0.397 | 0.922 | 0.397 | 0.923 | 0.430 | 0.430 |

## Check the indexed update

This small caller uses the production binding immediately after an
eight-slot array write. On the benchmark host with Rust 1.97.1, the
two assembly files were identical. Both paths compared the index once
before the store. Neither performed a second slot check. This probe
isolates that call site and leaves out the rest of the classifier.
Compiler versions and targets can change the assembly.

```sh
set -eu
mkdir -p target
probe=$(mktemp -d "$PWD/target/slot-assembly.XXXXXX")
cat > "$probe/update.rs" <<'RS'
mod intake {
    pub const MAX_POSTINGS: usize = 8;
}
#[path = "../../crates/kasumi-query/src/group_counts/tally.rs"]
mod tally;

#[unsafe(no_mangle)]
pub fn update(slots: &mut [u64; 8], index: usize, value: u64,
              total: usize, length: usize) -> (usize, usize) {
    slots[index] = value;
    tally::record(index, total, length)
}
RS
rustc --edition=2024 -O --crate-type=lib --emit=asm "$probe/update.rs" -o "$probe/rust.s"
rustc --edition=2024 -O --crate-type=lib --emit=asm "$probe/update.rs" -o "$probe/slot.s" \
    --cfg 'feature="makoto-counts"'
diff -u "$probe/rust.s" "$probe/slot.s"
```

## Reproduce the timing comparison

Read the [old](slot-control.txt) and [new](slot-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --slot-compiler control`
or `--slot-compiler current`. Add `--clock wall` for elapsed time. To repeat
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
(cd "$control" && patch -p1) < benchmarks/makoto-port/slot-control.patch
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
            --lib -- --ignored --nocapture --test-threads=1 bench_makoto_tally) \
            >"target/slot-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --slot-compiler "$version" target/slot-"$version"-[1-7].log
done
```
