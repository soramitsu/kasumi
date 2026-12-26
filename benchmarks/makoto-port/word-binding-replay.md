# Which word binding the classifier should use: an engine replay

`crates/kasumi-query/src/group_counts/classify/words.rs` orders two short IDs by
their first and last eight bytes. Compiler patch 0006 gave it a second way to do
so. The OLD binding reads both last words and selects without a branch. The LATE
binding, on the live tree since v6 was adopted, reads the last words only if the
first words tie. Codex's first answer asked for a replay through the engine
before anyone claims a production gain. This is that replay.

## What the code says about production

There is no production trace in the repository. Everything below about real use
is read from the code and the documentation, and the replay's data is synthetic.

**What a selection is.** A query reaches the classifier when it counts documents
(`count(*)` only) grouped by one indexed scalar field with at most eight values,
under a filter that leaves at most half the collection. The documentation gives
this as an ordinary use (`docs/query-language.md:295`). The selection is the set
of IDs the filter leaves, usually one index posting: every order of one customer,
every task of one owner. The classifier probes each group's posting for each of
those IDs.

**How often neighbouring queries share one.** Nothing prevents it and nothing
rewards it. An aggregate answer has no cursor and no answer is cached, so a
dashboard that asks again runs the classifier again. Four queries of a database
run at once (`kasumi-engine/src/service.rs:1672`), on blocking worker threads.
Between two classifications a thread passes through admission, authorization and
the read barrier (`service.rs:3540`), or runs somebody else's query. One selection
repeated without a pause is one client polling one answer; a different selection
every time is one query per customer. Which is commoner is not known.

**Where the candidates come from.** A generation with a current structured
directory reads the filter's posting from storage and looks up each ID in the
resident map (`kasumi-query/src/lib.rs:1041`, `structured.rs:1919` and `:2102`,
`kasumi-engine/src/document_source.rs:590`). That is the normal state. Without a
current directory (stores deployed before their first restore, a stale directory,
covered replay: `application_source_reader.rs:625`) the resident index answers.
A directory also goes stale when one write edits more than 2,048 of its rows
(`application_structured.rs:80`) and the index is too large to rebuild on the
spot. An indexed value has two rows, its presence and its posting. So 128 documents
with eleven indexed fields each are already too many.
Then a joint table answers filters on fields with 2 to 64 values before the
classifier is asked, and the last group is found by subtraction.

**Which IDs reach the comparison.** Only IDs of 8 to 16 bytes, compared with an
ID of the same width (`classify.rs:801`). Shorter IDs use one word; longer ones,
such as UUIDs of 36 characters, use a string comparison. With 64 or more
candidates, IDs that all share a prefix (`inv-000123`) skip it and use one word
(`shared_interval_offset`, `classify.rs:610`), so they do not arrive here either.
The IDs in the documentation (`1001`, `invoice-42`, `sku-7`) are mostly in those
other classes. What remains is composite keys such as `C017-ORD00001234`, and hex
or base-36 strings of 9 to 16 characters.

**How they cluster.** IDs sort as text, so numbering by customer or time puts
related documents side by side. First words tie only inside such runs. For random
IDs they tie only when the ID itself is found.

## The replay

`kasumi-replay` runs complete engines on databases created through
`Database::mutate`. Each implementation is a separate copy of kasumi-query and
kasumi-engine in one executable: feature-off Rust, OLD, LATE, THIRD and FOURTH.
No kernel contains a selector. The four Makoto copies turn on the seven features
the engine forwards and differ in one function, `window`:

| form | what it does for a posting ID | needs |
|---|---|---|
| OLD | reads both words, selects the deciding pair, compares once | nothing |
| LATE | tests for width 8, compares the first words, reads the last on a tie | live since v6 |
| THIRD | reads both words, compares them as one 128-bit number | a new compiler emission |
| FOURTH | compares the first words, reads the last on a tie, at every width | a crate change only |

FOURTH drops the test for eight bytes. Such an ID has the same word twice, so if
the first words tie, the last words tie too.

Each engine has its own copy of one database for each collection. Feature-off Rust runs on two copies, and the
ratio of those two is the control. Kasumi binds a service audit to the path it
was created at, so each copy starts a new service audit and names its own archive
directory through `TenantStore::relocate_tenant_audit_cache`. The documents,
indexes and postings are the copied ones.

The two collections with eleven indexes are written 64 documents at a time, so
that their directories stay current. The others were written 256 at a time. The
program refuses to run if a "storage" cell is not answered from storage. Under
"Faults" below is how the first two loads of those collections went wrong.

Storage has a page cache of 1 GiB and 64 open files, what a generated node
configuration installs (`kasumi-server/src/persistent_disk.rs:139`). The engine's
test fixture has no page cache (`kasumi-store/src/test_utils.rs:112`), so a query
there decrypts its pages every time. In a smoke test without the cache, a query
with postings from storage took about 15.0 million instructions, against 0.22
million with resident postings. That test ran one engine on the standing
collection at load 440 and is not a result.

Two levels are timed:

- **Worker**: from admission of the request to the worker's answer, on the
  measuring thread, in thread CPU time. It leaves out authorization, the read
  barrier, the lookup of archived rows, and the hand-over to a blocking thread.
- **Query**: `Database::query(...).await`, all of it, in CPU time of the process.

Both bindings do all their work inside the timed part.

| axis | values | why |
|---|---|---|
| reuse | one selection repeated; 2, 5, 10, 25, 50, 100, 250 drawn uniformly; Zipf over 250 with exponents 1.5 and 0.99; never the same one twice | polling, a few dashboards, a skewed set of customers, one report per customer |
| IDs | 16 bytes with 64 orders per customer sharing the first word; the same with 9, 12 and 15 bytes and with unpadded numbers; random hex (16), random base 36 (12); time-ordered hex (16); random hex (8) | composite keys, opaque keys, time-ordered keys; at 8 bytes both bindings are the same code |
| clustering | matches scattered over the collection, or a run of neighbours | a status against a customer or a period |
| source | storage, resident | the normal state and the fallback above |
| rows matched | 158; also 40, 400, 1000 | 158 is the size of the standing regression cases |

The whole reuse axis runs on `pre16` (composite) and `hex16` (random). The other
IDs run with 1, 10 and 100 selections, and eight-byte IDs with 1, 100 and fresh.
There are 143 cells.

A collection has 16,384 documents and four groups. Each filter field has more
than 64 values. The process number chooses the selections, so seven processes
repeat seven different ones. Before timing, every selection a cell can draw is
run on every engine and compared with counts taken from the generated documents.
The program also checks that the label "storage" or "resident" is true.

## What the compiler makes of the four forms

This was read from the machine code of the shipping executable
(`objdump` of the `ShortId` search in each engine copy), not measured.

- Every form ends in a branch on the search direction. No form removes it.
- FOURTH is instruction for instruction the search of feature-off Rust. Only three
  address constants differ.
- LATE has that same loop for 9 to 16 bytes and a second copy of the loop for eight
  bytes. The width is tested once per search, before the loop, so it costs
  nothing per comparison.
- OLD also has a separate loop for eight bytes. For 9 to 16 bytes it reads both
  words, then uses two conditional selects and one compare.
- THIRD reads both words, then uses two compare-with-carry pairs.

So OLD and THIRD cannot decide the direction before the second load has finished.
LATE, FOURTH and Rust can decide it from the first word alone.

## How it was run

The host was loaded by other projects all night (load averages of 200 to 450 on 24
cores), so no run waited for a quiet machine. Each raw file has the load at its
start, before timing and at its end. `target/makoto-port/heavy.log` shows which of
this round's builds ran beside each campaign: at most three at a time until 15:22 on
2026-12-25, at most six after that.

A round is ten queries by one engine. The engines (feature-off Rust, OLD, LATE,
FOURTH and Rust again as the control) take turns in rotating order, reversed every
other round, with 4 warm-up rounds, in each of seven processes. There are 50 measured
rounds, or 30 in the three collections with `fresh` cells, where a selection would
repeat after that. Ten rounds give every engine every place in both directions. A
ratio is Rust time / Makoto time in paired thread CPU time.

**Right before each timed batch, the same engine runs one that is not timed.** It has
the same kind of selections: other draws from the same set, or for `fresh` cells the
selections of the round before. A process in production has one engine. In this
executable the others run in between, and without the extra batch an engine is
measured with its branch history gone (see "Faults").

**Each of the seven processes has its own code placement.** `link-pads.sh` links the
same machine code seven times behind a pad of 0 to 14,040 bytes, so every loop sits
at another address modulo 64 and modulo a page. What placement does is then part of
the spread between processes. A ratio that depends on it cannot pass as an effect.

`analyze.py` reads the samples by these rules. They follow section 3 of
`docs/makoto-port-questions/2026-12-25-fix-round-answer.md` and were fixed before
any sample that is used:

- A pair counts if both sides spent at least 99 % of the round on performance cores.
- A process counts for a ratio if at least 8 pairs remain for that ratio and at least
  8 for the control of the same cell. Nothing falls back to all cores. With fewer
  than three such processes the cell is **unresolved**.
- No pair is dropped because its control was off.
- An entry is the median of the processes, with the least and the greatest.
- `+` means the right-hand side is faster and `-` that it is slower. Either needs
  every process on that side of 1, the rounds in both orders on that side, and a
  distance from 1 greater than every process's control. Anything else ends in `?`:
  the control, the order or the processes can explain it.
- Instructions use every round, because their number does not depend on the core.
  Where time is unresolved, instructions lead.
- If the single-thread cells of a collection stay unresolved, the whole collection
  gets seven more processes. Only the missing coverage decides that.

`test_analyze.py` checks these rules on made-up samples with known answers.
`overlap.py` lists the load and this round's builds beside each raw file.

Full queries run on several threads. In a discarded run under this load only 2 to
9 % of their batches stayed on performance cores, against 38 to 88 % for the
single-thread cells. Their times will probably stay unresolved until the machine
is quiet.

### Cross-check with separate executables

One executable holds several engines, which no production process does. Two checks:

- **Four executables**, each with one engine and nothing of the others: feature-off
  Rust, OLD, LATE and FOURTH. They run in rotating order, seven processes each, on
  `pre9`, `standing`, `pre16`, `hex16` and `hex8`, with seven code placements each. A
  direction is claimed only if both arrangements agree on it.
  Their instruction counts should agree closely with the joint executable. If they
  do not, the joint executable is not what production would run.
- **FOURTH against Rust.** Their searches are the same instructions (below). So a
  difference between those two is placement or the code around the search, and not
  the comparison. It shows how large such effects are here.

FOURTH is a candidate only. Before it can be recommended it needs these timings in
the same cells as the others, the crate's tests, both source checks and
`Kasumi.ClassifierShort`.

The sources and scripts are in
`docs/makoto-port-compiler-patches/patches/tie-load/replay/`. They run in this order:

```
freeze.sh                                  # private copy of the live tree
setup.sh; add_third.sh third src/third.txt # one kasumi-query and kasumi-engine per form
add_third.sh count src/count.txt; add_third.sh fourth src/fourth.txt
heavy.sh build LABEL -- build.sh ship all  # and count; the loads ran on earlier builds of the driver
REPLAY_LOAD_BATCH=64 load.sh ship-all pre16 hex16   # loads, checks labels and answers, counts comparisons
REPLAY_LOAD_BATCH=256 load.sh ship-off pre9 pre12 pre15 mixed rand12 time16 hex8 standing
check-all.sh NAME...                       # every answer on every engine
autorun.sh                                 # all the rest: missing builds, hold.sh for each campaign, finish.sh
test_analyze.py                            # the reading rules on made-up samples
finish.sh ship-joint|ship-alone|ship-standing|est-joint    # tables from the raw files alone
```

### Faults

Whoever repeats this will meet them.

- **The load counted one directory row for each indexed value. Kasumi writes two**,
  the presence row and the posting row (`kasumi-query/src/structured_rows.rs:27`).
  One write may edit 2,048 rows. A document of `pre16` or `hex16` has ten filter
  fields and `region`, which a quarter of the documents leave out (a missing field
  still has a posting row). That is 21.75 rows on average. So 256 documents make
  about 5,570 rows and 128 make about 2,780, and both loads left the directory of
  those two stale. "Storage" queries were then answered from memory. 64 documents
  make about 1,390. The corrected count agrees with what all ten collections did:
  the two over the limit were stale, and the eight under it were current. Those make
  960 rows a write, and `time16` makes 1,472. The program stopped itself both times because it checks the source of the
  postings. The second time cost a campaign, stopped after seven minutes (07:40 to
  07:47). None of its samples are used. The third load is right: on all six
  engines both collections answer "storage" queries from storage.
- A copied database does not open: Kasumi binds its service audit and archive
  directory to the path. Each copy now installs its own.
- The engine's fixture has no page cache. The replay now has the production one.
- Every write makes many small durable commits, and opening a database makes some
  too. On the shared disk of a busy host the third load needed over a minute a write
  and a campaign process five minutes, of which 14 s were timed. The load was moved
  to a RAM disk, and the campaigns clone their databases there. Only CPU time is
  measured.
- **The first campaign's rounds were biased.** It was stopped after three of seven
  processes (13:54 to 15:20, raw file `word-binding-replay-superseded.txt`), and its
  ratios are not used. In `pre9` and `pre12` no comparison reaches the binding, and
  OLD, LATE and FOURTH execute the same instructions there (0.9996 to 1.0005). Their
  times still differed by up to 27 %. The engines took turns without the untimed
  batch, and reversing every other round lets one engine run twice in a row. Time grew
  with the number of other batches since an engine's last one, up to 1.6 times for one
  repeated selection and 1.2 times for 100 selections. The likely cause is lost branch
  history. No branch counter was read. Rust's two instances share one copy of the
  code, so Rust also ran at shorter intervals than the others. Between batches that
  directly followed their own engine, two code-identical variants still differed by
  about 10 % on one repeated selection. That is put down to code placement. Both
  findings led to the design above.
- The first analysis script dropped a round unless all six engines stayed on
  performance cores. On this host that left almost nothing. It now asks this of
  the two sides of each ratio.

## The two other forms, and what each would need

**FOURTH needs only a change in kasumi-query.** The proposed patch is
`docs/makoto-port-compiler-patches/patches/tie-load/replay/words-one-late-load-not-applied.patch`.
It is not applied. It changes one line of `words.rs`, the two source checks and the
Lean model that repeat that line, and the README. The entry it calls is the one v6
already generates. Checked in a private copy:

- `classifier_words.py` and `classifier_short.py` pass, and the first one rejects
  the present binding, a binding that reads the needle's last word twice, and one
  that never reads the tail.
- `Kasumi.ClassifierShort` builds. Its theorems use only `propext`,
  `Classical.choice` and `Quot.sound`. The proof is shorter, because the existing
  theorem `short` covers all widths from 8 to 16. `first_tie` no longer needs its
  hypothesis that the width exceeds 8.
- All of kasumi-query's tests pass in release with the replay's seven features: 461
  passed, none failed. The 157 ignored ones are ignored on the live tree too. Two of
  the tests that passed compare every width from 8 to 16 with the order of the
  strings, ties and zero padding included (`classify/short.rs:12` and `:125`).
- Not done: `Kasumi.GroupScheduleSource`, which imports that module, the rest of the
  library, and `check.py`.

**THIRD needs a new emission in the Makoto compiler.** The replay wrote it by hand.
A general rule would be:

- It applies to a checked function of four unsigned words `a, b, c, d` whose result
  is `rank(b, d)` when `a = c` and `rank(a, c)` otherwise, where `rank` is one
  integer comparison with the tags already recognized by patch 0006.
- That result is the order of the numbers `a * 2^w + b` and `c * 2^w + d`, so the
  function can be emitted as one comparison of twice the width.
- It must refuse signed words, words of different widths, tails compared in the
  other direction, a different comparison for the tails, tags in another order, and
  widths with no native double.
- It applies only when both tails are values already. A tail that is a closure must
  stay unread unless the first words tie.

No name, package or input of Kasumi appears in the rule. It was not implemented.

## Results

**No timing of the bindings is usable yet.** Only the comparison counts are measured.
Loading, checks and counts are done. The campaigns below run unattended
(`autorun.sh`), and `finish.sh` writes the tables of each to
`target/makoto-port/replay/results/` and its raw samples to
`word-binding-replay-NAME.txt` beside this file. The state is of 15:35 on 2026-12-25.

| campaign | state |
|---|---|
| shipping, `standing time16 pre15 rand12 hex8 mixed pre9 pre12` | first attempt stopped (biased rounds); waiting again |
| shipping, `pre16` (reuse axis) | data checked, waiting for the new executable and the lock |
| shipping, `hex16` (reuse axis) | data checked, waiting for the new executable and the lock |
| comparisons and ties for each query, every collection | done |
| shipping, four separate executables | builds waiting |
| shipping, the crate's own word cases with each form | two of four test executables built |
| established profile | build waiting; runs last |

### Does each cell reach the binding?

Counted by a separate executable that is never timed (`count.sh`, raw file
`word-binding-replay-counts.txt`), over 100 queries a cell. For 158 matching rows:

| collection | comparisons a query, storage / resident | first words tie |
|---|---|---|
| `standing` | 4,867 / 4,349 | 42 % |
| `pre16` | about 4,700 / 4,250 | 36 % |
| `pre15` | about 4,700 / 4,270 | 36 % |
| `time16` | about 4,860 / 4,390 | 16 % |
| `hex16` | about 4,700 / 4,280 | 4 % |
| `rand12` | about 4,700 / 4,230 | 4 % |
| `mixed` | 280 to 660 / 380 | 44 % |
| `hex8` (40 rows) | about 1,160 / 1,070 | no last word |
| `pre9`, `pre12` | **none** | |

The number grows with the rows matched: about 1,210 for 40 rows, 11,900 for 400 and
30,000 for 1,000 in `pre16`. Reuse does not change it.

`pre9` and `pre12` were meant as cells of the binding and are not. All their IDs
share a prefix, and what is left fits one word, so `shared_interval_offset` answers
them. They serve as further controls instead. `mixed` reaches the binding for too few
comparisons to say much. `analyze.py` pools the collections by these kinds. That was
decided from the counts, before any timing was looked at.

### Shipping: standing regression cases

### Shipping: reuse and the crossover

### Shipping: other IDs and sizes

### Instructions and cycles

### Separate executables

### Established profile

### Cases below 1.00 against Rust

## Recommendation

None yet.

## Not done

- THIRD is timed only in the crate's own word cases. The campaigns leave it out,
  because it needs a new compiler emission and each engine adds a fifth to the time
  the machine is held.
- Branch misses were not counted, since the counters need privileges. That branch
  prediction causes the differences remains an inference.
- There are no production traces. The reuse of selections is a parameter here, not an
  observation.
- For the FOURTH patch: `Kasumi.GroupScheduleSource`, the whole Lean library and the
  complete `check.py`. They are owed only if the timings favour it.
