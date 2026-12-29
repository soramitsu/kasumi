# F150 · Residual error and driver pricing

From the package directory, use the native Makoto release build. The program reads existing files and collects no timings.

~~~sh
kamotsu --package . build --release --unreviewed
target/release/jointerrors panel-lower.csv trace.csv
target/release/jointerrors panel-median.csv trace.csv p
~~~

Use one set of fixed executor clocks and the matching 25-column audit trace. Both CSVs must have a header, 128 queries sorted by scenario 12–19 and query 0–15, and matching work-rule executor IDs. The trace header is

~~~csv
scenario,q,n,work,entries,driver,tests,changes,hits,jumps,true_tests,true_changes,true_hits,true_jumps,bitmap_ps,driver_ps,independent_ps,prior_tests,prior_changes,prior_hits,pooled_ps,pooled_tests,pooled_changes,pooled_hits,sampled_ps
~~~

Tests include the first field on each candidate. Changes count differences between the stop codes of adjacent driver entries. A stop code identifies the first failed field, or success. Hits count successful entries. Prices are picoseconds. The fixed clocks use nanoseconds.

## Groups and methods

Each row starts with `scope,scenario,method`. Scope 0 covers all multi-field observations, including controls, with one row per layout and method. Scenario 99 pools the observations in a scope. Single-field cases contribute zero observations.

Optional argument `p` adds scope 1. This pairs each even layout with the following odd layout on query 1 and queries 3–14. The even ID names each group of 13 pairs. Scenario 99 includes 52 pairs and 104 observations. The program checks that each pair shares the field count, candidate count, driver ID, three independent count predictions, and independent driver price. It allows different observed results, driver block changes and bitmap prices.

| Method | Driver price | Count prediction source |
|---:|---|---|
| 0 | Joint | `tests,changes,hits` |
| 1 | Independent | `prior_tests,prior_changes,prior_hits` |
| 2 | Pooled | `pooled_tests,pooled_changes,pooled_hits` |
| 3 | Sampled | No count columns supplied |

## Reading the scores

* `entries` counts all driver candidates across `observations`. The three `true_*` fields sum observed counts. The three `*_abs_error` fields sum the absolute differences between predicted and observed counts. Divide by `count_rows` for a mean. Method 3 has zero count rows and its count diagnostics are unavailable.
* The driver competes directly with the bitmap using the same bitmap estimate for each method. This diagnostic omits the planner's gate, reserve and planning time. The driver wins exact ties in prices and clocks. `predicted_driver` and `measured_driver` count the corresponding wins. `correct` credits either choice on a clock tie. `price_ties` and `clock_ties` count tied observations.
* `chosen_ns` and `best_ns` sum the fixed times of the chosen plan and the faster of these two executors, respectively.

Pair diagnostics below are zero in scope 0.

* `actual_flips` counts changes in the clock winner from the even layout to the odd layout. `tied_pairs` counts pairs with a clock tie on either side. `strict_flips` excludes those pairs. `predicted_flips` splits into `flip_hits` with the right direction, `false_flips` when the measured winner stayed fixed, and `reverse_flips` with the wrong direction. `strict_hits` counts recovered strict flips.
* `same_prices` requires both the driver and bitmap prices to agree between partners. `same_counts` requires equality of all three count predictions. The two `strict_flips_same_*` columns restrict the strict flip count to those cases. `different_true_hits` counts pairs with different observed hit counts.
* For each metric, `same_*` counts individual equal estimates. The corresponding `*_floor` sums the absolute gaps between observed counts on those pairs. A common prediction must incur total absolute error at least that large by the triangle inequality. `triple_*_floor` includes only pairs with identical predictions for all three metrics. `all_*_gap` uses all pairs regardless of predictions, giving a comparison point for an estimator constrained to identical predictions everywhere.

The program checks the panel before emitting results. Exit codes 1–5 indicate an invalid option, an input or schema error, mismatched work IDs, inconsistent pairs or a pair count other than 52.
