# One lookup and 32 random keys

The new [native Makoto selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) can answer an isolated equality query without allocating an index. Its median user CPU time was **27.16 µs for one key**, about 36% below the 42.73 µs taken by the reusable selector. The scan retains no index. For 32 online requests the reusable selector took **62.56 µs** across six rotations. The faster prebuilt plan took **19.23 µs**. The online selector missed 19.5 µs in every rotation.

## All 33 workloads

The [race](../../../../../crates/kasumi-query/makoto/slices/race/driver.mkt) won **32 of 33 pooled medians against prebuilt indexes**. Random points lost both runs. Single-day equality lost the first run and won the repeat. Late events, both shuffled-event sequences and scattered ticks won both runs. Charging both sides for construction gave 33 of 33 in each run.

| Comparison | Run | Workload wins | Losses | Trial wins | Losses | Ties |
|---|---|---:|---:|---:|---:|---:|
| Prebuilt postings | First | 31 | 2 | 492 | 91 | 11 |
| Prebuilt postings | Repeat | 32 | 1 | 531 | 34 | 29 |
| Prebuilt postings | Pooled | 32 | 1 | 1,023 | 125 | 40 |
| Both pay for construction | First | 33 | 0 | 575 | 19 | 0 |
| Both pay for construction | Repeat | 33 | 0 | 591 | 3 | 0 |
| Both pay for construction | Pooled | 33 | 0 | 1,166 | 22 | 0 |

Each pass starts with empty directory state and includes resetting, sampling, building and updating the index, answering every request, writing the bitmaps and consuming every word with the original serial checksum. Reusable buffer allocation and loading the resident rows are outside the timer. Each of the 25 main workloads has 32 requests per pass, and each of the eight additional workloads has 16. Posting indexes are ready before timing the prebuilt comparison. The second comparison charges them for a fresh radix build.

Each workload has 18 trials per run. The [reporter](../../../../../crates/kasumi-query/makoto/slices/race/report/src/main.mkt) compares the median online time with the median of the faster conventional plan in each trial. Pooled medians use all 36 trials per workload. Workload wins require a strictly lower median after rounding to nanoseconds per request. Trial wins require a margin of at least 2 ms per batch. These rules can give different results for short batches.

Each cell below shows online / faster prebuilt, in elapsed microseconds **per request**.

| Workload | First | Repeat | Pooled |
|---|---:|---:|---:|
| Single day | 22.461 / 3.906 | 2.930 / 3.906 | 2.930 / 3.906 |
| Late events | 4.395 / 30.274 | 2.930 / 10.254 | 2.930 / 14.649 |
| Shuffled events, first sequence | 25.391 / 276.368 | 11.719 / 54.688 | 11.719 / 95.704 |
| Shuffled events, second sequence | 11.719 / 269.531 | 11.719 / 49.805 | 11.719 / 57.618 |
| Random points | 3.906 / 1.953 | 2.930 / 1.953 | 2.930 / 1.953 |
| Scattered ticks | 11.719 / 66.406 | 11.719 / 60.547 | 11.719 / 62.500 |

Single-day equality won just 7 of 36 trials with the 2 ms margin, lost 14 and tied 15. In a separate [longer measurement](points/day.csv) with 4,096 fresh starts per process, the selector won all three rotations. The online / faster prebuilt batches took 2,138 / 2,965 ms, 2,129 / 2,592 ms and 1,061 / 2,266 ms. The [CPU counters](points/day.time) also favored online in all three. These measurements are outside the score.

| Layouts | First | Repeat | Pooled |
|---|---|---|---|
| Main | [Trials](first.csv) · [Medians](first-summary.csv) · [Counts](first-tally.csv) | [Trials](repeat.csv) · [Medians](repeat-summary.csv) · [Counts](repeat-tally.csv) | [Medians](summary.csv) · [Counts](tally.csv) |
| Additional | [Trials](holdout/first.csv) · [Medians](holdout/first-summary.csv) · [Counts](holdout/first-tally.csv) | [Trials](holdout/repeat.csv) · [Medians](holdout/repeat-summary.csv) · [Counts](holdout/repeat-tally.csv) | [Medians](holdout/summary.csv) · [Counts](holdout/tally.csv) |

## What happens on the first call

With no available slots and one equality predicate on a single field, the selector checks 256 keys at a time. It combines the comparisons into one flag. On a miss it can skip the whole block without individual branches or bitmap writes. On a hit it revisits those 256 keys to record every matching ID. A partial block is checked once. The scan writes all output words, including zeroes and padding. The 32-key benchmark always uses 40 slots unless explicitly labeled as a scan.

The reusable path specializes the existing sample for one field. It still samples 192 rows, chooses the directory from the observed data, and builds two sets of links in one pass over 100,000 rows. It verifies 31 candidates on the first request and 795 total. The first result is cached. Each of the remaining 31 requests has a different key. No request can use a future key or assume that a value occurs only once.

The following [four rounds](points/cold.csv) alternate forward and reverse order. They include every initialization, bitmap and checksum. Medians are in **microseconds per sequence**, including the first lookup. The two builds were effectively tied for 32 keys. Their first-call difference equals one tick of the process timer after normalization.

| Selector | CPU for one | CPU for 32 | Elapsed for one | Elapsed for 32 |
|---|---:|---:|---:|---:|
| [Previous directory](previous.patch) | 43.34 | 61.95 | 372.32 | 521.49 |
| Current directory | 42.73 | 61.95 | 366.06 | 480.41 |
| Zero-slot scan | 27.16 | 874.02 | 209.66 | 6,622.56 |

The scan made 100,256 inspections for the first key and 3,208,192 for 32 keys. It offers a first-call option for a caller that knows there will be no reuse. The selector does not defer building until the second request in the ordinary 40-slot case. Doing so would charge the stream for both a scan and a build.

[Medians](points/cold-summary.csv) · [Process times](points/cold.time) · [Native reporter](../../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt)

## The 19.5 µs target

The [long comparison](points/1-summary.csv) rotates the three competing plans through all six orders. Each process times 16,384 independent starts. Each rotation uses the faster prebuilt measurement for the corresponding metric. All arms consume every bitmap word with the [same blocked checksum](../groups/README.md). The preflight compares each answer to a raw scan and checks that this calculation matches the serial recurrence. The checksum-only process uses materialized answers. Its cost is never subtracted.

| Per 32 random keys | Online | Faster prebuilt | Checksum only |
|---|---:|---:|---:|
| Median user CPU | 62.56 µs | 19.23 µs | 6.10 µs |
| Median elapsed | 511.05 µs | 144.68 µs | 38.57 µs |

The quickest online rotation took 57.98 µs of CPU. The ready posting lists need only 32 entries for this input. With an unindexed snapshot, even the first query must account for every key because an unchecked row could contain another match. That explains the difference in work. It does not establish a minimum possible runtime.

[Raw rotations](points/1.csv) · [Process times](points/1.time) · [Point audit](../groups/points/audit.csv)

## Other directory designs

These are isolated point experiments on two banks of 50,000 rows each. Each cell shows both user CPU measurements in µs per sequence. Each process ran 8,192 independent starts, in opposite orders between rounds. The exact result masks and digests passed the sweep preflight. The patches are limited to this benchmark and have no role in the 33-workload race.

| Layout | First key | 32 keys | Candidate checks over 32 | Evidence |
|---|---:|---:|---:|---|
| Previous directory | 47.61 / 45.17 | 57.37 / 58.59 | 795 | [Trials](trials/prior.csv) · [CPU](trials/prior.time) |
| [Five recent IDs per bucket](trials/short.patch) | 68.36 / 67.14 | 102.54 / 92.77 | 15,979 | [Trials](trials/short.csv) · [CPU](trials/short.time) |
| [16,384 heads per bank](trials/wide.patch) | 43.95 / 42.72 | 57.37 / 62.26 | 213 | [Trials](trials/wide.csv) · [CPU](trials/wide.time) |
| [Flat 16-bit arrays](trials/flat.patch) | 47.61 / 46.39 | 58.59 / 57.37 | 400 | [Trials](trials/flat.csv) · [CPU](trials/flat.time) |

* The short lists divide the snapshot into pages of 2,500 rows. One 64-bit word stores up to five 12-bit local IDs. A full word requires inspecting the prefix before its oldest ID for possible overflow. This eliminates the per-row predecessor write, but adds page initialization and too many checks.
* The wider directory reduced collisions. Initializing and saving four times the head count erased the benefit over 32 requests.
* The flat layout uses two dedicated arrays of 58,192 unsigned 16-bit entries. It skips the sample and first-answer cache, uses a fixed 13-bit bucket and writes every predecessor directly. It needs a fixed bank split. Its two 32-key measurements split the wins.

## Validation and scope

The [oracle suite](checks.txt) passed 180,080 queries plus shape and size checks. The 96 new cases cover duplicate hits, misses, a dense key, empty banks, partial blocks, word boundaries and changing bank splits. The zero-slot checks independently count the full blocks containing hits. The [main](../groups/audit.csv), [additional](../groups/holdout/audit.csv) and [point](../groups/points/audit.csv) audits matched the previous files byte for byte. They cover 928 workload requests and 4,096 point requests. The [build record](build.txt) includes Makoto proof replay. Full bitmap equality is tested empirically.

These measurements used a loaded, shared Apple M2 Ultra. Tests overlapped other work. Native elapsed times include scheduler delays. User CPU times come from macOS process accounting, including one setup and preflight per process. They are rounded to centiseconds before division by the pass count. The four-round comparison uses 16,384 starts per process except for 32 scans, which use 1,024. These results concern the standalone immutable numeric selector. See [reproduction instructions](../reproduce.md) for commands, schedules and scoring.
