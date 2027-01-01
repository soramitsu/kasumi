# Reusing a first scan without bucket heads

**The first lookup took 8.85 and 8.55 µs of user CPU in two runs on a resident column of 100,000 keys. All 32 lookups took 90.33 µs in each run.** The new [native Makoto method](../../../../../crates/kasumi-query/makoto/slices/column/src/keycolumn.mkt) beat repeated tag scans in both runs. Converting tags to chains was faster than converting them to block masks. The 19.5 µs budget was already exceeded by the end of request two. The [original row workload](#all-33-workloads) won 32/33 medians against prebuilt postings, then 31/33 on repeat.

## What the first scan builds

1. `keycolumn::tiles` writes one 16-bit tag per key in ID order, in the same loop as the minimum XOR against the full key. A zero minimum means at least one hit in a 256-key block. Rechecking that block gives every matching ID. A partial block gets a single scalar pass. The first query in this test revisited one block.
2. A second request converts each page of 4,096 saved tags into 4,096 block masks. The low 12 bits of the tag choose a mask. Each bit stands for one of the page’s 16 blocks. An OR sets the bit, without storing an ID, predecessor or bucket head. Groups of eight tags never cross a block boundary, so two writes to the same position in a group set the same bit. The builder can read all eight previous values before writing any of them.
3. Each page writes its masks one page to the right in the same table. Working backward means the destination holds either spare space or tags already consumed. The conversion reads all 100,000 tags once and makes no full pass over source keys.
4. A probe reads one mask per page and verifies every candidate block against the original 32-bit values. A collision can add work but cannot hide a duplicate. If all keys share a suffix the probe can scan every block.

The two tables together cost 232,768 bytes. There is no temporary array of heads. The [API guide](../../../../../crates/kasumi-query/makoto/slices/column/README.md) describes immutable inputs, the fixed bank split and how to reset state.

## Cost from empty state

Times are **µs per complete sequence**, reported as first run / repeat. Each run used three rounds. Process order reversed in the middle round and the repeat mirrored all three. The column driver sees the whole workload, while the selector receives one key at a time. Each pass starts with resident data, allocated workspace and an empty index. All clearing, extraction where specified, organization, bitmap generation and result consumption are timed. No baseline is subtracted.

| Raw column method | CPU for one | CPU for 32 | Elapsed for one | Elapsed for 32 |
|---|---:|---:|---:|---:|
| Tags to block masks | 8.850 / 8.545 | 90.332 / 90.332 | 123.077 / 106.995 | 1,366.455 / 938.232 |
| Tags to chains | 8.545 / 8.545 | 65.918 / 63.477 | 133.270 / 88.837 | 996.338 / 650.391 |
| Retain tags | 9.155 / 9.155 | 136.719 / 146.484 | 139.618 / 105.743 | 1,675.781 / 1,755.859 |
| Build packed chains immediately | 39.063 / 40.283 | 53.711 / 52.490 | 597.412 / 514.038 | 934.204 / 701.538 |

The first two methods were paired in the [mask run](masks/first-summary.csv) and [repeat](masks/repeat-summary.csv). The other two ran in the [control](control/first-summary.csv) and [repeat](control/repeat-summary.csv) with the same executable. Both methods that convert tags charge 200,000 setup visits across 32 requests. That includes 100,000 keys on request one and 100,000 saved tags on request two. The mask version made 197,712 extra raw visits, including candidate blocks and rescans to emit matching IDs. The chain version made 635. Retaining tags required only 328 extra raw visits but scanned the entire tag array on each later request.

| Extract a column from the original rows on each pass | CPU for one | CPU for 32 | Elapsed for 32 |
|---|---:|---:|---:|
| Tags to block masks | 35.400 / 35.706 | 119.629 / 114.746 | 1,734.619 / 1,281.982 |
| Tags to chains | 34.485 / 35.095 | 97.656 / 90.332 | 1,419.434 / 875.732 |
| Retain tags | 34.485 / 34.485 | 166.016 / 156.250 | 2,419.922 / 1,919.922 |
| Build packed chains immediately | 64.697 / 65.918 | 79.346 / 83.008 | 1,289.063 / 982.300 |

The projection adds 100,000 input visits and writes 400 KB on every pass. All timings use the same full bitmap consumer as the [long row diagnostic](points/row-summary.csv). The preflight compares every bitmap with an independent scan and checks the blocked digest against the serial recurrence.

The native clock measures elapsed time. macOS process counters give user CPU in 0.01-second increments, including startup and one preflight per process. The shared M2 Ultra was heavily loaded. Scheduling delays made elapsed time much higher than CPU time. The mask and chain conversions used 32,768 independent starts for one key and 4,096 for 32. The retained-tag control used 32,768 and 1,024 respectively. Immediate packed construction used 8,192 for both lengths. One tick at 4,096 starts is about 2.44 µs per sequence. The displayed precision reflects normalization.

## Where time goes

The [shorter prefixes](trials/prefix-summary.csv) use 4,096 empty starts per process and three order rotations. Each entry is the median user CPU time in µs for the full prefix. These are separate batches, so small differences can reflect clock resolution.

| Plan | Method | First two | First eight |
|---|---|---:|---:|
| 0 | Tags to block masks | 51.270 | 61.035 |
| 1 | Retain tags | 9.766 | 41.504 |
| 2 | Tags to chains | 53.711 | 53.711 |
| 3 | Immediate packed chains | 39.063 | 41.504 |

Retaining tags wins at two keys. Conversion on the second request incurs most of its cost before any longer-term savings are available. At eight keys the masks still trail the tag-only scan. The order reverses by 32. [Timings](trials/prefix.csv) · [CPU counters](trials/prefix.time)

### Writing marks directly during the first pass

The [direct trials](trials/direct-summary.csv) include clearing every mark array before insertion. The first two experimental directories are isolated builds. The direct byte version stores a one at the low-11-bit offset within each block’s 2,048-byte array, with no read of the previous value. The page version ORs a bit into a 64-bit word for each low-12-bit suffix. Each of the 64 bits covers 128 rows. Both check possible hits against the full key.

| Plan | Method | CPU for one (µs) | CPU for 32 (µs) | Extra raw visits over 32 |
|---|---|---:|---:|---:|
| 0 | Packed control | 41.504 | 53.711 | 400 |
| 1 | [Byte marks](trials/marks.patch) | 41.504 | 131.836 | 389,712 |
| 2 | [Page masks](trials/page.patch) | 56.152 | 90.332 | 104,784 |
| 3 | Tags to block masks | 7.324 | 87.891 | 197,712 |

This pilot used 4,096 starts even for the first key. Use the longer paired runs for first-key precision. [Timings](trials/direct.csv) · [CPU counters](trials/direct.time)

A [wider page](trials/wide.patch) used 8,192 tags, 512 keys per block and 13 suffix bits. The first scan reserved space at the front, then conversion moved forward. It made 203,168 extra visits and used more CPU in all three 32-key pairs. Median process totals were 0.47 seconds for the wider layout and 0.36 seconds for 256-key blocks over 4,096 sequences each. [Timings](trials/wide.csv) · [CPU counters](trials/wide.time)

### Cutting each tag to one byte

The [short-tag pilots](trials/short-summary.csv) all kept the sequential first scan. They needed 12,022 original-key checks after the first answer, compared with 72 using 16-bit tags. Each passed [1,280 byte-tag queries](trials/short-checks.txt) against a full bitmap and counter oracle.

| Plan | Method | CPU for one (µs) | CPU for 32 (µs) |
|---|---|---:|---:|
| 0 | Retain 16-bit tags | 9.155 | 146.484 |
| 1 | [Minimum XOR across 32 bytes](trials/bytes.patch) | 7.935 | 781.250 |
| 2 | [Sum of matching position labels](trials/loc64.patch) | 7.935 | 429.688 |
| 3 | [OR of matching position labels](trials/code64.patch) | 8.240 | 419.922 |

Both label methods can identify a single matching position in a group of 64. Multiple matches trigger a local check. [Timings](trials/short.csv) · [CPU counters](trials/short.time)

## All 33 workloads

The [original row selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) ran twice with 18 trials per workload. The comparisons above use a separate column API. The 33-workload score always starts with four-wide rows and uses the original serial checksum. Online time includes sampling, clearing, construction, adaptation and consumption of exact result bitmaps. Prebuilt plans have sorted postings ready when timing begins. The both-build comparison includes the conventional construction cost too.

A workload win requires a lower median elapsed time per request than the median of the faster conventional plan in each trial. A paired trial requires a two-millisecond batch margin for a win. The pooled comparison recomputes the medians from all 36 trials.

| Run | Wins against prebuilt | Trials won / lost / tied | Wins when both build | Trials won / lost / tied |
|---|---:|---:|---:|---:|
| First | 32/33 | 514 / 61 / 19 | 33/33 | 586 / 7 / 1 |
| Repeat | 31/33 | 494 / 85 / 15 | 33/33 | 586 / 7 / 1 |
| Pooled | 32/33 | 1,008 / 146 / 34 | 33/33 | 1,172 / 14 / 2 |

Random points lost both runs. Single-day equality won the first median and lost the repeat. Across 36 paired trials, single-day equality had 9 wins, 13 losses and 14 ties. Late events won 32 trials, the two shuffled event sequences won 34 and 30, and scattered ticks won 28.

| Workloads | First | Repeat | Pooled | Counts | Scan audit |
|---|---|---|---|---|---|
| 25 main | [450 trials](results.csv) | [450 trials](repeat/results.csv) | [Medians](combined.csv) | [Tally](combined-tally.csv) | [800 queries](../groups/audit.csv) |
| Eight additional | [144 trials](holdout/results.csv) | [144 trials](repeat/holdout/results.csv) | [Medians](holdout/combined.csv) | [Tally](holdout/combined-tally.csv) | [128 queries](../groups/holdout/audit.csv) |

A [longer single-day diagnostic](events/day.csv) ran 4,096 fresh 32-query passes per process. It verified the original counters and digest. Online elapsed batch times were 4,631, 5,132 and 4,616 ms. The faster prebuilt times were 6,602, 6,140 and 5,702 ms. Online won all three longer rounds. Those rounds are separate from the scores above. [Process counters](events/day.time)

The [longer random-point diagnostic](points/row-summary.csv) used all six plan orders and 16,384 fresh starts per process. Median user CPU for all 32 was **62.561 µs online versus 18.921 µs prebuilt**. Median elapsed time was 1,268.524 versus 383.728 µs. Consuming the existing masks alone took 6.104 µs of user CPU. [Timings](points/row.csv) · [Process counters](points/row.time) · [Audit](../groups/points/audit.csv)

## Verification

The [native oracle](../../../../../crates/kasumi-query/makoto/slices/column/checks/src/main.mkt) passed [8,960 queries](checks.txt) across seven methods, plus explicit checks of the mask layout and state transitions. Cases included duplicates, every tag colliding, misses, empty banks, stale buffers, changes to the bank split, page boundaries and a corrupted mask pointing past the last key. Makoto replayed all 858 library obligations and the 15 native examples agreed with the interpreter. Exact agreement with full scans was tested empirically.

The [reporter](../../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt) checks the supplied timings against visit counts, schedules, setup charges and audit digests. Altered records that omitted construction, omitted conversion or undercounted raw visits failed replay. [Build details](build.txt) · [Reproduction and report replay](../reproduce.md)
