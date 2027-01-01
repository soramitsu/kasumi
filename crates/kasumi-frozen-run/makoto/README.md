# Row blocks of frozen runs

Enable `makoto-blocks` on `kasumi-frozen-run`. Its row blocks are then encoded,
decoded, checked and searched by [Makoto](blocks/src/blocks.mkt) through the
generated [C](blocks/blocks.c). The default build uses the Rust code. Unit
tests with the feature run both on every call and compare the results.

Rust keeps the file reads, SHA-256, LZ4 and Zstandard, the directory of a run,
every buffer, the messages and the decision after how many reads a block gets key
heads. The [binding](../src/blocks_makoto.rs) lends the caller's buffers and makes
one call per block and operation.

| Function | Result | Caller |
| --- | --- | --- |
| `encode(rows, out)` | The rows with shared key prefixes left out, or a status | `BlockEncoder::encode` |
| `decode(input, first, last, rows, offsets)` | The complete rows and where each starts, or a status | `RunIndex::index_decoded` |
| `index(bytes, first, last, offsets)` | Where each plain row starts, or a status | `Decoded::index_plain` |
| `heads(bytes, offsets, out)` | The bytes that every key shares, and the next four of every eighth key | `Decoded::build_heads` |
| `find(bytes, offsets, sampled, shared, key)` | Where the row with a key starts | `Decoded::find` |

A status from 1 to 6 names the first failure in the order of the Rust code.
The [contract](blocks/src/blocks.spec.mkt) lists the codes and fixes the result
of each function for every input, damaged ones included. Status 7, damage met by
`heads` or `find`, and buffers of other sizes lead to the Rust code. No block that
passed the decoder does.

After a failed call the buffers of the decoder are empty. The Rust code leaves the
rows before the failure in them. Neither caller reads them then.

The binding reserves the offsets of a block at once, 2 bytes for each 6 bytes of
rows and so at most 10,922 bytes. The Rust code grows the same buffer row by row.
`ReadCache::charged` counts neither buffer.

`encode` and `decode` move 16 bytes at a time where both buffers have room for 64.
Such a move can copy bytes behind the row that nothing has written yet. The
contract does not mention them, and every reported byte is written afterwards.

Some functions repeat a precondition as a branch that never runs, because release C
keeps a fallback for each access that only a contract bounds. Clang drops the
fallback behind such a branch. Where it does not, see the
[findings](../../../docs/makoto-port-compiler-patches/findings-milestone-63/README.md).

## Reproduce

Use the [Makoto toolchain](../../kasumi-query/makoto/README.md#reproduce)
from the Kasumi root. The C needs the port's
[frozen compiler](../../../docs/makoto-port-compiler-patches/frozen-compiler-v3.txt),
which recognizes the comparison loops and calls `memcmp`. `XDG_CACHE_HOME` gives
the toolchain a proof cache of its own. It must be an absolute path.

```sh
XDG_CACHE_HOME="$PWD/target/makoto-cache" KAMOTSU_EVIDENCE_CACHE=off \
  python3 -B crates/kasumi-frozen-run/makoto/regenerate.py
cargo test --locked --offline -p kasumi-frozen-run --features makoto-blocks
cargo bench --locked --offline -p kasumi-frozen-run \
  --features makoto-blocks,test-utils --bench blocks
python3 -B verification/lean/check.py
```

`KASUMI_MAKOTO_BLOCKS` sets the number of random blocks for a longer run of the
differential tests. An argument of the benchmark selects cases by a part of their name.

All 2,144 obligations pass under `makoto-linear/4`, along with 17 examples.
Regeneration changes the source in 41 places and requires the proof of each to
fail. A 42nd control changes the source and the contract together, which an
example rejects. The script then compares the interpreter with native code,
verifies a local release, repeats the locked build and compares the C file byte
for byte. `--write` replaces the file after the same checks. The source check of
the Lean proof holds digests of the sources and the C, so an intended change
also needs a review there.

The [Lean proof](../../../verification/lean/Kasumi/FrozenBlock.lean) shows
that each function returns what the Rust code returns, that decoding an encoded
block gives its rows and offsets back, that the keys of accepted blocks increase
strictly, and that a search finds what a linear scan finds. The
[benchmarks](../../../benchmarks/makoto-port/frozen-blocks.md) time the operations
alone and in reads and writes of complete stores.
