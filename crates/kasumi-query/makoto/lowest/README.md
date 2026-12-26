# Lowest-count heap decisions

When a [prefix probe](../winner/README.md) cannot settle a whole-collection
page ordered by ascending count, [`Fill::whole_lowest`](../../src/group_counts.rs)
keeps the lowest counts in a max-heap. With `makoto-counts` enabled,
the [Makoto predicates](src/lowest.mkt) make two decisions per iteration.

- `stop(cutoff)` returns one when the largest retained count is one.
  All postings are nonempty, so a later count can at best tie. Rust
  checks this before checking cancellation or reading the posting length.
- `replace(count, cutoff)` returns one only for a strictly smaller
  count. Equal counts lose because Rust visits entries in the requested
  tie order. Rust replaces the root, reads the new cutoff and continues.

The [Rust binding](../../src/group_counts/lowest.rs) uses the generated
Boolean predicates. The byte-returning functions remain available.
The [matched comparison](../../../../benchmarks/makoto-port/predicate.md)
checks both implementations on the same pages. [Heap admission](../admission/README.md)
also uses the strict replacement predicate on priorities.
The heap, borrowed keys, workspace reservations,
cancellation and final group admission stay in Rust.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --lowest
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib lowest
python3 -B verification/lean/check.py
```

Regeneration checks 28 [native obligations](src/lowest.spec.mkt) and
12 examples, rejects five source mutations, verifies the release and
locked rebuild and compares [inline Rust](inline.rs) and [C](lowest.c)
byte for byte. The [Lean proof](../../../../verification/lean/Kasumi/GroupLowest.lean)
and [source checks](../../../../verification/lean/scripts/group_lowest.py)
cover the decisions and page ranking. They assume a nonempty page,
positive counts in tie order and a heap that preserves entries and
exposes its worst retained entry.

The [scalar tests](../../src/group_counts/lowest/kernels.rs) compare
both exports with Rust through 256 and at word boundaries. The
[benchmarks](../../../../benchmarks/makoto-port/README.md#lowest-count-heap-decisions)
also compare eight pages and eight complete queries with ties, repeated
replacements and early or late singleton postings.
