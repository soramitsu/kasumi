# Classifier ID comparisons

The `makoto-counts` feature on `kasumi-query`, `kasumi-engine` and
`kasumi-server` enables these [Makoto functions](src/words.mkt) alongside
the [grouped-count planner](../cost/README.md). The [classifier](../../src/group_counts/classify.rs)
constructs an ID probe once and reuses it when searching ordered postings.
The [binding](../../src/group_counts/classify/words.rs) selects the generated
[inline Rust](inline.rs) in feature builds. Paired tests can also select
the original Rust implementation before entering a tree walk.

| Operation | Contract |
| --- | --- |
| `join(first, last)` | Concatenate two unsigned 32-bit words, placing the first in the high half. |
| `word(left, right)` | Return 0 for less, 1 for equal and 2 for greater, using unsigned order. |
| `pair(left, tail, right, end)` | Order the first words, breaking a tie with the final words. Return the same three tags. |

## Why the words preserve order

Rust checks lengths and loads big-endian words. The earliest differing
byte therefore decides the unsigned order. For equal widths of 0–3 bytes,
one zero-extended integer suffices. For 4–7 bytes, `join` packs the first
and last four bytes. For 8–16 bytes, `pair` compares the first and last
eight bytes. The two reads cover the whole key. If the first words tie,
every repeated byte already agrees. Only the remaining bytes can decide
the result.

For `word`, the compiler also exports a native Rust `Ordering`. The
binding calls this entry directly, avoiding the conversion to a byte tag
and back. The tests compare both forms and the C export with byte order.
See the [classifier measurements](../../../../benchmarks/makoto-port/residual.md).

The inline emitter recognizes the two calls to the same integer comparator
in `pair`. It selects the two final words on a first-word tie and the two
first words otherwise, then issues one comparison. This lets the host
compiler use conditional moves even when ties are hard to predict.

The emitter also provides native Rust orderings with optional final
words. For an eight-byte key, the final word repeats the first. The
binding passes `None` and loads the posting word once. For 9–16 bytes
it passes a closure that reads both final words. The entry calls it
once if the first words tie, and otherwise not at all. This saves a
load and adds a branch. The entry that takes the final words as values
keeps the conditional moves. On performance cores the closure was
faster in queries over many selections and slower when one query was
repeated. Length mismatches still compare whole IDs.
The [matched benchmark](../../../../benchmarks/makoto-port/window.md)
checks the scalar comparison, search and complete eight-byte query.

The [offset calculation](../offset/README.md) can skip a prefix shared by the candidate and posting
intervals. This is a byte boundary and can fall inside a UTF-8 character.
For a fixed-width suffix of eight bytes, `word` then decides the entire
comparison. For a longer key, a tie on the next word still requires the
full ID unless the two references share the same string. Width mismatches
on fixed-width comparisons and unavailable words use ordinary string
order. The [forward cursor](../cursor/README.md) can consume a run of
shared owners before these probes begin. Rust retains key ownership,
iterator state, workspace accounting and cancellation.

## Verification and reproduction

Use the [Makoto tools](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --words
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib group_counts::classify::
python3 -B verification/lean/check.py
```

The [contracts](src/words.spec.mkt) passed 49 obligations under
`makoto-linear/4` and 16 examples. Regeneration rejects five mutations
to the shift, equality and ordering rules, verifies the local release,
repeats the locked build and checks both generated files byte for byte.

The [Lean proof](../../../../verification/lean/Kasumi/ClassifierWords.lean)
relates the operations to lexicographic order on arbitrary bytes.
A [source check](../../../../verification/lean/scripts/classifier_words.py)
matches the Makoto functions and Rust key construction and comparison
sites. Correct prefix and width selection, byte loads, order tag decoding
and compiler behavior remain assumptions. Tests compare the [C exports](words.c)
and inline functions with Rust and check complete queries against document
reads. See the [component measurements](../../../../benchmarks/makoto-port/README.md#classifier-id-comparisons).
