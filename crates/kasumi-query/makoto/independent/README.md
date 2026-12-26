# Independent field estimates for Kasumi

[Results](../../../../benchmarks/learned-scan/independent/README.md) · [Build and replay](../../../../benchmarks/learned-scan/independent/reproduce.md)

These native Makoto benchmark fragments extend [F148](../residual_cost/README.md). They run on the same resident snapshot of 100,000 records with one to four inclusive range predicates. The experiment leaves Kasumi's default planner unchanged.

## Standalone planner

From the Kasumi root, run `kamotsu --package crates/kasumi-query/makoto/independent test --native`. The [pure module](src/prior.mkt) exports [prior::plan](src/prior.spec.mkt). It takes four values, all fixed size, and performs no I/O. The contract constrains the executor ID and preserves the original winner outside the supported field counts. It makes no claim about timing.

| Argument | Input |
|---|---|
| `meta` | Four consecutive pairs of same-word and changed-block counts, each out of 99,999 |
| `n` | Number of active fields in evaluation order |
| `cuts` | Four pairs of zero-based start and exclusive end ranks in the sorted indexes |
| `info` | Work executor, partial row count for ordinary partitions, shortest posting length, total posting length, first posting length, winning work units, first shortest field ID, intersected row count |

The [examples](src/prior.spec.mkt) cover a profitable bitmap switch, a small range, an expensive bitmap and an unsupported query shape. Supply mutually consistent statistics for a single snapshot. The wrapper falls back to full scan for an unknown work ID. A one-field query keeps its work executor. To use only field lengths, set every active counter pair to `[63, 98978]`.

The benchmark includes the same scalar decision body as this package, with the historical shared helpers and prices. The [alternative calibration](calibration.mkt) recomputes the training features from the same metadata available at planning time. Its own rates are used only in the offline refit comparison.


## Decision path

1. At snapshot preparation, [ordering_counts](ordering.mkt) examines each adjacent pair in each active sorted posting list once. It counts pairs that share an output word of 64 IDs and pairs that cross a block of 1,024 rows. The array holds eight 32-bit counters including inactive fields. Rebuild the counts when the posting order changes. The alternative `shuffled()` models a uniform random permutation and omits this pass.
2. [Dispatch](dispatch.mkt) finds the endpoints of each range by ordinary binary searches. It calls the existing accelerated work planner. [Partition traversal](bodies.mkt) also tracks the length of partial leaves while comparing costs. For a winning ordinary partition scan, slot 1 of the work summary gives the exact number of record reads. Fully covered leaves need no residual checks. A clipped winner keeps its existing executor.
3. [independent](src/prior.mkt) receives only the field count, endpoints, work statistics and eight counters. It checks the same eligibility and safety margin as [F148](../residual_cost/policy.mkt). Its call graph has no access to records or individual posting IDs. The dispatch harness accepts row slices so it can also run the sampled control. A full scan or driver can still read records during execution.
4. The separate [audit](audit.mkt) evaluates every plan, runs a census and reconstructs the F148 controls. It checks the work score, winner, partial counts and all output words. [Entry points](entry.mkt) keep these calls outside the timed planning loop.

The [new generator](depend.mkt) and [direct check](verify.mkt) exercise correlated fields while preserving marginal counts and ID locality. [indstats](stats/README.md) replays fixed executor times. [indeffects](effects/README.md) checks matched pairs and compares predicted and observed driver behavior. The [F148 prices](../../../../benchmarks/learned-scan/residual_cost/rates.mkt), broader [price table](../../../../benchmarks/learned-scan/residual_cost/wide/extra.mkt) and all training inputs stay fixed.
