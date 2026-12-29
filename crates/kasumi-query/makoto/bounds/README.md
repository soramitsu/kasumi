# Whole-collection count bounds

Enable `makoto-counts` on `kasumi-query`, `kasumi-engine` or `kasumi-server`.
For a scalar group field, each document belongs to one posting, including
the separate missing and null postings. Rust maintains posting membership,
the number of equal pairs and an upper bound on the largest posting. The
[Makoto functions](src/bounds.mkt) use that metadata in two places.

- `pairs(n, high)` counts the unordered pairs of owners in a posting of
  length `n`. It returns the low word and writes the high word. The
  [index](../../src/structured.rs) uses this when installing one complete
  posting. Insertions and deletions still update the total in Rust.
- `whole(rows, values, maximum, hi, lo, upper)` returns a lower bound and
  writes an upper bound on posting lengths. The [ranked collector](../../src/group_counts.rs)
  uses this interval to take a uniform page immediately, look for enough
  winners in a short prefix or scan the dictionary. The [binding](../../src/structured/bounds.rs)
  splits and rejoins wide counts without discarding the high word.

## Why stale maxima work

If there are `D` postings, the other `D − 1` postings together hold at
most `(D − 1) × maximum` rows. Subtracting that from the total with
saturation gives a lower bound. Each real posting contains at least one
row. For an empty index the usual `1..=0` interval is empty.

Deleting rows can leave the recorded maximum too high. Write the total
as `D × q + r`, with `0 ≤ r < D`. The smallest possible number of equal
pairs is `D × q × (q − 1) / 2 + r × q`. Exactly `r` postings have size
`q + 1` and the rest have size `q` whenever the observed total equals
that minimum. For example, 4,096 rows in 128 equal groups give 63,488
pairs. Moving one row to another group gives 63,489, enough to reject
the uniform shortcut even if the recorded maximum is stale.

The inline release emitter omits the zero test in the widened product
`n × (n − 1)`. For zero input the predecessor wraps to the maximum
word, and multiplication by zero still gives zero. The source and C
export retain the test. The [compiler comparison](../../../../benchmarks/makoto-port/product.md)
measures the effect on pair counts, bounds, ranked pages and queries.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --bounds
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib bounds
python3 -B verification/lean/check.py
```

The [native contracts](src/bounds.spec.mkt) cover zero cases, the
subtraction and ceiling helpers, and the form of the returned interval.
Regeneration checks 63 obligations and 17 examples, rejects five source
mutations, verifies the release and locked rebuild, and compares
[inline Rust](inline.rs) and [C](bounds.c) byte for byte.

The [Lean proof](../../../../verification/lean/Kasumi/GroupBounds.lean)
establishes the full pair formula, arithmetic widths, agreement with
Rust and the balanced-partition result. It assumes accurate row and
pair counts, positive posting lengths and a valid upper bound. The
[source checks](../../../../verification/lean/scripts/group_bounds.py)
connect the formulas to these routines. [Differential tests](../../src/structured/bounds/kernels.rs)
enumerate every ordered positive partition of 1 through 16 rows and
check full-width inputs. The [benchmarks](../../../../benchmarks/makoto-port/README.md#whole-collection-count-bounds)
compare arithmetic, page selection and complete requests against Rust.
