# Search result ordering

Enable `makoto-rank` on `kasumi-query`, `kasumi-engine` or `kasumi-server`.
The [binding](../../src/rank.rs) applies when a query has no explicit field
sort. Tantivy still computes scores. Rust supplies the bits of each `f32`
and uses positive zero for a missing score.

The [Makoto source](src/rank.mkt) reverses the nonnegative half of the
unsigned bit range and leaves the negative half in increasing bit order.
Comparing the resulting keys in ascending order matches descending
`f32::total_cmp`, including signed zeros and NaN payloads. Only a bitwise
tie invokes the ascending byte comparison on UTF-8 document IDs.
The numeric exports use 0 for earlier, 1 for tied and 2 for later. The
inline path can also return Rust's `Ordering` directly for IDs.
With `makoto-counts`, [stored leaf validation](../posting/README.md#stored-leaf-validation)
uses this ID comparison independently of the score comparator.
The [primary directory](../primary/README.md) package imports it as a library.

The release compiler implements the score comparison with a descending
signed integer comparison. It flips the low 31 bits of negative encodings
with a sign mask. The [Lean extraction](../../../../verification/lean/scripts/text_rank.py)
compiles the production comparator both ways with equal IDs. The
[equivalence proof](../../../../verification/lean/Kasumi/TextRank.lean)
checks the two extracted score predicates on all pairs of 32-bit inputs.
ID tie-breaking and the default for absent scores are checked at the
source boundary.

## Reproduce

Use the [Makoto tools](../README.md#reproduce) and run from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --rank
cargo test --release --locked -p kasumi-query --features makoto-rank --lib rank::
```

The [contracts](src/rank.spec.mkt) passed 100 obligations under
`makoto-linear/3` and 16 examples. They specify the score cases and the
complete bytewise ID order. The recursive `order` finds the first
differing byte and otherwise puts a proper prefix first. Regeneration rejects mutations
to the positive score mapping, both byte comparisons and prefix order, verifies the release, repeats the locked
build and checks [inline Rust](inline.rs) and [C](rank.c) byte for byte.
The [differential tests](../../src/rank/parity.rs) check both outputs
against Rust. The [benchmarks](../../../../benchmarks/makoto-port/README.md#search-result-ordering)
include sorting 128 hits and [complete searches](../../src/rank/query_bench.rs)
returning 512 hits with few or many ties. Scoring and text analysis are
outside this port.
