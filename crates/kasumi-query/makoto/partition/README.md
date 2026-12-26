# Adaptive geometric partitioning for numeric ranges

The native Makoto [regions library](src/regions.mkt) turns a dense snapshot into up to 128 sorted ID spans. Each span stores a box around its points in one to four numeric dimensions. The query path rejects disjoint boxes, emits runs of matching IDs for fully covered boxes and evaluates partial overlaps against the original rows. It can also restrict each run to the [intersection of learned windows](../intersection/README.md).

[Results and limits](../../../../benchmarks/learned-scan/partition/README.md) · [Reproduction](../../../../benchmarks/learned-scan/partition/reproduce.md) · [Contracts](src/regions.spec.mkt) · [Execution example](bench/src/main.mkt)

## Using the library

Add a Kamotsu path dependency on this package. Supply consecutive rows in two slices, up to 50,000 rows each. Row IDs are zero-based positions in their concatenation. The second slice can be empty. The first `n` columns of each four-word row are active. For example, a cut between two pairs of points gives one wholly covered block and one disjoint block.

~~~makoto
let rows = [[1u32, 2, 0, 0], [3, 4, 0, 0], [98, 97, 0, 0], [99, 98, 0, 0]];
let mut boxes = [[0u32; 10]; 2];
let count = regions::fit(&rows, &rows[0..0], 2, true, &mut boxes);
let q = [0u32, 4, 1, 5, 0, 0, 0, 0];
if count == 2 {
    let first = regions::decide(boxes[0], q, 2);
    let second = regions::decide(boxes[1], q, 2);
    // first == 2, second == 0. Emit IDs [0,2).
}
~~~

* The output slice length specifies the number of blocks. Use 1 through the smaller of 128 and the number of rows. `fit` returns that count on success. Zero requests a safe fallback. Discard any partial output. Pass `false` to obtain equal-population blocks instead.
* Each entry holds `[start, end, min0, max0, min1, max1, min2, max2, min3, max3]`. ID spans are half-open. Field bounds and the four pairs of query bounds are inclusive. Only call `decide` with 1–4 active columns and the same field order. A return of 0 permits skipping. For 1, inspect the row. For 2, all active numeric tests pass.
* The optional [partguard library](guard/src/guarded.mkt) fits both layouts and keeps the one with lower cost. `guarded::fit(&rows, &tail, n, &mut boxes)` returns 5 for fixed blocks, 6 for adaptive or 0 for failure. The output format and query path are identical. It needs a second temporary table while fitting.
* The [executor](bench/src/main.mkt) merges sorted leaves with every window, including isolated exceptions. It sets the appropriate bits even if two pieces share a bitmap word. A malformed plan fails the benchmark. An application should revert to a known safe source.

**Snapshot requirement.** The proof of containment depends on valid bounds for every member. Use the same immutable rows, live IDs and field semantics for fitting and querying. Rebuild on change. Accepting a range as a final answer requires dense live rows, complete numeric fields and a query consisting entirely of those required predicates. Check any residuals or visibility conditions separately. Missing values, stale summaries, disjunctions and negated terms need separate handling. A skip applies only to a required conjunct. The Rust planner and storage engine are unchanged.

## Choosing cuts

For each active field take the root span `max − min`. Its weight is zero for a constant field and otherwise the integer quotient of 2³² by the span. A block costs its row count times the sum of its weighted spans. This approximates the number of rows exposed to range boundaries. The source order stays intact. No queries or matches enter training.

Start with one block. Try every cut between adjacent IDs in a block, minimizing the combined cost of the children. Break ties toward a balanced cut, then the earlier cut. Split the block with the largest reduction, preferring a longer block and then an earlier block on ties. Recompute proposals only for the two new blocks. A zero-width block can be split at its midpoint immediately. The greedy result can be worse than starting with fixed-size blocks, as the noisy workload shows.

A reverse pass stores a suffix box every 64 rows. A forward pass reconstructs suffixes within each tile and grows a prefix. This costs at most 1,563 checkpoint boxes and 64 local boxes, or 65,080 bytes of logical scratch, plus the candidate table of 2,048 bytes and local variables. With N rows and K blocks, fitting visits O(N log K) rows for balanced splits and O(NK) in the worst case, plus O(K²) candidate and movement work. The result needs 40K bytes. Scoring uses wrapping operators on bounded values. Each weighted subspan is at most 2³², so a score or sum over disjoint blocks is at most 100,000 × 4 × 2³², within u64.

## Verification boundary

The [contracts](src/regions.spec.mkt) establish the one-dimensional decisions, composition, conservative bound extension, disjointness on rejection and coverage of every active axis on acceptance. The fitter and guard have capacity and return-value checks. Proof replay does not establish global optimality, all membership invariants or end-to-end bitmap equality. The [tests](checks/src/main.mkt) check ordered exact bounds across bank splits, first-cut costs against exhaustive enumeration, tile boundaries, endpoint behavior and unsupported sizes. The benchmark separately validates coverage of every row and compares all bitmap words with a direct scan.
