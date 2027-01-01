# Intersecting numeric predictions in native Makoto

**On 100,000 ordered events, intersecting two learned ranges reduced record reads by 56.54%. With four ranges, it reduced reads by 72.35%.** All five paths returned identical sets of IDs for all 256 queries. The improvement disappeared on shuffled events. The numeric indexes had the fastest medians for shuffled events and single-day equality queries.

This is a **native Makoto benchmark of the candidate selection and numeric filtering algorithms**. The single-field control ports Kasumi's [current policy](../../../crates/kasumi-query/src/learned.rs). The two conventional controls use sorted numeric postings. The benchmark does not call the Rust query engine, perform JSON decoding or copy result bodies. Production Kasumi still uses its existing planner. The [earlier end-to-end engine benchmark](../README.md) measures a different workload and timing boundary.

[Library and proof scope](../../../crates/kasumi-query/makoto/intersection/README.md) · [Query harness](../../../crates/kasumi-query/makoto/intersection/bench/src/main.mkt) · [Audit for every query](audit.csv) · [Reproduce](reproduce.md)

## Records examined

Each row covers 32 queries. Every full scan reads 100,000 records per query, or 3,200,000 per row. The learned paths both test all predicates on every candidate. The last column counts only records avoided relative to the narrowest single learned prediction.

| Workload | Matches | Single prediction | Intersection | Reads saved |
|---|---:|---:|---:|---:|
| 0 · Single day | 33,576 | 117,364 | 117,364 | 0% |
| 1 · Two overlapping ranges | 112,292 | 539,726 | 234,569 | 56.54% |
| 2 · Four overlapping ranges | 69,712 | 517,689 | 143,144 | 72.35% |
| 3 · Disjoint ranges | 0 | 340,949 | 0 | 100% |
| 4 · Two distinct keys meeting at a point | 32 | 360,260 | 45,715 | 87.31% |
| 5 · Only late events match | 62 | 137,305 | 62 | 99.95% |
| 6 · Shuffled two-field events | 112,292 | 3,200,000 | 3,200,000 | 0% |
| 7 · Two broad ranges with narrow overlap | 220,064 | 3,200,000 | 270,423 | 91.55% |

The late-event case tests a correctness risk. The matching IDs are among 16 late inserts and can lie outside both main predictions. The intersection retained every match. In the broad-range case both individual spans exceed the current half-extent cutoff. Applying the cutoff after intersection avoided all 32 full-scan fallbacks. Shuffling entire records preserved the answers from workload 1, but both learned paths then fell back on every query.

## Timings

Median microseconds per query across 21 timed batches on an Apple M2 Ultra. Lower is faster. The last column divides the single-prediction median by the intersection median.

| Workload | Full | Single | Intersection | Bitmap index | Shortest posting | Speedup vs single |
|---|---:|---:|---:|---:|---:|---:|
| Single day | 726.6 | 70.3 | 67.4 | 29.9 | 32.6 | 1.04× |
| Two ranges | 855.5 | 132.3 | 74.7 | 476.6 | 191.4 | 1.77× |
| Four ranges | 480.5 | 140.6 | 59.1 | 476.6 | 242.2 | 2.38× |
| Disjoint | 740.2 | 63.5 | 13.1 | 289.1 | 164.1 | 4.86× |
| Shared endpoint | 742.2 | 109.4 | 29.3 | 345.7 | 250.0 | 3.73× |
| Late events | 1,070.3 | 43.0 | 11.7 | 113.3 | 69.3 | 3.67× |
| Shuffled | 843.8 | 828.1 | 789.1 | 268.6 | 277.3 | 1.05× |
| Broad overlap | 738.3 | 597.7 | 133.8 | 1,031.3 | 660.2 | 4.47× |

The host was heavily loaded. These are medians of batch averages and include scheduling delays. For two fields the middle half of the samples spanned 77–324 µs for the single prediction and 55–166 µs for the intersection. Treat small timing differences, especially on identical read counts, as noise. The deterministic counts are the more reliable comparison. [Quartiles and medians](summary.csv) · [First run](results.csv) · [Second run](results2.csv) · [Third run](results3.csv)

## Controls and workload

All records and predictions are built before timing. IDs are dense integers 0–99,999, corresponding to fixed-width primary keys. Day frequencies, random seed 726, and one- and two-day delays follow [the existing benchmark](../../../crates/kasumi-query/src/learned_bench.rs). Additional numeric fields model processing, shipping and billing. Two fields run in reverse order for the four-range case. Workloads 4 and 7 use a rising and a falling key. These queries intentionally test different degrees of overlap. They are synthetic and do not estimate a production query mix.

* **0 · Full.** Read every numeric row and evaluate the conjunction.
* **1 · Single.** Maintain up to 64 value intervals and 16 exceptional observations per field. Merge the adjacent pair with minimum combined ID span. Select the smallest main span among the required fields, keeping the first tie. Include matching exceptions and fall back when that span exceeds half the primary ID extent. Both learned paths share the native model, prediction scratch buffers and window collector. This isolates the planning rule.
* **2 · Intersection.** Use the same summaries and apply the half-extent cutoff to the common main span. Include every matching exceptional ID that satisfies the other predictions. No joint training or additional persistent metadata is required.
* **3 · Bitmap index.** Build a sorted array of packed (value, ID) pairs per field. Binary search each requested numeric range, enumerate the matching postings, and intersect the resulting ID bitmaps. These indexes cover all predicates, so they need no body reads.
* **4 · Shortest posting.** Seek all indexed ranges and enumerate the smallest posting slice. Evaluate the remaining conditions against the records. This avoids building a bitmap for every broad predicate.

A numeric model uses 294 four-byte words per active field including insertion scratch. A packed index uses 100,000 eight-byte pairs per field. These are logical sizes of the native arrays. The benchmark allocates space for four fields and both types of representation regardless of the timed arm. The figures exclude the source rows, result bitmap and temporary query memory. The sorted arrays do not model tree maintenance, storage or transaction cost.

Each path emits a 100,000-ID bitmap. Before timing, the harness compares all 1,563 words against the full scan for every query, including unused bits in the last word. It also checks counts against independently enumerated fixture totals. The timer includes query construction, planning, access, filtering, clearing the bitmap and consuming every output word. It excludes preparation, validation, result copying, pagination, I/O and network work. Each run rotates the five paths across seven samples. A sample repeats the full 32-query workload until a timed batch reaches 32 ms. The report checks the measured work against the audit and recomputes the batch medians.

## Calibration against existing measurements

A [separate replay](validation.txt) used the original eight query starts with two warm-ups and 24 measured queries per shape. Adding one access per result to reproduce the engine's body-copy convention gave 113,205 learned accesses for single days and 208,119 for three-day windows. Those reproduce the archived means of **4,716.9** and **8,671.6** accesses per query. Out-of-domain misses read zero candidates. These counts calibrate the native control on this fixture. No production latency is inferred.

[Proof and build record](build.txt) · [Exhaustive range checks](checks.txt) · [Additional model and posting checks](validation.txt)
