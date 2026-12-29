# F148 · Learning the cost of residual reads and predicate checks

[Native Makoto](../../../crates/kasumi-query/makoto/residual_cost/README.md) · [Experiment design](design.md) · [Reproduction](reproduce.md) · [All six panels](lower.csv) · [Median timings](median.csv)

**The clearest win came on four dispersed fields.** The sampled policy chose a faster executor on seven of eight switches and beat the original work rule on 35 of 39 complete trials there. The median paired speedup was 2.08×. No other original layout gained from a different choice by that policy.

Keep the work-count planner as the general default. The results support testing a bitmap switch where fetching and filtering candidates is expensive. Checking how far rows get before rejection is more useful when it captures changes between adjacent records. Measuring additional rows does little on the archived queries.

## All 768 queries

The original five panels and the new panel have different layouts and timing conditions. The totals below are descriptive. [The fixed-time replay](lower.csv) counts ties for first and uses the third-smallest of nine measurements per executor. The [median replay](median.csv) repeats that comparison using the fifth-smallest.

| Planner | Fastest / 768 | Fastest at median | Over twice best | Fixed execution sum, ms |
|---|---:|---:|---:|---:|
| Work count | 527 | 463 | 90 | 141.806 |
| F146 | 571 | 504 | 51 | 86.575 |
| Reads and locality alone | 556 | 488 | 57 | 102.607 |
| Independent fields | 588 | 518 | 23 | 61.503 |
| Sampled residuals | **590** | **521** | 25 | 61.508 |
| [All eight priced](wide/lower.csv) | 554 | 499 | 31 | 67.263 |

The primary rule uses up to 32 body probes and compares the work winner with a covering bitmap. It switched 139 times, winning 98, tying twice and losing 39. It cut the number of cases slower than twice the fastest plan from 90 to 25. Sampling added only two fastest picks over the independent estimate. That estimate was a fixed-time control. Its end-to-end cost remains unmeasured.

## End-to-end timing

All four policies replan, execute and consume the full result on every visit. Each run has 13 paired trials. Here a win requires a strictly lower median time than the original work rule. The ratio is the median of individual work-to-policy time ratios. A value above one favors the challenger. The [host](host.txt) was heavily shared. A repeated timing win without a change of executor is weak evidence for the cost model.

| Original layout | Fastest by work / 16 | Fastest by sample / 16 | Faster runs / 3 | Faster trials / 39 | Paired ratio |
|---|---:|---:|---:|---:|---:|
| Ordered square | 11 | 11 | 2 | 24 | 1.25 |
| Recurring clusters | 16 | 16 | 3 | 20 | 1.16 |
| Noisy clocks | 15 | 15 | 2 | 20 | 1.23 |
| Parabolic path | 11 | 11 | 1 | 12 | 0.70 |
| Permuted ticks | 16 | 16 | 1 | 18 | 1.00 |
| Four dispersed fields | 8 | 13 | 3 | 35 | 2.08 |
| Quantized clocks | 11 | 11 | 1 | 22 | 1.09 |
| Interleaved streams | 13 | 13 | 1 | 23 | 1.18 |

On [dispersed fields](original/paired.csv), the only original layout with changed choices, the sampled model also won against accelerated work in 38 of 39 trials and F146 in 22 of 39. It had a lower median than both in all three runs. On recurring clusters it chose the same executor as work every time. No other original layout saw an improvement over work in all three runs.

On the [new predicate-order panel](probe/paired.csv), the primary policy won every repeat on six layouts against work, three against accelerated work and three against F146. The same four methods ran with the same rotation and query order in each comparison. The trial counts describe a shared machine and repeated synthetic workloads.

## Can we predict the effect of earlier rejection?

Four [new layout pairs](probe/layouts.md) swap the first and last residual predicates. The 52 non-control pairs have identical posting lengths, driver addresses, matching rows and adjacent stop-change counts. Only the reach of the later predicates changes within the driver's logical work. For example, in query 1 on layouts 12 and 13 the driver visited the same 5,000 rows and accepted the same 89. [Exact field tests](probe/expected.csv) fell from 10,089 to 5,178. Both driver timings were 14.085 µs on the primary clock.

| Driver comparison across 52 pairs | Sample estimate | Exact logical count |
|---|---:|---:|
| Tests with late rejection | 5,324,381 | 5,313,076 |
| Tests with early rejection | 4,069,850 | 4,041,698 |
| Pairs with fewer tests after the swap | 52 | 52 |

The sample's total absolute count error was 251,711 across the 104 queries. Assuming independent fields gave 2,097,150 and assigned the same expected count to both orders. For these cases, sampling reduced total absolute error by about 88%.

In the [direct driver measurement](probe/effects-lower.csv), earlier rejection was faster on 27 pairs, tied on 21 and slower on four. The sum of driver times fell from 12.462 to 10.331 ms, a saving of 2.131 ms. The model predicted a saving of just 0.533 ms. Substituting exact work counts raised that prediction to 0.540 ms. On [median times](probe/effects-median.csv) the split was 31 faster, eight tied and 13 slower. These clocks are noisy and the benefit depends on more than how many fields were tested.

A [two-plan diagnostic](probe/effects-lower-detail.csv) compares the driver and bitmap directly, without a margin or any other executor. Ties select the driver. The winner changed in 16 pairs, including 15 strict changes. The model predicted three changes and got one right. With exact counts it got two right. Across all 104 individual choices it selected a fastest one of the two 68 times, compared with 46 by work counts. This diagnostic has a different choice set from the main benchmark.

On [all 128 fresh queries](lower.csv), including equality, empty and full controls, the sampled policy picked a fastest plan 80 times, F146 did so 77 times and work did so 63 times. The independent estimate tied the sample at 80 and had a slightly lower fixed sum, 14.667 versus 15.076 ms. The [all-plan model](wide/lower.csv) reached 71. Only [74 of 128 queries](probe/stability.csv) had the same winning ID between the first four and last five timing batches. The sampled choice tied for fastest in both groups on 55 queries, compared with 38 for work.
## How much did the extra information buy on the archived panels?

The [fixed comparison](archive-lower.csv) charges each plan the third-smallest of nine batch times for that executor. A tie for fastest counts. Every policy sees the same timings. The 640 queries span five previously studied panels. Each panel has eight layouts and 16 queries per layout. These sums exclude planning, so they measure executor choice. [Median timings](archive-median.csv) test sensitivity to the timing statistic.

| Policy | Fastest / 640 | Within 25% | Over twice best | Fixed sum, ms | Fastest at median |
|---|---:|---:|---:|---:|---:|
| Work count | 464 | 503 | 67 | 112.827 | 409 |
| [F146](../savings/README.md) | 494 | 532 | 43 | 66.883 | 433 |
| Reads and locality, refitted without field or write features | 486 | 532 | 42 | 75.425 | 428 |
| Estimate fields independently | 508 | 556 | 19 | 46.836 | 445 |
| **Sample residual rows** | **510** | **558** | **20** | **46.431** | **445** |
| Count every residual row offline | 508 | 556 | 21 | 46.740 | 448 |
| Choose perfectly between work and bitmap on inspected queries | 541 | 582 | 5 | 38.765 | 476 |
| Choose perfectly between work and bitmap on any query | 547 | 587 | 5 | 38.340 | 485 |

The new policy changed 88 work choices. It saved time on 65, tied on one and lost on 22. The fixed sum improved on every archived panel. On the shifted panel F146 found a fastest plan one more time than the sampled policy, and on the spatial panel it did so three more times. Picking the fastest executor most often and avoiding very expensive mistakes can favor different rules.

The [driver prices](rates.mkt) were 1.725 ns per candidate including the first check, 0.425 ns per additional field tested, 0.425 ns per accepted row, 8.700 ns per adjacent change in where the row stops and 2.975 ns per change of 1,024-row block. These are coefficients fitted jointly to elapsed times. Different failure stages can be correlated with writes and locality. The coefficients alone do not establish causality.

Removing the field, write and stop-change features together cost 24 fastest choices. But the independent approximation and the sampled policy disagreed only six times. Sampling helped four times and hurt twice. Exhaustively counting the residual work changed only eight decisions against the sample, with four improvements and four losses. Sampling accuracy explains little of the remaining gap on these panels.

## What could improve on the original layouts?

On the [original decisions](original/choices.csv), all eight bitmap switches occurred on four dispersed fields, layout 17. Seven helped. The policy also kept all five work choices on interleaved streams where F146 had proposed a slower bitmap. At the median, the new policy picked a fastest executor on 91 of 128 queries against 84 for work.

On the primary timings a perfect choice between work and bitmap could have reached 107 of 128. The sampled policy reached 106. Even allowing that switch everywhere, there was no faster bitmap alternative on any of the other seven layouts. On recurring clusters and permuted ticks the work rule already picked a fastest executor on all 16 queries. A consistent latency win there would require cheaper planning or faster execution.

## Which prices changed decisions?

The [sensitivity replay](terms-lower.csv) removes one charge at a time and keeps every other price fixed. Changes in the stopping point had the largest effect on the archived execution sum. When that term was removed, 36 bitmap decisions went away. Six of those changes helped and 29 hurt, with one tie.

| Charge removed at replay | Fastest / 640 | Fixed sum, ms | Fastest at median |
|---|---:|---:|---:|
| None | 510 | 46.431 | 445 |
| Per candidate, including the first test | 504 | 57.933 | 447 |
| Additional fields | 500 | 61.917 | 442 |
| Accepted-row writes | 511 | 48.429 | 447 |
| Changes in where adjacent rows stop | 486 | 80.649 | 420 |

The [median replay](terms-median.csv) also showed a strong effect from the stop-change price. The planner sampled 190 archived queries. It used at most 6,080 row observations to estimate the work on 10,652,314 candidate rows. The sum of absolute errors in its estimates of field tests was 1,260,789 over 28,020,946 actual tests.

## Did it help to price every executor?

The [expanded model](wide/archive-lower.csv) priced all eight candidates for multi-field queries with at least 1,024 work units. I added this comparison after seeing the limits of bitmap switching on the original panel. It improved the original result from 101 to 103 fastest picks against work, short of 106 for the simpler rule. It found one beneficial change on quantized clocks, but both changes on the parabolic path were slower. On interleaved streams, four of five changes were slower.

| Archived panel | Work | F146 | Sampled bitmap switches | All eight priced |
|---|---:|---:|---:|---:|
| Original | 101 | 100 | 106 | 103 |
| Shifted | 86 | 92 | 91 | 91 |
| Spatial | 99 | 105 | 102 | 95 |
| New in F146 | 103 | 104 | 108 | 106 |
| Matched in F147 | 75 | 93 | 103 | 88 |
| **Total** | **464** | **494** | **510** | **483** |

The broader policy switched 159 times, with 85 faster choices, 19 ties and 55 slower choices. It lost ground even with complete residual counts, scoring 485 of 640. Its [median result](wide/archive-median.csv) was 434 against 445 for the simpler rule.

With [planning included](wide/original/paired.csv), ranking all eight beat work in all three repeats only on dispersed fields. It won 34 of 39 trials there with a paired ratio of 2.32. Across the eight original layouts it won 144 trials, tied 22 and lost 146. The pooled median ratio was 1.00. The [separate run](wide/host.txt) used the same controls at a different time, so its 2.32 ratio and the earlier 2.08 ratio are not a head-to-head comparison.

## Validation and limits

Every one of the 6,144 fixed-plan result bitmaps matched a full scan across 768 queries. Execution counters agreed with the work calculation for all eight arms. Both policies reproduced the older controls. A separate [enumeration](probe/expected.csv) checked all 128 new queries. Each fitted file, choice and trace was reproduced from the saved Makoto sources. The [release checks](build.txt) used local unreviewed evidence. The compiler initially needed smaller helper functions to prove the bounds. The default process stack hit its guard before the first audit completed. I restarted the full audit with a 32 MiB stack and used that size for the measurements.

These are synthetic, warm in-memory workloads on a busy Apple M2 Ultra. The [run log](host.txt) records load well above the machine's 24 CPUs. Other processes, millisecond timer resolution and repeated queries make close timing calls unreliable. Three repeats help distinguish a large recurring gain from a single fast run. They do not establish production performance. Neither policy was installed in the server.
