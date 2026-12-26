# shipdiag STATUS

Started 2026-12-23 16:32. Work dir: /private/tmp/claude-501/s/929253801893/scratchpad/shipdiag
Load at start: 121 124 156 (24 cores).

## Log
- 16:32 read RULES, learned.md, field.rs, reference.rs, steps.rs, paired_bench.rs, field.c, field.mkt
- toolchain: rust-toolchain pins 1.97.1; cc is Apple clang 21.0.0
- 16:35 built `micro/` (verbatim harness, field.rs, reference.rs, field.c, model.rs; same profile: thin LTO, 1 CGU, rustc 1.97.1, Apple clang 21). Five processes x 30 pairs: runs/micro1-*.log, load in runs/load.txt (load 122-154). Table: `./med.py micro1`.

## EARLY FINDING (final numbers 17:41; replaces all earlier versions)

Does the C call boundary explain the milestone 54 kernels in the shipping profile?

micro6: 5 parallel processes x 30 pairs, load 346-376, P-core pairs only, Rust ns / Makoto ns, all against the inlined Rust reference.

| case | campaign | C now | same Rust, never inlined | inline emission | best binding tried | call explains it? |
|---|---|---|---|---|---|---|
| predict_1_miss | 0.860 | 0.857 | 0.851 | 1.018 | 1.395 one-leaf path inline, else C | yes |
| predict_1_range | 0.868 | 0.839 | 0.634 | 1.052 | 1.373 same | yes |
| predict_2_point | 0.927 | 0.873 | 0.852 | 0.957 | 0.992 up to two leaves inline, else C | about two thirds; rest is the two-leaf path |
| windows_0 | 0.732 | 0.734 | 0.342 | 0.739 | 1.056 return before the call when empty | NO, inlining changes nothing; it is the binding |
| windows_1 | 0.765 | 0.765 | 0.468 | 0.812 | none above Rust | mostly NO; binding/iterator |
| merge_cost | 0.970 | already inline | - | - | - | NO; benchmark closure omits a saturation (1.000 against reference.rs) |

- Range queries, eligibility and word queries run no C at all.
- `word_query_overlap15`: campaign median mixes core types (P 1.05, E 0.90).
- `eligibility_query_mixed`: noise. 24 more processes of the same binary: 0.994 on P-cores.
- **Do NOT switch `field::predict` to inline Rust as a whole (added 17:57, micro8, 5 processes, load 361-437).** Inline emission wins only
  up to 8 leaves. With 12, 16 and 20 leaves it is 0.35-0.89 of Rust, where C is 1.28-3.15; with 64 leaves 1.7-3.1 against 5.7-10.4.
- A dispatch "inline up to 8 (or 16) leaves, else C" is fragile: a bound of 8 gives 0.49-0.73 at 3 leaves, a bound of 16 gives 0.35-0.70 at 12-16.
- Best binding for `predict`: at most two leaves inline, else C (micro6: 1_miss 1.047, 1_range 0.924, 2_point 0.992; worst case 3_range 0.847, C today 0.893).
- So these six kernels are not an argument for the typed-slice emitter extension. The gaps are 0.03-0.3 ns per `predict`, about 1 ns per `windows`, both called once per query (predict once per conjunct).
- Withdrawn: the first claim that inline emission does not help predict (it measured an out-of-line closure).
- micro3/micro4 (state pointer through the stack every iteration) and micro2 (loads hoisted) are superseded by micro6.

## Log, continued
- 16:50 core types: logical CPUs 0-3 and 12-15 are E-cores (ioreg cluster-type). bench-ship word_queries x3 at default policy: runs/core-default-*.log;
  one partial `taskpolicy -b` run (E-cores), stopped by me after 21 kernels: runs/core-background-1.log.
- 16:55 bin-micro-3: opaque state pointer, core type recorded per batch. micro2 stopped (superseded: LLVM hoisted state loads out of its loops).
- 16:57 private Kasumi copy k/kasumi (clone of m54c/kasumi-frozen) with DIAG_MODE swap control; `kbuild.sh mode` running.
- 17:20 cross-language LTO works only with Clang's `ccidx` target feature off (LLVM: "conflicting attributes"); feat.py isolates it.
- 17:28 k build restarted at normal priority (the first ran at nice 5 because zsh lowers background jobs).
- 17:31 live edit: `summarize.py --shipping [REGEX]`; outputs of three existing modes byte-identical.
- 17:39 micro6 (5 parallel processes, C build) and 17:45 xlto6 (same, cross-language LTO, default import limits): exit 0, 138 kernels each.
- 17:44-17:46 range query control, no rebuild: `patch.py` changes one selector immediate per closure in private copies of `bench-ship`
  (bin-range-same|makoto|rust|swap); `swap.sh 9` = 36 processes, all exit 0, load 411-417. Grouped range queries stay at 0.97 whichever
  implementation runs on either side => benchmark artifact, NOT Makoto code. First patch used selector 3 (CountDirection in the milestone 52
  tree); caught before any run and corrected to 2 (Counts), confirmed by `posting_only_counts` testing for 2 and 4.
- 17:46 `pad.sh 4` (32 processes, exit 0): environment padding of 0..112 bytes does not move the ratio => not stack alignment.
- `winner_active_miss` (0.722): both timing loops are the same instructions at two addresses => artifact as well.
- 17:49 micro7: 0 kernels (filter mismatch), discarded. 17:51-17:55 micro8 `fdispatch`: 5 parallel processes, exit 0, 120 kernels each, load 361-437.
- 17:49 recount from raw files: 4150 cases, 678 < 0.90 shipping, 715 established; 625 `_c_`, 596 of them also low in established.
- 17:59 `wordlab/` (imbl =7.0.2, same IDs, ShortId comparison and generated inline.rs): 15 processes, exit 0, load 392-396. Eager tail 0.880-0.926,
  tail on a tie 1.001-1.017, Rust against itself 1.000-1.006. Confirms the cause of the word_lookup shortfall.
- 18:0x private Kasumi build stopped by me (own task) after about 1:40 CPU minutes in 33 minutes; it never finished. Its uses were replaced by
  patch.py (range queries), wordlab (words) and micro6/micro8 (learned). NOT DONE: the tie-only tail in a complete query.
- Live edits: benchmarks/makoto-port/summarize.py (`--shipping [REGEX]`), README.md (section "Shipping profile"), shipping-diagnosis.md (new, = DIAGNOSIS.md).
- Own target directories deleted. Kept: sources, bin-*, runs/ (raw logs; loads in runs/load.txt), asm/, k/kasumi.

## DONE
