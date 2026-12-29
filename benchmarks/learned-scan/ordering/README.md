# F147 · When can Kasumi trust a predicted bitmap saving?

**Physical order affected the cost of switching, but the learned checks rejected too many useful switches.** Keep the work-count planner as the default. Neither model won consistently across all eight original layouts. The eight-tree check selected a fastest executor on 481 of 640 queries, compared with 464 for work and 494 for F146. Taking away the explicit order measurements improved the eight-tree result to 487.

[Native Makoto](../../../crates/kasumi-query/makoto/ordering/README.md) · [Design and follow-ups](design.md) · [Method](method.md) · [Reproduce](reproduce.md) · [F146](../savings/README.md)

## What changed when the records moved?

Four [new matched pairs](matched/layouts.md) put the same records in their original order and a shuffled order. Each pair received the same 16 predicates after translating the domain. The existing F146 selector proposed switching to a bitmap on 24 of those 128 queries.

| Proposed changes on matched layouts | Faster than work | Slower than work | Faster at the median | Slower at the median |
|---|---:|---:|---:|---:|
| Original physical order | 0 | 5 | 0 | 5 |
| Shuffled order | 19 | 0 | 17 | 2 |

The [primary timing measure](cohorts-lower.csv) uses the third smallest of nine fixed executor timings, with a [median sensitivity check](cohorts-median.csv). The eligible queries changed with the physical order. All five original-order cases came from the plateau data. The counts alone cannot isolate ordering from changes in the work winner or query mix.

One [matched example](compact-run/matched/lower-detail.csv) shows the reversal directly. Query 9 on layouts 16 and 17 had the same 8,097 qualifying records. On plateaus the adaptive scan took 77 µs and the bitmap 250 µs. After shuffling, work chose the shortest posting list at 227 µs and the bitmap took 83 µs. The compact guard blocked both switches. Its veto saved time in the first case and cost time in the second.

## Fastest choices across panels

The four archived panels were familiar from F146. Both new fits were frozen before the fixed executor timings on the matched panel were collected. The second fit was exploratory and had access to the first model's paired results. The common timing table charges each selector the fixed execution time of its chosen plan, excluding the cost of choosing.

| Policy | Archived / 512 | Matched / 128 | All / 640 | At median / 640 | Fixed sum, ms |
|---|---:|---:|---:|---:|---:|
| Work count | 389 | 75 | 464 | 409 | 112.827 |
| F146 | 401 | 93 | 494 | 433 | 66.883 |
| Eight trees with order | 396 | 85 | 481 | 421 | 88.194 |
| Eight trees without order samples | 401 | 86 | 487 | 424 | 80.967 |
| Separate decisions by executor with order | 395 | 84 | 479 | 420 | 93.628 |
| Separate decisions by executor without order samples | 404 | 90 | 494 | 438 | 76.040 |
| Perfect veto with hindsight | 412 | 94 | 506 | 447 | 63.481 |

The last row takes the faster of F146 and work on each query. It bounds what any veto could achieve with these offers. F146 kept work on 577 queries. No veto can change those. The [eight-tree fit](cohorts-lower.csv) stopped 11 bad switches and 18 good ones. The [per-executor fit](compact-run/cohorts-lower.csv) stopped 17 bad switches and 24 good ones. Within that fit, adding only the order threshold improved five choices and slowed 17 compared with its constant control. The median comparison was [three improvements and 19 losses](compact-run/cohorts-median.csv).

Allowing switches outside the F146 offers gave 481 fastest picks for the trees and 479 for the second fit. It reduced their fixed sums to 78.337 and 85.284 ms respectively. Neither wider policy was timed end to end.

## What the original eight layouts show

The [primary model](forest.mkt) can turn down a bitmap switch proposed by [F146](../savings/README.md). All eight trees first ask whether adjacent IDs in the shortest posting range cross a 1,024-row boundary often enough. They learned their own cutoffs from 256 calibration queries across eight pairs of physical orders. They kept all three helpful switches on dispersed fields and vetoed just one of five costly switches on interleaved streams. The other four would have replaced an adaptive partition scan. That scan never follows the sampled list.

The [second fit](limits.mkt) learns separately by starting executor. It keeps the work choice on full scans and adaptive partition scans. It switches from the shortest-posting executor to the covering bitmap only when F146 proposes it and at least **8 of 16** adjacent pairs lie in different 1,024-row blocks. It stops once it has seen eight crossings or nine non-crossings. This follow-up reused the original timing results to decide what to test. Its threshold was fitted on the calibration layouts.

| Original layout | Work | F146 | Eight trees | By executor | By executor without samples |
|---|---:|---:|---:|---:|---:|
| 12 Ordered square | 11 | 11 | 11 | 11 | 11 |
| 13 Recurring clusters | 16 | 16 | 16 | 16 | 16 |
| 14 Noisy clocks | 15 | 15 | 15 | 15 | 15 |
| 15 Parabolic path | 11 | 11 | 11 | 11 | 11 |
| 16 Permuted ticks | 16 | 16 | 16 | 16 | 16 |
| 17 Four dispersed fields | 8 | 11 | 11 | 11 | 11 |
| 18 Quantized clocks | 11 | 11 | 11 | 11 | 11 |
| 19 Interleaved streams | 13 | 9 | 10 | 13 | 12 |
| **Fastest picks out of 128** | **101** | **100** | **101** | **104** | **103** |

Every cell counts ties for fastest under the third-smallest of nine measured executor times, with 16 queries per layout. See the [primary](original/lower.csv) and [second](compact-run/original/lower.csv) comparisons. On layouts 13 and 16 work already selected a fastest executor every time. On six layouts F146 made no offers, so a veto could not improve the choice. The second fit reached the best possible result for a veto on this timing table. It inspected [37 pairs](compact-run/original/trace.csv) across the entire panel, using 9, 8 and 8 on the dispersed queries and 12 on interleaved query 11.

Of the 1.810 ms lost by F146 on interleaved data, 1.563 ms was avoided simply by learning which starting executor to leave alone. Measuring order accounted for the remaining 0.246 ms, on [one query](compact-run/original/lower-detail.csv). The three dispersed switches saved 9.027 ms. The second fit reduced the fixed execution sum from 19.817 to 10.789 ms compared with work counts. Removing the dispersed layout leaves both at 2.161 ms. These sums exclude planning. At the [median](compact-run/original/median.csv) one of the five vetoed switches would have helped.

## What the 16 samples missed

[Counting all adjacent ranks](all-ranks/cohorts-lower.csv) changed only one of the 640 compact decisions. On [matched raster 13, query 7](all-ranks/matched/trace.csv) the sample had eight crossings in 16 pairs and the full range had 12,770 in 29,999. The sampled decision kept the faster bitmap. A complete count would have vetoed it.

A low crossing rate can still hide expensive work. On [shuffled meter data, query 9](all-ranks/new/trace.csv), the shortest posting list traversed a field with just ten distinct values. The index sorts equal keys by row ID. Only 391 out of 39,999 adjacent pairs crossed a block boundary. Both checks vetoed the bitmap. The [driver took 400 µs and the bitmap 125 µs](compact-run/new/lower-detail.csv). A sequence of nearby addresses can still require many record reads and predicate checks. A better cost estimate would need to account for those costs as well.

## Which timing wins repeated?

All methods replan, execute and consume the complete output. Each count is the number of layouts, out of eight, with strictly lower median time in each of three runs of 13 trials. The first three columns give single-run wins against original work. The accelerated control computes the same work decision with less repeated planning.

| Model and panel | Run 1 | Run 2 | Run 3 | All vs work | All vs accelerated work | All vs F146 |
|---|---:|---:|---:|---:|---:|---:|
| [Eight trees on original](original/paired.csv) | 4 | 6 | 2 | 1 | 1 | 2 |
| [Eight trees on matched](matched/paired.csv) | 7 | 7 | 7 | 5 | 1 | 3 |
| [By executor on original](compact-run/original/paired.csv) | 5 | 3 | 4 | 1 | 2 | 3 |

For the simpler per-executor check, only the dispersed layout beat original work in all three runs. It won 28 of 39 individual trials there, with a median paired work-to-policy ratio of 1.45. On interleaved data it beat F146 in every repeat, but the work-count rule already made the same decisions. It beat work in just 18 of those 39 trials.

On the original panel the eight trees beat work in every run only on noisy clocks, where every executor decision stayed the same. On the new matched panel the single repeatable win against accelerated work came on shuffled devices, layout 15. The three paired runs contain 32 wins in 39 trials for that comparison.

The [host](host.txt) was under heavy load. An app update interrupted the third original run. We discarded the partial run and restarted it from the beginning. The policies within a run are paired. The two models were measured at different times. These are warm resident benchmarks without index build costs. Small timing differences are unreliable.

All 5,120 fixed executor bitmaps and their work counters were checked across 640 test queries. Every bitmap matched the corresponding full scan. The [matched records and query verifier](matched/checks.txt) checked the 400,000 permuted addresses and 64 pairs of query bounds. Each refit regenerated its saved parameters. The production planner remains unchanged.
