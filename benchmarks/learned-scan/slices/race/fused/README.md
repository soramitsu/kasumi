# Reusing the first point scan

The [native Makoto selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) now builds a reusable index as it answers the first point query. **The improvement was in the smaller workspace.** With 16 slots, median user CPU time dropped from 84.23 to 40.89 µs for the first key and from 498.05 to 312.50 µs for all 32. With the benchmark's 40 slots, collecting the first answer during construction saved no measurable CPU time on that first key.

**The 19.5 µs target was missed in all 12 rotations.** Each sequence starts with an empty directory, sees one request at a time and returns all matching row IDs in a full bitmap. The selector has no information about future keys, the generator or the number of matches.

## 32 random keys against prebuilt postings

Each figure is a median in microseconds for the **whole sequence** of 32 requests. Each set uses all six plan orders. The faster of the two prebuilt plans is chosen per rotation for each metric. Both sets used the same executables. The second ran after an app restart.

| Measurement | Online, 40 slots | Faster prebuilt | Checksum alone |
|---|---:|---:|---:|
| [First](points/1-summary.csv), user CPU | 62.256 | 19.226 | 6.104 |
| [Repeat](points/repeat-summary.csv), user CPU | 63.782 | 19.226 | 6.104 |
| First, elapsed | 562.744 | 186.554 | 51.331 |
| Repeat, elapsed | 518.189 | 148.224 | 37.049 |

The [point sweep](../../../../../crates/kasumi-query/makoto/slices/race/sweep/driver.mkt) uses 16,384 independent sequences per process. All competitors consume each result with the same [blocked checksum](../groups/README.md). A preflight checks all bitmap words against a raw scan and confirms equivalence to the original serial checksum. A separate process measures consumption of existing answers. It never competes and its cost is never subtracted.

[First timings](points/1.csv) · [First CPU counters](points/1.time) · [Repeat timings](points/repeat.csv) · [Repeat CPU counters](points/repeat.time) · [Point audit](../groups/points/audit.csv)

## All 33 workloads

Against the faster prebuilt posting plan the selector won **32 of 33 pooled workload medians**. Random points lost in both runs. Charging both sides for organization gave 33 of 33 in each run.

| Comparison | Run | Workload wins | Losses | Trial wins | Losses | Ties |
|---|---|---:|---:|---:|---:|---:|
| Prebuilt postings | First | 30 | 3 | 480 | 102 | 12 |
| Prebuilt postings | Repeat | 32 | 1 | 491 | 77 | 26 |
| Prebuilt postings | Pooled | 32 | 1 | 971 | 179 | 38 |
| Both pay for construction | First | 33 | 0 | 570 | 23 | 1 |
| Both pay for construction | Repeat | 33 | 0 | 576 | 17 | 1 |
| Both pay for construction | Pooled | 33 | 0 | 1,146 | 40 | 2 |

The table below shows online / faster prebuilt median elapsed time in **microseconds per request**. The first run lost single-day equality, noisy bursts and random points. The first two recovered in the repeat.

| Workload | First | Repeat | Pooled | Pooled trial wins / losses / ties |
|---|---:|---:|---:|---:|
| Single day | 10.254 / 4.395 | 2.930 / 3.906 | 2.930 / 3.906 | 7 / 9 / 20 |
| Late events | 2.930 / 53.223 | 2.930 / 12.695 | 2.930 / 22.461 | 31 / 5 / 0 |
| Shuffled events, first sequence | 94.727 / 211.914 | 40.039 / 76.172 | 59.570 / 118.164 | 22 / 14 / 0 |
| Shuffled events, second sequence | 15.625 / 365.235 | 11.719 / 53.711 | 13.672 / 180.664 | 29 / 7 / 0 |
| Noisy bursts | 146.485 / 102.539 | 5.859 / 135.742 | 7.813 / 116.211 | 25 / 10 / 1 |
| Random points | 4.883 / 1.953 | 4.883 / 1.953 | 4.883 / 1.953 | 3 / 20 / 13 |
| Scattered ticks | 11.719 / 39.063 | 11.719 / 50.782 | 11.719 / 39.063 | 31 / 5 / 0 |

In separate longer batches the selector won all three plan rotations on [single-day equality](points/day.csv) and all three on [noisy bursts](events/9.csv). Single-day batches used 4,096 empty starts each and took 3,071 / 4,402, 3,477 / 4,463 and 3,033 / 3,687 ms. Batches with noisy bursts used 512 starts and took 528 / 2,776, 156 / 2,766 and 569 / 3,069 ms. [Single-day CPU](points/day.time) and [noisy-burst CPU](events/9.time) favored online in each rotation as well. These diagnostics do not change the score.

| Layouts | First | Repeat | Pooled |
|---|---|---|---|
| Main | [Trials](first.csv) · [Medians](first-summary.csv) · [Counts](first-tally.csv) | [Trials](repeat.csv) · [Medians](repeat-summary.csv) · [Counts](repeat-tally.csv) | [Medians](summary.csv) · [Counts](tally.csv) |
| Additional | [Trials](holdout/first.csv) · [Medians](holdout/first-summary.csv) · [Counts](holdout/first-tally.csv) | [Trials](holdout/repeat.csv) · [Medians](holdout/repeat-summary.csv) · [Counts](holdout/repeat-tally.csv) | [Medians](holdout/summary.csv) · [Counts](holdout/tally.csv) |

## How the first lookup builds the index

For wide, scattered keys in one field, the [selector](../../../../../crates/kasumi-query/makoto/slices/online/src/online.mkt) chooses a layout from the workspace available. Both reusable layouts pay for 192 sample visits and one pass over 100,000 rows on the first request. They pay for every candidate recheck. The next 31 requests each use a different key, so none can hit the first-answer cache.

### 16 slots

The scan compares blocks of up to 256 full keys and saves their low 16 bits in the same loop. It revisits a block only if the block contains a match. Each later lookup scans the saved fingerprints, then checks the original rows in every possible block. A collision can add work. Only full key equality sets an output bit. The index uses 16 slots here, or 200,064 bytes plus state. It also works with 8–17 available slots on snapshots that fit. A subsequent range releases it and pays to build the packed range index.

Each number below covers the entire prefix, including construction. The previous version at this capacity used seven-bit range keys. The new version won all four rounds at all three lengths, in both CPU and elapsed time.

| Keys | Previous CPU, µs | Current CPU, µs | Previous elapsed, µs | Current elapsed, µs | Previous row rechecks | Current row rechecks |
|---:|---:|---:|---:|---:|---:|---:|
| 1 | 84.229 | 40.894 | 771.179 | 347.840 | 818 | 256 |
| 2 | 90.943 | 49.439 | 821.351 | 458.008 | 1,581 | 512 |
| 32 | 498.047 | 312.500 | 4,556.885 | 2,942.139 | 25,172 | 18,432 |

The [preflights](points/small-audit.csv) report 100,192 construction visits for every prefix. The second key needs no additional construction. The row counts exclude reads of the index itself. Each additional query reads 25,000 fingerprint words here, which explains why links still win at 32 requests. The [four rounds](points/small.csv) alternate execution order with 8,192 starts per process for one and two keys, and 2,048 starts for 32.

[Medians](points/small-summary.csv) · [CPU counters](points/small.time) · [Previous selector patch](previous.patch)

### 40 slots

With room for the two banks of links, the selector builds chains of row IDs. After writing each page of up to 6,252 rows, it checks just the new part of the requested bucket. All newly inserted IDs exceed the page's starting offset in the one-based chain. A predecessor at or below that offset ends the local search. This gives the first answer before leaving the last page, with 31 raw candidate rechecks across the pages. The old implementation probed the completed directory once at the end. Both versions check 795 candidates in total for 32 keys. The posting plans visit 32 postings.

| Selector | CPU for one, µs | CPU for 32, µs | Elapsed for one, µs | Elapsed for 32, µs |
|---|---:|---:|---:|---:|
| Previous directory | 44.251 | 60.730 | 341.522 | 521.912 |
| Collect during build | 44.251 | 61.951 | 364.197 | 530.091 |
| Scan with zero slots | 26.855 | 874.024 | 223.572 | 7,103.516 |

In this [four-round comparison](points/cold-summary.csv) the new directory took 1.221 µs more CPU for 32 keys. Even the isolated scan that saved nothing took longer than the whole budget on the first request. An unchecked row could contain another hit, so the first request must account for every row. The timings do not establish a minimum possible runtime. Each process used 16,384 starts except the 32-key scan, which used 1,024.

[Raw timings](points/cold.csv) · [CPU counters](points/cold.time)

### Removing every first-key recheck

An isolated [variant](comparisons/iso.patch) reserved a separate head for exact matches to the first key. It avoided all raw candidate rechecks for that key by routing every insertion through an extra comparison. The saved reads did not offset the extra work. These measurements used four alternating rounds of 8,192 starts each before the smaller workspace path was added.

| Variant | First key CPU, µs | All 32 CPU, µs | Row rechecks over 32 | Raw measurements |
|---|---:|---:|---:|---|
| Previous directory | 42.72 | 59.20 | 795 | [Timing](comparisons/prior.csv) · [CPU](comparisons/prior.time) |
| [Collect per page](comparisons/m2.patch) | 42.72 | 59.20 | 795 | [Timing](comparisons/m2.csv) · [CPU](comparisons/m2.time) |
| Separate exact chain | 46.39 | 63.48 | 764 | [Timing](comparisons/iso.csv) · [CPU](comparisons/iso.time) |

## What the comparison charges

The [33-workload benchmark](../../../../../crates/kasumi-query/makoto/slices/race/driver.mkt) evaluates 25 main workloads of 32 requests and eight additional ones of 16. The online selector always has 40 available slots. Every pass includes resetting the state, sampling, building or replacing index entries, answering each query, writing the bitmaps and reading every word with the original serial checksum. Input rows are resident. Allocation of reusable buffers is outside the timer for all plans. The prebuilt comparison gives the two posting plans sorted indexes for free. The second comparison adds their radix construction time.

Each run has 18 trials per workload. The [reporter](../../../../../crates/kasumi-query/makoto/slices/race/report/src/main.mkt) compares median online time against the median of the faster conventional plan in each trial. Pooled medians use all 36 raw trials per workload. A median win requires a strictly lower time after rounding to nanoseconds per request. The trial tally requires a margin of at least two milliseconds per batch. A workload can therefore win its median with many tied trials.

## Verification and limits

The [oracle suite](checks.txt) passed 180,420 queries plus shape and size checks. The [tests](../../../../../crates/kasumi-query/makoto/slices/online/checks/src/main.mkt) cover colliding fingerprints, dense duplicates, empty banks, a changing split, dirty slots, page tails, eviction on a range and the last bit of the output. For capacities of 8 through 15 slots, the tests check one row below the limit, exactly at the limit and one row over. Sixteen slots cover all 100,000 rows. The [main](../groups/audit.csv), [additional](../groups/holdout/audit.csv) and [point](../groups/points/audit.csv) audits matched the previous files byte for byte. The [build record](build.txt) includes proof replay. The raw-scan checks test bitmap equality empirically.

These are native Makoto measurements on a loaded shared Apple M2 Ultra. Elapsed time includes scheduler delays. The supplemental macOS user CPU counters have 0.01 s resolution per process and include startup, fixture generation, a posting build and preflight once per process, amortized across all starts. The [point reporter](../../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt) normalizes the measurements to a whole prefix before taking medians. An app restart stopped a partial repeat after 54 trials. The repeat started over from the beginning and only complete runs count. This experiment covers the standalone selector over immutable numeric rows. See [reproduction instructions](../reproduce.md) for the builds, commands, schedules and checks.
