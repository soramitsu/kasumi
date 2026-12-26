# Packed membership for grouped counts

Enable `makoto-counts` on `kasumi-query`, `kasumi-engine` or `kasumi-server`.
When the [planner](../cost/README.md) chooses packed membership, Kasumi
tries to represent the candidate IDs with a temporary bitset. The
[host](../../src/group_counts/packed.rs) uses the [inline library](inline.rs)
generated from [Makoto](src/packed.mkt). Tests exercise the [C exports](packed.c)
and the original Rust implementation as well.

## Addressing an ID

The host checks that the first and last candidates have the same width
of at least eight bytes. Both extrema of the resident ID set must begin
with the first candidate's prefix up to its last eight bytes. In byte
order this covers the entire interval, including prefixes that end
inside a UTF-8 character. Lookups must come from this resident set.
The host checks the width of each ID before loading its final eight
bytes as a big-endian word.

| Operation | Result |
| --- | --- |
| `compact` | Keep the low four bits of each byte, in order, to form a 32-bit number. |
| `high` | Retain the high four bits of each byte in place. Together with `compact` this identifies the entire suffix. |
| `words` | For ordered endpoints, compute `(last − first) / 64 + 1` with integer division. Return zero for reversed endpoints, more than one word per candidate or more than 131,072 words (1 MiB). |
| `layout` | Require matching high bits at both ends. Return the word count, writing the first compact value and common high bits only on success. |
| `offset` | Reject mismatched high bits with `u64::MAX`. Otherwise subtract the first compact value modulo 2³². The value `u32::MAX` is a valid arithmetic result. |
| `mask` | Select bit `position % 64` within one word. |
| `mark` | Set that bit without changing its neighbors. |
| `member` | Return 1 if that bit is set, otherwise 0. |

Rust checks the word index before every access. Only inserted IDs set
bits, so unused positions in the final word remain clear. A bad candidate
width, shape or index discards the entire set. A bad probe is a miss.
The host charges the vector and iterator before construction and releases
temporary memory on failure. A refused optional reservation allows the
planner to choose another strategy. Cancellation and other errors propagate.

## Reproduce

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --packed
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib packed
python3 -B verification/lean/check.py
```

The [contracts](src/packed.spec.mkt) passed 121 obligations under
`makoto-linear/4` and 34 examples. Regeneration rejects nine mutations,
including changes to each size limit. It verifies the local release,
repeats the locked build and checks both generated files byte for byte.

The [Lean proof](../../../../verification/lean/Kasumi/PackedMembership.lean)
relates the bit operations to individual digits and proves exact suffix
membership after successful inserts, assuming the width and prefix
conditions above. The [source check](../../../../verification/lean/scripts/packed_membership.py)
matches selected Rust, Makoto and generated code to the model. The host
invariants, allocator, compilers, calling convention and complete query
remain outside that proof. The [benchmarks](../../../../benchmarks/makoto-port/README.md#packed-membership)
check both paths against independent bit patterns and document reads
before timing them.
