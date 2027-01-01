# F150 · Compact joint-field statistics in Kasumi

[Native library](../../../crates/kasumi-query/makoto/joint_cost/README.md) · [Method](design.md) · [Reproduction](reproduce.md) · [Archived results](archive-lower.csv) · [End-to-end timings](original/paired.csv)

**The pair tables made much better predictions of residual work. They did not produce consistent wins across the eight original layouts.** The strongest result came on four dispersed fields. Switching to the covering bitmap beat work count on 37 of 39 trials at a median paired ratio of 2.18×. F149 already made the same switches there.

I would keep work count as the general default. Building a joint summary is worth considering where a large number of candidate records have to be filtered and the fields are correlated. For a single short batch the cost of constructing the summary can outweigh the savings.

## How much did the estimates improve?

For each field pair, store a 32 × 32 table of cumulative counts by posting rank. Six tables occupy 12 KiB. Another 32 bytes hold F149's ordering counters. The planner takes the exact endpoints of the requested ranges and estimates the predicate outcomes **within each bin of the driving field**. No candidate records or individual posting IDs are sampled during planning. The [library](../../../crates/kasumi-query/makoto/joint_cost/src/joint.mkt) builds the tables once per snapshot from existing posting lists.

The table below sums absolute errors across F149's [52 pairs of correlated ranges](depend/trace.csv), 104 observations in total. Each side had the same marginal distributions and the same driver IDs. The driver evaluated 9,852,134 predicates, changed stop code 55,476 times and produced 2,570,836 hits.

| Estimate | Predicate error | Stop-change error | Hit error | Correct driver vs bitmap / 104 | Correct strict reversals / 17 |
|---|---:|---:|---:|---:|---:|
| F149 independent | 2,939,730 | 1,856,500 | 1,389,732 | 51 | 0 |
| Pair tables, pooled probabilities | 5 | 243,413 | 0 | 75 | 5 |
| **Pair tables, separate bins** | **5** | **310** | **0** | **72** | **5** |

The [price comparison](depend/errors-lower.csv) uses direct prices for two executors. Choosing with the full planner also involves a work winner, gate and switching margin. The pooled variant made more correct binary choices despite much higher stop-change error. At the [median timing](depend/errors-median.csv) the separate-bin model caught only one of 21 strict reversals. Accurate logical counts alone did not identify the faster plan.

For example, query 8 on layouts 14 and 15 performed 84,375 and 28,125 comparisons respectively. The model predicted both counts and both hit totals exactly, yet kept the driver for both queries. [Bitmap won on 14 and driver on 15](../independent/depend/panel-lower.csv). The remaining error involves the relationship between work and elapsed time.

## Fixed executor replay

A fastest pick includes any tie for first among all eight executors. The lower statistic is the third-smallest of nine measurements. The median is the fifth. All policies see the same executor clocks. Setup and planning are excluded from this comparison.

| Planner | Original / 128 | F149 correlated / 128 | Seven archived panels / 896 | Seven at median / 896 |
|---|---:|---:|---:|---:|
| Work count | 101 | 84 | 611 | 540 |
| F149 independent | 106 | 75 | 664 | 576 |
| F148 sampled | 106 | 95 | 685 | 592 |
| **Pair tables** | **106** | **95** | **687** | **588** |
| Pair tables, pooled | 106 | 94 | 687 | 589 |
| Price all eight with pairs | 101 | 91 | 661 | 580 |

The [primary replay](archive-lower.csv) changed 176 work choices, with 117 improvements, six ties and 53 losses. It reduced cases over twice best from 94 to 32. F148 sampling took 76.002 ms in summed fixed execution versus 77.873 ms for pairs, even with two fewer fastest picks. On [median clocks](archive-median.csv) sampling had four more fastest picks. There is no convincing overall win over sampling.

On the [first six panels](first-six-lower.csv), pair tables picked a fastest plan 592 times versus 589 for F149. Most of the improvement over independence came from the seventh, deliberately correlated panel. There, pairs improved the lower count from 75 to 95 versus 84 for work. At the median they reached 71, below work's 77.

## End-to-end results on the original eight

Every policy replans, executes and consumes the entire result. Repeatability requires a lower median time in each of three runs with 13 trials each. The last column projects how often the planner wins after charging the full measured summary build to a single batch of 16 queries.

| Original layout | Fastest by work / 16 | Fastest by pairs / 16 | Faster runs / 3 | Faster trials / 39 | Median work / pairs | Trial wins with build / 39 |
|---|---:|---:|---:|---:|---:|---:|
| Ordered square | 11 | 11 | 1 | 22 | 1.18× | 11 |
| Recurring clusters | 16 | 16 | 1 | 23 | 1.18× | 0 |
| Noisy clocks | 15 | 15 | 1 | 19 | 0.98× | 0 |
| Parabolic path | 11 | 11 | 1 | 20 | 1.03× | 14 |
| Permuted ticks | 16 | 16 | 1 | 17 | 1.00× | 17 |
| Four dispersed fields | 8 | 13 | 3 | 37 | **2.18×** | 21 |
| Quantized clocks | 11 | 11 | 2 | 19 | 1.00× | 0 |
| Interleaved streams | 13 | 13 | 3 | 20 | 1.23× | 4 |

The [three-run comparison](original/paired.csv) favored pairs in all three runs on two layouts. Only dispersed fields changed executors. Interleaved streams won just 20 of 39 paired trials with unchanged choices. The [host](host.txt) was heavily shared. Timing differences on the same executors can reflect planning cost or scheduling noise. On all 128 original queries, F149, F148 sampling and the new planner chose the same executor.

The dispersed layout's [summary build](original/setup.csv) averaged 37.25 ms. The [setup projection](original/amortization.csv) gives 21 of 39 wins with one 16-query batch, 35 with ten batches per build and 37 with 100. It retains all three run medians at one batch. The other seven layouts do not. This is a projection using one measured mean per layout.

Even choosing the better of work and bitmap with hindsight on every original query would reach only 107 fastest picks. More accurate comparisons between this pair alone have little room to improve the original benchmark. Pricing all eight directly made 16 changes there, seven helpful and nine harmful.

## When every field pair agrees

The [new synthetic panel](fresh/layouts.md) contains 52 matched range pairs. Each pair has identical two-field distributions and the same ordered driver IDs. All 52 pairs differ in their actual hit counts. On four-field layouts even the three-field distributions match after translating keys.

For query 8 the driver visits the same 21,876 positions on layouts 16 and 17. The [pair model](fresh/trace.csv) predicts 2,735 hits on each. The actual counts are **5,469 and 21**. Even an exact two-field histogram would lack the information needed to distinguish these counts. The [larger model](halves/fresh/trace.csv) predicted both hit counts and both predicate totals exactly. Both models chose the driver on both queries.

The larger model adds 2 KiB of counts for combinations of lower and upper rank halves within each driver bin. I chose this split after inspecting the generator. This is a targeted diagnostic, scored on fixed executor times only. Its extra setup and planning time were not measured.

| Absolute error across 104 cases | Predicate checks | Changes in stopping point | Hits | Strict reversals caught / 7 |
|---|---:|---:|---:|---:|
| [Pair tables](fresh/errors-lower.csv) | 450,797 | 555,863 | 450,797 | 0 |
| [With 2 KiB extra](halves/fresh/errors-lower.csv) | 55 | 743,459 | 19 | 0 |

The driver actually performed 4,366,675 checks, changed stopping point 2,098,891 times and returned 452,479 hits. The pair model attained the smallest possible total absolute hit error for predictions shared within each pair. The extra counts recovered nearly all the missing information about how many records pass. They made predictions of adjacent outcomes worse. The two questions need different information about the data.

## All 1,024 queries

| Planner | New lower / 128 | New median / 128 | All lower / 1,024 | All median / 1,024 | Summed lower execution |
|---|---:|---:|---:|---:|---:|
| Work count | 114 | 79 | 725 | 619 | 174.050 ms |
| F149 independent | 106 | 80 | 770 | 656 | 94.194 ms |
| F148 sampled | 94 | 72 | 779 | 664 | 91.123 ms |
| **Pair tables** | **106** | **80** | **793** | **668** | **92.384 ms** |
| With 2 KiB extra | 109 | 82 | 796 | 670 | 91.573 ms |

The [lower](lower.csv) and [median](median.csv) comparisons show that pairs beat work count in aggregate but made fewer fastest picks on the new panel at the lower statistic. The [larger model](halves/lower.csv) left every archived choice unchanged and changed six on the new panel. It gained three fastest picks at the lower statistic and [two at the median](halves/median.csv). The [new timings](fresh/raw.csv) were noisy. The [winning executor](fresh/stability.csv) agreed on 89 of 128 queries between lower and median, and on 92 between the first four and last five trials.

For each build the [native checks](build.txt) covered the library and the offline benchmark audit. Across eight panels the audit compared 8,192 executor result bitmaps with full scans per build. Both builds passed. The audit also checked the posting summaries in both directions. These checks inspect the data separately from query planning.

## What changes when planning is timed?

The three panels below used the same end-to-end protocol. Trial counts include all eight layouts, three runs per layout and 13 paired trials per run. Ratios above one favor the joint planner. The last column charges every batch the entire summary build cost, using each layout's measured mean.

| Panel | Wins / ties / losses against work | Median work / pairs | Layouts faster in every run | With build per batch |
|---|---:|---:|---:|---:|
| [Original](original/paired.csv) | 177 / 13 / 122 | 1.22× | 2 / 8 | [1 / 8](original/amortization.csv) |
| [F149 correlated](depend/paired.csv) | 144 / 3 / 165 | 0.92× | 2 / 8 | [0 / 8](depend/amortization.csv) |
| [Equal pair histograms](fresh/paired.csv) | 155 / 11 / 146 | 1.00× | 2 / 8 | [0 / 8](fresh/amortization.csv) |

The correlated panel is the clearest warning. Pairs made 20 more fastest picks than independence on the lower replay, yet the median paired ratio against independence was 1.00×. Against work count the planner lost more trials than it won. On the new panel, pairs and independence chose the same executor on every query.

The evidence supports using these tables to estimate how much filtering a query will require. For routing, the bigger remaining uncertainty is how much time those checks and memory accesses will take in their actual order. A useful comparison would hold the number of checks and hits fixed while varying the sequence of failures and the locations of the reads.
