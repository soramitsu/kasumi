# F149 · What a common driver prediction misses

Build the standalone Makoto package with Kamotsu. Replay one [matched panel](../../../../../benchmarks/learned-scan/independent/depend/layouts.md) twice to check sensitivity to the choice of timing statistic.

~~~sh
indeffects panel-lower.csv trace.csv
indeffects panel-median.csv trace.csv
~~~

The first input uses the F148 fixed timing schema, with execution times in nanoseconds. The second input has these columns.

~~~csv
scenario,q,n,work,entries,driver,tests,changes,hits,jumps,true_tests,true_changes,true_hits,true_jumps,bitmap_ps,driver_ps,sample_ps
~~~

Both tables must contain 128 rows sorted by scenario 12–19 and query 0–15. The work winner in the trace must equal the timing table's heuristic ID. The four middle predictions describe the shortest-posting driver. Tests include the first field on every visited row. Changes count transitions in the first failing field or success code between adjacent driver entries. Jumps count transitions between blocks of 1,024 rows. The corresponding `true_` fields come from the offline census. Prices are picoseconds.

Each even layout is paired with the following odd layout for query 1 and queries 3–14. Before printing, the program checks that each pair has identical driver length and field ID, predicted tests, changes, hits and jumps, observed jumps and both independent prices. It also checks the actual test totals against the first-rejection formulas, that every aligned candidate matches and that some reflected candidates fail.

## Counts and prediction errors

* `aligned` gives the even layout ID. Value 99 pools all four groups. Each group has 13 pairs, the pool has 52. A pair has two observations.
* `entries`, `tests` and `hits` sum the common driver length and common predictions once per pair. The `aligned_` and `reflected_` columns sum measured counts on their respective sides.
* Each `_abs_error` sums absolute prediction errors over **both** sides. Divide by twice `pairs` for mean absolute error. The `_floor` columns sum the absolute differences between the two observed counts. This is the smallest total absolute error possible for any predictor forced to give both members of each pair the same count.

## Driver versus bitmap

Driver wins exact ties. Each comparison uses the two prices directly without a switching margin, a planning charge or reference to the work winner. The independent estimates are identical within each pair and therefore predict zero changes. The sampled comparison uses F148's sampled driver price against the **same** bitmap price as the independent comparison.

* `clock_ties` counts tied observations and `tied_pairs` counts pairs with a tie on either side. `actual_flips` counts changes in the winning ID, including `to_driver` changes from bitmap to driver. `strict_flips` excludes every tied pair.
* `sample_flips` counts predicted changes. Its three parts are `sample_flip_hits` for correct direction, `sample_false_flips` for changes when the winner stayed fixed and `sample_reverse_flips` for the wrong direction. `sample_strict_hits` counts correct changes among strict flips.
* `independent_correct` and `sample_correct` count individual observations where the selected executor was at least as fast as its rival. Both choices earn credit on a clock tie.

## Fastest of all eight and timing differences

* `fastest_ties` counts observations where multiple executors tied for first. `fastest_id_changes` counts pairs where the lowest winning ID changed. `fastest_set_changes` counts any change in the complete set tied for first. `disjoint_fastest` counts pairs without any common fastest choice. `unique_changes` requires different unique winners on both sides.
* `driver_faster`, `driver_ties` and `driver_slower` compare the reflected driver's clock with the aligned driver's clock. The final two columns give **twice** the median of the paired aligned-minus-reflected nanosecond differences for driver and bitmap. Divide by two for nanoseconds, preserving half-unit medians. Positive differences favor the reflected side.

Exit codes 1–5 indicate surplus arguments, input or schema failure, inconsistent work IDs, broken pair invariants or an unexpected pair count. The checker reads existing files and collects no timings.
