# F142 · Learning to switch numeric query plans

**The learner switched plans successfully, but it did not consistently pick the fastest one.** On 128 held-out queries, the learned choice tied or beat every fixed executor 94 times. A simple work-count rule did so 96 times. The learner took less time in aggregate using the primary lower-quartile statistic. The work rule took less time using medians. These results favor keeping the simpler rule as a control and testing on an isolated host before changing Kasumi's planner.

The native Makoto implementation trained on 96 queries across the twelve [F141 layouts](../partition/README.md). It froze eight cost models before testing on [eight new layouts](layouts.md), with 100,000 rows and 16 queries each. The selector sees index cardinalities, learned ranges and partition bounds. It reads no source documents. All 1,792 query–plan pairs produced the exact full-scan bitmap. Predicted work counts matched executor counters for every pair. The Rust server is unchanged.

[Implementation](../../../crates/kasumi-query/makoto/selector/README.md) · [Frozen model](fitted.mkt) · [Design](design.md) · [Test method](method.md) · [Reproduce](reproduce.md) · [Measurements](summary.csv) · [Median check](sensitivity.csv)

## Consistency

A correct pick includes any executor tied for the fastest time. There were ties on 43 of the 128 queries under the primary statistic. These numbers evaluate the selected executor without charging the chooser.

| Result across 128 queries | Lower quartile | Median |
|---|---:|---:|
| Learned choice fastest | 94 | 77 |
| Work rule fastest | 96 | 81 |
| Learned choice within 10% | 98 | 84 |
| Learned choice within 25% | 108 | 91 |
| Work rule within 25% | 113 | 93 |
| Learned choice more than twice as slow | 7 | 24 |
| Learned choice within 25% including selection | 37 | 28 |

The two rules made **50 different choices**. On these queries the learned executor was faster 16 times, the work rule's executor was faster 17 times and 17 were tied. The learned choices cost 6.885 ms combined versus 9.936 ms for the rule on those disagreements. A few expensive cases outweighed the win counts.

[Split-batch checks](stability.csv) found the same winner in both parts of the run on 82 queries. Of those, the learner selected a fastest plan in both parts on 57, versus 66 for the rule. Across all queries the learner was within 25% of the fastest in both parts on 84, versus 88 for the rule. The same plan won under the lower quartile and median on 95 queries. Repeatedly measuring a query does not give a perfectly stable label on this host.

## Time including the decision

Each cell sums the 128 individual query timings in milliseconds. Each query timing is the third or fifth of nine sorted batch averages. The two switching policies were timed from metadata lookup through exact bitmap production and consumption. These are warm in-memory measurements on a [heavily loaded Apple M2 Ultra](host.txt). They exclude building the access paths, fitting the model, loading responses, storage and network costs.

| Strategy | Lower quartile, ms | Median, ms |
|---|---:|---:|
| 0 · Full scan | 25.429 | 51.633 |
| 1 · Existing single-field learned scan | 23.333 | 61.658 |
| 2 · Multidimensional range intersection | 23.763 | 45.902 |
| 3 · Covering bitmap index | 37.184 | 84.419 |
| 4 · Shortest posting index | 41.767 | 78.827 |
| 5 · Fixed blocks | 24.594 | 43.414 |
| 6 · Adaptive geometric partitioning | 22.839 | 40.151 |
| 7 · Adaptive plus range intersection | 21.384 | 41.583 |
| **Learned switching** | **15.685** | 35.408 |
| **Work-count switching** | 19.195 | **33.291** |
| Fastest executor per query in hindsight | 4.249 | 7.397 |

The learner beat the best single strategy for the whole workload under both summaries. The lower-quartile total gave a 1.36× speedup over always using the hybrid. Median timings gave 1.13× over always using adaptive blocks. The advantage depended on the mix. **A single plan chosen separately for each layout was faster than learned switching on seven of eight layouts** under the primary statistic.

The isolated learned decision averaged 2.434 µs using the lower quartile, versus 5.533 µs using the median. The selector recomputes metadata estimates on every call and the chosen executor can repeat some work. On cheap queries the decision itself can cost as much as scanning the selected range. The independent selection-plus-execution totals should not be reconstructed by adding separately timed components.

## Where the decision mattered

| Layout | Best fixed plan in this layout | Learned fastest | Within 25% | Learned switch, ms | Work switch, ms |
|---|---|---:|---:|---:|---:|
| 12 · Ordered square | Hybrid | 13/16 | 15/16 | 0.067 | 0.071 |
| 13 · Recurring clusters | Adaptive | 15/16 | 15/16 | 0.241 | 0.224 |
| 14 · Noisy clocks | Hybrid | 15/16 | 16/16 | 0.143 | 0.139 |
| 15 · Parabolic path | Adaptive | 12/16 | 16/16 | 0.353 | 0.371 |
| 16 · Permuted ticks | Bitmap | 11/16 | 11/16 | 0.787 | 0.530 |
| 17 · Four dispersed fields | Bitmap | 6/16 | 8/16 | 10.537 | 13.839 |
| 18 · Quantized clocks | Adaptive | 12/16 | 15/16 | 0.095 | 0.107 |
| 19 · Interleaved streams | Hybrid | 10/16 | 12/16 | 3.462 | 3.913 |

* **Largest miss.** On layout 17, query 10, both policies selected the shortest posting. It visited 35,852 postings and as many residual rows. The covering index visited 162,956 postings with zero residual reads. Predicted costs favored the shorter list, 111.6 versus 329.1 µs. Measured lower-quartile times were 2,632.4 versus 166.7 µs. That is a 15.79× slowdown. The work counts alone did not capture the cost of accessing dispersed rows or the scheduling delays.
* **Timing reversal.** The lower-quartile advantage over work-count switching came mostly from layout 17. With medians that advantage shrank, and layout 16 cost 2.889 ms for learned switching versus 0.850 ms for the rule. The ordering of the two policies is sensitive to these cases.
* **Full scans.** The model considered all eight candidates and selected seven directly. The explicit full-scan arm never won its predicted comparison. Some chosen learned scans fell back to the same full range, including layout 17, query 8. The measured winner histogram counts distinct entry points even when they scan the same range.

The strongest reason to pursue switching is the difference between layouts. The clearest remaining gap is deciding cheaply when a covering index avoids expensive residual reads. Any follow-up should use fresh layouts, a quieter host and separate cold and warm measurements.

[Calibration batches](train.csv) · [Predictions and features](predictions.csv) · [Raw holdout batches](raw.csv) · [Per-query lower quartiles](lower.csv) · [Per-query medians](median.csv) · [Independent counts](counts.txt) · [Native checks](checks.txt) · [Proof replay](build.txt)
