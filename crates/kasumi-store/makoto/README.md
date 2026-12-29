# Ordered page decoder

Enable `makoto-pages` on `kasumi-store`, `kasumi-engine` or `kasumi-server`.
Every ordered page read from a store, or resident in memory while an edit
is applied, then has its structure checked by [Makoto](pages/src/page.mkt)
through the generated [C](pages/page.c). The default build uses the Rust
decoder. Tests with the feature run both on the same bytes.

`Page::decode` keeps the size bound, the SHA-256 check, the allocations,
the owned copy and the messages in Rust. The [binding](../src/ordered_pages/makoto.rs)
makes two calls for each page. The reservation between them stays where the
Rust decoder has it, after the header checks and before the entry checks.

| Function | Result |
| --- | --- |
| `header(page, tree, level)` | The entry count, 1 to 128, or a status |
| `entries(page, level, count, bytes, offsets)` | Zero after writing where each entry starts, or a status |

`count` and `bytes` are the totals in the parent's reference. A page is
accepted only with equal totals, so there is nothing else to return.
A status from 200 to 215 names the first failure in the order of the Rust
decoder. The [contract](pages/src/page.spec.mkt) lists the codes. It
fixes the status for every page, and for an accepted page states that

- the first offset is 23 and each entry ends where the next one starts,
- the last entry ends at the end of the page,
- the keys increase strictly in byte order, and
- the reference holds the sums over the entries.

The key comparison is a loop over single bytes. The compiler recognizes
the loop and calls `memcmp` for the bytes that both keys have. This needs the
port's [frozen compiler](../../../docs/makoto-port-compiler-patches/frozen-compiler-v3.txt).
The one that generated the first version of this package would compare one byte
at a time.

## Reproduce

Use the [Makoto toolchain](../../kasumi-query/makoto/README.md#reproduce)
from the Kasumi root. `XDG_CACHE_HOME` gives the toolchain a proof cache of its
own, because trimming a large shared one can take minutes. It must be an absolute
path.

```sh
XDG_CACHE_HOME="$PWD/target/makoto-cache" KAMOTSU_EVIDENCE_CACHE=off \
  python3 -B crates/kasumi-store/makoto/regenerate.py
cargo test --release --locked --offline -p kasumi-store --features makoto-pages --lib ordered_pages
python3 -B verification/lean/check.py
```

All 1,002 obligations pass under `makoto-linear/4`, along with 21 examples.
Regeneration changes the source in 18 places and requires the proof of each
to fail. A 19th control changes a bound in the source and the contract
together, which an example rejects. The script then compares the interpreter
with native code, verifies a local release, repeats the locked build and
compares the C file byte for byte. `--write` replaces the file after the
same checks. The source check of the Lean proof holds digests of the sources
and the C, so an intended change also needs a review there.

The [Lean proof](../../../verification/lean/Kasumi/PageDecode.lean) shows
that both decoders accept the same pages with the same offsets and otherwise
report the same first failure. The [benchmarks](../../../benchmarks/makoto-port/pages.md)
time the decoder alone and in tree reads.
