# One-pass indexing for scattered equality

**The selector won 32 of 33 pooled workload medians against prebuilt postings.** Each individual run won 31, and 30 workloads won in both runs. Random point hits lost both times. Late events lost the first run and scattered ticks lost the repeat. The second full scan is gone. Relative to the [deferred implementation](../deferred/README.md), the first lookup cost about 10 µs more CPU, while a sequence of two distinct keys saved 34 µs and a sequence of 32 saved 39 µs.

## Workload comparison

| Cost model | Run | Workload wins | Losses | Ties | Trial wins | Losses | Ties |
|---|---|---:|---:|---:|---:|---:|---:|
| Prebuilt postings | First | 31 | 2 | 0 | 483 | 94 | 17 |
| Prebuilt postings | Repeat | 31 | 2 | 0 | 478 | 98 | 18 |
| Prebuilt postings | Pooled | 32 | 1 | 0 | 961 | 192 | 35 |
| Both pay construction | First | 33 | 0 | 0 | 571 | 23 | 0 |
| Both pay construction | Repeat | 33 | 0 | 0 | 563 | 31 | 0 |
| Both pay construction | Pooled | 33 | 0 | 0 | 1,134 | 54 | 0 |

The online timer includes reset, sampling, organization, replacement, filtering and bitmap production. Every pass starts from empty state over 100,000 resident rows. The selector sees one request at a time. The prebuilt arms receive their sorted postings for free. A separate comparison charges them for a fresh radix build. All three arms consume all 1,563 bitmap words with the same serial checksum. Input loading and reusable buffer allocation are outside the timer.

Each run used 18 trials per workload. Main passes contain 32 requests and the eight additional layouts keep their 16-request passes. The [native reporter](../../../../../crates/kasumi-query/makoto/slices/race/report/src/main.mkt) chooses the faster conventional plan per trial and pools all 36 trials before taking group medians. Individual trials require a margin of at least 2 ms per batch. Group medians use strict comparisons. Both runs were on a heavily loaded shared host and overlapped separate diagnostic work. No timing samples were discarded.

Each entry below shows online / faster prebuilt median microseconds per request. Short batches were sensitive to scheduling, especially for late events. Single-day equality won both medians, with 15 of 36 trials inside the timer margin.

| Workload | First | Repeat | Pooled | Pooled trial wins / losses / ties |
|---|---:|---:|---:|---:|
| Single-day equality | 2.930 / 3.906 | 2.930 / 3.906 | 2.930 / 3.906 | 9 / 12 / 15 |
| Late events | 34.180 / 18.555 | 3.906 / 13.184 | 5.860 / 13.672 | 22 / 14 / 0 |
| Shuffled events, first sequence | 21.485 / 62.500 | 23.438 / 114.258 | 21.485 / 82.031 | 25 / 10 / 1 |
| Shuffled events, second sequence | 17.578 / 251.953 | 11.719 / 97.657 | 13.672 / 204.102 | 28 / 7 / 1 |
| Random point hits | 3.906 / 1.953 | 3.418 / 1.953 | 3.906 / 1.953 | 2 / 18 / 16 |
| Scattered ticks | 23.438 / 224.610 | 125.001 / 48.828 | 56.641 / 64.453 | 21 / 15 / 0 |

Scattered ticks start with three point queries, then switch to a range. The [additional audit](holdout/audit.csv) shows one link build followed by one packed-key build on that change. The latter still costs a full pass. The selector performs no further builds on that sequence.

| Dataset | First run | Repeat | Pooled |
|---|---|---|---|
| Main | [Raw](first.csv) · [Medians](first-summary.csv) · [Counts](first-tally.csv) | [Raw](repeat.csv) · [Medians](repeat-summary.csv) · [Counts](repeat-tally.csv) | [Medians](summary.csv) · [Counts](tally.csv) |
| Additional layouts | [Raw](holdout/first.csv) · [Medians](holdout/first-summary.csv) · [Counts](holdout/first-tally.csv) | [Raw](holdout/repeat.csv) · [Medians](holdout/repeat-summary.csv) · [Counts](holdout/repeat-tally.csv) | [Medians](holdout/summary.csv) · [Counts](holdout/tally.csv) |

## Where the second scan went

The [native Makoto selector](../../../../../crates/kasumi-query/makoto/slices/online/src/online.mkt) builds compact links during the first full pass over a wide, scattered field. It then checks every candidate in the corresponding buckets. A second distinct key only probes its own buckets. It has no build step. The [previous selector](previous.patch) scanned the raw field for the first key and read it all again to build links on the second key.

The selector uses its existing 192 sampled values to count occupied low 12-bit buckets. When at least 176 buckets are occupied, each insertion can use those bits directly. With more collisions it applies a multiplicative hash. Neither choice establishes a match. The raw unsigned 32-bit key decides membership. The selector cannot assume a hit is unique. Even after a successful first hit, any unseen row might hold another copy.

The [main audit](audit.csv) shows 31 candidate checks on key one and 25 on key two. Construction and sampling cost 100,192 visits on the first key. The second key and the next 30 each have zero construction visits. A pathological bucket could still require checking every row.

| Distinct random keys | Previous row visits | Current row visits | Previous CPU per sequence | Current CPU per sequence | Faster prebuilt CPU per sequence |
|---|---:|---:|---:|---:|---:|
| 1 | 100,192 | 100,223 | 34 µs | 44 µs | 2 µs |
| 2 | 200,212 | 100,248 | 83 µs | 49 µs | 4 µs |
| 32 | 200,970 | 100,987 | 151 µs | 112 µs | 63 µs |

The first lookup costs about 10 µs more CPU. Two keys cost 41% less and 32 cost 26% less. The faster prebuilt plan still has a substantial lead at all three lengths. Its postings are ready before the timer starts. The online selector scans 100,000 rows, writes and stores the links and verifies candidates. All arms produce the same full bitmap and consume every word.

The 18-slot directory uses two banks of 4,096 one-based 16-bit heads and 16-bit predecessor links. Ordered groups of 16 insertions write four words. The nineteenth slot caches the first exact bitmap, including an empty one. It remains valid across different keys until a proper range replaces the directory with packed keys. Active storage with the cache and state is 238,216 bytes. The benchmark reserves 500,800 bytes as before. Temporary heads take 8 KiB. Reset the state when changing implementations, even for an unchanged snapshot.

## Interleaved timing of both versions

The [sweep](../../../../../crates/kasumi-query/makoto/slices/race/sweep/driver.mkt) alternated which version ran first and rotated the order of all three plans. Each online process timed 4,096 independent starts. The prebuilt arms used 131,072 passes for one query, 65,536 for two, and 4,096 for 32. Each rotation starts with a raw scan oracle outside the timer. All self-organization remains inside the timer on every pass.

Median elapsed times below are **microseconds per query**. For each version the comparison uses the faster prebuilt arm per rotation. The shared M2 Ultra was under heavy load, so these longer wall-time batches include considerable scheduling delays. The CPU table above uses median process user time divided by the number of sequences. It includes setup, the oracle and one conventional build per process, amortized across passes. The counters are rounded to centiseconds. Only native elapsed times determine benchmark wins.

| Sequence | Previous online | Previous prebuilt | Current online | Current prebuilt | Current wins |
|---|---:|---:|---:|---:|---:|
| One random point | 258.545 | 19.554 | 321.045 | 19.615 | 0/3 |
| Two random points | 380.127 | 18.227 | 205.688 | 17.624 | 0/3 |
| 32 random points | 36.621 | 17.754 | 30.960 | 18.234 | 0/3 |
| One day | 259.766 | 26.466 | 216.797 | 26.428 | 0/3 |
| 32 day requests | 23.964 | 38.773 | 27.809 | 34.370 | 3/3 |

| Version | One and 32 queries | Two queries | Process counters in CSV order |
|---|---|---|---|
| [Previous](../deferred/README.md) | [Raw](prior/sweep.csv) · [Summary](prior/summary.csv) | [Raw](prior/two.csv) · [Summary](prior/two-summary.csv) | [Sweep](prior/sweep.time) · [Two](prior/two.time) |
| [Current](../../../../../crates/kasumi-query/makoto/slices/online/README.md) | [Raw](points/sweep.csv) · [Summary](points/summary.csv) | [Raw](points/two.csv) · [Summary](points/two-summary.csv) | [Sweep](points/sweep.time) · [Two](points/two.time) |

The [Makoto reporter](../../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt) checks the new two-key timings against the corresponding full-scan audit. It sums the first two queries’ work counters and compares the cumulative bitmap digest against the second query. A wrong digest, mismatched audit or truncated input fails replay.

The [longer prefix experiment](points/prefix-summary.csv) varied the sequence from one to 2,048 requests and tested both the standard serial checksum and an eight-lane checksum. It ran 12 trials per length with fresh state on every pass. At 2,048 distinct random keys the serial median favored online, 3.540 versus 4.395 µs per request, but the [individual trials](points/prefixes.csv) split 5 wins, 6 losses and 1 tie. The eight-lane trials split 6–6. These results give no reliable sequence length at which random lookups start to win.

## Longer event batches

Both shuffled-event sequences won all three plan rotations in the [separate diagnostic](shuffled/results.csv). Each entry shows online / faster prebuilt milliseconds for **512 fresh 32-query passes**. The [process counters](shuffled/process.time) follow CSV row order.

| Sequence | Bitmap first | Online first | Shortest slice first |
|---|---:|---:|---:|
| First | 1,138 / 3,447 | 1,435 / 6,015 | 1,640 / 6,585 |
| Second | 1,282 / 5,170 | 1,652 / 4,635 | 1,441 / 4,582 |

Late events split the first run 9–9. A [follow-up](late/summary.csv) increased the batch from 32 to 96 fresh passes with the [same requests](late/audit.csv). The online median was 47.201 µs per request against 57.292 µs prebuilt, with [11 wins, 6 losses and 1 tie](late/results.csv). All supplemental measurements are separate from the 33-workload score.

## Correctness and scope

Both runs verify [800 main queries](audit.csv) and [128 additional queries](holdout/audit.csv) against a full scan word by word. The [point checkpoints](points/audit.csv) cover two 2,048-query streams. The [oracle suite](checks.txt) passed 179,264 queries plus shape and size checks. Tests include deliberately colliding keys, identical low bits, different bank splits, stale storage, repeated hits and misses, and a switch to ranges. The [native builds](build.txt) replay the declared proof obligations. Exact membership is checked empirically.

The [long-chain test](../../../../../crates/kasumi-query/makoto/slices/online/checks/src/main.mkt) gives all 192 sampled keys different buckets, then puts every unsampled row in one bucket. Both a hit and a colliding miss check all 99,808 candidates, including the last ID of each full bank. A repeat of the first hit recovers the entire bitmap with zero candidate visits. This is a worst case for the sampling heuristic.

The results apply to the standalone selector over immutable, dense unsigned numeric snapshots and the two sorted-posting plans in the [workload definitions](../README.md). See the [reproduction commands](../reproduce.md) for the source assembly, timing, and validation steps.
