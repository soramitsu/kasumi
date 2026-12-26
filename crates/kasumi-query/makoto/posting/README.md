# Posting selection, page refills and range counts

[`Structured::group_postings`](../../src/structured.rs) tries to recover
the filter's value order after the resident executor has found the
candidate IDs. The [binding](../../src/structured/posting.rs) first calls three
[Makoto functions](src/posting.mkt) in order with `makoto-counts` enabled.
The default build uses Rust.

| Function | Condition for continuing |
| --- | --- |
| `bounded(matches, universe)` | At least two matches and at most half the collection, rounded down. |
| `repeated(entries, universe)` | Dictionary size differs from the number of collection IDs. |
| `scalar(kind)` | The field holds strings, numbers, booleans or decimals. |

For 65 IDs, 32 matches pass and 33 fail. Dividing the collection size
before comparing avoids overflow. A dictionary with exactly one entry
per ID cannot contain a repeated scalar value when postings are nonempty
and disjoint. The [sparse path](../sparse/README.md) uses the same test
before reserving workspace. It already requires a scalar range.

Array postings can overlap and the dictionary can exceed the collection
size. The dictionary check preserves the original inequality even then.
The last check excludes both string and number arrays. An exhaustive
Rust match assigns tags 0 through 5 to the six field kinds. The source
rejects every byte tag above 3.

## Coverage

For an equality filter, a missing key returns no posting. Otherwise
`covers(rows, matches)` accepts only a posting with exactly as many
IDs as the filter matched. The same function checks the total length
of a completed range. Counts suffice here because the selected scalar
postings are disjoint and their IDs belong to the candidate set.

During a range walk, Rust checks cancellation, skips missing and null
keys and counts the next posting. Makoto's `too_many(count, matches)`
stops the walk before saving that posting if `count > matches / 2`.
The division keeps the comparison in range even at the largest unsigned
input. With 257 matches, posting 129 stops the walk. With 258 matches,
it can become the first posting on the next page. A failed length or
count check discards the entire selection. Rust manages the index,
workspace, page and resume keys.

## Page refills

The ordinary and sparse range paths retain the first 128 postings.
When more remain, [`PostingPage::refill`](../../src/structured.rs)
opens the dictionary strictly after the previous page and stops at
the inclusive last selected key. Rust bounds each read to the stack
array and keeps the borrowed postings and keys alive.

Makoto's `full(slot, capacity)` identifies the last zero-based slot.
It rejects out-of-range slots before adding one, including the largest
unsigned input. Only a full page needs to compare its final key with
the upper bound. Rust passes the native ordering to the inline
function. The byte export accepts 0, 1 or 2 for less, equal or greater.
Makoto's `resume(order)` retains a continuation only for less.
With exactly 256 postings the second page ends at the upper
bound. With 257 it saves the key of posting 256 and the next refill
returns posting 257 once.

The generated `Slot::new` rejects the maximum word, whose successor
would overflow. Every other slot can be reused with arbitrary capacities
through `slot.precedes(capacity)`. The [binding](../../src/structured/posting.rs)
constructs the slot in the bounded walk. The [benchmarks](../../../../benchmarks/makoto-port/probe.md#compiler-comparison)
also time construction on arbitrary input and reuse of a checked slot.
For independent pairs, `Slot::check` tests each raw index and capacity.
The portable path uses saturating subtraction starting at four pairs.
On little-endian AArch64 with NEON, the two- and four-pair helpers
compare two 64-bit lanes at once. They gather the high bytes of the
comparison masks in input order and shift each byte right by seven.
The [compiler comparison](../../../../benchmarks/makoto-port/boolean.md#fresh-slot-validation)
includes both Rust baselines. No pair depends on a
previous validation. The [fresh slot tests](../../src/structured/posting/kernels/fresh.rs)
include the largest unsigned slot paired with zero.

## Range intersections

[`Structured::intersect_range_posting`](../../src/structured.rs)
charges every candidate in the first range before checking the second
key. If `nonempty(matches)` is false the result is already empty.
Otherwise Rust looks up the equality, array membership or missing-field
posting. An absent posting gives an empty result.

`smaller(other, matches)` returns true when the second posting has
at most as many IDs as the range. That case falls back so the other
posting can supply its own ID references. Only a larger posting reaches
the [intersection cost comparison](../cost/src/cost.mkt). A cheaper
merge also selects fallback. Otherwise Rust probes membership with
each range ID, preserving the range's owners and cancellation checks.

## Scalar range accounting

[`ScalarRange::visit` and `ScalarRange::cardinality`](../../src/structured.rs)
charge visits and IDs separately. Each value first polls cancellation.
When a visit cap is present, `visit(visited, cap)` admits a posting only
if its zero-based ordinal is below the cap. This is equivalent to
`visited + 1 <= cap` in natural numbers. A subset can inspect more
values than its budget because only surviving IDs count.

For cardinality, `rows` adds the posting length and `values` increments
the value count before `over` checks the inclusive row cap. Disjoint,
nonempty scalar postings keep both counters within the collection size.
The inline path uses the generated sum and checks the carry in debug
builds. The public word exports saturate on inputs outside this domain.

## Batched row counts

[`ScalarRange::row_count`](../../src/structured.rs) uses `batch` for the
32-key loop, `rows` for each posting length and `over` after each full
batch and on exhaustion. Rust checks cancellation before testing the
budget. A full batch can trigger one complementary probe. The `route`
export picks the low end for an unbounded upper bound, the high end
for a lower bound excluding null, or no probe. The low end takes
precedence when both apply.

In `excluded_tail`, `edge` allows up to eight keys, including missing
and null. Only keys above null pass `present`. At the first key inside
the requested range or on exhaustion, the probe returns the total
length of excluded non-null postings. The caller uses `net` to deduct
null and excluded rows from the presence count, then checks the budget
again. The generated function clamps invalid inputs to zero. On a
scalar field the two deductions are disjoint subsets of present IDs.
If the probe uses all eight keys without resolving the count, Rust
resumes strictly after the last selected key and never probes again.

## Field candidates

With `makoto-counts`, [`FieldIndex::candidates`](../../src/structured.rs)
calls four [posting operations](src/posting.mkt). The whole-collection
path first calls `estimate` to cap the saturating sum of the two set
sizes at the universe size. This is an upper bound even when the sets
overlap. The budget check runs before sharing a root or copying any IDs.
`replace` selects the posting's root only when the posting is strictly
larger. On a tie the current root stays in place.

For a subset, `smaller` keeps the posting on the left on ties.
The host attempts a two-cursor merge when appropriate. If workspace
cannot admit that second cursor, it polls cancellation and resumes
with one-cursor membership probes. Singletons still test membership
only for subsets. `over` rejects sizes strictly above the budget at
each original charge point, including the independent absence scan.

## Boolean candidates

With `makoto-counts`, [`Structured::candidates`](../../src/structured.rs)
uses six decisions from this package.

* For `Or`, `replace` selects a strictly larger child as the new root.
  The current root wins a tie. `nonempty` skips the ID walk when the
  smaller set is empty. Rust also skips a shared root and checks
  cancellation before each insertion. `over` checks the actual union
  size after every child, including those that required no walk.
* For `Not`, `minus` subtracts the excluded size with saturation.
  `over` checks the result before any ID walk. The child selects a
  subset of the same universe, so the difference gives the exact size.
  `half` chooses removal from a shared copy when at most half the IDs
  are excluded. Otherwise Rust scans the universe. `Not(All)` returns
  immediately without evaluating its child.
* For `And`, `empty` stops the ordered walk as soon as no IDs survive.
  Rust retains the planner order and specialized two-child intersection.

The [benchmarks](../../../../benchmarks/makoto-port/boolean.md) switch
each decision independently and compare the complete indexed counts
and pages with forced scans.

## Stored candidates

[`Structured::stored_candidates`](../../src/structured.rs) uses a
[separate policy](../../src/structured/posting/stored.rs) for postings
borrowed from a selected source. It reuses two [Makoto functions](src/posting.mkt).

| Decision | Function | When it runs |
| --- | --- | --- |
| Stop intersecting | `empty(survivors)` | After releasing the previous survivors. An empty result skips all remaining children. |
| Adopt a posting | `empty(union)` | After a successful child. Leading empty postings leave the union eligible to take the next one. |
| Admit a new ID | `visit(size, cap)` | After checking cancellation and membership. A new ID needs a free slot before reservation. |

The next slot fits when `size < cap`. Duplicates cost no additional
slots even at the limit. Unsupported children trigger fallback and
release partial results. Rust retains the recursion, set operations,
source calls and workspace management.

[Scalar tests](../../src/structured/posting/kernels/stored.rs) include
the largest machine word. [Prepared walks](../../src/structured/posting/stored_walks.rs)
check poll counts, failures and peak bytes. [Complete queries](../../src/group_counts/makoto/ordered_pages/stored.rs)
compare pages and counts with full scans. The [measurements](../../../../benchmarks/makoto-port/stored.md)
time all three decisions against Rust.

The [Lean model](../../../../verification/lean/Kasumi/GroupStored.lean)
and [source checks](../../../../verification/lean/scripts/group_stored.py)
cover the three policy choices. The [proof boundary](../../../../verification/lean/README.md#proof-boundary)
describes the assumptions on children and workspace release.

## Stored leaf validation

With `makoto-counts`, [`Structured::stored_leaf`](../../src/structured.rs)
uses four [decisions](../../src/structured/posting/leaf.rs) on the IDs lent
by a selected source. Rust still resolves the field, visits postings,
polls for cancellation and manages the set of retained IDs.

| Decision | Makoto operations | Rule |
| --- | --- | --- |
| Choose an ordering rule | `by_value(kind)` | Existence (0) and equality (1) use ID order. Range (2) and IN (3) use value order. Array containment uses equality. |
| Admit the next candidate | `visit(size, cap)` | After restriction, require a free slot before reserving memory. Equality with the cap rejects the next ID. |
| Check the next ID | [`rank::id`](../rank/src/rank.mkt) and `resume(order)` | For ID order, the largest retained ID must be strictly before the next ID in UTF-8 byte order. |
| Detect partial visits | `incomplete(available, visited)` | An unavailable posting permits fallback only if the source lent no IDs. |

A value-ordered stream may move backward in ID order between postings.
Rust checks membership across the entire result to reject duplicates.
Both ordering checks run after reservation. A filtered-out ID counts
as a visit even though it needs no reservation or order check.

The [scalar tests](../../src/structured/posting/kernels/leaf.rs) cover both
generated interfaces. [Prepared walks](../../src/structured/posting/leaf_walks.rs)
exercise error precedence and [complete queries](../../src/group_counts/makoto/ordered_pages/leaf.rs)
check results against a scan. See the [benchmarks](../../../../benchmarks/makoto-port/leaf.md).
The [Lean proof](../../../../verification/lean/Kasumi/GroupLeaf.lean) and
[source checks](../../../../verification/lean/scripts/group_leaf.py)
connect the four decisions to the stored candidate model under the
[source and workspace assumptions](../../../../verification/lean/README.md#proof-boundary).

## Verification

The [contracts](src/posting.spec.mkt) have 432 obligations and 178 examples.
Regeneration checks 74 mutations, verifies the release, rebuilds with
the lock and compares [inline Rust](inline.rs) and [C](posting.c) byte
for byte. The [Lean proof](../../../../verification/lean/Kasumi/GroupPosting.lean)
checks bounds, field tags, both entry points, the singleton property,
the cutoff and exact coverage under the index assumptions above.
The [refill proof](../../../../verification/lean/Kasumi/GroupRefill.lean)
checks iteration through exhaustion under the assumption of a stable
ordered dictionary with the specified range semantics.
The [intersection proof](../../../../verification/lean/Kasumi/GroupProbe.lean)
checks the candidate charge, fallback and direct membership results.
The [range proof](../../../../verification/lean/Kasumi/GroupRange.lean)
checks visit order, cancellation, failures and exact counting under the
scalar posting assumptions. Its [source checks](../../../../verification/lean/scripts/group_range.py)
cover the Rust bindings and generated operations.
The [row count proof](../../../../verification/lean/Kasumi/GroupRow.lean)
and [source checks](../../../../verification/lean/scripts/group_row.py)
cover the batched walk and bounded probe.
The [candidate proof](../../../../verification/lean/Kasumi/GroupCandidate.lean)
and [source check](../../../../verification/lean/scripts/group_candidate.py)
cover the union bound, the two tie decisions and candidate budgets.
The [Boolean proof](../../../../verification/lean/Kasumi/GroupBoolean.lean)
and [source checks](../../../../verification/lean/scripts/group_boolean.py)
cover the union fold, complement sizes and conjunction stopping rule.
Source checks for [selection](../../../../verification/lean/scripts/group_posting.py),
[refills](../../../../verification/lean/scripts/group_refill.py) and
[intersections](../../../../verification/lean/scripts/group_probe.py)
connect the decisions to the host and generated code.

[Scalar tests](../../src/structured/posting/kernels.rs) check both
exports, all byte tags and full-width inputs. [Posting walks](../../src/structured/posting/walks.rs)
check when iteration starts, posting identity, cancellation and budgets.
[Resident queries](../../src/group_counts/makoto/ordered_pages/posting.rs)
compare responses with a forced scan and observe the actual path.
The [coverage walks](../../src/structured/posting/coverage_walks.rs)
also test short and long postings and cancellation at the cutoff.
[Coverage queries](../../src/group_counts/makoto/ordered_pages/coverage.rs)
check the first refill and fallback to document reads. See the paired
measurements for [eligibility](../../../../benchmarks/makoto-port/posting.md)
and [coverage](../../../../benchmarks/makoto-port/coverage.md).
The [iterator tests](../../src/structured/posting/refill_walks.rs)
verify each borrowed posting and saved endpoint through four pages.
The [resident refill tests](../../src/group_counts/makoto/ordered_pages/refill.rs)
check seed order, results and group budget failures on both paths.
The [refill benchmarks](../../../../benchmarks/makoto-port/refill.md)
time the two decisions separately and in those larger workloads.
The [intersection walks](../../src/structured/posting/probe_walks.rs)
check pointer identity and error order. [Resident queries](../../src/group_counts/makoto/ordered_pages/probe.rs)
compare grouped results with a scan. See the [intersection benchmarks](../../../../benchmarks/makoto-port/probe.md#range-intersections).
The [prepared range tests](../../src/structured/posting/range_walks.rs)
distinguish visit and row failures. The [resident range tests](../../src/group_counts/makoto/ordered_pages/range.rs)
compare results against a scan and check uncapped subset visits.
See [the measurements](../../../../benchmarks/makoto-port/scalar-range.md).
The [row decisions](../../src/structured/posting/kernels/row.rs),
[walks](../../src/structured/posting/row_walks.rs) and
[queries](../../src/group_counts/makoto/ordered_pages/row.rs) exercise
both cutoffs and both directions. See the [row count measurements](../../../../benchmarks/makoto-port/row-count.md).
The [candidate decisions](../../src/structured/posting/kernels/candidate.rs),
[prepared walks](../../src/structured/posting/candidate_walks.rs) and
[resident queries](../../src/group_counts/makoto/ordered_pages/candidate.rs)
check full-width estimates, ID ownership and forced-scan equivalence.
See the [candidate measurements](../../../../benchmarks/makoto-port/candidate.md).

With the [Makoto tools](../README.md#reproduce) on the path, run from
the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --posting
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --rank
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib posting
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py --posting
python3 -B benchmarks/makoto-port/summarize.py --posting-replay
python3 -B benchmarks/makoto-port/summarize.py --stored
python3 -B benchmarks/makoto-port/summarize.py --stored-replay
python3 -B benchmarks/makoto-port/summarize.py --leaf
python3 -B benchmarks/makoto-port/summarize.py --leaf-replay
python3 -B benchmarks/makoto-port/summarize.py --coverage
python3 -B benchmarks/makoto-port/summarize.py --coverage-replay
python3 -B benchmarks/makoto-port/summarize.py --refill
python3 -B benchmarks/makoto-port/summarize.py --refill-replay
python3 -B benchmarks/makoto-port/summarize.py --refill-compiler current
python3 -B benchmarks/makoto-port/summarize.py --probe
python3 -B benchmarks/makoto-port/summarize.py --probe-replay
python3 -B benchmarks/makoto-port/summarize.py --scalar-range
python3 -B benchmarks/makoto-port/summarize.py --scalar-range-replay
python3 -B benchmarks/makoto-port/summarize.py --fresh
python3 -B benchmarks/makoto-port/summarize.py --fresh-replay
python3 -B benchmarks/makoto-port/summarize.py --fresh-row-replay
python3 -B benchmarks/makoto-port/summarize.py --row-count
python3 -B benchmarks/makoto-port/summarize.py --row-count-replay
python3 -B benchmarks/makoto-port/summarize.py --candidate
python3 -B benchmarks/makoto-port/summarize.py --candidate-replay
python3 -B benchmarks/makoto-port/summarize.py --fresh-candidate-replay
python3 -B benchmarks/makoto-port/summarize.py --fresh-short
```
