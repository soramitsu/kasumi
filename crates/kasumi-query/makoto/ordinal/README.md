# Deferred string ordinals

In a ranked mixed posting scan, [`collect_mixed`](../../src/group_counts/runs.rs)
first transfers pending counts for groups already in the map. This clears
the sampled strings' bins. Missing and null have dedicated slots outside
the string slice. The [Rust binding](../../src/group_counts/runs/ordinal.rs)
then walks at most 64 string counts in dictionary order. With
`makoto-counts` enabled it uses three [Makoto functions](src/ordinal.mkt).

* `nonempty(count)` keeps a string exactly when its remaining count is
  positive. Its original dictionary index identifies both its name and
  its position in a tie.
* `advance(used)` increments the output length below 64 and leaves larger
  inputs unchanged. After storing an index, the binding uses the
  [generated slot](inline.rs) for that valid position. The last valid
  store fills slot 63 and returns length 64.
* `partition(limit, used)` tests whether the first excluded position lies
  inside the populated prefix. At equality the whole prefix stays in
  dictionary order. A smaller limit calls Rust's `select_nth_unstable_by_key`
  and uses the slice before the pivot. The existing
  [priority function](../cost/src/cost.mkt) orders counts and breaks ties.

For example, counts of `[0, 4, 0, 4, 6]` yield ordinals `[1, 3, 4]`.
With a limit of three the collector admits all three. A highest-count
limit of two retains index 4 and either 1 or 3, depending on tie direction.
The final query also ranks groups that were already in the map.

The [Lean proof](../../../../verification/lean/Kasumi/GroupOrdinal.lean)
connects the collected prefix to the positive counts that remain after
clearing. It checks the slot bounds and the strict cutoff. It assumes
the host selection preserves the input elements and ranks the retained
prefix ahead of the rest. [Differential tests](../../src/group_counts/runs/ordinal/selection.rs)
check visit order against the original loop and the winner set against
a full sort. [Complete queries](../../src/group_counts/makoto/ordered_pages/ordinal.rs)
also observe the actual cutoff and compare the response to a document scan.

## Reproduce

Run from the Kasumi root with the [Makoto tools](../README.md#reproduce)
on the path.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --ordinal
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib ordinal
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py --ordinal
python3 -B benchmarks/makoto-port/summarize.py --ordinal-replay
```

Regeneration checks 51 obligations, runs 20 [examples](src/ordinal.spec.mkt),
rejects seven mutations and checks the generated [Rust](inline.rs) and
[C](ordinal.c) byte for byte. The [component report](../../../../benchmarks/makoto-port/ordinal.md)
includes timing and assembly commands.
