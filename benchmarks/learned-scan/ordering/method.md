# F147 · Estimating when the bitmap will lose

[Experiment design](design.md) · [Native source](../../../crates/kasumi-query/makoto/ordering/README.md) · [Steps to reproduce](reproduce.md)

## Calibration and target

Keep the [F146 policy](../savings/method.md) frozen, including its work calculation, three splits and prices. Its only proposed change is to the covering bitmap executor. Call any actual change of plan under F146 an **offer**. The primary selector can only accept or veto such an offer. It cannot recover a fast alternative absent from both original choices.

The [new calibration data](train.csv) contain eight logical datasets, each stored in two orders. All have 100,000 records. Each even-numbered layout generates three or four active fields with interleaved channels, runs of constant values or a combination of scattered and clustered values. Its odd neighbor translates the domain and permutes row IDs by four reversible shifts of digits in bases 500 and 200. Their 16 predicates agree after translation. The benchmark rotates all eight fixed executors through nine batches per query, checking whole bitmaps against the full scan first. It uses the F145 timing code. The [generator](../../../crates/kasumi-query/makoto/ordering/train.mkt) uses different domains, shifts, widths and seeds from the [new matched evaluation](matched/layouts.md).

The trainer checks query identities and recomputes the third and fifth order statistics from elapsed milliseconds and visit counts. It uses only the third, as in F146. It regenerates the inputs and verifies the work winner and score against the reference calculation. For calibration, use all offers plus any query with at least two predicates, a work winner of full scan, shortest posting or adaptive partition, work score at least 12,000 and total postings per unit of work at most 4,000 in floored thousandths. The wider policy also applies this rule at inference. The primary policy only examines actual offers.

For a given eligible query let W be the measured time of the work winner, B the time of the bitmap. Use the signed integer benefit

    clip(truncate(1000 × (W − B) / max(W, B)), −500, 500).

The formula caps extreme timings. A node receives the positive part of the sum of benefits less 50 per example. This five-percentage-point reserve reduces switches on close calls. It is a design choice. The training objective uses the measured difference between the two available plans, independent of whether a third plan would have been faster.

## What the planner observes

The [feature code](../../../crates/kasumi-query/makoto/ordering/order.mkt) first gathers eight values from the work calculator. They are the work winner, number of active fields, winning score, total-to-score and shortest-to-score ratios in thousandths, first posting count, index of the shortest field and offer flag. The work decision itself can reflect physical order via learned windows and partitions.

The next eight values sample row IDs at ranks within the posting lists for the shortest field and the first field. At each of 16 evenly spaced starting ranks, inspect the ID at that rank and 1, 32 and 256 entries later. The last possible starting rank still leaves room for the longest jump. Skip slices with at most 256 entries. Reuse the measurements if the two fields coincide. This costs at most 128 ID lookups per inspected query. No base record is read for these features.

| Coordinate | Observation |
|---|---|
| 8–10 | Sum of absolute row-ID differences over the 16 anchors on the shortest range at the three lags |
| 11 | Count of adjacent ranks crossing a 1,024-row boundary |
| 12 | Count of 32-rank jumps of at least 1,024 rows |
| 13–15 | Same three distance sums as 8–10 on the first range |

These are proxies for access patterns. A 1,024-row block contains 16 KiB of row payload. The start need not be page-aligned. A jump is not a measured cache miss.

## Learning the veto

The [learner](../../../crates/kasumi-query/makoto/ordering/learn.mkt) fits eight depth-three trees, each omitting a different pair of layouts. Each node examines observed cut values in feature order. Both children must have at least eight cases, and their combined value must beat the parent's by more than 250. A leaf votes for the bitmap if it has at least eight examples and positive value. Require six of the eight votes. This is a stability heuristic. The trees share many examples and agreement cannot be read as a calibrated probability.

Fit the same ensemble a second time using just features 0–7. This control omits the explicit order measurements. Its [audit](../../../crates/kasumi-query/makoto/ordering/audit.mkt) checks that zeroing coordinates 8–15 never changes this ensemble's votes on a test example. The primary policy samples only after an offer. The audit records all features and votes including those it would have skipped at runtime. All thresholds are fixed before scoring.

## Reading the files

Each test panel contains 128 queries. The original four use the [same times as F146](../savings/method.md). The last panel uses [fresh measurements](matched/raw.csv). The common timing files price each selection at its fixed execution time. They exclude all planning costs. A tie for fastest counts for every tied plan. The median files rerun the comparisons on fifth order statistics. Each detail file gives all executor choices, times and veto outcomes by query.

| Method in fixed-clock reports | Decision |
|---:|---|
| 0 | Primary order-aware veto |
| 1 | F146 unguarded shared tree |
| 2 | Same veto training without explicit order samples |
| 3 | Work-count rule |
| 4 | Wider use of the order-aware learner, including eligible queries with no offer |
| 5 | Perfect hindsight veto that takes the faster of F146 and work, retaining work on ties |

In [pooled results](cohorts-lower.csv), cohort 0 includes all panels, 1 the four archives and 2 the matched panel. Cohorts 3 and 4 are the original and shuffled halves of the matched panel. Cohorts 5, 6 and 7 include only offers from full scan, shortest posting and adaptive partition respectively. Cohort 8 removes only the original dispersed layout 17. Cohort 9 covers every offer. Groups overlap.

In paired runs the challenger is always the order-aware veto. References 3, 0 and 1 are original work, accelerated work with identical decisions and unguarded F146. All four plan, execute and digest all 1,563 words on each visit. Compared methods have identical visit counts, query sequence and direction in each trial. Policy positions and predecessors rotate. Start with eight cycles of 16 queries and double all methods together if any batch takes less than four milliseconds. Carry the cycle count into the next trial. Compare seventh-smallest times in each run of 13 trials. The paired ratio is the median of individual reference-to-challenger time ratios. A value above 100 in the scaled column favors the challenger. This statistic can disagree with the comparison of medians.

The host was [heavily shared](host.txt). Warm timings exclude constructing the resident indexes, service overhead and writes. The new paired data test order shifts under synthetic distributions. The repeated queries are not independent deployments.

## Frozen splits and verification

Of 256 calibration cases, 252 met the eligibility condition. The sum of the eight root support counts in the [frozen model](forest.mkt) is 1,764. Each eligible query contributes to seven trees. Every tree starts with feature 11, the count of adjacent posting pairs in different 1,024-row blocks at the 16 anchors. Seven trees use a cut of seven and one uses three. The remaining splits use the longer distance sum at lag 256, the first field's posting count, the winning score and one more use of feature 11. The benchmark retains the full feature computation on an offer. The control without these measurements starts with the total-to-score ratio in every tree.

Each node stores the feature, inclusive upper limit for the left branch, terminal vote and support. Feature 16 ends traversal. Terminal votes require support of at least eight. The [native acceptance contract](../../../crates/kasumi-query/makoto/ordering/policy.mkt) requires a bitmap proposal and six through eight votes for a switch. The checks cover fallback and valid executor IDs. They provide no assurance about future performance.

The release builds used unreviewed local evidence. In negative tests the trainer refused a truncated file, an altered query identity and an inconsistent third order statistic without emitting a model. The scorer rejected truncated input, a wrong decision, a changed query ID, a gain equal to the fee on an accepted offer, an ineligible vote, inconsistent accelerated and original work IDs, a different work ID in the timing file and a zero duration. The [build record](build.txt) includes these scorer checks. The fixed-time comparison also reproduced the original F146 totals on the two archived timing measures for each panel when replaying its decisions.

## Second fit by work winner

The [follow-up](design.md) was prompted by the original interleaved losses. It is exploratory. The first model recommended changes to adaptive scans based on the locality of a posting list those scans do not traverse. The second fit measures posting locality only when work selects the posting driver. It estimates a separate constant decision for full scans and adaptive partitions. The calibration labels, five-point reserve and wider eligibility remain unchanged.

For the driver, the [trainer](../../../crates/kasumi-query/makoto/ordering/threshold.mkt) tries each minimum number of crossings from zero through 16. For each candidate sum the signed benefit above the reserve over qualifying queries, grouping the two orders of each logical dataset together. Remove the largest positive group contribution before scoring. Require eight qualifying examples from at least three logical groups and a strictly positive remaining sum. Prefer the stricter threshold in a tie. The control uses a constant decision per work winner, with the same reserve, support and removal rule.

The [fitted rows](limits.mkt) contain threshold, score, accepted training count and number of supporting groups. A threshold of 17 rejects all offers. Both models rejected offers from full scans and adaptive partitions. The constant control admitted all 174 eligible drivers. The order-aware model admitted 121 from all eight groups with a threshold of eight. The early path therefore needs neither long-range samples nor measurements of the first field.

If the count in a prefix reaches eight, stop and switch. If even adding every unread pair would fall short, keep work. Both bounds follow from each remaining pair contributing either zero or one. The [runtime implementation](../../../crates/kasumi-query/makoto/ordering/early.mkt) inspects at most 16 pairs for an offered driver and zero pairs for other work winners. The trace lists actual pairs examined on offers. The second fit encodes each yes as 8 and each no as 0 for the existing decision interface. Its detail files use the primary schema with the new decisions. Method 2 now means the per-winner constant control. Method 4 uses the threshold on the wider set. Only the veto of F146 offers was timed end to end for this fit.

## Timing interruption

An app restart interrupted the third primary run on the original panel after five layouts. The entire partial file was discarded. The first two runs on both panels were retained. The original and matched third runs were then completed from the start. The host load changed across this boundary. See the [run log](host.txt). Each recorded comparison uses complete matched trials within a single run. Avoid comparing absolute times across models measured at different times.

## Is sampling the problem?

An offline [complete count](../../../crates/kasumi-query/makoto/ordering/census.mkt) checks the fraction of adjacent entries with IDs in different 1,024-row blocks over the entire shortest posting range. It compares 16 times the crossing count to the fitted threshold times the total number of adjacent pairs, using integer arithmetic. Only queries reaching a nonconstant decision in the fitted guard require this work. The diagnostic checks that all other selections and features agree with the compact replay.

The all-ranks files use method 2 for this complete count, replacing the compact model's constant control in those files only. The traces store the actual adjacent pair count, crossing count, early probe count and both outcomes. The execution-time estimates in these files exclude the expense of gathering the complete count. This tests the same feature at higher precision and cannot establish the usefulness of other physical-order features.
