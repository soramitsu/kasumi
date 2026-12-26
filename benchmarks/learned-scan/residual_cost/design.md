# F148 · Pricing residual work in Kasumi

## Question and controls

[F147](../ordering/README.md) measured the order of posting IDs. Replacing 16 sampled pairs by an exhaustive count changed one decision in 640. One important error was a run of equal keys that was cheap to traverse but still required 40,000 body reads. This experiment asks whether measuring the work performed **on those bodies** makes better decisions. The executor implementations, work rule, timing quantiles and complete bitmap checks follow [F146](../savings/method.md). The new timing comparison measures whether extra planning pays for itself.

For each query the work rule chooses from eight plans. The new rule can replace full scans, shortest-list drivers and ordinary fixed or adaptive partition scans with the covering bitmap. It can act even if F146 made no proposal. It keeps single-field queries, work scores below 4,096, cases where total postings exceed five times the winning work score and all other executor choices. These limits keep the inspection small relative to the work at stake. They are design choices and restrict the attainable improvement. All comparisons are against actual measured fixed plans, including the plans outside this decision set.

The five earlier panels have already been studied. Use their measurements to compare the new model, F146, two controls and an offline diagnostic on the same clocks. Use a [sixth panel](probe/layouts.md) of four new pairs of layouts to test changes in predicate order. On each pair the targeted change preserves driver traversal and output membership. It can change other costs. Freeze the model before measuring that panel. Require a strictly faster median **in each of three runs** for a repeatable end-to-end win. The main target is the original eight layouts.

## Observations

The [feature implementation](../../../crates/kasumi-query/makoto/residual_cost/features.mkt) measures the actual source of residual reads.

* The shortest-list driver reads a posting and, for two or more fields, fetches the corresponding record. The driver applies all fields in their original order, including the field that supplied its ID. It stops after the first failure. Ties for shortest list favor the earlier field.
* A full scan visits all 100,000 records in order. A partition scan inspects only the rows in partially covered leaves. The planner enumerates the 128 summaries and takes cumulative lengths of those spans. It accounts for fully covered rows separately.
* On up to 32 rows, inspect each row once. For longer ranges, take 16 adjacent pairs. Pair j starts at floor((2j+1)(R−1)/32) in a stream of R candidate rows. Scale observed row counts to R and transitions to R−1, rounding to the nearest integer. A transition means that the stopping field changes or one member accepts and the other rejects. Count changes of 1,024-row blocks separately. These are proxies for the costs of control flow and access locality. Neither is a hardware event counter.
* A bitmap needs only posting ranges. Use the earlier 16-pair index sampler per active field to estimate how often adjacent IDs update the same 64-bit output word. Count every posting exactly once across the same-word and remaining classes. A driver probe and a bitmap index probe can visit the same posting. No sample results are reused by the executor.

## Learning prices

The four calibration files are [F142](../selector/train.csv), [F143](../scatter/extra.csv), [F146](../savings/calibration.csv) and [F147](../ordering/train.csv). The [trainer](../../../crates/kasumi-query/makoto/residual_cost/fit.mkt) checks all 704 query identities and eight sets of fixed clocks per query. It recomputes both timing order statistics from nine visits or batches. Only the third-smallest is a label. The 96 single-field cases are excluded, leaving 608 training examples. For every remaining row, regenerate the data and verify the work winner, the physical read counts, and agreement of accepted counts between scans and the driver.

Fit separate nonnegative price vectors to the bitmap, shortest-list driver, full scan and adaptive scan. The fixed scan uses the adaptive scan's prices. Calibration counts all fields tested on every residual row and all adjacent transitions. The bitmap always uses the inexpensive posting sample. The new planner never enumerates the full residual population above 32 rows. Elapsed times, example indices, and result counts are unavailable to it.

The [saved parameters](rates.mkt) are integer picoseconds per unit. In a residual row the eight inputs are 1,000, bodies, tests after the first, accepted bodies, stop changes, block changes, directly covered rows and zero. The first price therefore specifies a fixed cost in nanoseconds. The bitmap inputs are 1,000, remaining postings, same-word postings and 1,000 times the number of fields after the first, followed by zeros.

For a given candidate minimize the sum of absolute timing errors in picoseconds divided by 4,096 plus body count or total postings. Truncate each term and cap it at 24,000. This reduces the influence of very small queries, long ranges and outlier clocks. The [fit](../../../crates/kasumi-query/makoto/residual_cost/fit.mkt) starts at zero. It tries prices up to 16,000 in each coordinate with two passes at each step size of 1,000, 500, 250, 100, 50 and 25. Strict improvements are binding. The optimizer is local. Correlations among features can move cost from one coefficient to another. A fitted coefficient is not an isolated instruction latency.

The [planner](../../../crates/kasumi-query/makoto/residual_cost/policy.mkt) switches only when the predicted saving exceeds 2 microseconds plus 5% of predicted bitmap time. This reserve is a design choice. Paired timing charges all planning work whether or not the planner switches.

## Comparisons

| Method in fixed timing reports | Meaning |
|---:|---|
| 0 | Sampled field checks, accepted records, stop changes and block changes |
| 1 | F146 shared savings tree with the earlier price threshold |
| 2 | Global independent field estimates using the same fitted prices |
| 3 | Original work count, also the exact choice of accelerated work |
| 4 | Refit without extra fields, accepted bodies or changes of stopping point |
| 5 | Offline census of residual rows with the sampled bitmap price |

For method 2 let each field's pass probability equal its fraction of the complete index. Set the driver field's probability to one for the shortest-list plan. Estimate reach probabilities by multiplying probabilities of earlier passes. Sum reaches for field tests, use the last survivor count for accepts, and estimate the change probability as one minus the sum of squared probabilities of each possible stopping outcome. Use fixed-point probabilities on a scale of 100,000. Methods 2 and 4 retain sampled changes of 1,024-row blocks. Their comparisons isolate information in the predictions and exclude planning time. Method 5 changes only the counts given to the same fitted rule. It is not a fastest-plan oracle.

The [scorer](../../../crates/kasumi-query/makoto/residual_cost/stats/README.md) credits all ties for fastest. Panels 1 through 6 are original, shifted, spatial, new, matched and probe. The pooled row uses panel 0. Each panel has eight 100,000-row layouts with 16 queries per layout. The archive files omit panel 6.

In the end-to-end measurements references 3, 0 and 1 are original work, accelerated work and F146. Each timed visit plans, executes and consumes all 1,563 words. The four policy positions rotate with balanced predecessors in each complete four-trial group. The order of the 16 queries and the number of repetitions are identical for all methods within a trial. Start at eight cycles, doubling all four if any batch takes under four milliseconds. A run has 13 trials. The ratio in the paired reports uses the median of individual reference-to-challenger ratios across all 39 trials. This can disagree with comparing run medians. These are warm in-memory tests. They exclude index construction, offline model fitting, writes and service overhead.

## Follow-up with all eight arms

The archived original comparison showed that even perfect bitmap choices could improve only one of eight layouts. This motivated an exploratory expansion. It used the same calibration sources, loss and step sizes. It was frozen before the fresh fixed executor timings. It used the archived outcomes and was developed while the primary end-to-end measurements ran.

Fit [four additional price vectors](wide/extra.mkt) for single learned windows, joint learned windows, fixed partitions and the hybrid. The [stream constructor](../../../crates/kasumi-query/makoto/residual_cost/wide/windows.mkt) counts only the precise clipped intervals that require reading a record. A direct cover again contributes no field checks. The calibration program compares these counts with independent work calculations and checks the number of matches across the four streams. The original vectors supply prices for full scan, bitmap, shortest-list driver and adaptive scan.

On multi-field queries with work score at least 1,024, [estimate all eight prices](../../../crates/kasumi-query/makoto/residual_cost/wide/rank.mkt). Apply the same margin against work to the cheapest. Keep work on all other queries. The broader policy can need up to 224 body probes per query plus index samples. No model receives test timings.

In the [additional reports](wide/archive-lower.csv) method 0 is the eight-plan selector. Method 2 uses marginal probabilities across all arms. Method 4 holds the primary sampled policy. Method 5 uses the eight-plan model with full residual counts. Methods 1 and 3 are unchanged. To simplify matching against the earlier table, the sample-count columns retain the primary policy's inputs. They do not count the additional probes. Methods 6 and 7 remain upper bounds on the original bitmap decisions only.

## Price sensitivity

The [sensitivity program](../../../crates/kasumi-query/makoto/residual_cost/terms.mkt) replays stored inspection traces. It sets selected costs to zero without refitting and recomputes the same switching margin. Panel 0 in this report combines the **five archived panels**. Panel 6 is separate. The comparison reports how much each term affected the frozen policy. Dropping a positive price can only remove bitmap proposals. These results do not estimate the physical speedup of removing an operation.

| Omitted ID | Cost removed |
|---:|---|
| 0 | None |
| 1 | Processing one candidate, including first field |
| 2 | Additional field tests |
| 3 | Writes for accepted records |
| 4 | Changes in where adjacent candidates stop |
| 5 | All three of 2, 3 and 4 |

The [separate read-only fit](rates.mkt) in method 4 of the plan comparison re-estimates all remaining prices after omitting those three terms. The two tests answer different questions.
