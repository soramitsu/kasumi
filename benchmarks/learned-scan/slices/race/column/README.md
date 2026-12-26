# Random lookups on rows and contiguous keys

**One contiguous scan beat 26.86 µs on user CPU time. The original row input still exceeded that target.** With 100,000 unsorted keys already in a dense column, one point lookup took 7.32 and 7.02 µs in two runs. Charging for extracting the field from four-wide rows raised that to 32.96 and 32.35 µs. Even with contiguous input, the indexed 32-key sequence took 65.92 and 62.26 µs. No run reached 19.5 µs for all 32.

## All 33 workloads

The [unchanged row selector](../../../../../crates/kasumi-query/makoto/slices/online/README.md) won **32 of 33** workload medians against prebuilt posting indexes. Random points lost. Single-day equality, late events, both shuffled sequences and scattered ticks won. The [previous two runs](../fused/README.md) of this same release won 30 and 32. The new contiguous-column option is separate from these scores.

| Comparison | Workload wins | Losses | Trial wins | Losses | Ties |
|---|---:|---:|---:|---:|---:|
| Prebuilt postings | 32 | 1 | 497 | 80 | 17 |
| Both pay to build | 33 | 0 | 582 | 10 | 2 |

The [benchmark](../../../../../crates/kasumi-query/makoto/slices/race/driver.mkt) starts with resident rows and allocated buffers. It charges the selector for resetting state, sampling, construction, replacement, lookup, writing every result and consuming the full bitmap with the original serial checksum. The prebuilt plans receive sorted postings for free. Each workload has 18 trials. The comparison uses the median online time and the median of the faster prebuilt plan in each trial. Trial wins require a two-millisecond margin per batch. Workload wins require a strictly lower median after rounding to nanoseconds per request.

| Selected workload | Online µs per request | Prebuilt µs per request | Trials won / lost / tied |
|---|---:|---:|---:|
| Single day | 2.930 | 3.906 | 6 / 4 / 8 |
| Late events | 37.110 | 38.575 | 11 / 7 / 0 |
| Shuffled events, first sequence | 105.469 | 371.094 | 13 / 5 / 0 |
| Shuffled events, second sequence | 116.211 | 316.407 | 15 / 3 / 0 |
| Random points | 4.395 | 1.953 | 3 / 9 / 6 |
| Scattered ticks | 11.719 | 187.500 | 15 / 3 / 0 |

| Workloads | Trials | Per-workload medians | Totals | Oracle |
|---|---|---|---|---|
| 25 main, 32 requests each | [450 trials](results.csv) | [Medians](summary.csv) | [Counts](tally.csv) | [800 queries](../groups/audit.csv) |
| Eight additional, 16 requests each | [144 trials](holdout/results.csv) | [Medians](holdout/summary.csv) | [Counts](holdout/tally.csv) | [128 queries](../groups/holdout/audit.csv) |

## Isolate the first scan

The existing row format stores four unsigned 32-bit values per ID. Even a single-field lookup traverses 1.6 MB of rows for 100,000 keys. [Keycolumn](../../../../../crates/kasumi-query/makoto/slices/column/README.md) also accepts 400 KB of plain, contiguous keys in the same ID order. Neither representation includes bucket heads, ordering information or any other lookup metadata.

The [column scan](../../../../../crates/kasumi-query/makoto/slices/column/src/keycolumn.mkt) computes the minimum unsigned XOR between a key and each block of 512 values. Only a zero minimum needs a second visit to set every matching bit. A short final block is checked directly. The alternative indexed mode builds two 16-bit predecessor tables on the first request. Each table includes 8,192 heads. It folds upper and lower key bits to choose a bucket and verifies candidates against the original values. The first call always pays for clearing the heads and writing the links.

The [driver](../../../../../crates/kasumi-query/makoto/slices/race/column/driver.mkt) tests two starting conditions. **Raw column** starts with the unsorted field as supplied. **Extract from rows** copies that field from the original two row banks once per timed sequence. This adds 100,000 visits and a 400 KB write before the scan or build. An original row workload cannot claim the raw-column time.

All numbers below are medians in **µs per complete sequence**, including the first key. Each cell gives first run / repeat. The two runs contain three rounds apiece with reversed execution order. Each process uses 32,768 starts for one scan, 1,024 for 32 scans or 8,192 for either length with links.

| Input and method | CPU for one | CPU for 32 | Elapsed for one | Elapsed for 32 |
|---|---:|---:|---:|---:|
| Raw column, scan | 7.324 / 7.019 | 205.078 / 214.844 | 60.944 / 45.654 | 1,516.602 / 1,358.398 |
| Extract from rows, scan | 32.959 / 32.349 | 244.141 / 253.906 | 287.048 / 194.122 | 1,776.367 / 1,615.234 |
| Raw column, build links | 51.270 / 51.270 | 65.918 / 62.256 | 445.190 / 315.552 | 548.218 / 432.861 |
| Extract from rows, build links | 78.125 / 76.904 | 89.111 / 87.891 | 617.554 / 507.813 | 735.718 / 631.348 |

The raw scan visits 100,512 keys for the first request and 3,216,384 for 32 requests. The column index builds over all 100,000 keys and checks 20 candidates for the first result, 429 over all 32. The speed of the isolated scan does not carry over to building an index.

[First medians](columns/first-summary.csv) · [Raw](columns/first.csv) · [CPU](columns/first.time) · [Repeat medians](columns/repeat-summary.csv) · [Raw](columns/repeat.csv) · [CPU](columns/repeat.time)

## Original input, 32 random keys

The [long point run](points/row-summary.csv) times 16,384 independent starts per process in all six orders of the three plans. The row selector took **64.087 µs** median user CPU per sequence, against **19.531 µs** for the faster prebuilt plan. Online elapsed time was 562.195 µs versus 165.924 µs. The 19.5 µs target was missed in every order. The separate checksum-only process took 6.104 µs of CPU. No cost is subtracted.

The [sweep](../../../../../crates/kasumi-query/makoto/slices/race/sweep/driver.mkt) and column tests both use the same blocked checksum. It reads all bitmap words and skips arithmetic on zero blocks. Preflights check every output word against a scan and confirm equality with the original serial recurrence. The point sequence presents one request at a time. The prebuilt plans read 32 postings for 32 requests. No selector assumes that a key occurs only once.

[Timings](points/row.csv) · [CPU](points/row.time) · [Audit](../groups/points/audit.csv)

## Row experiments

Changing the reduction on the original rows did little. The [existing scan](trials/base.csv) and [minimum XOR](trials/min.csv) took 27.47 and 27.16 µs of median CPU for the first key. This difference is half a tick of the process clock after normalization. Both made 100,256 visits. See the [patch](trials/min.patch), [baseline CPU](trials/base.time) and [variant CPU](trials/min.time).

The following first-call index experiments use identical inputs and matched baselines. Each cell gives baseline / variant user CPU in µs. Four-row labels and aligned pages each have four rounds of 8,192 starts. The extra tag has two rounds of 4,096 starts. None showed a convincing improvement for 32 keys. These patches are isolated experiments on the point fixture only.

| Variant | First key | All 32 | Row rechecks over 32 | Evidence |
|---|---:|---:|---:|---|
| [Share one label across four rows](trials/four.patch) | 43.95 / 45.17 | 65.92 / 67.75 | 3,180 | [Base](trials/four-base.csv) · [CPU](trials/four-base.time) · [Trial](trials/four.csv) · [CPU](trials/four.time) |
| [Align pages to 4,096 rows](trials/page.patch) | 45.78 / 44.56 | 64.09 / 64.09 | 795 | [Base](trials/page-base.csv) · [CPU](trials/page-base.time) · [Trial](trials/page.csv) · [CPU](trials/page.time) |
| [Save high key bits with each link](trials/tagged.patch) | 46.39 / 47.61 | 69.58 / 68.36 | 62 | [Base](trials/tagged-base.csv) · [CPU](trials/tagged-base.time) · [Trial](trials/tagged.csv) · [CPU](trials/tagged.time) |

## Validation and scope

The [column oracle](../../../../../crates/kasumi-query/makoto/slices/column/checks/src/main.mkt) passed [2,048 lookups](checks.txt) plus shape and damaged-link checks. These cover both empty-bank positions, duplicate matches, one-bucket collisions, word and block boundaries, partial blocks, stale tables and a 100,000-row snapshot. The [build record](build.txt) includes proof replay and native examples. Complete mask equality is tested empirically. The new package is a standalone option for immutable unsigned fields.

Timing ran on a heavily loaded shared Apple M2 Ultra. Native elapsed time includes scheduler delays. Supplemental user CPU time comes from macOS process accounting rounded to centiseconds before normalization. It includes fixture setup and preflight once per process. [Reproduction instructions](../reproduce.md) include the native Makoto builds, schedules and replay commands.
