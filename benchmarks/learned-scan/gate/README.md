# F144 · Learning when to pay for locality sampling

**The gate saved posting reads. It did not consistently beat work counts across all eight layouts.** Its clearest benefit was on scattered data where the work rule favored a short posting list with expensive row lookups. On other layouts the extra planning often changed nothing.

[Native Makoto](../../../crates/kasumi-query/makoto/gate/README.md) · [Design](design.md) · [Method](method.md) · [Frozen trees](trained.mkt) · [Reproduction](reproduce.md) · [Build checks](build.txt) · [F143](../scatter/README.md)

## Does the decision pay for itself?

These matched timings include planning, exact execution and all 1,563 bitmap words. A layout win requires a strictly lower median over 13 trials. Each run tests eight 100,000-row layouts with 16 queries per layout. The two panels have disjoint domains and different data, even when a layout number repeats.

| Panel and reference | Layouts won in each run | Won all three | Wins / ties / losses in 24 layout-runs | Median paired ratio |
|---|---:|---:|---:|---:|
| [Original](original/paired.csv) vs work | 3, 7, 5 | 1 | 15 / 2 / 7 | 1.13× |
| Original vs always sample | 2, 4, 5 | 1 | 11 / 1 / 12 | 1.00× |
| Original vs blind | 4, 4, 4 | 1 | 12 / 1 / 11 | 1.10× |
| [Fresh](fresh/paired.csv) vs work | 6, 3, 6 | 3 | 15 / 1 / 8 | 1.26× |
| Fresh vs always sample | 5, 7, 4 | 1 | 16 / 0 / 8 | 1.13× |
| Fresh vs blind | 6, 7, 3 | 2 | 16 / 0 / 8 | 1.20× |

The ratio divides each reference duration by its matched gate duration, then takes the median across 312 trials. Values above one favor the gate. The [host load](host.txt) was high. On original layout 13 the [fastest plan was tied or matched on every query](original/lower.csv) for all four policies, yet timing wins varied. Only original layout 15 won against work on all three medians, and two of its three lower quartiles tied. Treat small timing differences cautiously.

### One set of records, two storage orders

[Fresh layouts 17 and 18](layouts.md) have the same logical tuples and query ranges after translation. The physical order changes. With shuffled rows the gate won 33 of 39 paired trials against work and all three layout medians. With clock-ordered rows it won 22 of 39 and one median. The median paired ratios were 2.21× and 1.09× respectively.

For example, both copies returned 1,360 matching rows on query 8. The [fixed plans](fresh/panel-lower.csv) clocked 77 µs for the bitmap on the shuffled copy versus 558 µs for the work rule's driver. On the ordered copy the gate's single window took 94 µs. Intersection was fastest at 82 µs. The matching logical rows were identical.

On [queries 7–10](fresh/choices.csv) the gate requested sampling in both orders. On the shuffled copy it selected the covering bitmap every time. On the ordered copy it selected three single learned windows and one adaptive partition plan. The interval check could decide all four ordered cases without taking a pair. Storage order changes the window and partition summaries as well as the posting IDs.

## What the tree learned

The [trainer](../../../crates/kasumi-query/makoto/gate/fit/src/main.mkt) kept F143’s executor prices fixed and learned a policy on [256 separate queries](training.csv). It never uses a test snapshot ID, a result count or a measured time at inference. The learned rules apply in this order.

1. Divide the shortest posting count by the number of partially covered blocks among eight fixed summaries, with a minimum divisor of one. Round down. At 759 or below, go directly to a covering index for one predicate or a shortest-list driver for multiple predicates.
2. For the rest, use the blind cost model if the combined posting count is at most 19,034.
3. At 19,035–178,178 postings, estimate locality from neighboring IDs and use F143's sampled model.
4. Above 178,178 postings, choose work counts for up to three fields and the blind cost model for four.

These cuts describe the fitted tree on this calibration set. A borderline case illustrates the cost of a wrong decision. On original layout 17 query 9 the gate skipped sampling at 187,636 postings and picked a full scan costing 360 µs. Sampling would have selected a bitmap costing 154 µs. On query 10 it sampled at 162,956 postings and picked the fastest executor. See the [per-query results](original/lower-detail.csv).


## How often did we choose the fastest executor?

The next comparison uses a common time per fixed executor and excludes decision time. The primary statistic is the third smallest of nine batch means per query. A tie for fastest counts as correct. The original panel uses F143's saved times. Each panel contains 128 queries.

| Policy | [Original fastest](original/lower.csv) | Within 25% | Original sum | [Fresh fastest](fresh/lower.csv) | Within 25% | Fresh sum |
|---|---:|---:|---:|---:|---:|---:|
| Learned gate | 102 | 113 | 9.373 ms | 93 | 107 | 11.976 ms |
| Always sample | 105 | 115 | 9.171 ms | 90 | 108 | 11.901 ms |
| Blind model | 99 | 111 | 10.842 ms | 82 | 99 | 18.400 ms |
| Work counts | 101 | 110 | 19.817 ms | 86 | 97 | 19.801 ms |
| Retrained without direct shortcut | 103 | 113 | 9.170 ms | 92 | 107 | 13.541 ms |
| Retrained without sampling | 98 | 109 | 10.843 ms | 79 | 97 | 18.415 ms |

**Sampling was valuable on a minority of queries.** On the [original panel](original/diagnostic-lower.csv), the sampled and blind models differed on five of the 49 requests for sampling. Four changes helped and one hurt. The gate passed over three additional cases where sampling would have improved on the blind model. On the [fresh panel](fresh/diagnostic-lower.csv), the models differed on ten of 47 requests. All ten changes helped. Among the 81 skips, sampling would have beaten the blind model once and lost three times. This comparison isolates the value of address information. The actual gate can also use the direct path or work counts.

**Choice of available actions matters.** Even a perfect choice among the four routes could have reached only 109 of 128 fastest plans on the original panel and 104 on the fresh panel. The worst fresh miss was [layout 13 query 14](fresh/lower-detail.csv). All six selectors chose adaptive partitioning, which took 2.148 ms. A full scan took 0.200 ms. The direct action available to the gate was a posting driver, so the gate had no way to ask for that scan on this query.

**Results vary with the timing statistic.** On the [original median panel](original/median.csv) the gate picked 87 fastest plans versus 84 by work. The [older F142 lower quartiles](original/earlier-lower.csv) reversed that ordering, 92 versus 96. The [fresh medians](fresh/median.csv) gave 81 versus 76. Only 78 fresh queries had the same fastest plan in [both halves](fresh/stability.csv) of the timing batches.

A separate [fresh per-query run](fresh/summary.csv) included decision overhead. The sums of lower quartiles were 13.697 ms for the gate and 22.083 ms for work. The best fixed executor was the covering bitmap at 21.829 ms. [Median sums](fresh/sensitivity.csv) were 42.055, 56.817 and 52.701 ms respectively. These are sums from different batches than the matched streams above. They do not establish a consistent per-layout advantage.
## How much sampling can we skip?

The gate took 1,648 pairs on each panel, versus 4,520 and 4,585 for F143. A separate [interval check](screen.csv) asked whether any possible observations could still change the decision. It checked before the first read and then every four adjacent pairs per field.

| Panel | Always sample | Same choices with bounds | Learned gate | Same gate choices with bounds |
|---|---:|---:|---:|---:|
| Original | 4,520 | 636 | 1,648 | **340** |
| Fresh | 4,585 | 1,036 | 1,648 | **840** |

On the original panel, 34 of 49 sampling requests could stop before the first pair. On the fresh panel 19 of 47 could. The bounds add arithmetic and depend on the ordering of F143's fitted coefficients. The [derivation](method.md) explains why the check preserves the sampled model's choice. Every decision matched in both panels. The paired end-to-end results above use the original frozen gate without this follow-up.

The [separate decision-only measurement](decisiontime.csv) was mixed. Using the mean of the eight lower-quartile planner times, the extra bounds increased gate latency on the original layouts from 1.495 to 2.319 µs and decreased it on the fresh layouts from 1.770 to 1.556 µs. The same directions held for the means of the medians. This supports keeping the bounds optional pending a quieter end-to-end test.

All 2,048 test query–executor combinations matched the full-scan bitmap and work counters. The [fresh answer counts](fresh/counts.txt) also matched [independent enumeration](fresh/oracle.txt). No server behavior changed.

**Recommendation.** Keep work counts as the reference. The next useful experiment is to let the gate choose a full scan or learned window directly when all existing policies miss. Evaluate on independent data and a quiet host. Finer locality sampling cannot recover a plan that none of the current branches offers.
