# Counting distinct IN postings

After [eligibility](../intake/README.md), the [classifier](../../src/group_counts.rs)
checks cancellation, validates each operand and looks up its posting.
It skips missing postings and repeated references. When Rust fills a new
slot, the [binding](../../src/group_counts/tally.rs) updates two counters
using [Makoto](src/tally.mkt) under `makoto-counts`.

| Export | Meaning |
| --- | --- |
| `advance` | Increment the distinct count below eight. Leave a full or out-of-range count unchanged. |
| `accumulate` | Add the posting length, saturating at the maximum unsigned 64-bit value. |

For example, if A and B contain 7 and 89 rows, the operands A, missing,
A, B fill two slots and contribute 96 matches. Eight distinct hits can
fill the array. A ninth operand fails the raw eligibility check before
lookup. The array write bounds the input to `advance` to zero through
seven. The total export also defines all other inputs for independent use.

The compiler also generates a checked `Slot` for this bounded increment.
The binding constructs it immediately after the array write, so the
optimizer can reuse the array bounds check. A successful construction
lets `advance()` return the successor without another comparison.
The [compiler comparison](../../../../benchmarks/makoto-port/slot.md)
times construction inside the original combined update and separately
measures an update with a previously validated slot.

The [cutoff](../cutoff/README.md) runs after the last operand and before
the candidate budget check. A late validation error or cancellation still
takes precedence. Rust retains ownership of the postings and workspace.

## Reproduce

From the Kasumi root with the [Makoto tools](../README.md#reproduce) on
the path, run the following commands.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --tally
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib tally
python3 -B verification/lean/check.py
```

Regeneration replays 41 [obligations](src/tally.spec.mkt), runs 15 examples,
rejects six mutations and checks the [inline Rust](inline.rs) and [C](tally.c)
files byte for byte. The [Lean proof](../../../../verification/lean/Kasumi/GroupIntake.lean)
uses consistent posting identities and 64-bit lengths. It relates the
slot count and saturated sum to the distinct postings in operand order.
The [benchmarks](../../../../benchmarks/makoto-port/README.md#distinct-posting-and-match-counters)
compare individual exports, both updates together, direct classifier
calls and complete requests.
