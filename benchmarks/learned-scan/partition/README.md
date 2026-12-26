# F141 · Adaptive geometric partitioning in native Makoto

**Learning where to cut the ID stream helped most when similar rows occurred in uneven runs.** On 100,000 clustered rows, the adaptive boxes answered all 32 queries from 5 KiB of summaries, emitting 282,011 matching IDs with no row reads after fitting. Fixed blocks with the same space budget needed 586,712 reads. The earlier range intersection fell back to 3.2 million reads. All eight plans produced identical ID bitmaps on all 384 queries.

**For shuffled or unstructured rows, use a conventional index.** Adaptive boxes still examined more than 99% of the rows. On those workloads even a full scan had a lower median than the adaptive plan. When rows were ordered, ordinary fixed blocks often captured much of the benefit at lower construction cost.

[Library](../../../crates/kasumi-query/makoto/partition/README.md) · [Benchmark](../../../crates/kasumi-query/makoto/partition/bench/src/main.mkt) · [Design and follow-up](design.md) · [Reproduce](reproduce.md) · [All 3,072 observations](audit.csv) · [Summary and quartiles](summary.csv)

## Row reads

Each line represents 32 inclusive numeric queries. A full scan reads 3,200,000 rows. Matches include repeated occurrences across different queries. The accepted column counts matches emitted directly by the adaptive plan. The hybrid clips adaptive blocks to the learned intersection, including exceptions.

| Workload | Matches | Single | Intersection | Fixed | Adaptive | Accepted | Hybrid |
|---|---:|---:|---:|---:|---:|---:|---:|
| 0 · Single day | 33,576 | 117,364 | 117,364 | 121,876 | 99,076 | 1,880 | 98,748 |
| 1 · Two ranges | 112,292 | 539,726 | 234,569 | 175,004 | 124,358 | 93,601 | 123,634 |
| 2 · Four ranges | 69,712 | 517,689 | 143,144 | 149,219 | 123,401 | 642 | 123,386 |
| 3 · Disjoint | 0 | 340,949 | 0 | 0 | 0 | 0 | 0 |
| 4 · Shared endpoint | 32 | 360,260 | 45,715 | 25,002 | 25,002 | 0 | 20,286 |
| 5 · Late events | 62 | 137,305 | 62 | 25,024 | 152 | 0 | 62 |
| 6 · Shuffled | 112,292 | 3,200,000 | 3,200,000 | 3,200,000 | 3,180,776 | 0 | 3,180,776 |
| 7 · Broad ranges | 220,064 | 3,200,000 | 270,423 | 49,997 | 49,997 | 195,313 | 44,741 |
| 8 · Irregular clusters | 282,011 | 3,200,000 | 3,200,000 | 586,712 | 0 | 282,011 | 0 |
| 9 · Noisy bursts | 83,347 | 3,200,000 | 3,200,000 | 203,857 | 930,761 | 34,194 | 930,761 |
| 10 · Recurring curves | 105,600 | 3,200,000 | 3,200,000 | 196,880 | 179,625 | 27,850 | 179,625 |
| 11 · Unstructured | 26,090 | 3,200,000 | 3,200,000 | 3,200,000 | 3,195,042 | 0 | 3,195,042 |

* The two- and four-field workloads saved **46.98% and 13.79%** of the intersection's row reads. Compared with fixed blocks, the savings were **28.94% and 17.30%**. The adaptive layout covered most two-field matches directly. Four-field containment was rare, so most gains came from rejection.
* The hybrid read no more rows than either component on **every query**. For late events it retained all 62 exceptional matches while reading just those 62 rows. On broad ranges the fixed and adaptive plans had identical read counts. The hybrid saved another 5,256 reads. Extra planning can cost more time than it saves.
* The bitmap index covers all predicates and reads zero base rows. It visited 1,601,628 postings on the clusters. Shortest-posting execution visited 639,080 postings there and read 639,080 rows. [All posting counts](summary.csv) are separate from row reads. Zero reads still requires planning, producing and consuming the result bitmap.

## Query timing

Median **microseconds per query** across 21 batch averages, rounded to one decimal. All eight columns were measured together in new runs on the Apple M2 Ultra. These are in-memory numeric selection timings. The Rust server, storage, JSON, result-body fetching, serialization and network time are outside the measurement.

| Workload | Full | Single | Intersection | Bitmap index | Shortest posting | Fixed | Adaptive | Hybrid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Single day | 226.6 | 25.9 | 28.1 | 11.4 | 7.7 | 30.8 | 23.9 | 31.3 |
| Two ranges | 222.7 | 64.5 | 40.5 | 140.6 | 93.8 | 29.8 | 23.4 | 16.6 |
| Four ranges | 269.5 | 60.5 | 37.1 | 238.3 | 99.6 | 37.1 | 28.1 | 48.8 |
| Disjoint | 332.0 | 43.9 | 6.3 | 123.0 | 58.6 | 5.4 | 7.4 | 5.4 |
| Shared endpoint | 304.7 | 40.0 | 7.0 | 119.1 | 93.8 | 7.4 | 7.6 | 7.2 |
| Late events | 306.6 | 14.2 | 5.5 | 31.7 | 27.0 | 7.4 | 5.6 | 4.3 |
| Shuffled | 300.8 | 437.5 | 419.9 | 103.5 | 177.7 | 390.6 | 375.0 | 457.0 |
| Broad ranges | 406.3 | 314.5 | 46.9 | 562.5 | 398.4 | 12.6 | 18.1 | 12.8 |
| Irregular clusters | 335.9 | 375.0 | 294.9 | 238.3 | 241.2 | 59.6 | **6.3** | 7.2 |
| Noisy bursts | 281.3 | 271.5 | 293.0 | 89.8 | 73.2 | **30.8** | 82.0 | 74.2 |
| Recurring curves | 201.2 | 209.0 | 244.1 | 82.0 | 25.9 | 24.4 | 22.7 | 20.8 |
| Unstructured | 406.3 | 347.7 | 468.8 | 316.4 | 562.5 | 859.4 | 750.0 | 828.1 |

The [host was heavily loaded](load.txt). The adaptive plan beat intersection in all three runs on two ranges, four ranges, broad ranges, clusters, bursts and curves. Its median beat fixed blocks in all three runs only on late events and clusters. The middle half of the cluster samples ran from 4.3 to 8.8 µs for adaptive and 35.2 to 89.4 µs for fixed. For curves those ranges overlapped substantially. Small differences and run rankings are unreliable. Scheduling also affects build times.

[Run 1](results.csv) · [Run 2](results2.csv) · [Run 3](results3.csv) · [Construction](setup.csv)

## Build cost and useful lifetime

The learned model requires 1,176 bytes per active field. Each conventional sorted index requires 800,000 bytes per field. Fixed and adaptive blocks both use **5,120 bytes total** for 128 ten-word entries. The hybrid adds that table to the learned model. These are logical representation sizes. They exclude source rows, build scratch, query buffers and the 1,563-word output. The harness reserves space for all plans.

The [build measurements](setup.csv) start from resident data and include consuming each generated structure. They exclude query execution. The learned model is shared by plans 1 and 2, postings by 3 and 4. The following are median milliseconds for one complete build, with an illustrative number of queries to repay the adaptive premium over fixed blocks at the observed medians.

| Workload | Learned | Postings | Fixed | Adaptive | Queries to repay vs fixed |
|---|---:|---:|---:|---:|---:|
| Two ranges | 7.63 | 53.0 | 0.48 | 16.5 | 2,524 |
| Four ranges | 15.25 | 77.0 | 0.55 | 22.5 | 2,430 |
| Shuffled | 8.94 | 63.5 | 0.91 | 99.0 | 6,278 |
| Irregular clusters | 6.00 | 35.0 | 0.53 | 39.0 | 722 |
| Noisy bursts | 11.50 | 78.0 | 0.67 | 31.25 | No saving |
| Recurring curves | 6.25 | 60.0 | 0.73 | 33.0 | 18,880 |

These estimates assume the same query mix and a static snapshot. The shuffled and curve estimates are particularly sensitive to timing noise. A query that also needs matching documents must still fetch those bodies.

## Follow-up on noisy bursts

The [layout audit](layout.csv) explains the regression. Learning one cut at a time left a 25,578-row block. In total 27,702 rows belonged to blocks spanning at least half of every axis, versus 4,686 for equal-size blocks. The greedy layout scored worse even on its own objective.

The optional [guard](../../../crates/kasumi-query/makoto/partition/guard/src/guarded.mkt) fits both layouts and retains the lower-cost table, preferring fixed on ties. It uses only field values. It chose fixed blocks on bursts and two tied workloads, retaining all other adaptive choices. In a [second bitmap audit](recheck.csv), the guarded and clipped paths passed all 384 queries. Burst reads fell from 930,761 to 203,857. Cluster reads stayed at zero. No additional persistent table is needed. Both fits are charged at construction. The replay measured guarded construction and reused the selected query path without a separate guarded query timer.

This check was added after observing the burst regression. It demonstrates recovery on these fixtures. It does not guarantee fewer reads for a new query distribution. Both choices still perform poorly after shuffling.

## Scope and checks

The [F140 workloads](../intersection/README.md) provide scenarios 0–7. The five control paths reproduce all 1,280 earlier audit rows. The native single-field implementation follows [Kasumi's planner](../../../crates/kasumi-query/src/learned.rs). The intersection path uses the [original Makoto library](../../../crates/kasumi-query/makoto/intersection/README.md). The two conventional controls binary-search sorted arrays of packed value and ID pairs and either intersect bitmaps or use the shortest slice to drive residual checks. No server code changed.

All four added workloads use 100,000 dense primary IDs and 32 queries. The record generators use only the ID and workload number. Query bounds use a separate deterministic formula for each workload.

* **8 · Irregular clusters.** Fifty consecutive runs vary from 291 to 4,210 rows. Each of two coordinates occupies one of ten narrow bands with small variation inside each run. Bands recur in different combinations. Each query spans two bands on the first axis and three on the second.
* **9 · Noisy bursts.** Two ordered clocks differ by up to two ticks. Four bursts of 400, 700, 1,000 and 1,300 rows replace both clocks with dispersed values. The two query ranges partially overlap.
* **10 · Curved trajectory.** For t from 0 through 999, each point ((t − 500)², (t − 250)²) occurs 25 times in succession. The trajectory repeats four times. Moving query rectangles keep the result size at 3,300 IDs per query.
* **11 · Unstructured control.** Four differently seeded integer mixers spread the fields across 0–999 independently of primary ID locality. Each query requests 300 consecutive values on every axis. No claim of exact statistical independence is needed.

The [extra full-scan counts](counts.txt) were enumerated independently of the block logic. The audit checked every row against its leaf, every output word against a full scan and each scenario total against the fixture counts. For each of three runs, the harness rotated the eight paths over seven trials, repeating complete 32-query passes to reach at least 32 ms per batch. The timer includes query generation, planning, filtering, clearing and consuming the entire bitmap. Construction uses seven rotated trials in a separate run. The native reporter rechecked all work counts and medians.

[Proof scope](../../../crates/kasumi-query/makoto/partition/README.md) · [Build and replay](build.txt) · [Small exhaustive checks](checks.txt)
