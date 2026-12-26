# How much does earlier rejection save?

`respair` reads one F148 probe trace and one fixed timing table. Run it once for each timing statistic. Append `d` to get the 52 individual comparisons.

~~~sh
respair trace.csv panel-lower.csv
respair trace.csv panel-lower.csv d
~~~

Each pair compares the same range in adjacent layouts, with late rejection on the even layout and early rejection on the odd one. Only ranges 1 and 3 through 14 enter this comparison. Before printing, the program checks the query IDs, work winners, paired entry counts, hits, jumps, rejection-code changes, estimated changes, marginal estimates and bitmap forecasts. It checks both exact logical test counts against the formulas in the [probe design](../../../../../benchmarks/learned-scan/residual_cost/probe/layouts.md). The sampled counts obey the same relation to within one test after rounding.

## Reading the outputs

* `late` gives the even layout ID. Value 99 pools all pairs. Method 0 uses sampled driver features. Method 1 substitutes census features into the same cost function. Both keep the sampled bitmap forecast.
* `late_checks` and `early_checks` include the first predicate on each candidate. The absolute errors in the estimated checks and the independent estimate (`marginal_abs_error`) are sums over both sides, 104 queries overall. Divide by twice the number of pairs to recover mean absolute error. The same denominator applies to `time_abs_error_ps`.
* Faster means early rejection took less time in the driver. `order_hits` counts exact agreement of the three outcomes faster, tied and slower. `strict_order_hits` omits matching ties. Gains are late minus early. `gain_abs_error_ps` sums the absolute error in the saving over pairs. Divide by 52 for the pooled mean. Summary timings are in picoseconds. Individual measured timings are in nanoseconds.
* The two-executor check compares driver (4) with bitmap (3) directly, including when the experimental planner would choose a third arm. It uses neither a switching margin nor any fee. A tie chooses the driver. `work_correct_ids` uses twice the shortest-list length versus total postings with the same tie rule.
* `actual_flips` counts pairs with a change of winner. `strict_flips` excludes pairs with any clock tie. `flip_hits` requires a change and the correct direction. `false_flips` counts predicted changes where the winner stayed the same. `correct_ids` counts individual winner IDs. `fastest_picks` also credits a choice of bitmap on a clock tie. `both_correct` counts pairs with two correct IDs.

All costs exclude planning. The census is an offline diagnostic. A pair differs in field order as well as the observed number of predicate checks, so the timing difference does not isolate the cost of a single instruction.
