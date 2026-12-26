# Fitted leaves, exceptions and windows

The [learned scan](../../../../docs/learned-scan.md) keeps a small model of
where the values of a numeric field occur in primary ID order. With
`learned-scan` enabled this package updates that model for each document
and searches it for each filter. The [binding](../../src/learned/field.rs) owns
one fixed state of 1,160 bytes per field, with room for 64 leaves and 16
exceptions, and passes it by reference.

| Function | Result |
| --- | --- |
| `fit(field, x, id)` | Adds one pair. Returns the position of its leaf, what happened and the price of a merge. |
| `insert(field, at, x, id)` | The part of `fit` for a value that no leaf holds. |
| `predict(field, lo, hi)` | Smallest interval around the IDs of all leaves that meet the range, or an inverted one if none does. |
| `windows(field, lo, hi, first, last, ids)` | Writes the exception IDs for the range that lie outside `first..=last`. Returns how many there are and how many of them come before that interval. |
| `domain(lower, start, upper, end, lo, hi)` | Closed interval of a range whose ends are absent (0), included (1) or excluded (2). Returns 0 if an excluded end has no neighbor. |
| `allowance(rows, cap, first, last)` | One more than half the width of all IDs, or 0 outside 256 to `cap` rows. |
| `prefer(first, last, limit)` | 1 if the interval is narrower than the limit, which then drops to its width. |

Rust calls `fit`, `predict` and `windows` through [C](field.c), because inline
Rust has no form for the state. `fit` ends in a call to `insert`, which keeps
the larger stack frame of a merge out of the common path. Rust inlines the
[last three](inline.rs).

The caller of the binding lends the buffer for the exception IDs, because
Rust would copy an iterator that owned it. A field without exceptions skips
the call to `windows`. This repeats a consequence of its contract in Rust,
and a [proof](../../../../verification/lean/Kasumi/LearnedField.lean)
(`cursor_eq`) shows that the call would give the same result.

A value belongs to the first leaf that does not end below it. If the leaf
also starts at or below the value, `fit` widens its ID interval. An ID more
than 4,096 and more than four interval widths away becomes an exception
while one of the 16 slots is free. Any other value gets a leaf of its own. When that
makes 65 leaves, the neighbors with the narrowest common ID interval merge,
the first ones when several are equally narrow. `fit` never builds the
sixty-fifth leaf. It compares the prices around the new leaf with those of
the existing neighbors and shifts each array once.

Unused leaves hold the largest value and an empty ID interval. Searches
can therefore read 8 or 64 leaves without looking at the length first.

The planner walks the conjuncts of a filter once. It starts with the limit
from `allowance` and offers each prediction to `prefer`. Lowering the limit
only for a strictly narrower interval keeps the first of the narrowest ones and
applies the half-width rule in the same comparison.

## Contracts

The [contracts](src/field.spec.mkt) describe the complete state after each
action. For a valid state they include:

- Leaves stay disjoint and ordered. Neither length exceeds its capacity.
- The new pair is held by a leaf or recorded as an exception, and so is
  every pair that was held before.
- The merged neighbors are the first ones with the smallest price.
- `predict` returns the exact bounds of the leaves that meet the range,
  so it encloses every ID that `fit` left in them.
- `windows` returns ascending, distinct IDs. They are exactly the matching
  exceptions outside the main interval.

With a length above its capacity `fit` changes nothing and reports action
67, `predict` finds nothing and `windows` returns a count of 17.

Rust finds the fields, parses JSON numbers and document IDs, counts rows,
walks the filter and turns each ID into a key. It must pass a state that
only this package has updated and offer every live document. The
contracts do not cover those steps or the calling convention.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
XDG_CACHE_HOME="$PWD/target/kamotsu-cache" KAMOTSU_EVIDENCE_CACHE=off \
    python3 -B crates/kasumi-query/makoto/regenerate.py --field
cargo test --release --locked --offline -p kasumi-query --features learned-scan --lib learned
```

Regeneration checks 3,049 obligations under `makoto-linear/4` and 33
examples and rejects 38 mutations. It then verifies the release and locked
rebuild and compares the C and inline Rust byte for byte.

The [step tests](../../src/learned/steps.rs) compare the complete state with the
[Rust reference](../../src/learned/reference.rs) after every fit, including
all short sequences at the word boundaries, full fields with tied prices
and full exception lists. The [query tests](../../src/learned/queries.rs)
compare models, plans and results over random documents, filters and
updates, with scans of an index without learning as the oracle.
