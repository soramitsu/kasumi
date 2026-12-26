# F146 · Learning when to override work counts

**Keep the work-count rule as the default.** A learned override picked a fastest executor on 401 of 512 queries, up from 389 for work counts. With planning included it beat work counts in all three repeats on just **two of the original eight layouts**. Only one of those two had a change of executor. A second fit improved the pick count by one more across the four panels and still fell short of an eight-layout win.

[Native Makoto implementation](../../../crates/kasumi-query/makoto/savings/README.md) · [Design](design.md) · [Method and costs](method.md) · [New layouts](layouts.md) · [Reproduce](reproduce.md) · [Earlier direct selection study](../executor/README.md)

## What the policy learned

Starting with the minimum-work executor, predict the value of inspecting alternatives. Skip inspection if its expected saving cannot cover the measured cost. Otherwise consult a depth-three tree and switch only if its estimated saving exceeds the charge. Every query still runs one complete executor. The experiment leaves Kasumi's server unchanged.

Training used 448 queries, each timed on eight executors. The [shared tree](decisions.mkt) retained only the work score and two posting-count ratios. It could have used locality samples and could have chosen any of the eight executors. Its only learned alternative was the covering bitmap index.

* The first check admits only full scans, shortest-posting plans and adaptive partitions with sufficient estimated benefit.
* The tree requires a work score above 42,913. In thousandths of that score, total postings must be at most 2,751 and the shortest list at most 750, after rounding down.
* An accepted proposal forecasts 1.754 ns saved per unit of work, at least 75 µs per switch. The [marginal inspection price](fees.mkt) was just 4–8 ns. These forecasts were often wrong about both magnitude and direction.

**Setting the prices to zero left every final executor unchanged** on all 512 queries for both fits. The measured prices can affect whether to inspect. There is no evidence here that charging for inspection improved executor choices. We did not time a separate zero-price stream.

## Fastest executor on a common timing table

Each panel consists of eight layouts with 100,000 records each and 16 queries per layout. Each cell counts a win for any executor tied at the minimum. The primary time for each executor is the third smallest of nine batches. The table excludes selection time. Changes compare the shared policy with the work rule.

| Panel | Work | F143 sampled | F145 direct | Shared tree | Separate trees | Changes faster / slower |
|---|---:|---:|---:|---:|---:|---:|
| [Original](original/lower.csv) | 101 | 105 | 102 | 100 | [103](original/conditional-lower.csv) | 3 / 5 |
| [Shifted](shifted/lower.csv) | 86 | 90 | 89 | 92 | [93](shifted/conditional-lower.csv) | 10 / 6 |
| [Spatial](spatial/lower.csv) | 99 | 96 | 95 | 105 | [101](spatial/conditional-lower.csv) | 8 / 1 |
| [New](new/lower.csv) | 103 | 94 | 105 | 104 | [105](new/conditional-lower.csv) | 3 / 3 |
| Total | 389 | 385 | 391 | 401 | 402 | 24 / 15 |

The shared tree inspected 281 queries and changed 39. Using the fifth smallest time instead, shared versus work counts were [84 vs 84](original/median.csv), [81 vs 76](shifted/median.csv), [95 vs 89](spatial/median.csv) and [101 vs 99](new/median.csv). Reusing the [earlier F142 clocks](original/earlier-lower.csv) for the original panel gives 96 vs 96. The [separate trees](original/conditional-earlier-lower.csv) reached 100 on those clocks.

## End-to-end time

Each run compares median time over 13 matched trials. Every policy plans each visit, executes and consumes the entire output bitmap. Each number in the first three columns counts layouts with strictly lower median time than the original work planner, out of eight. The remaining columns require a win in **all three** runs against the indicated reference. The accelerated work planner computes the same choice with [less repeated work](../../../crates/kasumi-query/makoto/savings/quick.md).

| Shared tree | Run 1 | Run 2 | Run 3 | vs work | vs accelerated work | vs F145 |
|---|---:|---:|---:|---:|---:|---:|
| [Original](original/paired.csv) | 4 | 4 | 5 | 2 | 2 | 1 |
| [Shifted](shifted/paired.csv) | 4 | 5 | 5 | 2 | 3 | 0 |
| [Spatial](spatial/paired.csv) | 6 | 5 | 4 | 3 | 3 | 0 |
| [New](new/paired.csv) | 4 | 3 | 2 | 1 | 1 | 2 |
| [Separate trees on original](retest/paired.csv) | 2 | 3 | 7 | 2 | 1 | 1 |

The machine was [heavily shared](host.txt) and the clock has millisecond resolution. Only the new panel has fresh per-executor timings for F146. All paired streams were timed afresh. Repetitions share queries and data. Small differences and isolated wins are weak evidence.

## What happened on the original eight layouts

The first three counts are fastest picks out of 16. The last two show matched trials with strictly lower total time than work counts out of 39. See the [individual choices](original/lower-detail.csv) and [separate fit](original/conditional-lower-detail.csv).

| Layout | Work | Shared | Separate | Shared trial wins | Separate trial wins |
|---|---:|---:|---:|---:|---:|
| 12 Ordered square | 11 | 11 | 11 | 23 | 16 |
| 13 Recurring clusters | 16 | 16 | 16 | 16 | 12 |
| 14 Noisy clocks | 15 | 15 | 15 | 18 | 13 |
| 15 Parabolic path | 11 | 11 | 11 | 15 | 18 |
| 16 Permuted ticks | 16 | 16 | 16 | 7 | 14 |
| 17 Four dispersed fields | 8 | 11 | 12 | 29 | 31 |
| 18 Quantized clocks | 11 | 11 | 11 | 25 | 25 |
| 19 Interleaved streams | 13 | 9 | 11 | 9 | 3 |

Only layouts 17 and 19 had switches. The shared policy won every run on 12 and 17. Its win on 12 also appears in the [unchanged-choice control](original/isolation.csv), so it cannot be credited to a better executor.

* **Dispersed fields.** All three shared overrides helped, saving 9.027 ms in the fixed-time sum. On query 8 a 174 µs predicted saving turned into a 4.713 ms saving by replacing the shortest-posting executor with a bitmap. The median paired work-to-policy time ratio on the layout was 1.59.
* **Interleaved streams.** All five shared overrides hurt, costing 1.810 ms. On query 10 a forecast of 91 µs saved turned into a loss of 1.068 ms by replacing the adaptive partition plan. The median paired ratio was 0.53. A few more nanoseconds of planning cost would not have prevented these errors.

Summing one fixed executor time for each of the 128 queries gives 19.817 ms for work, 12.599 ms for shared, 7.604 ms for separate and 4.785 ms for F145. **Removing layout 17 reverses the result** to 2.161 ms for work, 3.970 ms for shared and 3.008 ms for separate. The fastest-pick count also gives no weight to how expensive each mistake was.

The [second fit](separate.mkt) grouped the same calibration queries by starting executor after seeing the original errors. It switched away from the shortest-posting plan when the total-to-work ratio in thousandths was at most 2,614 and the first list had more than 6,076 postings. It switched away from the adaptive partition above 94,691 work units. Both switches still require clearing the price. It won every repeat on 17 and 18, but [only 17](retest/paired.csv) also won every repeat against accelerated work. All four changes on 19 cost time. This comparison is exploratory. The fourth panel was still unmeasured when this model was frozen.

## New data and checks

On [the new panel](new/lower-detail.csv), layouts 17 and 18 have the same logical records and predicates in different physical orders. Query 9 returned 3,981 records in each. With interleaved records the shared tree retained the hybrid plan, tied for fastest. After shuffling it overrode the shortest-posting plan with a bitmap, saving 275 µs on the primary statistic and [250 µs at the median](new/median-detail.csv). The shuffle had no other overrides. Across the whole panel only layout 13 beat work in every run. All three changes on the separate run-length layout 19 hurt.

All 4,096 executor results agreed with the full-scan bitmaps and the work counters matched the reference. The optimized work planner reproduced the winning ID and score on all 448 training and 512 test queries. The shared tree's reduced and full proposals agreed on all test queries. The [independent count check](new/oracle.txt) matched [all new results](new/counts.txt). Refitting both models, rerunning the choice audits and regenerating the reports from saved clocks reproduced the archived files byte for byte.

The biggest unresolved problem is how to distinguish costly scattered reads from cheap clustered reads **before switching**. A useful next test would reserve entire physical orders for validation and check the sign of predicted savings separately by starting executor on a quiet machine. Keep the unchanged-choice controls so a faster implementation of a rule cannot be mistaken for learning a better rule.
