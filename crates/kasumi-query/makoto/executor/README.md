# Direct selection among eight numeric executors

[Results](../../../../benchmarks/learned-scan/executor/README.md) · [Reproduction](../../../../benchmarks/learned-scan/executor/reproduce.md) · [Method](../../../../benchmarks/learned-scan/executor/method.md) · [Prior gate](../gate/README.md)

F145 is an offline native Makoto experiment on immutable, 100,000-row snapshots. All plans implement the same conjunction of one to four inclusive numeric ranges. Each writes a 1,563-word bitmap indexed by row ID. Kasumi's server planner is unchanged.

The [entry point](bench/src/main.mkt) includes the F144 executors and controls. Look for `pick_plan`. Its direct path takes sorted posting keys, learned window models, fixed and adaptive summaries, the active field count and query endpoints. It has no access to documents, test labels, hit counts or query IDs.

1. Binary-search both ends of each posting range. Classify eight evenly spaced fixed blocks. Divide the shortest posting count by the number of partially covered sample blocks, using one as the minimum denominator and rounding down.
2. [Check the learned cutoff](src/ranking.mkt) for one active field or multiple fields. Return its executor immediately if the scale is small enough. The sentinel 8 means to keep evaluating candidates.
3. Compute candidate rows, covered rows, windows and other work features from summaries. Read at most 16 adjacent posting pairs per active range for [locality estimates](../scatter/README.md). Apply all eight [learned scores](../../../../benchmarks/learned-scan/executor/trained.mkt) using `routing::cost` and choose the smallest, breaking ties by lower ID. The scores are for ranking. They need no conversion to wall time. No candidate is disabled on the full path.

| ID | Execution |
|---:|---|
| 0 | Full scan |
| 1 | One learned window plan |
| 2 | Intersection of learned ranges |
| 3 | Covering posting bitmaps |
| 4 | Shortest posting list with residual predicates |
| 5 | Equal-sized blocks with bounds |
| 6 | Adaptive geometric partitions |
| 7 | Adaptive partitions intersected with learned windows |

Only the choice of an exact executor is learned. Every candidate still tests residual predicates or uses containment proofs. The [contracts](src/ranking.spec.mkt) bound loss and specify cutoff behavior. The [trainer](bench/fit.mkt) learns an executor and cutoff per group, then refines eight competing score vectors on the remaining calibration queries. Each vector has eight u64 coefficients. Two pairs of u32 values store the early choices. The direct model takes 528 logical bytes, excluding the input summaries, older controls and plain comparison model.

## Entry points

The [benchmark](bench/src/main.mkt) runs with no arguments, `f` or `u` to time the original, shifted or unseen panel. Use `a`, `b` or `c` respectively to check all bitmaps and work counts and emit decisions without timers. The selection codes used by the paired harness are 0 sampled, 1 previous gate, 2 direct and 3 work. The report's method codes follow the column order of the choices file instead.

The [build instructions](../../../../benchmarks/learned-scan/executor/reproduce.md) assemble the other programs from the same native functions. This keeps the executable paths identical across comparisons.

* [Calibration](bench/measure.mkt) times eight fixed plans on separate training layouts. [Fitting](bench/fit.mkt) consumes the three raw calibration panels and outputs Makoto constants.
* [Paired timing](bench/pair.mkt) includes decision time on every visit. [Aggregation](aggregate/src/main.mkt) verifies the recorded trial summaries and compares three runs.
* [Scoring](score/src/main.mkt) compares choices on shared per-query labels. [Ablation](bench/ablate.mkt) tests refined ranking alone and early selection with the original regression weights.
* [Consistency](score/consistency.mkt) checks whether two timing panels share any fastest executor on each query. It uses the same parser as the scoring program.
