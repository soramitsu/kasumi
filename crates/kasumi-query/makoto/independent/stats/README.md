# Independent-field timing replay

Build this package with Kamotsu. Give `indstats` one to seven pairs of files, each consisting of a fixed timing panel followed by its matching planner choices. Append `d` for one row per query.

~~~sh
indstats times.csv choices.csv other-times.csv other-choices.csv
indstats times.csv choices.csv d
~~~

Each input has 128 ordered rows after the CSV header. The eight layouts run from 12 to 19, with query IDs 0 through 15. The timing file uses the F148 fixed executor schema. The choice file has this header.

~~~csv
scenario,q,independent,sampled,legacy,rule,fast,wide,uniform,work_units,driver,entries,tests,changes,hits
~~~

Both files must identify the same work-count winner. The accelerated work rule (`fast`) must choose that executor too. The two F148 controls (`sampled` and `legacy`) can only keep work or choose bitmap. The new policies can select any of the eight executors. Each driver ID is at most 3. The test count is at most 400,000 and the other counts are at most 100,000. The program validates all inputs before printing results.

## Summary columns

Panel IDs start at 1 in argument order. Scenario 99 summarizes a panel. Panel 0 and scenario 99 together pool all panels. Each method has one summary row per group.

| Method | Choice |
|---:|---|
| 0 | Independent field distributions without sampling |
| 1 | F148 sampled residual costs |
| 2 | F148 independence estimate with index samples |
| 3 | Work-count rule |
| 4 | Wide independent estimate |
| 5 | Uniform variant |
| 6 | Faster of work and bitmap on every query |
| 7 | Fastest of work, independent and sampled on every query |

Methods 6 and 7 are hindsight bounds that use the fixed timings to choose. Both prefer work on ties. Method 7 breaks remaining ties in favor of independent. A stronger bound comes from choosing the fastest of all eight executors, recorded in `ideal_ns`.

The program prices each choice at the fixed execution time of that arm. Planning and measurement overhead are excluded. The `exact` count credits every tie for minimum time. The `within10` and `within25` counts include every exact choice and apply inclusive percentage thresholds. The `over2x` count includes only strict exceedances.

The `work_`, `sampled_` and `legacy_` columns each compare the row's method to one reference. Among queries where the two selected **different executors**, the wins count how often the row's method was faster. For example, `work_wins` counts cases where the method beat work. Ties and losses use the same denominator. Each group of three counts sums to the number of switches. The gain and loss columns sum the corresponding time differences in nanoseconds, both positive.

## Detail columns

Each query retains the choice file's full row. The `winner` column gives the lowest executor ID tied for first, `ideal_ns` gives its fixed time and `fastest_count` gives the size of that tie. The final six columns give the times of methods 0 through 5 in order.
