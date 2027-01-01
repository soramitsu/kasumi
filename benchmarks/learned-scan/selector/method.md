# How the plan selector was tested

## From queries to decisions

The [F141 benchmark](../partition/README.md) reported averages by layout. F142 measures and selects plans for individual queries. The same eight executors are available on every snapshot.

| ID | Executor | Work inspected before execution |
|---:|---|---|
| 0 | Full scan | All 100,000 rows |
| 1 | Single prediction, Kasumi's current learned policy | Narrowest predicted span and matching exceptions |
| 2 | Multidimensional range intersection | Joint windows including all qualifying exceptions |
| 3 | Covering bitmap index | Sum of posting counts |
| 4 | Shortest posting | Minimum posting count, with residual row reads for multiple predicates |
| 5 | Fixed partitions | Partial and fully covered rows in 128 equal-population blocks |
| 6 | Adaptive geometric partitions | Partial and fully covered rows in 128 data-dependent blocks |
| 7 | Adaptive plus intersection | The same two counts after clipping to plan 2's windows |

The [learned model](../../../crates/kasumi-query/makoto/selector/README.md) assigns a different set of weights to each executor. It sees no workload identifiers, timing history for the current query, result counts or base rows. Its features include posting cardinalities obtained from binary searches on the packed keys and non-executing tests of the candidate spans and boxes. The work-only rule charges a unit per row or posting and one unit per 64 directly covered IDs rounded up. Neither choice can change the query's filtering semantics.

**Training** uses the twelve original F141 layouts, eight queries per layout. Four queries are F141 positions 1, 8, 15 and 22. Four more cover the full domain, a point, a narrower interval and a broad interval. The [calibration measurements](train.csv) contain 768 plan and query pairs. Selection is disabled during this phase and the two decision columns are placeholders. Only lower-quartile durations are imported as targets. The trainer regenerates all features from the snapshots. [Frozen weights](fitted.mkt) require eight rows of eight u64 values, or 512 bytes.

**Testing** uses [eight new layouts](layouts.md) with different coordinate domains, 16 queries each. The [audit](predictions.csv) gives every predicted time and the feature vector used to generate it. Before timing, all 1,792 plan and query pairs across both phases are checked for exact agreement between predicted work counts and executor counters. Every bitmap word is checked against a full scan. The [holdout counts](counts.txt) are also enumerated by independent code.

## Timing boundary

All paths start with the query bounds and catalog structures already available. For 100,000 rows the available plans need sorted postings at 800,000 bytes and a learned summary at 1,176 bytes per active field, plus 5,120 bytes each for the two partition tables. These logical sizes exclude scratch space, source rows and results. [F141](../partition/setup.csv) measured construction separately. Collecting calibration timings also costs time and requires evaluating every plan on the training queries. This experiment assumes these costs are amortized.

The [raw test file](raw.csv) contains 11 rows per query. Rows 0–7 time fixed executors. Row 8 recomputes the learned decision and runs the chosen executor every iteration. Row 9 does the same for the work-only control. Row 10 isolates the learned decision and consumes its plan ID. Row 10's work columns describe the chosen plan from the untimed preflight. The isolated timer reads only metadata. Every execution timer includes mask clearing, exact filtering, all plan-specific work and a rolling digest over the 1,563-word result. The timed selector runs the unmodified executor after selection, so some planning work is repeated. No results, features or decisions are cached across timed calls.

The benchmark rotates the arms through nine batches per query. To make the millisecond clock useful for fast queries, it repeats each call a fixed number of times per batch. The untimed preflight sizes batches using `floor(5,000,000 / (1,700 + work))`. Here work is reads plus postings, or reads plus one unit per 32 fully covered IDs for partitioned paths. The decision alone uses 4,096 repetitions. A batch reporting zero elapsed milliseconds retries with twice as many repetitions. Preflight counts are never passed to the chooser. The same query repeats within a batch, favoring warm caches.

Each duration is elapsed milliseconds converted to nanoseconds and divided by repetitions, rounded to nearest. The primary statistic is the third smallest of nine durations. The fifth is the median sensitivity check. Both include host scheduling delays. The [host load](host.txt) was high and batches could be short. Timing ranks are measurements on this machine, with no claim of statistical significance or server latency.

## Reading the reports

The [verifier](../../../crates/kasumi-query/makoto/selector/verify/src/main.mkt) checks order, timing statistics, counts and agreement between the selected plans and control counters. It produces [lower-quartile](lower.csv) and [median](median.csv) panels. The [reporter](../../../crates/kasumi-query/makoto/selector/report/src/main.mkt) summarizes them by layout and over all 128 queries in row 99.

* `best_arm` is the fastest single executor for the entire panel. `ideal_ns` adds the fastest measured executor for each query, chosen in hindsight. These quantities exclude any decision overhead.
* `picked_ns` and `heuristic_ns` add the measured fixed-executor times indexed by the learned and work-only choices. `selector_ns` and `baseline_ns` are independently timed totals including the decision. Scheduling variation means subtraction between these totals cannot reliably isolate overhead. Use the dedicated `decision_ns` measurement.
* `exact` counts selections of any tied fastest executor. `within10` and `within25` include exact selections. The per-query slowdown percentiles use the ratio of the chosen arm's fixed-executor time to the fastest. Ratios ending in `x100` encode 1.00× as 100. `selector_within25` uses the independent end-to-end measurement.
* `pick0` through `pick7` count learned choices. `win0` through `win7` count fastest plans with ties resolved by lower ID. `different` counts disagreements between the learner and rule. `pick_faster` and `rule_faster` compare only their underlying executors on those queries.
* [Stability](stability.csv) compares lower-quartile and median winners, and also compares the second fastest batch in the first four against the second fastest in the last five for each executor. Its final row totals the agreement columns. This is a repeatability check, without retraining.

The stability file also gives an exploratory comparison for queries where both subsets identify the same winner after tie breaking. The `stable_pick` and `stable_rule` fields credit either choice if tied for fastest in both subsets of those queries. The two `both25` columns count choices within 25% of each subset's fastest plan across all queries.
