# Fix round for milestones 56 and 57, the pages workload, and measuring on a loaded machine

Asked by the coordinator of the Kasumi → Makoto port on 25 December 2026, 09:20. Please do not edit anything. Your earlier
answers are in `docs/makoto-port-questions/2026-12-24-answers-codex.md`; question 3 there set the approach for the first
question here. Short answers with file and line references help most. Where you predict a result, say what test would
show it.

## 1. Does the fix round's design keep cancellation and accounting exact?

The rule: with a feature on, a library build must read the cancellation flag at the same logical positions as a build
without it, leave no longer stretch of work between two reads, and make identical reservations, refusals and releases,
in the same order with the same errors.

The implementer's design is `target/makoto-port/qfix/DESIGN.md` (complete; nothing is landed yet). The reference code
is the live tree: `crates/kasumi-query/src/group_counts/topk.rs`, `crates/kasumi-query/src/structured.rs` and
`crates/kasumi-query/src/structured/predicate.rs`. The implementer's working copy is not readable from your sandbox, so
please judge the design against the reference.

- Milestone 56: the dictionary scan goes back to a Rust loop that calls inline Makoto decisions (`enters`, `closed`,
  `packable`), with no generated C kernel and no batches. The order of groups keeps `cancellation::smallest` over packed
  words. Is there a position in the reference (`top_counts_with`, `whole_lowest_with`, `rank_groups`) where this design
  must read the flag, reserve, refuse or release differently from the reference? Name the input that shows it.
- Milestone 57: the first document is evaluated in Rust, and `after_row` builds the program once between document 1 and
  document 2, in memory that `prepared_bytes` already reserved and that Rust never uses. Which inputs make that build a
  longer stretch without a read of the flag than anything the reference does for the same filter? Is "allocate inside an
  existing reservation that the reference leaves unused" identical accounting in your reading, or does it change peak
  memory in a way the reference's admission was written to prevent?
- The fix edits Rust that a feature-off build also compiles (`PreparedTest::evaluate` is split into `evaluate` and
  `holds`, and `after_row()` is added). What must be shown so that the feature-off build is still the reference?

## 2. Which page-cache configuration should the `makoto-pages` decision rest on?

`crates/kasumi-bench/src/main.rs:231` opens storage with `NodeDisk::fixture_config`, which takes
`CacheConfig { byte_limit: 0 }` and 8 cached files from `crates/kasumi-store/src/test_utils.rs:112`. A generated node
uses `NodeStorageConfig::new(1 << 30, 64)` (`crates/kasumi-server/src/persistent_disk.rs:139`). One smoke test, not a
result: a grouped count with postings from storage retired about 15.0 million instructions per query without the cache
and about 2.3 million with 1 GiB. The earlier database workload (5 of 16 runs with missed 10-second write deadlines
with `makoto-pages`, 1 of 14 without) ran with the zero-byte cache.

- Is the zero-byte cache in `kasumi-bench` intended (a worst case for storage), or an oversight?
- For the owner's decision on enabling `makoto-pages`, which configuration is the evidence, and what would you require
  from the other one?
- With the cache at zero, which path makes a page decode sit inside a write's deadline at all? Name the functions.

## 3. Paired timings on a machine that is never quiet

Other projects hold the 1-minute load of this 24-core machine (16 performance cores) at 200–450 for many hours. Our
method: release builds, alternating order, four warm-up pairs, thirty measured pairs, seven processes, median of paired
ratios of thread CPU time, a Rust-against-Rust control per case, samples on efficiency cores dropped
(`measure` in `crates/kasumi-query/src/paired_bench.rs`). In tonight's whole-suite run, 481 of 3,470 cases outside the
C export failed our reliability rule (control outside 0.98–1.02, or processes more than 5% apart);
`benchmarks/makoto-port/harness-full-v6.md` has the tables.

- Which changes to the method would make the ratios trustworthy under this load, without changing what is measured?
  Please rank them by expected effect: for example retired instructions and cycles from the performance counters beside
  CPU time, shorter alternation, more pairs with fewer processes, a stricter core filter, or rejecting pairs by the
  control measured next to them.
- Is there a result we should refuse to report from a loaded run however it is processed (for example a ratio within
  3% of 1.00)?
- Up to three of our own builds run beside a campaign since other load dominates. Does that invalidate anything that a
  quiet rerun would not also have to repeat?
