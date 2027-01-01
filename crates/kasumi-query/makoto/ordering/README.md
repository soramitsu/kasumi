# Physical ordering and trust in bitmap overrides

[Results](../../../../benchmarks/learned-scan/ordering/README.md) · [Decision and measurement protocol](../../../../benchmarks/learned-scan/ordering/method.md) · [Reproduce](../../../../benchmarks/learned-scan/ordering/reproduce.md)

F147 tests a conservative veto of the [F146 work-count override](../savings/README.md) on resident Kasumi range queries. It reuses the same exact plan implementations and the original work-count control. No production paths change.

## Online decision

1. Compute the work choice and F146 recommendation. Return immediately if they agree.
2. When F146 proposes a bitmap, [sample posting IDs](order.mkt) in the shortest and first ranges. The sampled ranks and those 1, 32 and 256 entries later indicate whether record accesses remain close over short and long distances. The function receives index slices, bounds, work metadata and the offer flag. It has no input for source documents, results, query numbers or elapsed time.
3. Traverse the eight [frozen trees](../../../../benchmarks/learned-scan/ordering/forest.mkt) and [accept the bitmap](policy.mkt) only with six or more votes. Otherwise execute the earlier work winner. The `accept_offer` contract covers the fallback, vote thresholds and valid executor IDs. It makes no latency guarantee.
4. Execute the selected plan and return the complete result bitmap. [Audit mode](audit.mkt) separately runs every executor and compares bitmaps and work counters. The timed route never calls the audit.

## Native programs

The [assembly instructions](../../../../benchmarks/learned-scan/ordering/reproduce.md) reuse unchanged parts of earlier native benchmarks in a temporary checkout. The shell assembles sources and invokes binaries. The Makoto code implements all measurement and data processing.

| Program | Source and purpose |
|---|---|
| `ordermeasure` | [Matched calibration layouts](train.mkt) and the [F145 meter](../executor/bench/measure.mkt) |
| `orderfit` | [Calibration parser](../savings/bench/fit.mkt), [benefit objective and two ensembles](learn.mkt) |
| `orderbench` | [Entry points](entry.mkt), [execution code](../savings/bench/src/main.mkt), [new layouts](hold.mkt), [trial rotation](../savings/bench/pair.mkt) |
| `orderstats` | [Fixed-time reports](stats/src/main.mkt) including hindsight and no-sample controls |
| `ordercohorts` | [Cross-panel breakdown](cohorts.mkt) by work choice, held-out order and offer |
| `ovaggregate` | [Paired trial checker](../savings/aggregate/src/main.mkt) with reference 1 named for F146 |
| `holdout` | Independent [count enumeration](../selector/bench/fixtures.mkt) and [permutation verification](verify-pairs.mkt) in separate builds |

Flags `a` through `e` audit the original, shifted, spatial, F146 new and F147 matched panels. Append `t` for a feature trace. Flag `m` measures all eight executors and three controls on the new matched panel. Flags `p` and `q` time complete streams on the original and matched panels.

## Follow-up by starting executor

[Threshold training](threshold.mkt) fits one minimum number of crossings for the shortest-posting driver and constant decisions for scans. [Early evaluation](early.mkt) stops when the unread pairs cannot change the answer. The `ordercompact` build accepts the same audit and trace flags. It compares the early answer with the full sample before writing each row. The [second fit](../../../../benchmarks/learned-scan/ordering/limits.mkt) is evaluated independently of the primary trees.

[Complete rank enumeration](census.mkt) checks how often sampling gives a different decision from examining every adjacent pair. The diagnostic runs separately and rejects timing flags.
