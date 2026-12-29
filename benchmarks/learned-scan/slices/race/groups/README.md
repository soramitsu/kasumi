# Cold lookups, late events and scattered ticks

The online selector won **32 of 33** pooled workload medians against prebuilt postings. Late events and scattered ticks both won in each run and each won 31 of 36 trials. Random point lookups lost both times. Even with a faster equivalent checksum, the median across 14 long batches was 63.5 µs of user CPU per 32 random keys. Six batches came in under 63 µs.

## Workload results

| Comparison | Run | Workload wins | Losses | Ties | Trial wins | Losses | Ties |
|---|---|---:|---:|---:|---:|---:|---:|
| Prebuilt postings | First | 32 | 1 | 0 | 480 | 97 | 17 |
| Prebuilt postings | Repeat | 30 | 3 | 0 | 511 | 68 | 15 |
| Prebuilt postings | Pooled | 32 | 1 | 0 | 991 | 165 | 32 |
| Both pay construction | First | 33 | 0 | 0 | 572 | 21 | 1 |
| Both pay construction | Repeat | 33 | 0 | 0 | 581 | 13 | 0 |
| Both pay construction | Pooled | 33 | 0 | 0 | 1,153 | 34 | 1 |

Each workload has 18 trials per run with independent cold starts over 100,000 resident rows. The main workloads have 32 requests per pass and the additional layouts have 16. Each online pass pays for resetting the directory, sampling, building, replacing and querying its structures, writing full result bitmaps and consuming every word. Input loading and allocation of reusable buffers are outside the timer. Prebuilt plans get sorted postings for free. A separate comparison charges the conventional plans for a fresh radix build on each pass.

The unchanged [race](../../../../../crates/kasumi-query/makoto/slices/race/driver.mkt) rotates all three arms. The [reporter](../../../../../crates/kasumi-query/makoto/slices/race/report/src/main.mkt) compares the online median to the median of the faster conventional time in each trial. Pooled results use the 36 raw trials per workload. Workload medians use strict comparisons after rounding to nanoseconds per request. Trial counts require a margin of at least two milliseconds per batch. These rules can produce different results for short batches. All trials are included.

Each time below is **online / faster prebuilt**, in microseconds per request. Single-day equality lost the repeat by one reported nanosecond, within the rounding uncertainty of the millisecond timer. Shuffled events also lost their second sequence in the repeat.

| Workload | First | Repeat | Pooled | Trial wins / losses / ties |
|---|---:|---:|---:|---:|
| Single day | 3.418 / 3.906 | 3.907 / 3.906 | 3.418 / 3.906 | 8 / 15 / 13 |
| Late events | 2.930 / 8.790 | 2.930 / 41.504 | 2.930 / 23.438 | 31 / 5 / 0 |
| Shuffled events, first sequence | 42.969 / 114.258 | 33.204 / 282.227 | 41.993 / 188.477 | 27 / 9 / 0 |
| Shuffled events, second sequence | 13.672 / 100.586 | 121.094 / 43.946 | 65.430 / 69.336 | 23 / 13 / 0 |
| Random points | 22.949 / 1.953 | 3.418 / 1.953 | 15.137 / 1.953 | 5 / 21 / 10 |
| Scattered ticks | 41.016 / 265.625 | 11.719 / 70.313 | 11.719 / 123.047 | 31 / 5 / 0 |

| Layouts | First | Repeat | Pooled |
|---|---|---|---|
| Main | [Trials](first.csv) · [Medians](first-summary.csv) · [Counts](first-tally.csv) | [Trials](repeat.csv) · [Medians](repeat-summary.csv) · [Counts](repeat-tally.csv) | [Medians](summary.csv) · [Counts](tally.csv) |
| Additional | [Trials](holdout/first.csv) · [Medians](holdout/first-summary.csv) · [Counts](holdout/first-tally.csv) | [Trials](holdout/repeat.csv) · [Medians](holdout/repeat-summary.csv) · [Counts](holdout/repeat-tally.csv) | [Medians](holdout/summary.csv) · [Counts](holdout/tally.csv) |

## Where the point time goes

The [random point workload](audit.csv) requests 32 distinct keys, one at a time. Each has a single hit. A correct selector still has to return *all* matches. Without a uniqueness guarantee or an existing index, an unchecked row could change the answer. The online selector samples 192 rows, builds links over all 100,000 rows once and verifies 795 candidates across the 32 queries. The ready posting plans visit 32 postings. The raw row checks and all organization are inside the online timer.

The [long point measurement](../../../../../crates/kasumi-query/makoto/slices/race/sweep/driver.mkt) tests all six orderings of the competing plans. Each process runs 16,384 cold sequences. The two ways of calculating the same digest alternate which goes first. Times below are medians in **microseconds for all 32 lookups**. Each prebuilt number uses the faster posting plan per rotation for that metric. A separate process times just the checksum on already materialized results. Those measurements are never subtracted from the timings or used as a competitor.

| Digest evaluation | Online CPU | Prebuilt CPU | Digest alone CPU | Online elapsed | Prebuilt elapsed | Online elapsed wins |
|---|---:|---:|---:|---:|---:|---:|
| [Original serial order](points/0-summary.csv) | 113.22 | 67.14 | 52.49 | 1,000.61 | 589.57 | 0/6 |
| [Skip arithmetic on zero blocks](points/1-summary.csv) | 60.73 | 19.53 | 5.80 | 531.37 | 139.95 | 0/6 |

The faster calculation put **four of six** online CPU measurements below 63 µs. The other two were 64.70 and 64.09 µs. Elapsed times exceeded the budget in all six. The [earlier 63 µs figure](../one-pass/README.md) came from a prebuilt plan with the serial checksum. Both posting plans benefit from exactly the same shortcut. Most of the drop in online CPU comes from result consumption.

The original [rolling checksum](../../../../../crates/kasumi-query/makoto/slices/race/points/driver.mkt) performs 50,016 dependent multiply-adds over 32 complete bitmaps. The optional blocked calculation reads all 1,563 words per bitmap. When sixteen consecutive words have a bitwise OR of zero, their exact contribution is to multiply the incoming digest by 37¹⁶ modulo 2⁶⁴. Nonempty blocks and the eleven remaining words use the original recurrence. This works for any incoming digest. Every process checks its timed results against the serial digest. The 33-workload race still uses the original serial loop.

A separate [prefix measurement](points/opening.csv) reversed the order of the one-, two- and 32-key tests in alternate rounds. The [user CPU medians](points/opening.time) were **43.3, 44.9 and 63.2 µs** respectively. The first query alone costs more than the ready plans take to answer all 32 with the same blocked checksum. It accounts for about 69% of the online CPU time in this measurement. The second distinct key verifies 25 candidates and needs no construction.

Across all fourteen archived online batches with 16,384 starts and blocked evaluation, six recorded less than 63 µs per sequence. The median was **63.5 µs**. These comprise six plan rotations, four comparisons with the prior selector and four prefix measurements. Only the first six include both conventional plans. Process counter resolution matters near the threshold.

The [native reporter](../../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt) checks the schedule, counts, means, digests and process log format. Each raw row has its matching process block in file order. The `user` field measures user CPU including setup and one preflight per process, rounded to centiseconds. Dividing that by 16,384 gives a resolution of about 0.61 µs per sequence. The native elapsed timer uses steady milliseconds inside the process. The shared M2 Ultra was heavily loaded and measurements overlapped other work. This explains why CPU and elapsed time differ substantially.

[Serial measurements](points/0.csv) · [Process counters](points/0.time) · [Blocked measurements](points/1.csv) · [Process counters](points/1.time) · [Point oracle](points/audit.csv)

## Changes to the index

The [native Makoto selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) makes three decisions using observed locality, sampled span and the current predicate. It sees no future requests.

* **Late events.** One or two clustered fields now have a second level of min/max bounds. Each group covers up to sixteen 256-row boxes. Rejecting a group skips up to 4,096 rows. Building the groups uses the leaf bounds already in memory. The selector also specializes two-field extrema and complete 64-row bitmap words. The late-event workload still checks 5,120 rows after construction. The savings come from fewer box tests and simpler predicates.
* **Scattered ticks.** For a single scattered field with a sampled span of 128 through 32,766, sixteen available slots can hold 15-bit offsets. The selector clamps values outside the window and checks ambiguous edge matches against the original rows. A proper range can use the same layout as a point. The [audit](holdout/audit.csv) shows 100,192 organization visits, zero row verifications and zero evictions over the whole sequence. The [previous version](../one-pass/holdout/audit.csv) needed 200,192 organization visits, 34,340 checks and 19 evicted slots. The new layout uses 16 slots throughout. An equality-only stream in this span may cost more because each lookup reads the packed field.
* **Wide random points.** The selector still builds two banks of bucket links in one pass. Each iteration can now advance both chains, allowing independent memory loads to overlap. It tests each candidate against the full key and requires predecessor IDs to decrease. Colliding keys and later changes in the bank split preserve exact results.

### Same benchmark, different selector

The [previous selector](previous.patch) and the current release run identical benchmark code. The four pairs alternate which release goes first. The table uses median user CPU per complete sequence. Each process measures 1,024 fresh sequences for each event workload or 16,384 for the point workload. The event measurements retain the serial digest. Both point versions use the blocked digest.

| Workload | Previous CPU | Current CPU | Reduction | Previous data | Current data |
|---|---:|---:|---:|---|---|
| 32 late events | 136.7 µs | 97.7 µs | 29% | [Raw](paired/prior-5.csv) · [CPU](paired/prior-5.time) | [Raw](paired/current-5.csv) · [CPU](paired/current-5.time) |
| 16 scattered ticks | 405.3 µs | 195.3 µs | 52% | [Raw](paired/prior-22.csv) · [CPU](paired/prior-22.time) | [Raw](paired/current-22.csv) · [CPU](paired/current-22.time) |
| 32 random points | 67.7 µs | 63.5 µs | 6% | [Raw](paired/prior-17.csv) · [CPU](paired/prior-17.time) | [Raw](paired/current-17.csv) · [CPU](paired/current-17.time) |

The four current point batches in this comparison were 65.9, 63.5, 63.5 and 63.5 µs. This separate experiment missed 63 µs in every batch. Neither the checksum improvement nor the change to probing delivered a consistent win over prebuilt postings.

### Longer event batches

These are elapsed milliseconds for **512 fresh passes** in each process. Each entry shows online / faster prebuilt. Each of the three orders puts a different plan first. The [event driver](../../../../../crates/kasumi-query/makoto/slices/race/shuffled.mkt) shares the race's input generators, audit, selectors and original serial checksum. Its longer batches are separate from the 33-workload score.

| Workload | Posting bitmap first | Online first | Shortest slice first | Record |
|---|---:|---:|---:|---|
| Late events | 592 / 1,677 | 510 / 1,568 | 194 / 1,495 | [Times](events/5.csv) · [CPU](events/5.time) |
| Scattered ticks | 445 / 2,764 | 1,158 / 3,464 | 1,078 / 2,773 | [Times](events/22.csv) · [CPU](events/22.time) |
| Shuffled events, first sequence | 1,204 / 4,253 | 1,706 / 5,695 | 1,671 / 6,175 | [Times](events/6.csv) · [CPU](events/6.time) |
| Shuffled events, second sequence | 1,105 / 4,455 | 1,260 / 2,858 | 1,154 / 4,235 | [Times](events/6.csv) · [CPU](events/6.time) |

The [single-day follow-up](events/day.csv) used **4,096 cold 32-query passes** per process with the serial checksum. In the same order, times were 2,488 / 3,534, 1,663 / 3,812 and 2,379 / 4,515 ms. Online won all three rotations in both [CPU](events/day.time) and elapsed time. These longer runs leave the losses in the original short batches intact.

## Correctness and scope

Each run compared every bitmap word with a raw scan for [800 main requests](audit.csv) and [128 additional requests](holdout/audit.csv). The point preflight checks 4,096 more queries. It compares both digest evaluations after every request. The zero-trial point check also tests an empty mask, a dense mask and a single nonzero word at each of 1,563 positions with a changing seed.

The [oracle suite](checks.txt) passed 179,984 queries plus size and shape checks. The new tests include clipped offsets at both ends, changing bank splits, stale workspace, group boundaries and a final group with only one live row. The [native builds](build.txt) replayed the declared proof obligations. Bitmap membership is checked empirically.

These results cover a standalone numeric selector on immutable dense snapshots and the two sorted posting plans defined in the [workloads](../README.md). They do not establish a speed guarantee for arbitrary input or a live server. Reset directory state on upgrade. See [reproduction instructions](../reproduce.md) for the exact commands and scoring rules.
