# String bins and checked counts

The three changes measured **1.000–1.002× Rust** across 14 isolated
query comparisons. A [second set of seven runs](totals-replay.txt)
measured 0.998–1.001×. The differences are too small to establish
a query speedup on this shared host.

| Component | Full suite | Focused repeat |
| --- | ---: | ---: |
| Increment | 0.999–1.000 | 1.000 |
| Checked addition | 1.000 | 0.999–1.000 |
| Alias updates in `add_count` | 1.000–1.004 | 0.999–1.005 |
| Records in `StringBins::record` | 1.000–1.001 | 1.000 |
| Walks, bin increment only | 1.000–1.001 | 1.000–1.001 |
| Walks, mixed additions only | 1.000–1.001 | 0.999–1.000 |
| Walks, seed and run additions only | 0.998–1.001 | 0.996–1.002 |
| Walks, all grouped operations | 0.999–1.040 | 1.000–1.044 |
| Queries, bin increment only | 1.000–1.001 | 1.000 |
| Queries, mixed additions only | 1.000–1.002 | 1.000–1.001 |
| Queries, seed and run additions only | 1.000–1.001 | 0.998–1.000 |
| Queries, all grouped operations | 1.000–1.004 | 0.999–1.003 |

Each cell gives the range of median paired Rust / Makoto thread CPU time
ratios across the cases in that row. Above one favors Makoto. The
[72 individual results](README.md#string-bins-and-checked-counts) give
times per operation in the current build. The [original full suite](before-ordinal.txt)
contains 1,468 cases.
The [previous 1,396](before-totals.txt) predate this change.

The clustered walk measured 1.040× in the full suite and
1.044× in the repeat when switching all grouped operations.
Switching only the seed and run addition gave 0.999×
and 0.996×. The broader comparison also changes
scheduling, sampling and tail counting. It cannot isolate a gain from
the new arithmetic. The complete clustered query with all operations
switched measured 1.004× and 1.003×.

## What changes in each pair

* **Bin increment** changes only the update before the admission
  decision in `StringBins::record`. Known strings, missing fields and
  nulls each own a slot. An unknown value leaves the array untouched.
  The eight sampled IDs are skipped. Every other ID can increment at
  most one slot, so the remaining candidate count bounds the result.
* **Mixed additions** change the checked sum for direct admissions,
  pending counts on existing groups and deferred string winners.
* **Seed and run additions** change the same sum for each admitted
  seed and its confirmed tail in `collect_runs`. This includes the
  fallback in global ID order when the dictionary would cost too much.
* **All grouped operations** selects the existing grouped-count Rust
  reference for the entire request. The narrower switches select the
  reference once per collector or dictionary. All fixtures use the
  same Rust host for borrowing, allocation and error handling.

The [binding](../../crates/kasumi-query/src/group_counts/histogram.rs)
reuses two projections of the [checked histogram source](../../crates/kasumi-query/makoto/histogram/src/histogram.mkt).
A bounded increment uses the low word with a debug carry check.
The checked sum distinguishes an exact maximum from overflow. The
saturating C entry returns the maximum in both cases, so the new
comparisons use the inline entries. Rust uses `+ 1` and `checked_add`.

[Boundary tests](../../crates/kasumi-query/src/group_counts/runs/accumulation.rs)
use a widened sum and exercise failure at every position in eight
aliases. On the first overflow the caller returns `ResourceExhausted`
with `count overflow`. Earlier updates stand. The failing alias and
later aliases keep their original counts. The [Lean proof](../../verification/lean/Kasumi/GroupTotals.lean)
assumes supplied lookup results, bounded visits and successful admission.
It covers the slot counts, direct and pending contributions, consumption
of runs and partial alias updates. Host traversal and the compiled
instructions remain outside the proof.

## Posting walks and queries

[The walk](../../crates/kasumi-query/src/group_counts/runs/totals.rs)
calls the collector before response sorting. It selects 128 of 256
IDs, except for a short fallback with nine of 18. The clustered case
has 16 runs of eight. Plain and alias cases cycle through 16 strings.
The sparse case mixes missing, null and strings. Ranked walks retain
the sampled groups, both special keys and three deferred winners with
opposite tie orders. Plain walks use one alias and the others use three.

[The queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/totals.rs)
use 4,096 indexed resident documents, one or four aliases and four
requests per batch. The mixed cases select 256 IDs. The first eight
seeds alternate missing and null. Each finishes with 11 hits. The high
page returns both and three strings with nine hits. The low page takes
five strings tied at seven in reverse key order. The clustered case
reads 32 seeds. A short query selects 16 IDs from two postings and
skips the bin dictionary. Untimed checks compare the read sequence,
route, results against a document scan and group budget errors.
The larger cases also check cancellation and workspace release.

## Reproduce

The [paired harness](../../crates/kasumi-query/src/paired_bench.rs)
checks results and runs four warmup pairs and 30 measured pairs in
alternating order. Both runs used the same executable on an Apple M2
Ultra running macOS 27.3. Up to three single-threaded processes ran
at once in the [full suite](README.md#reproduce). The focused repeat
ran seven processes in sequence. Wall time includes scheduling delays.

Run from the Kasumi root.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
mkdir -p target
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib -- accumulation totals
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_totals -- --ignored --nocapture --test-threads=1 \
        >"target/totals-$i.log" 2>&1
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --totals target/totals-[1-7].log
python3 -B "$summary" --before-ordinal | grep '^| totals_'
python3 -B "$summary" --totals
python3 -B "$summary" --totals-replay
python3 -B "$summary" --totals-replay --clock wall
python3 -B "$summary" --before-totals
```

With rustc 1.97.1 and LLVM 22.1.6, each standalone Rust symbol aliases
the corresponding Makoto symbol. Increment uses one add. Checked
addition uses an add, compare and conditional set. To inspect both
operations in the actual binding, run the following.

```sh
set -eu
mkdir -p target/totals
cat > target/totals/steps.rs <<'RS'
#![allow(dead_code)]
mod classify { pub(super) const MAX_VALUES: usize = 8; }
#[path = "../../crates/kasumi-query/src/group_counts/histogram.rs"]
mod histogram;

#[unsafe(no_mangle)]
pub fn rust_increment(n: u64) -> u64 { n + 1 }
#[unsafe(no_mangle)]
pub fn makoto_increment(n: u64) -> u64 { histogram::bin_increment(n, false) }
#[unsafe(no_mangle)]
pub fn rust_sum(a: u64, b: u64) -> Option<u64> { a.checked_add(b) }
#[unsafe(no_mangle)]
pub fn makoto_sum(a: u64, b: u64) -> Option<u64> {
    histogram::checked_add_u64(a, b, false)
}
RS
rustc --edition 2024 -O --crate-type lib --emit asm target/totals/steps.rs \
    --cfg 'feature="makoto-counts"' -o target/totals/steps.s
cat target/totals/steps.s
```
