# Residual posting lookup

The `makoto-counts` feature uses these [functions](src/residual.mkt)
when a classifier cursor leaves candidates for individual lookups.
A residual is the index of the final posting in the **current** search
order. An explicit match or an inferred one moves to the front.
The next candidate can therefore have a different fallback group.

## When a probe can be skipped

The [caller](../../src/group_counts/classify.rs) supplies a collection
size only for resident candidates. The postings of a scalar dictionary
are disjoint subsets of that collection. When their lengths sum to its
size, every resident candidate missing from the first `D - 1` postings
must belong to the final posting. With a single group the probe count
can be zero.

The [binding](../../src/group_counts/classify/residual.rs) skips the fold
and the iterator length query for an absent or zero size. It adds lengths
with the [histogram](../histogram/README.md) checked sum. The first
overflow ends the fold and rejects the shortcut before the limit
calculation. A total of exactly the maximum word remains valid.
Wrapping and saturation could both incorrectly accept an overflow.

* `limit(size, total, values)` returns the number of explicit probes.
  It omits one only for a nonempty dictionary and a positive size equal
  to the exact total. The returned count is then also the fallback slot.
  The native `reduced_` entry returns that slot as `Some(index)` only
  when the count decreases. An unchanged count returns `None`.
* `prefer(present, index, fallback)` selects the index for any nonzero
  flag. The compiler also emits an [optional entry](inline.rs) that
  preserves an absent fallback. When neither position exists the result
  is absent. The same entry selects the probe count from an optional
  residual slot and the dictionary length.

Rust owns the iterators, membership checks, original dictionary
ordinals, swaps, workspace reservations and cancellation. It checks
for an exhausted cursor before looking at posting lengths or endpoints.

## Verification and benchmarks

The [contracts](src/residual.spec.mkt) generated 37 obligations under
`makoto-linear/4`. The 12 examples include negative outcomes for both
functions. Regeneration rejects six source mutations, verifies the
release, repeats the locked build, and compares [C](residual.c) and
[inline Rust](inline.rs) byte for byte.

The [Lean proof](../../../../verification/lean/Kasumi/ClassifierResidual.lean)
relates the checked sum to the mathematical total and establishes
last-slot membership after reorderings. It assumes unique resident IDs,
disjoint resident postings, accurate lengths and membership observations.
The [tests](../../src/group_counts/classify/residual/kernels.rs) cover
all flag bytes, full-width arithmetic and slot choices. [Classifier
fixtures](../../src/group_counts/classify/bin_plans/residual.rs) compare
every bin with an exhaustive probe. [Query fixtures](../../src/group_counts/intake_queries/residual.rs)
check responses against a document walk, including a nonresident source.

With the [Makoto tools](../README.md#reproduce) on the path, run from
the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --residual
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib residual
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py --residual
```

See the [70 measurements](../../../../benchmarks/makoto-port/README.md#residual-lookup)
and the [coverage fold comparison](../../../../benchmarks/makoto-port/eligibility.md).
