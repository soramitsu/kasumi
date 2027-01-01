# Milestone 54: my own results, written before reading the claims

Source: frozen copy of the Kasumi working tree, 2026-12-23 16:34:02 to 16:39:42 JST, HEAD
157bed2a plus the uncommitted work. Manifest `manifest.sha256` (1650 files, sha256 fe9ee017...).
Compiler: m52/makoto-target/release, kamotsu cba3e9f9..., makotoc 346d3a4d....
Host load 150 to 390 for all runs.

## Regeneration and proofs

- Obligations: 3049 generated, 3049 accepted, all "axioms: none". By kind: 1463 spec_wf, 594
  precondition, 423 postcondition, 176 assert, 78 lemma, 71 bounds, 67 overflow, 66 example,
  44 termination, 33 invariant_entry, 33 invariant_preserved, 1 div_zero.
- Evidence cache off, private XDG cache: 3049 searches, 3049 replays, 0 cache hits.
- Examples: 33 (14 admits, 19 forbids). 33 pass in the interpreter, 33 agree natively.
- Release, independent verify (3049 replayed, artifact rebuilt byte for byte) and locked rebuild
  pass and give the same generation, Ofuda 07e926b8..., artifact 43b47460... (logs/release.log).
- `makotoc emit-c`: field.c and inline.rs identical to the tree (logs/controls.log).
- Negative controls in prepare_field: 38. Outcome: see the end of this file.
- Trust escapes in the three .mkt files (assume, axiom, trusted, partial, unsafe, extern): none.

## Tests (established profile, --release --locked --offline, --lib)

| Set | Passed | Failed | Ignored | Exit |
| --- | ---: | ---: | ---: | ---: |
| default | 218 | 0 | 4 | 0 |
| makoto-counts | 411 | 0 | 145 | 0 |
| learned-scan | 237 | 0 | 9 | 0 |
| makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts | 450 | 0 | 156 | 0 |

Clippy with -D warnings (--lib --tests --no-deps): exit 0 in the same four sets. cargo fmt --check:
exit 0. Nothing failed, so nothing was rerun.

## Stress (own test, not in the repository)

- Fields, 4 processes of 300 s: 972,473 streams, 90,270,562 fits, 16,739,569 predictions, 96,491,003
  window comparisons, no difference. After each fit the full state, action and price are compared.
- Plans, 2 processes of 300 s: 2,074,272 comparisons, 149,441 with a plan, no difference.
- ASan and UBSan over arbitrary states, lengths out of range included: 43,712,000 calls at -O3 and
  1,888,000 at -O0, clean.
- Sensitivity: 3 of 4 single comparison changes in field.c detected. The fourth (line 838) is
  equivalent: the two results differ only if every cost is u32::MAX, and then both return the same cut.

## Lean

- check.py: exit 0. 120 source checks, 9 binary entry points, 1247 classifier mutations, 305 jobs,
  14067 theorem declarations audited, kernel replay passed.
- Cold build of the four modules: 5 jobs, exit 0. All audited theorems: propext, Classical.choice,
  Quot.sound only. No sorry, admit, axiom, native_decide.
- learned_field.py as frozen: 76 rejected token changes.

## Source check, before and after

- mutants.py: 18 of 73 rejected before, 73 after. mutants2.py: 3 of 30 before, 30 after.

## Benchmarks, recomputed from the raw lines (not measured by me)

68 cases, 7 runs, 30 pairs in both profiles. `own-bench.txt` has every median. Shipping, CPU:

- Queries 1.001 to 1.137. Below 1 among the operations: windows_0 0.732, windows_1 0.765,
  predict_1_miss 0.860, predict_1_range 0.868, predict_2_point 0.927, merge_cost 0.970 (inline).
  That is six. The seven `_c` entries, which production does not call, are 0.302 to 0.674.
- Established, below 1: build_days 0.990, query_late 0.999, outlier 0.413, merge_cost 0.944,
  distance 0.999, seven `_c` entries 0.286 to 0.710.
- learned-load.txt: 28 runs, load 157 to 318, each with "test result: ok".

## Model size

1,268 bytes for a fresh one-field model and 1,264 for the copy after the replacement, printed by
`learned_bench::bench_learned_search` from the frozen copy. The README of learned-scan says 2,420 and 1,208.

## Negative controls (2026-12-23 17:55)

38 controls in the script. Controls 21 to 38 ran separately, four at a time, with the unchanged
`reject_mutation` of the frozen script: 18 of 18 rejected with the expected goal (logs/controls.log).
Controls 1 to 25 have passed in the complete `regenerate.py --field` run, which stops at the first
unexpected result and is still running (logs/regen.log). Together all 38 are rejected.

Added after reading the claims: the complete `regenerate.py --field` run ended at 18:27, exit 0, with 38
of 38 controls and both files byte for byte. `cargo check --release -p kasumi-server` with the full
feature list exits 0.
