# Best counts and ranked groups

Two kernels for grouped counts that are ordered by the number of documents,
behind the `makoto-topk` feature. Each call does the work of a batch, on
words that hold a count, a unique place and, for `offer`, a slot of the page.
Comparing two words compares the counts and then the places, so no key is read.

| Function | Result |
| --- | --- |
| `offer(heap, offers, slots, scan)` | Offers a batch of counts in scan order to a page of the best ones. `slots` tells the caller which key belongs in which slot. |
| `drain(words, state, budget)` | Continues a heapsort for about `budget` comparisons and returns how many it made, or 0 when the sort is complete. |

`offer` returns 0 when the batch is used up, 1 when no later count can enter the
page, 2 when the page needs more slots, 3 when a count exceeds the documents that
are left, 4 for an invalid state, which it leaves alone, and 5 for a count or place
out of range. After code 2 the caller lends a larger page and calls again with the
same batch.

The [selection](../../src/group_counts/topk.rs) uses `offer` in place of
`whole_lowest` and `top_counts` when the candidates are the whole collection, so that
a posting counts by its length. It walks the dictionary, offers up to 32 counts at
once and passes over those that the page would reject. The [order of
groups](../../src/topk.rs) uses `drain` in place of `cancellation::smallest` when
the first sort key is a document count and equal counts follow the order
of the group keys, in either direction for a single group field. Selective
filters and other sort keys keep the Rust code.

Rust lends both kernels its own buffers through [C](topk.c), because inline Rust
has no form for mutable slices. Limits above 65,536 groups, partitions with more
than 1,048,576 values and collections with 268,435,456 or more matches use
the Rust code as well.

## Cancellation

The Rust code checks for cancellation before every entry and every comparison.
Between two reservations it changes only private values, and a cancelled query
drops them. The kernels therefore count the checks that they
owe, and the caller makes them before the next reservation, error or result.
The flag never becomes clear again, so one check stands for all of them. A walk
owes at most 128 of them, a sort 1,024 and those of one sift.

## Contracts

The [contracts](src/topk.spec.mkt) state for every input, valid or not:

- The page stays a heap, and its slots stay in range and match the notes.
- Each code describes the state that the call leaves behind.
- `drain` makes progress, stays within its budget and one sift, and does not touch
  words that are already in place. It returns 0 only when the sort is complete.

The [Lean proofs](../../../../verification/lean/README.md) cover the results:
`offer` selects the page that the Rust code selects, in the same array order and with
the same checks, and `drain` returns the same groups for every sequence of
budgets. The array order matters because the groups are inserted in it, and the
insertion that exceeds a limit decides which error a query reports.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
XDG_CACHE_HOME="$PWD/target/kamotsu-cache" KAMOTSU_EVIDENCE_CACHE=off \
    python3 -B crates/kasumi-query/makoto/regenerate.py --topk
cargo test --release --locked --offline -p kasumi-query --features makoto-topk --lib topk
cargo test --release --locked --offline -p kasumi-query --features makoto-topk \
    --test topk_cancellation
```

Regeneration checks 767 obligations under `makoto-linear/4` and 20 examples and
rejects 34 mutations. It then verifies the release and the locked rebuild and compares
the C byte for byte.

The [page tests](../../src/group_counts/topk/tests.rs) and the [order
tests](../../src/topk/tests.rs) run both implementations with a token that cancels at
the first check, the second and so on, and with a ledger that refuses each
reservation in turn. Results, errors and the ledger must be the same every time.
They also reach the limits of a packed word and bound what a scan and a sort still do
after a cancellation. A [third test](../../tests/topk_cancellation.rs) cancels queries in the
library as other crates build it, where a run of checks is one read of the flag.
