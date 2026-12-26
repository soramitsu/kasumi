# Directory pages

Enable `makoto-directory` on `kasumi-kv`. Every 16 KiB page of the key-value
directory is then validated and searched by [Makoto](directory/src/directory.mkt)
through the generated [C](directory/directory.c). The default build uses the Rust
code. Tests with the feature run both on every call and compare the results.

Rust keeps the length and SHA-256 check, page loads, leases, the cache, the
messages, the `CoreError` values and the loops that load child pages. The
[binding](../src/directory_makoto.rs) lends the caller's buffers and makes one
call per page and operation.

| Function | Result | Caller |
| --- | --- | --- |
| `validate(page, group, ceiling)` | The offsets of the last and of three quartile entries, or a status | `validate_checked_page` |
| `floor(page, sampled, table, row, kind, exclusive)` | The last entry at or before a key, and whether it has that key | `get`, `previous`, `next`, `leaf_after`, `ordinal_after` |
| `nth(page, sampled, index)` | Where an entry starts | `entry_offset` |
| `pick(page, ordinal)` | The child with a rank, and the rank below it | `at_ordinal` |
| `preceding(page, index)` | The entries below the children before one | `ordinal_after` |
| `within(page, sampled, lower, upper)` | Whether the first and last keys fit the parent | `Bounds::check` |

A status from 1 to 15 names the first failure in the order of the Rust
validator. The [contract](directory/src/directory.spec.mkt) lists the codes and
fixes the result of each function for every page, including pages that the
validator refuses. A search that meets such a page answers "damaged". The caller
then runs the Rust code, which names the error. No validated page leads there.

Batched merges, packing, splits and the reverse and range walks still decode
entries in Rust.

Some functions repeat a precondition as a branch that never runs. Release C
keeps a fallback for each byte read that only a contract bounds. With the branch
clang drops it and merges the bytes into one load. This also depends on how a place
is computed: the count of a child is read at an offset from the start of its entry,
because clang loses the bound of `end - 8`.

## Reproduce

Use the [Makoto toolchain](../../kasumi-query/makoto/README.md#reproduce)
from the Kasumi root. The C needs the port's
[frozen compiler](../../../docs/makoto-port-compiler-patches/frozen-compiler-v3.txt),
which recognizes the comparison loops and calls `memcmp`. `XDG_CACHE_HOME` gives
the toolchain a proof cache of its own. It must be an absolute path.

```sh
XDG_CACHE_HOME="$PWD/target/makoto-cache" KAMOTSU_EVIDENCE_CACHE=off \
  python3 -B crates/kasumi-kv/makoto/regenerate.py
cargo test --locked --offline -p kasumi-kv --features makoto-directory
cargo bench --locked --offline -p kasumi-kv --features makoto-directory,test-utils \
  --bench directory -- operations
python3 -B verification/lean/check.py
```

`KASUMI_MAKOTO_PAGES` sets the number of random pages for a longer run of the
differential tests. The benchmark groups are `operations` and `reads`. Part of
a case name after the group selects cases.

All 955 obligations pass under `makoto-linear/4`, along with 20 examples.
Regeneration changes the source in 32 places and requires the proof of each to
fail. A 33rd control changes the source and the contract together, which an
example rejects. The script then compares the interpreter with native code,
verifies a local release, repeats the locked build and compares the C file byte
for byte. `--write` replaces the file after the same checks. The source check of
the Lean proof holds digests of the sources and the C, so an intended change
also needs a review there.

The [Lean proof](../../../verification/lean/Kasumi/DirectoryPage.lean) shows
that both validators accept the same pages with the same offsets and otherwise
report the same first failure, that accepted pages have strictly increasing keys,
and that the searches return what a linear scan returns. The
[benchmarks](../../../benchmarks/makoto-port/kv-directory.md) time the operations
alone and in reads of a directory in memory.
