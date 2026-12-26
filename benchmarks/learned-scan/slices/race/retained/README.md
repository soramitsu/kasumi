# Saving an index during the first column scan

**The first scan can retain an index for about 9 µs of user CPU on 100,000 keys. The 32-key sequence still exceeds 19.5 µs.** Immediate construction of packed links was fastest for 32 random lookups. Saving tags first was faster for the first answer. The original row selector won **32 of 33** workload medians against prebuilt indexes and all 33 when both sides paid to build.

## What the scan saves

The [native Makoto implementation](../../../../../crates/kasumi-query/makoto/slices/column/src/keycolumn.mkt) receives one key at a time. It has no hint about how many more will arrive. On a fresh adaptive lookup, one loop writes a 16-bit tag for each key while reducing the minimum XOR against the **full** requested value. A zero minimum triggers an exact check of the 256-key block to find all matching IDs. A short tail is recorded and checked directly. The first request in the benchmark revisits one block. There is no second full column scan.

On request two, `adaptive` converts the tags into links. Each tag still contains the 13 bits needed to choose its bucket. The selector swaps it for the previous head and makes the current one-based ID the new head. Both banks reuse their existing tables. Later requests follow just the two relevant chains. The selector verifies every candidate against the original keys. Low-bit collisions can make this slow, including a full chain walk in the worst case.

| Column method | Setup visits over 32 | Extra raw key visits over 32 | Persistent table bytes |
|---|---:|---:|---:|
| Repeated scan | 0 | 3,216,384 | 0 |
| Original folded links | 100,000 keys | 429 | 232,768 |
| Retain tags | 100,000 keys | 328 | 200,000 |
| Convert tags on request two | 100,000 keys and 100,000 tags | 635 | 232,768 |
| Build packed links immediately | 100,000 keys | 400 | 232,768 |

Reading all 100,000 tags on each later lookup is expensive even though only 72 positions need original-key checks after the initial 256. Conversion avoids those repeated tag scans. The 635 raw checks comprise 256 first-block visits and 379 chain candidates. Direct construction writes four predecessors per 64-bit word and reads just 21 candidates on the first request. Both direct construction and conversion use 16 KiB for temporary heads. The [API guide](../../../../../crates/kasumi-query/makoto/slices/column/README.md) describes the buffers.

## Timings from an empty index

Times below are **µs per complete sequence**. Each cell gives the first run and the repeat. Each run uses three rounds, with the process order reversed in the middle round. The repeat starts in reverse order. User CPU comes from macOS process accounting, rounded to centiseconds before normalization. Native elapsed time includes scheduling delays on a heavily loaded shared Apple M2 Ultra.

| Raw column | CPU for one | CPU for 32 | Elapsed for one | Elapsed for 32 |
|---|---:|---:|---:|---:|
| Scan | 7.324 / 6.714 | 224.609 / 224.609 | 65.735 / 63.080 | 2,024.414 / 1,958.984 |
| Folded links | 50.049 / 52.490 | 64.697 / 64.697 | 560.181 / 457.397 | 668.823 / 666.016 |
| Retain tags | 9.460 / 9.155 | 136.719 / 136.719 | 132.294 / 106.506 | 1,704.102 / 1,421.875 |
| Packed links | 36.621 / 39.063 | 52.490 / 51.270 | 523.804 / 506.226 | 796.753 / 706.177 |
| Adaptive | 9.155 / 9.460 | 65.918 / 68.359 | 92.865 / 79.498 | 593.140 / 727.051 |
| Packed links in the adaptive run | 35.400 / 36.621 | 50.049 / 50.049 | 310.303 / 319.336 | 487.793 / 517.578 |

The two packed rows show the same algorithm in separate comparisons. In the first comparison, packing and direct bucket selection cut CPU time for 32 by roughly a fifth relative to folded links. Elapsed time was higher in both runs. The packed plan alone already exceeded the 19.5 µs budget on its first key. The adaptive plan answered the first key well within that CPU budget and spent the rest on conversion, probes and complete result bitmaps.

**Extraction from four-wide rows costs another pass.** The following runs charge for reading the original rows and writing 400 KB of keys inside each timed sequence. They use the same schedule as the raw-column runs.

| Start with rows | CPU for one | CPU for 32 | Elapsed for one | Elapsed for 32 |
|---|---:|---:|---:|---:|
| Scan | 34.180 / 33.264 | 253.906 / 244.141 | 373.199 / 316.284 | 2,879.883 / 2,291.992 |
| Folded links | 75.684 / 74.463 | 91.553 / 87.891 | 772.583 / 668.335 | 975.708 / 899.292 |
| Retain tags | 35.095 / 36.011 | 185.547 / 166.016 | 520.508 / 452.423 | 1,973.633 / 1,971.680 |
| Packed links | 61.035 / 62.256 | 74.463 / 75.684 | 1,022.583 / 804.932 | 1,104.370 / 934.082 |
| Adaptive | 36.011 / 35.095 | 97.656 / 97.656 | 354.126 / 330.292 | 926.392 / 1,017.090 |
| Packed links in the adaptive run | 64.697 / 62.256 | 79.346 / 76.904 | 607.300 / 461.670 | 724.731 / 809.204 |

The [driver](../../../../../crates/kasumi-query/makoto/slices/race/column/driver.mkt) starts with resident input and allocated workspace. Each sequence resets state and pays for all initialization, organization, conversion, candidate checks, mask writes and consumption. The blocked checksum reads the full mask and checks against the original serial recurrence in preflight. There is no subtraction for the checksum. The 32 requests are successive calls, without batching or assumptions about uniqueness. Each scan or tag process uses 32,768 starts for one key and 1,024 for 32. Adaptive lookup uses 32,768 and 8,192, respectively. Both immediate chain methods use 8,192 at either length.

| Comparison | First run | Repeat |
|---|---|---|
| Scans and folded links | [Medians](columns/first-summary.csv) · [Data](columns/first.csv) · [CPU](columns/first.time) | [Medians](columns/repeat-summary.csv) · [Data](columns/repeat.csv) · [CPU](columns/repeat.time) |
| Tags and packed links | [Medians](fast/first-summary.csv) · [Data](fast/first.csv) · [CPU](fast/first.time) | [Medians](fast/repeat-summary.csv) · [Data](fast/repeat.csv) · [CPU](fast/repeat.time) |
| Adaptive and packed links | [Medians](adaptive/first-summary.csv) · [Data](adaptive/first.csv) · [CPU](adaptive/first.time) | [Medians](adaptive/repeat-summary.csv) · [Data](adaptive/repeat.csv) · [CPU](adaptive/repeat.time) |

## All 33 workloads

The [unchanged row selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) ran the original 33 workloads with 18 trials each. The column options above are separate experiments. The score uses native elapsed times and the original serial checksum. Each workload compares the online median to the median of the faster prebuilt plan in each trial. A trial win requires a two-millisecond batch margin. A workload win requires a lower median after rounding to nanoseconds per request.

| Comparison | Workload wins | Losses | Trial wins | Losses | Ties |
|---|---:|---:|---:|---:|---:|
| Prebuilt postings | 32 | 1 | 517 | 60 | 17 |
| Both pay to build | 33 | 0 | 582 | 12 | 0 |

Random points lost again. Single-day equality won its median with 6 trial wins, 4 losses and 8 ties. Late events won 12 of 18, the two shuffled event sequences won 13 and 14, and scattered ticks won 15. The [previous run](../column/README.md) also won 32 medians against prebuilt postings.

| Workloads | Timings | Medians | Counts | Full-scan audit |
|---|---|---|---|---|
| 25 main | [450 trials](results.csv) | [Summary](summary.csv) | [Tally](tally.csv) | [800 queries](../groups/audit.csv) |
| Eight additional | [144 trials](holdout/results.csv) | [Summary](holdout/summary.csv) | [Tally](holdout/tally.csv) | [128 queries](../groups/holdout/audit.csv) |

The [longer row diagnostic](points/row-summary.csv) uses the same blocked checksum as the column test. Across all six plan orders and 16,384 fresh starts per process, median user CPU for 32 random points was **63.782 µs** online versus **19.226 µs** prebuilt. Elapsed medians were 779.145 and 223.633 µs. Consuming precomputed masks alone cost 6.409 µs of user CPU. The two prebuilt plans started with sorted postings and saw 32 postings in total. [Timings](points/row.csv) · [CPU](points/row.time) · [Audit](../groups/points/audit.csv)

## Checks and reproduction

The [independent oracle](../../../../../crates/kasumi-query/makoto/slices/column/checks/src/main.mkt) passed [6,400 queries](checks.txt) over five methods. It checks every mask word, padding, sentinels and counters. Cases include empty banks, short tails, duplicates, misses, all keys sharing a tag, stale tables, changed splits, a corrupted link and the in-place transition. Makoto replayed the proof obligations and all nine native examples agreed with the interpreter. Bitmap equality is checked empirically.

[Build record](build.txt) · [Reproduction and replay](../reproduce.md) · [Source difference for the first two comparisons](before-adaptive.patch)
