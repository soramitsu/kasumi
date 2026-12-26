# Joint count table

An index keeps how many documents have each pair of a filter value and a group
value, for two of its fields. Behind the `makoto-joint` feature, Makoto owns these counts, the
totals of rows and classes and the order of the classes, and adds up what a filter
selects. The table has at most 64 rows and 8 classes. A row has nine words: a count for each class
and their total. Rows lie in the order of their keys. A class keeps its place when others come and
go. `ranks` lists the classes in use in the order of their keys, and 8 behind them.

| Function | Result |
| --- | --- |
| `rebuild(before, after, changes)` | Whether a batch is large enough to build a new table. |
| `load(counts, table)` | Copies the counts of a new table and adds the total of each row. |
| `place(totals, known)` | The place for a class with a new key: a new one, or the first without documents. |
| `open(table, row)`, `close(table, row)` | Makes room for a row, or closes the gap of an empty one. |
| `add(table, totals, ranks, row, class, rank)` | Counts a document. A class that had none takes its rank. |
| `remove(table, totals, ranks, row, class)` | Takes a document out and says whether its class or row is empty now. |
| `shift(table, totals, row, from, to)` | Moves a document to another class of its row if the classes in use stay. |
| `others(mask, size)` | The rows or classes that a mask leaves out. |
| `highest(mask)` | The row that a mask selects, or 64. |
| `fold_row(mask, c0, .., c8, s0, .., s8)` | Adds the nine words of a row to nine sums and takes the row from the mask. |
| `settle(sums, ranks, used, bins)` | Puts the sums of the classes in the order of their keys and returns the total. |
| `fold_class(table, totals, mask, bins, matched)` | Adds the counts of one class to all rows and takes the class from the mask. |

`rebuild`, `others`, `highest` and `fold_row` are inline Rust. Nine sums stay in registers between
two checks this way. A C function would store and load them for each row. The others are called through
[C](joint.c). `fold_class` reads the table as a slice of rows. For that type the C compiler
removes the bounds checks and adds counts in pairs. The functions that change the
table read it as one slice of words, for which their contracts could be proved.

The [binding](../../src/joint_counts/makoto.rs) keeps the keys, finds the row and the class of
a document, and reads the cancellation flag. These stay in Rust:

- The choice of the two fields and the join by ID that counts a new table.
- Keys, their comparison and their limit of 128 bytes.
- The filter: its form, its operands and the mask that they give.
- The limits on candidates, which follow the sums.

## Cancellation

The Rust code reads the flag before each operand of a filter and before each selected row or
class. The port reads it at the same points, once for each call of `fold_row` or
`fold_class`. Rust takes the lowest row first and the port the highest one. The
sums and the number of checks are the same. Neither side reserves memory for the
table or for a sum.

## Contracts

The [contracts](src/joint.spec.mkt) state every word that a function writes, and that it
leaves the others alone. They hold for every input. A call for a row, a class or
a rank that does not exist has no effect and says so in its result. Sums wrap at 2^64,
which no count of documents reaches.

The [Lean proofs](../../../../verification/lean/README.md#joint-count-tables) show from these
contracts that the table holds the counts of the Rust table after each change, that
each total is the sum of its cells, and that a filter gets the bins and the sum
that Rust gives it for every number of checks before a cancellation.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
XDG_CACHE_HOME="$PWD/target/kamotsu-cache" KAMOTSU_EVIDENCE_CACHE=off \
    python3 -B crates/kasumi-query/makoto/regenerate.py --joint
cargo test --release --locked --offline -p kasumi-query --features makoto-joint --lib joint
cargo test --release --locked --offline -p kasumi-query --features makoto-joint \
    --test joint_table --test joint_calls
```

Regeneration checks 954 obligations under `makoto-linear/4` and 77 examples and
rejects 62 mutations. It then verifies the release and the locked rebuild and compares
the C and the inline Rust byte for byte.

The [unit tests](../../src/joint_counts/makoto/tests.rs) apply random changes to both forms
and compare all words, a new table and a count of the documents, with a cancellation at each check.
[One library test](../../tests/joint_table.rs) expects the reservations of the
Rust code with and without the feature. [The other](../../tests/joint_calls.rs) defines
the C functions itself and fails if a build does not call them.

[Measurements](../../../../benchmarks/makoto-port/joint-table.md).
