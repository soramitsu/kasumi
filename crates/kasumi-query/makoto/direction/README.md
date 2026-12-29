# Count sort eligibility and tie direction

Makoto's release inline emitter combines the alias check and the
descending-group check into one match on two bytes. The
[compiler benchmark](../../../../benchmarks/makoto-port/tie.md) compares
the two generated forms on identical inputs.

With `makoto-counts`, [`CountRank::from_order`](../../src/group_counts.rs)
uses the [size guard](../cost/README.md) and two
[Makoto functions](src/direction.mkt) to decide whether a limited
request can retain just the best groups. A missing limit, an overall
group bound above the budget or a limit covering every possible group
keeps the ordinary collector.

Rust [resolves JSON pointers](../../src/groups.rs), stores the sort
keys and [walks them](../../src/group_counts/direction.rs). A key has
kind 1 for the group and 2 for a document count alias. Kind 0 marks
the end. The direction flag is 1 for descending and 0 for ascending.

| Decision | Result 0 | Result 1 | Result 2 |
| --- | --- | --- | --- |
| `lead` on the first key | Decline count ranking | Lowest counts first | Highest counts first |
| `tie` on subsequent keys | Continue past a count alias | Ascending group order | Descending group order |

Every count alias counts the same rows. For example, with `rows`
descending, `also` ascending and `region` descending, the largest
counts win and equal counts use descending region order. Another
region sort cannot change the outcome. Without a group sort the
end marker selects ascending order. A leading group key keeps the
ordinary collector even if a count appears later.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --direction
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib direction
python3 -B verification/lean/check.py
```

Regeneration checks 46 [obligations](src/direction.spec.mkt) and
15 examples, rejects six mutations, verifies the release and locked
rebuild and compares [inline Rust](inline.rs) and [C](direction.c)
byte for byte. The [Lean proof](../../../../verification/lean/Kasumi/GroupDirection.lean)
and [source checks](../../../../verification/lean/scripts/group_direction.py)
connect the decisions to the guard and resolved order. They assume
one scalar group key and aliases of the same document count.

The [decision tests](../../src/group_counts/direction/kernels.rs)
check every byte pair, all 55,987 sort lists of length zero through
six over one group and two count aliases, and the guard with different
overall and remaining group bounds. The [benchmarks](../../../../benchmarks/makoto-port/README.md#count-sort-eligibility-and-tie-direction)
also measure eight page collectors and eight complete requests.
