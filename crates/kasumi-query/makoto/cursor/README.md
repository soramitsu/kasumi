# Forward cursor decisions

Enable `makoto-counts` on `kasumi-query`, `kasumi-engine` or `kasumi-server`.
The [classifier](../../src/group_counts/classify.rs) can count an initial
run of candidates in the same group by walking its posting in order.
This avoids repeating a tree search for each ID in the run. The
[binding](../../src/group_counts/classify/cursor.rs) uses [inline Rust](inline.rs)
generated from four [Makoto functions](src/cursor.mkt).

| Function | Decision |
| --- | --- |
| `eligible(total)` | Consider a cursor for at least 64 candidates. |
| `posting(length, total)` | Accept a posting with at most 16 entries per candidate. If multiplying the candidate count by 16 would overflow, every 64-bit length fits. |
| `lookahead(length, total)` | Inspect at most twice the rounded-up average spacing per candidate, or zero for an empty input or spacing above 16. |
| `pair(left, right)` | Consider merging the tails of two disjoint input postings if both have at least 64 candidates. |

For a nonempty admitted posting, `lookahead` computes
`2 × (1 + floor((length − 1) / total))`. Subtracting before the division
avoids overflowing a sum near the largest 64-bit length. For example,
1,024 entries and 64 candidates allow 32 advances. A posting of 1,025
entries for the same candidates fails the size check.

The inline emitter recognizes the bounded quotient and tabulates its
16 possible positive results. The zero guards are retained. A table
index above 15 returns zero. The [matched benchmark](../../../../benchmarks/makoto-port/window.md)
compares this version with the earlier arithmetic on the same inputs.

Rust checks that each hit shares the candidate's ID allocation. On a miss
it leaves the first unverified candidate for ordinary [ID comparisons](../words/README.md).
For a pair, Rust checks the two initial runs separately and merges the
remaining IDs in order. It owns the iterators, checks cancellation and
reserves workspace. If a cursor reservation fails for lack of capacity,
classification can continue with ordinary probes. If the second candidate
iterator cannot fit, the host can classify the two inputs separately.

## Verification and reproduction

Use the [Makoto tools](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --cursor
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib group_counts::classify::cursor
python3 -B verification/lean/check.py
```

The [contracts](src/cursor.spec.mkt) passed 74 obligations under
`makoto-linear/4` and 23 examples. Regeneration rejects eight changes to
thresholds and rounding, verifies the local release, repeats the locked
build and compares the generated Rust and [C](cursor.c) files byte for byte.

The [Lean proof](../../../../verification/lean/Kasumi/ClassifierCursor.lean)
relates the decisions to the Rust formulas. On eligible nonempty postings,
the lookahead equals twice the ceiling of the ratio and lies between
2 and 32. The [source check](../../../../verification/lean/scripts/classifier_cursor.py)
connects the arithmetic to the classifier. The proof assumes the supplied
lengths and leaves ownership, iterator behavior and query execution to
the host.

The [scalar tests](../../src/group_counts/classify/cursor/kernels.rs)
check both generated forms at each spacing boundary and near saturation.
The [run fixtures](../../src/group_counts/classify/cursor_runs.rs) check
the exact consumed prefix, untouched tail and workspace charges. The
[query fixtures](../../src/group_counts/classify/cursor_queries.rs)
compare complete responses with document walks, including repeated
`IN` operands, independently owned IDs and refused reservations.
See the [paired benchmarks](../../../../benchmarks/makoto-port/README.md).
