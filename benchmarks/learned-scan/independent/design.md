# F149 · Estimating residual work from single fields

[F148](../residual_cost/README.md) obtained 588 fastest choices on 768 queries from independent field probabilities, two fewer than sampling rows. That control still constructed a row sample and retained measured transitions between blocks of rows. The bitmap estimate also sampled posting pairs. F149 asks how much survives when the query planner skips both samples. It reuses the 608-case fit and holds the original work rule, executors, eligibility and override margin fixed.

## From endpoints to prices

For field *i*, the difference between the two sorted ranks gives its exact range count, floored at zero. Divide by 100,000 for its global pass probability *pᵢ*. When scanning the shortest posting list, set its field probability to one because every candidate passes that test. Keep the comparison in the original predicate order. Scan variants use the unconditional probabilities even inside partial leaves.

Starting at *r₀* = 1, use *rᵢ₊₁* = *rᵢ pᵢ* as the probability of reaching the next test. The probability of stopping on field *i* is *rᵢ − rᵢ₊₁*. Success after all fields is a separate stop code. For *R* candidate bodies, the [estimator](../../../crates/kasumi-query/makoto/independent/src/prior.mkt) uses the following expectations.

| Feature | Estimate |
|---|---|
| Candidate reads | *R* from the winning work computation |
| Field checks | *R* times the sum of the reach probabilities before each predicate |
| Result writes | *R* times the final survival probability |
| Changes in stop code | max(0, *R* − 1) times one minus the sum of squared stop probabilities, including success |
| Driver block changes | Number of candidate edges times the field's global fraction crossing a 1,024-row boundary |
| Sequential block changes | Floor of *R* / 1,024, ignoring discontinuities between spans |
| Same-word bitmap updates | Sum over fields of the number of edges in each range times the field's global fraction sharing a word |

The [fixed-point arithmetic](../../../crates/kasumi-query/makoto/residual_cost/features.mkt) rounds probabilities to units of 1/100,000 and scales counts to nearest integers. The first check is included in the per-read rate. The transition formula also assumes independence between consecutive stop codes. Concentration in one part of a posting list, correlation between predicates, and runs of identical failures can each violate a different assumption. Global ordering counters are computed without a record fetch. The independent probabilities never justify skipping a predicate during execution.

Only multi-field queries with at least 4,096 units of work and total postings at most five times that work qualify. Full scan, driver, fixed partition and adaptive partition can switch to the covering bitmap if the predicted saving exceeds 2 μs plus 5% of the estimated bitmap cost. An offline variant prices all eight at 1,024 units or above. Another replaces the eight ordering counters with their rounded expectations under a random permutation. Both are fixed-time comparisons.

## Controls and timing

Use six archived panels of 128 queries and a [seventh panel](depend/layouts.md) with four new pairs of layouts. The archived panels have informed earlier experiments. The new pairs deliberately test dependence. Neither collection represents production frequencies. The [fixed replay](../../../crates/kasumi-query/makoto/independent/stats/README.md) credits all ties for fastest and compares both the third and fifth order statistics of nine trials. Fixed timings exclude planning. Only the times for the eight fixed executors enter those comparisons.

The paid test uses the [same paired protocol as F148](../residual_cost/design.md) on the original eight layouts and the new pairs. Each trial executes all four policies over the same cyclic 16-query stream, rotating policy order, direction and starting query. All four replan, execute and digest the full 1,563-word result on every query. The test compares digests and increases the common repeat count until every batch takes at least 4 ms. The metadata build is an additional snapshot cost, timed over 128 constructions with counter checks and a running digest. Common preparation of indexes and partitions is excluded.

| Raw name | Policy | Reference ID |
|---|---|---:|
| fast | Accelerated work, same executor as the original rule | 0 |
| base | F148 sampled residuals | 1 |
| paid | Independent fields with ordering counts | 2 |
| rule | Original work count | 3 |

Require a strictly lower median time in each of three runs of 13 trials per layout. The paired ratio divides reference time by independent time within each trial. The median of those ratios can disagree with a comparison of run medians. Same-choice gains can come from quicker planning or timing noise. Only changed executors give evidence of improved selection. One-off queries also have to absorb the summary build if those counters are missing.
