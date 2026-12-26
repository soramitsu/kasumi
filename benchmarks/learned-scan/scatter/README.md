# F143 · Learning the cost of scattered memory access

**The locality model improved plan choice, but only one of eight layouts consistently beat the work-count rule.** The main gain came from four independently scattered fields. The model learned when reading additional postings was cheaper than looking up individual rows. It also learned that consecutive writes to the same bitmap word can be expensive.

[Native Makoto implementation](../../../crates/kasumi-query/makoto/scatter/README.md) · [Design](design.md) · [Method](method.md) · [Reproduction](reproduce.md) · [Frozen fit](fitted.mkt) · [Choices](choices.csv) · [Earlier result](../selector/README.md)

## Did the selector pay for itself?

Each run paired the two policies 13 times on each layout. Every call includes planning, execution and bitmap consumption. The columns below show the rule's median divided by the locality model's median. **Above 1.00 favors the locality model.** Exact picks use the separate fresh per-query measurements and include ties. Each layout has 16 queries on 100,000 rows.

| [Layout](../selector/layouts.md) | Fastest picks, locality / rule | [First run](paired.csv) | [Repeat 1](paired-2.csv) | [Repeat 2](paired-3.csv) |
|---|---:|---:|---:|---:|
| 12 · Ordered square | 14 / 11 | 0.52 | 0.71 | 0.16 |
| 13 · Recurring bands | 16 / 16 | 2.36 | 0.55 | 0.57 |
| 14 · Opposing clocks with noise | 16 / 15 | 1.47 | 3.55 | 0.09 |
| 15 · Parabolic paths | 10 / 11 | 1.40 | 0.80 | 0.83 |
| 16 · Permuted duplicate ticks | 16 / 16 | 2.75 | 3.17 | 1.00 |
| **17 · Four dispersed fields** | **10 / 8** | **1.30** | **1.33** | **1.36** |
| 18 · Correlated clocks | 10 / 11 | 1.03 | 1.23 | 1.00 |
| 19 · Interleaved streams | 13 / 13 | 0.93 | 2.28 | 0.94 |
| **Layouts won / tied / lost** | **105 / 101 picks** | **6 / 0 / 2** | **5 / 0 / 3** | **1 / 2 / 5** |

On layout 17 the learner won 9 of 13 individual pairs in each run. Even here the third run's lower quartile slightly favored the rule. Layout 13 provides a warning about other large ratios. Both policies made exactly the same 16 choices and the apparent advantage flipped direction. The [host](host.txt) had a one-minute load average above 200 during paired timing on 24 CPUs. These measurements cannot establish portable speedups.

## What did locality add?

Both new models trained on the same 192 calibration queries. The 128 test queries repeat F142's known layouts and never entered fitting. The following table scores choices against a common set of measured fixed executors. It excludes the cost of deciding. Each time is the sum across 128 queries, using the third smallest of nine batch averages or the fifth for medians.

| Policy | [Fresh fastest](fresh-lower.csv) | Within 25% | Over 2× | Fresh sum | [Fresh median sum](fresh-median.csv) | [F142 fastest](archived-lower.csv) | F142 sum |
|---|---:|---:|---:|---:|---:|---:|---:|
| Sampled locality | 105 | 115 | 4 | 9.171 ms | 22.766 ms | 97 | 12.164 ms |
| Same training, no locality | 99 | 111 | 7 | 10.842 ms | 27.705 ms | 93 | 12.865 ms |
| F142 model | 94 | 102 | 10 | 19.410 ms | 37.184 ms | 94 | 13.091 ms |
| Work counts | 101 | 110 | 7 | 19.817 ms | 34.423 ms | 96 | 16.141 ms |

* Locality changed nine choices against the matched model. Seven improved and two regressed on the [fresh measurements](fresh-lower-detail.csv). Six improved and three regressed on the [archived measurements](archived-lower-detail.csv). Under fresh medians eight improved and one regressed. The [archived median comparison](archived-median.csv) gave both locality and the rule 81 fastest picks.
* The locality model and the rule differed on 20 queries. The learner was faster on 11, slower on five and tied on four. **Excluding layout 17**, their fresh executor sums were 2.164 ms and 2.161 ms. Their median sums on these seven layouts were 4.206 ms and 3.789 ms. The pooled gain against the rule depends on the dispersed case.
* The [fresh per-query timings including selection](summary.csv) summed to 13.974 ms for locality and 19.188 ms for work. The best fixed plan was equal-sized partitions at 16.778 ms. [Median sums](sensitivity.csv) were 29.645, 46.594 and 33.511 ms respectively. The isolated learned decision averaged 3.536 µs using lower quartiles. These timings come from separate batches and cannot be subtracted to isolate sampling cost.
* There were 51 ties for fastest. Splitting the nine batches gave the [same fastest plan](stability.csv) on 80 of 128 queries after breaking ties by plan ID. The learner was among the fastest in both halves on 70 of those 80 queries, versus 66 for work. The first run's end-to-end results and the two repeats above are more informative about consistency than the pooled times alone.

## What the model learned

The [same-ID control](probe/README.md) changed traversal order while preserving the requested set and predicate outcomes. At 65,536 IDs the shuffled traversal with body reads took 1.875× the sorted time. At 16,384 IDs it took 0.778×. With posting-only bitmap updates it was faster than sorted in all five same-bank cases. A fixed penalty for every scattered access would miss this behavior.

The fit assigned 2.35 ns to the driver's base body class, 2.69 ns to another logical line on the same page and 4.54 ns to another page. A switch between the two physical arrays added 6.75 ns. Covering-index writes were priced at 2.08 ns for the same output word and 0.82 ns for a different word. These are fitted contributions to the whole executor time. They include correlated effects and cannot identify the latency of a cache miss.

* **Recovered case.** On layout 17 query 10, the rule and F142 picked a shortest list of 35,852 postings with as many body reads. The model chose a covering bitmap reading 162,956 postings and no bodies. The [fresh lower quartile](lower.csv) was 200 µs against 771 µs. The [archived times](../selector/lower.csv) were 167 µs against 2,632 µs.
* **Remaining miss.** On layout 17 query 8 the [predicted times](features.csv) were 165.8 µs for a full scan and 167.3 µs for the bitmap. The scan won the prediction but took 1,800 µs against the bitmap's 167 µs. The bitmap also won in both halves of the batches and on the [median panel](median.csv).
* **Sampling check.** The selector sampled 4,520 out of 17,090,559 adjacent pairs in 320 ranges. All 47 short ranges agreed exactly. Using every transition with the frozen weights [kept 127 of 128 choices](checks.csv). The values in the four error columns sum absolute count errors over ranges. The single changed choice was on layout 17. Sampling more pairs alone has little scope to change these decisions.

All 1,024 test query–executor combinations matched full-scan bitmaps and work counters. [Answer counts](counts.txt) also matched F142's independent enumeration. The [native build record](build.txt) includes the seven library examples. The prototype uses prebuilt structures and leaves the Kasumi server unchanged.

**Recommendation.** Keep the work rule as the default control. A useful next test is to request locality estimates only when the short-list plan competes with an index-only plan, then charge the gate and samples on new layouts on an isolated host. This study did not evaluate that switch.
