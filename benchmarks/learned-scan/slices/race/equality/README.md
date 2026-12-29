# Cold equality and point lookups

This run predates the [paged builder and two-mask filter](../cold/README.md). The earlier and current implementations produce the same work counts and audit digests.

The [native Makoto selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) won **31 of 33 workload medians** against the faster prebuilt posting plan in each trial. Single-day equality tied and distinct random points lost. When both sides paid construction costs, the selector won all 33 medians. These results cover immutable numeric snapshots with 100,000 dense IDs.

| Cost model | Suite | Median wins | Losses | Ties | Trial wins | Losses | Ties |
|---|---|---:|---:|---:|---:|---:|---:|
| Postings ready | [Main](tally.csv) | 23 | 1 | 1 | 337 | 98 | 15 |
| Postings ready | [Additional](holdout/tally.csv) | 8 | 0 | 0 | 130 | 13 | 1 |
| **Postings ready** | **Combined** | **31** | **1** | **1** | **467** | **111** | **16** |
| Both pay construction | Main | 25 | 0 | 0 | 430 | 20 | 0 |
| Both pay construction | Additional | 8 | 0 | 0 | 141 | 3 | 0 |
| **Both pay construction** | **Combined** | **33** | **0** | **0** | **571** | **23** | **0** |

Each of 18 trials rotates the order of three plans. Each pass starts with an empty online directory. The timer includes reset, sampling, construction, cache fills, evictions, filtering, bitmap output and consumption. Inputs and reusable buffers are resident. The two conventional plans binary-search the same sorted postings, then use bitmap intersection or the shortest posting slice. The prebuilt comparison gives them construction for free. The other comparison charges one measured radix build per pass on all declared fields.

The main suite uses 32 queries per pass and the additional layouts use 16. The [original workload descriptions and controls](../README.md) apply. A group compares the median online time with the median of the faster conventional time in **each trial** (`paired_best_ns`). The faster of the two separate plan medians can give a different result. A trial win or loss requires a 2 ms margin across the batch. Smaller differences count as ties. No outliers were excluded.

## What changed

| Work per 32 queries | Earlier predicate visits | Current predicate visits | Construction visits in both | Current total |
|---|---:|---:|---:|---:|
| Single day, eight distinct keys | 108,160 | 27,040 | 100,192 | 127,232 |
| Random points, 32 distinct keys | 814 | 32 | 100,192 | 100,224 |

* **Clustered equality.** A second slot stores up to twelve short result spans in insertion order. The [day audit](precision/audit-0.csv) shows the last 24 requests reuse exact answers from the first eight. No source rows are read after request eight, even when the sequence continues to 2,048. Each new pass discards those answers.
* **Scattered equality.** Two banks of bucket chains store a 16-bit key fragment with each local row link. The selector reads the original value on every fragment match. For 32 distinct hits, only the 32 matching rows needed verification. Across [2,048 hits](points/audit.csv) one extra candidate needed a full comparison. Traversing the chains still costs time. A subsequent range replaces the point structure with packed keys, as in [scenario 22](holdout/summary.csv).
* **Space.** The directory and 40-slot pool still reserve 500,800 bytes. Occupancy rises from one to two slots on day equality and from 25 to 38 on random points. Tagged construction uses 32 KiB of temporary heads. With 25–37 slots the selector retains the earlier compact chains and 16 KiB of heads. See the [earlier results](../summary.csv) for the original work counts.

An exact first lookup on an arbitrary unindexed field must account for every row. Any unchecked value could add a duplicate. Here the selector reads 192 sample values and the entire field. Prebuilt postings go straight to the matching slice. Saving 782 later row checks removes less than 1% of total source visits for the random sequence. No query schedule, workload ID, posting data or uniqueness guarantee is supplied to the selector.

## Repeated short sequences

Times below are median batch means in microseconds per query. The default timing batch contains 32 independent passes for these two cases. Two additional measurements increase it to 96 passes to reduce the effect of the millisecond clock. Every pass still starts empty and answers exactly 32 queries.

| Workload | Passes per trial | Online | Prebuilt | Trial wins / losses / ties |
|---|---:|---:|---:|---:|
| [Single day](summary.csv) | 32 | 3.906 | 3.906 | 4 / 4 / 10 |
| [Single day](precision/summary-0.csv) | 96 | 12.533 | 5.697 | 8 / 10 / 0 |
| [Single day, repeat](repeat/summary-0.csv) | 96 | 3.418 | 3.906 | 9 / 8 / 1 |
| [Random points](summary.csv) | 32 | 3.906 | 1.953 | 0 / 17 / 1 |
| [Random points](precision/summary-17.csv) | 96 | 6.999 | 1.953 | 1 / 17 / 0 |
| [Random points, repeat](repeat/summary-17.csv) | 96 | 6.836 | 2.116 | 1 / 15 / 2 |

Single-day performance was sensitive to host load. Random points lost all three comparisons. The supplemental runs are separate from the 33-group count. Raw 96-pass samples are available for [day](precision/results-0.csv), [points](precision/results-17.csv), [day repeated](repeat/results-0.csv) and [points repeated](repeat/results-17.csv).

## Longer sequences

The [point benchmark](../../../../../crates/kasumi-query/makoto/slices/race/points/driver.mkt) compares prefixes of 1, 8, 32, 128, 512 and 2,048 requests on each snapshot. Every prefix pays for its own construction. The first 32 queries match the main workloads. Day requests cycle through eight keys. Point requests use distinct values from the scattered field, with one hit per query.

Consumer 0 uses the original serial checksum. Consumer 1 sums eight independent lanes before combining them. All plans consume all 1,563 output words. The two runs below each use 12 trials per prefix and consumer. Each cell gives online / prebuilt microseconds per query.

| Workload | Queries | Serial | Serial repeat | Eight lanes | Eight lanes repeat |
|---|---:|---:|---:|---:|---:|
| Single day | 32 | 11.109 / 15.015 | 11.231 / 7.080 | 4.028 / 4.639 | 3.052 / 4.151 |
| Single day | 128 | 5.738 / 22.461 | 2.197 / 5.249 | 0.732 / 5.616 | 2.075 / 3.662 |
| Random points | 32 | 16.602 / 2.197 | 8.545 / 2.319 | 3.906 / 0.702 | 4.639 / 0.549 |
| Random points | 2,048 | 15.625 / 2.930 | 1.953 / 1.953 | 0.488 / 3.326 | 0.488 / 0.549 |

Day equality won at 128 and 512 queries under both consumers in both runs. At 2,048 random points, the eight-lane version won twice while the serial version lost once and tied once. The measurements do not establish a reliable crossover.

Repetitions are set before timing. Each batch targets 4,096 queries, or 16,384 for single-hit prebuilt postings with eight lanes. Cold online passes are capped at 128 for day and 64 for points. The [point reporter](../../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt) compares normalized batch means directly because pass counts can differ. This diagnostic uses no 2 ms margin.

## Verification and limits

All three arms overwrite poisoned masks and match an independent full scan on the [800 main](audit.csv) and [128 additional](holdout/audit.csv) queries. The point benchmark checks two full 2,048-query streams, including the original prefixes, before timing. Timed passes check work counts and digests. [Native tests](checks.txt) cover 176,536 queries plus shape and size checks, including collisions, cache replacement and switching to ranges. [Proof replay](build.txt) covers the declared contracts. Membership equivalence is tested empirically.

The shared Apple M2 Ultra was heavily loaded. Some first runs overlapped each other. The repeat ran the supplemental benchmarks sequentially. Scheduling delays can exceed the work being timed, especially in batches of a few milliseconds. The work counts are reproducible. The timing margins need confirmation on an idle machine. This is a standalone native Makoto selector for immutable numeric snapshots. The comparison covers two sorted-posting plans and excludes allocation of reusable buffers, ingestion and server execution.

[Reproduce the builds and runs](../reproduce.md) · [Main timings](results.csv) · [Main summary](summary.csv) · [Additional timings](holdout/results.csv) · [Additional summary](holdout/summary.csv) · [Point timings](points/results.csv) · [Point summary](points/summary.csv) · [Repeat timings](repeat/results.csv) · [Repeat summary](repeat/summary.csv)
