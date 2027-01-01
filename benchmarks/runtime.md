# Kasumi runtime comparisons

These experiments measure specific requests or operations. Ratios from
different rows cannot be multiplied or applied to overall database throughput.
Use a quiet host for capacity estimates. Keep the same Rust toolchain, lockfile,
profile, workload and storage settings on both sides of each comparison.

## Measurement conditions

These runs used an Apple M2 Ultra, macOS arm64, Rust 1.97.1 and the locked
dependencies at `be2224728`. Other builds and tests were active throughout.
Elapsed times include substantial scheduling delays, especially for long
operations. Where possible the tables show CPU time alongside elapsed time.
Ratios divide the original median by the revised median. Each measurement
checks the result against an expected answer or the previous implementation.
No ratio is a CI threshold. Raw timing logs for the earlier comparisons are
under `benchmarks/results/runtime-be2224728/`.

## Embedded query scaling

All four requests completed at **100,000 documents**, the default
candidate limit and 97.7 times the original dataset. The five-second
deadline, node memory policy and cursor count, byte and lifetime limits
are unchanged. One warmup and 11 timed calls for each request left 24
snapshot cursors open per database. All 240 calls across five dataset sizes
passed their answer checks. The slowest call took 1.180 seconds.

### Scaling on the RAM-backed filesystem

Timing cells show median **elapsed / process CPU**, both in milliseconds.
The last two columns give the retained bytes per new cursor after the
response drops. Each dataset ran in a separate encrypted database.

| Documents | Indexed equality | Indexed summary | ID page | Descending page | ID cursor (B) | Desc. cursor (B) |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,024 | 5.418 / 3.422 | 0.045 / 0.049 | 58.083 / 39.825 | 63.610 / 39.120 | 78,972 | 79,345 |
| 4,096 | 4.565 / 4.463 | 0.023 / 0.027 | 114.278 / 56.822 | 106.055 / 60.036 | 177,276 | 177,649 |
| 16,384 | 11.796 / 7.234 | 0.189 / 0.073 | 160.186 / 141.271 | 157.350 / 143.909 | 570,572 | 570,993 |
| 65,536 | 11.311 / 6.550 | 0.067 / 0.037 | 625.653 / 427.382 | 599.275 / 441.182 | 2,143,436 | 2,143,857 |
| 100,000 | 10.032 / 6.967 | 0.320 / 0.117 | 811.442 / 561.860 | 845.262 / 652.186 | 4,240,588 | 4,241,009 |

The indexed summary recorded zero native loads across the entire series.
Both page requests still read the 16 projected documents and pin all
remaining identities and versions. As the dataset grew 97.7×, plain-page
CPU grew 14.1× and descending-page CPU grew 16.7×. Pin storage grows with
the length of the unserved tail. The ledger rounds vector backing up to
the next power of two. All 24 open cursors together retained 101,779,164
bytes at 100,000 documents. Large IDs, scored rows, a different projection
or more open cursors can reach resource limits earlier.

### SSD cross-check

These runs used separate databases on the local APFS volume. File writes
during fixture setup were particularly sensitive to host I/O contention.
The first column after the dataset size gives setup time in seconds. All
other times are medians in milliseconds, shown as elapsed / process CPU.
Setup includes collection creation and all mutation batches.

| Documents | Setup (s) | Indexed equality | Indexed summary | ID page | Descending page |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,024 | 4.715 | 7.454 / 4.399 | 0.211 / 0.063 | 55.657 / 36.257 | 55.835 / 36.428 |
| 4,096 | 51.840 | 6.055 / 4.130 | 0.021 / 0.021 | 80.492 / 60.850 | 87.992 / 64.528 |
| 16,384 | 247.079 | 6.601 / 5.559 | 0.072 / 0.077 | 204.252 / 159.829 | 184.852 / 160.230 |
| 100,000 | 1,063.412 | 8.404 / 8.192 | 0.179 / 0.037 | 547.435 / 524.143 | 717.478 / 664.819 |

At 100,000 documents, five of the 391 setup batches needed receipt
resolution. All five were confirmed after resending. All 48 queries
completed on the first attempt, including warmups. The slowest took
848 ms. The summary recorded zero native loads. Each cursor retained
the same number of bytes as in the RAM-backed series.

### What failed

* **Summary deadline.** At `be2224728`, computing count, min and max of
  `/ordinal` entered the aggregate loop and read a decrypted document for
  every candidate. At 1,024 rows this took 2.24 seconds of process CPU and
  3.29 seconds elapsed in a completed run on a RAM-backed filesystem.
  The SSD rerun hit the deadline at 5.004 seconds. At 4,096 the
  original timed out even on the RAM-backed volume. The resident index
  shortcut introduced in the first round of work uses field presence,
  null postings and the numeric extremes for this exact query.
* **Snapshot workspace.** The first round still kept the worker's peak,
  including 100,000 × 128 bytes of candidate workspace, with every new
  cursor. On the local SSD the ninth open cursor brought the retained
  charge to 9 × 12,932,600 bytes. On call ten, 390,271,411 bytes were
  already charged. The next 9,216-byte document read also had to leave
  128 MiB of protected workspace and 64 MiB of read headroom. This would
  exceed the 590,403,638-byte admission limit by 1,203,581 bytes. Slots
  were available and RSS pressure was off. The same call failed on the
  RAM-backed filesystem. At handoff the worker now releases spent scratch
  and retains the live request, page capacity, copies, output charge and
  any pinned data. Continuations hold a separate page charge. Seek and
  aggregate results keep their provisional allowances.
* **Descending pages.** The first round used resident sort
  order but still made a primary-tree lookup for each unserved ID. At
  1,024 rows it took 904 ms elapsed and 646 ms CPU per request. At 4,096
  it exceeded five seconds on the third call. For an unfiltered, sorted
  operational snapshot with at least a page of IDs left, a heap of references
  now matches rows to a single authenticated header scan in ID order.
  The rows stay in result order. A denied heap allocation falls back to
  point reads. Filtered, sparse and archivable queries keep their existing
  lookup paths.
* **ID storage.** Unscored IDs up to 22 UTF-8 bytes now fit inside the
  existing 32-byte row on this host. Larger or scored IDs keep their
  separately admitted allocations. At 100,000 rows the 99,984 unserved
  numeric IDs in descending order previously required 3,688,298 extra
  bytes per cursor. With separate ID allocations the 100,000-row test
  passed at five samples, then refused a document read on the fourteenth
  open-cursor request at eleven samples. The full workload creates 24.

### Measured changes at 1,024 documents

Each row below isolates one query on the RAM-backed volume. Both sides
ran one warmup and five timed calls. Latencies and process CPU are medians.
Native loads are averages over all six calls, including the warmup. They
measure native storage work, which can be served by the OS file cache.

| Query and baseline | Elapsed before → after (ms) | CPU before → after (ms) | Native loads per call before → after |
| --- | ---: | ---: | ---: |
| Indexed summary vs. `be2224728` | 3,285.760 → 0.362 | 2,238.420 → 0.084 | 34,875 → 0 |
| Descending page vs. the first round | 903.828 → 64.146 | 646.168 → 40.077 | 10,659 → 644 |

The descending page improved **14.1× elapsed and 16.1× CPU**. The SSD
run retained 78,972 bytes per plain cursor, down from 12,932,600
(**99.39% less**). Of that reduction, the worker handoff alone brought
the charge to 114,160 bytes. Inline IDs account for the rest. On this
fixture first-page reservations include the first page and its request as
long as the associated cursor remains open.

### Method

The ignored test in `crates/kasumi-bench/src/runtime_queries.rs` loads
one-KiB JSON documents in batches of up to 256 into a fresh encrypted
local database. It runs `Database::query` with authorization, admission,
worker scheduling and cursor pinning. Pages return 16 projected rows.
The benchmark leaves first-page cursors open, checks the ordering, values,
aggregate and presence of a cursor after each timed call, then closes the
database. It excludes setup, answer checks and later page retrieval.
The point equality lookup is a control. Per-case native loads and retained
ordinary-operation bytes include the warmup. Both are process or node
observations and may include background activity. Reservations are
accounting charges. Physical RSS can differ.

The scale series used a temporary RAM-backed HFS+ volume for the encrypted
files. Both filesystems used the fixture's default zero-byte native cache.
The RAM-backed measurements isolate read-path work from host write stalls.
They do not predict durable-write throughput or cold SSD latency. Runs
with verbose per-allocation logging are excluded.

Two 100,000-row SSD setup attempts ended with uncertain write outcomes at
batch offsets 35,328 and 48,640. The latter followed a single idempotent
retry. These runs produced no query samples. The fixture now uses the
existing corpus loader. It checks commit receipts and looks up uncertain
writes before resending the same batch and key. For a disputed batch it
checks the receipt scope and digest, then verifies all target versions
and body digests. Resolution allows up to six sends in 60 seconds per
batch, with a separate 60-second verification budget. This only affects
setup. Each write keeps the engine's normal deadline. **Timed queries
never retry.** The RAM-backed series and the first three SSD measurements
used the same deterministic batches before this loader change. Repeating
the 1,024-document SSD test with the receipt-aware loader produced the
same cursor charges and 49.583 ms and 55.544 ms median page latencies.

Both sides used Rust 1.97.1, the locked dependencies, release optimization,
16 codegen units and LTO disabled. Concurrent builds and other workloads
made elapsed times variable. Process CPU includes background work and all
worker threads. No ratios use a timeout as a completed timing.

### Reproduction

Set `TMPDIR` to select a temporary filesystem. Use the same filesystem and
build profile across revisions. Use a separate target directory for each.
To benchmark an earlier checkout, copy only the changes to
`crates/kasumi-bench/src/main.rs` and `crates/kasumi-bench/src/runtime_queries.rs`
into it. Run each executable alone on a quiet host for capacity planning.

```sh
export CARGO_PROFILE_RELEASE_LTO=false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
for rows in 1024 4096 16384 65536 100000; do
  KASUMI_BENCH_QUERY_ROWS=$rows cargo test --release --locked \
    -p kasumi-bench --features embedded-fixture --bin kasumi-bench \
    -- runtime_queries::embedded_query_latency --exact --ignored --nocapture
done
```

The default is 1,024 rows. Valid sizes run from 64 through 100,000.
`KASUMI_BENCH_QUERY_SAMPLES` accepts odd counts from 1 through 11
(default 11) following one warmup. Set `KASUMI_BENCH_QUERY_CASE` to
`indexed_equality`, `indexed_summary`, `snapshot_first_page` or
`descending_first_page` to isolate a query. For a refusal trace set
`KASUMI_TEST_SOURCE_GRANT_TRACE=1`. Raw logs on the measurement host
are in `benchmarks/results/runtime-scaling/`. Prefixes identify the original
revision (`original`), the first round with the index shortcuts (`interim`),
the handoff and scan fixes (`scaled`) and the addition of inline IDs
(`compact`). The local `restore-interim.patch` reproduces the pre-handoff
engine sources when applied to a disposable copy of the revised workspace.

## Loading 100,000 encrypted documents

The 1,063.412 seconds in the SSD table above are the time to create the
collection and load the data. Query timing starts afterwards. For 100,000
one-KiB documents the loader made 390 full 256-document requests and one
160-document request, in sequence. Each goes through the normal mutation
API, including idempotency, the application indexes and durable publication.

The original log shows five writes reaching their deadlines. Resends,
receipt lookups and backoff accounted for 25.44 seconds. Including the
original five sends gives 75.51 seconds. That log lacks individual
verification times and a breakdown of the other 386 writes. The 16,384
documents between the 49,152 and 65,536 checkpoints took 418.670 seconds.
Host contention varied over time. We cannot reconstruct the original
distribution of sync, CPU and I/O times from those progress records.

The instrumented rerun of the same loader before the changes below took
611.276 seconds, including 115.979 seconds of process CPU and no retries.
The 391 requests plus collection creation and background work resulted in
4,401 native commits and 29,853 syncs. Sync time reached 193.770 seconds,
including 109.088 seconds on root files. Directory file writes took 62.097
seconds in 155,166 calls. The zero-byte persistent cache in the benchmark
also caused repeated directory reads, including table existence checks.
The generated server configuration uses a different cache budget.

### Full SSD comparison

The final build loaded the same collection in **160.709 seconds**. Against
the instrumented baseline that is **3.80×** the throughput and **47.6% less
process CPU**. Compared to the historical time it is 6.62× faster. The
historical ratio includes different host contention. A 10× speedup of the
whole loader would require 61.13 seconds against the fresh baseline.

| Load through 100,000 rows | Baseline | First combined build | Final |
| --- | ---: | ---: | ---: |
| Elapsed (s) | 611.276 | 182.121 | 160.709 |
| Documents/s | 164 | 549 | 622 |
| Process CPU (s) | 115.979 | 65.407 | 60.767 |
| Native commits | 4,401 | 1,175 | 784 |
| Syncs | 29,853 | 8,833 | 5,991 |
| Sync time (s) | 193.770 | 49.069 | 51.977 |
| Directory file reads | 2,498,348 | 1,471,287 | 1,441,646 |
| Directory file writes | 155,166 | 6,796 | 4,987 |
| Directory write time (s) | 62.097 | 5.858 | 13.285 |
| Directory MB written | 637.05 | 495.90 | 494.58 |
| Segment file writes | 17,615 | 8,027 | 6,881 |
| Segment MB written | 398.64 | 368.37 | 368.24 |

Directory writes dropped **31.1×** in count and 22.4% in bytes. The first
combined build used the new storage and primary-index paths. The final
build added receipt joining and the check for long key identifiers on
primary edits. Joining saved 391 more commits, one per batch. Even with
fewer calls, sync and write time rose relative to the first combined
build. Transfer counts are more repeatable than elapsed times.

Each column is one complete run on the same busy M2 Ultra. All three
created a new encrypted database, issued 391 original sends without a
retry, ran all four query checks 12 times each and closed successfully.
The first column uses the code that produced the 1,063-second result plus
the same optional instrumentation as the other columns. None of the
three changes the mutation deadline, sync ordering, receipt checks,
query limits, document size or persistent cache setting.

### Smaller loads and independent changes

For 16,384 documents the SSD comparisons ran in opposite orders in fresh
processes. Both reduced commits from 536 to 130 and sync calls from 3,243
to 798. The table reports elapsed / process CPU seconds for loading.

| Order | Baseline | Final | Elapsed speedup |
| --- | ---: | ---: | ---: |
| Baseline first | 47.483 / 13.178 | 22.927 / 8.313 | 2.07× |
| Final first | 72.506 / 13.590 | 17.048 / 7.712 | 4.25× |

The following 4,096-document runs isolate one change at a time on a
temporary RAM-backed HFS+ volume. Each row averages two runs in opposite
orders. These measure CPU and native work under variable scheduling.
They do not estimate SSD latency.

| Build | CPU (s) | Commits | Syncs | Directory reads | Directory writes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline | 2.27 | 108 | 648 | 54,150 | 2,038 |
| Write buffer alone | 2.09 | 108 | 648 | 50,806 | 263 |
| Primary buffering alone, initial version | 2.00 | 50 | 300 | 51,470 | 1,880 |
| Table verification reuse alone | 1.80 | 108 | 648 | 38,610 | 2,108 |

In the first isolated 4,096-row SSD comparison the write buffer reduced
directory calls from 1,980 to 262 but elapsed time only fell from 6.729
to 6.527 seconds. With all changes enabled, the 4,096-row RAM-backed run
used 34 commits, 204 syncs and 95 directory writes. At 16,384 rows, adding
receipt joining took the combined build from 194 to 130 commits and
1,182 to 798 syncs. Its CPU time stayed close to 7.4 seconds.

### Primary-index timing

Ten paired rounds appended the next 256 decimal-ID descriptors to two
fresh encrypted stores, each seeded with 10,240 synthetic descriptors.
The starting store alternated by round. Both final trees matched the
complete expected state. These measurements isolate primary edits with
locally generated key IDs. They exclude bodies, other indexes, receipts
and request handling. The later guard on large imported key IDs was
absent in this diagnostic.

| Primary edit | Original | Buffered | Ratio |
| --- | ---: | ---: | ---: |
| Median preparation | 174.605 ms | 6.798 ms | 25.7× |
| Median preparation, publication and cleanup | 433.708 ms | 53.640 ms | 8.09× |
| Total native commits over ten rounds | 72 | 10 | 7.2× |

The first append replaced three staging commits, one publication and
three cleanup commits with one publication carrying 18 page changes.
This explains why timing preparation alone gives a larger speedup than
timing through publication. Per-round counts and times are in
`benchmarks/results/load-diagnosis/primary-paired.log`. The accompanying
`primary-pair-reproduction.md` describes the isolated diagnostic.

### Directory checks

* Combining 256 pages reduced payload writes from 256 to 16 with raw pages
  and from 256 to one for the compressible fixture. Both retained identical
  durable bytes, references and sync counts.
* For 65,536 deterministic inserts, limiting fallback to the exceptional
  leaf reduced page appends from 69,759 to 58,857. The extra preflight work
  increased backend page reads from 89,877 to 94,411. The in-memory test
  took 10.53 seconds versus 12.20 before.
* For 256 absent keys in one small table, the retained reader needed a
  single table-marker lookup instead of 256. Total uncached loads fell
  from 512 to 257, including all 256 row lookups.

### Correctness checks

The KV suite passed 721 tests with two ignored. The focused release runs
covered 19 store checks, 10 primary checks including the paired diagnostic,
and six receipt checks. These ran on isolated builds of the affected
components. The final encrypted benchmark exercised them together.
Receipt tests confirmed a single publication for 33 and 256 body rows.
One external chunk brought a 256-operation request to 257 body rows and
kept the two-commit fallback. The tests also covered replay, lost
publications, pinned readers, imported key identifiers and rotation.
Rust source checks, Lean proofs, the axiom audit and kernel replay passed.

### Why the fixes help

* A small primary-index delta arrives in 64-ID windows. Previously a
  14-row staging threshold could publish intermediate pages, then journal
  their replacement and later commit cleanup. Up to 256 changed IDs can now
  share a bounded first publication. It retains at most 32 dispositions and
  512 KiB of puts, within admitted credit. Rebuilds, larger edits and stores
  with large key identifiers keep the journal. Spills keep the original
  14-row recovery format.
* A small receipt pair may now join up to 256 distinct body puts in the
  same publication. Eligibility requires bounded encryption framing, one
  prepared pair, an ordinary entry and the existing 1 MiB body budget.
  Group rules and the separate standalone journal decision are unchanged.
* The KV writer buffers consecutive encoded directory pages during private
  edits. A 256 KiB window borrows space already reserved for abort replay
  and is released before replay. Reads can see the private suffix, and the
  writer drains it before a roll, sync or capacity rollback. The final
  references, on-disk format and required durability barriers are unchanged.
* A split or other exceptional leaf formerly sent an entire run of up to
  16 edits through the ordinary editor. The shared path editor can now
  handle the fitting ranges on either side of the exception.
* A retained reader remembers the first table name verified on its own
  immutable pin. It still checks ownership, bounds and the row on every
  read. No page or document is retained. Forks start with no verified table.

### Reproducing the load measurements

Use the same target profile as the query comparison. Run the ignored test
alone in its process with the default temporary directory on the SSD.

```sh
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
KASUMI_BENCH_QUERY_ROWS=100000 KASUMI_BENCH_QUERY_SAMPLES=11 \
  cargo test --locked --release -p kasumi-bench --features load-trace \
    --bin kasumi-bench -- runtime_queries::embedded_query_latency \
    --exact --ignored --nocapture
```

The optional feature emits one `load_trace=` JSON object immediately before
the warmups. `elapsed_us` and `cpu_us` cover collection creation and the
entire receipt-aware loader. `steps` counts attempts and verification.
`storage` holds differences between process-wide counters, including
background work. Transfer counts include header reads and logical file
operations served from the OS cache. Sync and transfer times are accumulated
across threads, overlap other measurements and must not be added to CPU
time to estimate elapsed time. Each fresh store has different encrypted
keys, so directory shapes and counts vary slightly.

Raw logs, a CSV of every run and comparison patches are in
`benchmarks/results/load-diagnosis/` on the measurement host. For the
100,000-row logs, `orig` is the instrumented baseline, `new` the first
combined build and `final` the complete change. Use `restore-before.patch`
in a disposable copy of these sources to reproduce the baseline while
keeping the instrumentation. For the isolated 4,096-row runs use
`restore-wsingle.patch`, `restore-psingle.patch` or `restore-rsingle.patch`
for directory writes, primary edits or marker reuse respectively.
`restore-f1.patch` selects the first combined build. These local patches
are for the release benchmark only. Set `KASUMI_BENCH_QUERY_CASE=indexed_summary`
for the smaller isolated comparisons and `TMPDIR` to select the volume.
This changes which queries run after loading.

## Earlier 128-document comparison

The indexed summary showed the largest change at the database API. It can
answer three aggregates from the resident index without loading any of the
128 documents. Point lookup cost was essentially unchanged.

| Request | Original elapsed (ms) | Revised (ms) | Elapsed ratio | Original CPU (ms) | Revised (ms) | CPU ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Equality on one indexed number | 6.05 | 5.84 | 1.03× | 4.15 | 4.13 | 1.01× |
| Count, min and max of the indexed field | 1,639.86 | 0.682 | 2,405× | 313.41 | 0.120 | 2,612× |
| First snapshot page by ID | 432.51 | 72.51 | 5.96× | 100.39 | 23.98 | 4.19× |
| First snapshot page by descending number | 2,467.35 | 452.83 | 5.45× | 423.73 | 98.52 | 4.30× |

These are medians of three per-run medians, alternating which executable
ran first. Both ran the same test in the workspace release profile, with
thin LTO. The revised summary's per-run elapsed medians ranged from 0.207
to 1.346 ms. The original ranged from 1,508 to 1,794 ms. Initial attempts
with 1,024 documents and the default candidate limit exceeded the original
build's five-second deadline and exhausted read workspace on the revised
build during snapshot paging. Those incomplete runs are excluded.

That test loaded 128 one-KiB JSON documents into a temporary encrypted local
database, using a numeric index on `/ordinal`. It calls `Database::query` with
the normal authorization, admission, worker and snapshot cursor paths. One
warmup precedes 11 timed calls per query. Each response is checked outside
the timer. The eight-row pages include pinning the remaining 120 IDs.
They exclude fetching later pages. The equality lookup is a control.
That earlier fixture set the candidate cap to 128 to complete a run.
The scaling test above removes the workaround and uses 16-row pages.

## Component measurements

### Query execution

The aggregate fixture has 50,000 rows. The table uses the median of five
run medians, with 11 alternating pairs per run. Short operations were batched
and divided by the batch size. Times include executing the request against
in-memory indexes and constructing its answer. The test compares serialized
responses and separately counts document loads.

| Aggregate | Original CPU (µs) | Revised CPU (µs) | CPU ratio | Revised loads |
| --- | ---: | ---: | ---: | ---: |
| Count an array field, including empty arrays | 15,656 | 0.600 | 26,094× | 0 |
| Min and max on unique numbers | 15,892 | 1.204 | 13,200× | 0 |
| Sum and average, 32 distinct decimals | 17,534 | 2.138 | 8,201× | 0 |
| Sum and average, 12,500 distinct integers | 17,400 | 440.646 | 39.5× | 0 |
| Sum and average, 50,000 distinct integers | 18,624 | 16,662 | 1.12× | 50,000 |

The final row exercises the original scan on both sides. Individual run
ratios ranged from 0.91× to 1.29×. Treat that result as noise.

The sorting test returns 16 rows and retains all remaining IDs, scores and
versions in an in-memory cursor. Each run has 11 alternating pairs. For
50,000 rows the number of document reads fell from 50,016 to 16 and peak
charged query memory fell from 29.80 to 16.32 MB. Keeping the entire tail
still costs time, including on the indexed path.

| Rows and distinct sort keys | Original CPU (ms) | Revised (ms) | CPU ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| 1,024 rows, 1,024 keys descending | 0.509 | 0.118 | 4.31× | 3.91× |
| 50,000 rows, 32 keys ascending | 73.77 | 23.90 | 3.09× | 2.38× |
| 50,000 rows, 50,000 keys descending | 79.08 | 40.54 | 1.95× | 2.22× |

For plain snapshot pages over 4,096 rows, pinning the remaining 4,080 IDs
visited 64 directory pages including repeat visits, down from 8,160.
The ordered header scan and point reads retained identical IDs, versions,
scores and charges. Over three runs of 21 alternating pairs, median pinning
time went from 4.31 to 0.544 ms (7.93× elapsed). The full page including
the 16 served rows went from 111.45 to 84.11 ms (1.33× elapsed), with one
run slightly slower. These measurements use the disk-backed cursor fixture.

### Persisted text counts

The query evaluator searches a UnicodeV1 title index over 4,096 encrypted
records and counts live matches. Each execution starts with a fresh bounded
reader. Nine alternating pairs per term compare the previous uncached
directory reads with sharing the reader's optional 256 KiB cache. The
underlying native cache is off. These frequent terms favor page reuse.

| Term | Matches | Original CPU (ms) | Revised (ms) | CPU ratio | Original elapsed (ms) | Revised (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| report | 4,096 | 5,667.72 | 36.87 | 154× | 26,550 | 168 |
| shipping | 2,048 | 2,902.61 | 27.12 | 107× | 13,598 | 126 |

The revised reader held 66 pages for 212,773 charged bytes. Both searches
still check the selected version and archive status. Tests cover expired
access, cancellation, memory refusal and release of the charge.

### Write preparation

The schema test replaces one unique key in 64 documents, validates the
replacement, checks uniqueness and updates the index. Both paths matched
a full rebuild. The two ratios are independent runs of nine alternating
pairs each. The larger schema has a long description to isolate encoding
and hashing costs.

| Schema | Original CPU per write (µs) | Revised (µs) | CPU ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| 75 bytes | 11.71 | 10.45 | 1.12× | 1.23× |
| 128 KiB | 359.63 | 11.28 | 31.9× | 37.9× |

Only the exact immutable definition used to build the installed validator
qualifies. Detached or changed definitions still take the digest path.

In a batch with 256 writes and 512 assertions, checking only the previous
successful collection decision reduced 767 policy scans to two for a single
collection. Each action has its own decision, scoped to one pass over the
same immutable state and caller. The credential resource is still checked
on every item. All admission results and replay receipts matched. Numbers
below are medians of five runs of 21 alternating pairs, in elapsed µs.

| Grants and collections | Capacity admission, original → revised | Ratio | Replay preparation, original → revised | Ratio |
| --- | ---: | ---: | ---: | ---: |
| 3, one collection | 406 → 392 | 1.04× | 348 → 330 | 1.05× |
| 128, one collection | 764 → 394 | 1.94× | 706 → 333 | 2.12× |
| 1,024, one collection | 2,678 → 398 | 6.74× | 2,629 → 335 | 7.86× |
| 1,024, alternating collections | 2,697 → 2,715 | 0.99× | 2,634 → 2,643 | 1.00× |

Alternating collections provided no consistent gain. One alternating
replay run measured 0.59×, while the other four were close to 1×.

### Proposal grouping and JSON depth checks

Selecting 16 independent local commands now checks encoded lengths 16
times instead of 136. During the depth check, a long plain string can skip
directly to its next quote or escape. The reference and revised paths
produced identical encoded commands. These are elapsed µs from the median
of five runs with 101 short alternating pairs each. The combined timing
includes grouping, encoding and checking all 16 commands. It excludes
replication and durable application.

| Command input | Depth check per command, original → revised | Ratio | Combined per group, original → revised | Ratio |
| --- | ---: | ---: | ---: | ---: |
| Small | 0.404 → 0.250 | 1.61× | 46.08 → 19.50 | 2.36× |
| Escape-heavy | 7.55 → 2.72 | 2.77× | 447.83 → 134.04 | 3.34× |
| Plain 4 KiB string | 5.13 → 0.357 | 14.4× | 390.63 → 95.25 | 4.10× |
| Plain 48 KiB string | 57.21 → 1.33 | 42.9× | 4,246.58 → 933.29 | 4.55× |

Selecting a single command took 274 ns before and 273 ns after. Group
selection alone improved 5.02–8.41× for the 16-command cases.

### Staged uploads

An append used to measure all old and new chunk records, even when the
payloads were shared. An identical immutable chunk at the same stage key
and index now cancels out of the size delta. Every header and new chunk
is still measured. Receipts, snapshot bytes and final digests matched, and
the test checked every update against a full rebuild.

The test times the final nine appends of a 128-chunk upload with 128 puts
per chunk and a 1 KiB string per put. In the four-stage case the other
uploads each hold 118 chunks. The table shows medians of three run medians.

| Active stages | Chunk records measured per update | Accounting elapsed (ms), original → revised | Ordered append elapsed (ms), original → revised |
| ---: | ---: | ---: | ---: |
| 1 | 239–255 → 1 | 125.78 → 0.097 | 126.59 → 0.693 |
| 4 | 947–963 → 1 | 461.32 → 0.160 | 505.20 → 0.756 |

Scheduling substantially affects the magnitude here. The one-stage
accounting baseline ranged from 21.32 to 144.29 ms. Ordered timing covers
the engine's command application in a fixture, excluding service, consensus
and network time.

### Console reads

Channel reuse is opt-in via the `reuse-data-channel` feature. In 28
alternating paired batches over four disposable loopback installations,
the median elapsed time for six gets and six one-row queries dropped from
552.46 to 76.24 ms (7.25×). Each batch began cold. All 672 replies matched
and the service audit recorded 12 successful TLS handshakes per original
batch versus one with reuse. These runs include only the final opt-in build.
The SDK, transport and console used release
optimization. Server-side crates and Tantivy used optimization level 1
on both sides. See [console connection behavior](../docs/admin-console.md#reusing-data-connections)
for the certificate lifetime tradeoff.

### Storage

The ascending `TableRange` benchmark reads all 8,192 committed keys with
128-byte values on the in-memory backend and checks every byte. It compares
root seeks per row against retaining one admitted leaf across rows. Seven
alternating pairs followed a warmup. The warm runs checked for zero new
cache misses. Staged and prefix reads use their existing implementations.

| Cache | Original thread CPU (ms) | Revised (ms) | CPU ratio | Original elapsed (ms) | Revised (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Disabled | 1,062.33 | 6.88 | 154× | 15,435.35 | 64.33 |
| Warm, 32 MiB | 33.30 | 4.71 | 7.07× | 421.38 | 79.15 |

With a 64 MiB point-read cache, a shallow automatic flush kept the cached
blocks of the surviving levels. For a 131,072-row LZ4 base, all 96 paired
passes over 4,096 dispersed keys went from 1,070 block reads to zero.
Each flush included a durable commit of 1,024 updates to other keys.

| Operation | Original thread CPU (ms) | Revised (ms) | CPU ratio | Original elapsed (ms) | Revised (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Read pass | 69.02 | 5.12 | 13.5× | 562.04 | 6.64 |
| Commit and flush | 3.96 | 3.66 | 1.08× | 289.32 | 373.38 |
| Both together | 74.35 | 9.26 | 8.03× | 897.53 | 393.32 |

The combined elapsed time improved in 79 of 96 pairs. Flush latency alone
rose 29% by median on this busy host. A full merge retires every level.
The default configuration disables this optional cache.

Storage registration can use the existing occupancy bitmap to skip full
words. The test holds consecutive owners in a 2,049-slot census and times
registration plus retirement. Each number is the median of three run
medians, each over nine alternating pairs of 4,096 operations. Even after
finding a candidate, the caller locks the slot and checks that it is vacant.

| Occupied | Ordinary CPU (ns), original → revised | Ratio | Native CPU (ns), original → revised | Ratio |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 386 → 387 | 1.00× | 468 → 465 | 1.00× |
| 64 | 673 → 384 | 1.75× | 815 → 464 | 1.75× |
| 256 | 1,521 → 379 | 4.01× | 2,539 → 474 | 5.36× |
| 1,024 | 7,366 → 418 | 17.6× | 8,604 → 780 | 11.0× |
| 2,048 | 12,746 → 439 | 29.0× | 16,486 → 474 | 34.8× |

## Reproducing the paired comparisons

The opt-in tests compare two paths in the same executable. Each one either
forces the original implementation or runs a reference path with equivalent
inputs. They do not change the default workload matrix.

```sh
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo test --release --locked -p kasumi-query --lib -- --ignored --nocapture --test-threads=1 \
  bench_resident_aggregates bench_resident_order bench_definition_identity
cargo test --release --locked -p kasumi-engine --lib -- --ignored --nocapture --test-threads=1 \
  disk_cursor::benchmark benchmark_persisted_text_counts benchmark_late_stage_appends \
  benchmark_proposal_paths compare_mutation_policy_scans
cargo test --release --locked -p kasumi-kv --lib forward_scan_benchmark -- --ignored --nocapture
cargo test --release --locked -p kasumi-store --lib bench_census_registration -- --ignored --nocapture
cargo test --release --locked -p kasumi-frozen-run --lib bench_warm_base_flush -- --ignored --nocapture
cargo test --release --locked -p kasumi-console --features reuse-data-channel --lib \
  bench_data_channel -- --ignored --nocapture --test-threads=1
```

For the console measurements, the command also used `--config` with the
following TOML file.

```toml
[profile.release.package]
kasumi-server = { opt-level = 1 }
kasumi-engine = { opt-level = 1 }
kasumi-store = { opt-level = 1 }
kasumi-query = { opt-level = 1 }
kasumi-kv = { opt-level = 1 }
kasumi-raft = { opt-level = 1 }
kasumi-authority = { opt-level = 1 }
tantivy = { opt-level = 1 }
```

## Interpreting the workloads

* Whole-collection aggregates and single-field sorted pages use complete
  resident indexes on operational collections. A filtered sort does too
  while it selects at least one row in eight. Filtered aggregates, more
  selective sorts and archivable collections read documents. A low-cardinality sum or average
  weights each distinct number by its posting length. At high cardinality,
  document scans remain available.
* A plain snapshot page can walk contiguous primary headers when pinning
  the rest of the cursor. Sorted and filtered tails can contain gaps.
  The text comparison measures persisted shard search including current
  version and archive checks, using a fresh bounded reader per query.
* The write comparisons distinguish schema validation and index updates,
  policy checks, proposal selection, nesting checks and ordered staged
  appends. Disk synchronization and network replication can dominate
  a durable write.
* The table comparison traverses committed rows on an in-memory storage
  backend. The registration test varies the number of occupied owner slots.
  These measure storage operations independently of a database request.
