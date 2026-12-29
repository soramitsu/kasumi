# Cold point lookups and single-day equality

This page archives the eager directory. See the [newer comparison](../deferred/README.md) for deferred construction and shuffled events.

**The selector won 31 of 33 pooled workload medians against prebuilt postings.** Single-day equality won in both runs. Random points lost twice, and the second shuffled-events sequence split the runs. Charging both sides for construction gave 33 wins in each run.

| Cost model | Run | Workload wins | Losses | Ties | Trial wins | Losses | Ties |
|---|---|---:|---:|---:|---:|---:|---:|
| Prebuilt postings | First | 31 | 2 | 0 | 474 | 101 | 19 |
| Prebuilt postings | Repeat | 32 | 1 | 0 | 450 | 124 | 20 |
| Prebuilt postings | Pooled | 31 | 2 | 0 | 924 | 225 | 39 |
| Both pay construction | First | 33 | 0 | 0 | 569 | 24 | 1 |
| Both pay construction | Repeat | 33 | 0 | 0 | 565 | 28 | 1 |
| Both pay construction | Pooled | 33 | 0 | 0 | 1,134 | 52 | 2 |

The [native Makoto selector](../../../../../crates/kasumi-query/makoto/slices/online/src/online.mkt) starts each pass with an empty directory over 100,000 resident rows. It sees one query at a time. The timer includes state reset, sampling, organization, filtering, cache fills and replacement, and producing and consuming the full result bitmap. Each prebuilt plan gets its sorted postings for free. The second comparison adds the cost of a fresh radix build to the faster conventional plan in each trial.

## The two 18-trial runs

The first run and the repeat used the same schedules and separate empty directories. For each group the [reporter](../../../../../crates/kasumi-query/makoto/slices/race/report/src/main.mkt) combines 36 batch means before taking medians. Each table entry below gives online / prebuilt microseconds per request.

| Main workload | First | Repeat | Pooled | Pooled trial wins / losses / ties |
|---|---:|---:|---:|---:|
| Single-day equality | 2.930 / 4.395 | 3.418 / 3.906 | 2.930 / 3.906 | 8 / 10 / 18 |
| Shuffled events, second sequence | 56.641 / 39.063 | 108.399 / 127.930 | 103.516 / 86.914 | 18 / 17 / 1 |
| Random point hits | 3.906 / 1.953 | 3.906 / 1.953 | 3.906 / 1.953 | 0 / 24 / 12 |

Single-day equality won both medians and half its short batches tied within the clock margin. The shuffled sequence changed winner between runs and lost on pooled medians. It uses two packed fields and visits zero predicate rows after building them. Neither of the optimized single-field paths runs on that sequence. Random points lost both medians.

| Dataset | First run | Repeat | Pooled |
|---|---|---|---|
| Main | [Raw](first.csv) · [Medians](first-summary.csv) · [Counts](first-tally.csv) | [Raw](repeat.csv) · [Medians](repeat-summary.csv) · [Counts](repeat-tally.csv) | [Medians](summary.csv) · [Counts](tally.csv) |
| Additional layouts | [Raw](holdout/first.csv) · [Medians](holdout/first-summary.csv) · [Counts](holdout/first-tally.csv) | [Raw](holdout/repeat.csv) · [Medians](holdout/repeat-summary.csv) · [Counts](holdout/repeat-tally.csv) | [Medians](holdout/summary.csv) · [Counts](holdout/tally.csv) |

## First lookup and repeated equality

The [sweep](../../../../../crates/kasumi-query/makoto/slices/race/sweep/driver.mkt) measures each plan in its own process. Three rotations put each plan first, second and third once. Each 32-request batch starts over 4,096 times. The one-request tests use 4,096 online starts and 131,072 prebuilt passes. These longer batches give the millisecond clock more work to measure without adding any queries to an individual pass.

Median elapsed times are microseconds per request. The prebuilt columns use the faster posting plan in each rotation. The last column shows the current selector's wins out of three rotations.

| Requests per fresh pass | Earlier online | Earlier prebuilt | Current online | Current prebuilt | Wins |
|---|---:|---:|---:|---:|---:|
| One day | 93.018 | 13.847 | 91.797 | 11.444 | 0 / 3 |
| 32 day requests | 13.496 | 16.991 | 13.870 | 15.846 | 3 / 3 |
| One random point | 280.029 | 6.996 | 173.340 | 7.256 | 0 / 3 |
| 32 distinct random points | 17.044 | 6.706 | 14.915 | 8.415 | 0 / 3 |

**Random points.** The builder now selects one pool slot for each 3,126-row slice and writes eight links at a time in input order. Three contiguous copies move the bucket heads into the pool. This removes repeated division and remainder operations when writing links and heads. Each bank still has 8,192 buckets. The 16-bit fragments filter candidates, and the original value decides every possible match. The 40-slot budget still reserves 500,800 bytes including the directory, with 38 slots used for tagged points and 32 KiB of temporary heads.

**Day equality.** A full word within one bank now uses two independent 32-bit masks. This speeds up the initial filtering of a single clustered field. The workload cycles through eight day keys. The first eight requests inspect 27,040 rows for predicates and cache their answers. The next 24 requests read no source rows. Both versions won the three long 32-request comparisons. The new version used fewer instructions, though its median elapsed time in these long batches was slightly higher.

### CPU cost under load

The shared M2 Ultra was heavily loaded. Whole-process user CPU time and retired instructions help separate scheduler delays from changes in the work. The table shows medians for the **online** plan over 4,096 fresh passes in each of three rotations.

| Requests per fresh pass | Earlier CPU (s) | Current CPU (s) | Earlier instructions (billions) | Current instructions (billions) |
|---|---:|---:|---:|---:|
| One random point | 0.34 | 0.21 | 6.366 | 3.957 |
| 32 random points | 0.57 | 0.49 | 7.577 | 5.168 |
| 32 day requests | 0.46 | 0.44 | 3.186 | 2.763 |

For the first random lookup, these totals imply roughly **83 to 51 µs of user CPU per cold start**, a 38% reduction. Both measurements include the probe, result mask and checksum. The process totals also include one fixture setup, one posting build and one oracle audit, amortized across the passes. CPU times are rounded to centiseconds. The native elapsed timer excludes those one-time harness costs.

For 32 random points, the faster prebuilt plan used about 0.27 s per 4,096 passes, or 66 µs per sequence. The online plan used about 120 µs. Its first lookup alone took most of the prebuilt plan's entire 32-query CPU budget. The selector still reads 100,000 rows plus 192 samples to build the directory. On an unindexed field, any unseen row could contain another matching key. The workload has distinct hits, but the selector has no uniqueness guarantee. It verifies one matching row per query after construction.

| Sweep | Native elapsed times | Native summary | Host counters in CSV row order |
|---|---|---|---|
| [Earlier selector](before/selector.patch) | [Before](before/sweep.csv) | [Before](before/summary.csv) | [Before](before/process.time) |
| [Current selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) | [After](after/sweep.csv) | [After](after/summary.csv) | [After](after/process.time) |

## Controls and checks

The [original workloads and posting plans](../README.md) are unchanged. A main pass contains 32 queries. Each of the eight additional layouts retains its 16-query pass. All three plans use the same serial checksum over all 1,563 words. Reusable buffer allocation and input loading happen outside the timer. The conventional bitmap plan intersects sorted posting slices and the driver plan checks the shortest slice. Each trial uses the faster conventional arm before computing medians across trials. The main trial counts require a margin of at least 2 ms per batch. Group medians and normalized sweep timings use strict comparisons.

Both runs reproduced the earlier [800 main](../equality/audit.csv) and [128 additional](../equality/holdout/audit.csv) full-scan audits byte for byte. The [point checkpoints](../equality/points/audit.csv) also matched across two 2,048-request streams. The [native oracle suite](checks.txt) passed 177,560 queries plus shape checks, including 1,024 new cases with duplicate chains, page boundaries and changes to the bank split. The [build record](build.txt) covers the declared contracts. Exact membership is tested empirically against raw values.

These results apply to the standalone numeric selector, immutable dense IDs and these two posting plans. The host was shared, so a measured wall-time margin may vary on an idle machine. No timing samples were discarded. The [reproduction instructions](../reproduce.md) include the native builds, raw timing replays, and the earlier selector for comparison.
