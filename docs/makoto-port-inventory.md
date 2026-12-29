# Makoto port: remaining Rust and roadmap

This is the inventory behind the [porting plan](makoto-port.md). It lists
the handwritten Rust that remains after milestone 51, explains why it is
still Rust, and ranks the next milestones. The
[handoff file](makoto-port-handoff.md) tracks work in progress. What
Makoto can express, prove and compile is covered by the separate
[capability analysis](makoto-port-language-gaps.md), called "the gaps
document" below.

Surveyed 2026-12-22 by reading source. No build, test, benchmark or proof
was run for this document. Statements about speed are expectations unless
they cite a benchmark. Items marked **uncertain** need a check before
anyone relies on them.

## How the lines were counted

- **Production lines** are nonblank, noncomment lines outside tests. A
  script masked comments and strings, followed `mod` declarations from each
  crate root, and excluded `#[cfg(test)]` items, `tests/`, `examples/` and
  `benches/`. Feature-gated Makoto adapters are included.
- `test_utils.rs` files compiled under a `test-utils` feature count as
  production.
- Files reached only through `#[path]` inside test modules are excluded
  from both totals. Outside kasumi-query every one of them has a test or
  fixture name. In kasumi-query they are the 29 generated `inline.rs` and
  `model.rs` files (5,110 lines).
- "About *n* lines" for a function range is a count of nonblank,
  noncomment lines in that range.
- Line references for kasumi-query are to
  [structured.rs](../crates/kasumi-query/src/structured.rs) with SHA-256
  `c0a5effb…f95281` and [lib.rs](../crates/kasumi-query/src/lib.rs) with
  `11987b8f…4408f9`, before milestone 52 changed either. Function names are
  given beside line numbers because the numbers will move. The uncounted
  `structured/posting/primary.rs` appeared during the survey and belongs
  to milestone 52.

## 1. Remaining handwritten Rust

| Crate | Production lines | Files using `async` | Calls Makoto | Outlook |
| --- | ---: | ---: | --- | --- |
| [kasumi-engine](../crates/kasumi-engine) | 87,518 | 144 of 272 | Only through kasumi-query | Codecs and synchronous reducers are portable. Lifecycle services wait for a runtime. |
| [kasumi-server](../crates/kasumi-server) | 51,740 | 165 of 199 | Only through kasumi-query | Stays Rust until Makoto can serve gRPC. |
| [kasumi-store](../crates/kasumi-store) | 47,811 | 63 of 192 | One package, since milestone 53 | The page decoder is ported. The other page codecs are portable now. File, key and backup layers are not. |
| [kasumi-kv](../crates/kasumi-kv) | 26,403 | 0 of 100 | One package, since milestone 55 | The best storage target. Flat bytes, no async, three dependencies. Validation and search of directory pages are ported. |
| [kasumi-raft](../crates/kasumi-raft) | 18,884 | 41 of 83 | No | Built on OpenRaft. Some reducers are synchronous. |
| [kasumi-query](../crates/kasumi-query) | 16,690 | 0 | 29 packages | The current port. |
| [kasumi-types](../crates/kasumi-types) | 12,310 | n/a | No | Serde types and canonical JSON. |
| [kasumi-client](../crates/kasumi-client) | 9,686 | 26 of 39 | No | A Makoto client library exists separately. |
| [kasumi-authority](../crates/kasumi-authority) | 8,268 | 26 of 40 | No | RPC service and state. |
| kasumi-bench | 6,932 | n/a | No | Tooling. Not a target. |
| [kasumi-frozen-run](../crates/kasumi-frozen-run) | 6,306 | 0 of 34 | Block codec and search, since milestone 63 | Pure block codec plus file handling. Used by kasumi-live-node, not the server. |
| [kasumi-serving](../crates/kasumi-serving) | 5,739 | 6 of 28 | No | Serving leases and storage admission. |
| kasumi-private-evidence, kasumi-live-node, taira-journal, kasumi-transport, kasumi-clock | 3,943 | n/a | No | Small support crates and N-API glue. |
| **Total** | **302,230** | | | |

The query crate is 5.5% of production Rust. All Makoto code sat inside
it until milestone 53 added the first package to kasumi-store. Milestone 55
added one to kasumi-kv. Finishing the query engine alone leaves about 285,000 lines.

### kasumi-query

Counts are production lines per file. "Uses Makoto" names what already
calls a generated kernel under its feature flag.

| Module | Lines | What it does | Uses Makoto | Why the rest is Rust | What removes it |
| --- | ---: | --- | --- | --- | --- |
| [structured.rs](../crates/kasumi-query/src/structured.rs) | 2,388 | Index maintenance, filter planning, estimates, candidate construction, predicate evaluation | Cost estimates, conjunct order, stored posting and leaf decisions, range bounds, filters over documents | `imbl::OrdMap` dictionaries, `OrdSet<Arc<str>>` ID sets, borrowed JSON values, callbacks into document sources, workspace charging in each loop | Flat ID pages ([milestone 58](#milestone-58-sorted-id-pages)), then owned index structures |
| [structured/](../crates/kasumi-query/src/structured) submodules | 895 | `posting.rs` 418, `sparse.rs` 103, `card.rs` 92, `leaf.rs` 70, `bounds.rs` 65, `estimate.rs` 55, `conjunct.rs` 48 and `stored.rs` 44 | Nearly all decisions | Adapters and Rust reference functions | Disappear when whole loops move |
| [lib.rs](../crates/kasumi-query/src/lib.rs) | 2,046 | Query entry points, execution, sort, groups, accumulators, result budgets | Rank comparison, exact sums | `serde_json::Value` rows, `Arc` rows, `BigDecimal`, serde-encoded output lengths | Milestones 56 and 59. JSON result building stays Rust longest |
| [group_counts.rs](../crates/kasumi-query/src/group_counts.rs) | 1,253 | Grouped-count planning, posting intersection, top counts | Planning, cutoffs, admission, heap decisions | Host iterators over persistent maps, `BinaryHeap` of borrowed keys, workspace charging | Milestones 56 and 58 |
| [classify.rs](../crates/kasumi-query/src/group_counts/classify.rs) | 675 | Counts by classifying IDs against short key lists | Word comparisons, cursor, offset, eligibility, residual lookup | Outer probe loop reads host ID pages | Milestone 58 |
| [runs.rs](../crates/kasumi-query/src/group_counts/runs.rs) | 342 | Detects runs in posting pages, bins string values | Schedule, sample and ordinal decisions | Loop over borrowed strings | Milestone 58 |
| [packed.rs](../crates/kasumi-query/src/group_counts/packed.rs) | 173 | Packed fixed-width ID hash set | Table sizing and probing | Owns its allocation | Whole build and probe over `&mut [u64]` |
| Other [group_counts/](../crates/kasumi-query/src/group_counts) files | 1,353 | Adapters for each kernel, histogram, bounds, request handling | Yes | Adapter and reference code | Disappear with their loops |
| [joint_counts.rs](../crates/kasumi-query/src/joint_counts.rs) | 382 | Incremental table of up to 64 group rows by 8 filter values | No | Keys are `Scalar`; the join uses a `HashMap` over IDs | [Milestone 61](#milestone-61-joint-count-table) for the numeric table |
| [learned.rs](../crates/kasumi-query/src/learned.rs) | 366 | Learned value-to-ID model: fit, predict, plan, candidate walk | Seven scalar interval functions | Loops over `Vec<Leaf>`; reads IDs from the host | [Milestone 54](#milestone-54-learned-model) |
| [seek.rs](../crates/kasumi-query/src/seek.rs) | 941 | Keyset pagination through three physical index sources | No (its helpers do) | Generic sources, callbacks, cursor bytes | Milestone 62 for windows and merge |
| [seek_ranked.rs](../crates/kasumi-query/src/seek_ranked.rs) | 167 | Rank windows and page walk for ordered indexes | No | Host probe inside a binary search | Milestone 62 |
| [ordered_tuple.rs](../crates/kasumi-query/src/ordered_tuple.rs) | 270 plus 89 in [makoto.rs](../crates/kasumi-query/src/ordered_tuple/makoto.rs) | Order-preserving compound keys | Field encoding through the C export; seek cutoffs | Key assembly in `Vec<u8>`, SHA-256 digest | Milestone 60 |
| [exact.rs](../crates/kasumi-query/src/exact.rs) | 236 | `i128` sums and averages with `BigDecimal` fallback | Add, average, compare | Arbitrary-precision fallback | Milestone 59, then bigints |
| [scalar.rs](../crates/kasumi-query/src/scalar.rs) | 289 | Typed scalar parsing, JSON Pointers | Decimal limits, short decimals | `BigDecimal`, serde numbers | A Makoto decimal type |
| [field_postings.rs](../crates/kasumi-query/src/field_postings.rs) | 135 | Order-preserving bytes for any scalar | No | Reads `BigDecimal` digits | Milestone 60 |
| [structured_rows.rs](../crates/kasumi-query/src/structured_rows.rs) | 548 | Turns index deltas into persisted row changes | No | `imbl` diff, callbacks | Milestone 58 for the merge |
| [logical_ids.rs](../crates/kasumi-query/src/logical_ids.rs) | 188 | Reads primary IDs in pages of 32, merges ordered sources | No | Generic `DocumentSource` | Milestone 58 |
| [document_source.rs](../crates/kasumi-query/src/document_source.rs) | 491 | Traits and adapters for document storage | No | It is the host interface | Stays until storage moves |
| [snapshot_indexes.rs](../crates/kasumi-query/src/snapshot_indexes.rs) | 167 | Snapshot-to-index binding | No | `Arc` sharing | Stays |
| [index_input.rs](../crates/kasumi-query/src/index_input.rs) | 265 | Checks strict row order and a SHA-256 proof of index input | No | SHA-256, callbacks | `Order::row` (61–84) with milestone 58 |
| [page.rs](../crates/kasumi-query/src/page.rs) | 240 | Row and byte budgets for result pages | No | Lengths come from serde | Budget state in milestone 56 |
| [cancellation.rs](../crates/kasumi-query/src/cancellation.rs) | 110 | Heap sort and partial sort with cancellation checks | No | Generic comparator closure | Milestone 56 |
| [workspace.rs](../crates/kasumi-query/src/workspace.rs), [allocation.rs](../crates/kasumi-query/src/allocation.rs) | 312 | Query memory ledger and its allocation adapters | No | Shared atomics, RAII | Stays as the host's memory policy |
| [search.rs](../crates/kasumi-query/src/search.rs) | 920 | Query parsing, term expansion, scoring | No | Tantivy, Lindera, Levenshtein automata, `f32` | Section 4 |
| [search/shards.rs](../crates/kasumi-query/src/search/shards.rs), [japanese.rs](../crates/kasumi-query/src/search/japanese.rs) | 492 | Tantivy directory and tokenizer adapters | No | External formats | Section 4 |
| [validation.rs](../crates/kasumi-query/src/validation.rs) | 454 | Schema and request validation | No | `jsonschema`, serde | JSON Schema in Makoto. Low value |
| [groups.rs](../crates/kasumi-query/src/groups.rs), [select.rs](../crates/kasumi-query/src/select.rs), [rank.rs](../crates/kasumi-query/src/rank.rs) | 332 | Group layout, projection, rank order | Rank comparator | JSON trees, borrowed keys | Group layout with milestone 56 |

The 29 packages contain about 3,230 lines of `.mkt`. Most entries are
scalar functions called from Rust loops. The remaining Rust is mostly
the loops.

### Storage crates

**[kasumi-kv](../crates/kasumi-kv/src)** (26,403 lines; depends only on
`libc`, `lz4_flex` and `sha2`) is a log-structured page store with a
copy-on-write directory.

| Module | Lines | Notes |
| --- | ---: | --- |
| [tables.rs](../crates/kasumi-kv/src/tables.rs) | 2,340 | Logical tables over the directory |
| [segment.rs](../crates/kasumi-kv/src/segment.rs) | 2,132 | Log records, CRC-32C, commit records, replay, torn-tail checks |
| [directory.rs](../crates/kasumi-kv/src/directory.rs) | 1,509 | 16 KiB page format, validation, search and iteration |
| [cache.rs](../crates/kasumi-kv/src/cache.rs) | 1,354 | Shared page cache |
| [core.rs](../crates/kasumi-kv/src/core.rs) | 1,345 | Commit pipeline |
| [retained.rs](../crates/kasumi-kv/src/retained.rs) | 1,256 | Retained snapshots |
| [disk_state.rs](../crates/kasumi-kv/src/disk_state.rs), [disk_compact.rs](../crates/kasumi-kv/src/disk_compact.rs), [disk_opening.rs](../crates/kasumi-kv/src/disk_opening.rs), [disk_reclaim.rs](../crates/kasumi-kv/src/disk_reclaim.rs), [disk_warm.rs](../crates/kasumi-kv/src/disk_warm.rs) | 3,581 | File ownership, compaction, recovery |
| [directory_update.rs](../crates/kasumi-kv/src/directory_update.rs), [directory_pack.rs](../crates/kasumi-kv/src/directory_pack.rs), [directory_batch.rs](../crates/kasumi-kv/src/directory_batch.rs) | 1,852 | Page edits, packing, batched leaf merge |
| [root.rs](../crates/kasumi-kv/src/root.rs) | 804 | Superblock slots and root selection |

It is Rust because it owns files, locks and memory leases. The page and
record codecs inside it need none of those.

**[kasumi-store](../crates/kasumi-store/src)** (47,811) adds encryption,
backup, tenancy and ordered trees. The portable part is the ordered
tree: [ordered_pages.rs](../crates/kasumi-store/src/ordered_pages.rs)
638, [editor.rs](../crates/kasumi-store/src/ordered_pages/editor.rs) 556
and [cursor.rs](../crates/kasumi-store/src/ordered_pages/cursor.rs) 411.
Primary records, structured rows and text rows are all persisted in it.
The rest depends on Tokio, `chacha20poly1305`, `hmac`, `reqwest`
and Unix file operations. The largest files are
[node_disk/file.rs](../crates/kasumi-store/src/node_disk/file.rs) 3,095,
[lib.rs](../crates/kasumi-store/src/lib.rs) 3,044 and
[segment_group.rs](../crates/kasumi-store/src/node_file/segment_group.rs)
1,822.

**[kasumi-frozen-run](../crates/kasumi-frozen-run/src)** (6,306) is an LSM
store for a separate Node.js binding. [prefix.rs](../crates/kasumi-frozen-run/src/prefix.rs)
(105) is pure. [read.rs](../crates/kasumi-frozen-run/src/read.rs) (589)
has block search. Both have a Makoto path since [milestone 63](#milestone-63-frozen-run-blocks). [live_wal.rs](../crates/kasumi-frozen-run/src/live_wal.rs)
(818) and [live_levels.rs](../crates/kasumi-frozen-run/src/live_levels.rs)
(783) mix codecs and merging with file I/O. LZ4 and Zstandard are external.

### Engine, replication and server

- **[kasumi-engine](../crates/kasumi-engine/src).** The synchronous
  state machine is [state.rs](../crates/kasumi-engine/src/state.rs)
  (4,500): `apply_command` 2984, `prepare_command_ordered` 3069,
  `apply_operation` 4249, `apply_mutations` 4606 and `audit_append_totals`
  5118. It works on JSON documents, `imbl` maps and `Arc` state.
  [service.rs](../crates/kasumi-engine/src/service.rs) (3,524) is async.
  [application_structured.rs](../crates/kasumi-engine/src/application_structured.rs)
  (1,423) contains a byte-level key codec.
  [snapshot_codec.rs](../crates/kasumi-engine/src/snapshot_codec.rs)
  (1,716) and [document_gc.rs](../crates/kasumi-engine/src/document_gc.rs)
  (1,158) are synchronous state machines. Most other modules cover
  recovery, key retention, target migration and audit.
- **[kasumi-raft](../crates/kasumi-raft/src).** Wraps a vendored
  OpenRaft 0.9.25. [storage.rs](../crates/kasumi-raft/src/storage.rs) is
  2,478 lines. [custody_state.rs](../crates/kasumi-raft/src/custody_state.rs)
  (215) is a small deterministic reducer over serde types.
- **[kasumi-server](../crates/kasumi-server/src).** Tonic, Axum, rmcp,
  rustls, JWT and Tokio. No substantial algorithm is separate from I/O.
- **[kasumi-types](../crates/kasumi-types/src).** Shared serde types.
  Makoto's `serde_json` library already models Kasumi's canonical JSON and
  exact JSON encodings. Its conformance records were not checked against
  this checkout.

## 2. Dependency order

### A query, from request to rows

```text
execute_in (lib.rs 863)
├─ plan_filter / plan_condition        structured.rs 1301–1406   JSON → Node tree, limits
├─ prepare / PreparedTest              structured.rs 1514–1673   typed operands
├─ indexed_candidate_ids_in            lib.rs 346–452            all-records path (milestone 52)
│   └─ candidates                      structured.rs 2119–2337   recursive And / Or / Not / Leaf
│       ├─ estimate, conjunct_order    1754–1919                 Makoto decisions
│       ├─ learned plan and candidates learned.rs 269, 346
│       ├─ stored_posting, stored_leaf 1924–2116                 Makoto decisions
│       ├─ FieldIndex::candidates      2630–2776                 range union
│       ├─ fallback_candidates         2345–2409                 primary order (milestone 52)
│       └─ complement                  2426–2450                 ordered difference
├─ Scan::evaluate per row              structured.rs 1645–1672   recursive, short-circuit
├─ order, or an ID-ordered page        lib.rs 1253–1371, 1099–1120
├─ collect_groups → Accumulator        lib.rs 1469–1763, 2124–2235
│   └─ rank_groups, finish_groups      lib.rs 1959–2059, 1767–1884
└─ PageWriter, select                  page.rs, select.rs        budgets, projection
```

Grouped counts with usable indexes skip most of this. They go through
[`group_counts::plan`](../crates/kasumi-query/src/group_counts.rs) (592),
then a joint table, posting intersection, run bins, classification or a
packed set, and finish in `top_counts` (1446) or `whole_lowest` (1393).
Seek queries go through
[`seek_in`](../crates/kasumi-query/src/seek.rs) (163) and full-text
queries through [`run_search`](../crates/kasumi-query/src/search.rs) (518).

### What this implies

1. **The ID set representation is the bottleneck.** Candidate
   construction, intersection, union, complement, order checks and
   posting deltas all loop over `OrdSet<Arc<str>>` or a callback that
   lends `&str`. A Makoto loop cannot iterate either. Until IDs arrive as
   flat pages, each milestone can move only one comparison at a time.
   That is why milestones 40–52 are decisions.
2. **Predicate evaluation and sorting depend on values, not ID sets.** Both
   can run on bytes from `FieldValue`, which already orders missing,
   null, boolean, number and string values with one byte comparison. The
   test `encoded_numeric_dictionary_preserves_exact_scalar_order` covers it.
3. **Every loop also checks cancellation, charges memory and fails in a
   fixed order.** A ported loop needs a page budget and a status
   return. The host checks cancellation between pages. That changes how
   often cancellation is observed and must be agreed per loop.
4. **Storage does not depend on the query engine.** Page codecs can move in
   parallel. They sit below `DocumentSource`, so they affect every query
   that misses a cache.
5. **Order above storage:** page codecs → ordered tree editing and KV
   directory → log and root codecs → engine key codecs and snapshot
   ordering → synchronous reducers → replication and server.

## 3. Roadmap after milestone 52

Rank reflects substantive computation moved against risk. Two lanes can
run at once because only one agent may edit kasumi-query at a time.

| Milestone | Unit | Rust replaced | Independent of structured.rs and lib.rs | Lane | Risk |
| --- | --- | ---: | --- | --- | --- |
| [53](#milestone-53-ordered-pages) | Ordered page decode (done); search, encoding and packing (open) | about 90 done, about 230 open | Yes (kasumi-store) | Storage | Low |
| [54](#milestone-54-learned-model) | Learned model fit, predict and plan | about 130 | Yes | Query | Low |
| [55](#milestone-55-kv-directory-pages) | KV directory page validation and search (done); batched leaf merge (open) | 73 compiled out, 160 open | Yes (kasumi-kv) | Storage | Medium |
| [56](#milestone-56-sort-top-k-and-page-cutoff) | Top-K over counts and order of groups (done); document sort and page cutoff (studied, stay in Rust) | about 580 | Count selection yes, document sort no (lib.rs) | Query | Medium |
| [57](#milestone-57-predicate-program) | Predicate program evaluator (done) | about 260 | No (structured.rs) | Query | Medium |
| [58](#milestone-58-sorted-id-pages) | Merge, intersection, difference and order checks over ID pages | about 520 | No (structured.rs, group_counts.rs) | Query | Medium to high |
| [59](#milestone-59-aggregation-fold) | Aggregation fold | about 180 | Kernel yes, wiring no | Query | Medium |
| [60](#milestone-60-structured-row-keys) | Row and tuple key codec | about 260 | Yes (kasumi-engine, ordered_tuple.rs) | Storage | Low to medium |
| [61](#milestone-61-joint-count-table) | Joint count table (done); the join by ID that builds it waits for milestone 58 | about 230 | Yes | Query | Low |
| [62](#milestone-62-seek-and-rank-windows) | Seek and rank windows | about 400 | Yes (seek files) | Query | Medium |
| [63](#milestone-63-frozen-run-blocks) | Frozen-run block codec and search (done) | about 230 | Yes (kasumi-frozen-run) | Storage | Low |
| [64](#milestone-64-log-and-root-records) | KV log records and root selection | about 540 | Yes (kasumi-kv) | Storage | High |

"Rust replaced" is the size of the ranges cited in each entry. Part of
each stays behind as host code. "Independent" means that the milestone
does not edit those two files.

Every storage milestone keeps the on-disk bytes identical. Gate each on
the [deployed-format fixtures](COMPATIBILITY.md#deployed-persisted-formats)
and existing crash-recovery tests before enabling its feature anywhere.

**Shared constraints.** These come from the gaps document, which read the
compiler but did not run it. Confirm each with a small package.

- These units write to slices, so they need the C export. Inline Rust
  covers scalars and `&[u8]` only. One C call per page or batch is
  cheap enough. One per row is not.
- Exported functions must accept any input. Return a status code instead
  of stating a precondition.
- Comparing byte ranges inside a buffer is slower than Rust's `memcmp`
  today. The analysis measured 20–31 ns against 3.2 ns for a 36-byte key
  with a 28-byte shared prefix. Units that mostly compare strings should wait
  for its extension 2 (range order) or show that they do not regress.
- A package that uses `i128`, tuples, `break` or subslices loses most
  release loop optimizations. Keep hot loops in 0.1 form.

### Milestone 53: ordered pages

**Status, 2026-12-23.** `Page::decode` is ported behind `makoto-pages`,
which is off by default. [Entry 53](makoto-port.md) of the plan and the
[measurements](../benchmarks/makoto-port/pages.md) have the results. The
rest of this section is the original survey, with line numbers from
before the change.

- **Done.** The header, entry lengths, tags, strict key order, counts,
  totals and offsets of one page. With the feature on, 89 lines of Rust
  are compiled out: the 77 of the structural pass and 12 of its integer
  readers. The package exports two functions, not one, so that Rust can
  reserve the offsets between them.
- **Open.** `child_index`, `lower_bound`, `upper_bound`, `check_bounds`,
  `encode_page`, `entry_aggregates`, `pack`, `balance` and `edit_leaf`,
  185 lines. The accessors `entry_range`, `key`, `payload`, `value` and
  `child`, 41 lines, only read slices and would follow the search.
- **Estimate.** The survey gave about 430 lines for the milestone. The
  functions it cites hold 241 nonblank, noncomment lines, or 292 with
  `edit_leaf`.
- **Next units.** `encode_page`, `pack` and `balance` compare no keys.
  Encoding needs an output buffer that Rust reserves. The compiler now
  emits `memcmp` for ranges of one buffer. The decoder uses it and
  measures 0.988–1.009× Rust in the shipping profile, or
  0.924–1.127× without the hash. A scratch `lower_bound` measured
  0.95–1.03× in cycles, in one exploratory run outside the store. One
  search takes 40–150 ns of a store read of about 480 µs, so port the
  searches as part of the tree descent or cursor and not alone.

- **Rust.** [ordered_pages.rs](../crates/kasumi-store/src/ordered_pages.rs):
  `Page::decode` 335–428, `entry_range` 448, `key` 460, `child_index` 494,
  `lower_bound` 508, `check_bounds` 524, `encode_page` 550,
  `entry_aggregates` 601, `pack` 634, `balance` 664.
  [cursor.rs](../crates/kasumi-store/src/ordered_pages/cursor.rs):
  `upper_bound` 470. Later, `edit_leaf`
  [editor.rs](../crates/kasumi-store/src/ordered_pages/editor.rs) 377.
- **Makoto owns.** One pass over a page of at most 32 KiB and 128 entries:
  header, entry lengths, tags, strict key order, overflow lengths, child
  counts, checked aggregates and the entry offset table. Then binary
  search by key, bounds against the parent, and split planning.
- **Boundary.** In: page `&[u8]`, tree ID bytes, expected level, count and
  logical bytes. Out: `&mut [u32]` of 128 offsets, entry count and a status
  that names the failed check. Search takes page, offsets and key and
  returns an index.
- **Stays in Rust.** SHA-256 check first, UUIDs, allocation, page cache,
  `anyhow` errors mapped from the status, and tree traversal.
- **Needs.** Loops that read a `&[u8]`, combine bytes into big-endian
  integers and compare two ranges. Existing packages already loop over
  byte slices. The word kernels receive integers loaded by Rust, so
  whether the compiler merges byte reads into one load is **uncertain**
  and matters for speed. (It does, for the nested form that the package
  uses.) kasumi-store had no Makoto build step. Milestone 53 added the C
  build and the feature gate.
- **Steps.** Port `decode` first. Its cost beyond the hash is one
  comparison of adjacent keys per entry. `lower_bound` and `child_index`
  are mostly key comparison, so port them after range order improves.
  Then add `encode_page`, `pack` and `balance`.
- **Verify.** Differential test on every page written by the existing
  tests, plus each single-byte change and truncation of representative
  pages. The status must match the first Rust failure in order. Lean: a decoded page
  has strictly increasing keys; offsets are in bounds and cover the page;
  `lower_bound` returns the first index not below the key; decode after
  `encode_page` returns the same entries.
- **Benchmarks.** Operation: decode leaf and branch pages, search. Prepared:
  point lookup and range scan through `TreeReader` with and without the
  page cache. End to end: query with a cold cache. SHA-256 over the page
  probably dominates decoding, so expect a small effect. Report decode
  without the digest separately.
- **Why first.** It is on the server's storage path, it moves a complete
  parser, and its data is already flat. It also starts the page library
  that milestones 55 and 63 reuse. The gaps document picked the same
  target independently.

### Milestone 54: learned model

- **Rust.** [learned.rs](../crates/kasumi-query/src/learned.rs): `domain`
  72–92, `Field::fit` 107–136, `Field::predict` 137–143, `Model::predict`
  293–313 and `Prediction::windows` 323–340. `Learner` caps and gates in
  `plan` 269–282.
- **Makoto owns.** The whole fit step: find the leaf, record an exception
  or widen, insert, and merge the cheapest neighbors at capacity.
  Also prediction over all four fields, window generation (main interval
  plus matching exceptions, deduplicated and sorted) and the choice of
  field. Seven scalar exports collapse into three.
- **Boundary.** Fixed state per field: 65 leaves as four `u32` arrays, 16
  exceptions as value and ID arrays, and two lengths. Query bounds as
  four intervals. Output: up to 17 ID windows as `&mut [u32]`.
- **Stays in Rust.** Field discovery, JSON numbers, ID parsing, and the
  document walk with its order and bounds checks (346 onward).
- **Follow-up.** The unwired [intersection package](../crates/kasumi-query/makoto/intersection)
  already computes multi-field windows with `windows::plan`. The current
  planner uses only the narrowest field. Wiring it is an algorithmic
  improvement as well as a port. Its contracts cover sizes and endpoints
  of single intervals, not full equality with the reference, so it needs
  a Lean proof or an exhaustive test first.
- **Needs.** Loops over fixed arrays passed as `&mut [u32]`.
- **Verify.** Existing model tests plus random insert sequences that
  compare the complete state after each step. Lean: every fitted pair is
  covered by its leaf or an exception; the windows for a predicate
  contain every fitted ID that satisfies it. This is the property that
  makes the learned scan safe.
- **Benchmarks.** Operation: fit per row, predict. Prepared: fit 100,000
  rows. Complete query and end-to-end cases already exist in the
  [learned-scan benchmark](../benchmarks/learned-scan/README.md).
- **Risk.** Low. It is an opt-in feature and the state is already flat.

### Milestone 55: KV directory pages

**Status, 2026-12-24.** Validation, entry search, child selection and rank
selection are ported behind `makoto-directory`, which is off by default.
[Entry 55](makoto-port.md) of the plan and the
[measurements](../benchmarks/makoto-port/kv-directory.md) have the results.
The rest of this section is the original survey, with line numbers from before
the change.

- **Done.** Full validation of a page after its digest, with the zero tail and
  the quartile offsets. The search for the last entry at or before a key, which
  selects a child as well. The comparison with the parent's keys, the n-th
  entry, the child with a rank and the sum of the child counts before one.
- **Rust that remains.** With the feature on, the 73 lines of the validator
  are compiled out. The Rust searches stay, because a search that finds the
  page damaged falls back to them for the error. No validated page leads
  there. The cursors and range walks still decode each entry in Rust.
- **Boundary.** Validation returns the four stored offsets in one `u64` and
  needs no summary buffer. Only `pick` writes through a pointer, one `u64`.
- **Open.** `merge_leaf_batch`, 160 lines, and packing and splitting.
  The complete database driver was not run with the feature.
- **Next units.** The iterators of a leaf decode an entry per record that they
  return. The merge compares keys of two sources and copies ranges, so it needs
  an output page from Rust.

- **Rust.** [directory.rs](../crates/kasumi-kv/src/directory.rs):
  `decode_key` 456, `DirectoryValue` codec 524–560, `PageInfo` 925–990,
  `page_entry` 1028, `validate_checked_page` 1066–1158, `Bounds::check`
  1310, `nth_entry` 1234, `get_in` 1806, `with_previous_leaf` 1890, `next`
  1933, `fresh_child` 1386. [directory_ordinal.rs](../crates/kasumi-kv/src/directory_ordinal.rs):
  rank and select. Batched leaf merge in
  [directory_batch.rs](../crates/kasumi-kv/src/directory_batch.rs)
  `merge_leaf_batch` 85 as a second step.
- **Makoto owns.** Full validation of a 16 KiB page, including the zero
  tail and quartile offsets, entry search from the quartile window, child
  selection, and rank selection by summing child counts.
- **Boundary.** In: page `&[u8]`, group ID, generation ceiling. Out: page
  summary in a small `&mut [u64]` and a status. Keys are table plus user
  key bytes, compared in place.
- **Stays in Rust.** SHA-256, page loads, leases, cache, `CoreError` and
  the traversal loop that loads child pages.
- **Needs.** Little-endian loads, slice comparison, `u64` checked sums.
- **Verify.** Corruption tests must return the same first error. Lean:
  accepted pages have strictly increasing keys; a search returns the
  same entry as a linear scan; the ordinal walk returns the entry with
  that rank.
- **Benchmarks.** Operation: validate, search. Prepared: point reads, range
  iteration. No benchmark in the tree calls kasumi-kv directly, so add
  one. Complete database: the embedded driver in kasumi-bench.
- **Risk.** Medium. This directory holds deployed data and is used by most
  of kasumi-store. Port validation first and search after range order, as
  in milestone 53.

### Milestone 56: sort, top-K and page cutoff

**Status, 2026-12-24.** Top-K over counts and the order of counted groups are
ported behind `makoto-topk`, which is off by default. Sorting documents by
encoded keys and the page end were studied and stay in Rust. [Entry
56](makoto-port.md) of the plan and the
[measurements](../benchmarks/makoto-port/topk.md) have the results. The rest of
this section is the original survey, with line numbers from before the change.

- **Done.** `whole_lowest` and `top_counts` for queries without a filter.
  `smallest` and `sort` in `rank_groups` when the first sort key is a count and
  the others follow the order of the group keys, up or down.
- **Rust that remains.** Filtered counts, sort keys other than a count and
  pages or counts too large for a 64-bit word use the Rust code. It is also the
  reference in the tests. Rust walks the dictionary and leaves out counts that
  cannot enter a full page.
- **Boundary.** One `u64` holds count, tie rank and slot. The three arrays of
  the survey are not needed. `offer` takes 32 groups and `drain` has a budget
  of 1,024 comparisons. Its state is three numbers, because a sift always
  finishes.
- **Cancellation.** A cancelled query ends with the same error, reservations
  and inserted groups as before, at most one batch later. The plan has the
  argument.
- **Document sort.** The sort takes 10–25% of a sorted query. A prototype with
  a byte arena was slower than Rust for 100 rows and for keys with a common
  prefix.
- **Page end.** The length of a row is known only after Rust has read and
  copied it. What remains is three additions and a comparison per row.
- **Next units.** `insert` copies each key of the page. The filtered counts are
  the joint counts of milestone 61.

- **Rust.** `order` [lib.rs](../crates/kasumi-query/src/lib.rs) 1253–1371,
  `rank_groups` 1959–2059, `sort` 73, `smallest` 95 and `sift` 123 in
  [cancellation.rs](../crates/kasumi-query/src/cancellation.rs),
  `top_counts` 1446 and `whole_lowest` 1393 in
  [group_counts.rs](../crates/kasumi-query/src/group_counts.rs), and the
  budget state of [`PageWriter`](../crates/kasumi-query/src/page.rs) 56–240.
- **Steps.** Start with top-K over counts. `whole_lowest` orders by count,
  a unique tie rank and key, so two integers decide it and no string is
  compared. Sorting documents by encoded keys comes second.
- **Makoto owns.** A stable heap order over sort keys, partial selection of
  the first *k* rows, tie-breaking by ID and the page end.
- **Boundary.** Sort keys as one byte arena, with descending fields stored
  complemented, plus `u32` offsets and a `&mut [u32]` permutation. For
  counts, `u64` count, tie rank and key offset arrays. A comparison budget
  per call replaces the per-comparison cancellation check.
- **Stays in Rust.** Encoding `FieldValue` keys, building JSON rows,
  serialized lengths (passed as `u64`).
- **Needs.** A resumable loop: heap size, sift position and phase in a
  small state array. Complemented bytes for descending keys must handle
  a shorter key that is a prefix of a longer one, so string keys need
  the escaped terminator from milestone 60.
- **Verify.** Compare against `slice::sort_by` with random keys and
  duplicates, and count comparisons. [HeapOrder.lean](../verification/lean/Kasumi/HeapOrder.lean)
  and [OrderedQueryApiDrain.lean](../verification/lean/Kasumi/OrderedQueryApiDrain.lean)
  already prove, for a model of the current heap sort, that it keeps every
  match and orders them.
  Reuse that argument for the port. New in Lean: partial selection equals
  the first *k* rows of the full sort, and a resumed run equals an
  uninterrupted one.
- **Benchmarks.** Operation: sort and top-K by size and key length. Complete
  query: sorted pages, ordered groups. Encoding cost must be included.
- **Risk.** Low for counts, medium for encoded keys. The gaps document
  expects string keys to be slow. Decide the cancellation granularity
  with the [query limits](query-language.md) in mind.

### Milestone 57: predicate program

**Status, 2026-12-24.** The flat program is ported behind `makoto-predicate`, which is
off by default. The [package](../crates/kasumi-query/makoto/predicate/README.md) has the
functions, the [report](../benchmarks/makoto-port/predicate-program.md) the measurements and
[entry 57](makoto-port.md) of the plan the proofs and tests.

- **Done.** `Scan::evaluate` and `PreparedTest::evaluate` in the three loops of
  `candidates`: scans without an index, single tests and narrow ranges. The Rust functions
  stay compiled as the reference.
- **Rust that remains.** Planning, reading fields, membership in an array, constants and
  numbers without a word, filters that only test presence or booleans, and the scan over a
  learned field in `fallback_candidates`.
- **Boundary.** `&[u64]` with seven words for each instruction, the texts in one buffer
  and one value for each call. `FieldValue` bytes were not needed: a number becomes a word
  inside the call. The step protocol names the next test, and the host reads its field.
- **No stack.** Jumps replace it, so the "Needs" below are void except for the forward
  jumps.
- **Encoding numbers.** It costs less than the `BigDecimal` that Rust builds, except where a
  field is absent (0.88×) or a number has more than 17 digits (0.97×).
- **Few documents.** A program is built only where the documents repay it. Without that
  rule a query over one document had 0.67×. With it, it has 1.00×.
- **Open.** One call for all tests of a field would gain 1.5× on such filters, and needs a
  decision about when the cancellation flag is read. Rust without copies is as fast as the
  port.

The survey before the port:

- **Rust.** [structured.rs](../crates/kasumi-query/src/structured.rs):
  `PreparedTest` 1514–1591, `Scan` 1603–1673 and the depth and node limits
  in `plan_condition` 1301–1406.
- **Makoto owns.** Evaluation of a flat program: comparison, presence,
  membership and range leaves, with jumps for short-circuit `and`, `or`
  and `not`. A plan has at most 256 nodes and depth 16, so the
  program and its stack have fixed bounds.
- **Boundary.** Program as `&[u32]` instructions, operands as `FieldValue`
  bytes with offsets. For each row, either all referenced fields as
  encoded bytes, or a step protocol that returns the next field needed.
  The step protocol avoids reading fields a short circuit would skip.
- **Stays in Rust.** Planning from JSON, field extraction, document reads.
- **Needs.** An explicit stack in a `&mut` array, loops with a bounded
  program counter and a termination argument (jumps only go forward).
- **Verify.** Generate random filters up to the limits and compare with
  the Rust evaluator on random documents, including missing and
  mistyped fields. Force full scans against indexed plans. Lean: the
  compiled program equals the recursive evaluation of the tree, and each
  run executes at most as many instructions as the program has.
- **Benchmarks.** Operation: one row by predicate shape. Prepared: scan
  10,000 rows. Complete query: unindexed filters, residual filters.
- **Risk.** Medium. Encoding numbers per row can cost more than direct
  comparison. Keep the direct path for single `i64` comparisons if so.

### Milestone 58: sorted ID pages

- **Rust.** `visit_intersection`
  [group_counts.rs](../crates/kasumi-query/src/group_counts.rs) 172–193 and
  `ordered_count` 1108–1146. In
  [structured.rs](../crates/kasumi-query/src/structured.rs): the ID
  loops of `candidates` 2132–2333, `FieldIndex::candidates` 2630–2776 and
  `complement` 2426–2450. `posting_changes`
  [structured_rows.rs](../crates/kasumi-query/src/structured_rows.rs)
  193–244, `ordered_union` [logical_ids.rs](../crates/kasumi-query/src/logical_ids.rs)
  191–209 and `Order::row` [index_input.rs](../crates/kasumi-query/src/index_input.rs)
  61–84.
- **Makoto owns.** Merge, intersection, difference, union and strict-order
  checks over two sorted pages, with candidate limits and rank cutoffs
  applied inside the loop. The milestone 40–52 decisions become internal
  calls, which removes the inline wrappers.
- **Boundary.** The host fills a page of up to 128 or 512 IDs: a byte arena
  and a `u32` offset array, or packed words when every ID is 16 bytes or
  shorter. The kernel returns the consumed position on both sides, the
  number written and a status (need left, need right, output full, order
  violation, limit reached). Outputs are indices into the input page, so
  the host clones an `Arc` only for survivors.
- **Alternative.** Dense `u32` ordinals per snapshot with sorted `&[u32]`
  postings. The [experimental packages](#the-unwired-packages) show that
  Makoto can express it. It needs a stable ordinal map maintained through updates.
  Do pages first because they need no index format change.
- **Stays in Rust.** Page filling from `imbl` iterators or storage pages,
  cancellation between pages, workspace charges, result sets.
- **Needs.** Two `&[u8]` arenas, two `&[u32]` offset slices and one
  `&mut [u32]` in one signature. The host must keep the output separate
  from the inputs. The gaps document rates this workload "expressible but
  slow" for string IDs and good for integers. IDs packed into 16 bytes
  avoid the slow comparison. Longer IDs need its extension 2.
- **Verify.** Run every query test with each plan forced through the
  existing `FORCE` override and compare against a full scan. Random
  pages with shared prefixes, empty IDs and page boundaries. Lean:
  the output equals set intersection, union or difference; strictly
  increasing input gives strictly increasing output; resuming at a page
  boundary equals one run over the whole input.
- **Benchmarks.** All four levels. Copying IDs into the arena is new work.
  The existing [posting and intersection cases](../benchmarks/makoto-port/README.md)
  show whether the loop recovers it. Stop if short lists regress and keep
  a Rust path for them.
- **Risk.** Medium to high, mostly performance. It ranks below
  milestones 56 and 57 for that reason, although it is the change that
  opens the rest of the query engine. Prototype the packed 16-byte form early.

### Milestone 59: aggregation fold

- **Rust.** [exact.rs](../crates/kasumi-query/src/exact.rs) `add` 138–174,
  `average` 180, `average_bytes` 209, and `Accumulator`
  [lib.rs](../crates/kasumi-query/src/lib.rs) 2124–2235.
- **Makoto owns.** Sum, count, minimum and maximum over a batch of values,
  including rescaling and overflow detection.
- **Boundary.** `&[i128]` coefficients (or two `u64` words each) and
  `&[i64]` exponents. The state holds the current coefficient, exponent
  and count. The kernel returns the first index it could not add, and
  the host continues that value with `BigDecimal`.
- **Stays in Rust.** Parsing JSON numbers, `BigDecimal` fallback, result
  formatting.
- **Needs.** `&[i128]` parameters, which the 0.2 C export supports. The
  current inline kernels already measure 1.41–1.63× Rust on 64-row
  groups, against 0.98–1.18× for the C export. A C fold could therefore
  lose speed. Wait for typed slices in inline Rust, or show that the
  batch form wins.
- **Verify.** Compare every prefix of random batches against one-at-a-time
  addition and `BigDecimal`. Lean: the exact scalar results extend to the
  fold; the reported index is the first overflow.
- **Benchmarks.** Exact grouped aggregates at every level. Existing
  `exact_*` cases provide the baseline.

### Milestone 60: structured row keys

- **Rust.** [application_structured.rs](../crates/kasumi-engine/src/application_structured.rs):
  `escape` 191, `field_prefix` 200, `push_value` 212, `value_len` 236,
  `successor` 265, `encode_row` 285, `ordered_unique_window` 1361.
  [ordered_tuple.rs](../crates/kasumi-query/src/ordered_tuple.rs): `check_window`
  49, `parts` 82, `range_bound` 110. The digit loop of
  `FieldValue::number` [field_postings.rs](../crates/kasumi-query/src/field_postings.rs) 46.
- **Makoto owns.** Encoding and scanning complete keys: escaping, field
  tags, length checks, prefix successor and range endpoints.
- **Boundary.** Input value bytes and tags, output `&mut [u8]`, returned
  length or status. Keys are at most 720 bytes in ordered tuples and
  1,024 in ordered pages.
- **Stays in Rust.** Extracting `BigDecimal` digits, SHA-256 for ranked
  ties, record access.
- **Verify.** Compare all lengths near each limit and every byte value.
  Lean: encoding is injective and preserves order; `successor` is the
  least key above the prefix; the scanner accepts exactly what the
  encoder writes. The tuple encoder has related proofs to extend.
- **Benchmarks.** Operation: encode and scan keys. Prepared: index rebuild.
  Complete query: compound and unique lookups.

### Milestone 61: joint count table

**Status, 2026-12-24.** The table is ported behind `makoto-joint`, which is off by
default. The [package](../crates/kasumi-query/makoto/joint/README.md) has the functions, the
[report](../benchmarks/makoto-port/joint-table.md) the measurements and
[entry 61](makoto-port.md) of the plan the proofs and tests.

- **Done.** Insertion and removal of rows, places of classes and their reuse, totals, rank order,
  the decision to build, the complement and the sums over rows and classes. The Rust
  table stays compiled as the reference.
- **Rust that remains.** Keys and the search for them, the mask of a filter, flag reads, the
  limits on candidates, the choice of the two fields and the join by ID (132–170 of the plan below).
- **Boundary.** One slice of nine words for each row, the eight counts and their total,
  instead of two slices. The eight totals of the classes and `u8` ranks are arrays. A mask of
  live rows was not needed, because rows lie in the order of their keys without gaps.
- **Order.** Makoto has no operation for trailing zeros. The port visits the highest row or class of a
  mask first and Rust the lowest. Sums and the number of flag reads are the same.

**Second independent check, 2026-12-25
([results](makoto-port-source-checks/joint-independent-2-OWN-RESULTS.md)).** It found no wrong
result, error or accounting difference in 55,052 queries, 159,835 cancelled runs, 10,296 refused
runs and 2,416 writes, and the complete `check.py` passed on its copy. The milestone is **not yet
checked**, because three items are open:

1. *Harness.* The figure for a change of a published table (1.001× in the report, 1.035× in the
   check's own runs) averages over three allocator paths of the Rust side. At equal paths the port
   is slower in all twelve `class`, `row` and `insert` cases, 0.857–0.989.
2. *Proof.* Lean proves single contracts with the right rank given. The rank that the binding
   passes, a whole change and the totals of a new table are tested, not proved.
3. *Test.* All 236 tests pass when both sides of the comparison are the Rust table. Only
   `joint_table.py` refuses that edit.

The rest of the shipping table reproduces: changes of an owned table 0.884× over 28 cases, all
below one; rows 1.088×; classes 1.085×; complete writes 0.988×. These runs were made on a loaded
machine, and the established profile is still queued. The fix list has twelve items.

The plan was:

- **Rust.** [joint_counts.rs](../crates/kasumi-query/src/joint_counts.rs):
  `should_build` 175, `update` 179, `change` 228, `bind_order` 298, `counts`
  321. The ID join 132–170 waits for milestone 58.
- **Makoto owns.** Row insertion and deletion, slot reuse, totals, rank
  order and the count fold with filter masks, including the complement.
- **Boundary.** `&mut [u64]` of 64 by 8 counts, `&mut [u64]` row totals, a
  live-row mask and `u8` ranks. Keys stay in Rust as slot numbers.
- **Verify.** Random update streams compared with a rebuild. Lean: each
  row total equals the sum of its cells after every change; a count for a
  set of filter values equals the sum over its classes.
- **Benchmarks.** Grouped counts over the table exist as
  `cutoff_query_joint_*`. Update cost per write needs a new case.
- **Risk.** Low. It adds no language requirement and has no Makoto today.

### Milestone 62: seek and rank windows

- **Rust.** [seek_ranked.rs](../crates/kasumi-query/src/seek_ranked.rs):
  `window` 23, `partition` 53, `Walk` 98–183.
  [seek.rs](../crates/kasumi-query/src/seek.rs): `NativeWalk` 662–724, bound
  handling 791–962 and the ordinary and wide merge 464–490.
- **Makoto owns.** Binary search as a step function (next rank to probe or
  final rank), page refill positions in both directions, choice of the
  stricter bound and the two-way merge.
- **Boundary.** `u64` ranks and flags, key pages as in milestone 58.
- **Verify.** Forward and backward pagination that visits each row once,
  with writes between pages. [SeekContinuation.lean](../verification/lean/Kasumi/SeekContinuation.lean)
  covers related claims for the Rust code.
- **Benchmarks.** Seek pages at each depth, ordered and ranked.

### Milestone 63: frozen-run blocks

**Status, 2026-12-24.** The block codec, the check of plain blocks, the key heads and
the search are ported behind `makoto-blocks`, which is off by default. The
[package](../crates/kasumi-frozen-run/makoto/README.md) has the functions, the
[report](../benchmarks/makoto-port/frozen-blocks.md) the measurements and
[entry 63](makoto-port.md) of the plan the proofs and tests.

- **Done.** `encode_into`, `decode_into`, `index_plain`, `build_heads`, `key_head`
  and `find`, each as one call per block. The Rust functions stay compiled as the
  reference and as the fallback for a status that no accepted block gives.
- **Rust that remains.** Files, hashes, LZ4 and Zstandard, the directory of a run,
  `ReadCache`, the write-ahead log and the merge of levels.
- **Boundary.** As planned. The binding also passes the first and last key, and
  reserves 2 bytes of offsets for each 6 bytes of rows before the call.
- **Copying within a slice.** The compiler of the port already handles it. The "Needs"
  below is therefore void.
- **Open.** Encoding and decoding are about 10% slower than Rust with the same
  16-byte moves. The cost is in repeated range tests and a bytewise loop behind the
  first difference of two keys.

The survey before the port:

- **Rust.** [prefix.rs](../crates/kasumi-frozen-run/src/prefix.rs)
  `encode_into` 24 and `decode_into` 48; block search in
  [read.rs](../crates/kasumi-frozen-run/src/read.rs): `key_head` 79,
  `build_heads` 106, `find` 119, `index_plain` 189.
- **Makoto owns.** Prefix compression both ways, row offsets, boundary
  checks and search with four-byte key heads.
- **Boundary.** `&[u8]` block, `&mut [u8]` rows up to 32 KiB, `&mut [u16]`
  offsets, status.
- **Needs.** Copying from an earlier part of the same output slice.
- **Verify.** Round trip, malformed blocks. Lean: decode inverts encode;
  accepted rows are strictly ordered.
- **Benchmarks.** The crate's `live-bench` and `cold-lookup` examples cover
  the complete store.
- **Role.** A low-risk pilot for `&mut [u8]` and `&mut [u16]` loops. It can
  be brought forward if milestone 53 meets a compiler problem. It has no
  server benefit.

### Milestone 64: log and root records

- **Rust.** [segment.rs](../crates/kasumi-kv/src/segment.rs): `record_header`
  480, `decode_record_header` 500, `encode_op` 555, `commit_record` 602,
  `decode_commit_body` 627, and the state checks in `replay_with_policy`
  1665. [root.rs](../crates/kasumi-kv/src/root.rs): `encode` 599,
  `decode_slot` 648, `select_root_images` 781, `is_successor` 1009.
- **Makoto owns.** Record framing, commit accounting, root slot selection
  after a crash and torn-tail classification.
- **Boundary.** Fixed-size headers as `&[u8]`, 4 KiB root slot images,
  replay state as a small `&mut [u64]`.
- **Needs.** CRC-32C. Pass the checksum in from Rust at first. The gaps
  document rates a hardware recognizer as a small extension.
- **Verify.** Existing crash-injection tests at each write boundary. Lean:
  the selected root is the newest valid one, and replay accepts exactly
  complete committed prefixes.
- **Risk.** High. An error here loses data, so do it after milestones 53
  and 55 have run with real workloads.

**After 64.** Snapshot record order in
[snapshot_codec.rs](../crates/kasumi-engine/src/snapshot_codec.rs)
(`precedes` 591), the [document GC](../crates/kasumi-engine/src/document_gc.rs)
state machine, [custody_state.rs](../crates/kasumi-raft/src/custody_state.rs)
`apply` 70, packed set building, and `apply_mutations` once documents have
a flat representation.

## 4. Hard boundaries

| Boundary | What Makoto has today | Assessment | Smallest useful extension |
| --- | --- | --- | --- |
| **Slices, structs and strings across the export** | Inline Rust for scalars, `&mut` scalars and `&[u8]`. C export for scalar slices, structs and enums. Results that own a `Vec` are specified but refused. Slices of slices have no spelling | Blocks inlining of any loop kernel. C calls are acceptable for whole loops. String lists must be copied into an arena | Typed and mutable slices in the inline emitter |
| **Byte-range comparison and copying** | Byte loops. `memcmp` only when a function compares two whole slices | About 1.5 to 24 times slower than native forms in the gaps document's C samples. Every key-ordered workload depends on it | Recognize order between two ranges, with one guard and `memcmp` |
| **Callbacks and resumption** | No exported closures or stored references. `fs`, `net`, `time` and `thread` effects cannot be exported | Kernels cannot read a page, check cancellation or charge memory mid-loop. Every long loop becomes a step function with explicit state | A checked pattern (or macro) for resumable state. A host callback that returns a scalar would remove most of them |
| **Persistent collections** | `Vec`, `HashMap` with fixed key types, `Box`, `Shared` | `imbl::OrdMap` and `OrdSet` hold every dictionary and ID set and share structure between snapshots | A persistent ordered map from byte keys to integers, with structural sharing |
| **Arbitrary-precision decimals** | `i128`, 256-bit integers in `std`, a pinned `num_bigint` library that is not checked out here | Comparison and grouping can use encoded bytes. Only large sums and averages need bigints | Bounded decimal add, compare and division over `&mut [u64]` limbs for 100 digits |
| **`f32` scoring** | Floating point is excluded from the [language profile][services]. Scores can be compared as integers | Tantivy computes BM25 in `f32`. Fixed-point scores would change results | IEEE binary32 add, multiply, divide and `ln` with one specified rounding, or keep scoring in Rust |
| **Text analysis** | Nothing equivalent to Tantivy, Lindera, FSTs or Unicode normalization was found | The index format and Japanese dictionary are external data. Reimplementing them is a project of its own | Unicode normalization tables first. Keep Tantivy |
| **File I/O and durability** | `fs` effects for open, positional read, write, sync (directories too), link, unlink and directory listing | `docs/services-host-additions.md` in the Makoto working tree lists rename as only a proposal and names no positional write. These effects cannot be exported, so a Makoto component cannot do I/O inside a Rust process | Positional write and rename, plus a Makoto executable that owns the store |
| **Encryption** | Pinned AEAD, HMAC and SHA-2 libraries, not checked out here; `aes_gcm` in the tree | Usable for hashing. Constant-time behavior is not claimed, so keep keys in Rust | SHA-256 and CRC-32C as verified kernels at hardware speed. The compiler recognizes SHA-256 compression |
| **Compression** | `flate2` only | LZ4 and Zstandard blocks are deployed formats | LZ4 block decoding, which is small and pure |
| **Async runtime and gRPC** | Tasks, a TLS server, HTTP/1 server, an HTTP/2 client core, a unary gRPC client | The server needs HTTP/2 and gRPC server roles, streaming and cancellation compatible with Tonic | An HTTP/2 server role, then unary gRPC server calls |
| **Consensus** | Nothing equivalent to OpenRaft | Reducers are portable. The protocol, log and membership are not | Keep OpenRaft and port the state machines it calls |

Practical order: typed inline slices, range comparison, a byte-string
module in `std`, then a persistent map. Each opens query-engine work already listed above. Floating point,
text analysis, gRPC and Raft can remain Rust for a long time without
blocking other milestones.

## 5. Contradictions, unfinished work and risks

### The unwired packages

[crates/kasumi-query/makoto](../crates/kasumi-query/makoto) has 38
directories, plus the learned model at its root. The [package
index](../crates/kasumi-query/makoto/README.md), `build.rs` and
[regenerate.py](../crates/kasumi-query/makoto/regenerate.py) cover 28
of them and the root package, 29 in all. The others are:

| Directory | `.mkt` lines | What it is |
| --- | ---: | --- |
| [intersection](../crates/kasumi-query/makoto/intersection) | 2,194 | Intersects predicted ID windows from up to four fields. Directly useful to milestone 54 |
| [partition](../crates/kasumi-query/makoto/partition) | 3,199 | Adaptive value ranges per 1,024-row block |
| [selector](../crates/kasumi-query/makoto/selector) | 3,395 | Chooses a scan executor from fitted latency models |
| [scatter](../crates/kasumi-query/makoto/scatter) | 4,177 | Prices memory locality of posting lists |
| [gate](../crates/kasumi-query/makoto/gate) | 5,253 | Decision tree for plan choice |
| [executor](../crates/kasumi-query/makoto/executor) | 5,373 | Direct choice among eight executors |
| [savings](../crates/kasumi-query/makoto/savings) | 5,949 | Work-saving accounting for the same choice |
| [ordering](../crates/kasumi-query/makoto/ordering) | 1,819 | Predicate order for the chosen executor |
| [residual_cost](../crates/kasumi-query/makoto/residual_cost) | 2,505 | Learned cost of residual checks |
| [independent](../crates/kasumi-query/makoto/independent) | 2,377 | Cost estimates that assume independent fields |
| [joint_cost](../crates/kasumi-query/makoto/joint_cost) | 2,477 | Cost estimates from a joint field summary |
| [slices](../crates/kasumi-query/makoto/slices) | 11,083 | Bit-sliced index that organizes itself from past queries |

They total about 49,800 lines, against about 3,230 in the wired packages.
They form a separate line of research on scans over resident snapshots of up to
100,000 rows of one to four `u32` fields. Results are in
[benchmarks/learned-scan](../benchmarks/learned-scan). Files there and in
`slices` changed on 2026-12-22, so the work is probably still active.

- No Rust source, Cargo manifest, script or CI workflow refers to them.
  Their READMEs state that the server and default planner are unchanged.
- `ordering` and `residual_cost` have no top-level `Kamotsu.toml`. Their
  setup commands assemble programs in a temporary directory.
- Contracts mostly bound sizes and return codes. Correctness is checked by
  audits against full scans, not by contracts or Lean.
- They show that Makoto already handles whole algorithms over flat
  buffers: index construction, multiway window merging, bitmap filling,
  binary search and model fitting. That is the evidence behind the
  roadmap's preference for whole loops.
- The dense `u32` ordinals they rely on do not exist in the server.

### Disagreements with existing documents

- [makoto-port.md](makoto-port.md) does not mention these twelve
  packages. [learned-scan.md](learned-scan.md) covers them except
  `residual_cost`, `independent` and `joint_cost`.
- The package README says "All 29 packages use regenerate.py". This
  is true of the 29 it lists, not of the directory.
- The plan's first learned-scan entry describes scalar interval decisions. The
  multi-field `intersection` planner exists but is not in the server.
- "What remains before a server rewrite" lists the durable store as one
  item. The page codecs in kasumi-kv, kasumi-store and kasumi-frozen-run
  need neither I/O nor encryption and can move now.
- The same table understates Makoto. The 0.2 profile has file and network
  effects, tasks, a gRPC client and crypto libraries. The missing piece
  is a server, plus export of those effects.

### Risks

- **Nothing is committed.** The port is about 210 uncommitted paths in a
  shared working tree. One accidental reset loses it.
- **CI does not exercise Makoto.** The two workflows and the scripts
  directory do not mention a Makoto or learned-scan feature. All checks
  so far were run by hand.
- **Both checkouts are moving.** The gaps document reports that the live
  Makoto tree did not compile during its survey. Regeneration depends on
  a frozen compiler built from a snapshot of that tree.
- **Production still runs Rust.** Every feature is opt-in and no default
  enables one. The compatibility and capacity results do not cover these
  builds.
- **Tests and production dispatch differently.** Under `cfg(test)` many
  `makoto-counts` call sites go through a runtime switch in the paired
  benchmark harness. Production builds call the kernel directly. The
  differential tests therefore check the kernels but not the exact
  production call sites. A release-mode integration test of
  kasumi-server with all features would close this.
- **Feature combinations.** Seven features give many combinations, and the
  documented commands test three: none, `makoto-counts` and all. The
  others may fail to compile unnoticed (**uncertain**, not built).
- **Platform.** Generated Rust asserts 64-bit `usize`, and each enabled
  package compiles C through `cc`. Only the tuple encoder and decimal
  limits use the C in production. The rest is compiled for tests.
- **Code is added, not removed.** Each kernel keeps its Rust
  reference under `any(test, not(feature))`. The Rust total does not fall
  until a feature becomes the default. Decide when that happens, or the
  port will add code indefinitely.
- **Deployed formats.** Any storage milestone can make existing data
  unreadable. Gate it on the [deployed-format
  fixtures](COMPATIBILITY.md#deployed-persisted-formats).

[services]: https://github.com/soramitsu/makoto/blob/5fbe2f91b2c91642776bc55b347a7254eb9a72b44c7c6b9532d33a2089fe2c5b/kotowari/09-services.md#1-language-profile
