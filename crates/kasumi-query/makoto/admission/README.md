# Heap admission and capacity growth

With `makoto-counts` enabled, [`Fill::top_counts`](../../src/group_counts.rs)
uses the [admission functions](src/admission.mkt) after counting a posting.
The earlier frontier check can still skip a posting or end the walk.

- `admit(count, used, limit)` returns zero to ignore an empty group, one
  to insert a positive count while there is room or two to compare a
  positive count against the full heap. Smaller priorities win. The
  [strict comparison](../lowest/README.md) rejects later ties in either
  count direction.
- `grow(slots, limit)` doubles the allocation with a minimum of one
  slot and a cap at the page limit. Checking against half the limit
  before multiplication prevents overflow. A limit of zero returns
  zero. The caller grows only on insertion when all slots are occupied.

For example, a page of 13 groups grows through 1, 2, 4, 8 and 13
slots. If only five groups match, allocation stops at eight. Rust
reserves workspace for the next allocation while the previous one is
still live. Rust also owns the heap, keys, iteration, intersection
counts and cancellation checks. The [remaining matches](../remaining/README.md)
package updates the bound before admission.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --admission
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib admission
python3 -B verification/lean/check.py
```

Regeneration checks 64 [native obligations](src/admission.spec.mkt)
and 15 examples, rejects six mutations, verifies the release and locked
rebuild and compares the [inline Rust](inline.rs) and [C](admission.c)
byte for byte. The [Lean proof](../../../../verification/lean/Kasumi/GroupAdmission.lean)
and [source checks](../../../../verification/lean/scripts/group_admission.py)
connect the decisions to Rust and establish the growth bound and ranking
of positive counts that reach admission. The ranking result assumes
successful operations, tie-ordered input and a max-heap exposing the
worst retained entry.

The [scalar tests](../../src/group_counts/admission/kernels.rs) exercise
every pair of sizes through 256 and selected word boundaries. The
[benchmarks](../../../../benchmarks/makoto-port/README.md#heap-admission-and-capacity-growth)
also check eight collectors and eight complete requests, including
one-byte-short workspace refusals at each growth step.
