# Questions from the port coordinator, 2026-12-24

You are being consulted as a second engineer on a running project. The
owner told the coordinator to bring open questions to you. Answer from
the repositories; do not rely on this summary where a file says more.

## Ground rules for this consultation

- Read only. Do not modify, create or delete any file, and do not run
  builds, tests, benchmarks, `cargo`, `lake`, `kamotsu` or
  `regenerate.py`: the machine is shared and heavily loaded, and other
  agents are working in both trees. Reading files and read-only `git`,
  `grep`, `ls` are fine.
- Spend at most about 20 minutes. If a question needs a measurement that
  does not exist, say which one, instead of guessing.

## The project

Kasumi (this repository, a Rust database) is being ported piece by
piece to Makoto (`/Users/mtakemiya/dev/makoto`, a language with a C
backend, inline-Rust emission and a native proof checker). Each ported
kernel sits behind a Cargo feature that is off by default; the Rust code
stays as the reference. The owner's standing rules:

- Preserve APIs, persisted formats, results, error order, cancellation
  and resource accounting exactly.
- Compiler optimizations must be general and derived from checked
  program semantics; no special cases for Kasumi names or benchmark
  inputs; each needs regression, negative-recognition and differential
  tests, and an independent review before it is applied.
- No `sorry`, `admit`, new axioms, weakened contracts or disabled tests.
- Lead with the shipping profile (thin LTO, one codegen unit). Ratios are
  Rust time / Makoto time; above 1 means Makoto is faster.
- Not for you or the coordinator to decide: committing anything, turning
  a feature on by default, enabling `makoto-pages`.

State and history: `docs/makoto-port-handoff.md`, section "Round of
2026-12-23 16:30 (read this first)" (newest entries are at the top of
that section's later half; search for "State at" and "landed"). Plan:
`docs/makoto-port.md`. Remaining work: `docs/makoto-port-inventory.md`
(milestones 58–64). Reports: `benchmarks/makoto-port/*.md`. Independent
checks: `docs/makoto-port-source-checks/*-independent-OWN-RESULTS.md`.
Compiler patches and findings: `docs/makoto-port-compiler-patches/`.

A recurring result: where a port beats today's Rust, the gain comes from
a data layout or avoided work that Rust could adopt too; against Rust
improved the same way the port is level or slightly slower (milestones
55, 56, 57, 63). What Makoto adds there is the proof.

## Questions

For each: give a decision in one line, the reason in at most five
lines, any condition or risk, and the files you read for it. If you
disagree with the coordinator's leaning, say so plainly.

### 1. Late-load word binding: keep or go back?

Compiler patch 0006 emits a word comparison whose second word is loaded
only on a tie. Kasumi's binding was changed today to use it
(`crates/kasumi-query/src/group_counts/classify/words.rs`; undo patch
`benchmarks/makoto-port/compiler-v6-adoption-landed.patch` contains it
together with the compiler switch). Measured in shipping, 9–16 byte
words: lookup 0.89–0.96 → 1.00; classify 1.01–1.07 → 0.93–0.95; query
0.98–1.01 → 0.95–0.96. In the 0006 reviewer's three-way benchmark (old
binding time / late-load time): one standing selection 0.90–0.95, one
repeated random selection 1.01–1.02, 250 different selections 1.07–1.11.
Evidence: `benchmarks/makoto-port/compiler-v6-*`,
`docs/makoto-port-compiler-patches/review-0006/`,
`docs/makoto-port-compiler-patches/patches/tie-load/`.
Coordinator's leaning: keep it, because production sees a different
selection per query, which is closer to the 250-selection case; but
nobody has established that. Which benchmark is closer to the
production call path, and should the binding stay?

### 2. Index guards that the package's own proofs cover

The generated C keeps guards of the form `i < len ? i : i % len` (with a
`udiv`) on accesses that the package's proved contracts already bound.
Five instances so far, costing 2–17% in the kernels measured
(`docs/makoto-port-source-checks/topk-independent-OWN-RESULTS.md`,
`docs/makoto-port-compiler-patches/findings-milestone-57/`,
`findings-milestone-63/`, `findings-shipping-suite/DIAGNOSIS.md`).
Dropping them in proved release builds would make the C's memory safety
depend on the proofs and on the trusted translation described in the
Makoto `AGENTS.md`. Should the coordinator commission a compiler patch
for this at all? If yes, under what design (which builds, what the
certificate must establish, what stays guarded, how a reviewer could
reject an unsound version)? If no, is there a cheaper sound form (for
example a branch to a trap instead of the modulo, or hoisting the check
out of the loop) that should be tried first?

### 3. How exact must cancellation and accounting be?

Independent checks found results, errors and error order preserved, but:
(a) milestone 56 (`topk`): the number of cancellation-flag reads and the
longest delay between reads differ from Rust (the scan reads after up to
128 entries or 32 offers, the sort after up to 1,047 steps, and the
packing loop in `topk::rank` reads none until n words are built, 0.63 ms
at 2^20 entries); (b) milestone 57 (`predicate`): a program is built
before the first document without a flag read or a memory charge; after
today's fix it is built only when it repays, leaving at most 9–344 KB
uncharged at the default limit of 100,000 documents and an unmeasured
extra delay. The owner's rule says "exactly". Is outcome-and-order
equivalence enough for these two, or must the flag-read sequence, the
delay bound and the charge be made identical to Rust before the
milestones count as done? If they must, which is the least invasive
fix for each?

### 4. Ports that only match improved Rust

For milestones 55, 56, 57 and 63 the reports show safe Rust with the
same layout matching or beating the port. Should the next step for
these be (a) leave the port behind its feature and move on, (b) also
land the improved Rust as the new reference (which changes the Rust
side the port is compared against), or (c) something else? Note the
owner's goal: "rewrite Kasumi in Makoto, optimize the compiler until
generated code matches or exceeds Rust, and formally verify the result."

### 5. What to do next with limited budget

Milestone 61 (joint count table) is finishing. Remaining: 58 (sorted ID
pages, medium to high risk, opens the rest of the query engine), 59
(aggregation fold, the inventory warns a C fold may lose to the inline
kernels), 60 (structured row keys, touches kasumi-engine), 62 (seek and
rank windows, needs 58's pages), 64 (log and root records, held), a
second round for milestone 63 (encode is 0.66 for rows copying just over
64 bytes; index of a plain block 0.93–0.95), and the index-guard patch
of question 2. In what order, and which should not be done at all?

### 6. A debug-only test failure in kasumi-store

`ordered_pages::makoto_tests::lengths_and_tags_are_bounded_alike`
panics in debug builds: `key_len as u64 + value_len` overflows in
`entry_aggregates` (`crates/kasumi-store/src/ordered_pages.rs`, about
line 628; the expression is in committed Rust), called from the test
helper at `ordered_pages/makoto_tests.rs:25` on an entry with a hostile
overflow length. Release test runs pass. Is the right fix in the test
helper only, or should `entry_aggregates` itself use checked arithmetic
(is there any production path on which a decoded, unverified length can
reach it)?
