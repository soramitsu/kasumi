# Deferred point indexing and shuffled events

This page archives the two-scan implementation. The [next experiment](../one-pass/README.md) builds links on the first scan and measures the cost of two distinct keys directly.

**The online selector won 32 of 33 pooled workload medians against prebuilt indexes.** Both shuffled-event sequences won in both runs and all six longer comparisons. Random point hits were the one pooled loss. Deferring construction made the first lookup cheaper but increased total work for 32 distinct keys.

| Cost model | Run | Workload wins | Losses | Ties | Trial wins | Losses | Ties |
|---|---|---:|---:|---:|---:|---:|---:|
| Prebuilt postings | First | 31 | 2 | 0 | 509 | 67 | 18 |
| Prebuilt postings | Repeat | 32 | 1 | 0 | 529 | 48 | 17 |
| Prebuilt postings | Pooled | 32 | 1 | 0 | 1,038 | 115 | 35 |
| Both pay construction | First | 33 | 0 | 0 | 586 | 6 | 2 |
| Both pay construction | Repeat | 33 | 0 | 0 | 586 | 8 | 0 |
| Both pay construction | Pooled | 33 | 0 | 0 | 1,172 | 14 | 2 |

Every pass starts with empty state over the same 100,000 resident rows. The online timer includes reset, sampling, scans, caching, directory construction, replacement, filtering, bitmap production and the serial checksum of all 1,563 words. Only input preparation and reusable buffer allocation are shared setup. The prebuilt comparison gives both conventional plans sorted postings for free. The second cost model charges them a fresh radix build.

Each run used 18 trials per workload. The [reporter](../../../../../crates/kasumi-query/makoto/slices/race/report/src/main.mkt) selects the faster posting plan per trial, then pools all 36 trials for each median. A trial win requires a margin of at least 2 ms per batch. Workload medians use strict comparisons. The 25 main workloads keep 32 requests per pass and the eight additional layouts keep 16. The first run overlapped other work, including separate diagnostics. The repeat used the same schedule on a less busy host. All trials are included.

Each entry gives online / prebuilt median microseconds per request.

| Workload | First | Repeat | Pooled | Pooled trial wins / losses / ties |
|---|---:|---:|---:|---:|
| Single-day equality | 2.930 / 3.906 | 2.930 / 3.906 | 2.930 / 3.906 | 5 / 11 / 20 |
| Shuffled events, first sequence | 12.696 / 36.133 | 11.719 / 73.243 | 11.719 / 51.758 | 28 / 8 / 0 |
| Shuffled events, second sequence | 48.828 / 150.391 | 11.719 / 48.828 | 11.719 / 84.961 | 31 / 5 / 0 |
| Random point hits | 3.906 / 1.953 | 4.883 / 1.953 | 4.395 / 1.953 | 2 / 32 / 2 |
| Scattered ticks | 66.407 / 66.406 | 23.438 / 39.063 | 33.204 / 54.688 | 23 / 11 / 2 |

Scattered ticks counted as a first-run loss by 1 ns per query after rounding. Both raw batch medians were 17 ms. Single-day equality won both workload medians, with 20 of 36 short trials tied inside the clock margin.

| Dataset | First | Repeat | Pooled |
|---|---|---|---|
| Main | [Raw](first.csv) · [Medians](first-summary.csv) · [Counts](first-tally.csv) | [Raw](repeat.csv) · [Medians](repeat-summary.csv) · [Counts](repeat-tally.csv) | [Medians](summary.csv) · [Counts](tally.csv) |
| Additional layouts | [Raw](holdout/first.csv) · [Medians](holdout/first-summary.csv) · [Counts](holdout/first-tally.csv) | [Raw](holdout/repeat.csv) · [Medians](holdout/repeat-summary.csv) · [Counts](holdout/repeat-tally.csv) | [Medians](holdout/summary.csv) · [Counts](holdout/tally.csv) |

## What changed

The [native Makoto selector](../../../../../crates/kasumi-query/makoto/slices/online/src/online.mkt) sees one request at a time. For a wide scattered numeric field, it answers the first equality by scanning the raw rows and remembering the exact key and bitmap. That takes one pool slot, down from 38 for the [previous directory](previous.patch). A repeat, including a repeat miss, uses the saved bitmap. An empty or unrestricted query preserves it.

The second distinct key discards that bitmap, reads the field again and builds an 18-slot directory. Each bank has 4,096 heads and one 16-bit predecessor per row. Every candidate is checked against the original value. A proper range switches to packed keys. The active footprint including the 640-byte directory is 13,144 bytes after the first key and 225,712 bytes after promotion. The benchmark still reserves 500,800 bytes. Temporary heads take 8 KiB during construction.

This trades first-lookup latency for more work on distinct requests. The [random point audit](audit.csv) records 100,000 predicate visits and 192 samples on request one. Request two pays 100,000 construction visits and checks 20 candidates. Over 32 keys the new selector charges 200,970 row visits, including the scans, sampling and all rechecks. The previous selector charged 100,224. Without a uniqueness guarantee, even a successful first hit leaves other possible matches to check.

## Cold equality measurements

The [point sweep](../../../../../crates/kasumi-query/makoto/slices/race/sweep/driver.mkt) rotates the order of the three plans. Each 32-query comparison starts from scratch 4,096 times. The first-query test uses 4,096 online starts and 131,072 prebuilt passes to measure the much shorter lookups. Values are median elapsed microseconds per query. The prebuilt column uses the faster posting plan per rotation. The previous selector was remeasured on the same host.

| Fresh sequence | Previous online | Previous prebuilt | Deferred online | Deferred prebuilt | Deferred wins |
|---|---:|---:|---:|---:|---:|
| One day | 54.688 | 9.415 | 36.865 | 8.812 | 0/3 |
| 32 day lookups | 10.193 | 11.909 | 11.826 | 12.100 | 1/3 |
| One random point | 137.939 | 4.227 | 42.969 | 5.341 | 0/3 |
| 32 distinct random points | 10.483 | 3.876 | 14.954 | 4.471 | 0/3 |

The shared M2 Ultra was under heavy load. Differences between wall times across runs include scheduling delays. In particular, day equality won the long-batch median but lost two of its three individual rotations.

Median user CPU totals for 4,096 fresh online passes give a second view. The first random lookup fell from 0.23 to 0.14 seconds across the batch, or about **56 to 34 µs per start**. Retired instructions fell from 3.96 to 1.54 billion. For 32 distinct points CPU time rose from 0.47 to 0.62 seconds, or **115 to 151 µs per sequence**. Instructions rose from 5.17 to 6.16 billion. The faster prebuilt plan needed about 0.26 seconds, roughly **63 µs per sequence**. Process counters include fixture setup, the oracle and a posting build once per process. They are rounded to hundredths of a second for CPU time and are separate from the native elapsed timer.

| Selector | Raw times | Native summary | Process counters in row order |
|---|---|---|---|
| Previous | [Sweep](prior/sweep.csv) | [Medians](prior/summary.csv) | [Counters](prior/process.time) |
| Deferred | [Sweep](points/sweep.csv) | [Medians](points/summary.csv) | [Counters](points/process.time) |

## Shuffled events

These two-field requests use the packed path. The intersection loop now gives the compiler an explicit bound of 1,563 words, and the packer handles zero base and zero shift together. Both sequences pay for 192 samples and two complete field builds on each fresh pass. The packed comparisons resolve every predicate without rereading the source.

The [longer diagnostic](../../../../../crates/kasumi-query/makoto/slices/race/shuffled.mkt) repeats the same 32 queries with an empty directory on each of 512 passes. Each entry shows **online / faster prebuilt milliseconds per 512 passes**. The two sequences won all six comparisons.

| Shuffled events | Bitmap first | Online first | Shortest slice first |
|---|---:|---:|---:|
| First sequence | 557 / 2,503 | 579 / 1,960 | 648 / 2,506 |
| Second sequence | 549 / 1,871 | 506 / 1,380 | 424 / 1,143 |

The [raw results](shuffled/results.csv) include the shared audit totals after the timing columns. Each arm checks its own counters and the full bitmap digest on every pass. The [process counters](shuffled/process.time) follow the same order. The extra batches are separate from the 33 workload medians.

## Validation

The [main audit](audit.csv) and [additional audit](holdout/audit.csv) check all 928 outputs word by word against raw predicates. Hits, posting counts and digests match the previous audits. The [point audit](points/audit.csv) checks two streams of 2,048 queries. The [oracle suite](checks.txt) passed 178,352 queries plus shape and size checks, including collisions, dirty workspaces, changing bank splits, repeated hits and misses, and range transitions before and after promotion. The [native builds](build.txt) replay the declared obligations. Membership was tested empirically.

These measurements cover the standalone selector on dense immutable numeric snapshots. See the [library contract](../../../../../crates/kasumi-query/makoto/slices/online/README.md), [workload definitions](../README.md) and [reproduction commands](../reproduce.md).
