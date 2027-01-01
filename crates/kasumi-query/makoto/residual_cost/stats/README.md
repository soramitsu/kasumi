# Fixed executor timing replay

Build this package with Kamotsu. Give `resstats` one to six pairs of files, each consisting of a fixed timing panel followed by its matching planner choices. Append `d` for one row per query.

~~~sh
resstats times.csv choices.csv other-times.csv other-choices.csv
resstats times.csv choices.csv d
~~~

Each input has 128 ordered rows after the CSV header. The eight layouts run from 12 to 19, with query IDs 0 through 15. Both files must identify the same work-count winner. The accelerated work rule must choose that executor too. The program validates all inputs before printing results.

## Summary columns

Panel IDs start at 1 in argument order. Scenario 99 summarizes a panel. Panel 0 and scenario 99 together pool all panels. Each method has one summary row per group.

| Method | Choice |
|---:|---|
| 0 | priced |
| 1 | base |
| 2 | independent |
| 3 | rule |
| 4 | reads |
| 5 | census |
| 6 | Best switch to bitmap within the inspected queries |
| 7 | Best switch to bitmap on any query |

Methods 6 and 7 are hindsight bounds on the same timing table. Both keep work on ties. Method 6 considers a switch to arm 3 only where the recorded residual entry count is positive. This identifies the inspected queries because the policy requires at least 4,096 work units and even 100,000 directly covered rows account for only 1,563 units. Method 7 permits a switch on any query. The difference between their totals measures what the inspection rule leaves out. A stronger bound comes from choosing the fastest of all eight executors, recorded in `ideal_ns`.

The program prices each choice at the fixed execution time of that arm. Planning and measurement overhead are excluded. The `exact` count credits every tie for minimum time. The `within10` and `within25` counts include every exact choice and apply inclusive percentage thresholds. The `over2x` count includes only strict exceedances.

The `work_`, `base_` and `priced_` columns each compare the row's method to one reference. Among queries where the two selected **different executors**, the wins count how often the row's method was faster. For example, `work_wins` counts cases where the method beat work. Ties and losses use the same denominator. Each group of three counts sums to the number of switches. The gain and loss columns sum the corresponding time differences in nanoseconds, both positive.

## Detail columns

Each query retains the choice file's full row. The `winner` column gives the lowest executor ID tied for first, `ideal_ns` gives its fixed time and `fastest_count` gives the size of that tie. The final six columns give the times of methods 0 through 5 in order.
