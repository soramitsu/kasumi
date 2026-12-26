# Reusing the first scan without conversion

**The first lookup built a reusable index in 8.85 and 9.46 µs of user CPU on a resident 100,000-key column. All 32 lookups took 122.07 and 119.63 µs.** The 19.5 µs budget was exceeded at the fourth query. The [original row workload](#all-33-workloads) won **32 of 33** medians against prebuilt postings in both runs. Random points lost both times.

## What the first scan saves

The native Makoto [capture and probe functions](../../../../../crates/kasumi-query/makoto/slices/column/src/keycolumn.mkt#L1163) receive one key at a time. The caller supplies the two original banks, two tables of 50,000 unsigned 16-bit tags, two shape words, output space and counters. The index occupies 200,008 bytes including the shape words. See the [calling example](../../../../../crates/kasumi-query/makoto/slices/column/README.md#keeping-the-first-index-read-only).

1. `capture` buffers up to 32 keys from each bank and counts the bit positions that vary in each half. It saves the half with more varying bits in that bank, favoring the low half on a tie. The sample contributes to both the index and the first answer.
2. Each full group of 256 remaining keys produces 256 tags in ID order and a minimum XOR against the full requested key. A zero minimum triggers a reread of that group to emit all exact matches. The tail is handled directly. The builder writes sequentially and needs no bucket heads.
3. `probe` takes immutable slices for both tables and the shape. It compares each group of 256 tags against the chosen half of the request. In a positive group, a 16-bit mask identifies potential matches in each set of 16 positions. The reader walks the set bits and checks the full key at every candidate. It checks a partial group directly. Duplicate keys, tag collisions and unequal bank lengths are supported.

The first query visited 100,000 keys for construction and revisited one positive group of 256. The next 31 lookups made only 72 more full-key checks. **They also read all 100,000 tags on every request**, at least 6.2 MB in total. The smaller candidate count saves raw reads. It does little to reduce tag traffic.

## Cost from empty state

All times in the next two tables are **µs per complete sequence**, first run / repeat. The two horizons use separate processes. Each starts with resident input, allocated scratch space and a fresh index on every pass. Sampling, clearing, any projection, index writes, checks of candidate keys, bitmap production and consumption all count. The [column driver](../../../../../crates/kasumi-query/makoto/slices/race/column/driver.mkt) preflights each answer against a full scan and verifies the blocked bitmap checksum against the serial recurrence. No baseline is subtracted.

| Resident column | CPU for one | CPU for 32 | Elapsed for one | Elapsed for 32 |
|---|---:|---:|---:|---:|
| Read-only probes | 8.850 / 9.460 | 122.070 / 119.629 | 128.601 / 104.797 | 1,759.277 / 1,160.645 |
| Original low tags, paired | 9.766 / 8.545 | 146.484 / 148.926 | 148.651 / 70.679 | 2,460.938 / 1,417.236 |
| Original low tags, control | 9.155 / 8.850 | 146.484 / 136.719 | 122.528 / 93.933 | 2,262.695 / 1,444.336 |
| Immediate packed links | 39.063 / 40.283 | 53.711 / 56.152 | 602.905 / 400.269 | 926.880 / 715.576 |

The new reader saved 16.7% and 19.7% of user CPU relative to the paired low tags over 32 requests. It won six of six CPU comparisons and five of six elapsed comparisons. The first lookup alone had no repeatable speed advantage. The packed index remains faster over 32 requests. Even its initial construction exceeded the full budget.

| Column extracted from four-wide rows on every pass | CPU for one | CPU for 32 | Elapsed for 32 |
|---|---:|---:|---:|
| Read-only probes | 34.485 / 35.706 | 148.926 / 146.484 | 2,060.547 / 1,436.523 |
| Original low tags, paired | 35.400 / 35.095 | 175.781 / 168.457 | 3,007.080 / 1,571.045 |
| Immediate packed links | 63.477 / 67.139 | 83.008 / 79.346 | 1,218.140 / 870.972 |

Projection adds 100,000 visits and writes a 400 KB column inside the timer. Setup stays at 100,000 rows for the resident column and 200,000 with projection, for both horizons. Arms 23 and 24 are the new method, 13 and 14 the original low tags, 15 and 16 packed. Odd arm numbers use resident columns. [Paired first run](probes/first-summary.csv) · [Paired repeat](probes/repeat-summary.csv) · [Control](control/first-summary.csv) · [Control repeat](control/repeat-summary.csv)

Each run has three rounds, reversing order in the middle. The repeat mirrors the first run. Paired runs use 32,768 starts for one key and 4,096 for 32. The control uses 32,768 and 1,024 for the original tags and 8,192 for both packed horizons. Native steady milliseconds measure elapsed time. Supplemental macOS user CPU includes process setup and one preflight per process. A 0.01-second CPU tick at 4,096 starts is 2.44 µs per sequence. The [M2 Ultra](build.txt) was heavily loaded and the studies overlapped. Scheduling delays were substantial. The 9 µs figure describes CPU consumption.

## Where the time goes

The [short sequences](trials/prefix-summary.csv) used 16,384 empty starts per process with three order rotations. The cells give median user CPU in µs from the beginning of the sequence. The first two plans are identified by the same plan numbers in the [shifted-key test](trials/skew-summary.csv).

| Plan | Two keys | Three | Four | Eight |
|---|---:|---:|---:|---:|
| 0 · Read-only probes | 12.817 | 17.090 | 20.142 | 34.180 |
| 1 · Original low tags | 12.817 | 17.700 | 21.973 | 39.673 |

On the ordinary random data both banks chose the low half. The [reader trials](trials/filters-summary.csv) kept the saved tags and driver fixed. Median CPU for 32 requests was 144.043 µs for the original reader, 117.188 for [position masks](trials/lanes.patch), 146.484 for [sums of matching labels](trials/sum.patch) and 134.277 for [512-tag OR reductions](trials/or.patch), plans 0 through 3 respectively. Position masks won all three rounds. The new column functions add the independent half choice for each bank.

The [shifted-key input](trials/skew.patch) makes the low half constant on the left and the high half constant on the right. Choosing the informative half reduced extra full-key visits from 900,529 to 571 and median user CPU from 1,093.75 to 122.07 µs across 32 lookups. Both returned the same bitmaps. The old reader used only 64 starts per 32-key process on this expensive input, so its CPU tick was 156.25 µs. A prefix unrepresentative of later data can still produce a poor choice. This test is outside the scored workloads.

### Storing positions directly

Both alternatives leave a finished directory after the first request. Each uses 13 pages of 4,096 64-bit words per bank, 851,968 bytes total for the two tables. Clearing and building are timed. The [coordinate grid](grid/grid.patch) records the two coordinates of each four-row group in separate halves of a word. It checks the Cartesian product of candidate coordinates. The [offset directory](offsets/offsets.patch) stores the last five matching 12-bit positions per cell in a page of 4,095 keys. A full cell also requires checking the prefix before the oldest retained position. This preserves duplicates even after eviction.

| Directories | CPU for one (µs) | CPU for 32 (µs) | Extra raw visits over 32 |
|---|---:|---:|---:|
| [Grid](grid/summary.csv) | 53.711 | 83.008 | 6,336 |
| [Five offsets](offsets/summary.csv) | 51.270 | 70.801 | 2,934 |
| Packed links in both trials | 39.063 | 53.711 | 400 |

Each directory is plan 0 in its own file. Plan 1 is packed, plan 2 the old tag reader. Both alternatives passed 1,280 queries against an exact bitmap oracle. Their initial writes outweighed the probe savings. They remain isolated experiments.

## All 33 workloads

The [unchanged row selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) receives four-wide rows and one request at a time. The score uses the original serial bitmap checksum. It includes all online sampling, clearing, construction, subsequent adaptation and consumption. The prebuilt comparison starts with sorted postings available. The second comparison adds the conventional build cost.

A workload win requires a lower median elapsed time per query than the median of the faster prebuilt time in each paired trial. Individual trial wins require a two-millisecond batch margin. Each run includes 25 main workloads and eight held out, 18 trials each. Pooling recomputes the medians over 36 trials per workload.

| Run | Prebuilt wins | Trials won / lost / tied | Both pay construction | Trials won / lost / tied |
|---|---:|---:|---:|---:|
| [First](tally.csv) and [holdout](holdout/tally.csv) | 32/33 | 512 / 58 / 24 | 33/33 | 587 / 7 / 0 |
| [Repeat](repeat/tally.csv) and [holdout](repeat/holdout/tally.csv) | 32/33 | 510 / 67 / 17 | 33/33 | 582 / 12 / 0 |
| [Pooled](combined-tally.csv) and [holdout](holdout/combined-tally.csv) | 32/33 | 1,022 / 125 / 41 | 33/33 | 1,169 / 19 / 0 |

The next table reports [pooled main](combined.csv) and [held-out](holdout/combined.csv) medians in µs **per request**. These are the original row results. The column experiments do not enter the score.

| Workload | Online | Prebuilt | Trials won / lost / tied |
|---|---:|---:|---:|
| Single day | 2.930 | 3.906 | 9 / 7 / 20 |
| Late events | 2.930 | 22.949 | 29 / 7 / 0 |
| Shuffled events, first sequence | 58.594 | 270.508 | 32 / 4 / 0 |
| Shuffled events, second sequence | 69.336 | 292.969 | 28 / 8 / 0 |
| Scattered ticks | 27.344 | 332.031 | 27 / 9 / 0 |
| Random points | 3.418 | 1.953 | 1 / 17 / 18 |

Random points lost both medians. The [six-order diagnostic](points/row-summary.csv) used 16,384 fresh 32-key sequences per process and the same blocked consumer as the column experiments. Median CPU for the whole sequence was **63.782 µs online versus 19.531 µs prebuilt**. Elapsed medians were 1,053.803 and 289.490 µs. Consuming existing masks alone took 6.409 µs CPU. All six online rotations exceeded 19.5 µs. [Measurements](points/row.csv) · [Process counters](points/row.time)

Single-day equality won both medians but tied in 20 of 36 trials. A separate [equality specialization](equality/eq.patch) used direct comparisons in complete 64-row groups. It lost the day and point workloads in [both runs](equality/combined.csv), leaving 31/33 against prebuilt postings. The longer day measurements showed mixed results. Over [8,192 starts](equality/paired.csv) it used 103.15 µs per sequence versus 108.03 for the original. In [four plan rotations](equality/rotations.csv) over 4,096 starts it took 107.42 versus 104.98 µs. Both variants beat both prebuilt plans in elapsed time in every long rotation. The specialization remains a patch.

## Verification

The [column oracle](../../../../../crates/kasumi-query/makoto/slices/column/checks/src/main.mkt) passed [10,240 requests across eight methods](checks.txt), plus 16 mixed-bank boundary lookups and malformed state checks. It checks the saved tags against independent variation counts, exact candidate visits and every output bit. The library replayed 1,022 proof obligations and all 20 native examples agreed with the interpreter. These are unreviewed local builds.

The [point reporter](../../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt) and [trial reporter](trials/compare.mkt) check schedules, visits, setup, sequence digests and timing normalization. The shifted dataset has its own raw-scan preflight and cross-plan digest comparison. [Rebuild and replay](../reproduce.md) · [Timed commands](reproduce.md)
