# Ordered tuple library

The [Makoto library](src/tuple.mkt) implements the ordered keys of Kasumi's
compound directory. Choose a feature on the query, engine or server crate.
Both features work independently of `learned-scan`.

| Feature | Field encoding and range bounds | Byte comparison and seek-row checks |
| --- | --- | --- |
| Default | Rust | Rust |
| `makoto-tuples` | Makoto | Rust |
| `makoto-seek` | Makoto | Makoto |

The last feature implies `makoto-tuples`. The compiler recognizes the complete
comparison loop and length tie-break in Makoto Core. [Inline Rust](inline.rs)
uses native slice order. The [C export](tuple.c) uses fixed-size reads
through 16 bytes and `memcmp` for longer keys. All modes share the
[query and record handling](../../src/ordered_tuple.rs), including exact
numeric normalization, missing-field behavior, the 16-row limit and ID
validation. The on-disk format is unchanged.

## Interface

The [Rust binding](../../src/ordered_tuple/makoto.rs) uses inline code for
bound adjustment, comparison and row checks. The field encoder uses C.
Tests exercise both forms of every inline operation. Rust owns a zero-initialized
720-byte stack buffer per tuple, lends its remaining capacity to each field
and copies the finished prefix into the result. A normal build uses a C11
compiler such as Clang or GCC on a 64-bit target.

| Function | Behavior |
| --- | --- |
| `part` | Write a tag. For number and string payloads, escape each zero as `00 ff` and append `00 01`. Return the byte count on success or zero after filling the remaining space on overflow. |
| `inclusive` | Keep the requested endpoint mode for a complete bound. Exclude the prefix at a truncated lower bound and include it at a truncated upper bound. |
| `compare` | Compare bytes lexicographically. Return 0, 1 or 2 for less, equal or greater. A stored key equal to the prefix of a longer limit sorts before it. The Rust caller resolves that tie. |
| `valid_row` | Check nonempty key length up to 720 bytes, both endpoint modes and strict progress relative to the previous key in either direction. An empty predecessor marks the first row. |
| `valid_step` | Apply the same length and progress checks without bounds. The caller passes only the current and previous keys and the direction. |

Every adjacent pair must be strictly ordered. This puts every interior
key between the two extrema, so only the minimum needs a lower bound and
only the maximum needs an upper bound. A singleton gets both. Descending
order reverses the positions of the extrema. Both implementations check
every key length and ID, and return the original corruption error if any
check fails. See the [window tests](../../src/ordered_tuple/window_tests.rs)
for comparisons with the original per-row algorithm.

For example, a one-field string of 717 nonzero bytes uses exactly 720
bytes with its tag and terminator. A string of 718 nonzero bytes followed
by zero leaves only one byte for the two-byte escape. An insertion keeps
the existing overflow fallback. A seek must use all 720 bytes of that
partial encoding as its bound.

## Reproduce

Use the [development tools](../README.md#reproduce) on the path. From
the Kasumi root, run the following commands.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --tuples
cargo test --release --locked -p kasumi-query --features makoto-tuples --lib ordered_tuple
cargo test --release --locked -p kasumi-query --features makoto-seek --lib ordered_tuple
```

The regeneration script uses a disposable package and fixed copies of
both executables. It checks formatting and requires rejection of a reversed
boundary rule and an incorrect escape byte. It compares the interpreter
and native examples, builds a
local unreviewed release, verifies its Ofuda, repeats the locked build,
checks the public C signatures and compares the emitted code byte for byte.
Use `--tuples --write` for an intentional update and review the resulting
diff. Changing the 720-byte limit requires changing both implementations
and reviewing deployed-format compatibility.

## Evidence and limits

The [specification](src/tuple.spec.mkt) and [escape lemma](src/tuple.proof.mkt)
passed 271 obligations under `makoto-linear/3` and 26 native examples.
The contracts cover output bounds, the leading tag, successful terminators,
escape structure, untouched suffixes, bound inclusivity, equality when
the comparator returns 1, and selected conditions on accepted rows.
The [differential tests](../../src/ordered_tuple/parity.rs) check complete
byte correspondence, truncation, ordering, row membership and record
projection against Rust. Those checks are empirical. Both emitters,
host compilers and the Rust boundary remain trusted at stage S0.

See the [paired component benchmark](../../../../benchmarks/makoto-port/README.md)
for timings and the fixed-buffer control.
