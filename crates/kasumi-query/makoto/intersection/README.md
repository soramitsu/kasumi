# Intersecting learned ID windows in native Makoto

This library combines up to four necessary numeric predicates into one ordered set of candidate ID windows. It uses the existing per-field bounds and exceptions. It requires no new persistent index. See the [measured results](../../../../benchmarks/learned-scan/intersection/README.md) and [reproduction instructions](../../../../benchmarks/learned-scan/intersection/reproduce.md).

The package runs on its own. The [current Rust planner](../../src/learned.rs) still selects the narrowest single prediction. Its existing Makoto calls receive scalar operands only. The server and its feature flags are unchanged.

## Calling the library

In a native Makoto client, declare a path dependency on this package. The public module is `windows`. A caller that has checked two fields with one exception slot each could use the following code.

~~~makoto
let predictions = [0u32, 3, 9, 9, 7, 10, 2, 2];
let mut out = [0u32; 130];
let n = windows::plan(&predictions, 2, 1, &mut out);
~~~

The result has two windows, [2,2] and [9,9]. Both IDs qualify despite disjoint main ranges. ID 2 is exceptional for the second field and ID 9 is exceptional for the first.

* Input length is exactly `fields * (2 + 2 * slots)`, with 1–4 fields and 0–16 exception slots per field. Each block starts with the inclusive main ID range. Each subsequent pair is a matching exceptional ID repeated twice or an inverted pair for an unused slot. An inverted main pair denotes an empty main range. Zero and the maximum unsigned 32-bit ID are both valid.
* `plan` returns 0 for a valid empty intersection, or 1–65 for that many pairs in the output prefix. A 130-word output covers one common interval and every possible exceptional input. The returned windows are sorted by ID and disjoint.
* **66 means fallback.** Discard the entire output on this result. Unsupported shapes, malformed exception ranges, and short buffers must never be interpreted as empty results.
* Only use inputs that are necessary for a match on the same live generation. An unsupported AND child can be ignored for narrowing. An OR branch or negated predicate alone cannot constrain the ID set. Existing scan admission, candidate budgets, cancellation, ID ordering, and source selection remain the caller's responsibility. Run the original predicate on every returned live body. Old conservative predictions can include stale IDs.

## Why this works

For a field i, let Bᵢ be its main interval and Eᵢ its set of exceptions matching the requested value range. The candidate set is the intersection of all (Bᵢ ∪ Eᵢ). The interval common to every Bᵢ is always included. For any qualifying ID outside this interval, some field's main range misses it, so the ID must be present in that field's Eᵢ. It therefore suffices to classify the union of all exception lists against every predicate. This also handles an ID exceptional for several fields at once.

[The contracts](src/windows.spec.mkt) specify the exact maximum of lower bounds and minimum of upper bounds in `meet` and `common`. Inactive fields in the latter have universal bounds. For every unsigned 32-bit ID, all four ranges and all possible exception membership flags, `classify` returns a nonzero result exactly when every field admits the ID. A result of 1 means membership in all four main intervals. A result of 2 requires at least one matching exception.

The [implementation](src/windows.mkt) materializes the common interval, visits at most 64 exceptional entries, collects each entry's membership flags and inserts qualifying singleton ranges in sorted order, suppressing duplicates. The bounded exception work is quadratic in the number of populated slots in the worst case. There is no per-document planning loop.

### Verification boundary

Makoto replayed 266 obligations for the library and all 14 examples agreed between native execution and the interpreter. The scalar intersection and arbitrary-ID classification contracts are proved. For the collector the compiler checks bounds, termination, capacities and the declared result constraints. The link between the input exception lists, the flags and the full ordered output is tested empirically. The proofs do not cover the correctness of learned field metadata or the live database.

[Exhaustive checks](checks/src/main.mkt) cover all 65,536 pairs of four-ID fields with arbitrary interval endpoints and an arbitrary exception subset. They compare 262,144 pointwise decisions with direct set intersection and check ordering, disjointness and valid endpoints. Other cases exercise three and four fields, unsorted and repeated exceptions, empty main ranges, every slot populated, both unsigned limits, malformed input and a short buffer. Changing the upper comparison to exclude equality or ignoring the fourth exception flag caused the proof check to fail in separate scratch copies.

[Native benchmark](bench/src/main.mkt) · [Additional validation](bench/validation.mkt) · [Results summarizer](report/src/main.mkt)
