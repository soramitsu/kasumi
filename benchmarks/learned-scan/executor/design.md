# F145 · Can Kasumi learn to choose any executor directly?

F144 reached 102 of 128 fastest plans on the original data and 93 on the second panel. Even the best of its four actions could reach only 109 and 104. Test whether direct competition among all eight executors closes this gap while beating the work-count rule after paying for planning.

* Reuse the 192 full-information calibration cases from F142–143. Time all eight fixed executors on the 256 separate F144 training cases. These replace the four policy labels. Learn from paired per-query differences in relative execution costs. Exclude all test timings, hits and query or layout IDs from inference. Freeze the model before scoring.
* The original and shifted panels repeat F142–143 and F144 test layouts. Each panel has eight layouts of 100,000 rows with 16 queries per layout. Check transfer to eight additional layouts with new key domains. Rank on a common timing panel using the third smallest of nine batch averages, count ties as fastest, compare median sensitivity and report choices F144 could never make. Keep a simpler direct control.
* Compare paid selection plus exact bitmap execution against work counts, F144 and F143's locality model using 13 matched trials in each of three runs per layout. The goal is strictly lower median time than work counts for all eight layouts in every run. Also report the trial ratios and repeatability. Compare full answer masks. Warm resident data, already built indexes and summaries. Record load and keep conclusions separate from server performance.

## Attribution check

The plain control changes two things together. Also score two intermediate variants with the same frozen coefficients and existing fixed times. Enable the early choice with the original regression scores, then use the refined scores with the early choice disabled. This is a choice-only diagnostic. Keep all the original choices, test labels, coefficients and paid timings.

## Sensitivity after the first results

The exact-pick count on the original layouts changed when swapping the F143 labels for the previous F142 timing panel. Check how many predicates have any fastest executor in common across the two archives, including all ties. Count how often each method selects one of those common minima, and how often it beats work counts under both clocks. Apply the same diagnostic separately to the third and fifth order statistics of each panel. The latter use the same underlying observations. Neither check changes training or collects new timing data.
