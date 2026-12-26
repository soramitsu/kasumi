# Building packed links during the first lookup

**The first pass can produce both the exact bitmap and a reusable index. It took 46.39 µs of user CPU on 100,000 keys.** Retaining tags alone took 9.46 µs. The fastest 32-key sequence in the paired column test took 53.71 µs in each run, above the 19.5 µs target. The original row selector won 32 of 33 workload medians against prebuilt postings in both runs.

## What changed

The new [native Makoto `fused` method](../../../../../crates/kasumi-query/makoto/slices/column/src/keycolumn.mkt) reads 16 contiguous keys per iteration. For each group of four it compares the full values with the requested key, emits all matching IDs and packs four 16-bit predecessors into one word. Inserts update the 8,192 heads in ID order so equal buckets within a group preserve every predecessor. The tail handles partial groups. Each bank has its own one-based IDs. The two tables occupy 232,768 bytes together. Building each bank takes 16 KiB of temporary heads.

The first query reads every key exactly once. Subsequent queries can use either `packed` or `fused` with the same buffers. Both follow the two chains for the requested bucket and check every candidate against the full key. The [API guide](../../../../../crates/kasumi-query/makoto/slices/column/README.md) covers sizes, resets and counters.

| Raw input, 100,000 keys | Build visits | Extra raw visits on key 1 | Extra raw visits on keys 2–32 |
|---|---:|---:|---:|
| Retain tags | 100,000 | 256 | 72 |
| Build links, then probe | 100,000 | 21 | 379 |
| Emit bitmap during insertion | 100,000 | 0 | 379 |

The tag loop streams out the low half of each key. It has to read all 100,000 tags for each later request. Link construction needs a bucket read and update for every input key, even on a miss. The fused method eliminates the first 21 candidate checks at the cost of comparing all 100,000 keys during insertion. The two builders do identical work on the remaining 31 requests. The original `packed` method remains the faster choice here.

## One lookup and 32 lookups

All times are **µs per complete sequence**, including organization and consumption of every result bitmap. Each cell gives medians for a run and its independently ordered repeat. The first two rows use the same executable and alternate order. The tag comparison has its own packed control.

| Input and method | User CPU for one | User CPU for 32 | Elapsed for one | Elapsed for 32 |
|---|---:|---:|---:|---:|
| Column, fused | 46.387 / 46.387 | 63.477 / 63.477 | 661.987 / 541.748 | 754.028 / 687.378 |
| Column, packed | 40.283 / 37.842 | 53.711 / 53.711 | 570.801 / 426.880 | 705.444 / 606.567 |
| Extract from rows, fused | 76.904 / 78.125 | 91.553 / 92.773 | 961.914 / 882.935 | 1,168.701 / 1,070.068 |
| Extract from rows, packed | 67.139 / 70.801 | 79.346 / 78.125 | 947.998 / 744.507 | 1,036.865 / 852.661 |
| Column, retain tags | 9.460 / 9.460 | 146.484 / 156.250 | 117.432 / 93.658 | 1,953.125 / 1,736.328 |
| Column, packed control | 37.842 / 37.842 | 53.711 / 54.932 | 476.318 / 430.176 | 715.210 / 593.994 |

[Paired run](paired/first-summary.csv) · [Paired repeat](paired/repeat-summary.csv) · [Tag run](tags/first-summary.csv) · [Tag repeat](tags/repeat-summary.csv) · [Earlier conversion study](../retained/README.md)

Each pass starts with empty index state, resident input and allocated workspace. Only the current key is available to the selector. The row projection variants copy the entire field inside each pass. All methods clear their own state as needed. Preflight checks every output word against a scan and compares the blocked digest with the serial one. The timed diagnostics use the blocked digest. No baseline cost is subtracted.

Each run uses three process orders, forward, reverse and forward. The repeat reverses those orders. A process performs 8,192 fresh starts for the link builders. Tags use 32,768 for one key and 1,024 for 32. The Makoto clock measures elapsed time. macOS reports user CPU to 0.01 seconds per process, including startup and one preflight. At 8,192 starts one CPU tick is about 1.22 µs per pass. Scheduling delays were large on the shared M2 Ultra. The reported digits preserve the normalized results, with limited precision for small differences.

## Other ways to save the index

These [isolated builds](../reproduce.md#isolated-alternatives) use the [previous column code](trials/original.patch) as the control. Each column plan ran three times with 8,192 fresh starts. The first plan number identifies the row in the [native report](trials/summary.csv).

| Plan | User CPU for one (µs) | User CPU for 32 (µs) | Extra raw visits over 32 |
|---|---:|---:|---:|
| 0 · Packed control | 36.621 | 53.711 | 400 |
| 1 · [Minimum XOR and packed links](trials/mins.patch) | 47.607 | 58.594 | 635 |
| 2 · [64-key blocks](trials/batch.patch) | 36.621 | 63.477 | 113,552 |
| 3 · [128-key blocks](trials/wide.patch) | 35.400 | 57.373 | 64,592 |

Plan 1 replaces sequential tag writes in the 9 µs scan with packed predecessor writes and head updates. It keeps the minimum XOR per 256 keys, revisits the one positive block and uses the saved links from key two. Even the first lookup exceeded the entire 32-query budget.

Plans 2 and 3 store up to eight one-byte block IDs per bucket in a 64-bit word. Each bank uses 16,384 words. A full bucket in plan 2 triggers a scan of that section. Plan 3 scans the prefix before the oldest retained block and checks the saved blocks. The extra candidate reads outweighed any savings on the first query.

On the original rows a separate [wider directory](trials/row8.patch) used 8,192 heads per bank and 21 workspace slots, up from 4,096 and 19. It reduced candidates from 795 to 400. Across six paired rounds it used less CPU for 32 requests every time. Median CPU fell from 63.477 to 61.035 µs, while the first lookup rose from 45.166 to 46.387 µs. Median elapsed time for 32 fell from 779.297 to 740.723 µs. This remains an experimental layout with a larger footprint. [Row measurements](trials/row.csv) · [CPU](trials/row.time) · [Summary](trials/row-summary.csv)

The point-only pilot originally counted 19 slots on unrestricted requests and eviction even when it used 21. A [follow-up patch](trials/row8-checks.patch) corrects those counters and extends the [oracle checks](trials/row8-checks.txt) to capacities 20 and 21. The timed point sequence never exercises those two transitions. The original selector retains its 19-slot layout.

## All 33 workloads

The [original row selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) ran twice with 18 trials per workload each time. This comparison keeps the original four-wide rows, serial checksum and workload schedule. It charges sampling, clearing, organization, lookup and bitmap processing to the online selector on every pass. Prebuilt postings start ready. The second comparison charges the conventional plans for building too. The column methods and the wider row directory above are separate diagnostics.

| Run | Prebuilt median wins | Trial wins / losses / ties | Both build, median wins | Trial wins / losses / ties |
|---|---:|---:|---:|---:|
| First | 32/33 | 514 / 58 / 22 | 33/33 | 583 / 9 / 2 |
| Repeat | 32/33 | 498 / 74 / 22 | 33/33 | 582 / 12 / 0 |
| Pooled | 32/33 | 1,012 / 132 / 44 | 33/33 | 1,165 / 21 / 2 |

A workload win requires a lower median elapsed time per request than the median of the faster conventional plan in each paired trial. A trial win requires a two-millisecond batch margin. The pooled results recompute medians from all 36 trials. Random points lost in both runs. Single-day equality won both medians, with 5 trial wins, 7 losses and 24 ties overall. Late events won 34 trials, the two shuffled event workloads each won 31 and scattered ticks won 29.

| Workloads | First run | Repeat | Pooled | Counts | Scan audit |
|---|---|---|---|---|---|
| 25 main | [450 trials](results.csv) | [450 trials](repeat/results.csv) | [Medians](combined.csv) | [Tally](combined-tally.csv) | [800 queries](../groups/audit.csv) |
| Eight additional | [144 trials](holdout/results.csv) | [144 trials](repeat/holdout/results.csv) | [Medians](holdout/combined.csv) | [Tally](holdout/combined-tally.csv) | [128 queries](../groups/holdout/audit.csv) |

The [longer random-point diagnostic](points/row-summary.csv) ran all six plan orders with 16,384 independent starts per process. Median user CPU for 32 keys was **63.782 µs online and 19.531 µs prebuilt**. Elapsed medians were 787.140 and 223.358 µs. Consuming the precomputed bitmaps alone used 6.104 µs of user CPU. [Raw timings](points/row.csv) · [Process accounting](points/row.time) · [Audit](../groups/points/audit.csv)

## Verification

The [column checks](../../../../../crates/kasumi-query/makoto/slices/column/checks/src/main.mkt) passed [7,680 queries across six methods](checks.txt). The oracle checks complete bitmaps, padding, counters, duplicates, colliding buckets, tails, empty banks, invalid state and broken predecessors. It compares the two packed layouts word for word and switches readers after construction. Makoto replayed 668 library obligations and all 12 native examples agreed with the interpreter. Exact bitmap agreement was tested empirically. The [native reporter](../../../../../crates/kasumi-query/makoto/slices/race/points/report/src/main.mkt) checks digests, schedules, build charges, zero first-request rereads and agreement on later visits.

[Build record](build.txt) · [Reproduction and report replay](../reproduce.md)
