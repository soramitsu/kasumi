# Histogram arithmetic

## Partial histograms and singleton bins

After [accounting for distinct postings](../tally/README.md) and
[checking the match bound](../cutoff/README.md), `classify_in` can
combine up to eight postings. If the two-cursor shortcut supplies a
complete histogram, the classifier returns it directly. Otherwise the
[Rust binding](../../src/group_counts/histogram.rs) calls two
[Makoto functions](src/histogram.mkt) under `makoto-counts`.

* `merge(total, count)` adds one partial count to the running bin.
  Rust visits all eight positions, including unused zero bins.
* `increment(total)` adds one to the first group containing the
  singleton ID. If no group contains it, Rust skips the update.

Both functions saturate at the unsigned 64-bit maximum. On admitted
inputs each partial count is bounded by its posting length, each
distinct posting contributes once, and the combined match count is
at most half the collection. Every addition therefore gives the exact
sum. Rust owns the arrays and posting traversal, group lookup, workspace
and cancellation. The default build retains ordinary Rust additions.

The [Lean proof](../../../../verification/lean/Kasumi/GroupHistogram.lean)
connects the match bound to each bin, cancellation order and the
zero-padded output. It assumes bounded partial histograms and takes the
host's lookup, shortcut and cancellation results as inputs.

## Prefix runs and remaining candidates

Inside the [classifier](../../src/group_counts/classify.rs), `count_prefix`
uses `merge` to add the length of a verified run. Both cursors of a pair
may contribute to the same bin. A refused cursor leaves the whole stream
for ordinary lookup. An error returns before the bin update.

For each unconsumed candidate, `count_remaining` uses `increment` on the
original ordinal of the matching posting. With complete resident coverage,
the last posting in the current order also gets hits by elimination. A miss
without that guarantee leaves every bin unchanged. The [residual binding](../residual/README.md)
uses the checked sum to reject overflowing totals and selects the fallback
slot. Rust handles membership, moves to the front, workspace and cancellation.
Paired tests select the hit increment once per walk.

One candidate set can exceed the direct IN cutoff. Its length bounds
all prefix and tail contributions because each candidate is consumed at
most once. For paired cursors the accepted combined length bounds both
runs and the merged tail together. The [classifier proof](../../../../verification/lean/Kasumi/ClassifierBins.lean)
assumes valid dictionary indices and one lookup observation per remaining
candidate. It checks the bin updates, cancellation and posting order
against exact arithmetic.

## Matched IDs

Two earlier steps in these walks use the same verified `increment`.
[`classify::shared_prefix`](../../src/group_counts/classify.rs) counts
consumed candidates whose owners occur within the cursor's lookahead.
[`runs::matching_tail`](../../src/group_counts/runs.rs) instead counts
consecutive members of the seed's posting by value. The caller accounts
for the seed separately. Both loops check cancellation first and leave
the first unconfirmed candidate in the iterator. Each increment consumes
one candidate, so the count cannot exceed the available IDs.

The binding preserves the `usize` prefix count and the `u64` tail count.
Tests can switch either counter independently before entering the loop.
The [shared-prefix proof](../../../../verification/lean/Kasumi/ClassifierBins.lean)
and [tail proof](../../../../verification/lean/Kasumi/ClassifierShort.lean)
check the counters, stopping positions and cancellation under the
candidate bound. The [paired measurements](../../../../benchmarks/makoto-port/matched.md)
include both scans and the complete queries that use them.

## Grouped run totals

After eight singleton seeds, [`StringBins::record`](../../src/group_counts/runs.rs)
uses `increment` for a known string, missing field or null. Each remaining
candidate can contribute at most once. The new count drives the existing
admission decision. A dictionary miss leaves all 66 counts unchanged.

`collect_runs` and `collect_mixed` use `add_count` for seeds and runs,
direct admissions, pending repetitions and deferred winners. The binding
uses the checked entry for `merge` with two full-width `u64` operands.
An exact sum of `u64::MAX` succeeds. On overflow the caller reports
`ResourceExhausted` and keeps the updates before the failing alias.
That alias and all later ones retain their original counts.

The [Lean proof](../../../../verification/lean/Kasumi/GroupTotals.lean)
assumes supplied slot lookups, bounded visits and successful admissions.
The [paired measurements](../../../../benchmarks/makoto-port/totals.md)
isolate each use in the posting collector and in complete queries.

## Using the carry

The inline emitter also supplies `overflowing_` entries for both functions.
Each returns the low word of the sum and a carry flag. The binding checks
the flag in debug builds. The bounds above let release builds use the low
word alone. The [compiler comparison](../../../../benchmarks/makoto-port/carry.md)
includes an assembly check and timings against the previous saturating
entries. The [posting tally](../tally/README.md) retains saturation because
the admission check follows the tally.

The `checked_` entries return the exact sum as `Some` or `None` on
overflow. The residual coverage fold can therefore stop before reading
another length. The [matched runs](../../../../benchmarks/makoto-port/eligibility.md)
compare this path with converting a carry flag to an optional sum.

## Reproduce

Run from the Kasumi root with the [Makoto tools](../README.md#reproduce)
on the path.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --histogram
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib histogram
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib bin
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib matched
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib -- accumulation totals
python3 -B benchmarks/makoto-port/summarize.py --matched
python3 -B benchmarks/makoto-port/summarize.py --totals
python3 -B verification/lean/check.py
```

Regeneration checks 34 [obligations](src/histogram.spec.mkt), runs 13
examples, rejects five mutations and compares [inline Rust](inline.rs)
and [C](histogram.c) byte for byte. The [benchmarks](../../../../benchmarks/makoto-port/README.md#partial-histogram-merges-and-singleton-increments)
cover both exports, whole arrays, classifier calls and complete queries.
The [cursor cases](../../../../benchmarks/makoto-port/README.md#prefix-and-remaining-candidate-bins)
measure each classifier update separately.
