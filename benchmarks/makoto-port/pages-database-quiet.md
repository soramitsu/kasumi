# Database workload with and without `makoto-pages`

**Interim, 2026-12-25 14:10. Every run below was made on a LOADED machine. None is
a quiet-host run, and all of them use the workload's 0-byte cache, not a node's.**

The question is whether the Makoto page decoder (`makoto-pages` in
`kasumi-store`, off by default) makes durable writes of the `kasumi-bench`
database workload miss their 10-second deadline. In the
[earlier runs](pages-database.txt), 5 of 16 missed it with the Makoto decoder
and 1 of 14 with Rust, at load 150–350.

## Result so far

Shipping profile, runs that missed the deadline:

| Condition | Makoto | Rust | Load average, mean per run |
| --- | ---: | ---: | --- |
| Load from other work only | 0 of 16 | 1 of 16 | 229–375 |
| 64 writers synchronizing on the same disk, one group of 8 | 4 of 4 | 4 of 4 | 167–220 |

The one miss under ordinary load was the plain Rust executable. Under the sync load
every run missed on its first load batch. The two instrumented ones had decoded
11 pages by then, which took less than 0.1 ms. The misses seen here therefore do not
need the Makoto decoder, and where the time could be measured the decoder was not
what used it.

That does not show the two miss rates to be equal. With 16 runs per side, no Makoto
miss is compatible with a rate of up to 17% (95% bound). The sync load was too strong
to compare the executables, because every run failed.

The 15 Makoto and 14 Rust runs that finished under ordinary load, without the later
reading of all documents:

| Whole process, median (range) | Makoto | Rust |
| --- | ---: | ---: |
| Elapsed s | 414 (330–572) | 423 (318–567) |
| CPU s | 39.1 (34.1–40.9) | 38.4 (33.2–41.3) |
| Instructions, billions | 238.6 (235.9–247.5) | 239.1 (234.1–247.7) |
| Cycles, billions | 113.0 (99.4–119.9) | 113.0 (96.8–119.4) |
| Slowest workload write s | 5.2 (3.5–6.2) | 5.2 (3.1–6.1) |

### Both executables do the same work and leave the same documents

Every instrumented run that finished decoded 36,594 pages up to the end of recovery,
with either decoder and either cache limit. The six runs that logged each phase also
agree phase by phase. Four of them then read back all 10,000 documents and returned
the same digest, `5275f20c6c05…`
([log](pages-database-quiet-digest.txt)). That reading decoded only 482–662 more
pages, so most documents did not pass through the page decoder at that point. In a
1,000-document trial they did, four pages for each, and the digests also agreed.

### Misses follow stalls of the machine

In the second group of eight, the Rust run stopped at 09:52:04 with a missed deadline.
The two instrumented runs beside it had their slowest writes at the same moment and
came within 0.12 s and 0.74 s of missing:

| Run | Write | Started | Took s | Its commits s | Its syncs s | Its decoding s |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Rust, instrumented | load-34 | 09:51:50.9 | 9.88 | 8.65 | 1.03 | 0.0003 |
| Makoto, instrumented | load-34 | 09:51:52.0 | 9.26 | 8.12 | 3.49 | 0.0002 |

The same pairing appears in their second and third slowest writes (load-26, 7.36 and
7.59 s; load-35, 6.33 and 6.15 s) and in the group before. Most of the time was spent
preparing commits, outside both syncs and decoding.

Later runs also logged every other file system call that took 20 ms or longer. In
their two slowest writes each, 5.6–9.0 s, plain file writes took up to 3.0 s, syncs up to
2.7 s and file status calls up to 1.1 s, against decoding of 0.24 s at most. The rest
was not in any logged call. These are single writes picked for being slow, not
averages.

### The storage error comes after the deadline

Every failed run prints a native commit failure and `snapshot_buffer_failed` above the
deadline error. That order is misleading. In both instrumented failures the write
returned the deadline error first, and the commit failure followed 0.3 and 0.8 s later,
while the workload was closing the database. In those two runs the storage error
followed from the missed deadline and did not cause it.

### First batch

Three runs per executable, no misses. Two builds from this project ran beside every
run.

| Run | Decoder | Started with | Elapsed s | CPU s | Instructions, billions | Cycles, billions | Load at start / mean / highest | Slowest workload write s |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 001 | Rust | 001 Makoto | 388 | 34.6 | 235.6 | 100.6 | 388 / 360 / 388 | 3.85 |
| 001 | Makoto | 001 Rust | 391 | 34.9 | 237.1 | 101.3 | 388 / 360 / 388 | 4.66 |
| 002 | Makoto, instrumented | 002 Rust | 330 | 34.1 | 238.2 | 99.4 | 357 / 350 / 370 | 3.54 |
| 002 | Rust, instrumented | 002 Makoto | 348 | 34.8 | 240.0 | 100.7 | 357 / 349 / 370 | 3.15 |
| 003 | Rust | alone | 318 | 33.2 | 236.1 | 96.8 | 329 / 335 / 344 | 3.09 |
| 004 | Makoto | alone | 345 | 35.2 | 236.8 | 101.8 | 325 / 317 / 332 | 4.43 |

"Alone" means that no other run of this workload was active. Raw logs:
[first batch](pages-database-quiet-loaded1.txt),
[two groups of eight](pages-database-quiet-loaded8.txt),
[sync load](pages-database-quiet-sync64.txt).

The slowest workload write was longer with Makoto in all three pairs. Three pairs
cannot separate that from chance or from the load, and runs 003 and 004 were made
one after the other.

### Where the time goes, from the instrumented pair

Round 002 above. One round describes two runs and does not establish a cause.

| Whole run | Makoto | Rust |
| --- | ---: | ---: |
| Pages decoded | 36,594 | 36,594 |
| Decoding, wall s, SHA-256 included | 2.15 | 2.46 |
| Parsing within it, wall s | 0.45 | 0.34 |
| `F_FULLFSYNC` / `F_BARRIERFSYNC` calls | 476 / 2,088 | 476 / 2,088 |
| All syncs together, wall s | 18 | 22 |
| Slowest sync s | 0.34 | 0.51 |
| Slowest commit s | 1.46 | 1.49 |
| Slowest write s | 3.54 | 3.51 |
| Syncs / decoding inside that write, s | 0.11 / 0.054 | 0.47 / 0.0002 |

The decoder's share of each durable write in the same two runs, SHA-256 included:

| Writes | Runs | Median write s | Slowest write s | Decodes per write | Decoding per write ms, median (highest) | Share of all write time | Highest share of one write |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 40 batches of 256 documents | Makoto | 1.65 | 3.22 | 29.1 | 0.2 (0.5) | 0.01% | under 0.1% |
| | Rust | 1.69 | 3.51 | 29.1 | 0.2 (2.6) | 0.01% | 0.1% |
| 80 single documents | Makoto | 2.29 | 3.54 | 422.4 | 3.8 (204) | 1.15% | 8.9% |
| | Rust | 2.29 | 3.15 | 422.4 | 4.6 (304) | 1.32% | 15.8% |

The most that decoding took in any write was 0.30 s, with Rust, against a deadline of
10 s. The feature changes only the parsing inside it, 0.45 s and 0.34 s in all over
120 writes and all reads. A parse took 12 µs on average with Makoto and 9 µs with Rust,
and the longest took 0.13 s and 0.08 s. Those longest ones were probably interrupted
by the scheduler. The counters cover the process, so work of other tasks during a
write is included.

Wall times include time spent preempted. Per process, CPU time was 33–35 s of
318–391 s elapsed, and the kernel counted 330–418 s, summed over threads, in which
a thread was ready to run and had no core. In this round the writes waited mainly
for a core.

## What the counts can show

| Counts, Makoto against Rust | Fisher's exact test, two-sided | One-sided |
| --- | ---: | ---: |
| Earlier runs, 5 of 16 against 1 of 14 | 0.175 | 0.116 |
| Earlier runs without the 3 and 1 of a scratch executable holding both decoders, 3 of 13 against 1 of 13 | 0.593 | 0.297 |
| Runs here under ordinary load, 0 of 16 against 1 of 16 | 1.000 | 1.000 |

The earlier difference was never significant. It is not refuted either. Zero misses
in 14 runs leaves a miss rate of up to 19% possible (95% bound), and zero in 59
leaves 5%. If the true rates were 5 in 16 and 1 in 14,
a one-sided test at 0.05 would detect the difference with 14 runs per side 35% of
the time, and would need about 40 per side for 80%.

These tests treat runs as independent. Runs made at the same time share the
host's stalls, so the final analysis will be stratified by round.

## Method

Source: a copy of the live tree taken at 23:30 on 2026-12-24 (HEAD `157bed2a` plus
its uncommitted work, 6,414 files; the SHA-256 of the file list is
`3840d5d9186cb880fe40ef4df1fd6b7928285b297394b9a9f7b45afdd83f0c29`). Both
executables come from it, with rustc 1.97.1 and the shipping profile (thin LTO, one
codegen unit):

```
cargo build --release --locked --offline -p kasumi-bench --bin kasumi-bench --features embedded-fixture
cargo build --release --locked --offline -p kasumi-bench --bin kasumi-bench --features embedded-fixture,kasumi-store/makoto-pages
```

| Executable | SHA-256 |
| --- | --- |
| Rust | `cbaa4b012889f242019115de7288c88e65856b70b216be8984e392a69a30a858` |
| Makoto | `6438acbea74c3aa7f6c9a9b02f3bd521886d88a3680abc4bea415abb3aac8b44` |
| Rust, instrumented | `9e61e8d815e7611b5c585a7ef67ed4207a43eba74c68d1d74cbefe71e19c0871` |
| Makoto, instrumented | `98d749dd0f2758352856eefd7eba0e24dc43aa4038c878eec81cbe74a4124a61` |

The Rust executable is a feature-off build: it has no symbol containing `makoto`
and keeps `Page::offsets`. The Makoto one has the generated
`makoto_6kasumi_4page_header` and `_entries` and no `Page::offsets`.

Each run executes

```
kasumi-bench --modes local --tenants 1 --documents 10000 --operations 50 --retain-samples --work-parent DIR --output FILE
```

The instrumented pair logs every durable write, commit and sync and counts page
decodes, identically on both sides. Page counts, sync counts and the per-write
breakdown come from that pair only. Elapsed time, CPU, instructions, cycles and the
slowest workload write are recorded for all runs.

### Which decoder each run used

| Runs | Makoto decoder | Profile |
| --- | --- | --- |
| Earlier, 5 of 16 against 1 of 14 | first version, which compared eight bytes at a time in the source | LTO off, 16 units |
| All runs in this report | current byte loop, `page.c` `954d0b35…`, as landed at 19:49 on 2026-12-23 | shipping |

The earlier log was written at 11:06 on 2026-12-23, before the byte loop landed. All
19 changes that the landing patch makes to `page.c` are present in the copy used here,
and that file still equals the live one. The two sets of counts must not be added
together.

### How a decode falls inside the deadline

`Database::mutate` starts the 10-second deadline and waits for the proposal
(`service.rs`). Applying it prepares the publication
(`accepted_apply.rs` → `application_primary::prepare_publication_at`), whose tree
editor loads pages. `Editor::load` calls `Page::decode` on every page it reads,
whether or not the native cache held the row. The structured indexes reach the same
editor through `application_structured::prepare_publication_at`. That is a real path
but a small part of the decoding. During the 50 single-document writes, 20,752 of the
21,118 pages were loaded by a page cursor that has no cache of decoded pages, which
leaves at most 366, about seven per write, to the editor. Which code opens those
cursors has not been identified. In `Page::decode` the
hash check and the copy are common to both builds, and the feature switches only the
parser. This was read from the code. The next instrumented pair records the call
stacks and counts the editor's decodes separately.

### Fault in the instrumentation

The instrumented pair keeps the stacks of the first 16 storage errors. Harmless
probes while a store opens fill all 16, so a real storage error would have been
logged by its message without a stack. This affects the two instrumented failures. The
next instrumented build excludes the probes.

## Storage cache

| Configuration | Native cache | Cached files | Role |
| --- | ---: | ---: | --- |
| Workload as it stands (`NodeDisk::fixture_config`) | 0 bytes | 8 | regression gate |
| Generated node (`kasumi-server/src/persistent_disk.rs`) | 1 GiB | 64 | primary evidence |
| Separates the file limit from the cache | 0 bytes | 64 | if time allows |

Everything measured so far is the first configuration. The second is what a node runs,
so the decision about `makoto-pages` should rest on it. The workload took its
configuration from a general test fixture on 2026-09-24. That fixture's cache was set
to 0 bytes on 2026-10-04, for tests that do not exercise caching. Nothing found says
that the workload was meant as a worst case.

The node configuration is measured in three states: as loading leaves the cache;
"cold", reopened after loading with the node's cache warmer just started; and "warm",
reopened and waited for until the warmer reports completion. `kasumi-bench` itself
never starts the warmer. The operating system's file cache is not cleared, so "cold"
refers to the native cache only.

**Raising the cache limit alone does not reproduce a node.** `kasumi-bench` runs with
the default memory budget of 512 MiB. Five audit maintenance units of 64 MiB and the
three 64 MiB reserves that the cache must leave free add up to all of it. With the
limit set to 1 GiB, a 1,000-document trial kept only 0.07–0.14 MB in the cache, and
nearly every load bypassed it. A generated node adds 2 GiB to its budget
(`generated_admission` in `kasumi-server/src/runtime.rs`). The node runs planned here
therefore use a node's cache limit, file limit, memory budget and cache warmer. That
the budget is the reason comes from the code and this trial, and those runs will test
it.

At 10,000 documents the same limits kept 0.07 MB during the workload, and the page
decodes were the same as with 0 bytes.

From reading the code: the native cache is separate from the cache of decoded pages,
and the write path uses no cache of decoded pages. A larger native cache should
therefore leave decodes per write unchanged. The runs will show whether it does.

## Not done yet

- Quiet-host runs. No load below 40 was seen from 23:28 to 04:31, so none could be
  made. They are still owed.
- A milder sync load, at which only some runs fail, and a CPU load. Both are queued.
- The 1 GiB configuration, as loaded, cold and warm, with decode counts, cache hits and
  write stalls. Its executables are waiting to be built.
- 0 bytes with 64 files.
- An explanation of the earlier misses with Makoto. Run 8 of that log shows the same
  messages as the failures here, so it could have the same cause, but the log recorded
  no times.
- Evidence that the instrumentation leaves the outcome counts unchanged. Under ordinary
  load the plain pair has 1 miss in 22 runs and the instrumented pair none in 10.
