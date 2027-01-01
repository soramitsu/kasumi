# Shared byte offsets

The `makoto-counts` classifier can use a single word to compare many
IDs with a common prefix. The [binding](../../src/group_counts/classify/offset.rs)
uses five [Makoto functions](src/offset.mkt) to find the longest prefix
it can safely skip. All lengths are in bytes.

| Function | Result |
| --- | --- |
| `reserve(width)` | Leave eight bytes for a word. Return the maximum unsigned value for a shorter ID. The native checked entry returns `None` in that case. |
| `required(shared)` | Require at most the first eight bytes of the initial allowance. |
| `bound(shared, width)` | Cap the current prefix at the length of the next endpoint. |
| `common(a, b)` | Return the number of equal bytes before the first mismatch or the end of either input. |
| `enough(shared, required)` | Accept a prefix at least as long as the original requirement. |

The [classifier](../../src/group_counts/classify.rs) starts with the
minimum candidate and includes the maximum candidate, then both ends
of each nonempty posting. A singleton contributes one endpoint. The
required length stays fixed as the shared prefix shrinks. At exactly
eight bytes the only possible offset and the requirement are both zero,
so the Makoto path can return immediately. A seven-byte minimum cannot
provide a full word and returns no offset.

All IDs between two extrema sharing a byte prefix have that prefix
in lexicographic order. An offset can therefore split a UTF-8 character.
The [key comparisons](../words/README.md) use the
[per-key width checks](../eligibility/README.md).
A suffix of exactly eight bytes can decide the whole order. A prefix
word tie may still require comparing the complete ID. Rust owns the
posting iterators, endpoint extraction, slice bounds and tree searches.

The inline common-prefix scan limits both inputs to the shorter length.
Empty ranges return zero. One byte takes a single comparison. For 2–3,
4–7, 8–16 and 17–32 bytes the first and last words of two, four, eight
and sixteen bytes cover the input, respectively. For 33–48 bytes a third
word at offset 16 fills the gap. The first changed byte in a word is the
trailing zero count of the little-endian XOR divided by eight. On equal
words this gives the full width. Beyond 48 bytes the scan checks the first
sixteen bytes and compares the remaining slices for equality. When they
differ, a separate helper locates the first mismatch in the suffix by
words and scans any tail byte by byte.

The C export first skips equal bytes, up to 32 at a time and then by words.
It returns at the first different byte. Only the tests call it.

The compiler also generates a bounded entry for the same Makoto loop.
Each endpoint check limits both byte slices to the current prefix
and the shorter length. When the slices match, the new bound is known.
Only a mismatch requires a call to locate the first differing byte.
See the [bounded comparison](../../../../benchmarks/makoto-port/short.md)
and [three-word measurements](../../../../benchmarks/makoto-port/matched.md).

## Checks and measurements

The [contracts](src/offset.spec.mkt) include the prefix invariant and
first-mismatch condition. All 81 obligations replayed under
`makoto-linear/4` and 23 examples passed. Regeneration rejects seven
mutations, verifies the release, repeats the locked build and compares
the [C](offset.c) and [Rust](inline.rs) exports byte for byte.
The [Lean audit](../../../../verification/lean/Kasumi/ClassifierOffset.lean)
uses genuine bytewise extrema and the per-key width checks as premises.

The [operation tests](../../src/group_counts/classify/offset/kernels.rs)
exercise full-width arithmetic, unaligned slices, zero bytes and
different endpoint lengths. They check caps on either side of each
mismatch and at the unsigned maximum. The [lookup tests](../../src/group_counts/classify/bin_plans/offset.rs)
check every membership result and all bins against string probes.
The [query tests](../../src/group_counts/intake_queries/offset.rs)
compare complete responses with document walks and exercise budget
and cancellation errors.

With the [Makoto tools](../README.md#reproduce) on the path, run from
the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --offset
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib offset
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py --offset
python3 -B benchmarks/makoto-port/summarize.py --equal
python3 -B benchmarks/makoto-port/summarize.py --medium
```

See the [component timings](../../../../benchmarks/makoto-port/README.md#shared-byte-offsets)
and [matched builds](../../../../benchmarks/makoto-port/offset.md).
