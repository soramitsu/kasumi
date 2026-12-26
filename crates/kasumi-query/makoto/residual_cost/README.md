# F148 · Learning residual costs in native Makoto

[Benchmark](../../../../benchmarks/learned-scan/residual_cost/README.md) · [Design](../../../../benchmarks/learned-scan/residual_cost/design.md) · [Reproduce](../../../../benchmarks/learned-scan/residual_cost/reproduce.md)

This is a benchmark extension for [Kasumi's fixed executor suite](../savings/README.md). The server and production planner are unchanged. The setup commands assemble the native programs in a temporary directory so the eight executor implementations remain shared.

## Serving path

[The planner](policy.mkt) first computes the existing work decision. On a competitive range, [the sampler](features.mkt) inspects adjacent records in the actual traversal order of that executor. It estimates the counts of logical tests, accepted rows, changes of stop code and jumps across 1,024-row blocks. It compares the fitted price with a covering bitmap estimate. A decision contract checks that the primary planner can only keep the work executor or switch to the bitmap. Neither decision can remove rows from the answer.

[The trainer](fit.mkt) uses the same feature code with a complete traversal. It emits [frozen prices](../../../../benchmarks/learned-scan/residual_cost/rates.mkt) for the residual model and a separate fit without the predicate and write features. The online selector never requests a complete traversal beyond its 32-row sample. The [audit](audit.mkt) runs the more expensive controls on every test case, checking decisions and comparing exact work counts and complete output bitmaps before reporting a query.

## Programs

| Command | Purpose |
|---|---|
| `resfit` | Fit prices from the four recorded calibration panels |
| `resbench a` … `resbench f` | Replay original, shifted, spatial, new, matched and [predicate-order](probe.mkt) panels. Append `t` to obtain a feature trace |
| `resbench p` and `resbench q` | Time complete streams including planning on the original and new predicate-order panels |
| `resbench m` | Measure the eight executors, two planned executions and planning alone on the new panel |
| `holdout` | [Independent enumeration](verify.mkt) of the paired records and logical work |
| [`resstats`](stats/README.md) | Score policies against the same executor measurements |
| [`respair`](pairs/README.md) | Compare field counts and timing changes at fixed driver addresses |
| `resterms` | [Replay price sensitivity](terms.mkt) with the other learned rates held fixed |
| `resmore` | [Collect](wide/collect.mkt) and [fit](wide/emit.mkt) costs of four more executors |
| `resacross` | [Rank all eight](wide/rank.mkt) using the [additional streams](wide/windows.mkt). The [decision](wide/decision.mkt) and [diagnostic](wide/diagnostic.mkt) plug into the same timed and audit entry points |

Use a 32 MiB stack for the resident arrays and temporary buffers. Release builds use the local unreviewed evidence mode. The compiler checks contracts, bounds and arithmetic. These checks give no guarantee about accuracy or future latency.
