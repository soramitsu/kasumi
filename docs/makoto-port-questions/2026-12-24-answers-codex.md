I reviewed both working trees and the recorded measurements. No files were changed and no builds, tests or benchmarks were run. All performance recommendations below use the shipping profile.

## 1. Late-load word binding

**Keep the binding provisionally. Keep compiler patch 0006 independently.**

I agree with the coordinator’s decision, but the assumption about production selection frequency is unestablished.  
All three complete-query benchmarks exercise the resident classifier. Production walks ordered candidate sets and can also obtain postings from storage. The isolated lookup benchmark is less representative.  
Importantly, the patch author also measured **25 different contiguous selections**. Old time / late time was 1.036–1.049, and 1.001 for mixed widths. This supports keeping it without assuming random selections.  
**Condition:** Retain the standing regression cases. Measure a shipping engine replay with realistic selection reuse, ID clustering and posting sources before claiming a production improvement.

*Files read:* [Query execution](crates/kasumi-query/src/lib.rs#L1040), [planner](crates/kasumi-query/src/group_counts.rs#L653), [classifier](crates/kasumi-query/src/group_counts/classify.rs#L437), [binding](crates/kasumi-query/src/group_counts/classify/words.rs#L56), [fixtures](crates/kasumi-query/src/group_counts/classify/word_queries.rs#L108), [engine](crates/kasumi-engine/src/document_source.rs#L590), [review](docs/makoto-port-compiler-patches/review-0006/REVIEW.md#L134), [author’s measurements](docs/makoto-port-compiler-patches/patches/tie-load/NOTES.txt#L70), [v6 table](benchmarks/makoto-port/compiler-v6-shipping-table.txt#L189).

## 2. Index guards covered by proofs

**Decline proof-only guard removal. Commission a general, guarded release-C optimization instead.**

Makoto explicitly requires defined C behavior even outside proved conditions. Its specification prescribes modulo reduction and empty-slice scratch storage. A trap would also change that behavior.  
Extend the existing range and cursor analyses. For example, `at < count && count <= len / k` establishes every access through `k*at + k−1` for positive `k`, without wrapping.  
Require the checked Core analysis to establish the exact slice, index, arithmetic, dominating path and stable extent for every optimized site. Preserve the original loop on guard failure and checked-build fault identity and order.  
**Reject** speculative reads, dependence on unchecked foreign preconditions, or assumptions that aliasing cannot invalidate. The `MaybeUninit` buffers in top-K especially need initialization guarantees.  
Require independent review, regression and negative-recognition tests, and differential tests including empty, short, wrapping and overlapping inputs. Measure complete workloads before adoption.

*Files read:* Makoto [AGENTS.md](../makoto/AGENTS.md), [definedness requirement](../makoto/kotowari/05-toolchain.md#L2094), [release semantics](../makoto/kotowari/05-toolchain.md#L2295), [proof trust boundary](../makoto/kotowari/A3-native-linear.md#L698), [emitter](../makoto/crates/makoto-cgen/src/emit.rs#L1559), [cursor analysis](../makoto/crates/makoto-cgen/src/cursor_bounds.rs), [existing differential tests](../makoto/crates/makoto-cgen/src/emission_tests/cursor_bounds.rs#L397). Kasumi [compiler findings](docs/makoto-port-compiler-notes.md#L338), [record reproducer](docs/makoto-port-compiler-patches/findings-milestone-57/README.md), [shipping diagnosis](docs/makoto-port-compiler-patches/findings-shipping-suite/DIAGNOSIS.md#L123).

## 3. Cancellation and accounting

**Keep 56 and 57 classified as experimental until they preserve the reference checkpoints and accounting, or the owner explicitly relaxes that requirement.**

Require identical logical polling points, no worse bound on work between polls, and identical reservation, refusal and release behavior. Identical elapsed microseconds are neither specified nor reproducible. The inventory explicitly requires agreement on changed polling frequency.  
**56:** Restore per-entry and per-position checks, respecting the different stop/check ordering of the two scans. Establish packability before polling to avoid double checks on fallback. Use `cancellation::smallest` over packed words until the kernel can resume at individual comparison boundaries. A drain budget of one still permits multiple steps.  
**57:** Preserve the existing evaluation checks. Construct the program only where its complete allocation, including growth overlap, fits provably within existing admission and its preparation fits the cancellation bound. Otherwise retain the existing evaluator. Adding a feature-only reservation or poll changes observable behavior.  
**Correction:** 344 KB is a measured example, not an upper bound. At 100,000 rows, 255 lists of 256 distinct short texts pass the price rule and request **536,520 bytes** of program capacity alone, calculated from the source.  
The added preparation delay for qualifying large filters remains unmeasured. Measure the preparation interval directly, alongside production-build cancellation and refusal traces.

*Files read:* [Inventory](docs/makoto-port-inventory.md#L210), [cancellation](crates/kasumi-query/src/cancellation.rs#L72), [ranking](crates/kasumi-query/src/topk.rs#L103), [scan](crates/kasumi-query/src/group_counts/topk.rs#L205), [drain examples](crates/kasumi-query/makoto/topk/src/topk.spec.mkt#L170), [workspace](crates/kasumi-query/src/workspace.rs#L49), [predicate allocation](crates/kasumi-query/src/structured/predicate.rs#L172), [price rule](crates/kasumi-query/src/structured/predicate.rs#L399), [prepared admission](crates/kasumi-query/src/structured.rs#L1682), [top-K check](docs/makoto-port-source-checks/topk-independent-OWN-RESULTS.md#L41), [predicate check](docs/makoto-port-source-checks/predicate-independent-OWN-RESULTS.md#L12), [post-fix measurements](benchmarks/makoto-port/predicate-program.md#L287).

## 4. Ports matching improved Rust

**Choose (c). Keep the original reference and maintain a second, competitive Rust benchmark baseline.**

Report both comparisons permanently. The original establishes compatibility and migration benefit. The optimized version measures generated-code competitiveness.  
There is an important correction to the premise. The improved Rust experiments for **55 and 57 both contain `unsafe` UTF-8 conversions**. The careful directory version also passes 701 of 702 tests. Neither is ready to replace the reference.  
Milestone 55 still achieves 1.33× validation against careful Rust. For 56, 57 and 63, the competitive comparisons are approximately 0.994, 0.985 and 0.950 respectively. Record those remaining performance gaps honestly.  
**Condition:** Consider individual Rust improvements separately when their production benefit justifies qualification. Preserve independent differential oracles and proof correspondence. The rewrite goal makes wholesale optimization of the retained Rust implementation a poor use of this budget.

*Files read:* [Directory check](docs/makoto-port-source-checks/directory-independent-OWN-RESULTS.md#L80), [directory trial source](docs/makoto-port-source-checks/directory-independent-improve.py#L23), [top-K comparison](docs/makoto-port-source-checks/topk-independent-OWN-RESULTS.md#L95), [predicate comparison](benchmarks/makoto-port/predicate-program.md#L244), [predicate trial source](benchmarks/makoto-port/predicate-improved.rs#L132), [block comparison](benchmarks/makoto-port/frozen-blocks.md#L267), [port plan](docs/makoto-port.md).

## 5. Remaining budget

**Finish and independently check 61 first. Then prioritize correctness, 58, guarded compiler work, 62, 60 and targeted 63 work, in that order.**

I disagree with scheduling a full second round of 63 ahead of 58. The frozen-run crate has no server benefit, and complete-store gains remain indistinguishable from controls.

| Priority | Work | Decision gate |
|---|---|---|
| 0 | Finish 61, fix the debug fixture, resolve 56/57 | The handoff records only about eight budget points remaining. Start no additional large milestone in this window. |
| 1 | 58, sorted ID pages | Prototype packed IDs of up to 16 bytes. Include filling, copying, cancellation and admission in timings. Preserve Rust for losing shapes. |
| 2 | Guarded compiler optimization | Target reusable patterns demonstrated by 58 and existing reproducers. Require measurable shipping improvement. |
| 3 | 62, seek and rank | Proceed once 58 establishes a usable page interface and resumable execution. |
| 4 | 60, structured keys | Advance sooner if 58 stalls. Require byte-identical fixtures, boundary and ordering proofs, and engine-level comparisons. |
| 5 | 63, targeted follow-up | Add the missing 65–100-byte cases and a production-wiring test. Pursue further optimization only with evidence of broader benefit. |

**Defer 59** until typed inline slices exist or a small batch prototype beats the existing inline implementation including preparation. The mixed-scale sum has a separate, identified branch problem worth studying.  
**Keep 64 held** until 53 and 55 have real-workload qualification and crash-recovery evidence. Do not undertake blanket proof-based guard removal.

*Files read:* [Handoff and budget](docs/makoto-port-handoff.md#L1026), [roadmap](docs/makoto-port-inventory.md#L541), [inline-slice experiments](docs/makoto-port-compiler-notes.md#L210), [intersection](crates/kasumi-query/src/group_counts.rs#L174), [logical ID pages](crates/kasumi-query/src/logical_ids.rs), [ranked seek](crates/kasumi-query/src/seek_ranked.rs), [structured keys](crates/kasumi-engine/src/application_structured.rs#L191), [aggregation diagnosis](docs/makoto-port-compiler-patches/findings-shipping-suite/DIAGNOSIS.md#L81), [block measurements](benchmarks/makoto-port/frozen-blocks.md#L295).

## 6. Debug-only ordered-page failure

**Fix the malformed-page test fixture only. Leave `entry_aggregates` unchanged.**

The coordinator’s conclusion is correct, with one qualification. The editor also copies existing encoded entries during edits and sibling merges. Both sources pass through `Editor::load` and `Page::decode` first.  
Both structural decoders reject overflow lengths above 32 MiB. Newly encoded values have the same bound, and keys are bounded by 1,024 bytes. I found no production path supplying an unverified leaf length to this addition.  
Construct the hostile page with `encode_page` and a synthetic `PageRef` directly, or mutate the length of a valid fixture before decoding. Preserve the `u64::MAX` case and its truncation/error-order assertions.  
**Condition:** Update the test-body and whole-file pins in `page_decode.py`. Separately review the unchecked accumulation of child totals in the editor and builder. That is a distinct arithmetic question.

*Files read:* [Failing fixture](crates/kasumi-store/src/ordered_pages/makoto_tests.rs#L370), [aggregate helper](crates/kasumi-store/src/ordered_pages.rs#L620), [Rust validation](crates/kasumi-store/src/ordered_pages.rs#L400), [Makoto validation](crates/kasumi-store/makoto/pages/src/page.mkt#L318), [builder](crates/kasumi-store/src/ordered_pages/builder.rs#L47), [editor](crates/kasumi-store/src/ordered_pages/editor.rs#L377), [editor loading](crates/kasumi-store/src/ordered_pages/editor.rs#L563), [source-check pins](verification/lean/scripts/page_decode.py#L1197).

These are technical recommendations only. Committing, changing feature defaults and enabling `makoto-pages` remain owner decisions.