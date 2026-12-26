# F150 · What joint statistics add to planning

[F149](../independent/README.md) missed every driver versus bitmap reversal on 52 pairs where the field marginals and global posting locality agreed. The next question is whether a compact joint distribution fixes the missing conditional probabilities cheaply enough to change the best plan. The primary model replaces F149's independence estimates with pair tables, holding the prices, gate, margin and all eight executors fixed. No calibration or evaluation records are sampled by this planner at query time.

## Snapshot cost

The [native module](../../../crates/kasumi-query/makoto/joint_cost/src/joint.mkt) divides each active sorted index into 32 bins of 3,125 ranks. Breaking ties by record ID gives exact bin populations even with repeated values. Endpoints of a query still come from binary searches on actual keys.

For each record ID, pack up to four bin numbers into a temporary 32-bit word. Count each unordered pair once. The six tables are ordered 01, 02, 12, 03, 13, 23, with the lower-numbered field on the rows. Each becomes an inclusive two-dimensional cumulative table. The temporary bin array occupies 400,000 bytes and is discarded. The permanent fixed-size array is 6 × 32 × 32 × 2 = 12,288 bytes, plus F149's 32 bytes of ordering counts. Inactive tables stay empty.

A prefix may contain all 100,000 records. Store the prefix modulo 65,536. A difference of adjacent prefixes on the anchor axis counts **one strip**, containing at most 3,125 records. Modular subtraction therefore recovers the true difference exactly. This guarantee does not extend to arbitrary large rectangles. An [independent check](../../../crates/kasumi-query/makoto/joint_cost/validate.mkt) walks the postings and reconstructs every cumulative strip in both orientations, including the last column.

## From counts to predicted cost

For a driver, anchor on the field that supplied the shortest posting list. Split its selected ranks at bin edges. In each intersected bin, use cumulative strip differences to find the mass passing each other predicate. Within a partially covered residual bin, interpolate linearly in rank. Treat the selected part of the anchor bin as representative of that bin. The anchor passes by construction and still incurs its comparison.

Within a bin multiply conditional pass probabilities in evaluation order. For each stop code, multiply the chance of reaching it by the probability of failure there. Include success as its own code. The reach probabilities give logical comparison counts. The final success probability gives writes. These are expectations, with probabilities rounded in units of 1/100,000. No prediction skips a check during execution.

For adjacent entries with stop distributions *u* and *v*, use **1 − u · v** as the chance of a stop change. Apply this to internal edges within each bin and once across each successive bin boundary. This still treats adjacent outcomes as independent given their bins. The pooled control first averages the conditional probabilities over the entire selected anchor range and then computes stop probabilities. It loses the differences between anchor bins.

A full or partition scan visits physical positions. For those costs, anchor on the first predicate, include first-predicate misses as immediate failures, and average the stop distribution before estimating transitions. The exact number of partial rows scales the estimate. Selection of a particular partial leaf can change the distribution, so this approximation has a different source of error from the shortest-list driver.

The original [rates](../residual_cost/rates.mkt) came from 608 disjoint multi-field calibration queries. Prices use the F149 estimates of block jumps and same-word updates. The primary gate permits a bitmap override for full scan, driver and ordinary partition winners with at least two fields, at least 4,096 work units and at most five times as many total postings as work units. The predicted advantage must exceed 2 μs plus 5% of bitmap cost. A separate replay uses [all eight prices](../../../crates/kasumi-query/makoto/joint_cost/wide.mkt) at 1,024 units or more.

## What pairs cannot recover

The [fresh panel](fresh/layouts.md) preserves every pair of field values after translation and every pair of rank bins. It deliberately changes dependence among three or four fields. The four-field examples even preserve all triples. The driver and bitmap estimates therefore agree within each pair. Some other planner inputs, such as the partition score, can vary. The limitation applies to these statistical inputs.

A [diagnostic variant](../../../crates/kasumi-query/makoto/joint_cost/halves/mixture.mkt) adds eight counts for each of four possible anchors and each of its 32 bins. Three bits encode which of the remaining fields lie in their upper half by rank. Inactive bits are zero. These 1,024 unsigned 16-bit counts require another 2,048 bytes. Within each configuration, use the pair tables restricted to the given halves, compute the stop distribution and weight it by the configuration count. The additional calculation applies to three or four active fields. This idea was chosen after seeing how the fresh generator works. Treat its results as a targeted check of the mechanism. Only fixed execution clocks were used to score this variant.

## Timing and validation

Each layout has 100,000 resident records and 16 range queries. Seven panels reuse F149's executor timings. The eighth uses the same nine-trial protocol. The [fixed replay](../../../crates/kasumi-query/makoto/joint_cost/stats/README.md) credits ties and compares the third-smallest and the median measurements. It excludes planning. The [error diagnostic](../../../crates/kasumi-query/makoto/joint_cost/errors/README.md) compares the driver and bitmap prices directly with no gate or switching margin. It also checks the predictions against a census outside the timed path.

The separate end-to-end trials use four policies. Every visit recomputes endpoints and the plan, executes it and digests the entire 1,563-word result. The common cyclic query order rotates the start, direction and policy order. All four time the same number of batches of 16 queries. If any timed batch takes less than 4 ms, double the repetition count and redo all four. A repeatable win requires a strictly lower median in **each of three runs of 13 trials**. A paired ratio divides reference time by joint time within a trial. The median of those ratios can differ from comparing the separate medians.

| Timing column | Policy | Reference |
|---|---|---:|
| fast | F149 independent with ordering counters | 0 |
| base | F148 sampled | 1 |
| paid | Pair tables | 2 |
| rule | Simple work count | 3 |

The common preparation of indexes, learned windows and partition trees is excluded. For the extra setup charge, time 16 complete rebuilds of both the grid and ordering counters including equality checks. For *B* uses of a 16-query batch per snapshot, amortize this mean over *B*. A trial with *C* timed batches recovers the cost when *B* × (work ms − joint ms) / *C* is strictly greater than the mean build time. For equal or slower execution the threshold is unbounded. The reported median is the 20th of 39 thresholds, including unbounded ones. The projection assumes stable workload and ordering. These are wall clocks on a [shared machine](host.txt), so small changes and even isolated large ratios need caution.
