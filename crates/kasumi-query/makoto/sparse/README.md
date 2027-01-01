# Sparse ranges, cardinality estimates and conjunct ordering

[`Structured::sparse_run_postings`](../../src/structured.rs) can count
matches in disjoint scalar postings before building a candidate set.
With `makoto-counts`, the [Rust binding](../../src/structured/sparse.rs)
uses four [Makoto functions](src/sparse.mkt) to decide when to take
this path. The default build uses the original Rust tests.

| Function | Decision |
| --- | --- |
| `cutoff(universe)` | Divide the collection size by eight and add one if there is a remainder. |
| `single(rows, cutoff)` | Admit a single posting with at least two rows and strictly fewer rows than the cutoff. |
| `below(rows, cutoff)` | Continue the walk only while the running total stays below the cutoff. |
| `multiple(values, rows)` | After the whole interval passes, require a nonzero number of values and at least two rows per value on average. |

Eight rows reach the cutoff in a 64-document collection. In a collection
of 65 they clear it. For three values, five rows fail the final test
and six pass. A singleton among the postings is allowed if the average
is high enough. The checks avoid adding seven to the universe and avoid
doubling the number of values. Both calculations could overflow.

After Rust resolves the scalar range, the [shared field check](../posting/README.md)
rejects a dictionary with one entry per ID. Rust reserves iterator workspace,
polls cancellation, accumulates posting lengths, enforces the candidate
cap and retains the first 128 posting references with the resume keys.
On each visited posting, cancellation precedes the cap check and the cap
check precedes fallback. An early decline leaves the ordinary candidate
path responsible for enforcing the cap on the full range.

## Narrow subsets

In [`Structured::candidates`](../../src/structured.rs), the survivors
of a previous conjunct can be cheaper to test directly than to
intersect with a broad range. Rust first checks that index reads are
allowed, the field is indexed, the test is a range and the input
does not share the whole collection's root. Then the
[leaf policy](../../src/structured/sparse.rs) applies two decisions.

1. `narrow(remaining, collection)` checks whether fewer than one eighth
   of the IDs remain. It calls `below(remaining, cutoff(collection))`.
   Rounding the threshold up preserves the strict inequality at every
   size, including sizes where eight times the survivor count overflows.
2. Only after the cutoff passes does Rust request a posting estimate.
   If present, `below(remaining, estimate)` selects direct reads only
   for an estimate strictly larger than the survivor count. Equality
   and a missing estimate keep the posting walk. A lookup failure
   propagates before the first record read.

The direct path evaluates a prepared range on each survivor in ID
order. Archived records supply the indexed scalar without fetching
the original document. [Prepared walks](../../src/structured/sparse/narrow_walks.rs)
check which reads precede cancellation and source errors.
[Resident queries](../../src/group_counts/makoto/ordered_pages/narrow.rs)
compare complete pages and counts with scans. The [benchmark report](../../../../benchmarks/makoto-port/narrow.md)
separates the cutoff, the estimate comparison and the combined path.

The inline emitter recognizes the strict comparison against the
rounded-up quotient and emits `remaining.saturating_mul(8) < collection`.
If the product overflows it cannot be below any representable collection
size. The C export retains the two calls. The [compiler comparison](../../../../benchmarks/makoto-port/estimate.md#strict-one-eighth-cutoff)
uses the two original helpers and the new entry in the same executable.

## Range estimates

[`Structured::estimate`](../../src/structured.rs) bounds the cost
of ordering a conjunction and choosing between direct reads and
postings. Rust validates the bounds and owns the ordered iterator.
The [range policy](../../src/structured/sparse/estimate.rs) applies
four operations to a nonempty interval.

| Operation | Result |
| --- | --- |
| `limit(budget)` | The smaller of the supplied budget and 4,096. |
| [`posting::rows(total, length)`](../posting/src/posting.mkt) | The accumulated row count with unsigned saturation. |
| `stop(total, visited, limit)` | Stop when the new total exceeds the limit or the zero-based posting ordinal reaches it. |
| `broad(universe, total)` | On early exit return the larger of the universe size and the observed count. |

With a budget of four, two postings of lengths one and three fit.
A third posting of length two returns at least six, even if the
current universe has only five IDs. A range with no entries returns
zero. [Scalar tests](../../src/structured/sparse/estimate/kernels.rs)
include synthetic zero-length postings and word limits.
[Prepared walks](../../src/structured/sparse/estimate_walks.rs)
check the first excess prefix. [Resident queries](../../src/group_counts/makoto/ordered_pages/estimate.rs)
compare pages, counts and read order against expected outcomes.
See the [component timings](../../../../benchmarks/makoto-port/estimate.md).

## Cardinality estimates

The [binding](../../src/structured/sparse/card.rs) switches seven
decisions in [`Structured::estimate`](../../src/structured.rs). Each
call site has its own Rust control. Four Makoto functions cover the
seven decisions.

| Operation | When the planner uses it |
| --- | --- |
| [`minimum(a, b)`](src/sparse.mkt) | Combine two known AND estimates, cap a completed OR sum, or cap a resident missing count. |
| [`posting::rows(a, b)`](../posting/src/posting.mkt) | Add a known OR child or one successful IN lookup, saturating on overflow. |
| [`existence(wanted, resident)`](src/sparse.mkt) | Choose the present count (0), a missing posting (1) or subtraction (2) before reading any count. |
| [`posting::minus(a, b)`](../posting/src/posting.mkt) | Subtract the present count from a nonresident universe, flooring at zero. |

An AND skips unknown children. The first known child seeds the
minimum. An OR returns unknown on the first unknown child, even
after its sum has exceeded the universe. Rust still visits fallible
children in order and converts every IN value until an error. Repeated
values count repeatedly. The IN sum and present count have no final cap.

The inline `flags_` entry takes two Booleans. Each represents a nonzero
byte in the original export. Keeping the two tests visible lets the
planner branch on the result before a missing-field lookup.

The [scalar checks](../../src/structured/sparse/card/kernels.rs),
[prepared walks](../../src/structured/sparse/card_walks.rs) and
[resident queries](../../src/group_counts/makoto/ordered_pages/card.rs)
cover these cases. See the [measurements](../../../../benchmarks/makoto-port/card.md).

## Conjunct ordering

The [binding](../../src/structured/sparse/conjunct.rs) connects three
[Makoto operations](src/sparse.mkt) to [`Structured::conjunct_order`](../../src/structured.rs).

| Operation | Planner decision |
| --- | --- |
| `scheduled(range, pass)` | Visit a direct range leaf on the second pass and every other child on the first pass. |
| `minimum(budget, estimate)` | Tighten the budget after each known estimate, including during the second pass. |
| `priority(au, an, ap, bu, bn, bp)` | Order the two triples by unknown flag, size and original position. Return 0 for less, 1 for equal and 2 for greater. |

Rust classifies the nodes, obtains estimates, allocates the vector
and sorts it with the selected comparison. A known maximum sorts
before an unknown. Equal estimates preserve source order regardless
of which pass recorded them. A zero budget still allows later errors.

The inline `flag_order_` entry accepts Boolean flags and returns
`Ordering` directly. It compares the flags for inequality once, then
compares sizes and positions on ties. Its inputs correspond to the
byte values zero and one. The byte export still distinguishes all 256
values. See the [compiler comparison](../../../../benchmarks/makoto-port/stored.md#compiler-changes).

See the [scalar checks](../../src/structured/sparse/conjunct/kernels.rs),
[prepared plans](../../src/structured/sparse/conjunct_walks.rs),
[resident queries](../../src/group_counts/makoto/ordered_pages/conjunct.rs)
and [benchmarks](../../../../benchmarks/makoto-port/conjunct.md).

## Verification

The [contracts](src/sparse.spec.mkt) have 256 obligations and 91 examples.
Regeneration rejects 34 mutations and checks [inline Rust](inline.rs)
and [C](sparse.c) against a verified, locked rebuild. [Lean](../../../../verification/lean/Kasumi/GroupSparse.lean)
relates the generated decisions to Rust and checks prefix bounds,
admission, count accuracy and error order. The walk assumes successful
iterator setup and an ordered sequence of nonempty disjoint postings.
The [source checks](../../../../verification/lean/scripts/group_sparse.py)
tie the model to the planner and both loops.
The [narrow subset proof](../../../../verification/lean/Kasumi/GroupNarrow.lean)
and its [source checks](../../../../verification/lean/scripts/group_narrow.py)
cover both strict comparisons, lookup order and the observed read prefix.
The [estimate proof](../../../../verification/lean/Kasumi/GroupEstimate.lean)
and [source checks](../../../../verification/lean/scripts/group_estimate.py)
cover all 16 combinations of the four implementation choices. For an
eligible narrow range, the estimate selects direct reads exactly when
the loop stops early. The proof assumes the supplied range conversion
outcome and ordered posting lengths.
The [cardinality proof](../../../../verification/lean/Kasumi/GroupCard.lean)
and [source checks](../../../../verification/lean/scripts/group_card.py)
compare results and consumed prefixes for all seven decisions, given
ordered child results, index availability, lookup outcomes and lengths.
They leave the accuracy of index data and child estimates to the caller.
The [conjunct proof](../../../../verification/lean/Kasumi/GroupConjunct.lean)
and [source checks](../../../../verification/lean/scripts/group_conjunct.py)
cover both passes, budgets, first errors and the unique order under
the sorted permutation contract. They assume the child classifications
and fallible estimate functions.

The [scalar tests](../../src/structured/sparse/kernels.rs) use wider
arithmetic near word limits. The [walks](../../src/structured/sparse/walks.rs)
check borrowed identity and page refill. [Resident queries](../../src/group_counts/makoto/ordered_pages/sparse.rs)
compare results with a document scan and observe the actual decision.
See [measurements and reproduction](../../../../benchmarks/makoto-port/sparse.md).

With the [Makoto tools](../README.md#reproduce) on the path, run from
the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --sparse
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib sparse
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib narrow
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib estimate
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib card
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib conjunct
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py --sparse
python3 -B benchmarks/makoto-port/summarize.py --sparse-replay
python3 -B benchmarks/makoto-port/summarize.py --narrow
python3 -B benchmarks/makoto-port/summarize.py --narrow-replay
python3 -B benchmarks/makoto-port/summarize.py --narrow-compiler
python3 -B benchmarks/makoto-port/summarize.py --narrow-estimate-replay
python3 -B benchmarks/makoto-port/summarize.py --estimate
python3 -B benchmarks/makoto-port/summarize.py --estimate-replay
python3 -B benchmarks/makoto-port/summarize.py --card
python3 -B benchmarks/makoto-port/summarize.py --card-replay
python3 -B benchmarks/makoto-port/summarize.py --card-compiler
python3 -B benchmarks/makoto-port/summarize.py --card-conjunct-replay
python3 -B benchmarks/makoto-port/summarize.py --conjunct
python3 -B benchmarks/makoto-port/summarize.py --conjunct-replay
python3 -B benchmarks/makoto-port/summarize.py --flag-compiler before
python3 -B benchmarks/makoto-port/summarize.py --flag-compiler after
```
