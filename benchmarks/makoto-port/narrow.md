# Narrow subsets in structured range queries

This report uses the [suite before range estimation](before-estimate.txt).
Run `summarize.py --before-estimate` to inspect those results. The
[range estimate report](estimate.md) measures the optimized cutoff.

When a previous filter leaves few IDs, Kasumi can check those
records directly and avoid walking a much larger range of postings.
For 64 documents, seven survivors can take this shortcut. Eight
cannot. The new [Makoto path](../../crates/kasumi-query/makoto/sparse/README.md#narrow-subsets)
preserves this boundary and a second tie rule for posting estimates.

Across 14 resident comparisons switching one decision at a time, Makoto
measured **0.999–1.002× Rust** in the [full suite](before-estimate.txt)
and **0.999–1.003×** in the [focused repeat](narrow-replay.txt).
There is no clear query speedup on this fixture. In both runs the
inline cutoff measured 0.982× on mixed inputs.

Ratios divide Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Ranges show the smallest and largest
case medians. The [92 cases](README.md#narrow-subsets) include 36
scalar comparisons, 34 prepared walks and 22 resident queries.

## Two strict comparisons

[`Structured::candidates`](../../crates/kasumi-query/src/structured.rs)
considers the shortcut only for an indexed range over a different
ID set from the collection root, with record reads allowed.
The [policy](../../crates/kasumi-query/src/structured/sparse.rs)
then applies the following tests in order.

1. Rust compares `remaining.saturating_mul(8)` with the collection
   size. [Makoto](../../crates/kasumi-query/makoto/sparse/src/sparse.mkt)
   compares `remaining` with the collection size divided by eight
   and rounded up. Both implement the strict mathematical inequality
   `8 × remaining < collection`, including when the product would
   overflow a machine word. Eight of 65 passes.
2. Only a successful cutoff requests an estimate. The existing
   `below(remaining, estimate)` selects direct reads when the estimate
   exceeds the survivor count. A tie, a smaller estimate or a missing
   estimate keeps the posting walk. A lookup error propagates before
   any record read.

With `makoto-counts`, Kasumi inlines the generated helpers. The
default build keeps the original Rust expressions. Rust owns the
index, estimate calculation, record access and cancellation in both.
The estimator can return the whole collection size once the running
sum exceeds its budget. In the resident `larger` case, five postings
against a budget of four produce an estimate of 64.

## Component measurements

Each row changes only the indicated decision in the prepared walk
and in the query. Cases which skip the estimate are excluded from
its measurements. The C column measures a separate generated export
per scalar call against inline Rust.

| Full suite | Inline | C export | Prepared walk | Resident count |
| --- | ---: | ---: | ---: | ---: |
| Strict one-eighth cutoff | 0.982–1.095 | 0.527–0.533 | 0.999–1.003 | 0.999–1.002 |
| Estimated posting size | 1.000–1.001 | 0.430–0.456 | 1.000–1.002 | 0.999–1.002 |

| Focused repeat | Inline | C export | Prepared walk | Resident count |
| --- | ---: | ---: | ---: | ---: |
| Strict one-eighth cutoff | 0.982–1.101 | 0.528–0.530 | 0.999–1.009 | 0.999–1.003 |
| Estimated posting size | 0.999–1.000 | 0.430–0.516 | 0.998–1.009 | 0.999–1.001 |

The [scalar cases](../../crates/kasumi-query/src/structured/sparse/kernels.rs)
each use 4,096 inputs repeated 32 times. Eight fixed input pairs
per decision cover zero, equality, values on both sides and large
unsigned counts. A ninth workload mixes the eight pairs. The table
shows CPU nanoseconds per operation on this mix in the full suite,
with ratios from both runs. Times and ratios have separate medians.

| Mixed inputs | Rust ns | Makoto ns | Ratio | Repeat |
| --- | ---: | ---: | ---: | ---: |
| Strict one-eighth cutoff | 0.568 | 0.578 | 0.982 | 0.982 |
| Estimated posting size | 0.399 | 0.399 | 1.001 | 1.000 |

On the focused mix, the cutoff took 0.578 ns against 0.567 ns in
Rust. All seven paired medians favored Rust (0.981–0.995×).
With both inputs zero the ratio varied from 0.981× to 1.105×, so
the upper end of the focused cutoff range was less consistent.
The separate C calls cost considerably more for both operations.
These are throughput measurements with independent inputs.
They include the harness loop and input loads.

The [prepared walks](../../crates/kasumi-query/src/structured/sparse/narrow_walks.rs)
run 16 selections per sample. They check seven, eight and nine
survivors of 64, eight of 65, zero survivors, and ranges containing
zero, six, seven or eight singleton postings against seven survivors.
For IDs 29 through 35, the range below 32 selects the same three IDs
with live records, archived records or a mix. Archived rows supply
the indexed scalar directly. Correctness checks record the attempted
IDs at each cancellation point and verify which failure wins when
a record is missing or its ID is wrong.

## Switching all grouped operations

These comparisons use the Rust controls for all grouped operations
reached by the workload. Other feature choices stay fixed.

| Workload | Full suite | Focused repeat |
| --- | ---: | ---: |
| Prepared walks | 0.998–1.004 | 0.999–1.004 |
| Resident queries | 0.999–1.002 | 1.000–1.002 |

The [resident cases](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/narrow.rs)
time 32 count queries per sample. The table reports CPU nanoseconds
per query. All queries run in memory over 64 indexed documents.
Reads count the records accessed during a count query. Zero means
the query used the postings alone.

| Query | Survivors | Hits | Reads | Rust ns | Makoto ns | Ratio | Repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| below | 7 | 3 | 7 | 4575.5 | 4568.4 | 1.001 | 1.002 |
| eighth | 8 | 4 | 0 | 3619.8 | 3613.3 | 1.002 | 1.002 |
| above | 9 | 5 | 0 | 3970.1 | 3968.1 | 1.001 | 1.001 |
| smaller | 4 | 2 | 0 | 2027.3 | 2035.8 | 0.999 | 1.002 |
| equal | 4 | 2 | 0 | 2200.5 | 2203.8 | 1.001 | 1.001 |
| larger | 4 | 2 | 4 | 2985.0 | 2983.1 | 1.000 | 1.001 |
| all | 4 | 4 | 4 | 3008.5 | 3009.8 | 1.000 | 1.000 |
| miss | 4 | 0 | 4 | 2940.8 | 2943.4 | 0.999 | 1.000 |

The untimed checks compare both counts and complete pages against
a document scan with indexes and learned search disabled.
The `smaller` case negates a three-posting range to keep it after
the four-ID filter. Pages read the matches again to copy the output.
The tests check ID order, exact candidate budgets and a budget one
below the required size. The short budget fails before either
decision or any record read and releases the workspace.

## Verification

The [sparse package](../../crates/kasumi-query/makoto/sparse/README.md#verification)
passed 94 obligations, 40 examples and 13 mutation checks. The
[Lean proof](../../verification/lean/Kasumi/GroupNarrow.lean) covers
both comparisons for unsigned 64-bit inputs and models the lazy
lookup, ordered reads, cancellation and error prefixes.
The [source checks](../../verification/lean/scripts/group_narrow.py)
rejected 49 new mutations. The model assumes the supplied estimate,
record source and field evaluation results. See the
[proof boundary](../../verification/lean/README.md#proof-boundary).

## Reproduce

The Apple M2 Ultra host ran macOS 27.3 and Rust 1.97.1. Each
process discards four warm-up pairs and records 30 pairs with
alternating execution order. Each reported ratio is the median
of seven process medians. Up to four full suites ran concurrently.
Seven focused processes ran sequentially using the same test
executable. Other work shared the host. Thread CPU time reduces
scheduling effects, and both archives retain wall times. The
measurements exclude storage and network traffic.

From the Kasumi root, with the [Makoto tools](../../crates/kasumi-query/makoto/README.md#reproduce)
available, run the following commands. The [suite recipe](README.md#reproduce)
also covers all 2,934 cases.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --sparse
python3 -B verification/lean/check.py
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_narrow -- --ignored --nocapture --test-threads=1 >"target/narrow-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --narrow target/narrow-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --narrow
python3 -B benchmarks/makoto-port/summarize.py --narrow --clock wall
python3 -B benchmarks/makoto-port/summarize.py --narrow-replay
python3 -B benchmarks/makoto-port/summarize.py --before-narrow
```

### ARM64 comparison

On this build, the standalone Rust cutoff used seven instructions
before return. The generated cutoff used five, including a shift and
conditional increment to round up. Each posting comparison used
`cmp` and `cset`. When the estimate was already known, both combined
wrappers used six instructions. The shorter standalone sequence
did not predict a gain on mixed inputs. These wrappers exclude
estimation and index traversal. The recipe composes the two unchanged
helpers to reproduce the original cutoff after the compiler upgrade.

```sh
set -eu
mkdir -p target/narrow-code
cat >target/narrow-code/compare.rs <<'RS'
#[allow(dead_code)]
mod inline {
    include!("../../crates/kasumi-query/makoto/sparse/inline.rs");
}

#[unsafe(no_mangle)]
pub fn rust_cutoff(remaining: usize, collection: usize) -> bool {
    remaining.saturating_mul(8) < collection
}
#[unsafe(no_mangle)]
pub fn makoto_cutoff(remaining: usize, collection: usize) -> bool {
    let limit = inline::makoto_6kasumi_6sparse_cutoff(collection as u64);
    inline::makoto_6kasumi_6sparse_below(remaining as u64, limit) == 1
}
#[unsafe(no_mangle)]
pub fn rust_estimate(remaining: usize, estimate: usize) -> bool {
    estimate > remaining
}
#[unsafe(no_mangle)]
pub fn makoto_estimate(remaining: usize, estimate: usize) -> bool {
    inline::predicate_makoto_6kasumi_6sparse_below(remaining as u64, estimate as u64)
}
#[unsafe(no_mangle)]
pub fn rust_known(remaining: usize, collection: usize, estimate: usize) -> bool {
    rust_cutoff(remaining, collection) && rust_estimate(remaining, estimate)
}
#[unsafe(no_mangle)]
pub fn makoto_known(remaining: usize, collection: usize, estimate: usize) -> bool {
    makoto_cutoff(remaining, collection) && makoto_estimate(remaining, estimate)
}
RS
rustc --edition 2024 -O --crate-type lib --emit asm target/narrow-code/compare.rs \
    -o target/narrow-code/compare.s
cat target/narrow-code/compare.s
```
