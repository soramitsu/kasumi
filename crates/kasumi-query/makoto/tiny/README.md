# Tiny ID comparisons

The `makoto-counts` [classifier](../../src/group_counts/classify.rs)
checks byte lengths before packing short IDs into a single word.
The [binding](../../src/group_counts/classify/tiny.rs) uses two total
functions from the [Makoto source](src/tiny.mkt) and reuses one from
[word eligibility](../eligibility/README.md).

* `admit(width)` accepts zero through seven bytes. An eight-byte
  candidate in an otherwise short run takes the ordinary string path.
* `exact(width, owner)` lets `TinyId` compare packed words only when
  the candidate and tree key have equal widths. For example, an empty
  ID and a single zero byte both pack to zero. The string comparison
  orders them correctly.
* `fixed(width, owner, expected)` requires both widths to equal
  `expected`. The caller chooses a width from four through seven
  bytes, where the first and last four bytes together cover the whole
  key. If either key has a different width, `FixedTiny` falls back to
  `TinyId`. The two widths can still match each other.

Rust loads the bytes and uses the [word operations](../words/README.md)
to join overlapping chunks and compare words. The
[Lean proof](../../../../verification/lean/Kasumi/ClassifierTiny.lean)
relates both comparison paths and their fallbacks to bytewise ordering.

## Checks and measurements

The [contracts](src/tiny.spec.mkt) discharged all 35 obligations under
`makoto-linear/4`. All 15 examples passed. Regeneration rejects five
mutations, verifies the release, repeats the locked build and checks
the [inline Rust](inline.rs) and [C](tiny.c) files byte for byte.

The [kernel tests](../../src/group_counts/classify/tiny/kernels.rs)
compare each decision against Rust on widths zero through sixteen
and six larger values up to the unsigned limit. The paired benchmark
measures fourteen distributions through each interface. Separate
[classifier](../../src/group_counts/classify/bin_plans/tiny.rs) and
[query](../../src/group_counts/intake_queries/tiny.rs) fixtures check
membership, bin counts and grouped queries.

With the [Makoto tools](../README.md#reproduce) on the path, run from
the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --tiny
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib tiny
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py --tiny
```
