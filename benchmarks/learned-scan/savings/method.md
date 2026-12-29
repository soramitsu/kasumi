# How F146 learns the value of a switch

[Plan and follow-up](design.md) · [Native Makoto code](../../../crates/kasumi-query/makoto/savings/README.md) · [Reproduction](reproduce.md)

## Training data

Each row consists of one range conjunction over an immutable snapshot of 100,000 records, with one to four active fields. All eight fixed execution times are available during fitting. The 448 calibration queries come from [F142](../selector/train.csv), [F143](../scatter/extra.csv) and [a new run](calibration.csv) of all eight executors on F144's 256 training queries. The latter uses the F145 calibration program. The meter rotates the eight arms through nine batches, stores the elapsed milliseconds and repetitions and consumes the entire bitmap on each call. The initial number of visits is floor(1,650,000 / (1,600 + work)). The meter doubles a batch when the clock reads zero. Full bitmap agreement is required before timing.

The [trainer](../../../crates/kasumi-query/makoto/savings/bench/fit.mkt) verifies the panel dimensions, row identities and third and fifth order statistics against all recorded batches. Only the third smallest per-call time enters the fit. This yields 3,584 labels over 40 layouts. Reconstruct the planning inputs from the training records and ranges. Check the accelerated work winner and score against all eight reference scores on each example. The selector cannot inspect durations, query IDs, layout numbers, document bodies or result counts at inference.

## Estimating incremental savings

Let W be the original work winner, w its score, and T the fixed executor time in nanoseconds. For a candidate A, first compute the following per-query signed rate. Division truncates toward zero.

    r(A) = clip(1000 × (T(W) − T(A)) / (2000 + w), −3000, 3000)

Set r to zero at w = 0. Padding reduces the influence of very small queries and clipping limits the effect of individual scheduling delays. The stored rate has a 4,000 offset to allow unsigned arithmetic. The unshifted unit is one thousandth of a nanosecond per work unit. These are regularized forecasts of benefit. They are not unbiased time estimates.

For each node and each of the eight alternatives, subtract 80 units per example from the sum of its rates. Abstention has value zero. A candidate needs a strictly positive value to replace abstention. The trainer exhausts the observed inclusive cut positions over sixteen features and chooses the largest increase in the sum of the two children's best values. It requires ten examples per child and improvement strictly above 1,000 rate units. It stops at depth three. The fitted leaf forecasts its winning excess divided by the number of observations plus eight. This shrinks estimates from small samples. A duplicate recommendation leaves W unchanged. The reserve, shrinkage, cap, minimum support and depth are design choices.

| Feature IDs | Available measurements |
|---|---|
| 0–6 | Work winner, field count, winning score, shortest posting count, total posting count, first posting count, joint learned window size |
| 7–8 | Partial and fully covered blocks in an evenly spaced sample of eight fixed summaries |
| 9–10 | Total and shortest posting counts divided by the winning score |
| 11 | Estimated fraction of adjacent updates to the same bitmap word |
| 12–14 | Estimated line, page and storage-bank transition fractions on the shortest list |
| 15 | Joint window size divided by winning score |

Ratios are floored in thousandths, with zero returned for a zero denominator. Locality features use up to 16 adjacent posting pairs per active range. Ties on shortest posting count choose the first field.

## Pricing the decision

Use a two-stage policy. Group the calibration queries by W. Within each group, average the realized rate of the fitted policy, including wrong proposals and a zero for each abstention. Add eight zero observations and floor negative estimates at zero. The same calibration data estimated both stages, so the opportunity estimate can be optimistic. The [saved tree and opportunity rates](decisions.mkt) are frozen before evaluation.

1. Multiply W's opportunity rate by w and divide by 1,000. If this forecast cannot cover a further decision, return W immediately.
2. Otherwise evaluate the tree. Convert the leaf rate to ns using w in the same way. Require a distinct alternative whose forecast strictly exceeds the measured inspection charge. Any tie retains W.

The price is compared independently at the two decision points. A query incurs one inspection at most. The final check is a conservative rule requiring the whole proposal to pay for itself, even after the forecast has been computed. It can decline a small positive execution saving. The zero-charge control uses the same forecasts and a price of zero at both steps.

The [reduced meter](fees.mkt) times 1,048,576 forced checks per batch. The [full meter](charge.mkt) times 65,536. An initial 8,192-visit full batch and a 131,072-visit reduced batch produced zero elapsed time. Those incomplete measurements were discarded. Each meter repeats all sixteen query positions with rotating starts and consumes a digest of the resulting decisions and gains. Posting bounds and the winning work metadata are prepared outside this timer. Each of the 16 calibration layouts contributes its third smallest of nine batch durations. For each arity, average the middle two of four layout values, convert to ns per visit, and round to the nearest integer. The executable rechecks the prices against the stored batches.

| Active fields | Reduced check, ns | Full check, ns |
|---:|---:|---:|
| 1 | 4 | 61 |
| 2 | 5 | 122 |
| 3 | 8 | 572 |
| 4 | 4 | 1,640 |

These warm, forced loops estimate marginal cost with repeated data. Their control flow and cache behavior can differ from a live query stream. They do not price building or maintaining an index. The paired runs separately time all actual work, including the initial check, execution and consumption of 1,563 output words. Never subtract the forecast charge from observed time.

The shared tree only uses three features. A startup check verifies the allowed coordinates before the reduced implementation runs. The complete feature calculation is retained in the audit, which requires the same proposal. The [work-count implementation](../../../crates/kasumi-query/makoto/savings/quick.md) can stop counting candidates after their partial score reaches an earlier winner. The early flag records this condition, which can also fire on the final block. It does not count learned overrides.

## Exploratory fit by starting executor

After seeing the original panel's errors, fit a [separate tree](separate.mkt) for each work ID. Other calibration examples are excluded from that tree. Keep the same objective and features and require ten observations even for the root. The [alternative trainer](../../../crates/kasumi-query/makoto/savings/bench/stratify.mkt) changes grouping only. The second selector conservatively runs the full feature extraction on inspection and uses the full prices metered on the shared tree. Its own traversal costs can differ. It receives separate end-to-end trials on the original panel. It was frozen before timing labels were available for the fourth panel. Results on the first three panels are exploratory.

## What each report measures

The original panel uses [F143 clocks](../scatter/lower.csv) with [F142](../selector/lower.csv) as a sensitivity check. Shifted uses [F144's fresh layouts](../gate/fresh/panel-lower.csv) and spatial uses [F145's unseen layouts](../executor/unseen/panel-lower.csv). The [fourth panel](layouts.md) uses [new clocks](new/raw.csv) and [independent counts](new/oracle.txt). Each has eight layouts with 16 queries each. Repeated layout IDs refer to separate datasets.

The common timing tables charge the selected plan the same fixed executor time across methods. No planner overhead is included. A tie for the minimum counts as exact. The faster and slower columns require a strict time difference against work. For method 0, `expected_ns` sums pre-inspection forecasts for skipped queries and final forecasts for inspected queries. `charge_ns` sums listed prices on all queries, while `inspected_charge_ns` sums estimated fees on checks actually requested. Only `accepted_expected_ns` sums predictions for changes of executor. The paid and free decisions can agree even when the number of inspections differs.

The paired trial files compare complete streams. Each policy handles the same 16 queries with the same visit count, direction and starting query. Policy order balances positions and immediate predecessors every four trials. Begin with eight cycles and double all four together until each batch takes at least four milliseconds. Repeat 13 times per run in three runs. All policies replan every visit. Check full bitmaps before timing and matching digests on matched batches. The strict median criterion compares the seventh smallest per-query duration for each policy. The paired ratio divides reference time by challenger time separately in each trial, rounds to hundredths, then takes the median. Ratios above one favor the challenger. These two summaries need not agree. Row 99 pools the layouts.

In `paired.csv`, the challenger is the paid selector. References 3, 0 and 1 mean original work, accelerated work and F145. In `isolation.csv`, reference 3 compares accelerated work against original work and reference 0 compares paid against accelerated work only on layouts with no changed executor. Row 99 for that comparison pools only those layouts.

The host was shared. [Load averages](host.txt) rose during calibration and were high through the benchmark. The timing clock has millisecond resolution. Treat small differences as inconclusive. The tests concern warm resident data with all structures available. They omit construction, updates, network and serialization costs.

## Verification scope

Five native decision examples agreed with the interpreter. The [release build record](build.txt) includes local evidence replay for the library and experiment programs. The builds used `--unreviewed`. In particular the [decision contract](../../../crates/kasumi-query/makoto/savings/src/payoff.spec.mkt) checks the strict comparison and valid fallback. There is no proof that the selected executor will be fastest. Bitmap and work-score equivalence here are checked on the supplied cases.

A truncated calibration file, a wrong first query ID and an altered lower quartile each made the trainer exit with code 1 and no model. Changing the accelerated work choice in the first original test row made the scorer exit with code 5. Truncating the second original timing file made the paired aggregator exit with code 2. Both rejected reports were empty.
