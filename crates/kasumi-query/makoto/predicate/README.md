# Flat programs for filters

A filter that is tested against whole documents becomes a flat program, behind the
`makoto-predicate` feature. The program has one instruction for each test. The
nodes `and`, `or` and `not` become jumps, so a run needs no stack.

| Function | Result |
| --- | --- |
| `number(text)` | A word that orders like the number that a plain decimal text denotes, or 0 for other texts. |
| `step(program, count, texts, value, kind, at)` | Tests a value with instruction `at` and follows the jump for the result. |
| `decide(program, count, at, pass)` | Follows the jump for a result that the caller found. |

An instruction has seven words: the kind of test, four operands and a jump for each
result. A jump holds the next instruction and the number of nodes that the filter
enters on the way. The two positions behind the last instruction stand for a match
and a mismatch. Behind the instructions follow the operands of `in` lists, in
ascending order.

| Test | Operands |
| --- | --- |
| Presence | Whether the field must exist |
| Between | The lowest and the highest word |
| Same text | A place among the texts |
| Ordered texts | Two bounds, each absent, included or excluded |
| Listed | A range of words and a range of texts |

Null, booleans and numbers compare as words. Words of one type are adjacent, so an
excluded bound is the next word. A number has a word when it is written without an
exponent, has at most 19 bytes, 16 decimal places and 17 digits. Texts compare
as bytes.

The [binding](../../src/structured/predicate.rs) builds the program from the prepared
filter, reads the fields and calls `step` once for each test. These stay in Rust:

- Planning, with the limits of 256 nodes and 16 levels, and reading documents.
- Membership in an array, and constants without a word or beyond 65,536
  bytes of text in one filter. `decide` takes the result.
- Values without a word, such as `1e40`. `step` returns 0 for them.
- Filters that only test presence, booleans or membership in an array, where the
  Rust code is as fast.
- Filters over too few documents to [repay the
  program](../../../../benchmarks/makoto-port/predicate-program.md#few-documents). One test of a
  number needs 33 of them.
- The scan over a [learned field](../field/README.md).

Rust lends the kernel its slices through [C](predicate.c).

## Cancellation

The Rust code reads the flag at every node, before the field of a test, and
once more in each test. The port reads it at the same points: after a jump once for
each node on the way, then the field, then once for the test. Neither side reserves
memory while it tests a document. The program itself is built before the first
document is read, without a check. It has at most 256 instructions, the listed
values and 64 KiB of texts. These are not charged to the query, unlike the operands that
`Scan::prepare` makes.

## Contracts

The [contracts](src/predicate.spec.mkt) hold for every input, valid or not:

- A result leads to a later instruction or to one of the two ends, so a run ends.
- An invalid program gives 0, and no access leaves the slices.
- `decide` follows the jump that the program has for the result.
- `number` gives negative numbers words below that of zero and others words from it.

The [Lean proofs](../../../../verification/lean/README.md#filter-programs) cover the
results: words order as the numbers do, each test decides as
`PreparedTest::evaluate` does, and a program gives the result of the recursive
evaluation for every number of checks before a cancellation. Fields are not in the model.
The tests show that each check is on the same side of a field as in Rust.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
XDG_CACHE_HOME="$PWD/target/kamotsu-cache" KAMOTSU_EVIDENCE_CACHE=off \
    python3 -B crates/kasumi-query/makoto/regenerate.py --predicate
cargo test --release --locked --offline -p kasumi-query --features makoto-predicate --lib predicate
cargo test --release --locked --offline -p kasumi-query --features makoto-predicate \
    --test predicate_cancellation
```

Regeneration checks 372 obligations under `makoto-linear/4` and 49 examples and
rejects 41 mutations. It then verifies the release and the locked rebuild and compares
the C byte for byte.

The [tests](../../src/structured/predicate/tests.rs) compare random filters and
complete queries with the Rust code. They cancel at the first check, the second and so
on, and refuse each reservation in turn. A [second
test](../../tests/predicate_cancellation.rs) does so with the library as other crates
build it. It also cancels while a document is tested.
