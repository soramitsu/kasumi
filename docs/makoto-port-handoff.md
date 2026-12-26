# Makoto port: progress and handoff

This file records the working state of the [Makoto port](makoto-port.md)
so that work can resume after an interruption. The porting plan remains
the authoritative description of what is implemented. Update this file
when a phase starts or finishes.

Last updated: 2026-12-24.

## Round of 2026-12-24 20:20 (read this first)

A new coordinator session took over at 20:15 on 2026-12-24 with the
owner's brief of that evening (order of work 1–10: confirm, measure while
quiet, close the verification gaps, fix cancellation in 56 and 57, the two
diagnosed fixes, milestone 58, the guarded compiler optimization, 62, 60
and a 63 follow-up, 59 and 64 only on evidence, then the final suite and
report). Everything below this section is the earlier rounds' record.

**REBOOT at 21:45 on 2026-12-24 (read this before anything below).**
The machine restarted (`last reboot`; the load had been 130–230 with
other sessions' builds; the cause is not known to the coordinator).
`/private/tmp` was emptied. Lost: this round's scratch (`R`) with every
agent's private copy, builds and `STATUS.md`; the earlier round's scratch
(`OLD` = `/private/tmp/claude-501/s/929253801893/scratchpad`, so every
`OLD/...` path named below no longer exists), including the frozen
compiler binaries `v3`, `v5`, `v6`, the tested Makoto tree `landing3/src`
and the full-suite scratch. Not lost: both live trees (Kasumi `157bed2a`
with its uncommitted work; the five compiler patches still uncommitted in
Makoto), everything agents had written into the Kasumi tree, and the
agents' transcripts. Nothing was half-landed: no file under `crates/` or
`verification/` changed after 20:36; the only new files were the four
`docs/makoto-port-source-checks/joint-independent-2-*`.

What the coordinator did at 23:25–23:45:

- **Durable directory** `D` = `/Users/mtakemiya/dev/kasumi/target/makoto-port`
  (ignored by git, survives a reboot): `RULES.md` (rewritten again),
  `WRITERS.md`, `COMPILER-OF-RECORD.txt`, `bin/heavy.sh` (campaigns alone;
  at most three builds of this round at once, file `BUILD-SLOTS`; load
  gate; log `heavy.log`), `compilers/`, and `D/<agent>/` with each
  agent's `STATUS.md` and checkpoint patches (`wip-*.patch`), written
  after every step. Scratch `R` =
  `/private/tmp/claude-501/s/755064709818/scratchpad` now holds only
  copies, builds and locks. Do not run git with paths inside `D`.
- **`v6` rebuilt and verified (coordinator, 00:45 on 2026-12-25).**
  `D/compilers/v6/{kamotsu,makotoc}`, from `git archive 1543acad` + the
  five patches, 23:28–23:40. Build fingerprint
  `sha256:f02bcff8…0a998ac3`, equal to the record; file hashes now
  `ee1e48a8…c554cc` and `6c4a720c…dd59a5` (they depend on the build
  path). `regenerate.py --request` and `--words` on a copy of the live
  tree: exit 0, all four generated files byte for byte. The other 34
  packages were not regenerated with the rebuilt binary by the
  coordinator. Use it with `PATH=D/compilers/v6:$PATH`.
  `frozen-compiler-v6.txt` has the rebuild section;
  `D/COMPILER-OF-RECORD.txt` says VERIFIED.
- **Build limit.** `D/BUILD-SLOTS` is 8 since 00:35 (3 was too few:
  three release builds held the slots for an hour at load 250 from other
  sessions). Pure Python runs are outside the lock. Memory was never
  short (69% free, no swap), so the cause of the reboot is still unknown.
- **Makoto HEAD is `2ff575db`** (= `48cecfbf` + one commit to
  `kamotsu`'s `learn` command, `main.rs`, `prove.rs`; the other session's
  uncommitted `learn` edits are now committed). `git status` there shows
  only this project's ten paths.
- **All seven agents were resumed at 23:40** from their transcripts with
  the same briefs (table below), told to redo their private copies from
  the live tree and to checkpoint into `D/<name>`. If this session ends,
  restart each from `D/<name>/STATUS.md` and its `wip-*.patch`.
- Usage 18% at 23:25 (all models; reset 13:00 on 2026-12-25). About 14
  points went in the 73 minutes the seven agents ran before the reboot.

**Hardening round 4, step 1, landed 01:09 on 2026-12-25 (the agent's
report; the coordinator's checks marked).** Undo: `git apply -R
docs/makoto-port-source-checks/hardening-4-landed.patch` (sha256
`8200d839…e0713203`, 7 files: `makoto_package.py`, `joint_table.py`,
`page_decode.py`, `verification/lean/README.md`, `HARDENING.md`,
`hardening_3_mutants.py`, new `hardening_4_mutants.py`; no crate file).
The measuring code is now pinned: `measure` in
`crates/kasumi-query/src/paired_bench.rs`, the files that call `compare`,
`execute_in` up to the grouped queries, and the joint table's callers. A
change to any of them stops every package check until its digest is
updated; `HARDENING.md` has the table "Digests that a later change must
update".

- Coordinator's own checks, 01:15–02:27 at load 260–500
  (`R/coord/verify-harden4.sh`): the hash matches and the patch reverses
  on the live tree; on a copy of the live tree, timing `[&control,
  &rust]` is refused by `joint_table.py`, `group_topk.py` and
  `page_decode.py`, a ratio scaled by 1.1 by `joint_table.py` and
  `predicate_program.py`, and 3 measured pairs instead of 30 by
  `joint_table.py`; all seven `--check` self-tests exit 0 on the
  unmodified live tree. Not checked by the coordinator: the harnesses of
  kasumi-kv, kasumi-store and kasumi-frozen-run, and the agent's own
  round 4 edit list.
- Still to come from the agent: the lists of milestones 55, 56, 57 and
  63, crate tests of the edits that stay accepted, a second landing that
  completes the results in `HARDENING.md`, and the complete `check.py` on
  the live tree.
- The agent reported one slip: its comparison of the live crates with its
  frozen copy failed on a shell error and the landing ran anyway; it
  reran the comparison afterwards (no report of a difference yet).

**Hardening round 4, step 2, landed about 04:05 (the agent's report; the
coordinator's checks marked).** One undo patch now covers steps 1 and 2:
`docs/makoto-port-source-checks/hardening-4-landed.patch`, sha256
`0486a544…208de62f38` (it replaces `8200d839…`), same seven files, no
crate file. Two more gaps closed in `makoto_package.py`: a
`#![cfg(not(test))]` at the top of `lib.rs`, and a `[[test]]` table that
runs a test file without its tests.

- Coordinator's own checks, 04:12–05:12 at load 330–360
  (`R/coord/verify-harden4b.sh`): the hash matches and the patch reverses
  on the live tree; on a copy, `#![cfg(not(test))]` in `lib.rs` is
  refused for kasumi-store (`page_decode.py`) and kasumi-kv
  (`directory_page.py`), a `[[test]]` table with `test = false` is
  refused for both, timing `[&control, &rust]` is still refused; all
  seven `--check` self-tests exit 0 on the unmodified live tree.
- Agent's numbers, refused hostile edits before and after round 4 (step
  1): top-K 107 → 109 of 130, predicate 91 → 91 of 110, blocks 126 → 126
  of 155, directory 97 → 98 of 108. On the live tree after step 2 it ran
  the seven self-tests and 114 other source checks: all pass.
- Open: the complete `check.py` on the live tree is queued as
  `live-check-first` (log `D/harden4/live-check-first.log`); the fix
  round must not land while it runs; it runs again after the fix round.
  Crate and Lean runs of the edits that stay accepted are unfinished.

**Complete `check.py` on the LIVE tree: passed, 05:28–06:52 on
2026-12-25 (order of work 3d; the hardening agent's run, the log read by
the coordinator).** Exit 0 after 4,995 s at load about 300, on the state
after hardening step 2 and before the fix round: 9 Cargo entry points,
125 source checks (the five that start Cargo or rustc included), 1,247
classifier mutations rejected, Lean build of 335 jobs from an empty build
directory, axiom audit of 17,519 theorem declarations, kernel replay. Log
`D/harden4/live-check-first.log` (ends "Rust source checks, Lean proofs,
axiom audit, and kernel replay passed." and "check.py exit 0"; the
`rc=1` in `heavy.log` is the wrapper's before/after diff, which found
other agents' new result files and nothing under `crates/` or
`verification/`). It runs again after the fix round lands.

**Whole suite on `v6` output, shipping profile, six features: interim
table at 06:20 (the agent's numbers; the coordinator read the report, did
not recompute it).** `benchmarks/makoto-port/harness-full-v6.md`. Measured
under load 191–370 from other sessions with one or two of our builds
beside it. Outside the C export, 3,470 cases: geometric mean 1.035,
median 1.000, 2,983 within 0.98–1.02, 67 below 0.95, 293 above 1.05;
tests ending in `queries` 1.007 (954 cases, none below 0.95). 481 of the
3,470 are marked unreliable (control outside 0.98–1.02 or processes more
than 5% apart); 65 reliable cases are below 0.98. Lowest reliable:
`first_unequal` 0.619, `fresh_old_32_*` 0.658–0.659, `learned_windows_1`
0.738, `field_fixed` 0.743, `request_plan_*` 0.875. Established profile
and the ten-feature configuration: not run yet.

**Allowance ran out at about 08:45 on 2026-12-25; resumed 09:12.** Five
agents stopped with "weekly limit" (the hardening agent, the fix round,
the milestone 61 checker, the replay and the index-guard author); the
pages workload and full-suite agents were waiting on their own runs. The
builds and campaigns they had started kept running through
`D/bin/heavy.sh`. At 09:09 the meter read 4% of the window (70% at
06:54), the live tree was unchanged (315 paths, nothing under `crates/`
or `verification/` since 04:10), disk 295 GiB free, load 200–220. The
owner said "keep going"; the five were resumed from their transcripts
with the state of their runs from `D/heavy.log`. Third build slot beside
campaigns since 07:05 (`D/BUILDS-WITH-CAMPAIGN` = 3); builds start in
order of arrival since 05:45.

**Started at 09:20–09:25 on 2026-12-25.** (1) Milestone 58 prototype
agent `proto58`: packed 16-byte ID pages, private copy only, lands
nothing; compares today's Rust, the best safe Rust with the same layout
and the Makoto kernel, with filling, copying, cancellation and admission
inside the timings; durable state `D/proto58`; report to come as
`benchmarks/makoto-port/sorted-id-pages-prototype.md`. (2) A Codex round,
`docs/makoto-port-questions/2026-12-25-fix-round-questions.md`: whether
the fix round's design (`D/qfix/DESIGN.md`) keeps cancellation and
accounting exact, which page-cache configuration the `makoto-pages`
decision should rest on (`kasumi-bench` runs with a zero-byte cache, a
node with 1 GiB), and how to make paired timings trustworthy on a loaded
machine. The answer goes to the agents concerned; treat it as a
prediction until tested.

**Codex's answer of 10:00 on 2026-12-25**
(`docs/makoto-port-questions/2026-12-25-fix-round-answer.md`;
predictions until tested; passed to the agents named).

- Fix round (to `qfix`): 56 can satisfy the rule subject to details —
  `closed` must be updated whenever `left` changes (counterexample: 2,100
  matches, 34 twos, then 2,032, then ones, ascending limit 2), the
  asymmetric stops of the two scans, the allocation layout (two vectors
  of 33 slots cost 1,152 bytes against 1,088 admitted), no unchecked
  unpack pass after the final sort check. 57 still needs the complete
  interval between flag reads measured on four priority filters and a
  wide `or`; reusing unused admission is acceptable if the vectors are
  rounded separately and the remaining scratch is shown to suffice (the
  4,096-byte decimal allowance is provisional). Feature-off: compare
  old-off → new-off → new-on on every ledger operation; the fault trace
  alone cannot see them all. The independent checker must repeat these.
- Pages (to `pagesdb`): the decision rests on the node configuration,
  1 GiB and 64 files, cold and warm; zero/8 is a regression gate, zero/64
  separates the descriptor limit. The earlier 5-of-16 result used an
  older decoder. The editor decodes even on a native KV hit and only the
  offsets parser switches with the feature, so the missed deadlines
  remain unexplained.
- Loaded timings (to all measuring agents): the analyzer's fallback to
  all cores marks about 40 cases reliable that have fewer than three
  processes with enough performance-core samples (65 such cases in all):
  remove it. Add instructions and cycles; report swapped layouts for
  sub-nanosecond cases (326 of the 481 failures); do not reject pairs by
  adjacent controls; no universal cutoff; small effects need an isolated
  confirmation.

**Full suite, six features, shipping: final for this run and reproduced
by the coordinator at 09:40** (`summarize.py --harness-full-v6` exit 0,
same rows; own pass over the per-case file gives the All row: 4,204
cases, 0.922, 0.261–13.856). Lowest reliable: `first_unequal` 0.619,
`fresh_old_*` 0.658–0.77, `learned_windows_1` 0.738, `field_fixed` 0.743.
**Corrected at 10:20, reproduced by the coordinator at 10:25:** Codex's
count held, so 71 cases with too few performance-core samples are now
"unresolved" and belong to no mean. Outside the C export: 3,405 cases,
geometric mean 1.032, median 1.000 (first version 3,470, 1.035);
`queries` 946 cases, 1.005; all 4,133, 0.919. Below 0.98 outside the C
export: 97 (65 reliable). The agent's reading of the 97: Makoto executes
more instructions in 42 (`fresh_old_*` 24, `winner_*`, `first_unequal`,
`field_fixed`, `window_*`), layout can explain 26, control or process
variation 27, less work but slower 2. This run supports no claim about a
difference under about 2%. New command: `summarize.py --harness-full-v6
verdicts shipping`.
Campaigns take the lock in order of arrival since 09:29.

**Hardening round 4, step 3, landed about 10:30 (documentation only; the
agent's report, the patch checked by the coordinator).** `HARDENING.md`
is complete; no script or crate file changed. The undo patch for steps 1
to 3 is still `hardening-4-landed.patch`, now sha256
`9de3c761…87f9b293b9`; it reverses on the live tree, and no file under
`crates/` or `verification/lean` has changed since 04:10. The agent's
runs on a private copy: every edit the source checks still accept, and
that could do harm, is stopped by something else — crate tests of
kasumi-query (milestone 57: size check off by one, four reservation
changes, the number text; milestone 56: one group as the default limit
fails 38 tests), `lake build` or the axiom audit (milestone 63), Cargo
through `admission_mir.py` (lock file). **`check.py` does not run the
crate tests**, so those edits of milestones 56 and 57 pass `check.py`
alone: the gate for a landing is `check.py` AND the crate tests, and the
final report must say so. Review of the fix round's tree of 07:53:
nothing newly accepted; one change asked for (naming the four price
constants).

**Whole suite, TEN features, shipping: measured 10:02–13:32 on
2026-12-25 (the agent's run; reproduced by the coordinator at 13:45 with
`summarize.py --harness-full-v6` and an own pass over
`harness-full-v6-cases-all-shipping.txt`).** Load 151–503 from other
sessions (median 270), two or three of our builds beside it. 4,942
cases, 4,886 resolved. Outside the C export: 4,154 cases, geometric mean
1.067, median 1.000; `queries` 979 cases, 1.008; below 0.98: 230 (178
reliable); 0.98–1.00: 1,030. On the cases both runs share the mean is
1.032 with six and with ten features. New tests: top-K (56) 1.717 over
259 cases, predicate (57) 1.101 over 148 (both experimental, measured
again after the fix), joint (61) 0.999 over 317 with 109 below 0.98;
`joint_updates` 0.949 over 112 cases, 67 below 0.98, lowest
`joint_update_batch_32x7_class_to_new` 0.764 (1,730 instructions against
1,265). Open: `window_control_short` and `window_endpoints_short` take
376 and 377 ns instead of 207 and 203 with the same instruction count
when ten features are compiled in (placement suspected, not examined).
Corrected split of the 97 low six-feature cases: 33 mostly more work, 11
mostly more time per instruction, 26 layout, 27 control or process
variation. Established profile: six features queued (`a-est`, last of 18
campaigns at 13:35); ten features dropped until the final run.

**Milestone 61, independent check, interim at 11:52 (the checker's
numbers, shipping, loaded).** Every change of an owned table is below 1
against today's Rust: 28 of 28 cases, 0.884; 0.944 against safe Rust
with the same layout. The published-table group is level (0.997) once
both tables lie at six places in memory; the harness as it stands shows
1.035 because today's Rust has two speeds from process to process. It
froze scripts and shipping results by hash and is now reading the
implementer's report (coordinator's decision); established campaigns are
evaluated later with the frozen scripts.

**Allowance.** The weekly window renewed at 13:00 on 2026-12-25 (next
2027-01-01 13:00 JST). At 13:45 it already read 16% for all models (7%
Fable): all sessions of this account together use 20–30 points an hour
(82 points between 09:09 and 11:58). The owner was asked at 13:50
whether to keep all eight agents running at that rate.

**State at 15:50 on 2026-12-25, written in case the allowance cuts
everything off (expected near 17:30; then nothing runs until 2027-01-01
13:00 JST).** The account read 51% for all models at 15:20, 35 points
above 13:45. Nothing has landed since hardening step 3; the live tree is
as checked at 10:40 (315 changed paths, HEAD 157bed2a, undo patch
`hardening-4-landed.patch` 9de3c761…f9b293b9). Queued builds and
campaigns are operating-system processes and keep running without the
agents; twelve builds and twenty campaigns were waiting at 15:45
(`R/locks/wait.*` and `cq.*`, order of arrival, label inside each file;
`D/heavy.log` records every start and end). Builds beside a campaign:
six since 15:22 (`D/BUILDS-WITH-CAMPAIGN`).

At 15:57 the meter read 53% and at 16:42 it read 86% (it moves in
jumps), so the cut-off is expected between 17:00 and 17:30. The brief for the independent checker of the
fix round is ready in `D/coordinator/brief-qcheck.md`.

To resume: read `D/coordinator/NOTES.md`, then each agent's
`D/<name>/STATUS.md`, then continue every agent with SendMessage to its
id (table in NOTES.md), telling it which of its jobs ended while it was
away (from `D/heavy.log`). If `D/qfix/LANDING-IN-PROGRESS` exists, a
landing was interrupted: the file names the patch and the undo command;
check the live tree against it before anything else.

Where each piece stood at 15:50:

- *Fix round for 56/57 (qfix, the critical path).* Not landed. Its
  three builds started at 15:22 after 5.6 hours in line; seven shipping
  campaigns wait behind three others. Its own results so far are smoke
  results only (identical traces over 40 queries / 11,793 runs in old-off,
  new-off, new-on). After it lands: my own check on the live tree, crate
  tests and complete `check.py` (harden4 runs the second live check),
  then an independent checker that gets Codex's section 1 as checklist
  and not qfix's conclusions.
- *Pages workload (pagesdb), interim, loaded; totals checked by me from
  the raw logs.* With the workload's 0-byte cache, shipping profile:
  missed deadlines 0 of 16 with Makoto, 1 of 16 with Rust (load 229–375).
  Under 64 synchronizing writers 4 of 4 and 4 of 4. Median CPU 39.1 s
  against 38.4 s, cycles 113.0 billion both, 36,594 pages decoded on
  both sides, four read-back digests equal. With 0 of 16 a Makoto miss
  rate up to 17% is still possible. One pair with a node's settings
  (1 GiB, 64 files) finished on both sides; Makoto ran 234.9 billion
  instructions against 214.8, a single pair, to be confirmed by batch 4
  (queued). The decision about `makoto-pages` is the owner's and should
  wait for batch 4 and a quiet host.
  `benchmarks/makoto-port/pages-database-quiet.md`.
- *Milestone 58 prototype (proto58).* No campaign result yet. Six unit
  tests pass in a small crate; the full crate with `makoto-ids` was
  first being compiled at 15:14. Preliminary report only.
- *Word binding replay (replay).* No usable timings. It stopped its
  first campaign after three of seven processes because the run order
  biased it (an engine that has not run for several batches is up to
  1.6 times slower; code-identical variants still differed by about 10%
  from placement). Redesigned: an untimed batch of its own before each
  timed one, seven placements of the same machine code. It also READ
  (not measured) that `paired` alternates AB, BA; the full-suite agent
  was asked to split its existing raw pairs by order
  (`harness-full-v6-pair-order.txt`).
- *Milestone 61 independent check (m61check2): handed back at 16:10.*
  Verdict: no wrong result, error or accounting difference; NOT to be
  called checked until fix items 1–3 close (harness mixes allocator
  paths in the published-table group; rank of the binding, whole change
  and new-table totals unproved; tests pass with Rust against Rust).
  Shipping, loaded, the agent's numbers, group means reproduced by the
  coordinator from its raw files with a separate script: owned-table
  changes 0.884 over 28 cases, all below 1 (0.944 against safe Rust,
  same layout); published-table changes 1.035 as the harness stands;
  rows 1.088; classes 1.085; complete writes 0.988; complete queries
  1.003. Separate executables off against on: queries 0.994, writes
  0.996, index builds 0.982, none of 31 cases with a direction. The
  twelve-item fix list is at the top of
  `docs/makoto-port-source-checks/joint-independent-2-OWN-RESULTS.md`;
  it goes to qfix for step 5 after the 56/57 landing (items 1, 3, 4–6,
  9, 10), to the proof work (item 2), and to a later hardening step
  (item 11: `summarize.py` is not pinned). Notices are in the inventory,
  plan entry 61 and `joint-table.md`; their numbers stay until the
  harness is fixed. Established profile: three campaigns of this agent
  wait in line (processes alive at 16:15); evaluation commands in
  section 8.8 of its results; scripts to requeue in `D/m61check2/bin/`.
  Coordinator's spot-check at 16:41 on a copy equal to the live tree:
  edits D3 (the port always runs second), C6 (fixture workspace accepts
  any size) and A15 (document set kept when the only posting is shared
  again) are each refused by the landed `joint_table.py`; the unchanged
  copy passes before and after, and the live tree passes after the
  document notices.
- *Index guards, patch 0009 (guards).* Applied nowhere. 76 mutants of
  its own analysis; every survivor of the quick run examined, the unsound
  ones now have near-miss tests; ten of 69 generated Kasumi files change
  (`D/guards/gen-h1`). No timing yet; three shipping campaigns queued.
  The four rc 101 builds were faults of its own code or of missing
  exported libraries, explained at the top of its STATUS.md.
- *Hardening (harden4): handed back at 16:00; round 4 is landed.* Checked
  by the coordinator at 16:05: undo patch 9de3c761…f9b293b9 reverses on
  the live tree, HEAD 157bed2a, no file under `crates`, `verification`
  or `scripts` newer than 10:10. The agent's numbers (not rerun by the
  coordinator): hostile edits refused before and after the round, rerun
  on the landed scripts: page 130/130 both; directory 97 and 98 of 108;
  learned field 73/73 and 30/30 both; top-K 107 and 109 of 130;
  predicate 91 of 110 both; blocks 126 of 155 both; milestone 61 short
  list 6 and 13 of 13, second list 16 and 62 of 66, implementer's list
  52 and 53 of 65. Its new list: 149 of 149 refused, 5 controls pass.
  Every accepted edit that matters is stopped by another run (crate
  tests of `kasumi-query` and `kasumi-kv`, `lake build`, axiom audit,
  `admission_mir.py`, `check_dependency_patches.py`), so the landing
  gate stays `check.py` AND the crate tests. Not pinned: `summarize.py`,
  `kasumi-bench`, the pages workload, documents; `joint_table.py` does
  not compare the engine's sources; a digest updated together with its
  file passes by design. Two steps wait for qfix and need a message to
  resume the agent (id ac8f75ccf039a696e): review of qfix's final
  script package (it asked qfix not to land before it answers; the row
  qfix must add is in `D/harden4/review/poll-row.md`), and the second
  complete live `check.py` after qfix lands (command in its STATUS.md).
  If qfix's landing changes HARDENING.md, qfix's patch reverses first.
- *Full suite (fullsuite6).* Six-feature established run still queued
  (sixteenth campaign).

**Lock policy since 04:45.** Up to two builds run beside a campaign
(`D/BUILDS-WITH-CAMPAIGN`), because builds starved behind queued
campaigns; `D/BUILD-SLOTS` 8, `D/DISK-FLOOR` 50. Every table measured in
this night is under load 250–450 from other projects and says so; a
rerun on a quiet machine is owed before the final report.

**Fix round for 56 and 57, design change reported at 01:30 (the agent's
report; nothing landed, nothing measured yet).** To keep the reference's
polling points, top-K no longer has a generated C kernel or a batch
kernel: its loops are Rust that calls nine inlined Makoto decisions. The
agent therefore rewrites `group_topk.py` and `predicate_program.py` and
updates pins in `group_boolean.py`, `group_narrow.py` and `query_api.py`
(milestone 57 moves lines of `src/structured.rs` they quote). The
coordinator allowed that (`D/WRITERS.md`), with a review by the hardening
agent before landing, directly between the two agents, and required: the
report says what Makoto still owns in milestone 56 and gives measured
numbers for the rejected alternatives; a separate table shows that a
feature-OFF build of the changed tree behaves and performs as before,
because the fix edits Rust that a feature-off build compiles. Checkpoints
`D/qfix/wip-*.patch`, `D/qfix/DESIGN.md`.

**Disk alert, 02:36–02:45 on 2026-12-25.** The data volume fell from
463 GiB free (23:27) to 106 (02:42), about 3 GiB a minute. Measured by
the coordinator: this project's scratch is 51 GiB in all and `D` is
1 GiB, so about 300 GiB of the fall is other sessions' (another
session counted 16 `rustc` in a release qualification's target under
`~/.codex/visualizations`; nobody measured its size). Done: `heavy.sh`
holds new builds under `D/DISK-FLOOR` = 100 GiB, `D/BUILD-SLOTS` 10 → 6,
the three largest agents asked to delete finished build directories, no
landing under 50 GiB free (`D/RULES.md`). Nothing was stopped. Put the
floor back to 30–50 and the slots to 8–10 once the volume recovers. If
the volume fills, every running build of every session fails: resume
from `D/<name>/STATUS.md` and `D/coordinator/NOTES.md`.

**State confirmed by the coordinator at 20:20–20:35.**

- Kasumi: HEAD `157bed2a`, 315 changed or new paths, nothing committed.
- **Makoto `master` has moved again, to `48cecfbf`** ("Merge
  origin/master: add big integers, branch and frame reads", after
  `ff731c3b`). Unlike `ff731c3b` this merge changes compiler sources: 19
  files under `crates/` (`kamotsu/src/native_proof/linear4.rs` and two new
  modules, `native_proof/mod.rs`, `native/harness.rs` and a new
  `harness/detached.rs`, `makoto-cgen/src/host_io.c`,
  `makoto-interp/src/exec.rs`, `makoto-validate`, tests). So the
  statement in the 20:10 note below that `v6` matches the tree no longer
  holds: **`v6` = `1543acad` + five patches is older than HEAD, and no
  compiler built from HEAD has regenerated Kasumi.** `v6` stays the
  compiler of record. A steward run (build from `48cecfbf` + the five
  patches, regenerate all 36 packages against the `v6` output) is owed
  before any new compiler patch is adopted in Kasumi.
- The five patches 0006, 0006a, 0007, 0008, 0008a are still applied
  uncommitted; all ten paths compare byte for byte with the tested tree
  `OLD/landing3/src`, and the two merges touched none of them.
- Another session has uncommitted edits in the Makoto checkout that are
  not this project's: `crates/kamotsu/src/commands/learn/**` (9 files,
  one new) and `examples/learn-warm-start-{u256,wide}/`. Leave them.
- `v6` is present with the recorded hashes (`2da471c2…732557bd`,
  `7ba32075…9be1f8b4`).
- Undo patches: `joint-table-check-corrections.patch` and
  `pages-debug-fixture-landed.patch` reverse on the live tree
  (`git apply -R --check`). `joint-table-landed.patch` reverses after the
  corrections patch is reversed (tried on a scratch copy of its 58 files).
- Usage 0% at 20:19; the tool gives the weekly reset as 2026-12-25 13:00
  JST, not the 2026-12-31 the notes below expect. Load 15–18 (42 for a
  minute at 20:24 from another session). 437 GiB free.

**Agents started 20:40 (Opus 5.6, xhigh).** Each keeps
`R/<directory>/STATUS.md`.

| Agent | Directory | Task | Durable output |
| --- | --- | --- | --- |
| Pages workload | `pagesdb/` | The `kasumi-bench` database workload with and without `makoto-pages` on the quiet machine: 14 or more runs each alone, simultaneous rounds, deliberate CPU and sync load, first storage error and time of every write and sync | `benchmarks/makoto-port/pages-database-quiet.md`, `pages-database-quiet-*.txt` |
| Full suite | `fullsuite6/` | The whole kasumi-query suite on the `v6` output, the six features of the 08:01 run and then every Makoto feature together, both profiles, every case below 1.00 listed, `v3` → `v6` changes | `benchmarks/makoto-port/harness-full-v6.md`, `harness-full-v6-*.txt` |
| Milestone 61 checker, second half | `m61check2/` | Regeneration, Lean statements, tests off / on / all, 40 planted defects, own cancellation log, seven processes in both profiles with fresh keys, `bind_order` inside the batch cases and whole-bin folds, the published-table group, hostile edits | `docs/makoto-port-source-checks/joint-independent-2-*` |
| Word binding replay | `replay/` | Engine-level replay of word queries over selection reuse, ID width, clustering and posting source; Rust, old binding, late-load binding; crossover and recommendation | `benchmarks/makoto-port/word-binding-replay.md`, `docs/makoto-port-compiler-patches/patches/tie-load/replay/` |
| Hardening round 4 | `harden4/` | Sole writer of `verification/lean/scripts`: pin `measure` and the benchmark harness in `makoto_package.py`; settle and close milestone 56's nine gaps; the edits `joint_table.py` accepts; rerun every hostile list; then the complete `check.py` on the LIVE tree | `docs/makoto-port-source-checks/hardening-4-landed.patch`, `HARDENING.md` |
| Fix round for 56 and 57 | `qfix/` | Started 20:47. Sole writer of `crates/kasumi-query`: the same logical polling points, no longer gap between polls, identical reservations and refusals for `makoto-topk` and `makoto-predicate` (Codex's first answer, question 3); library-build tests of poll and reservation sequences; campaign in both profiles against today's Rust and same-layout Rust; lands in steps, then stops for an independent check | `benchmarks/makoto-port/query-fixes-N-landed.patch` |
| Index-guard optimization, author | `guards/` | Started 20:47. Patch 0009 on a private copy of `48cecfbf` + the five patches: drop an index guard only where analysis of the checked program proves the access in bounds (dominating tests, loop versioning with the original loop kept); never from a package proof. Baseline compiler `h0` and patched `h1`; five reproducers, tests, all Kasumi packages regenerated, shipping measurements. Applied nowhere | `docs/makoto-port-compiler-patches/patches/index-guards/` |

**The quiet window closed at 20:26.** Other sessions on the machine
(Iroha builds with 56 `rustc`, a Codex Lean review with 24 `lean`,
another Makoto session's `kamotsu` tests) raised the load from 15 to
130–230. They are not this project's and were not touched. The
measurement agents were told at 20:32 to gate runs that need a quiet
host (`HEAVY_MAX_LOAD=… R/bin/heavy.sh measure`, exit 75 when the load
does not fall) and otherwise to run with the load recorded. The pages
workload agent retries its quiet-host runs for about three hours before
running them loaded and labelled as such.

**Usage** 4% at 20:32 (13 minutes after 0%, with the coordinator's
start-up reading and five agents; other sessions draw on the same
allowance). At that rate the week's allowance ends before its reset at
13:00 on 2026-12-25. If it does, every agent stops where it is with its
`STATUS.md`; nothing is on the live tree until an agent lands it with an
undo patch. Resume by reading each `R/<directory>/STATUS.md`.

**Queue after these**, in the owner's order: independent check of the
fix round; the same writer continues with the two diagnosed fixes
(`exact_group_mixed_sum`, `field_fixed`), milestone 61's class move and
the fix list from `m61check2`; independent review of patch 0009, then a
steward run on HEAD `48cecfbf` + the five patches + 0009 (all 36
packages against the `v6` output, the kamotsu suite) before any
adoption; milestone 58 prototype (packed 16-byte IDs, private copy);
62; 60; the 63 follow-up (kasumi-frozen-run writer: 65–100 byte rows, a
test that fails on a disconnected port); 59 and 64 only on evidence.

## Round of 2026-12-23 16:30

**Resume point, 20:10 on 2026-12-24 (checked by the coordinator).** No
agent is running. Usage has reset to 0%. The machine is quiet for the
first time in this round (load 7; every benchmark below ran at 15–356).

- Makoto `master` moved to `ff731c3b` (owner, 15:39). Against `1543acad`
  it changes only library material, documents and two test files, no
  compiler source, so `v6` still matches the tree. The five patches 0006,
  0006a, 0007, 0008 and 0008a are still uncommitted there and compare
  byte for byte with the tested tree.
- Kasumi is at `157bed2a` with 315 changed or new paths, all uncommitted.
  Every Makoto feature is off by default. `v6` is the compiler of record;
  `kasumi-query-writer.txt` says `free`.
- Landed: milestones 53–57, 61 and 63, each independently checked (61
  only in part). Remaining: 58, 59, 60, 62, 64 and the open items listed
  in the notes below.

A new coordinator session resumed the work with Opus 5.6 xhigh agents.
State confirmed at 16:25: Makoto HEAD `2388a218`, working tree clean, the
four fix patches committed as `6c100429`; `0004` and `0005` still apply
to HEAD; Kasumi has 236 changed paths since `157bed2a`, nothing
committed; the old scratch directory survives with the candidate
compiler at the recorded hashes; load average 150–200; 191 GiB free on
a volume that is 98% full; the weekly usage reading was 0% with a reset
at 02:00 JST on 2026-12-24.

This round's scratch root is
`/private/tmp/claude-501/s/929253801893/scratchpad`. `RULES.md` there
holds the rules every agent follows. Each agent keeps a `STATUS.md` in
its directory and copies durable results into this repository.

| Agent | Directory | Task | Durable output |
| --- | --- | --- | --- |
| Compiler steward | `compiler/` | The 19 unrun `kamotsu` test files on HEAD; trees HEAD+`0004` and HEAD+`0004`+`0005`; release compilers `compiler/v3` (both) and `compiler/v3a` (`0004` only); regeneration dry run of every Kasumi package; all suites on the candidate | `docs/makoto-port-compiler-patches/qualification-2388a218.txt` |
| Reviewer of `0005` | `review0005/` | Independent review with `accept.sh`, new mutants and differential tests; not given the author's conclusions | `docs/makoto-port-compiler-patches/review-0005/` |
| Shipping diagnosis | `shipdiag/` | Cause of the shipping-profile shortfalls from generated code and assembly, with experiments; emitter specification if inline emission is the fix; `summarize.py` input for `shipping-profile.txt` | `benchmarks/makoto-port/shipping-diagnosis.md` |
| Milestone 54 checker | `m54check/` | Independent repeat of tests, obligations and Lean counts; hardening of `learned_field.py` against weakened contracts; `summarize.py` option and README section | `m54check/HARDENING.md`, edits under `verification/lean` and `benchmarks/makoto-port` |
| Page decoder | `pages/` | Started 16:58. `pages-plain.patch` with compiler `v3a`, proofs, Lean model, hardening of `page_decode.py`, tests, campaign in both profiles; develops in a private copy and lands with a saved patch | `benchmarks/makoto-port/pages-plain-landed.patch`, `pages-plain-*.txt` |

Candidate compilers, built 16:51 from `2388a218` (not yet qualified;
suites running): `compiler/v3` = HEAD + `0004` + `0005`, kamotsu
`f3491b6f…`, makotoc `688007d1…`; `compiler/v3a` = HEAD + `0004`,
kamotsu `1ea452eb…`, makotoc `7b160763…`. Each has a `SOURCE.txt`.

Diagnosis, interim at 16:55 (the agent's report, unchecked): with the
Rust reference forced out of line no milestone 54 C kernel is below
Rust (1.008–1.867), so the call boundary is real. The agent first wrote
that inline emission would not help and then withdrew it: that column
had measured an out-of-line closure; with the kernel really in the loop
`predict_1_miss` measured 1.14. `learned_windows_*` lose mostly in the
binding's `Windows` iterator. `merge_cost` never crosses the C boundary;
its benchmark's Rust side omits a saturation the Makoto function has,
and against the real reference it measures 1.000.

**Diagnosis finished (18:02; the agent's report, the coordinator has not
repeated its measurements).** Full text:
[shipping-diagnosis.md](../benchmarks/makoto-port/shipping-diagnosis.md);
`summarize.py --shipping [REGEX]` reads `shipping-profile.txt`. The
shipping-profile shortfalls were diagnosed on 2026-12-23. The C call
explains `predict_1_miss`, `predict_1_range` and about two thirds of
`predict_2_point`. The `windows` cases come from the Rust binding.
`merge_cost` and the four range queries are benchmark artifacts (the
Rust closure of `merge_cost` omits a saturation; the two timing closures
of the range queries differ by 3% whichever implementation they run),
`eligibility_query_mixed` is noise, and `word_query_overlap15` mixes
performance and efficiency cores (1.05 against 0.90). Of the 678 cases
below 0.90, 625 are separate C exports that only tests call. Emitting
`field::predict` inline as a whole is rejected: it falls to 0.35–0.89 of
Rust at 12–20 leaves. Next, in this order: (1) compiler: load the second
word of an ID only on a tie in the emitted optional-tail comparison
(`crates/makoto-cgen/src/scalar_order.rs`, `emit_optional_tail`; lookups
0.88–0.93 to 1.00–1.02 in the agent's kernel runs, not yet measured in a
complete query); (2) harness: record the core type of each batch, add a
same-implementation control, compare `merge_cost` with `reference.rs`;
(3) binding of `field::windows`: return before the call when there are
no exceptions; (4) decide typed and mutable slices in the inline emitter
from a handwritten inline version of the page parser, which the page
agent was asked to measure at 18:05. Not explained: the 3% closure
asymmetry, why `word_lookup_*` takes twice as long in shipping on both
sides, and `windows_1`. Raw logs are in `shipdiag/runs` (temporary).

**Milestone 54 independently checked (18:40).** The checker produced its
own counts before reading the claims and they match: 3,049 obligations,
33 examples, 38 of 38 negative controls, `field.c` and `inline.rs` byte
for byte, tests 218 / 411 / 237 / 450 passed with 0 failed (defaults,
`makoto-counts`, `learned-scan`, full list), 27 of 27 host mutants,
`check.py` exit 0 with 120 source checks, 305 jobs and 14,067 theorems.
Its stress runs (90.3 million fits, 96.5 million window comparisons,
2.07 million plans) and sanitizer runs found no difference. No
implementation defect. Corrections it made: mutant 27 had survived the
implementer's first run before a test assertion was added; entry 54
wrongly said Rust calls `insert` through C; the load in `learned.md`;
the model size in the learned-scan README (1,268 and 1,264 bytes).
`learned_field.py` rejected 18 of 73 new mutations (a weakened contract
among those accepted) and now rejects 73 of 73 and 30 of 30 of a second
list; its self-test applies 161 edits. The coordinator reran
`learned_field.py --check` on the live tree at 18:45: exit 0. The
complete `check.py` has NOT been rerun since the hardening. The
technique, the checker's own results and both mutation lists are in
[makoto-port-source-checks](makoto-port-source-checks/HARDENING.md).
Wherever the older text below lists milestone 54 items as missing, the
`summarize.py --learned` option, the README section, the repeated counts
and the model size are done; shipping queries are 1.001–1.137 and the
load was 158–185 (shipping) and 201–283 (established). Limits: a file
and its pinned digest changed together still pass; the link from each
contract clause to a Lean theorem is review, not proof; the Lean model
is a hand transcription tied to the sources by token matching.

**Compiler qualification finished (19:05; the steward's report).**
Summary and logs:
[qualification-2388a218.txt](makoto-port-compiler-patches/qualification-2388a218.txt).
`0004` and `0005` add no test failure on `2388a218`: all 86 `kamotsu`
test files on HEAD + `0004` + `0005` give 752 passed, 3 failed, 143
ignored; `makoto-cgen` 297 passed, 0 failed, 1 ignored; `byte_loops`,
`byte_order` and the five reproducers pass. The 19 files that never ran
give 198 passed, 3 failed, 65 ignored on HEAD alone. The 3 failures are
the same tests on HEAD, HEAD + `0004` and the candidate, so they are in
the committed state: `services_digests` (1 test; commit `941662f1`
changed the expected Norito digest to a value that belongs to SHA-2
`cd075577` while `libraries/sources.toml` pins `234a3df9`) and
`uint_arithmetic` (2 tests; the debug-build prover overflows a 2 MiB
worker stack in `native_proof::linear4::exact::Exact::visit` on wrong
programs and aborts without a verdict; it passes 4 of 4 in the release
profile and with `RUST_MIN_STACK=16777216`). Both belong to the owner of
those commits. Regeneration dry run: 32 of 32 Kasumi packages pass with
`v3` and with `v3a`, 347 mutation controls each; `v3`, `v3a` and the old
candidate `44f17058` emit identical bytes; only `offset.c`
(`add0c2d5…` to `577e7d41…`) and `page.c` (`e2f2e50a…` to `f6f44002…`)
change, and both changes come from the committed compiler, not from
`0004` or `0005`. No checked-in Kasumi package yet runs code from `0004`
or `0005`; the plain-loop page package will be the first. Not run: the
AGENTS.md audits (judged out of scope: the patches touch no proof rule,
goal translation, kernel or runtime), ignored tests, `kamotsu --lib`,
other platforms. The steward deleted its Cargo targets; binaries, source
trees, `adoption/` and `logs/` remain under `compiler/`.

**Review of `0005` finished (19:20): ACCEPT WITH CHANGES.** Report,
analysis, scripts and results:
[review-0005](makoto-port-compiler-patches/review-0005/REVIEW.md). The
compiler change is sound as submitted: no difference in 22,960,360 range
pairs through the 16-byte template, 2,075,008 exhaustive small inputs
over 13 loop shapes (1,082,791 of them panic), and 12.1 million release
and debug cases on 1,456 generated functions with a skip; 32 near misses
and 5 other element types are never rewritten; `accept.sh` passes 8 of 8
on the default and three fresh seeds. The change to add is tests only,
`review-0005/0005a-test-the-guards-of-an-inline-skip.patch` (sha256
`95118406…`), to land with `0005`: the two edited tests counted one
string and replaced another, so they could compare a function with
itself, and mutant E07 (guards of an iteration's other reads joined with
`||`) survived `0005`'s own tests although the same mutation fails the
control's. Of 50 mutants, 43 change behaviour; with `0005a` all that
were run fail. One new path to remember: an empty range now enters the
skip body, harmless because the cursors move by 0, but anyone reviving
`0003` must restore the `shared != 0` guard. Not checked by the
reviewer: speed. The author's notes say position loops that differ at
byte 0 or 1 measure 0.61–0.69 of Rust with `0005` (0.54–0.69 landed,
0.97–1.01 before the prefix skip existed), and that 8 equal bytes got
slower than landed (order 1.08–1.15 to 1.00, equality 1.18 to 1.11).
The early-mismatch shortfall of position loops in inline Rust is
therefore still open and needs a sound fix. The coordinator is running
the `makoto-cgen` suite, `byte_order` and `byte_loops` on HEAD + `0004`
+ `0005` + `0005a` in `landing/` before applying the three patches to
the Makoto working tree, uncommitted.

**Landed (19:25) and frozen compiler established.** The coordinator's
run on HEAD + `0004` + `0005` + `0005a` passed (`makoto-cgen` 297
passed, 0 failed, 1 ignored; `byte_order` and `byte_loops` pass; load
185–227). With HEAD still `2388a218` and the tree clean, the three
patches were applied to the Makoto working tree with `git apply`,
UNCOMMITTED: 6 files modified, 2 deleted, 3 new and untracked, each
compared with the tested tree and identical. The project's frozen
compiler is `compiler/v3` (kamotsu `f3491b6f…`, makotoc `688007d1…`);
`0005a` changes tests only, so the binary is that of the landed state.
Record with hashes, paths, rebuild and undo steps:
[frozen-compiler-v3.txt](makoto-port-compiler-patches/frozen-compiler-v3.txt).
The session "Iroha 3 Makoto port coordination" was told about the
uncommitted paths and about the two failing test files of the committed
HEAD. Committing the patches is the owner's decision. Regeneration of
the two Kasumi files that change is with the owners of the crates:
`offset.c` with the harness agent, `page.c` with the page agent.

**Started 18:55:** the tie-load compiler agent (`tieload/`, patch `0006`
on HEAD + `0004` + `0005`, durable output
`docs/makoto-port-compiler-patches/patches/tie-load/`, release build
`tieload/v4`; needs an independent review afterwards) and the query
harness agent (`qharness/`, sole writer of `crates/kasumi-query`: core
type per batch, same-implementation control, `merge_cost` against the
real reference, the `field::windows` binding, adoption of the new
`offset.c`, re-measurement; lands as
`benchmarks/makoto-port/harness-landed.patch`). Milestone 56 starts in
that crate after the harness agent finishes. The page agent was also
asked to measure a handwritten inline version of the parser.

**Page decoder with the plain loop landed (19:50; the implementer's
report, independent check started 20:02 in `pagecheck/`).** Shipping
profile, seven processes, load 227–259: complete decode with SHA-256
0.988–1.009 (mean 0.997; first version 0.954–1.007), tree reads
0.992–1.016, parser alone 0.924–1.127 (mean 0.974; first version
0.581–1.040), below 1 in 18 of 23 parser cases. Compiler of record
`v3`; `page.c` is `954d0b35…`, identical from `v3` and `v3a`. 1,002
obligations (was 1,535), 21 examples, 19 controls; `page.spec.mkt`
byte-identical, so no exported contract changed; `last`, `same`, `wide`,
`small` and 13 lemmas removed. `page_decode.py` rejected 20 of 89 new
edits and now rejects 89 of 89; the coordinator reran
`page_decode.py --check` on the live tree at 19:58: exit 0. Store suite
1,015 passed with the feature; 1,006 passed and 1 failed without (a
`node_disk` reopen test that passes alone, 40 of 40; contention). Two
million structured pages and 997,941 byte changes and truncations: 0
differences. The sanitizer driver exits 1 because 817 pages over 32,768
bytes get status 200 in C while the Rust helper it compares with does
not check that bound; the independent checker was asked to compare
against the real Rust path at the size limit. Undo:
`git apply -R` with `benchmarks/makoto-port/pages-plain-landed.patch`
and `pages-plain-landed-docs.patch`. Findings that decide later work:
(1) the handwritten inline-Rust parser is SLOWER than C (mean 0.952 word
compare, 0.968 sixteen bytes first, against C 0.995), so neither the
learned kernels nor the parser justify typed and mutable slices in the
inline emitter; that extension is shelved until a milestone needs it
(the aggregation fold of milestone 59 is the next candidate). (2) The
parser's remaining gap is a range check in `order` that the contract
already proves; a proved release could emit each private function's
proven scalar `requires` as an assumption (never for exported
functions): parser mean 0.987 to 1.011–1.023 in the agent's harness.
That makes generated code rely on the proofs, so it needs a design
review under AGENTS.md before anyone writes it. (3) The 0.99 to 0.78
validator observation is clang's branch layout around the guard,
fallback loop and result test, not the `memcmp` call. (4) Porting
`lower_bound`, `child_index` or `upper_bound` alone is not worth it (one
search is 40–150 ns of a 480 µs read); port them with tree descent or
the cursor. Not repeated: the database workload and the missed write
deadlines.

**Page decoder independently checked (23:48; the checker's report).** No
behavioural difference, no weakened contract, `page.c` reproduced byte
for byte with `v3`, all tests pass. Its own shipping campaign (seven
processes, load 147–189, controls 0.997–1.003): complete decode
0.992–1.016 (geometric mean 1.000), store reads 1.000–1.012, in-memory
tree reads 0.997–0.999, parser alone 0.887–1.127 (geometric mean 0.976,
18 of 23 below 1). Two cases do not overlap the implementer's ranges:
parser `leaf1` 0.887 (0.874–0.890) against 0.924, which varies with the
executable (0.974–0.981 in separate harnesses, cause not found), and
decode `leaf64_p200` 0.997 against 0.990. Established: parser
1.011–3.297, decode 1.000–1.214, store reads 0.990–1.008. All 503 timing
cells of `pages.md` recompute from the raw files. Regeneration: 1,002
obligations, 21 examples, 19 controls, release, verify and locked
rebuild, as claimed. `Page::decode` with the feature off and on agrees on
3,823,929 inputs covering every status 200–215 (established-profile
executables), the C alone on 3,823,672 under ASan+UBSan and at `-O3`,
and seven deliberately broken C versions were all caught. Store library
1,015 passed with the feature and 1,007 without, deployed format 4 and 4,
server deployed format 6 and 6 (dev profile only), clippy clean.
`check.py` exit 0 (14,016 theorems). The checker corrected `pages.md`
and entry 53; the coordinator corrected `makoto-port-language-gaps.md`
and `verification/lean/README.md` and copied the raw results to
`docs/makoto-port-source-checks/page-independent-*`.

What it found that is NOT closed:
1. **The hardened `page_decode.py` accepts 34 of 130 independent edits**
   (`docs/makoto-port-source-checks/page_decode_mutants_independent.py`).
   Shown end to end: a Lean definition that shadows `makoto` makes
   `decoders_agree` hold by `rfl` and passes the source check, the build,
   the axiom audit and leanchecker; a decorator makes `regenerate.py`
   print "Verified" with no compiler. Also a local macro shadowing
   `ensure!`, pinned text under a disabled `cfg` beside changed text, a
   replaced `cc` or flags from `.cargo/config.toml`, an unpinned axiom
   list in `Audit.lean`, and the decoder's callers. The same classes
   probably pass `learned_field.py` and every older source check. Next:
   one hardening agent for the shared mechanism, then rerun the three
   independent lists.
2. **What the Lean proof establishes:** two hand-transcribed models (the
   Rust decoder and the two Makoto calls) accept the same pages with the
   same offsets and otherwise report the same first failure. No theorem
   links either model to the Makoto contracts or to `page.c`; hashing,
   allocation, FFI, callers and the compiler's `memcmp` rewrite are
   outside it. This holds for the earlier milestones too.
3. **Compiler lead for the parser:** per entry the C keeps a range guard
   the contract proves and builds the `memcmp` result from two flags
   where Rust carries one signed value. Hand-edited C without the guard
   and with one signed result: geometric mean 1.043 against 0.987
   generated and 1.024 without the guard alone (variants harness, seven
   runs, load 180–194; equal to Rust on 2,878,178 inputs; unproven, not
   shipped). The signed result is a plain emission change; the guard
   needs the assumed-`requires` design decision.

Undo of the page decoder landing after these corrections:
`git apply -R --exclude=benchmarks/makoto-port/pages.md benchmarks/makoto-port/pages-plain-landed.patch`
and
`git apply -R --exclude=docs/makoto-port.md benchmarks/makoto-port/pages-plain-landed-docs.patch`
(both checked with `--check` at 23:52), then restore those two files by
hand. Not repeated by anyone: the database workload and the missed write
deadlines.

**Tie-load patch `0006` written and qualified by its author (20:47; the
author's report; applied nowhere; independent review started 21:15 in
`review0006/`).** Patch
`docs/makoto-port-compiler-patches/patches/tie-load/0006-load-the-tail-word-only-on-a-tie.patch`
(sha256 `70b92cf6…`, checked by the coordinator), notes and commands in
`NOTES.txt` there, release build `tieload/v4` (kamotsu `4c236da7…`,
makotoc `9b540bc6…`; base 2388a218 + `0004` + `0005` + `0005a`). It adds
one inline-Rust entry, `lazy_ordering_X(a, c, Option<impl FnOnce() ->
(b, d)>)`; the existing entries, recognition and the C output are
unchanged, so the compiler patch alone changes no query. The early load
is in Kasumi's handwritten binding; that change is
`kasumi-binding-not-applied.patch` in the same directory (not applied).
The author's shipping measurements (performance cores, 14 processes,
load 130–182, control 1.000–1.001), Rust time over Makoto time:

| Complete word query | shipped binding | late load |
| --- | --- | --- |
| 25 different selections, overlap9 / overlap15 / pair16 / mixed15 | 0.970 / 0.987 / 0.978 / 1.014 | 1.004 / 1.006 / 1.018 / 1.006 |
| one selection repeated (the standing `word_query_*`), same four | 1.063 / 1.040 / 1.055 / 1.039 | 0.956 / 0.980 / 0.975 / 0.948 |

So the late load gains 4–5% on varied queries and loses 2–8% when one
selection repeats; on efficiency cores it gains 4–13% in both settings
(few pairs). No hardware counters were read, so the mechanism is not
established. The harness agent found on its own that `word_lookup_*`
repeated 1,024 probes four times and trained the branch predictor, and
replaced them with 32,768 pseudorandom probes; with those the early load
measures 0.89 on overlap9, overlap15 and pair16. The author's
qualification: `makoto-cgen` 300 passed, 1 ignored; `word_order` (new),
`byte_order`, `byte_loops` pass; `makotoc` 17 passed; 24 of 25 mutants
killed, one equivalent; 32 Kasumi packages and 347 controls regenerate,
and only `crates/kasumi-query/makoto/words/inline.rs` changes (nine added
lines). Not done by the author: the rest of the `kamotsu` suite,
128-bit words in the suite, the short-query and dictionary benchmarks, a
production query mix. Decision pending the review: adopt `0006` and the
binding only if the review accepts it and its own measurement, in the
corrected harness with both repeated and varied selections, agrees.

**Possible compiler defect seen in passing (21:10; the tie-load author's
finding, confirmed by the coordinator only by reading the code).** The C
backend never inlines a `#[clear_registers]` function and emits it with
`zero_call_used_regs("all")` (D-212, `kotowari/05-toolchain.md`). The
inline-Rust emitter's filter at `crates/makoto-cgen/src/rust_inline.rs:190`
tests effects, `partial`, trait contracts and `decreases`, but not
`clear_registers`, so such a function that fits an inline shape gets an
inline Rust body, and a host that uses `inline.rs` runs it without the
clearing. No Kasumi package uses the attribute (`grep` over
`crates/**/*.mkt`: none). Probe: `patches/tie-load/clear_registers_probe.rs`.
The reviewer of `0006` was asked to reproduce it independently and, if it
holds, to write a separate minimal patch with tests. It predates this
project's patches and is not fixed.

**Query harness corrected and landed (21:08; the agent's report of
22:20, with the coordinator's checks named below).** 61 files in
`crates/kasumi-query`, six under `verification/lean`, and
`benchmarks/makoto-port/{README.md,learned.md,shipping-diagnosis.md,summarize.py}`;
raw files `benchmarks/makoto-port/harness-*.txt`; undo with
`git apply -R benchmarks/makoto-port/harness-landed.patch`. The harness
now records CPU time, cycles and instructions per core type for every
batch, runs 15 Rust-against-Rust control pairs after the 30 measured
pairs, calls both sides from one place (59 call sites), compares
`merge_cost` with `span(union(..))` from `reference.rs`, and probes word
lookups with 32,768 pseudorandom probes. Three artefacts were found
through the controls and removed: a control between the pairs trains the
predictor for Rust; two call depths cost 4% in the range queries; 1,024
repeated probes were learned by the predictor (which was the whole
"twice as slow in shipping" question). Shipping profile, performance
cores, seven processes, 323 cases, load 163–196, 301 of 321 controls
within 0.01 of one:

| Case | Shipping | Control | Before |
| --- | --- | --- | --- |
| four range queries | 1.000–1.002 | 0.998–1.000 | 0.964–0.966 |
| `merge_cost` | 1.000 | 1.000 | 0.970 |
| six complete learned queries | 1.000–1.148 | 0.997–1.001 | 1.001–1.137 |
| `learned_windows_0` / `_1` / `_4` | 1.193 / 0.778 / 1.075 | 1.000–1.003 | 0.732 / 0.765 / 1.107 |
| `learned_predict_1_range` / `_1_miss` | 0.851 / 0.858 | 0.988 / 1.000 | 0.868 / 0.860 |
| `learned_predict_2_point` / `_2_miss` / `_3_range` | 0.918 / 0.926 / 0.964 | 1.000–1.011 | 0.927 / 1.059 / 1.196 |
| `eligibility_query_mixed` | 0.964 (0.939–1.028) | 1.000 | 0.963 |
| `word_query_overlap15` | 1.037 (0.920 on efficiency cores) | 1.000 | 0.917 |
| `word_lookup_overlap9`, `_overlap15`, `_pair16` | 0.889–0.890 | 1.000–1.002 | 0.890–0.908 |
| `word_lookup_mixed15` | 0.960 | 1.002 | 0.978 |

The `windows` binding now borrows the caller's buffer and returns before
the C call when the field has no exceptions (Lean: `cursor_eq`,
`cursor_exact`, audited); `windows_1` stays below Rust with every one of
nine bindings tried (94–121 instructions against 85). `eligibility_query_mixed`
is NOT noise as the diagnosis said: 0.972 in 40 more processes with the
control at 1.001, instruction counts equal within 0.1%, cause open. The
word lookups wait for `0006`. `offset.c` is regenerated with `v3`
(`577e7d41…`). Tests 218 / 411 / 237 / 450 passed, 0 failed; all 31
`kasumi-query` packages regenerate byte for byte on the live tree with
`v3`; `check.py` exit 0 on a copy of the landed tree (14,017 theorems);
`query_api.py`'s digest of `Prediction::candidates` was updated after a
token diff showing only the lent buffer. The coordinator checked at
22:24: the patch reverses cleanly, `learned_field.py --check` and
`query_api.py --check` exit 0 on the live tree, `offset.c` has that
hash, and `summarize.py --harness` reproduces the rows above from the
raw files. Open: the other cases of the 4,150-case suite still carry
numbers from the old harness (rerun them before quoting any);
`eligibility_query_*`; `predict_2_miss` and `predict_3_range` (Rust got
11–20% faster in the new timing loop, Makoto unchanged). After the page
checker corrected `pages.md`, `pages-plain-landed.patch` no longer
reverses cleanly on that one file; see the checker's report for the
order of undo.

**The owner committed `0004`, `0005` and `0005a` (seen 00:31 on
2026-12-24).** Makoto HEAD is `1543acad` ("update libs", 23:40); the
three patches went in with commit `78e31657` ("merge", 21:12), followed
by the merge of `origin/master` `7e00a647` and `74061abd`. All nine
files of the patches at HEAD are byte-identical to the coordinator's
tested tree (`landing/src`). The working tree now has only the owner's
own edits under `libraries/patches/` (not this project's; leave them).
The merge brought changes to `crates/kamotsu/src/native_proof` and other
crates, so a compiler built from HEAD is NOT the frozen compiler `v3`
(2388a218 + `0004` + `0005`). `v3` stays the compiler of record until a
build from the new HEAD has regenerated every Kasumi package and the
differences are understood.

**Review of `0006` finished (00:29): ACCEPT WITH CHANGES (the reviewer's
report).** Files: `docs/makoto-port-compiler-patches/review-0006/`
(`REVIEW.md`, `accept.sh`, `mutants/`, `measure/`,
`0006a-late-words-of-every-type.patch` sha256 `0b6576f8…`, tests only).
Sound as written: recognition unchanged; the closure runs once on a tie
and never otherwise; output byte-identical apart from the added entry for
767 `makoto-cgen` test programs, 424 Makoto packages, 93 Kasumi packages
and all 32 `regenerate.py` modules (in Kasumi only `words/inline.rs`
changes). 88,119,576 differential cases at opt-level 0 and again at 3,
and 25,782,425,880 in the full run, no failure. 56 mutants: the patch's
own tests kill 41; of 15 survivors 4 are equivalent and 11 are real gaps
(7 touch only some integer types, 4 are recognizer conditions); `0006a`
kills all 11. Tests on base + `0006`: 29 targets, 513 passed, 0 failed,
38 ignored (`makoto-cgen` 300/0/1). Its shipping measurement of complete
word queries in the corrected harness (performance cores, seven
processes, load 118–218, self-controls mostly 0.98–1.04; repeated at
load 65–88 and in the established profile with the same picture):

| Workload | Rust / shipped binding | Rust / late-load binding | shipped / late |
| --- | --- | --- | --- |
| 250 different random selections per batch | 0.903–0.934 | 0.996–1.012 | 1.076–1.111 |
| one random selection repeated | 0.974–0.981 | 0.989–0.993 | 1.007–1.016 |
| the standing `word_query_*` selection | 1.044–1.070 | 0.917–0.974 | 0.916–0.945 |

The author's `word_lookup_*` figures of 1.09–1.11 do not hold in the
landed harness (about 1.00, `short8` 1.03). Mechanism (branch
prediction) is inferred; no counters were read. Not done: the binding's
Lean proofs were not rechecked by the reviewer; `services_digests`,
`uint_arithmetic` and ignored tests not run; many different contiguous
ID ranges not measured. Coordinator's decision, open to the owner's
veto: adopt the late-load binding (varied selections are what a database
serves, two agents measured the same direction independently, the change
is behind the feature and reversible with a saved patch) and report both
workloads from then on, since the standing `word_query_*` cases will
read 0.92–0.97.

**`#[clear_registers]` defect confirmed and fixed in a patch (the
reviewer's report; the coordinator read the code change).**
`docs/makoto-port-compiler-patches/patches/clear-registers/`
(`FINDINGS.md`, `reproducer.mkt`, `driver.rs`,
`0007-omit-cleared-functions-from-inline-rust.patch` sha256
`0f33078f…`). On the base without `0006`, a marked function and every
unmarked function that reaches one got `#[inline(always)]` Rust bodies:
717 of 717 in a sweep over the `makoto-cgen` test programs with each
function marked in turn. `0007` adds the flag to the filters in
`definition` and `function` of `rust_inline.rs`, one sentence to
`kotowari/05-toolchain.md` and two tests; afterwards 767 of 767 are left
out and no unmarked output changes in 767 programs, 424 Makoto packages
and 93 Kasumi packages. Nothing in Kasumi or in Makoto's examples,
libraries or std uses the attribute today. Suites on base + `0007`:
`makoto-cgen` 299/0/1, `makotoc` 17/0/1, `byte_loops`, `byte_order`.

**`0006`, `0006a` and `0007` applied to the Makoto working tree,
uncommitted (00:51 on 2026-12-24, the coordinator).** Record with
hashes, status before and after, and undo:
`docs/makoto-port-compiler-patches/landing-1543acad.txt` (suite log
beside it). On a private copy of HEAD `1543acad` with the three
(`landing2/`, load 143–223): `makoto-cgen` 305 passed (the coordinator
first wrote 306, an addition error; the steward caught it), 0 failed,
1 ignored; `makotoc` 17/0/1; `kamotsu` `byte_loops`, `byte_order`,
`word_order` pass. The emitter sources of `makoto-cgen` at HEAD equal
the tree the reviewer worked on; only two test files differ from the
merge. The seven touched paths were compared byte for byte with the
tested tree after applying; the owner's `libraries/patches` edits were
not touched. Sessions "Iroha 3 Makoto port coordination" and "Makoto
Lang website improvements" were told. Not done on this HEAD: the
reviewer's `accept.sh`, the rest of the `kamotsu` suite, the AGENTS.md
audits. **No release compiler has been built from this HEAD.** Next
compiler step (a steward agent): build `v5` from the working tree,
regenerate every Kasumi package without `--write` and compare with the
`v3` output, list what the merge changed (prover, witnesses, digests),
then adopt `v5` and the late-load binding together.

**Milestone 55 landed (01:40 on 2026-12-24; the implementer's report;
independent check started 02:20 in `m55check/`).** KV directory pages in
`crates/kasumi-kv` behind `makoto-directory` (off; no default feature).
Package `crates/kasumi-kv/makoto/`, binding `src/directory_makoto.rs`,
Lean `verification/lean/Kasumi/DirectoryPage*.lean`, source check
`scripts/directory_page.py`, report `benchmarks/makoto-port/kv-directory.md`
with raw files `kv-directory-*.txt`, entry 55 in `docs/makoto-port.md`.
Undo: `git apply -R benchmarks/makoto-port/kv-directory-landed.patch`
(41 files, raw logs not included). Shipping profile, third campaign, 103
cases, seven processes, load 92–244, controls 0.995–1.010, geometric
mean (range): validate 2.832 (1.559–18.495), search 2.028
(1.471–2.450), child by key 1.732, child by rank 1.786, sum of child
counts 2.058, parent range check 3.711, n-th entry 1.547 (0.999–2.854),
point reads 1.479 (1.352–1.564), next/previous 1.794, reads by rank
1.264, walks 1.403 (1.023–2.012). One case below 1: `nth/branch-few`
0.999. Established: validate 3.320, search 2.268, point reads 1.535, all
1.005–18.196. **Much of this gain is available to Rust:** against a
private Rust version that skips repeated UTF-8 checks, tests the zero
tail in blocks and always uses the stored offsets, validate is
1.388–2.056, search 1.099–1.489, reads 1.037–1.365, child by rank
0.964–1.059 and `nth/leaf-few` 0.956 (load 228–347). Two earlier
campaigns are superseded (the second half of each pair found its inputs
in the cache, fixed with an untimed batch before each pair; the C read
child counts byte by byte, fixed in one Makoto function). 955
obligations, 20 examples, 33 controls, 38 Makoto lemmas, 20 audited Lean
theorems (the two validators agree on acceptance, offsets and first
failure; search equals a linear scan; rank selection is correct; only
reading connects the Lean models to the sources). Live tree, all exit 0:
`regenerate.py` with `v3` byte for byte, complete `check.py` (15,043
declarations), `kasumi-kv` tests 708 with the feature and 702 without,
39 integration tests, clippy, fmt. ASan and UBSan differential: 100,000
pages with 8.8 million searches, 1.6 million changed pages, 100,000
damaged pages, 100,000 slices of other lengths, no difference. The
source check rejects 33 token and 91 other edits and 216 from three
outside lists. Open: `kasumi-store` `node_disk` tests fail in some full
runs with the feature on (1 of 4) AND off (1 of 2), busy lock or
registry, cause not found; `merge_leaf_batch` not started; the
`kasumi-bench` database driver not run; the same pair design as the
first campaign is in `crates/kasumi-query/src/paired_bench.rs` and may
bias reads limited by the cache (not tested). Compiler findings with
reproducers in `docs/makoto-port-compiler-patches/findings-milestone-55/`:
a `% len` fallback on every proven byte read, and a byte scan missed
when the slice length is a named variable. The coordinator checked at
02:09: the patch reverses cleanly, `directory_page.py --check` exits 0
on the live tree, the feature is in no default list, and
`summarize.py --kv-directory shipping` reproduces the table from the raw
files. Owner decisions: turning `makoto-directory` on; whether to make
the Rust improvements first or instead.

**Usage window reset at 02:00 on 2026-12-24** (1% at 02:07; next reset
2026-12-31 02:00 JST). The round of 2026-12-23 used about 93 points in
nine and a half hours. **Disk: 53 GiB free at 02:09 (100% full), down
from 312 GiB at 22:24; this session's scratch is 39 GB, so the growth is
elsewhere.** Every agent checks `df` before a build and waits below
30 GiB. Started 02:20: the independent checker of milestone 55
(`m55check/`), milestone 56 (`m56/`, sole writer of
`crates/kasumi-query`, compiler `v3`) and the compiler steward
(`compiler5/`: release build `v5` from HEAD `1543acad` + `0006` +
`0006a` + `0007`, regeneration of every Kasumi package against the `v3`
output, the `kamotsu` suite and both reviewers' acceptance scripts on
that tree; it changes nothing in the live trees). After those: adopt
`v5` and the late-load word binding together; the source-check hardening
agent; the full-suite rerun in the corrected harness.

**Compiler candidate `v5` qualified (02:45 on 2026-12-24; the steward's
report). NOT adopted yet; `v3` is still the compiler of record.**
Record `docs/makoto-port-compiler-patches/frozen-compiler-v5-candidate.txt`,
raw summaries in `qualification-1543acad/`, binaries
`compiler5/v5/{kamotsu,makotoc}` (`493d1d2d…`, `37adf45d…`; build
fingerprint `b89bcf16…`; the file hash depends on the build path, the
fingerprint does not). Source: `git archive 1543acad` + `0006` + `0006a`
+ `0007`. Regeneration of all 33 packages (31 query, `pages`,
`directory`) on private copies: `v3` and `v5` both give 8,714
obligations, 1,160 examples, 382 controls; `v5` reproduces 32 of 33 byte
for byte and with `--write` changes only
`crates/kasumi-query/makoto/words/inline.rs` (one entry,
`lazy_ordering_makoto_6kasumi_5words_pair`, nine added lines). Generated
C, headers, goals, proof weights and released artefact digests are
identical; only the compiler build digest in Ofuda and lock files moves
(none is checked in). The merge added two proof rules (signed ranges,
offset frames) that no Kasumi proof uses. Tests on the `v5` tree, debug:
`kamotsu` 87 files 757/3/143 (the three known failures:
`services_digests` 1, `uint_arithmetic` 2), unit tests 717/0/7,
`makoto-cgen` 305/0/1, `makotoc` 17/0/1. Acceptance: review-0006
`accept.sh` exit 0; review-0005 `accept.sh` 8 of 8 (run from the
reviewer's scratch tool directory because the durable copy was
incomplete; the coordinator copied the scripts to
`review-0005/tool-complete/`, binaries excluded); the
`clear_registers` reproducer passes on `v5` and fails on `v3` as it
should. Not run: the AGENTS.md proof audits (the merge changed the
prover, so they are open for the Makoto maintainers), ignored tests, any
Kasumi build with the new `inline.rs`. **Adoption plan:** after
milestone 56 lands (it is the sole writer of `crates/kasumi-query` and
works with `v3`; `v5` emits the same C), one agent regenerates `words`
with `v5` (`regenerate.py --words --write`), confirms every other
package including milestone 56's byte for byte, applies
`patches/tie-load/kasumi-binding-not-applied.patch`, reruns its Lean
proofs and tests, adds the many-selections word-query benchmark beside
the standing one, and updates the documents that name `v3`.

**Milestone 55 independently checked (03:45 on 2026-12-24; the
checker's report).** It holds: `v3` reproduces the C byte for byte (955
obligations, 20 examples, 33 controls), 191,487,750 comparisons with 0
differences (23 million under ASan and UBSan), 36 of 38 planted defects
caught and the other two change no result, tests as claimed, complete
`check.py` passes, all 393 table cells follow from the raw files, and
the claimed ratios repeat within 6%. Shipping, seven processes: with the
implementer's harness at load 50–73 validate 1.56–2.89, search
1.45–2.44, point reads 1.35–1.58, next 1.95–2.50, reverse cursor
1.02–1.09; with the checker's own harness at load 45–80 validate
1.73–3.48, search 1.56–4.12, point reads 1.33–1.64 (controls
0.985–1.020 by operation). Files:
`docs/makoto-port-source-checks/directory-independent-*` (28; start with
`directory-independent-OWN-RESULTS.md`). **Its findings that change the
picture:**
1. **Most of the read gain is work Rust could drop.** Against Rust with
   small edits, then a careful rewrite: get hit 1.51 → 1.11 → 1.02, next
   2.28 → 1.09 → 1.02, validate 3.20 → 1.64 → 1.33. Validation,
   `previous` and `leaf_after` keep a gain. The careful Rust passes 701
   of 702 tests. Whether to improve the Rust is the owner's decision; the
   checker recommends leaving the feature off.
2. **One loss the report does not have:** entry-by-number on a branch
   page of seven children, 0.81 (12.8 against 15.8 ns).
3. **Harness bias in the implementer's benchmark:** each side reads
   pages the other has just read (300,000-key get 1.43 → 1.55, next
   2.33 → 2.74 when inputs repeat that way), and the in-binary Rust
   reference is 1–5% slower than a real feature-off build.
4. **The source check accepts 38 of 108 edits:** callers 15 (digests
   cover only 18 functions), regeneration wrapper 5 (a `subprocess.pyc`
   beside `regenerate.py` reports success for an edited C file without a
   compiler, and `.gitignore` hides it), Rust shadowing 5 (six functions
   with escaped `export_name` link and replace the C), audit 5, C
   compiler 3, Lean statement 3, constants and build script 2. Ten of 14
   accepted edits tried fail the library tests; three pass.
5. `node_disk` fails in 64 of 125 parallel runs with the feature and 61
   of 125 without (`RegistryBusy`), and passes single-threaded: a flaky
   test unrelated to the port.
6. Lean covers models of the two validators, sampled search and descent
   by rank; `next`, `previous`, `ordinal_after`, edits and the cache are
   not modelled, and nothing but pinned text and reading links the models
   to the sources. `floor`, `nth` and `within` trust the stored offsets:
   memory-safe for any value, right only for a validated page.

**Source-check hardening started 03:55 in `harden/`** (sole writer of the
existing `verification/lean/scripts/{page_decode,learned_field,directory_page}.py`
and their shared helpers; milestone 56 adds its own script).

**Source-check hardening landed about 05:00 on 2026-12-24** (agent's
report unless marked). Undo:
`git apply -R docs/makoto-port-source-checks/hardening-2-landed.patch`
(sha256 `9c8ce0c0…6425c8`, 9 files). New shared helper
`verification/lean/scripts/makoto_package.py`; the three package scripts,
`check.py`, the Lean README and `HARDENING.md` (last section, "The shared
helper") changed.

| List of edits | Rejected before | Rejected after |
| --- | ---: | ---: |
| Page decoder, 130 edits (plus 3 controls) | 96 | 130 |
| Directory pages, 108 edits (3 not applicable) | 67 | 97 |
| Learned fields, 73 and 30 edits | 73 and 30 | 73 and 30 |

- The 8 directory edits still accepted: an axiom in another module
  (`Audit.lean` refuses it); a `directory_pack` entry whose count is always
  1; a glob import naming a missing module; an unused `by decide` theorem;
  edits in `directory_batch`, `directory_update` and
  `DirectoryPageRef::encode` (writers, which kasumi-kv library tests
  catch; the agent reran only `encode`); and a check that reads its digest
  from the file it checks.
- Caller rule: every function that names a binding, its feature or an
  entry function is pinned, as is the code that carries a result onward. A
  new caller stops the check. Code that only uses the resulting Rust
  values, and writers, are not pinned.
- A changed `build.rs`, `check.py`, Cargo profile or toolchain file needs
  a reviewed digest in `makoto_package.py`; a new caller or changed pinned
  code needs one in the package's script. Adding a script to
  `SOURCE_CHECKS` needs none. Milestone 56 was told at 05:20 and must land
  on top of the hardened files; every later package uses the helper.
- Coordinator's own checks at 05:15 on the live tree: the undo patch
  reverses cleanly; `page_decode.py --check`, `learned_field.py --check`
  and `directory_page.py --check` exit 0.
- Not done: the complete `check.py` on the live tree (exit 0 on the
  agent's private copy, 15,043 theorems, whose `verification/lean` and
  `crates` matched live); `regenerate.py`; nothing checks compiler flags in
  the environment, `~/.cargo/config.toml` or `Cargo.lock` versions; the
  118 older source checks were surveyed by pattern only (42 involve Makoto
  or generated text) and gain only the repository-wide checks. No CI job
  runs `check.py`.

**Usage at 05:15 on 2026-12-24:** 42% of the week (reset 2026-12-31
02:00 JST), about 10 points an hour across the account with two of this
project's agents running. The coordinator starts no new agent once the
week passes 75% unless the owner says otherwise; running agents finish
and the handoff is brought up to date.

**Milestone 56 landed about 06:05 on 2026-12-24, step 1 only** (top-K
over counts and the order of counted groups, feature `makoto-topk` in
kasumi-query, off by default, not forwarded by `kasumi-engine` or
`kasumi-server`; implementer's report unless marked). Undo:
`git apply -R benchmarks/makoto-port/topk-landed.patch` (sha256
`db25c5a2…03e5cb5f`, 44 files, raw result files excluded). Report
`benchmarks/makoto-port/topk.md`, raw `topk-*.txt`, tables by
`summarize.py --topk [report|shipping|plain|established|packed|std]`.

| Work (shipping, 7 processes, 268 cases, load 58–149) | Against today's Rust | Against Rust with packed words |
| --- | ---: | ---: |
| Page of the greatest counts | 1.193 (1.021–1.537) | 1.011 |
| Page of the smallest counts | 1.127 (0.921–1.457) | 1.013 |
| Order of counted groups | 2.782 (1.421–4.754) | 0.903 |
| The same with its vectors | 1.259 (1.085–1.944) | 0.988 |
| Complete in-memory queries | 1.109 (0.994–1.336) | 1.015 |

- Established profile: 1.157, 1.110, 2.835, 1.220, 1.081 (load 58–215).
  Controls 0.988–1.027. Below 1 in shipping:
  `topk_page_low_falling_1000_10` 0.921 (the walk learns a new cutoff only
  after a batch; inferred) and `topk_query_filtered_high_5000` 0.994.
- The gain comes from packing each group into one word, which Rust could
  do too: against a private Rust with packed words the port is level
  (0.903–1.015), and against `sort_unstable` on packed words the order of
  groups is 0.405, though that sort cannot be interrupted.
- Cancellation is not checked at the same instants: the port makes the
  checks it owes before each reservation, error or insertion, so it sees a
  cancellation at most 128 entries or 1,024 comparisons plus one sift
  later than the Rust. The implementer argues nothing observable differs
  because only private values change in between and the flag is never
  cleared. The independent check is asked to examine this.
- 767 obligations, 20 examples, 34 controls; 117 Lean theorems, 39
  audited; `BinaryHeap` matching its model is tested, not proved.
  Library tests 231 with the feature, 218 without, 463 with all features.
  Source check `verification/lean/scripts/group_topk.py` uses the shared
  helper and still accepts 2 of 58 outside edits. One digest changed:
  `BUILD_SCRIPTS["crates/kasumi-query/build.rs"]`.
- Step 2 (document sort) was studied and not implemented: the sort is
  10–25% of a sorted query and a C prototype measured 0.37–3.09 times
  Rust, losing at 100 rows and on keys with a shared prefix.
- Coordinator's own checks at 06:15: the undo patch reverses cleanly; the
  feature is in no default list; `page_decode.py`, `learned_field.py`,
  `directory_page.py` and `group_topk.py` `--check` exit 0 on the live
  tree; `summarize.py --topk report` reproduces the table above.
- Not done: the complete `check.py` on the live tree (exit 0 on the
  merged private copy); any database-level measurement.
- Owner decisions: turn the feature on or pack the words in Rust (as fast
  or faster, no proof); forward the feature; leave the document sort in
  Rust.

**Independent check of milestone 56 started 06:25 in `m56check/`.** The
next kasumi-query milestone (57) waits for it, because every earlier
check led to corrections. Adoption of `v5` is deferred, not cancelled: it
blocks nothing (all packages regenerate byte for byte except
`words/inline.rs`) and the allowance is short.

**Usage at 06:15:** 48% of the week. At the cost seen so far (roughly 15
to 20 points for a milestone with its independent check) milestones
57–62 and 64 need more than the 52 points left in this week.

**Milestone 56 independently checked (08:40 on 2026-12-24; the checker's
report unless marked).** Results
`docs/makoto-port-source-checks/topk-independent-OWN-RESULTS.md`, scripts
and raw runs `topk-independent-*` beside it.

- Holds: same results as the Rust in 3,343,486 library comparisons
  (2,654,554 cancelled, 546,932 with a refused reservation) and
  602,254,041 direct C calls; `regenerate.py --topk` with `v3` gives 767
  obligations, 20 examples, 34 controls and a byte-identical `topk.c`;
  the complete `check.py` exits 0 (122 source checks, 15,667 theorem
  declarations); tests 231, 218 and 463 pass parallel and single-threaded.
- Speed, shipping: the rerun of the implementer's harness gives 1.195,
  1.128, 2.803, 1.256, 1.109 (claimed 1.193, 1.127, 2.782, 1.259, 1.109).
  The checker's own 519 cases have a mean of 1.211 (0.942–2.717, 45 below
  1: 32 orders of two groups, 2 pages of limit 1 at 0.942 and 0.948).
  Established: 1.196 (0.939–2.740, 55 below 1).
- Fairness: against Rust that packs the same integers and still checks at
  every comparison the port is at 0.994; with fewer checks 0.966; against
  the standard library select and sort 0.908.
- **Cancellation is not exactly preserved.** The error and the order of
  checks against reservations, insertions and errors are. The number of
  flag reads and the delay are not: the scan reads after the first 32
  entries and then after up to 128 entries or 32 offers; the sort goes up
  to 1,047 steps between reads (3.5 µs at 10,000 groups); the packing
  loop in `topk::rank` reads nothing until all n words are built (6 µs at
  10,000 groups, 0.63 ms at 2^20). Entry 56 and `topk.md` omitted the
  packing loop; the coordinator added corrections to both at 08:50.
  Whether this is acceptable is the owner's decision; the feature is off.
- Test holes: of 83 planted defects the crate's tests pass 9 that
  matter: six limits no test reaches (counts of 2^27–2^28, places of
  2^19–2^20, 2^20 + 1 postings, a posting of 2^28, a page of 65,537
  groups, more postings than matches), two longer delays, and a flag read
  missing only outside `cfg(test)` (no crate test cancels a library
  build).
- Source check `group_topk.py`: 35 of 130 hostile edits accepted, 9 real
  gaps: six in `makoto/regenerate.py` (C edited after emission, tools
  copied in an `else` branch, a parser default, emission from a changed
  copy, a second option standing for `topk`), two in the selector of
  `src/paired_bench.rs` (it can be made to always answer Makoto, and all
  231 tests then compare the port with itself), one in the byte limit of
  `GroupAdmission`. The digest changed in `makoto_package.py` is
  justified.
- Compiler: `v3` keeps `i < len ? i : i % len` on accesses its own proof
  covers (34 remain, 12 `udiv` in `offer` and `drain`); removing them
  speeds `drain` by 2–10% and `offer` by up to 13–17% on pages of 1,000.
  Reproducer `topk-independent-repro-descend.*`. This is the fourth
  finding of the same kind (page parser guard, milestone 55's `bounds`,
  `tail`, `rank`, milestone 56's sift); it waits on the owner's decision
  whether proved release builds may rely on proved bounds.
- Coordinator's own checks at 08:45: the four `--check` self-tests exit 0
  on the live tree after the checker's files were added and after the
  document corrections. Milestone 57 was told findings 2–4 of the checker
  that apply to it (library-build cancellation test, the selector,
  `regenerate.py` forms, limits).
- Not done: closing the 9 test holes and 9 source-check gaps (needs the
  kasumi-query writer after milestone 57); the checker did not rerun the
  implementer's test for the order of the halves.

**Whole kasumi-query suite rerun in the corrected harness, 08:01–09:21
on 2026-12-24 (run and read by the coordinator).** Report
`benchmarks/makoto-port/harness-full.md`; raw files
`harness-full-{shipping,established,load,families}.txt`; tables by
`python3 benchmarks/makoto-port/harness-full-analyze.py shipping`. 150
tests, 4,204 cases, seven processes per profile, all passed, load
130–238, frozen tree of 08:01 (after milestones 55, 56 and hardening 2),
six features without `makoto-topk`, compiler `v3` output.

| Shipping profile | Cases | Geometric mean | Within 2% | Below 0.98 | Above 1.02 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Outside the C export | 3,470 | 1.034 | 2,966 | 116 | 388 |
| Tests ending in `queries` | 954 | 1.006 | 901 | 11 | 42 |
| Through the C export (`c` in the case name) | 734 | 0.525 | 8 | 697 | 29 |

- Established profile outside the C export: 1.041, with 156 below 0.98.
- A `c` case times the C export of a function whose inline Rust form is
  the case of the same name without `c`: the C call costs about a factor
  of two on functions of one nanosecond.
- The profiles disagree on single functions. `request_keys_short` is
  0.537 shipping and 1.000 established; `request_keys_value` 0.569 and
  2.196; `first_unequal` 0.621 and 2.216; `learned_windows_1` 0.778 and
  1.200. In each the Makoto side executes the same instructions in both
  profiles and the Rust side fewer with link-time optimization.
  `exact_group_mixed_sum` is 0.771 and 1.197 with fewer instructions than
  the Rust in both; cause unknown.
- Lowest shipping cases outside the C export: `request_keys_*`
  0.537–0.573, `first_unequal` 0.621, `winner_*` 0.658–0.672, `fresh_old_*`
  0.659–0.782, `field_fixed` 0.737, `exact_group_mixed_sum` 0.771,
  `learned_windows_1` 0.778. None has been diagnosed.
- Not done: the cache-order check on this suite; kv-directory, pages and
  top-K have their own campaigns and are not in it; no entry in
  `benchmarks/makoto-port/README.md` or option in `summarize.py` yet
  (both are being edited by landing agents).
- Scratch: `/private/tmp/claude-501/s/929253801893/scratchpad/fullsuite/`
  (`run.sh`, `run.log`, `campaign/`, `bin/`, `frozen/`).

**State at 09:40 on 2026-12-24.** Usage 70% of the week at 09:26. Disk
fell to 56 GiB free at 09:26; the coordinator emptied `m56check/` (the
finished checker's scratch: builds, copies and also its scratch scripts
and raw runs; only `STATUS.md` and `logs/` remain there; the checker's
durable copies are the 32 `topk-independent-*` files in
`docs/makoto-port-source-checks/`), which gave 68 GiB. Running:
milestone 57 (measuring since 09:26), hardening round 3 (merging onto
the live tree), milestone 63 (its `STATUS.md` says landed on the live
tree at 09:17 with `benchmarks/makoto-port/frozen-blocks-landed.patch`;
no report yet, not yet checked by the coordinator), and a diagnosis agent
started 09:35 in `shipdiag2/` for the lowest shipping cases of the
whole-suite rerun, which writes
`docs/makoto-port-compiler-patches/findings-shipping-suite/DIAGNOSIS.md`.
Order for the remaining allowance: independent check of milestone 57
when it lands, then of milestone 63 if any allowance is left; otherwise
the check of milestone 63 is owed.

**Milestone 63 landed 09:17 on 2026-12-24** (frozen-run blocks, feature
`makoto-blocks` in kasumi-frozen-run, off by default; implementer's
report unless marked). Undo:
`git apply -R benchmarks/makoto-port/frozen-blocks-landed.patch` (sha256
`db2dc5c1…cee01191`, 65 files). Report
`benchmarks/makoto-port/frozen-blocks.md`, raw `frozen-blocks-*.txt`,
tables by `summarize.py --frozen-blocks`.

| Operation (shipping, 83 cases, 7 processes, load 77–86) | Against today's Rust | Against Rust with safe fixes and 16-byte moves (`unsafe`) |
| --- | ---: | ---: |
| Encode a block | 1.397 (0.851–2.256) | 0.911 |
| Decode a block | 1.422 (0.938–2.494) | 0.900 |
| Check and index a plain block | 0.952 (0.779–1.070) | 0.966 |
| Build key heads | 1.293 (0.842–5.697) | 1.041 |
| Search with heads | 1.033 (0.878–1.223) | 1.033 (0.947 against a branching search) |
| Search without heads | 1.213 (1.089–1.299) | 1.222 (0.987 against a branching search) |
| All | 1.177 | 1.002 |

- Established profile: 2.631, 2.033, 1.893, 1.618, 1.059, 1.236; all
  1.588. Controls 0.986–1.009 shipping. 27 shipping cases below 1.00
  (9 index, 4 heads, 3 encode, 2 decode, 9 search). A repeat at load
  35–42 kept every group mean within 0.012.
- Complete stores (`live-bench`, `cold-lookup`, 168 processes per
  profile): no gain claimed, controls move by up to 7.6%. Import measured
  0.960 (LZ4) and 0.959 (Zstd) in shipping against controls of 1.041 and
  1.032; switching the five functions inside one executable gave 1.030
  and 0.990 with equal instruction counts, so the cause is not found.
  Run files are byte-identical with and without the feature.
- Where the wins come from: 16-byte moves in encode and decode (Rust
  needs `unsafe` for them and then wins), a byte-by-byte prefix loop in
  the Rust heads, and `binary_search_by` compiling to dependent loads (an
  eight-line safe branching loop beats the port). The live Rust is
  unchanged.
- 2,144 obligations, 41 mutation controls; `v5` regenerates the package
  byte for byte; 10 audited Lean theorems (`binary_search_by` modelled by
  its documented promise); complete `check.py` exit 0 on a copy of the
  live tree (16,494 declarations); tests 116 off, 125 on; one of five
  feature-on runs failed in `live::tests::an_interrupted_creation_resumes…`
  with a busy lock (not block code, not investigated); sanitizers clean
  over 100,000 random blocks; 57 of 82 planted C defects caught, the rest
  judged unreachable, equivalent or falling back to Rust by reading.
  Source check `frozen_block.py`: 168 of 180 hostile edits rejected, the
  12 accepted judged without effect. One digest added:
  `BUILD_SCRIPTS["crates/kasumi-frozen-run/build.rs"]`.
- Reported gap in the shared helper: `extern crate X as std` at a crate
  root and an otherwise unused named trait import were not refused for
  the other packages when the implementer last tested.
- Compiler findings in
  `docs/makoto-port-compiler-patches/findings-milestone-63/`: `stores`
  (a proof limit: 10 stores pass, 12 fail), `reread` (reusing a 64-bit
  address splits a 4-byte store), `within` (copying inside one slice
  works and becomes `memcpy`/`memmove` with a run-time test, so it is not
  a gap).
- Its benchmark and sanitizer runs used `zstd` 0.13.3, not the locked
  0.13.5 (not cached then); the live test runs used the locked version.
- Coordinator's own checks at 09:55: the undo patch reverses cleanly;
  `makoto-blocks` appears in no other manifest and the crate has no
  default features; `page_decode.py`, `learned_field.py`,
  `directory_page.py`, `group_topk.py` and `frozen_block.py` `--check`
  exit 0 on the live tree; `summarize.py --frozen-blocks` reproduces the
  table.
- Owner decisions: enable the feature, or improve the Rust instead.
- **Independent check started 10:05 in `m63check/`.**

**Milestone 63 independently checked (11:23 on 2026-12-24; the
checker's report).** Results
`docs/makoto-port-source-checks/blocks-independent-OWN-RESULTS.md`,
`blocks-independent-summary.txt`, scripts and raw runs beside them.

- Holds: no mismatch in about 2.24 million short blocks plus six seeds
  of 12,000 rounds; `v3` regenerates the C byte for byte (2,144
  obligations, 17 examples, 42 controls); complete `check.py` from an
  empty `.lake` exits 0 (16,494 declarations); run files byte-identical
  with and without the feature; no intermittent test failure in 12 runs.
- Speed, shipping: the rerun of the implementer's harness gives every
  group within 0.02 of the claim (all 1.180, 26 of 83 below 1). The
  checker's own 168 cases (load 15–19): encode 1.206 (0.658–2.995),
  decode 1.367, index 0.931, heads 1.109, search with heads 1.137 hit and
  1.119 miss, without heads 1.242 and 1.193; all 1.306, 42 below 1.
  Established 1.585.
- Corrections to the implementer's documents: safe Rust alone removes
  the coding gain (improved safe Rust / Makoto: encode 0.953, decode
  0.976, all 0.950; with `unsafe` 0.905), so "needs `unsafe`" is wrong;
  the worst encode case is 0.66 for rows copying just over 64 bytes, a
  shape the implementer's 13 lacked; the 4% import loss is not
  distinguishable from its control (0.994 and 0.973 against controls
  0.957–0.991), though about 2.5% more instructions are real and
  unexplained.
- Stores, shipping: no workload differs by more than its controls.
- Tests: 44 of 51 effective planted defects caught; five that escape
  route production to Rust instead of the port, which the tests cannot
  see and `frozen_block.py` rejects.
- Source check: 107 of 150 hostile edits rejected; 9 real gaps: the
  parallel writer can skip the ported encoder unnoticed (1), `extern
  crate X as std` refused only in `lib.rs` (3), tests outside the pinned
  block tests can be compiled away or switched to the reference (4), a
  `build.rs` change with both digests updated (1, by design).
- Not done by the checker: stores in the established profile, an
  address-sanitizer build, `v5` regeneration.
- **Fix round started 11:35** (the milestone 63 implementer resumed):
  closes the gaps above and the three unpinned limits in
  `frozen_block.py`, adds an "Independent check" section to
  `frozen-blocks.md` and entry 63, and lands as
  `benchmarks/makoto-port/frozen-blocks-fixes-landed.patch`.

**Owner's instruction at about 15:35 on 2026-12-24: "ask codex astra6.3
ultra if you have any questions".** Open questions now go to Codex
instead of the owner's question box. How: `codex exec -s read-only -C
/Users/mtakemiya/dev/kasumi --add-dir /Users/mtakemiya/dev/makoto -o
ANSWER -  < QUESTIONS` (the installed CLI's own configuration selects
`gpt-6.3-astra` at effort `ultra`; read-only sandbox, so it cannot
change either tree). Questions and answers are kept in
`docs/makoto-port-questions/`. The coordinator's reading of the
instruction: Codex settles technical direction; committing, turning a
feature on by default and enabling `makoto-pages` stay the owner's, as
the original brief says, and Codex's answer is not an authorization for
them. First batch sent 15:41 (`2026-12-24-questions.md`): the late-load
word binding, index guards covered by proofs, how exact cancellation and
accounting must be for milestones 56 and 57, what to do with ports that
only match improved Rust, the order of the remaining work, and the
kasumi-store debug test failure.

**Milestone 61 landed 15:57–17:01 on 2026-12-24** (joint count table,
feature `makoto-joint` in kasumi-query, off by default, forwarded by no
crate; the implementer's report unless marked). Undo: `git apply -R
benchmarks/makoto-port/joint-table-landed.patch` (sha256
`28f601bc…24035733`, 58 files). Report
`benchmarks/makoto-port/joint-table.md`; `summarize.py --joint`.

| Shipping, 165 cases, 7 processes, load 136–218, controls 0.995–1.004 | Rust / Makoto | Below 1 | Established |
| --- | ---: | ---: | ---: |
| Sum over rows (52) | 1.088 (0.973–2.016) | 6 | 1.255 |
| Sum over classes (44) | 1.086 (0.885–1.254) | 5 | 1.313 |
| Change in a batch (28) | **0.884** (0.761–0.997) | 28 | 0.875 |
| Change of a published table (28) | 1.001 (0.896–1.198) | 17 | 0.994 |
| Complete write (6) | 0.987 (0.978–0.994) | 6 | 0.988 |
| New table (2) | 0.986 | 2 | 0.989 |
| Complete query, `cutoff_query_joint_*` (5) | 1.002 (0.998–1.010) | 1 | 1.005 |

- Against safe Rust with the same layout, shipping: rows 1.020, classes
  0.960, batch changes 0.946, published changes 0.967 (97 of 152 cases
  below 1). The gain is the table layout, not Makoto: Rust looks up each
  class through an order list per selected row (6,733 instructions for
  63 rows against 2,411 for the port and 2,385 for the safe Rust).
  Changes are slower because the port keeps row totals and class order
  current on every change. Unexplained: moving a document between two
  classes in use costs 7–11 ns more than either Rust for 32 extra
  instructions.
- Cancellation and accounting: a library build without `cfg(test)` logs
  every flag read, document read and reservation and cancels at each;
  feature off and on give identical 186,018-line logs
  (`benchmarks/makoto-port/joint-sequences.sh`). The port visits the
  highest row or class first and Rust the lowest; counts and points of
  reads are the same.
- 954 obligations, 77 examples, 62 controls; regenerates byte for byte
  with `v3` and `v6`. Lean: 23 audited statements (`JointSum`,
  `JointTable`, `JointFold`); complete `check.py` exit 0 on the merged
  private copy (17,519 declarations), not rerun on live. Tests on live:
  218 off, 223 on, 488 with all features; `tests/joint_calls.rs` fails
  if production does not call the port. Source check `joint_table.py`:
  52 of 65 further hostile edits rejected, 13 accepted (classified).
- Compiler findings in
  `docs/makoto-port-compiler-patches/findings-milestone-61/` (a contract
  about one word of a slice of arrays stays open after a write; pairwise
  adds only for a slice of rows; "or"-joined limits in 8-bit variables;
  a `ghost let` blocks the count-leading-zeros form).
- Not done by the implementer: the library cancellation check on the
  final binding was not timed; feature-off and feature-on executables
  were not timed against each other; `joint-load.txt` was edited by hand
  (one relabelled line).
- Coordinator's own checks at 17:26: the undo patch reverses cleanly;
  `makoto-joint` is in no default list and only in kasumi-query's
  manifest; `summarize.py --joint` reproduces the table; `joint_table`,
  `group_topk`, `predicate_program`, `page_decode` `--check` exit 0 on
  the live tree; the writer file says `free`.
- **Usage 97% at 17:26; about three points remain; the window resets
  2026-12-31 02:00 JST.** With that: a narrow independent check of
  milestone 61 (Opus, `m61check/`, most valuable first: the
  cancellation log, a rerun of the shipping harness, planted
  disconnection and contract reading; it writes
  `docs/makoto-port-source-checks/joint-independent-*` in stages and may
  be cut off), and a reading review by Codex
  (`docs/makoto-port-questions/2026-12-24-m61-*`). **If this session
  stops at the limit, resume from here:** read those two outputs, then
  follow Codex's order above (fix round for cancellation in 56 and 57,
  then 58, the guarded compiler optimization, 62, 60, a targeted 63
  follow-up).

**Milestone 61 independently checked, partially, about 18:00 on
2026-12-24** (the checker's report; three processes, shipping only,
load 241–356). Results
`docs/makoto-port-source-checks/joint-independent-OWN-RESULTS.md` and
eight files beside it.

- Rerun: rows 1.086, classes 1.084, batch changes 0.890, published
  changes 1.013 (processes 0.993–1.112, not resolved), writes 0.988, new
  table 0.986, queries 1.003; within 0.006 of the report except the
  published group.
- Holds: 236 tests with the feature; identical 186,018-line flag-read
  and reservation logs; a planted disconnection is noticed by
  `joint_calls.rs` and `joint_table.py` (not by the library tests); by
  reading, exact contracts and no fallback for changes or queries.
- Wrong or missing in the documents (corrected by the coordinator in
  `joint-table.md`, new section "Independent check", and entry 61): the
  comparison with a new table runs at 60 checkpoints, not after each of
  3,600 changes; batch `new_class` and `class_to_new` time a reused
  class (fresh key: 0.785–0.859 instead of 0.762–0.779); the batch cases
  leave out `bind_order` on the Rust side; safe Rust is about 2% slower
  than the port on rows.
- **Source check gap that affects every package:** changing the timed
  pair in `crates/kasumi-query/src/paired_bench.rs:441` to Rust against
  Rust passes every script and test (`measure` is not pinned by
  `makoto_package.py`). Also accepted: `disk_ids.is_none()` removed at
  `lib.rs:1055` (a crate test catches it), `>` to `>=` at
  `structured.rs:1383` (`predicate_program.py` catches it), and four of
  the checker's ten edits.
- Not checked: regeneration, Lean, the established profile, tests with
  the feature off and with all features.
- Coordinator at 18:04: `joint_table.py --check` exits 0 on live; nine
  `joint-independent-*` files exist. **Usage 98%.**
- **Undo order for milestone 61 now:** first `git apply -R
  benchmarks/makoto-port/joint-table-check-corrections.patch` (the
  coordinator's two document corrections), then `git apply -R
  benchmarks/makoto-port/joint-table-landed.patch`. Tried at 18:15: with
  the corrections reversed the landing patch's reverse check passes; the
  corrections were re-applied and both documents compare byte for byte.
- **Queue when allowance returns** (Codex's order): pin `measure` and
  the benchmark harness in `makoto_package.py`; the cancellation fix
  round for milestones 56 and 57; milestone 58; the guarded compiler
  optimization; 62; 60; a targeted 63 follow-up. Open for milestone 61:
  seven-process rerun with fresh keys and `bind_order` inside the batch
  cases, the unexplained class-move cost, the published-table group.

**Codex's reading review of milestone 61, 17:35 on 2026-12-24**
(`docs/makoto-port-questions/2026-12-24-m61-answers-codex.md`; read-only,
nothing run, so every item is a prediction to be tested):

- No incorrect public kernel, no observable reversal of error order and
  no hidden fallback to the Rust table found. All 13 public kernels'
  contracts state decisions and values; the private `copy` helper's
  contract is incomplete (harmless today), and the binding supplies the
  insertion rank, so a wrong rank could satisfy `add`'s contract.
- **Benchmark: batch `new_class` and `class_to_new` probably measure
  reactivation of a kept key, not first placement** (the comparison run
  before timing leaves the key in both tables; `paired_bench.rs:530–542`,
  `makoto/bench.rs:259–271`). The fold cases consume only `matched` and
  two bins. Feature-off and feature-on libraries were not timed against
  each other.
- Cancellation evidence is weaker than stated: Rust clears its lowest
  bit before polling and the port polls before choosing its highest bit;
  the sequence script normalizes file names, sorts output and reduces
  errors to messages, so it cannot show identical poll locations.
- Lean: conditional proofs over hand transcriptions; `JointTable.lean`
  omits the no-change clauses on rejected loads, opens and closes; ranks
  are outside `Holds`.
- The 7–11 ns class move: likely a store-to-load dependency through a
  temporary pointer-and-length descriptor passed to C
  (`makoto.rs:55–71`, `joint.c:532–619`); the C does contain modulo
  guards; the saved numbers show +32 instructions against today's Rust
  and +50 against the same-layout Rust.
- Source check: three edits predicted to pass that matter: removing
  `disk_ids.is_none()` at `src/lib.rs:1055`, `>` to `>=` at
  `src/structured.rs:1383`, and timing `[&control, &rust]` at
  `src/paired_bench.rs:441` (`measure` is not pinned by the shared
  helper, which would affect every package).
- Entry 61 says the comparison with a fresh table runs after each of
  3,600 changes; Codex reads it as every sixtieth (60 checkpoints).
- The three most concrete items were passed to the running independent
  checker at 17:40 to test first.

**Codex answered at 15:47 on 2026-12-24**
(`docs/makoto-port-questions/2026-12-24-answers-codex.md`; read-only
run, about six minutes). Its decisions, which the coordinator follows
for technical direction:

1. **Late-load word binding: keep, provisionally.** The patch author's
   25 contiguous selections also favour it (1.036–1.049). Keep the
   standing regression cases; measure a shipping engine replay with
   realistic selection reuse before claiming a production gain.
2. **Index guards: no proof-only removal.** Makoto requires defined C
   behaviour outside proved conditions (`kotowari/05-toolchain.md`).
   Commission instead a general guarded release-C optimization that
   extends the existing range and cursor analyses
   (`crates/makoto-cgen/src/cursor_bounds.rs`), keeps the original loop
   on guard failure, and is reviewed and differentially tested with
   empty, short, wrapping and overlapping inputs.
3. **Milestones 56 and 57 stay experimental** until they preserve the
   reference's logical polling points, a no-worse bound on work between
   polls, and identical reservation, refusal and release behaviour (or
   the owner relaxes the rule). 56: restore per-entry and per-position
   checks, establish packability before polling, use
   `cancellation::smallest` over packed words. 57: build a program only
   where its whole allocation provably fits existing admission and its
   preparation fits the cancellation bound; adding a feature-only
   charge or poll would itself change behaviour. Codex computes up to
   536,520 bytes of uncharged program capacity at 100,000 rows (255
   lists of 256 short texts), so the report's 344 KB is an example, not
   a bound (not verified by the coordinator).
4. **Ports that only match improved Rust: keep the original Rust as the
   reference and keep a second, competitive Rust baseline for
   benchmarks; report both permanently.** The improved-Rust trials for
   55 and 57 contain `unsafe` UTF-8 conversions and the directory one
   passes 701 of 702 tests, so neither is ready to be the reference
   (coordinator confirmed both facts by grep).
5. **Order:** finish and independently check 61; fix the debug
   fixture; resolve 56/57; start no large milestone in this usage
   window. Then 58 (prototype packed IDs up to 16 bytes, with filling,
   copying, cancellation and admission inside the timings), the guarded
   compiler optimization, 62, 60, and a targeted 63 follow-up (the
   65–100 byte cases and a production-wiring test). Defer 59 until typed
   inline slices exist or a batch prototype wins. Keep 64 held. No
   blanket proof-based guard removal.
6. **kasumi-store debug failure: fix the test fixture only**; leave
   `entry_aggregates`. No production path passes an unverified leaf
   length to it. Separately review the unchecked accumulation of child
   totals in the editor and builder (not done).

**Debug fixture fixed by the coordinator at about 15:55** (item 6):
`crates/kasumi-store/src/ordered_pages/makoto_tests.rs`, in
`lengths_and_tags_are_bounded_alike`, now builds the hostile overflow
page with `encode_page` and `reference` directly, with the byte total
`key.len().wrapping_add(len)` (what a release build computed before),
instead of going through `page()` and `entry_aggregates`. Two pins in
`verification/lean/scripts/page_decode.py` updated (whole file
`bf33c953…` → `8c460ca8…`, the test body `1440b63e…` → `254bd394…`);
`page_decode.py --check` exits 0. Coordinator's runs, finished 16:17
at load 162 (`cargo test -p kasumi-store --features makoto-pages --lib
ordered_pages::makoto_tests`, own target directory): debug 8 passed, 0
failed, with `lengths_and_tags_are_bounded_alike` ok (it panicked in
debug before); release 8 passed, 0 failed. Undo: `git apply -R
benchmarks/makoto-port/pages-debug-fixture-landed.patch` (sha256
`7b5528af…52073199`, 2 files; reverse check passes). Not done: the rest
of kasumi-store's tests in debug, the complete `check.py`, and Codex's
side remark to review the unchecked accumulation of child totals in the
editor and builder.

**Compiler `v6` adopted in Kasumi, landed about 15:15 on 2026-12-24**
(the agent's report unless marked). `v6` = Makoto `1543acad` + 0006 +
0006a + 0007 + 0008 + 0008a; record
`docs/makoto-port-compiler-patches/frozen-compiler-v6.txt`; undo
`git apply -R benchmarks/makoto-port/compiler-v6-adoption-landed.patch`
(sha256 `3d4e890b…7e4923d1`, 26 files); raw files
`benchmarks/makoto-port/compiler-v6-*`.

| v3 → v6, P cores, 7 processes, load 158–227 | Shipping | Established |
| --- | ---: | ---: |
| five request keys | 0.54–0.77 → 1.00 | 1.00–2.20 → 1.30–3.83 |
| `keys_unlimited` | 1.52 → 1.00 | 1.00 → 0.66 |
| `plan_empty`, `plan_whole` | 0.969 → 0.875 | unchanged |
| other plans | 0.98–1.15 → 1.03–1.19 | 0.80–1.08 → 0.76–1.12 |
| request queries | 1.00–1.06, unchanged | unchanged |
| word lookup, 9–16 bytes | 0.89–0.96 → 1.00 | 0.89–0.97 → 1.00–1.01 |
| word classify, 9–16 bytes | 1.01–1.07 → **0.93–0.95** | 1.04–1.12 → 0.97–1.02 |
| word query, 9–16 bytes | 0.98–1.01 → **0.95–0.96** | 1.03–1.11 → 0.99–1.01 |

- **The late-load word binding is a mixed result.** Lookup gains; the
  standing classify and query cases lose 5–10% of Makoto time
  (`word_key_short8` 1.093 → 0.931). In the 0006 reviewer's three-way
  benchmark (old binding / late load, shipping): standing 0.90–0.95,
  one repeated random selection 1.01–1.02, 250 different selections
  1.07–1.11. Nobody has established which is closer to production.
  **Owner decision: keep the late-load binding or go back** (the binding
  is `crates/kasumi-query/src/group_counts/classify/words.rs`; the
  compiler form stays either way).
- Established only: `request_complete_{zero,whole,partial,mixed}` 0.47 →
  0.62 ns (ratio 0.755), identical machine code at other addresses;
  placement suspected, not proven.
- Regeneration: 36 of 36 packages pass with `v6`; only
  `request/inline.rs` (one line) and `words/inline.rs` differ; C,
  headers, 11,997 obligations, examples and 499 controls identical; `v3`
  reproduced every live file on the same copy.
- Checks by the agent: complete `check.py` exit 0 on its copy (which was
  byte-identical to live in kasumi-query and `verification/lean` after
  landing); all 12 kasumi-query feature sets; kasumi-kv and
  kasumi-frozen-run with their features.
- Coordinator's own checks at 15:28: the undo patch reverses cleanly;
  `request/inline.rs` has `#[inline]` and no `#[inline(never)]`;
  `group_request.py` pins the new text; nine `--check` self-tests exit 0
  on the live tree (the seven, `classifier_words`, `group_request`).
  `scratchpad/COMPILER-OF-RECORD.txt` now says `v6`;
  `scratchpad/kasumi-query-writer.txt` says `free`.
- **kasumi-store, found on the way, independent of `v6`:**
  `ordered_pages::makoto_tests::lengths_and_tags_are_bounded_alike`
  panics in DEBUG builds (add overflow at `ordered_pages.rs:628`,
  `key_len as u64 + value_len` in `entry_aggregates`, which is committed
  Rust; the test helper in `makoto_tests.rs:25` calls it on an entry with
  a hostile length). The documented release command passes. Coordinator
  read the code: production callers (`editor.rs:483`, `builder.rs:94`)
  pass entries the store encoded. Fix is a test-helper change in
  kasumi-store plus the pins in `page_decode.py`; not done. Also:
  `node_disk` tests fail intermittently with `RegistryBusy` in parallel
  (pass serially), and `openbao_live` does not compile with only
  `makoto-pages` (needs `test-utils`).
- Not done: the `makoto/README.md` of the three other crates still link
  the `v3` record; leftovers `cache-v3`, `cache-v6` in `v6adopt/` (the
  agent was deleting them).
- **Usage 92% at 15:28.** Milestone 61 is in its last stage (frozen tree
  tested, measurements and `check.py` running, merged with live after
  the adoption, by its log at 15:13). About eight points remain: enough
  for milestone 61 to finish and for the start of its independent check,
  not for another milestone. The weekly window resets 2026-12-31 02:00
  JST.

**kasumi-query fix round landed 12:02–13:03 on 2026-12-24** (milestones
56 and 57; the implementer's report unless marked). Five undo patches
`benchmarks/makoto-port/predicate-fixes-{1..5}-landed.patch` (6, 17, 9,
3 and 2 files); undo in the order 5 to 1.

- **Few documents no longer lose** with `makoto-predicate` on. A program
  is now built only if the document count repays a price computed from
  the prepared filter, at the same point as before or not at all, so no
  flag read or charge moves. Shipping, nine filters, 7 processes, load
  187–252, controls 0.986–1.005, Rust side builds no program and
  `Scan::prepare` is timed:

  | Documents | Scan before | Scan after | Query before | Query after |
  | ---: | ---: | ---: | ---: | ---: |
  | 1 | 0.46 | 0.99 | 0.77 | 1.00 |
  | 4 | 0.68 | 1.00 | 0.85 | 1.00 |
  | 32 | 1.00 | 1.05 | 0.95 | 1.00 |
  | 256 | 1.18 | 1.21 | 1.03 | 1.04 |
  | 1,024 | 1.27 | 1.22 | – | – |

  Worst case after: 0.97 (a one-document presence test). Given up: a
  list of 256 numbers had 1.36 over 1,024 documents and now stays in
  Rust below 10,253 documents. Established scans after: 0.99, 1.00,
  1.06, 1.25, 1.26. Report section "Few documents" in
  `predicate-program.md`; the original biased group stays in the table,
  labelled "with the program built".
- Tests: the five milestone 57 survivors and all nine milestone 56 holes
  are caught (new `tests/topk_cancellation.rs` for the flag read missing
  outside `cfg(test)`). Unit tests 234 with the feature, 218 without,
  483 with all features, 9 integration tests each.
- Source check: the five shared-code gaps pinned; of the checker's 110
  edits 17 are still accepted (33 before in the implementer's rerun).
- Complete Lean check passed on the step 3 state, not repeated after
  steps 4 and 5 (documents, one test line and its digest).
- Coordinator's own checks at 13:05: `predicate-fixes-5-landed.patch`
  reverses cleanly; `makoto-predicate` is in no default list; the seven
  `--check` self-tests exit 0 on the live tree.
- Open: milestone 56's nine source-check gaps (six in `regenerate.py`,
  two in the `paired_bench.rs` selector, one in `GroupAdmission`);
  constants still go through `to_plain_string` (about 110 ns a number);
  the checker's own short-scan harness was not rerun.
- **Owner decisions:** a charge or flag read for the program build (now
  small: at the default limit of 100,000 documents the uncharged peak is
  +9 KB to +344 KB by the implementer's computation; the added delay at
  that size is not measured); the price of number lists; turning the
  feature on (Rust without copies is as fast as the port).
- **`v6` adoption started 13:10** by the same agent (resumed):
  regenerate all four crates with `v6`, apply the late-load binding,
  update `group_request.py`, measure request and word-order cases before
  and after, land as
  `benchmarks/makoto-port/compiler-v6-adoption-landed.patch`. The
  coordinator rewrites `COMPILER-OF-RECORD.txt` after checking. Disk 469
  GiB free at 13:05, load 339.

**State at 12:35 on 2026-12-24.** Usage 81% of the week at 12:21 (the
owner said "Use it all"). Disk 92 GiB free.

- **Frozen compiler `v6` built 12:21** by the coordinator:
  `/private/tmp/claude-501/s/929253801893/scratchpad/compiler6/v6/{kamotsu,makotoc,SOURCE.txt}`
  (kamotsu sha256 `2da471c2…732557bd`, makotoc `7ba32075…9be1f8b4`),
  release build of `landing3/src` = `1543acad` + 0006 + 0006a + 0007 +
  0008 + 0008a, the tree that compared byte for byte with the shared
  checkout. **Not yet the compiler of record**:
  `scratchpad/COMPILER-OF-RECORD.txt` still says `v3`, and agents read
  that file before landing. Adoption (regenerate `request/inline.rs` and
  `words/inline.rs`, apply
  `patches/tie-load/kasumi-binding-not-applied.patch`, change line 24 of
  `group_request.py`, confirm every other package of all four crates
  regenerates byte for byte with `v6`, update the documents naming `v3`,
  then rewrite `COMPILER-OF-RECORD.txt`) needs the kasumi-query writer
  and waits for the fix round.
- **One writer in kasumi-query:** `scratchpad/kasumi-query-writer.txt`
  names the current one (the milestone 57 fix round). The coordinator
  sets its first word to `free` when that round reports.
- **Milestone 61 (joint count table, feature `makoto-joint`) started
  12:30** in `m61/` on a private copy, chosen ahead of 58 because it is
  low risk, self-contained in `joint_counts.rs` and can finish in the
  remaining allowance. It lands only when the writer file says `free`.
  Its brief names the faults the last three independent checks found
  (biased Rust side, work before the first row, a disconnected port,
  unpinned callers and limits) as requirements.
- Queue after that, as allowance allows: independent check of milestone
  61; `v6` adoption; a second round for milestone 63 in
  kasumi-frozen-run (the 0.66 encode case just above 64 copied bytes, a
  benchmark shape for it, a test that fails on a disconnected port);
  milestones 58, 59, 60, 62; milestone 64 stays held.
- The two RAM volumes `/Volumes/m57ram` and `/Volumes/m57ramb` were
  ejected by the coordinator at 12:45 on the owner's word ("Eject them");
  no `ram://` image remains attached.
- At 12:45: usage 82%. The fix round has landed three steps
  (`benchmarks/makoto-port/predicate-fixes-{1,2,3}-landed.patch` by its
  log; not yet verified by the coordinator). Milestone 61 has its binding
  compiling and 9 tests passing in its private copy.

**0008 and 0008a applied to the shared Makoto working tree, uncommitted,
at 12:19:58 on 2026-12-24 (coordinator; all of this checked by the
coordinator).** Record:
`docs/makoto-port-compiler-patches/landing-1543acad.txt`.

- Before: HEAD `1543acad`; the seven paths changed outside `libraries/`
  were byte-identical to a private copy of HEAD + 0006 + 0006a + 0007
  (`landing3/src`); the files 0008 newly edits had no edits.
- Own run on that private copy with both patches (debug profile, own
  target directory, load 237–260): `makoto-cgen` 307 passed, 0 failed,
  1 ignored; `makotoc` 17 passed, 1 ignored; `byte_loops`, `byte_order`,
  `word_order`, `word_prefix` 4 passed.
- After: the ten changed or new paths outside `libraries/` compare byte
  for byte with the tested tree. New in `git status`:
  `M crates/makoto-cgen/src/guarded_predicate.rs`,
  `M crates/makoto-cgen/src/emission_tests/predicate.rs`,
  `?? crates/kamotsu/tests/word_prefix.rs`.
- Undo: `git apply -R` 0008a, then 0008 (then 0007, 0006a, 0006).
- The sessions "Iroha 3 Makoto port coordination" and "Makoto Lang
  website improvements" were told at 12:20.
- Kasumi is unchanged: its generated files still come from `v3`. A
  frozen compiler `v6` (= this tree) does not exist yet. Adoption would
  regenerate `request/inline.rs` (one line) and `words/inline.rs` (0006,
  with the late-load binding patch), and must change line 24 of
  `verification/lean/scripts/group_request.py` in the same step.
- Not run: the rest of the kamotsu suite on this state; the AGENTS.md
  proof audits (no proof file is touched). Committing is the owner's
  decision.

**Review of 0008: ACCEPT WITH CHANGES (about 12:15 on 2026-12-24; the
reviewer's report).** `docs/makoto-port-compiler-patches/review-0008/`:
`REVIEW.md` (sha256 `df2488a1…0ba4463e`), `accept.sh`, `mutants/`,
`measure/`, and the tests-only companion
`0008a-test-the-arms-and-parameters-of-a-guarded-prefix.patch` (sha256
`a14d929a…3cf8cab0`), which must land with 0008: without it four wrong
versions of the recognizer pass 0008's tests.

- Sound: 226,239,976 differential cases agree over 9 builds (patched and
  base entries, both scalar Rust functions, the C export, a bytewise
  oracle); 683 Core programs differ only in the attribute; no proof rule,
  kernel, decoder, frontend or interpreter file touched.
- Tests: `makoto-cgen` 305 on base, 307 patched (same with 0008a), 1
  ignored; `makotoc` 17; `byte_loops`, `byte_order`, `word_order`,
  `word_prefix` pass. 34 mutants: 24 killed by 0008, 4 gaps closed by
  0008a, 5 judged equivalent, 1 covered only by `accept.sh`.
- Shipping (7 processes, P cores, load 109–122): `keys_none`, `short`,
  `group`, `value`, `second` 0.564–0.772 → 1.000–1.001; `keys_unlimited`
  1.515 → 0.998; plans 5–12% faster except `plan_empty`/`plan_whole`
  0.969 → 0.875 (Makoto time unchanged). The 6% on
  `query_selective_group` is code placement (an unrelated 32-byte
  function reverses it). Established: `keys_unlimited` 1.002 → 0.658 and
  several plans 3–11% slower, mostly placement.
- Production path `ranked`: a synthetic out-of-line caller takes 2.156 →
  2.157 ns with no limit and 2.774 → 2.155 ns for `/group/…` and
  `/values/…`.
- All 33 kasumi-query modules regenerate with both compilers; only one
  line of `request/inline.rs` differs. Adoption in Kasumi is separate and
  must change that file together with line 24 of
  `verification/lean/scripts/group_request.py`.
- Not done by the reviewer: the rest of the kamotsu suite, the full
  `check.py`, other crates' generator modules.
- Next (coordinator): own run of `makoto-cgen`, `makotoc` and the four
  kamotsu test files on a private copy of HEAD + 0006 + 0006a + 0007 +
  0008 + 0008a in `landing3/`; if clean and no one else has edits in the
  target files, apply 0008 and 0008a uncommitted to the shared checkout
  as was done for 0006/0006a/0007, record it in
  `docs/makoto-port-compiler-patches/landing-1543acad.txt`, and tell the
  sessions "Iroha 3 Makoto port coordination" and "Makoto Lang website
  improvements". Committing stays the owner's decision.

**Milestone 57 independently checked (about 12:00 on 2026-12-24; the
checker's report).** Results
`docs/makoto-port-source-checks/predicate-independent-OWN-RESULTS.md`,
scripts and raw runs `predicate-independent-*`.

- **The short-scan claim is wrong.** With the feature on, whole queries
  that test few documents are slower: 0.67 for 1 row, 0.74 for 4, 0.87
  for 32, 1.00 for 256 (shipping; separate feature-on and feature-off
  binaries give 0.68, 0.75, 0.87, 1.00; established the same). The
  implementer's group (1.161) is biased: its Rust side pays for a
  program a feature-off build never makes, and `Scan::prepare` is outside
  the timed part. A program is always built (`ROWS` is 1); a list of 256
  integers costs about 25 µs; `exists` builds one and drops it.
- Longer work holds: one document 1.198 (0.911–1.472), scan of 10,000
  1.155, complete query 1.015 (shipping, checker's harness); the rerun of
  the implementer's harness reproduces 1.188 over 69 cases. Against
  improved Rust 0.944 and 0.980.
- Cancellation and accounting: identical output in 3,415,484 instrumented
  runs of a library build (results, errors, peak bytes, position of every
  flag read, field read and reservation). Not preserved: the program is
  built without a flag read (longest gap 8.2–8.3 ms against 2.0–2.1 ms
  for 255 lists of 256 integers; build CPU up to 12.7 ms, not 6.0), and
  peak heap rises 1.37 MB uncharged (the program keeps 0.91 MB, not 0.6).
  The documents wrongly said Rust's operands are uncharged
  (`prepared_bytes` is reserved in `lib.rs`).
- Tests: 46 of 55 planted defects caught; two observable survivors (a
  flag read before the field; too few flag reads at the start of a
  program in the shipped build only) and three silent fallbacks to Rust.
- Proofs: `v3` regenerates byte for byte, 372 obligations, `check.py`
  passes (17,084 theorems). By reading: the contract of `step` does not
  say which way a test decides, and the README claims more about checks
  before fields than the theorem states.
- Source check: 75 of 110 hostile edits refused; 5 real gaps in shared
  code (`BoundSource` identity check, `validate_test` accepting arrays,
  `fallback_candidates` ignoring `allow_index_reads`, a smaller charge in
  `reserve_posting_id`, `RANGE_ESTIMATE_BUDGET`).
- **Left by the checker: two RAM volumes still mounted,
  `/Volumes/m57ram` (4 GB) and `/Volumes/m57ramb` (12 GB).** A safety
  check refused its deletion there; the coordinator did not eject them
  and asked the owner.
- **Fix round started about 12:05** (the milestone 57 implementer resumed, sole
  writer of kasumi-query): corrections to `predicate-program.md` and
  entry 57, an unbiased short-scan benchmark, no program where it cannot
  repay (only if every sequence stays identical; otherwise an owner
  decision), tests for the survivors and for milestone 56's nine holes,
  the five source-check gaps. Lands in steps as
  `benchmarks/makoto-port/predicate-fixes-N-landed.patch`.

**Milestone 63 fix round landed about 11:40 on 2026-12-24** (the
implementer's report unless marked). Undo:
`git apply -R benchmarks/makoto-port/frozen-blocks-fixes-landed.patch`
(sha256 `7e0e2d7c…06acab26`, 5 files, none under `crates/`).

- `frozen_block.py` now rejects 126 of the checker's 150 edits (107
  before) and 169 of the implementer's 180 (168). 77 functions pinned
  instead of 32: every function of `write.rs`, `write_parallel.rs`,
  `read.rs`, `read_chunked.rs` and `live_levels_cursor.rs`, and a new
  function there stops the check. A renamed `std` is refused in every
  file of the crates of all six packages (`check_crates` in
  `makoto_package.py`). `MAX_RAW`, `MAX_BLOCKS`, `MAX_DIRECTORY` pinned.
  Block tests pinned in full; 22 other test files by name, attributes and
  place only.
- Still accepted from the checker's list: 6 caught elsewhere, 17 without
  effect (both by the checker's reading), and `build.rs` changed together
  with its digests. `frozen-blocks.md` and entry 63 have an "Independent
  check, 2026-12-24" section with the three corrections.
- Open: no benchmark case for rows copying just over 64 bytes (needs a
  crate edit); the crate's tests still cannot detect a disconnected port;
  the 2.6% extra import instructions are unexplained; the renamed-`std`
  rule is not in `HARDENING.md`.
- **The first undo patch `frozen-blocks-landed.patch` no longer reverses
  on the live tree**: later landings changed
  `verification/lean/README.md`, `docs/makoto-port-compiler-notes.md`,
  `summarize.py` and `benchmarks/makoto-port/README.md`. Reverse the
  fixes patch first and exclude those four files, then remove the
  milestone's parts of them by hand (not tried).
- Coordinator's own checks at 11:46: the fixes patch reverses cleanly;
  `page_decode`, `learned_field`, `directory_page`, `group_topk`,
  `frozen_block`, `predicate_program` and `query_api` `--check` exit 0 on
  the live tree. The complete `check.py` ran on the agent's private copy
  only (exit 0, 17,084 declarations).

**State at 11:50 on 2026-12-24.** Usage 80% of the week. Running: the
independent check of milestone 57 (`m57check/`; its results file
`docs/makoto-port-source-checks/predicate-independent-OWN-RESULTS.md`
already has the cancellation section) and the independent review of
patch 0008 (`review0008/`; its `accept.sh` reports ACCEPT on 226,239,976
differential cases in its log and it has written a companion `0008a`;
no report yet). Next, in order, as allowance allows: one kasumi-query
fix round (the 9 test holes of milestone 56 plus whatever the check of
milestone 57 finds; resume the milestone 57 implementer, who knows the
crate's current state); adoption of `v5` with the late-load binding (and
0008 if its review accepts and the owner agrees); milestones 58–62 in
kasumi-query, one at a time; milestone 64 stays held.

**Compiler patch 0008 written, unapplied (11:15 on 2026-12-24; author's
report unless marked).**
`docs/makoto-port-compiler-patches/patches/request-prefix/0008-let-the-optimizer-inline-the-prefix-comparison.patch`
(sha256 `d040a9a5…41f0cc03`, 4 files), `NOTES.txt`, result tables, `raw/`,
`lab/`, `kasumi-regenerated-not-applied.patch`. It changes one emitted
attribute: the key comparison in `prefix_X` goes from `#[inline(never)]`
to `#[inline]`.

| Shipping, P cores, 7 processes, load 33–43 | Before | After |
| --- | ---: | ---: |
| `request_keys_none`, `short`, `group`, `value`, `second` | 0.538–0.771 | 0.999–1.001 |
| `request_keys_unlimited` | 1.526 | 1.000 (0.42 → 0.65 ns) |
| 14 plan cases | 0.982–1.166 | 1.041–1.185 (2–11% less Makoto time) |
| plan `empty`, `whole` (4) | 0.969 | 0.875 (Makoto time unchanged, Rust faster) |
| 16 queries | 0.997–1.056 | 0.998–1.078 |

- No form was found that keeps the `unlimited` lead: it came from the
  order of two blocks in the benchmark loop. `query_selective_group` got
  about 6% slower in absolute time on both sides (cause open).
  Established profile: `unlimited` 1.000 → 0.658, the other keys
  1.000–2.196 → 1.295–3.881, several plans 3–11% slower (mostly code
  placement).
- Tests: `makoto-cgen` 307 passed, 0 failed, 1 ignored (base 305);
  `word_prefix` (new), `word_order`, `byte_order`, `byte_loops` pass;
  `makotoc` 17 passed; 21 of 23 mutants killed (one equivalent, one in
  the unchanged recognizer). The rest of the kamotsu suite was not run.
- Kasumi: with the patched compiler exactly one line of
  `crates/kasumi-query/makoto/request/inline.rs` changes; no C, header or
  count changes. Adoption needs line 24 of
  `verification/lean/scripts/group_request.py` updated (it compares the
  text `#[inline(never)]`).
- Coordinator's own checks at 11:21: the patch hash matches; the shared
  Makoto checkout is unchanged (HEAD `1543acad`, the same five modified
  and two untracked paths, `guarded_predicate.rs` untouched).
- **Independent review started 11:25 in `review0008/`**; it writes
  `docs/makoto-port-compiler-patches/review-0008/`. Applying 0008, like
  committing 0006/0006a/0007, waits for that review and the owner.

**Milestone 57 landed 10:24 on 2026-12-24** (predicate program, feature
`makoto-predicate` in kasumi-query, off by default, forwarded by no
crate; implementer's report unless marked). Undo:
`git apply -R benchmarks/makoto-port/predicate-landed.patch` (sha256
`6c577500…66cf7517`, 48 files). Report
`benchmarks/makoto-port/predicate-program.md` (not `predicate.md`, which
is an older report three documents link to), raw `predicate-*.txt`,
tables by `summarize.py --predicate`.

| Group (shipping, 7 processes, load 44–79) | Cases | Against today's Rust | Against Rust that avoids the copies |
| --- | ---: | ---: | ---: |
| One document | 32 | 1.246 (0.883–1.848) | 0.987 |
| Scan of 10,000 documents | 11 | 1.214 (0.878–1.416) | 0.983 |
| Scan of 1, 4 or 32, program build included | 15 | 1.161 (0.999–1.398) | 0.978 |
| Complete queries | 11 | 1.043 (0.966–1.146) | 0.994 |
| All | 69 | 1.188 | 0.985 |

- Established: 1.269, 1.216, 1.176, 1.043; all 1.202. Controls
  0.985–1.020 by case, single processes 0.727–1.445. Seven shipping cases
  below 1.00: a missing field (0.883, 0.878, 0.966, where Rust returns
  before converting anything), `long_number` 0.973, and three at
  0.997–0.999.
- The gain comes from not cloning texts and not building a `BigDecimal`
  per value, which Rust could do too.
- Cancellation: the implementer reports identical flag-read sequences
  during evaluation, also relative to field reads, and no workspace
  charge on either side. One difference: the port builds its program
  before the first document without a flag read or a charge (27 µs for
  255 single tests, 6.0 ms and at most 0.6 MB for the largest filter;
  Rust's own preparation of that filter takes 2.0 ms, also without a
  read).
- 372 obligations, 49 examples, 41 controls; `predicate.c` regenerates
  byte for byte with `v3` and `v5`; 18 audited Lean theorems; complete
  `check.py` passed on a private copy matching the live tree; tests 218
  off, 229 on, 474 all features, 7 integration; a library-build test
  `tests/predicate_cancellation.rs`; 29 of 30 planted defects caught;
  source check `predicate_program.py` rejects all 187 of its edits and
  pins `MAX_FILTER_IN_VALUES`; no digest of another check changed.
- Saved, not landed: `predicate-loop.patch` (one call for all tests of a
  field: 2.16 on `same_field` but 1.174 overall, and a later flag read).
  Compiler finding in
  `docs/makoto-port-compiler-patches/findings-milestone-57/`: a bound
  from `count <= len / 7` keeps all seven division fallbacks.
- Coordinator's own checks at 10:48: the undo patch reverses cleanly;
  the feature is in no other manifest or default list; the six package
  self-tests (`page_decode`, `learned_field`, `directory_page`,
  `group_topk`, `frozen_block`, `predicate_program`) exit 0 on the live
  tree; `summarize.py --predicate` reproduces the table.
- Not done: the scan over a learned field in `fallback_candidates`.
  Owner decisions: turn on or forward the feature or improve the Rust;
  allow one call per field; bound or charge the program build.
- **Independent check started 10:50 in `m57check/`**, cancellation and
  accounting first. Usage 76% at 10:47.

**Lowest shipping cases of the whole-suite rerun diagnosed (10:00 on
2026-12-24; the diagnosis agent's report).**
`docs/makoto-port-compiler-patches/findings-shipping-suite/DIAGNOSIS.md`
with `reproducers/`, `raw/` (including `hand-edits.diff`) and `micro/`.
"Confirmed" means measured with a hand-edited executable beside the
unmodified one, three processes each, load 31–53.

| Cases | Shipping ratio | Cause | Status |
| --- | ---: | --- | --- |
| `request_keys_*` (5) | 0.537–0.771 | the emitter writes `#[inline(never)]` on the key comparison (`makoto-cgen/src/guarded_predicate.rs:128`) | confirmed: all 1.000 when it may inline; `unlimited` falls from 1.522 to 1.000 |
| `exact_group_mixed_sum` | 0.771 | the source shortcut `if exponent == 0` adds two data-dependent branches per row | confirmed that removing it gives 1.909; why the branches cost so much is open |
| `field_fixed` | 0.737 | the binding moves a 728-byte struct, and the C keeps index guards on proved accesses | confirmed: 0.857 without the copy, 0.791 without the guards, 1.016 without both |
| `first_unequal` | 0.621 | Rust exits after one byte, Makoto loads two words | confirmed; no change recommended, the other nine shapes are 1.59–2.77 |
| `word_lookup_*`, `short_plan_*` (7) | 0.886–0.960 | tie load | read; patch 0006 |
| `inclusive`, `valid_*`, `window_*` (6) | 0.838–0.966 | all flags loaded before the test | read |
| `winner_*` (4) | 0.658–0.672 | extra guard at the total entry; the production form is 0.980–0.995 | read |
| `fresh_old_*` (24) | 0.659–0.782 | `slot < MAX` tested before `slot + 1 == cap` | read |
| `pages` (9) | 0.941–0.975 | partly code placement in the benchmark | confirmed in part |

- The profiles disagree because with 16 codegen units Rust calls its
  library helpers and with one unit they are inlined, while Makoto's
  inline Rust is the same in both (inferred; the two settings were not
  built separately).
- C export: 0.51 ns and 4 instructions per call (median of 730 pairs).
  Production callers: kasumi-query `field::{fit,predict,windows}`,
  `tuple_part`, `decimal_limits`, `topk_{offer,drain}`; kasumi-kv six
  `directory_*` functions; kasumi-store `page_{header,entries}`. Only
  `field::predict` is short enough for the call to matter.
- Unexplained: the exact kernel's timing (the same machine code takes
  237–251 or 351–365 ns depending on the caller), 2–4% in seven page
  cases, 11 plans and queries with equal instruction counts, 23 other
  small cases.
- **Compiler patch 0008 (request prefix) author started 10:10 in
  `patch0008/`**: private copy of HEAD `1543acad` + 0006 + 0006a + 0007,
  nothing applied to the shared checkout; delivers
  `docs/makoto-port-compiler-patches/patches/request-prefix/`. It needs
  an independent review before it may be applied, and adoption needs new
  digests in the hardened source checks.

**Source-check hardening round 3 landed about 09:51 on 2026-12-24**
(agent's report unless marked). Undo:
`git apply -R docs/makoto-port-source-checks/hardening-3-landed.patch`
(sha256 `b7048deb…11479b06`, 8 files). All 9 gaps the independent check
found in `group_topk.py` are closed, and the same classes in the three
older packages.

| List of hostile edits | Rejected before | Rejected after |
| --- | ---: | ---: |
| Independent checker's top-K list, 130 | 95 | 105 |
| New list of 172 that must be refused | 65 | 172 |
| Page 130, directory 108, learned 73 and 30 | 130, 97, all | unchanged |

- Closed: `makoto_package.py` reduces `regenerate.py` to what it does for
  one package and pins that; the code in `paired_bench.rs` that chooses
  the reference is pinned; limits beside bindings are pinned
  (`GroupAdmission::full` and `admit`, `check_size`, `TreeRoot::decode`,
  `DirectoryRoot::validate`).
- Of the 25 edits of the checker's list still accepted: 12 harmless by
  the checker's report (not retested), 9 caught by other checks in
  `check.py` (run), 1 by `scripts/check_dependency_patches.py`, which
  `check.py` does not run, 2 do not build and 1 fails 36 crate tests
  (`max_query_groups: 1`; from the checker's log).
- Open: `frozen_block.py` accepts changes to `MAX_RAW`, `MAX_BLOCKS` and
  `MAX_DIRECTORY` in `crates/kasumi-frozen-run/src/lib.rs`. The 30 older
  `group_*` packages share one digest of what the regeneration script
  does for them, recorded as of today and not reviewed. The complete
  `check.py` ran on a private copy with milestone 63 included (exit 0,
  16,494 theorems), not on the live tree.
- Coordinator's own checks at 09:58: the undo patch reverses cleanly; the
  five `--check` self-tests (`page_decode`, `learned_field`,
  `directory_page`, `group_topk`, `frozen_block`) exit 0 on the live
  tree. Milestone 57 was sent the round 3 notes for its landing.

**Source-check hardening round 3 started 08:55 in `harden3/`** (the
round 2 agent resumed): closes the 9 gaps above in `group_topk.py` and
the general classes in `makoto_package.py`, without editing any crate.
Lands as `docs/makoto-port-source-checks/hardening-3-landed.patch`. The
9 test holes stay open until a kasumi-query writer is free. Usage 65% at
08:41.

**Owner's answer at about 07:55 on 2026-12-24: "Use it all"** (the week's
allowance; the 75% hold above no longer applies). Usage 60% at 07:58,
reset 2026-12-31 02:00 JST. When the allowance runs out every agent
stops where it is: each keeps `STATUS.md` in its scratch directory
(`m57/`, `m63/`, `m56check/`), and nothing is on the live tree until an
agent lands it with its undo patch.

**Milestone 57 (predicate program) started 08:05 in `m57/`**, sole writer
of `crates/kasumi-query`, compiler `v3`, told to land a small complete
step within about three hours and to keep cancellation checks and
charges exactly where the Rust has them. It lands as
`benchmarks/makoto-port/predicate-landed.patch`. It started before the
independent check of milestone 56 finished; a defect found there in the
top-K code would go to this agent.

**Full-suite rerun in the corrected harness started 08:10 by the
coordinator** (no agent): `/private/tmp/claude-501/s/929253801893/scratchpad/fullsuite/run.sh`
freezes the live tree (`frozen.sha256`), builds the kasumi-query test
binary in both profiles with the six features the harness campaign used
(`makoto-topk` not included), and runs every `bench_makoto` family in
seven processes per profile, two at a time, shipping first. Raw logs in
`fullsuite/campaign/`, loads in `campaign/load.txt`, progress in
`run.log`. Nothing from it is in the Kasumi tree yet: turn the logs into
`benchmarks/makoto-port/harness-full-{shipping,established}.txt` the way
`qharness/assemble.py` did and read them with `summarize.py`'s
`harness(pattern, "harness-full")`.

**Milestone 63 (frozen-run blocks) started 05:25 in `m63/`**, sole writer
of `crates/kasumi-frozen-run`, compiler `v3`. Milestones 57–62 all write
`crates/kasumi-query` and wait for the independent check of milestone 56
(the adoption of `v5` no longer holds them up; see above). Milestone 64 (log and root records) waits by the
inventory's own rule: after milestones 53 and 55 have run real workloads.

**Usage and queue at 03:06 on 2026-12-24:** 16% of the new week, 15
points in the first hour (three agents until 02:45 plus the account's
other sessions), so the week's allowance covers roughly ten more
agent-hours of this work at most. Two agents run (`m55check/`, `m56/`);
the coordinator holds at two. Queue in order as slots free: source-check
hardening (after the milestone 55 checker's mutation list is in
`docs/makoto-port-source-checks/`); independent check of milestone 56;
adoption of `v5` with the late-load word binding (after milestone 56
lands); compiler agent for the named-length byte scan and the signed
order result; full-suite rerun in the corrected harness; milestones
57–64. Waiting on the owner: whether proved release builds may let
generated C assume proven preconditions (removes the range guard in the
page parser and the `% len` fallback found in milestone 55).

**Disk at 02:50:** 139 GiB free after the coordinator deleted about
13 GB of finished agents' source copies in this session's scratch
(`tieload`, `review0006`, `qharness`, `pages`, `pagecheck`; results,
logs, binaries, `STATUS.md`, `compiler/v3` and `tieload/v4` kept) and
another session freed more. The session "Iroha release qualification"
reported the volume falling by 1–3 GiB a minute before that.

**If the usage limit stops everything (written before the reset):** 88% at 23:50 (79% at 22:24, so
about 6 points an hour), reset at 02:00 JST; the allowance may run out
shortly before that. Running at 23:55, nothing else: the reviewer of
`0006` (`review0006/`; `REVIEW.md` parts A–D, `0006a` and the
`clear_registers` fix `0007` with `FINDINGS.md` on disk; its shipping
measurement of seven processes was running) and **milestone 55, started
21:20** in `m55/` (implementer, sole writer of `crates/kasumi-kv`,
compiler `v3`; source, proofs, source check and documents in its private
copy; campaign started 23:45; not landed; lands as
`benchmarks/makoto-port/kv-directory-landed.patch`; needs an independent
checker afterwards). Each has a `STATUS.md` with exact commands and
works in a private copy, so the live trees stay consistent if they stop
mid-task. The coordinator's timer wakes it at 02:06 JST. Then, in order:
resume or restart whatever stopped from its `STATUS.md`; start milestone
56 (`kasumi-query`, the crate is free since 21:08; top-K over counts
first, one C call per batch, binding without zeroed buffers or copies;
benchmarks in the corrected harness); start the source-check hardening
agent (item 1 above); start the independent checker of milestone 55 when
it has landed; rerun the full suite in the corrected harness. Disk:
312 GiB free at 22:24 (96% full).

State of the Makoto checkout at 00:51 on 2026-12-24: `0004`, `0005` and
`0005a` are committed by the owner (`78e31657`); `0006`, `0006a` and
`0007` are applied uncommitted (see above).

## Resume here (written 12:50 on 2026-12-23)

The account's weekly usage limit reached 90% at 12:45 with the reset on
2026-12-30 03:00 JST. All agents were told to save and stop. The owner
has two open questions: how to spend the remaining usage, and whether to
commit the compiler fix in the Makoto checkout. Nothing is committed in
either repository.

**Milestone 53 is complete** (12:55): the independent checker found no
defect and wrote entry 53, the inventory, the gaps document, the
benchmark README, `summarize.py --pages` and corrections to `pages.md`.
It also added a placeholder entry 54. Its own results: 1,500,000
structured pages with 0 differences; regeneration reproduced; sanitizer
run of `page.c` on 150,000 pages clean; store suite 1,015 passed with
the feature and 1,007 without (two unrelated `node_disk` tests failed
once under load and passed alone); deployed-format tests pass with the
feature on; all 46 parser and decode medians reproduced within 0.02.
Open from it: no tool detects a weakened contract; the cause of the
missed write deadlines is not established (5 of 16 runs with Makoto
against 1 of 14, repeat on a quiet host before enabling the feature);
clippy and the deployed-format tests with the feature off were still
running, logs in
`/private/tmp/claude-501/s/487294313792/scratchpad/m53v/logs/`
(`clippy-test-utils*.log`, `off.log`; expect 4 and 6 passed). Delete
`m53v/target-dev` and `m53v/kasumi-frozen` afterwards.

Addendum at 14:30: the checker's clippy runs on `kasumi-store` with
`--all-targets --features test-utils`, with and without `makoto-pages`,
exit 0. The store's deployed-format tests pass with the feature off (4
of 4). The server's passed at about 14:40 (6 of 6, `exit server-off 0` in
`m53v/logs/off.log`), so every check of milestone 53 that the checker
planned has run. Its build directory is deleted; `m53v/kasumi-frozen`
(192 MB) can be deleted. Weekly usage was
92% at 14:30.

Compiler fix committed (15:20): another session, at the owner's request,
committed the four fix patches to `std-uint-and-bigint` in the Makoto
checkout as `6c100429`, on top of `941662f1`. The coordinator checked
that the commit's 16 files equal the tested tree byte for byte and that
the working tree is clean. Nothing is pushed. Wherever this file says
the four patches are uncommitted, that is superseded. `0004` still
applies on top; `0005` follows it. The nineteen `kamotsu` test files
have still not been run on this state.

Durable copies (15:00): the compiler patches with their notes, the
reviewer's acceptance script, generators and reproducers, the
regeneration result and the candidate compiler's build note are in
[makoto-port-compiler-patches](makoto-port-compiler-patches/README.md).
The compilers themselves, the frozen source copies and the campaign
logs exist only under the scratch directory. If it is gone, rebuild the
compilers from the patches and take new frozen copies.

Next actions, in order:

1. Read the final reports of the milestone 53 checker and the compiler
   author if they arrived. The compiler author's results are in
   `/private/tmp/claude-501/s/487294313792/scratchpad/cgen/patches/INDEX.txt`
   and `…/scratchpad/cgen/adoption/RESULTS.txt`.
2. Milestone 54 documents. Entry 54 in the plan and
   `benchmarks/makoto-port/learned.md` were written at 14:25 from the
   raw results (tables generated by
   `/private/tmp/claude-501/s/487294313792/scratchpad/m54c/report.py`).
   Still missing: a `summarize.py` option, a section in the benchmark
   README, the cause of the six shipping-profile results below Rust, an
   independent repeat of the implementer's test and proof counts, and
   the stale model size in `benchmarks/learned-scan/README.md`. The raw results are saved as `learned-established.txt`,
   `learned-shipping.txt` and `learned-load.txt` there (seven processes
   per profile, 68 cases; load 200–320). Medians of the paired CPU
   ratios:
   - Complete queries: 0.999–1.109 established, 0.999–1.141 shipping.
     `learned_query_miss` is the high one in both.
   - Established profile: median of all cases 1.305. Below 0.99 are only
     `merge_cost` (0.944) and the old scalar kernels of the `model`
     package that production no longer calls (0.286–0.710).
   - Shipping profile: median 1.158. Also below 0.99:
     `learned_windows_0` 0.732, `learned_windows_1` 0.765,
     `learned_predict_1_miss` 0.859, `learned_predict_1_range` 0.869,
     `learned_predict_2_point` 0.927, `merge_cost` 0.970. These are C
     calls that the shipping profile lets Rust inline on its side. The
     milestone is not at parity for those kernels in the profile that
     ships. Report that first.
   - The Lean agent's paragraph for the plan and its list of what is not
     proved are in the session transcript and in the README section
     "Learned field model".
3. The shipping-profile run of the whole query suite (4,150 cases, seven
   processes, milestone 52 frozen copy) finished at about 13:50. Raw
   lines are in `benchmarks/makoto-port/shipping-profile.txt` with
   `shipping-profile-load.txt`; the established-profile runs are
   `m52/campaign/full-N.log`. Medians of paired CPU ratios, per case:
   - All cases: median 1.000 in both profiles. Below 0.99: 856
     established, 872 shipping. Below 0.90: 715 and 678; these are mostly
     the `_c_` out-of-line C comparison kernels. 268 cases dropped by
     more than 0.05 in the shipping profile and 346 rose.
   - The 957 cases with `quer` in the name (complete queries): median
     1.000 in both. Below 0.99: 21 established, 47 shipping. Lowest in
     shipping: `word_query_overlap15` 0.917 (0.902–1.056, established
     1.006), `eligibility_query_mixed` 0.963, `range_values_query_mixed`
     0.964, `range_limit_query_dense` 0.965, `range_query_dense` 0.965
     (0.959–0.967, established 1.000), `range_rows_query_dense` 0.966.
   - So some complete queries that the established profile put at parity
     are 3–8% slower than Rust in the profile that ships. This is not in
     the plan or the benchmark README yet. Write it up, add a
     `summarize.py` input for the file, find the cause for the range and
     word queries, and lead future reports with the shipping profile.
4. Compiler patches `0004` (order loops call `memcmp` in release C,
   accepted, held) and `0005` (inline Rust compares 16 bytes first, held,
   needs an independent review: it changes the range checks of position
   loops and edits two existing tests) are in
   `…/scratchpad/cgen/patches/range-order/`. Neither is applied to the
   Makoto checkout. The candidate compiler in `…/scratchpad/compiler-v2`
   is a release build of `ae6d4a35` plus all six patches (kamotsu
   `44f17058…`, makotoc `335b98c1…`). See
   [the compiler notes](makoto-port-compiler-notes.md).
   The author's regeneration check (14:10, coordinator confirmed the
   hashes and the result file): all 32 Kasumi packages pass with the
   candidate in a scratch copy, with proofs, examples, mutation
   controls, native tests, release, verify and locked rebuild. No
   `inline.rs` would change. Two C files would:
   `crates/kasumi-query/makoto/offset/offset.c` and
   `crates/kasumi-store/makoto/pages/page.c`. See
   `…/scratchpad/cgen/adoption/RESULTS.txt`. Not done: the review of
   `0005`, the page package with the plain byte loop, and the cause of
   the small validator's drop from 0.99 to 0.78 in C. All agents are
   stopped. Two jobs of the milestone 53 checker (`m53v/clippy.sh`,
   `m53v/off.sh`) were still running at 14:10 and end on their own.
   Of the `kamotsu` test files beyond the emission suites, 38 of 57 ran
   on `bcaa7ddc` plus `0001`, `0002` and `0002a`: 37 passed, and
   `editable_registry` failed 2 tests only because of a symbolic link in
   the agent's setup (it passes on the real path). 19 files did not run,
   among them `soundness`, `services_soundness`, `uint_arithmetic` and
   `spec_casts`. None of these runs covers `0002b`, `0004` or `0005`.
   The list, logs and command are in `INDEX.txt`. Run them on the final
   state before the fix is committed.
5. Then adopt the candidate compiler for Kasumi: regenerate what changes,
   switch the page package to the plain byte loop
   (`benchmarks/makoto-port/pages-plain.patch`), and rerun its proofs,
   Lean model and benchmarks. After that milestones 55 and 56.

## State

- Milestones 1–52 are complete and described in the [plan](makoto-port.md).
  Nothing from the port is committed. Do not commit or push without a request.
- Milestone 52 (primary directory decisions, `kasumi-query`) closed on
  2026-12-23. The suite has 4,150 cases.
- **Usage limit.** At 11:20 on 2026-12-23 the account's weekly limit for
  all models stood at 71% used, with the reset on 2026-12-30 03:00 JST.
  Agents were cut to what finishes milestones 53 and 54. The owner has
  been asked how to spend the rest. Do not start milestone 55 or 56
  agents before that answer.
- Milestone 53 (ordered page decoder, `kasumi-store`) is implemented
  behind the opt-in feature `makoto-pages`, with its package, Lean proof
  and benchmarks. The implementer reports 1,535 obligations discharged,
  the parser alone at 0.581–1.040 times Rust in the shipping profile, the
  complete decode with SHA-256 at 0.954–1.007, and store reads at
  0.995–1.023. The feature stays off by default. An independent check
  and the documents are in progress (agent started 11:14). Interim
  result at 12:10: no defect found. Failure order verified by reading
  and by 1,500,000 structured pages with 0 differences. Regeneration
  reproduced (1,535 obligations, 21 examples, 17 controls, `page.c` byte
  for byte). Eight of ten new mutations rejected; the other two are a
  weaker contract with identical C, and a constant changed in source and
  contract together. The Lean source check misses exchanged parameters of
  `mark`, contract changes, edits to `page.c` and a removed `#[repr(C)]`.
  448 table cells recomputed from the raw logs with 0 mismatches. The
  missed write deadlines are plausibly the host, not established.
  Entry 53, the inventory, the gaps document, the benchmark README,
  `summarize.py --pages` and corrections to `pages.md` are written. Not
  yet run by the checker: the store test suite, the deployed-format
  tests, the sanitizer run and its own benchmark rerun. That agent
  works in the frozen copy
  `/private/tmp/claude-501/s/487294313792/scratchpad/m53v/kasumi-frozen`
  (taken 11:12:46). The plan has no entry 53 until it finishes.
- Milestone 54 (learned model, `kasumi-query`) is implemented under the
  existing `learned-scan` feature: package `makoto/field` (3,049
  obligations reported), binding `src/learned/field.rs`, the Rust
  reference kept for tests in `src/learned/reference.rs`. Its Lean proof
  (agent started 11:27) reported all four goals proved and registered at
  12:15: `Kasumi/LearnedFieldSource.lean`, `LearnedFieldMerge.lean`,
  `LearnedFieldFit.lean`, `LearnedField.lean` and
  `scripts/learned_field.py` (76 of 76 source changes rejected), with
  one import in `Kasumi.lean`, one name in `check.py`, 29 theorem names
  in `Audit.lean` and a README section. Main theorems in namespace
  `Kasumi.LearnedField`: `coverage`, `scan_sound`, `run_eq`, `scan_eq`,
  `plan_eq`, `run_valid`. The coordinator read four statements and found
  no `sorry`, `admit`, axiom or `native_decide`. The agent reports the
  library build, the axiom audit over 14,067 theorems and the kernel
  replay of the four modules as passing. The complete `check.py` run
  exited 0 at 11:48 (120 source checks, 305 jobs, 14,067 theorems
  audited, kernel replay; log in
  `/private/tmp/claude-501/s/487294313792/scratchpad/lean54/check.log`).
  The coordinator rebuilt `Kasumi.LearnedField` and reran
  `scripts/learned_field.py --check` at 12:25; both pass. The agent's
  final report, with the paragraph for the plan and the list of what is
  not proved, is in the session transcript; the README section "Learned
  field model" lists the host assumptions. The Lean phase is finished.
  Still owed for milestone 54: the campaign's shipping-profile half and
  entry 54 in the plan, the benchmark report `learned.md`, and
  `summarize.py`. Its benchmark campaign runs from
  the frozen copy
  `/private/tmp/claude-501/s/487294313792/scratchpad/m54c/kasumi-frozen`
  (taken 11:16:02), built and run by the coordinator with
  `m54c/build.sh est|ship` and `m54c/run-one.sh`. The sets are
  `bench_makoto_learned_steps`, `bench_makoto_learned_queries` and
  `bench_makoto_arithmetic`. Documents are not written yet.
- Milestone 55 was started and stopped at once on 2026-12-23. Nothing was
  changed. It waits for the usage decision and, better, for range
  comparison in the compiler, because validation compares keys in place.
- **Benchmark profile.** Milestone 53 found that the established profile
  (LTO off, 16 codegen units) favors Makoto in `kasumi-store`, because
  Rust's own helper calls are then not inlined. The coordinator is
  rerunning the query suite from the milestone 52 frozen copy in the
  shipping profile (thin LTO, one codegen unit):
  `/private/tmp/claude-501/s/487294313792/scratchpad/ship/build.sh`,
  binary `ship/bench-ship`. Compare with the seven `full-N.log` runs in
  `m52/campaign`. Lead future reports with the shipping profile.
- A compiler task is in progress on release code for loops over byte
  buffers. It works from a private copy of the committed Makoto revision.
  See [the compiler section](#compiler-changes-in-the-live-makoto-tree).
- **The fix for the committed compiler defects is applied to the Makoto
  working tree, uncommitted**, since 11:20 on 2026-12-23. The merge of
  `origin/master` was committed as `1b4cc96a` and HEAD is `125e5c01`.
  Neither changed the target files. The four patches (`0001`, `0002`,
  `0002a`, `0002b`) modify 12 tracked files and add 4. All 16 are
  byte-identical to the tree in
  `/private/tmp/claude-501/s/487294313792/scratchpad/land/src`, on which
  the `makoto-cgen` suite (239 library tests, 37 behaviour tests and
  eight other files) and `byte_loops` pass. The same run on `125e5c01`
  plus the patches also passes with 0 failures, and a compiler built
  from it gives the proved result on all five reproducers
  (`land/suite-merged.log`, 11:21–11:35). At 11:50 HEAD had moved to
  `ae6d4a35` through two unrelated Learn commits by other sessions, the
  16 files were still identical to the tested tree and uncommitted, and
  the big-integer session's `tests/behavior/bigint.rs` was in the working
  tree. To undo, reverse the
  four patches in reverse order with `git apply -R`. The committed
  revision is still defective until the owner commits the fix; that
  needs the owner's explicit request.
- The [inventory of remaining Rust](makoto-port-inventory.md) holds the
  roadmap for milestones 53–64. Production Rust totals 302,230 lines.
  The query crate is 16,690 of them. All Makoto code so far is in that crate.
- The [capability and gap analysis](makoto-port-language-gaps.md) was
  written without running the Makoto compiler. The compiler task is
  checking its claims about emitted code.

## Planned order

| Milestone | Crate | Depends on |
| --- | --- | --- |
| 52 Primary directory decisions | `kasumi-query` | Complete |
| 53 Ordered page decoder | `kasumi-store` | Implemented; independent check and documents in progress |
| 54 Learned model fit, prediction and windows | `kasumi-query` | Implemented; Lean proof, campaign and documents in progress |
| 55 KV directory page validation and search | `kasumi-kv` | The usage decision; range comparison in the compiler |
| 56 Top-K, sort and page cutoff | `kasumi-query` | The usage decision. The query crate is free now that milestone 54 is code complete |
| 57 Boolean predicate program | `kasumi-query` | Milestone 56 |
| 58 Sorted ID merges and intersections | `kasumi-query` | Byte-range comparison from the compiler task |

## Milestone 52: primary directory decisions

Scope, from the plan's next steps:

- [`CollectionIndexes::fallback_candidates`](../crates/kasumi-query/src/structured.rs),
  the logical ID arm. Each ID is checked for cancellation, then strict
  order, then the candidate limit, then workspace admission.
- [`QueryIndexes::indexed_candidate_ids_in`](../crates/kasumi-query/src/lib.rs),
  the all-records path. Each ID is checked for cancellation, strict order
  and the candidate limit. The result buffer then grows by saturating
  doubling from 32 slots up to the candidate limit. The new buffer is
  reserved before the old one is released. An unavailable source that
  lent any ID is a partial primary directory.
- Ordering is checked before the candidate limit on both paths. Stored
  leaf processing checks the limit after restriction.

Phases:

| Phase | Status |
| --- | --- |
| Makoto source, contracts, Rust integration, tests, benchmark cases, one sanity run | Done and reviewed |
| Lean proof, source correspondence and mutation controls | Done and reviewed |
| Seven-process benchmark campaign, summary tool and tables | Done and reviewed |
| Plan, package and verification documentation | Done and reviewed |

Result of the implementation phase:

- New package [`makoto/primary`](../crates/kasumi-query/makoto/primary)
  with `admit` (order, then limit, then growth) and `grow`. The binding is
  [`primary.rs`](../crates/kasumi-query/src/structured/posting/primary.rs).
  `rank::id` gained a contract that ties it to a recursive lexicographic
  order. Its generated code did not change.
- Tests passed with all features (437), `makoto-counts` (411) and
  defaults (218). All 30 packages regenerate byte for byte.
- The Lean phase added `GroupPrimary.lean` (75 theorems), its source
  model and `scripts/group_primary.py`, and repaired `group_leaf.py` and
  `query_api.py` for the changed sources. `check.py` passed on
  2026-12-22 at 23:16 with 119 source checks and 1,247 rejected mutations.
- Not proved: the generated C, the paging in `LogicalIds::visit`, and a
  single theorem that every ascending directory within the limit succeeds.
- One sanity process at load 220–285 showed set admission about 0.3 ns
  slower than Rust in three isolated cases. The cause is how the missing
  previous ID reaches Makoto. It is recorded as a compiler opportunity.
- The campaign measures from the source snapshot
  `/private/tmp/claude-501/s/487294313792/scratchpad/m52/kasumi-frozen`,
  taken 2026-12-22 22:45, because milestone 54 now edits the live crate.

Result of the campaign, measured at load averages of 222–294 on 24 cores:

- Complete queries measured 0.999–1.002 times Rust with one decision
  switched and 1.000–1.001 with all grouped operations switched.
- Adding IDs to the persistent set costs about 0.2–0.7 ns per ID. The
  inline step measured 0.955–0.968 on IDs with a long shared prefix. The
  binding passes an empty slice for a missing previous ID, which adds
  three ARM64 instructions. An optional borrowed slice in the inline
  emitter would remove it. Makoto 0.2 rejects `Option<&[u8]>` parameters
  with E0214.
- Open: `primary_append_mixed` (0.990) and
  `primary_finish_collect_walk_empty` (0.981) have no known cause.
  [primary.md](../benchmarks/makoto-port/primary.md) lists the cases to
  repeat on a quiet machine. The rows of the 3,735 earlier cases were
  remeasured under the same load. `before-primary.txt` keeps their
  earlier values.
- The repeat needs no rebuild while
  `/private/tmp/claude-501/s/487294313792/scratchpad/m52/bench-full`,
  `bench-long` and `run-one.sh` exist.

## Conventions for this work

- Both checkouts are shared. Other sessions build in `makoto/target` and
  may replace `target/release/{kamotsu,makotoc}` at any time. Do not use
  those binaries or the installed compiler for regeneration.
- Build a frozen compiler from a snapshot of the Makoto working tree
  with its own `CARGO_TARGET_DIR`. Milestone 52 uses
  `/private/tmp/claude-501/s/487294313792/scratchpad/m52/` for the
  snapshot and target. That location does not survive a reboot. Rebuild
  from the recorded Makoto revision and diff hash if it is missing.
- Before changing a package, run `regenerate.py` without `--write` for
  every package and confirm that the frozen compiler reproduces the
  checked-in Rust and C byte for byte.
- Only one agent edits `crates/kasumi-query` at a time. Builds in the
  shared target would otherwise compile another agent's unfinished code.
- The machine also runs unrelated builds. Record the load with each
  benchmark campaign and repeat any result near 1.0 with longer samples.
- For `kamotsu` and `regenerate.py` runs, set `XDG_CACHE_HOME` to an
  absolute directory of your own. The shared witness store
  `~/.cache/kamotsu/witnesses/v2` had about 228,000 entries on
  2026-12-23, and every run that stores a proof trims it under one
  machine-wide lock. `KAMOTSU_EVIDENCE_CACHE=off` does not cover that
  store. Do not set the variable for `lake` or Lean runs, and do not
  delete anything in the shared store.
- The big-integer session installs a toolchain built without the
  comparison-loop passes. Do not rely on the installed compiler having
  them.

## Reproduction

Run from the Kasumi root. The combined feature set and benchmark profile
are unchanged from milestone 51.

```sh
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export KAMOTSU_EVIDENCE_CACHE=off
cargo test --release --locked --offline -p kasumi-query --lib
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib
cargo test --release --locked --offline -p kasumi-query --features "$features" \
    --lib bench_makoto -- --ignored --nocapture --test-threads=1
cargo clippy --release --locked --offline -p kasumi-query --features "$features" \
    --lib --tests --no-deps -- -D warnings
cargo check --release --locked --offline -p kasumi-server --features "$features"
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py
```

## Open items

- `leaf_limit_walk_first` measured 0.993× Rust with longer samples in
  milestone 51. It has not been investigated further.
- `crates/kasumi-query/makoto/` holds 38 package directories. The
  [package index](../crates/kasumi-query/makoto/README.md) describes 29.
  The other twelve (executor, gate, independent, intersection,
  joint_cost, ordering, partition, residual_cost, savings, scatter,
  selector and slices) are a separate study of adaptive scan planning.
  Nothing builds or checks them and some changed on 2026-12-22. Leave
  them alone unless asked.
- The capability survey suspects that the export check accepts a
  `&[Vec<u8>]` parameter. The compiler task is checking this.
- Every Makoto path is opt-in. The amount of Rust will not fall until a
  feature becomes the default and its Rust reference is removed. That
  step needs the owner's decision for each feature.
- The load average was about 100 on 24 cores when milestones 52 and 53
  started. Repeat their benchmark campaigns on a quiet machine before
  relying on results close to 1.0.

## Compiler changes in the live Makoto tree

The compiler task finished its first phase on 2026-12-22 and left its
changes uncommitted in `/Users/mtakemiya/dev/makoto`. On 2026-12-23 at
07:33 another session's commit `bcaa7ddc` ("update makoto learn", branch
`std-uint-and-bigint`, no upstream) included all 18 files. The parent
`29652455` does not contain them. The changes:

- A common-prefix skip before loops that compare two byte ranges, in C and
  inline Rust (`crates/makoto-cgen/src/stream_prefix.rs`).
- Release loop rewrites are decided per loop in 0.2 packages (`profile.rs`,
  `emit.rs`).
- One entry test for data-dependent subscripts of search and append
  cursors, in C (`cursor_bounds.rs`).
- Exported slices whose elements own heap storage are refused (C0722).

The exact diff is
`/private/tmp/claude-501/s/487294313792/scratchpad/cgen/patches/rebased-f6fd65d3/combined.diff`.
`git apply -R` with that file removes it. Measured by the compiler agent
at load 250: ordering 36-byte keys that share 28 bytes went from 0.15 to
1.00 times Rust in C, and 0.15 to 1.10 in inline Rust.

Known defect in the committed state: the per-loop decision lets the
grouped slice comparison in `slice_compare.rs` return directly from a
0.2 function. A function that owns a `BigInt` or `BigUint` then skips
`mk_exit` and leaks the value. Results are correct. A minimal fix
(`return_scalar` in `emit.rs`) is prepared as a patch under
`/private/tmp/claude-501/s/487294313792/scratchpad/cgen/patches/leak-fix/`,
with an audit of every exit the new lowerings emit. It is not applied.
A merge of `origin/master` into `std-uint-and-bigint` was in progress in
the shared checkout on 2026-12-23 at 07:38, handled by the "Merge
conflicts resolution" session. Do not edit that checkout until the merge
commit exists. Then rebase the fix onto the merged `emit.rs` and
`emit_02.rs`, retest and apply it uncommitted. The big-integer session
qualifies its toolchain without these compiler files. It asked for a
test that counts live big-integer blocks across every early return the
new passes emit, and for the leak reproducer.

The independent review reported on 2026-12-23. Its material is under
`/private/tmp/claude-501/s/487294313792/scratchpad/cgen-review/`, and
`python3 repro/run.py` there reproduces the three defects from saved
compiler output. In the committed state (`bcaa7ddc`):

- **Wrong value.** The prefix skip mishandles a loop limit computed in
  `BigInt` or `BigUint`. A proved program with the contract
  `n <= k ==> result == 0` returns 3. The analysis in `stream_prefix.rs`
  treats a coercion like a plain use, so a sum kept modulo 2^64 stands in
  for the exact integer. C output only.
- **Build failure.** The skip emits inline Rust that does not compile
  when a limit is a `&mut usize`.
- **Leak.** As described above. The fix was reviewed and held up on
  2,440 functions.
- **Fault position.** If an equal iteration reads a third slice that is
  too short, inline Rust returns a value where the original panics. Only
  inputs outside the contract reach this. The fix must keep the fault.
- The cursor bounds change, the per-loop decision apart from the leak,
  and the export refusal had no mismatch in about 380,000 inputs.

The author's soundness series against `bcaa7ddc` is two patches under
`/private/tmp/claude-501/s/487294313792/scratchpad/cgen/patches/soundness/`,
with `commands.txt` and `repro/run.py MAKOTOC`. A compiler built with
it gives the proved result on all four reproducers. The landed one gives
3, 21, 100,000 kept blocks and a compile error.

The independent reviewer approved the series at 10:03 on 2026-12-23:
sound as far as tested, with no wrong value, leak, sanitizer report or
fault difference over about 32,000 generated functions and 3.5 million
inputs. The reviewer's own compiler is
`/private/tmp/claude-501/s/487294313792/scratchpad/cgen-review/bin/makotoc-ser`
and its one-command check is
`python3 -B /private/tmp/claude-501/s/487294313792/scratchpad/cgen-review/ser_repro/run.py MAKOTOC`.
Across 197 packages the series emits as many skips as the landed state.
Not tested: GCC, x86, big-endian and 32-bit targets, and the `kamotsu`
suites beyond the emission suites and `byte_loops`. Two follow-ups went
to the author as a test-only patch on top: two mutants that weaken the C
guard on extra reads survive the emission tests, and the specification
text reads as if a big-integer division or shift by a constant
qualified, which the code refuses.

The series is applied to the working tree, uncommitted, only after the
merge commit exists. At 10:05 the merge had no unmerged paths,
`.git/MERGE_HEAD` was still present, none of the 13 target files had
changed, and `git apply --check` passed. The big-integer session's two
acceptance tests in `tests/behavior/bigint.rs` pass unmodified with the
series and fail on `bcaa7ddc`. Committing the fix needs the owner's
explicit request.

A third patch, for the first-byte slowdown, is under
`/private/tmp/claude-501/s/487294313792/scratchpad/cgen/patches/early-mismatch/`
(`0003-run-one-iteration-before-the-prefix-skip.patch`, sha256
`72b02d5d…`). It applies on the soundness series and is reviewed
separately, after it. It runs one iteration of the source loop before
the skip and trusts that iteration only when every failed limit ends
the loop. The soundness series lands first and alone. The third patch
lands only after its own review and a paired comparison with Rust.

**The third patch is unsound and withdrawn** (found by the reviewer at
10:22 on 2026-12-23, reproduced by me). A loop whose condition is a
block that steps a cursor has its head emitted twice for the second
iteration, so a comparison is skipped. The proved library in
`/private/tmp/claude-501/s/487294313792/scratchpad/cgen-review/ear_repro/`
returns 3 where 2 is proved, in C and in inline Rust:
`python3 -B …/cgen-review/ear_repro/run.py MAKOTOC`. The soundness
series alone returns 2. The author has the reproducer and must show that
no source statement runs twice for any accepted loop shape, or refuse
the shape. The reviewer's full report on the patch is still to come.

**Both versions of the third patch are shelved** (decision at 11:45 on
2026-12-23). The reviewer's final report found no defect in the first
version other than the condition block that runs twice, in about 19,000
functions and 1.3 million inputs, and independent timings that
contradict the stated costs: in inline Rust it is slower than the landed
code in 11 or 12 of 12 loops for differences at bytes 2 to 9 of 16. The
reviewer also measured the landed skip itself at about 2 cycles slower
than before the change on a first-byte difference in both backends (4.0
against 2.0 cycles per call), against 13 where the old loop took 161 on
130 equal bytes. The author owes a recommendation on whether the skip
stays on by default. The reviewer's acceptance batch for any future
revision is `python3 -B …/cgen-review/ear_repro/run.py MAKOTOC` and
`…/cgen-review/accept.sh TREE NAME [SEEDS]`. Its report is summarized in
`cgen/patches/early-mismatch-v2/NOTES.txt`. The reviewer agent has
finished and can be resumed for the next patch. Separately, `rustc`
1.95.0 aborts at opt-level 3 on one generated inline Rust file
(`cgen-review/rustc_abort/m_ser.rs`); other versions compile it.

A restructured version that emits one whole iteration, then the skip,
then the loop is saved, unreviewed and held, as
`/private/tmp/claude-501/s/487294313792/scratchpad/cgen/patches/early-mismatch-v2/0003-v2-run-one-iteration-before-the-prefix-skip.patch`
(sha256 `0761206f…`, `NOTES.txt` beside it). It applies on `125e5c01`
plus the four landed patches but was tested only on `bcaa7ddc` plus
`0001` and `0002`, where the reproducer gives 2. Its author's own
measurements argue against landing it: on the page validator it is
slower than the soundness series except for a first-byte difference.

The candidate compiler in
`/private/tmp/claude-501/s/487294313792/scratchpad/compiler-v2` was
rebuilt at 09:55 on 2026-12-23 from `bcaa7ddc` with all three patches
(kamotsu `3fa051e1…`, makotoc `9e1f818f…`, see `SOURCE.txt` there). It
has the defect above and is marked with `DEFECTIVE.txt`. Do not use it.
The sound candidates are builds of the soundness series alone: the
reviewer's `cgen-review/bin/makotoc-ser` and the author's
`cgen/frozen/sound`. Milestones 53 and 54 use the milestone 52 compiler
(kamotsu `cba3e9f9…`, makotoc `346d3a4d…`), which predates all of these
changes. The build with the landed defects is kept in
`/private/tmp/claude-501/s/487294313792/scratchpad/cgen/compiler-landed`.

Open on this work:

- With the third patch a first-byte difference costs less than before
  the change (author's figures, load 233–260: 7.8 to 5.7 cycles in C,
  7.1 to 4.0 in inline Rust). A difference in the second or third byte
  is still slower than before the change by up to 2.2 cycles in inline
  Rust and 1.0 in C. Long shared prefixes cost more than in the landed
  state in C (136 bytes: 16.9 to 23.6 cycles) and far less than before
  the change (297). Not independently measured yet.
- The skip reaches none of the 40 packages' `inline.rs`, which is what
  the runtime uses. `offset::common` takes two whole slices and the
  older recognizer in `lexicographic.rs` matches it first, so
  `offset/inline.rs` is the same before the change, in the landed state
  and with every patch. Only `offset.c` changes. The earlier x0.47
  figure was the author's probe over ranges of one buffer, not Kasumi.
- On the author's page validator probe (sorted neighbours, short keys)
  the skip in inline Rust is below Rust in every arrangement measured:
  about x0.73 landed and x0.77–0.87 with the withdrawn third patch. The
  landed C is at x0.99–1.00. These are diagnostic figures from the
  author, not independently measured. The author's order of work is now:
  finish the restructured third patch, then find the cause of the inline
  Rust cost in the assembly and propose a change, then typed and mutable
  slices and optional slice parameters in inline Rust.
- One reported difference in the author's new batch (s904 f48, an
  out-of-range read of an empty slice in release C with bounds assumed)
  awaits the reviewer's ruling. The author reports that checked C and
  inline Rust keep the fault.
- The landing set is four patches against `bcaa7ddc`, applied in this
  order, all under
  `/private/tmp/claude-501/s/487294313792/scratchpad/cgen/patches/`:
  `soundness/0001-…` (`f4605116…`), `soundness/0002-…` (`42aaa56e…`),
  `extra-reads/0002a-test-the-guards-beside-a-skipped-prefix.patch`
  (`d653e4ac…`, tests for the C guard on extra reads, approved by the
  reviewer) and
  `skipped-faults/0002b-test-the-fault-check-of-a-skipped-prefix.patch`
  (`7859aa77…`, tests for constant shift amounts and divisors and one
  corrected specification sentence, checked by me, not by the reviewer).
  The last two change no compiler code. Each directory has a
  `commands.txt` with file hashes and a `mutants.sh`. A clean tree with
  all four is in `/private/tmp/claude-501/s/487294313792/scratchpad/land/src`;
  the `makoto-cgen` suite and `byte_loops` run there, log in
  `land/suite.log`.
- The reviewer confirmed that s904 f48 and s905 f45 lose no defined
  fault.
- The full integration suites ran before the rebase onto the big-integer
  commit. They are being rerun on the landed state.
- With the new compiler, `offset` no longer regenerates byte for byte.
  The unwired `slices` package also changes. No Kasumi package has been
  regenerated with it. Milestones 52–54 use the earlier frozen compilers.
- Typed and mutable slices in inline Rust have a design note only.

## Interruption on 2026-12-23

All agents stopped at about 00:40 when the weekly model limit was
reached. They were resumed at 07:35 with their earlier context. None of
their background processes survived. The work on disk at that point:

- Milestone 53 had its package, build step, binding, tests and
  benchmark files in `crates/kasumi-store` and was running end-to-end
  benchmarks.
- Milestone 54 had prototypes only, under
  `/private/tmp/claude-501/s/487294313792/scratchpad/m54/exp`. It had not
  edited the live crate. Its prototype measured 0.49–0.71 times Rust on
  some fits.
- The compiler follow-up had a candidate compiler in
  `/private/tmp/claude-501/s/487294313792/scratchpad/compiler-v2` and an
  unlanded fix for the first-byte slowdown.
- The independent review had fuzzers and logs in
  `/private/tmp/claude-501/s/487294313792/scratchpad/cgen-review`.

A repeat of the milestone 52 primary set ran from 07:34 to 07:39 at
load averages of 17–95. It is recorded in
[primary.md](../benchmarks/makoto-port/primary.md#repeat-at-lower-load)
and `primary-quiet.txt`, with `summarize.py --primary-quiet`. Eight of
388 production cases were outside 0.99–1.01: the two set admission
inputs (0.957 and 0.960), `finish_collect_walk_empty` (0.980),
`collect_walk_large_over` (0.985) and four that favor Makoto. The 64
cases that had left the band only in the longer samples were inside it.
A repeat on a machine with no other load is still open.

## Next task

Finish milestones 53 and 54 and the compiler task. Each implementation is followed by a Lean proof, then a
seven-process campaign measured from a source snapshot, then
documentation. Start milestone 55 when milestone 53 has a working build
step and harness. Start milestone 56 when milestone 54 is code complete.

The project still needs one frozen compiler for all work. The milestone
52 compiler was built from the Makoto working tree as it stood on
2026-12-22 20:50, including other sessions' uncommitted changes. The
compiler task builds from the committed revision alone. Reconcile them
when the compiler task delivers its patches, and confirm that the result
reproduces every generated file.
