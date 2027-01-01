# F149 · Independent field estimates for Kasumi

[Native planner](../../../crates/kasumi-query/makoto/independent/README.md) · [Method](design.md) · [Reproduce](reproduce.md) · [Archived clocks](archive-lower.csv) · [End-to-end results](original/paired.csv)

**Keep the work rule as the default.** Kasumi can estimate residual work without sampling any records or individual posting IDs at query time. It matched the sampled policy's choices on all 128 original queries. Only the four dispersed fields layout had a repeatable speedup over work count, **2.38×** at the median of the paired ratios. The other seven layouts chose exactly the same executors as work count.

The best reason to use this estimate is to replace a record sample when fetching candidates is expensive. The inputs are the existing range endpoints, six work statistics, the executor and driver IDs, the field count and 32 bytes of ordering counters per snapshot. The [pure decision function](../../../crates/kasumi-query/makoto/independent/src/prior.mkt) takes no record or posting slices. All range predicates still apply during exact execution. The experiment leaves the production planner unchanged.

## What limited the original eight layouts?

Only eight decisions changed. Seven beat work on the archived lower timings and all eight did on the median timings. Even if a planner could see every clock and choose perfectly between work and the covering bitmap **on every query**, it would get only 107 of 128 fastest picks on the lower timings. The new planner got 106. On median timings both reached 91. The remaining misses require other executors. Pricing all eight from the independent estimates reduced the fastest count on the lower timings to 102 and the median count to 85.

| Layout | Work fastest / 16 | Independent fastest / 16 | Changes | Faster runs / 3 | Faster trials / 39 | Median work / independent |
|---|---:|---:|---:|---:|---:|---:|
| Ordered square | 11 | 11 | 0 | 2 | 18 | 0.86× |
| Recurring clusters | 16 | 16 | 0 | 2 | 22 | 1.63× |
| Noisy clocks | 15 | 15 | 0 | 1 | 18 | 0.95× |
| Parabolic path | 11 | 11 | 0 | 2 | 19 | 1.00× |
| Permuted ticks | 16 | 16 | 0 | 0 | 13 | 0.21× |
| Four dispersed fields | 8 | 13 | 8 | 3 | 34 | **2.38×** |
| Quantized clocks | 11 | 11 | 0 | 1 | 20 | 1.03× |
| Interleaved streams | 13 | 13 | 0 | 1 | 19 | 1.00× |

Fastest counts include ties at the third-smallest of nine fixed timings. Faster runs require a strictly lower median across 13 paired trials. The ratios summarize individual trial ratios. All four policies replan and consume the entire result in [run 1](original/pair-1.csv), [run 2](original/pair-2.csv) and [run 3](original/pair-3.csv). The [host](host.txt) was heavily shared. Permuted ticks chose the same executors on every query and still produced a 0.21× ratio. Such large same-choice swings make small speed differences unreliable.

On dispersed fields the planner also beat accelerated work in 35 of 39 trials at 2.20× and F148 sampling in 22 of 39 at 1.20×. The comparison with sampling is less convincing because the choices were identical and the trial count was close. Across all original layouts the median paired ratio to sampling was 1.00×.

## How much do the ordering counters buy?

Results on [six archived panels](archive-lower.csv) isolate the effect of the estimator by pricing every choice on the same clocks. Within each panel, lower and [median](archive-median.csv) use order statistics three and five. These are descriptive sums over previously studied synthetic queries. Differences in machine load make totals across panels sensitive to outliers.

| Policy | Fastest / 768 | Fastest at median | Over twice best, lower | Lower execution sum |
|---|---:|---:|---:|---:|
| Work count | 527 | 463 | 90 | 141.806 ms |
| Range counts, assume shuffled IDs | 567 | 502 | 48 | 65.724 ms |
| **Range counts and ordering counters** | **589** | **517** | **24** | **62.398 ms** |
| F148 independent, sampled locality | 588 | 518 | 23 | 61.503 ms |
| F148 sampled residuals | 590 | 521 | 25 | 61.508 ms |
| All eight priced independently | 566 | 506 | 32 | 75.536 ms |
| Refit on independent estimates | 574 | 496 | 46 | 84.763 ms |

Assuming random ordering needed no extra snapshot pass. Measuring two transition frequencies per field added 22 fastest picks and halved the count over twice best. The primary policy and F148 sampling [disagreed on 28 queries](archive-lower.csv). Independent won 11, tied once and lost 16. Compared to work the primary policy switched 149 times, won 101, tied once and lost 47.

For a separate diagnostic, I [refit the four price vectors](refit/rates.mkt) on the same 608 calibration cases using the independent estimates in place of observed residual work. The [refit](refit/archive-lower.csv) switched less often, 95 times, and lost 15 fastest picks compared to frozen prices. Its price per predicted driver stop change fell from 8,700 to 975 picoseconds. Its [median replay](refit/archive-median.csv) also lost ground. The paid comparison uses the original frozen prices throughout.

## Snapshot cost

The [original setup](original/setup.csv) walked every adjacent pair in the active indexes once. Over 128 rebuilds the per-snapshot averages ranged from 0.148 to 4.070 ms. Dispersed fields averaged 3.000 ms. The [second panel](depend/setup.csv) repeated that measurement. The timed planner receives these counts once per layout. The extra pass can be omitted with the shuffled variant or avoided as a separate walk by maintaining counts during index construction. The latter integration was not timed.

Charging the full build to a single 16-query batch still gives dispersed fields [34 of 39 wins and three lower medians](original/amortization.csv). Five other layouts had no finite median break-even point. This [projection](../../../crates/kasumi-query/makoto/independent/amortize/README.md) uses a shared mean build cost. It assumes the same query mix and stable counter values for each batch.

## Where the independence assumption fails

The [new panel](depend/layouts.md) pairs layouts with the same field histograms after translation, the same ordering counters, the same posting transitions at the measured block sizes and exactly the same driver addresses. Reflecting the first predicate within each tile changes whether those addresses also satisfy the other fields.

Consider [query 8 on layouts 14 and 15](depend/trace.csv). Both queries read 28,125 candidates from the same shortest list. The independent model estimated 47,489 field checks and 6,180 hits for each. It chose bitmap for both. The [lower clocks](depend/panel-lower.csv) show why one choice failed.

| Layout | Actual field checks | Actual hits | Driver | Bitmap | Fastest of eight |
|---|---:|---:|---:|---:|---|
| 14, aligned | 84,375 | 28,125 | 107.143 μs | 76.923 μs | Bitmap |
| 15, reflected | 28,125 | 0 | 71.429 μs | 76.923 μs | Driver |

The same two winners appear in the [median clocks](depend/panel-median.csv). The aligned driver passes every predicate on every record. The reflected driver fails immediately on each record. Both have zero changes of stop code. The independence assumption predicted 17,085 changes on each side. This error can be particularly costly with F148's fitted price for a change of stop code.

All 52 targeted pairs had different hit counts. Only the single-field inputs to the driver and bitmap prices are held fixed here. Other information, such as the exact work score of a partition, can change across a pair. Any model forced to give both sides the same estimate incurs at least the absolute difference between the true counts as total absolute error for that pair. Summed over all 52 pairs, this gives floors of [2,135,366 tests and 854,164 hits](depend/effects-lower.csv). These are errors of estimation. All execution results matched the [direct enumeration](depend/expected.csv).

The strictly faster choice between driver and bitmap changed on 17 pairs at the lower statistic and [21 at the median](depend/effects-median.csv). The independent prices predicted no changes. Substituting F148's sampled driver price against the same estimated bitmap cost got four and two of those directions right, respectively. This two-executor diagnostic compares prices directly, without an override margin. In the all-executor comparison, 20 lower and 24 median pairs had no common fastest plan. The [split check](depend/stability.csv) found the same winning ID on the first four and last five measurements for only 66 of 128 queries. The logical work difference is exact. The clock comparisons are noisy.

| Planner | New fastest, lower / 128 | New fastest, median / 128 | All fastest, lower / 896 | All fastest, median / 896 |
|---|---:|---:|---:|---:|
| Work count | 84 | 77 | 611 | 540 |
| Independent | 75 | 59 | 664 | 576 |
| F148 sampled | 95 | 71 | 685 | 592 |
| Refit independent | 91 | 69 | 665 | 565 |

The [lower](lower.csv) and [median](median.csv) summaries include the new stress test in the last two columns. The [refit](refit/lower.csv) changed the tradeoff, with [mixed results](refit/median.csv) across the two timing statistics. Pooling the queries hides the decline in the primary policy on the new panel.

In the [end-to-end comparison on the new layouts](depend/paired.csv) the independent planner won 137 trials, tied five and lost 170 versus work. No layout won all three runs. The pooled median paired ratio was 0.92×. Only layout 14 had a [finite median break-even point](depend/amortization.csv) after charging the summary build.

## Validation

The [native audit](../../../crates/kasumi-query/makoto/independent/audit.mkt) checked 896 queries across seven panels. All 7,168 fixed executor results matched full scans word for word, and all work counters matched. The six historical panels reproduced F148's sampled, independent and work decisions. The 128 new hit counts also matched the separate row audit. The [new timing log](depend/raw.csv) retains the nine measurements for each of 11 modes. All reported scores were replayed from the saved measurements.

The [build record](build.txt) lists the local Makoto checks, including the four standalone planner examples. These checks cover the specified contracts. Timing and the quality of predictions are empirical. The experiment uses resident synthetic snapshots, fixed predicate order and a busy shared machine.
