# F150 · Replay joint-field plans against fixed executor timings

Build this native Makoto package with Kamotsu. Pass one to eight pairs of files in panel order. Each pair gives a fixed timing panel and choices on those queries. Append `d` to request one row per query.

~~~sh
jointstats times.csv choices.csv other-times.csv other-choices.csv
jointstats times.csv choices.csv d
~~~

## Input

Each file contains a header and 128 rows sorted by scenario 12–19 and query 0–15. The timing file uses the [F149](../../../../../benchmarks/learned-scan/independent/README.md) schema. Only the eight fixed executor columns from `full` through `hybrid` determine costs. Planning overhead is excluded. The choice file uses this header.

~~~csv
scenario,q,joint,sampled,independent,rule,fast,wide,pooled,work_units,driver,entries,tests,changes,hits
~~~

Both inputs must agree on the work winner. `fast` must match `rule`. Each of `joint`, `sampled`, `independent` and `pooled` can keep work or select the bitmap (executor 3). The `wide` variant can select any executor. The last six columns record work units, the driver field ID and predicted driver costs in counts. The field ID is 0–3. Tests include the first predicate and may reach 400,000. The other counts cannot exceed 100,000. All inputs are validated before output. The same 128 query IDs recur across panels, so always keep each pair of files together.

## Summary

Panel IDs start at 1 in argument order. Scenario 99 summarizes a panel. Panel 0, scenario 99 pools all panels. Each group has a row per method.

| Method ID | Choice |
|---:|---|
| 0 | Joint field estimates |
| 1 | F148 sampled residuals |
| 2 | F149 independent fields with ordering counters |
| 3 | Work-count rule |
| 4 | Joint prices across all eight executors |
| 5 | Pooled joint estimates without stratification |
| 6 | Faster of work and bitmap |
| 7 | Fastest of work, joint and independent |

Methods 6 and 7 use measured times in hindsight. Both favor work on a tie. Method 7 breaks remaining ties in favor of joint. The all-executor lower bound on execution time is `ideal_ns`.

The `exact` count credits all ties for minimum time. The `within10` and `within25` counts include all exact choices and use inclusive percentage thresholds. The `over2x` count includes only strict exceedances. `picked_ns` sums the measured execution time of the chosen executor.

The `work_`, `sampled_` and `independent_` columns compare each method to the corresponding reference. A switch means the two methods selected different executors. For example, `independent_wins` counts switches where the row's method beat F149. Wins, ties and losses sum to the number of switches. Gains and losses are summed separately as positive nanoseconds.

## Detail

Each row retains all choice columns. The `winner` column gives the lowest executor ID tied for first. The `ideal_ns` column gives its execution time and `fastest_count` gives the tie size. The last six columns give the execution times for methods 0–5.
