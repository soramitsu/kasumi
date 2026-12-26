**56 can satisfy the rule, subject to two implementation details. 57 still needs evidence on the longest interval between checks. Use 1 GiB/64 for the pages decision and retain zero/8 as a regression test.**

This is a read-only review of the design against the live reference. I also recomputed statistics from the saved shipping measurements. No files changed, builds or benchmarks run.

## 1. Cancellation and accounting

### Milestone 56

I found no unavoidable difference, but there is a counterexample to one reading of [DESIGN.md:24–28](target/makoto-port/qfix/DESIGN.md#L24).

- **Update `closed` whenever `left` changes**, even if the heap does not. Adapt [topk/tests.rs:205–218](crates/kasumi-query/src/group_counts/topk/tests.rs#L205) to 2,100 matches, 34 twos, then **2,032**, then ones, ascending limit 2. The 35th posting loses but consumes the remaining matches. Rust checks entry 36, then stops. Updating only on heap changes can produce corruption there. Keep the existing 3,000 case for corruption at entry 35. [group_counts.rs:1493–1546](crates/kasumi-query/src/group_counts.rs#L1493).
- **Preserve the asymmetric stops.** With limit 1, descending `[2,1]` checks both entries, ascending `[1,2]` checks only the first. Descending `[5,1,1,4]` with 11 matches checks all four because skipped postings do not consume matches. [Frontier:1189](crates/kasumi-query/src/group_counts.rs#L1189), [lowest:1428–1456](crates/kasumi-query/src/group_counts.rs#L1428).
- **Check the allocation layout.** If the existing two-vector page survives, 33 slots cost 1,152 bytes under the per-allocation rounding policy, against 1,088 admitted for the reference. One packed vector fits. [Page:58–86](crates/kasumi-query/src/group_counts/topk.rs#L58), [allocation.rs:22–39](crates/kasumi-query/src/allocation.rs#L22).
- **Check the end of ranking.** A large full sort must avoid an unchecked linear unpack pass like [topk.rs:199–204](crates/kasumi-query/src/topk.rs#L199). Rust goes from the final sort check through truncation and scratch release to checked emission. Decode positions during emission if necessary. [lib.rs:2069–2073](crates/kasumi-query/src/lib.rs#L2069), [lib.rs:1813–1814](crates/kasumi-query/src/lib.rs#L1813).

### Milestone 57

**Moving construction isolates its cost but does not establish the bound.** Every successful build adds work to the corresponding inter-document interval. Under yesterday's maximum-gap interpretation, these are my priority tests, all with cheap resident documents.

| Filter | Documents | Reason |
|---|---:|---|
| 256 distinct unindexed `eq:null` fields | 269 | Extremely cheap Rust preparation |
| 255 numeric equalities or two-sided ranges, 17-digit constants | 100,000 | Conversion cost |
| Nine sorted lists of 256 distinct 17-digit numbers | 100,000 | Largest number of full numeric lists admitted by price |
| 255 lists of 256 short texts | 100,000 | Allocation, copying and text-limit fallback |

Also test a wide `or` containing many `{}` alternatives and two real leaves. The planner counts the `or` once, while preparation and program construction traverse its alternatives. [structured.rs:1317–1338](crates/kasumi-query/src/structured.rs#L1317), [predicate.rs:274–303](crates/kasumi-query/src/structured/predicate.rs#L274), [price:399–449](crates/kasumi-query/src/structured/predicate.rs#L399).

I predict the cheap-filter and numeric cases are the strongest candidates for exceeding preparation time. The new conversion has no measurements available in the design. Measure the **complete interval** between actual flag reads, including tally, failed construction, insertion and iterator work, with both matching and nonmatching first rows. Compare thread CPU and retired instructions against the same reference input. `with_live` itself checks after the loan. [document_source.rs:487–537](crates/kasumi-query/src/document_source.rs#L487).

**Accounting:** Reusing demonstrably unused admission is acceptable. Actual heap peak can rise while the logical ledger remains identical. Require separately rounded vector allocations, simultaneous ownership and proof that remaining scratch suffices. The 4,096-byte decimal allowance is explicitly provisional, so one-at-a-time evaluation alone does not establish spare capacity. [workspace.rs:1–16,49–74](crates/kasumi-query/src/workspace.rs#L49), [structured.rs:1671–1728](crates/kasumi-query/src/structured.rs#L1671), [scalar.rs:228–232](crates/kasumi-query/src/scalar.rs#L228).

**Feature-off reference:** Freeze today's off build and compare old-off → new-off → new-on. Require identical field reads, loans, flag reads, cancellation/error precedence and every ledger operation, including releases below the previous peak. Preserve `contains` checks per element. Show `after_row` compiles away off-feature and `holds` introduces no extra work or allocation. The proposed fault trace alone cannot observe every ledger operation. [structured.rs:1539–1585](crates/kasumi-query/src/structured.rs#L1539), [workspace.rs:49–74](crates/kasumi-query/src/workspace.rs#L49).

## 2. Page-cache configuration

**Deliberate fixture policy, apparently inherited by the benchmark.** The benchmark selected `fixture_config` in `503e9a2df`, before the uncached fixture policy in `93d2c6b3a`. I found no evidence of a deliberate worst-case benchmark choice. [test_utils.rs:110–116](crates/kasumi-store/src/test_utils.rs#L110), [node_disk.rs:1318–1329](crates/kasumi-store/src/node_disk.rs#L1318).

- **Primary evidence:** generated-node 1 GiB/64, current shipping decoder, cold and warm runs.
- **Regression gate:** zero/8, plus zero/64 to separate descriptor limits. Require alternating quiet runs and matched stress runs, retaining failures, first storage errors, write tails, synchronization and decoder times, and recovery outcomes. The earlier workload used an older decoder. [pages.md:124–155](benchmarks/makoto-port/pages.md#L124).

**The write path** is `Database::mutate` → `submit_input_observed` → proposal → local Raft append/apply → `apply_ordinary` → `publish_inner` → `prepare_publication_writes` → `prepare_primary` → `application_primary::prepare_publication_at` → `edit` → `edit_tree_staged_batches` → `edit_root` → `edit_node` → `Editor::load` → `Page::decode`.

[Deadline:2576,2829](crates/kasumi-engine/src/service.rs#L2576), [publication:186](crates/kasumi-engine/src/ordered_command.rs#L186), [primary:413–444](crates/kasumi-engine/src/accepted_apply.rs#L413), [edit:823](crates/kasumi-engine/src/application_primary.rs#L823), [load:563–586](crates/kasumi-store/src/ordered_pages/editor.rs#L563).

The editor decodes even on a native KV hit. Only the offsets parser switches with the feature. The missed deadlines remain unexplained. [ordered_pages.rs:342–357](crates/kasumi-store/src/ordered_pages.rs#L342).

## 3. Paired timings under load

My ranking by expected improvement in trustworthy CPU ratios:

1. **Control code placement and order.** Check swapped loop layouts and report AB and BA separately. Sub-nanosecond cases account for 326 of 481 failures. Keep Rust controls separate because interleaving them trains the predictor for Rust. [Harness findings](benchmarks/makoto-port/harness-full-v6.md#L173), [paired_bench.rs:417–443](crates/kasumi-query/src/paired_bench.rs#L417).
2. **Require adequate P-core coverage for measurements and controls together.** Eliminate the all-core fallback. I counted 65 cases with fewer than three processes meeting both existing minima, including **40 marked reliable**. Repeat those cases or mark unresolved. [Analyzer:80–98](benchmarks/makoto-port/harness-full-v6-analyze.py#L80).
3. **Preserve independent processes across time.** Add pairs where coverage is deficient. Keep seven processes and report process-level uncertainty.
4. **Use counters diagnostically.** They are already collected. Of 314 P-core CPU-spread failures, **302 also failed the equivalent cycle-spread test**. Instructions help distinguish changed work from changed execution cost. [paired_bench.rs:379–394,461–477](crates/kasumi-query/src/paired_bench.rs#L379).
5. **Shorten only long batches experimentally.** Compare equal total work at half and current batch lengths. The median Rust batch is already about 55 µs.

**Do not reject individual pairs by adjacent controls.** That introduces selection bias and asymmetric warming.

**No universal 3% cutoff.** Report loaded observations with their uncertainty. Withhold directional claims where control, layout or process variation can explain the effect. Reserve small deployment gains and deadline conclusions for isolated confirmation.

**Concurrent builds:** No additional blanket invalidation. Record their overlap and compare campaigns with zero versus three own builds under comparable external load. Repeat any systematically asymmetric exposure. The six-feature shipping campaign actually had one or two concurrent builds, and its logs lack per-test timestamps. [Run record:37–40](benchmarks/makoto-port/harness-full-v6.md#L37), [limitations:257–264](benchmarks/makoto-port/harness-full-v6.md#L257).