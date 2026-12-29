# Per-key word eligibility

A [shared byte offset](../offset/README.md) proves that all IDs in
the inspected intervals agree up to that byte. An ID between the
endpoints can still be shorter than both. The `makoto-counts`
[classifier](../../src/group_counts/classify.rs) therefore checks each
key before using a word to order it.

The [Makoto source](src/eligibility.mkt) exports two total functions.
Both measure lengths in bytes and return one for success and zero
otherwise.

* `exact(width, expected)` tests equality. A suffix word identifies the
  complete ID when the expected width is the shared offset plus eight.
  This sum fits because the offset leaves at least eight bytes in the
  minimum candidate. A suffix comparison also requires the tree key
  to have the same width.
* `fits(width, offset)` accepts at least eight remaining bytes. It first
  checks that the offset is within the key, then subtracts the offset.
  This also handles arbitrary offsets near the unsigned limit. An equal
  pair of prefix words may hide different trailing bytes, so a tie
  still requires the original IDs.

The [binding](../../src/group_counts/classify/eligibility.rs) uses the
[inline exports](inline.rs). Rust loads the words, handles short keys
and retains the ordinary comparison fallback. The
[Lean proof](../../../../verification/lean/Kasumi/ClassifierEligibility.lean)
relates both choices to bytewise ordering under the shared prefix
and interval assumptions.

## Checks and measurements

The [contracts](src/eligibility.spec.mkt) discharged all 34 obligations
under `makoto-linear/4`. All 14 examples passed. Regeneration checks
five rejected mutations, verifies the release, repeats the locked build
and compares both generated files byte for byte.

The [operation tests](../../src/group_counts/classify/eligibility/kernels.rs)
compare the inline and [C](eligibility.c) exports with Rust at the word
boundary and near the unsigned limit. The paired kernel benchmark
measures nine input distributions through each interface. The
[classifier](../../src/group_counts/classify/bin_plans/eligibility.rs)
and [query](../../src/group_counts/intake_queries/eligibility.rs) fixtures
exercise the decisions in membership probes and grouped counts.

With the [Makoto tools](../README.md#reproduce) on the path, run from
the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --eligibility
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib eligibility
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py --eligibility
```

See the [component timings](../../../../benchmarks/makoto-port/README.md#per-key-word-eligibility).

## Short IDs

`ShortId::compare` reuses `exact` to compare the tree key's byte length
with that of a prepared candidate. The [admission check](../cost/README.md)
already restricts candidates to 8–16 bytes. At equal widths the first
and last eight-byte [words](../words/README.md) cover both IDs, including
when they overlap. At different widths the classifier compares the full
strings. For example, eight and nine zero bytes have identical first and
last words, yet the shorter ID sorts first.

The [short ID tests](../../src/group_counts/classify/short.rs) measure
the inline and C width checks and prepared comparisons separately. Both
prepared paths use the same admission and word ordering. The membership
tests also check singletons and candidates outside the admitted range.
Use `python3 -B benchmarks/makoto-port/summarize.py --short` for these
timings and the associated classifier and grouped-query measurements.
