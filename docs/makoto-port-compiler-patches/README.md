# Makoto compiler patches from the port

Copies of the compiler patches, their notes and the review scripts that
the [compiler notes](../makoto-port-compiler-notes.md) describe. The
originals were in a session scratch directory that a reboot can clear.

- `patches/INDEX.txt` lists every patch in order with its hash, status
  and base commit.
- `patches/soundness`, `patches/extra-reads` and `patches/skipped-faults`
  hold the four patches that are in the Makoto checkout as commit
  `6c100429` on `std-uint-and-bigint`. `patches/INDEX.txt` predates that
  commit and still calls them uncommitted.
- `patches/range-order` holds `0004` and `0005`. Both were applied to the
  Makoto working tree, uncommitted, on 2026-12-23 19:25 together with
  `review-0005/0005a-…patch` (tests only), after the qualification in
  `qualification-2388a218.txt` and the independent review in
  `review-0005/REVIEW.md`. `frozen-compiler-v3.txt` records the state
  and the frozen compiler built from it.
- `patches/tie-load` holds `0006` (an inline-Rust ordering entry that
  takes the second words through a closure evaluated only on a tie), its
  author's notes, and the Kasumi binding change that uses it (applied on
  2026-12-24 with `v6`). `review-0006` holds the independent review (ACCEPT WITH
  CHANGES), its acceptance script, mutants and measurements, and the
  tests-only companion `0006a`. `patches/clear-registers` holds `0007`,
  which leaves `#[clear_registers]` functions and their callers out of
  the inline-Rust file, with the findings and a reproducer. All three
  were applied to the Makoto working tree, uncommitted, on 2026-12-24
  00:51 on HEAD `1543acad`; `landing-1543acad.txt` records the state,
  the suites and the undo.
- `patches/request-prefix` holds `0008`, which lets the optimizer inline
  the key comparison of an emitted `prefix_X` entry (`#[inline]` instead
  of `#[inline(never)]`), with its author's notes and measurements.
  `review-0008` holds the independent review (ACCEPT WITH CHANGES), its
  acceptance script, mutants, measurements and the tests-only companion
  `0008a`. Both were applied to the Makoto working tree, uncommitted, on
  2026-12-24 12:19 on HEAD `1543acad`, on top of the three above;
  `landing-1543acad.txt` records the checks and the undo. Kasumi's
  generated files use it since the adoption of `v6`, and so does the
  binding for `0006`.
- The owner committed `0004`, `0005` and `0005a` on 2026-12-23 21:12 in
  `78e31657`. The frozen compiler `v3` predates the merge of
  `origin/master` that followed.
- **`frozen-compiler-v6.txt` is the compiler of record since
  2026-12-24.** It is `1543acad` with `0006`, `0006a`, `0007`, `0008` and
  `0008a`, and it regenerated all 36 Kasumi packages. The
  [compiler notes](../makoto-port-compiler-notes.md#compiler-v6) have the
  differences and the measurements. `frozen-compiler-v3.txt` was the
  compiler of record before. `v5` was a candidate and not adopted.
- `patches/early-mismatch` and `patches/early-mismatch-v2` are shelved.
  The first is unsound. Neither may be applied.
- `review` holds the reviewer's acceptance script, generators, harnesses
  and the two reproducers. `accept.sh TREE NAME [SEEDS]` runs all eight
  parts against a source tree.
- `adoption-RESULTS.txt` is the regeneration check of the Kasumi
  packages with all six patches.
- `candidate-compiler-SOURCE.txt` says how the candidate compiler was
  built.

Paths inside these files name the scratch directory
`/private/tmp/claude-501/s/487294313792/scratchpad`. If it is gone,
substitute this directory and rebuild the compilers from the patches.
