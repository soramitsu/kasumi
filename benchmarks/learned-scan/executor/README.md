# F145 · Learning to choose an executor directly

**Direct selection avoided some expensive mistakes, but it missed the goal of beating work counts on every layout.** On the original eight layouts, only the one with four scattered fields won in all three runs. The new selector picked a fastest executor 102 times out of 128 there, one more than work counts. On the same queries with earlier timings it scored 90 against 96.

[Native Makoto](../../../crates/kasumi-query/makoto/executor/README.md) · [Design](design.md) · [Method](method.md) · [Frozen weights](trained.mkt) · [Reproduction](reproduce.md) · [Build checks](build.txt) · [Previous gate](../gate/README.md)

## Did the decisions pay for themselves?

Each panel has eight 100,000-row layouts with 16 queries each. A win means a strictly lower median duration across 13 matched trials, including planning, execution and reading every bitmap word. Each run repeats all eight layouts. The paired ratio divides reference time by direct time within each trial, then takes the median across 312 trials. Values above one favor direct selection.

| Panel and reference | Layouts won in runs 1, 2, 3 | Won all three | Wins / ties / losses in 24 layout comparisons | Median paired ratio |
|---|---:|---:|---:|---:|
| [Original](original/paired.csv) vs work | 3, 3, 7 | 1 | 13 / 2 / 9 | 1.00× |
| Original vs F144 gate | 2, 6, 4 | 1 | 12 / 2 / 10 | 1.00× |
| Original vs F143 sampled | 5, 5, 4 | 3 | 14 / 2 / 8 | 1.01× |
| [Shifted](shifted/paired.csv) vs work | 0, 4, 5 | 0 | 9 / 0 / 15 | 1.01× |
| Shifted vs F144 gate | 5, 4, 3 | 0 | 12 / 1 / 11 | 1.00× |
| Shifted vs F143 sampled | 3, 3, 4 | 0 | 10 / 1 / 13 | 0.97× |
| [Unseen](unseen/paired.csv) vs work | 4, 7, 5 | 1 | 16 / 0 / 8 | 1.15× |
| Unseen vs F144 gate | 4, 5, 5 | 2 | 14 / 0 / 10 | 1.08× |
| Unseen vs F143 sampled | 5, 5, 5 | 1 | 15 / 1 / 8 | 1.00× |

The [host](host.txt) was heavily loaded. On a 24-core machine the one-minute load averages exceeded 190 during the paired runs. The clock has millisecond resolution. Ratios near one and large differences in single runs give weak evidence of repeatable speedups. The timing excludes construction and assumes warm inputs. The server planner is unchanged.

## Why the average can mislead

On [original layout 17](original/lower-detail.csv), four dispersed fields make short posting lists expensive to follow. For query 8, work took the shortest list and spent 4.880 ms. F144 chose a full scan at 1.800 ms. Direct selection chose the covering bitmap at 0.167 ms. The bitmap was fastest in [both archives](original/earlier-lower-detail.csv). On this layout the selector won 34 of 39 paid trials against work with a median paired ratio of 2.11×.

On the three interleaved streams of layout 19, direct selection chose the driver for queries 8 and 9. Adaptive partitions beat it on both queries in both archives. The selector lost all three paid medians on this layout, with a median paired ratio of 0.67×.

Summing the fixed execution times over the original panel gives 4.785 ms for direct and 19.817 ms for work. Remove layout 17 and the comparison reverses to 2.304 ms for direct and 2.161 ms for work. The [per-layout report](original/lower.csv) shows the concentration. This calculation excludes planning.

## How much could a fixed decision predict?

[Two timing runs](original/archives-lower.csv) on the same original predicates agreed on at least one fastest executor in 111 of 128 cases, counting all ties. On the other 17, any single choice per query misses in at least one run. Even with hindsight, the ceiling for the two sets together is 239 exact picks out of 256.

| Method | Fastest in F142 | Fastest in F143 | Fastest in both | Beat work in both | Lost to work in both |
|---|---:|---:|---:|---:|---:|
| Direct | 90 | 102 | 78 | 8 | 10 |
| F144 gate | 92 | 102 | 82 | 6 | 5 |
| F143 sampled | 97 | 105 | 88 | 7 | 4 |
| Work | 96 | 101 | 83 | 0 | 0 |
| Plain regression | 97 | 104 | 83 | 7 | 3 |

With [median timings](original/archives-median.csv), only 88 queries shared a fastest executor across the two runs. The direct selector picked one on 56. This is an empirical limit for this pair of timing tables and identical choices in both. It says nothing about how predictable the workload would be on an isolated host.

## What changed when all eight executors could compete?

The [native trainer](../../../crates/kasumi-query/makoto/executor/bench/fit.mkt) saw all eight timings for 448 calibration queries. It learned to use a bitmap for narrow single-field cases and the shortest list for narrow multi-field cases. For the rest it ranked the eight executors together. It used an assumed 1.2 µs saving per early exit during training. The paired benchmark charged actual elapsed time. [All weights and both thresholds](trained.mkt) were frozen before scoring.

A **recovery** means the model chose a fastest executor when none of F144's four available actions did. The table counts ties as fastest and uses the third smallest of nine measured batch averages. Every panel has 128 queries. These counts exclude planning.

| Panel | Direct | F144 gate | F143 sampled | Work | Plain regression | Recoveries / unreachable |
|---|---:|---:|---:|---:|---:|---:|
| [Original](original/lower.csv) | 102 | 102 | 105 | 101 | 104 | 8 / 19 |
| [Shifted](shifted/lower.csv) | 89 | 93 | 90 | 86 | 91 | 4 / 24 |
| [Unseen](unseen/lower.csv) | 95 | 98 | 96 | 99 | 102 | 6 / 22 |

On the original panel, direct selection turned nine F144 misses into fastest picks and lost nine of F144's previous fastest picks. On the shifted panel it gained six and lost ten. On both panels, some gains were substantial. For example, there were no slowdowns greater than 2× the fastest plan on the original lower-quartile timings, compared with seven for work. Using [medians](original/median.csv) instead, there were 19 for direct and 23 for work. On [shifted medians](shifted/median.csv) direct fell to 73 exact picks against 76 for work.

### Separating the early choice from the learned rankings

For each variant the table gives the number of fastest choices and the sum of the fixed execution times in milliseconds. Only the normal direct selector was timed end to end against the references.

| Panel | Plain regression | Plain plus early choice | Refined ranking alone | Both together |
|---|---:|---:|---:|---:|
| [Original](original/variants-lower.csv) | 104 / 9.056 | 102 / 9.057 | 101 / 4.786 | 102 / 4.785 |
| [Shifted](shifted/variants-lower.csv) | 91 / 13.209 | 87 / 13.218 | 92 / 12.326 | 89 / 12.341 |
| [Unseen](unseen/variants-lower.csv) | 102 / 13.634 | 100 / 13.636 | 95 / 11.757 | 95 / 11.756 |

The refined scores account for most of the reduction in fixed execution cost. The early choices changed that cost by less than 0.02 ms on each panel. Measuring their savings in planning time would require comparing the two versions head to head. The plain regression scored the most exact hits on the unseen panel while incurring the highest total fixed cost of the five main methods.

## What transferred to new data?

The [unseen layouts](layouts.md) have disjoint numeric domains. Layout 16 contains repeated values and periodic runs of zeros. Direct selection matched a fastest executor on all 16 queries and won all three paid medians against work. On [query 14](unseen/lower-detail.csv), the covering bitmap took 125 µs and the work rule's fixed blocks took 188 µs.

Layouts 17 and 18 hold the same spatial data in two orders. Query 8 returned 2,282 rows in both. With shuffled IDs, every policy chose the shortest list. It visited 29,822 base rows and took 269 µs. The fastest bitmap took 100 µs despite processing 155,431 postings. In tile order, both direct and work chose adaptive partitions. They visited 15,980 rows and took 97 µs. A learned window, intersection and shortest list tied at 77 µs. The selector responded to physical order but missed both minima. See the [observed work and timings](unseen/raw.csv).

[Separate per-query measurements](unseen/summary.csv) including planning summed to 10.564 ms for direct and 13.982 ms for work. The [medians](unseen/sensitivity.csv) summed to 19.771 and 37.534 ms. These came from separate batches and cannot be subtracted from the fixed times to estimate planning cost. The noisy estimates even put the paid total below the selected fixed times for direct. The paired benchmark is the primary comparison.

## Recommendation

Keep the work rule as the baseline. A useful next test would learn when to override it for an expensive scattered lookup. Require a predicted saving large enough to pay for sampling and check that decision on new interleaved and shuffled data on a quiet host. The present results do not justify a server default.

All 3,072 query–executor combinations matched the complete full-scan bitmap and predicted work counters. The [unseen counts](unseen/counts.txt) also matched [independent enumeration](unseen/oracle.txt). The fit, all decisions, raw timing checks and reports reproduced from saved files.
