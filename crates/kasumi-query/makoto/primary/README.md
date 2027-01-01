# Primary directory admission and growth

A selected source can lend its document IDs in ascending order. Kasumi reads
this directory in two places with `makoto-counts` enabled.
[`CollectionIndexes::fallback_candidates`](../../src/structured.rs) collects
the IDs of a collection without structured fields into a persistent set.
[`QueryIndexes::indexed_candidate_ids_in`](../../src/lib.rs) copies them into
a vector when the request has no filter. The [binding](../../src/structured/posting/primary.rs)
calls the same [Makoto step](src/primary.mkt) for both.

| Function | Result |
| --- | --- |
| `admit(last, id, count, slots, cap)` | 0 for an ID that does not follow `last`, 1 when `count` IDs already fill the limit, 2 when the buffer needs to grow first and 3 to append. |
| `grow(slots, cap)` | Twice the slots, at least 32 and never more than `cap`. |

`admit` checks the order first, so a repeated or reversed ID is reported as
corruption even when no candidate slot remains. [Stored leaf validation](../posting/README.md#stored-leaf-validation)
checks the limit first. The function ignores `last` when `count` is zero.
The set has no buffer to fill and passes the largest slot count. An
admitted ID always has a smaller count, so the result is never 2.

`grow` starts at 32 slots. With a limit of 100 the vector grows through 32,
64 and 100 slots. It compares the current size with half the limit before
doubling, so the largest unsigned inputs give the saturated result
without overflow. [Heap growth](../admission/README.md) uses the same test. Whenever
`slots < cap` the result is larger than `slots`, so the caller can
subtract the two and always gains room for the ID it admitted.

The package calls `rank::id` for the byte comparison, `posting::resume` and
`posting::visit` for the order and slot tests. Regeneration copies [rank](../rank/README.md) and
[posting](../posting/README.md) beside it under those library names, because
each committed manifest names its package `kasumi`. Running `kamotsu`
directly in this directory cannot resolve the two dependencies.

## Completion and selection

Two decisions reuse `posting::route(upper, lower)`, which returns 1 if the
first flag is set, otherwise 2 if the second is set and otherwise 0.
After the walk, the flags say whether the source had a directory and whether
it lent an ID. The results mean complete, partial and declined. A partial
directory is corruption. A source that declined before the first ID falls
back to the logical row roots or the stored postings.

For the candidate universe, the flags say whether the caller supplied a
restriction and whether logical row roots are installed. The restriction
takes precedence, then the directory and then the collection's own IDs.
`posting::nonempty` accepts that last set as the resident universe.

Rust polls cancellation before each decision and reserves workspace after
it. It also owns the vector, set and strings, evaluates constant filters
without opening the directory and pages through the logical row roots.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --primary
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib primary
```

Regeneration checks 587 obligations under `makoto-linear/4` and 209
examples. The two libraries account for 532 and 194 of them, which leaves
55 obligations and 15 examples in the [primary contracts](src/primary.spec.mkt).
It rejects 18 mutations, including one that checks the limit before the
order. It then verifies the release and locked rebuild and compares the
[inline Rust](inline.rs) and [C](primary.c) byte for byte.

The [scalar tests](../../src/structured/posting/kernels/primary.rs) compare
the inline and C results with Rust at the slot, limit and word boundaries.
The [prepared walks](../../src/structured/posting/primary_walks.rs) stop at
every poll and refuse every new workspace peak. They compare the failure,
peaks and retained bytes with a separate model of the event order. The
[complete queries](../../src/structured/posting/primary_queries.rs) compare
pages and counts with forced scans. See the
[benchmarks](../../../../benchmarks/makoto-port/primary.md).
