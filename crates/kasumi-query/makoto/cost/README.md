# Grouped-count planning and ordering

Enable `makoto-counts` on `kasumi-query`, `kasumi-engine` or `kasumi-server`.
The [binding](../../src/group_counts/makoto.rs) passes 64-bit lengths,
cost estimates and eligibility flags to the [Makoto source](src/cost.mkt).
Makoto chooses between reading documents and counting from postings.
It also selects how to probe a small dictionary of scalar values, when
to defer counting strings and which groups can still enter a ranked page.
The [Rust planner](../../src/group_counts.rs) owns the postings, checks
actual key bytes, reserves memory, executes the plan and handles cancellation.
The [cutoff library](../cutoff/README.md) handles the cost of combining
distinct postings and stopping an ordered cost walk. Once classification
starts, the [cursor library](../cursor/README.md)
decides whether to scan a posting in order and how far to look ahead.

Let `p` be a posting length, `n` the candidate count, `u` the number of
documents and `v` the number of distinct values. Costs saturate at
`u64::MAX`. Products of two 64-bit factors fit a 128-bit intermediate.
The inline emitter recognizes the exact saturation checks and generates
`saturating_add` and `saturating_mul`. It chooses among three costs with
two strict comparisons, preserving the first strategy on ties. The host
inlines conversion of the returned tags to Rust enums.
For `documents`, a bit width of at most 64 plus 32 always fits in a
64-bit word. Multiplying that value by zero yields zero. The inline
compiler proves these bounds on the zero-count path and removes the
redundant branch.

| Function | Decision |
| --- | --- |
| `width(x)` | Count significant bits, with zero width for zero. |
| `intersection` | Return the cheapest of probing the posting IDs at cost `p × width(n)`, probing the candidate IDs at `n × width(p)`, or merging at `p + n`. Break ties in that order and write out the cost. |
| `documents` | Charge `n × (width(u) + 32)` for reading candidates. |
| `hash_steps` | Charge `v + 4 × (n + u)` for the hash plan. |
| `packed` | Require 3–256 values, at least 1,024 candidates and at least one candidate per eight documents on average. |
| `ordered` | Bound the cost by `v + min(u × width(n), u + v × n)`. |
| `lower` | Bound the cost from below by `v + max(v × width(n), min(n, u))`. |
| `route` | Use posting lengths for the whole collection. Otherwise handle empty candidates, try an eligible packed set, consider selective strategies or compare ordered work against document reads. |
| `alternative` | Prefer classification when it fits the document budget and strictly beats the ordered upper bound. Request a key shape check if discounting probes would make it fit. Otherwise compare ordered work against a hash set if affordable, or against document reads. |
| `decision` | Prefer ordered work on a tie. Choose the alternative if the lower bound exceeds the cutoff. If the bounds straddle the cutoff, request a walk of posting lengths. |
| `classification` | For 1–8 values with `v ≤ u` and `n ≤ u`, estimate `v + n × ceil((v + 1) × width(ceil(u / v)) / 2)`. Zero means ineligible. |
| `allowance` | For an `IN` filter, compare the estimate with the budget left after charging extra postings. Inspect endpoints only if halving the probe charge would change the result. |
| `endpoint` | Reject a different width. Equal-width IDs up to 16 bytes qualify directly. Longer IDs need the same prefix up to the final eight bytes. |
| `lookup` | Select a one-word probe below eight bytes. Specialize widths 4–7 when both endpoint lengths match. With wider keys and at least 64 candidates, inspect the posting extrema for a shared prefix. Otherwise try the short-key probe. |
| `short_key` | Allow the two overlapping word loads only for 8–16 bytes. Check each candidate independently. |

The host feeds the cost of the walk back to `decision`. It stops at the first
prefix over budget. The separate [packed membership library](../packed/README.md)
checks the suffix shape and sizes the bitset when `route` selects it.
A packed set that fails its shape or workspace check
returns to `route` with packed membership disabled. A refused hash reservation
triggers another ordered comparison at the document budget. A cancellation
or a workspace error other than capacity exhaustion still aborts the query.

The [classifier](../../src/group_counts/classify.rs) distinguishes the
endpoint discount used in the estimate from the checks needed for an
actual lookup. Skipping a shared byte prefix requires checking both ends
of every nonempty posting and the candidate interval. Keys can still
have different lengths inside that interval. The host checks each key
before loading words. The [word library](../words/README.md) compares the
loaded integers. The host uses the original string order on a width
mismatch or an unresolved prefix tie. Only for a complete resident
partition can misses in the first `v − 1` postings imply a hit in the last.

## Ordered runs and count-ranked pages

After eight seeds without a run of repeated values, the
[run collector](../../src/group_counts/runs.rs) resumes in document ID order.
It skips the seeds and may count the remaining strings in a fixed array.
The host borrows the sorted string names, checks each lookup and sends
unknown strings to ordinary group admission. Missing and null have
separate slots, 64 and 65.

| Function | Decision |
| --- | --- |
| `bins` | Require a string field, at most 64 dictionary entries and at least eight remaining IDs. Require at least one remaining ID per entry, or half as many rounded up when ranking. |
| `record` | After the increment, defer all occurrences of known strings when ranking. Otherwise admit the first occurrence into the map and defer only repeats. |
| `pending` | Add all deferred occurrences to an existing group, subtracting one only if the first was already admitted. A sampled key with zero later hits contributes zero. |
| `priority` | Order by count and then by the string's dictionary ordinal. Complement each independently for descending order. |
| `count_key` | Map the count to a smaller-is-better heap key. Applying the same transformation again recovers the count. |
| `rankable` | Permit pruning only if the group bound fits the budget and the limit is below the number of possible winners. A mixed run uses the full candidate count as its budget bound, including sampled and unknown keys. [Sort directions](../direction/README.md) determine whether the order permits ranking. |
| `frontier` | Once the heap is full, stop if no unseen count can win. For largest counts, skip a posting no longer than the cutoff. For smallest counts, stop at a cutoff of one. |
| `prefix` | For equal whole-collection count bounds, take the first page in tie order. Otherwise inspect up to `min(v / 32, 64)` postings for the best possible count, skipping the probe if it cannot fill the page. |

The [host](../../src/group_counts.rs) walks postings in tie order, so
later equal counts cannot displace a winner. It verifies each proposed
prefix against actual posting lengths, maintains the heap, charges
allocations and handles cancellation. The contracts describe the decisions
on the supplied counts. They rely on the host for disjoint postings,
valid dictionary ordinals, count bounds and the order of traversal.

## Reproduce

Use the [Makoto tools](../README.md#reproduce) and run from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --counts
cargo test --release --locked -p kasumi-query --features makoto-counts --lib group_counts::
```

The [contracts](src/cost.spec.mkt) passed 390 obligations under
`makoto-linear/4` and 101 examples. They cover the routing rules for the
supplied estimates, cost bounds, classification eligibility, width
decisions and saturating addition. The [differential tests](../../src/group_counts/makoto/tests.rs)
check the full cost formulas and strategy choices against Rust around
powers of two, ties, density thresholds and overflow. They also check
exactly when the original classifier inspects key shapes. Regeneration
rejects 16 mutations to thresholds, ties, count updates and width checks, verifies
the local release, repeats the locked build and checks [inline Rust](inline.rs)
and [C](cost.c) byte for byte.

The [benchmarks](../../../../benchmarks/makoto-port/README.md#grouped-count-planning)
time all 23 functions separately from posting traversal. They also measure
one lookup and a complete classification across six ID shapes. Thirteen
[indexed queries](../../src/group_counts/makoto/query_bench.rs) also
compare complete responses against a forced document walk. They cover
ordered intersections, packed sets, direct document reads, classification,
hash membership and a refused hash allocation. Two `IN` requests use
disjoint postings with a repeated operand and exercise both outcomes of
the endpoint check. The selective cases check stable ties across missing,
null and string keys as well as cancellation.

The [ordering tests](../../src/group_counts/makoto/ordering.rs) compare
both generated forms with Rust, including maximum counts, every byte
ordinal and each probe size through the cap. They compare partial
selection with a full sort. Nine [run queries](../../src/group_counts/makoto/ordered_pages.rs)
and six [ranked queries](../../src/group_counts/makoto/heap_pages.rs)
compare results and errors with document walks. They cover group limits,
both tie directions, absent and null fields, a string outside the dictionary,
selective posting cutoffs and whole-collection prefix probes.
