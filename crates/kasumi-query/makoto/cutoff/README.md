# Grouped-count cost cutoffs

Enable `makoto-counts` on `kasumi-query`, `kasumi-engine` or `kasumi-server`.
The [planner](../../src/group_counts.rs) uses three [Makoto functions](src/cutoff.mkt)
through the [Rust binding](../../src/group_counts/cutoff.rs). The
[cost library](../cost/README.md) supplies the estimates.

| Function | Decision |
| --- | --- |
| `eligible(distinct, matched, universe)` | Consider classifying a scalar `IN` filter if at least two distinct postings together cover at most half the collection. |
| `budget(documents, upper, distinct, values)` | Set the maximum affordable classifier estimate after charging each additional posting for dictionary setup. |
| `step(cost, next, cutoff, total)` | Write the saturated sum of the running cost and the next intersection estimate. Stop only if this sum exceeds the cutoff. |

Rust finds the postings for the filter, ignores missing operands and
counts a repeated posting only once. It checks the candidate cap after
eligibility and before estimating the classifier. Each input posting
after the first costs another `values` steps. The classifier may tie
the cost of reading documents but must beat the ordered upper bound.
The budget is therefore
`min(documents, upper − 1) − (distinct − 1) × values`, with each
subtraction floored at zero. The joint-count check uses one input.
The host supplies 1–8 inputs and 1–8 dictionary values. The public
Makoto entry returns zero outside those bounds.

The [inline emitter](inline.rs) tests both ranges with one comparison
on the bitwise OR of the decremented counts. For a zero count, the
wrapping decrement produces the largest word and fails the test.
The [compiler comparison](../../../../benchmarks/makoto-port/budget.md)
measures this change with the same source and caller.

When the lower and upper estimates straddle a cutoff, Rust reserves an
iterator, starts with the dictionary size and checks cancellation before
each posting. It passes the current cost and each intersection estimate
to `step`. Reaching the cutoff still permits another posting. Even if a
sum overflows, a cutoff of `u64::MAX` admits the saturated cost.

## Verification and reproduction

Use the [Makoto tools](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --cutoff
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib group_counts::cutoff
python3 -B verification/lean/check.py
```

The [contracts](src/cutoff.spec.mkt) passed 72 obligations under
`makoto-linear/4` and 22 examples. Regeneration rejects ten mutations,
verifies the local release, repeats the locked build and compares
[inline Rust](inline.rs) and [C](cutoff.c) byte for byte.

The native contracts cover eligibility, the remaining budget for a
given setup charge, bounds on the public budget, saturation and the
stop decision. The [Lean proof](../../../../verification/lean/Kasumi/GroupCutoff.lean)
also shows that the setup product is at most 56, so the wrapping
multiplication is exact. It proves the complete budget formula and
that stopping early gives the same decision as summing every charge
with saturation. The [source check](../../../../verification/lean/scripts/group_cutoff.py)
links the formulas to the Rust and Makoto routines. These results assume
the supplied counts and charges.

The [scalar checks](../../src/group_counts/cutoff/kernels.rs) cover all
64 valid pairs of input and dictionary sizes and both neighbors of
each cutoff. The [posting walks](../../src/group_counts/cutoff_runs.rs)
check the number of postings visited, workspace limits and cancellation.
The [complete queries](../../src/group_counts/cutoff_queries.rs) compare
the results with document walks. See the [paired benchmarks](../../../../benchmarks/makoto-port/README.md).
