# Milestone 61 (joint count table, `makoto-joint`): independent check, own results

**This check is partial.** All five stages were reached. What was not checked is listed at the end of stage 4.

- Checker: an agent that did not write the milestone. The implementer's report and entry 61 of the plan are not read before stage 4.
- Frozen copy: `/private/tmp/claude-501/s/929253801893/scratchpad/m61check/src` (rsync of the live tree, 2026-12-24 17:30, without `target`, `.git`, `.lake`). Hashes of the joint files: `/private/tmp/claude-501/s/929253801893/scratchpad/m61check/frozen-sha256.txt`.
- "Measured" below means that I ran it. "Read" means that I read the source and ran nothing.

## Stage 1. Reading (nothing in this section was run)

Files read: `makoto/joint/src/joint.{mkt,spec.mkt}`, `inline.rs`, `README.md` of the package, `src/joint_counts.rs`, `src/joint_counts/{makoto,table,paired}.rs`, `makoto/bench.rs`, and the callers in `src/structured.rs` and `src/group_counts.rs`. The Lean proofs and the generated C were not read.

**Do the contracts state what each kernel decides?** Yes, for all 13 functions. None states only a bound.

| Kernel | Contract |
| --- | --- |
| `rebuild` | `<==>` on the decision |
| `others`, `highest` | exact word |
| `place` | exact: `known` below 8, else the first class with total 0, else 8 |
| `load` | success `<==>`; every copied cell and each row total as a sum; unchanged on failure |
| `open`, `close` | success `<==>`; every word of the table |
| `add`, `remove` | exact result code; every word of table, totals and ranks |
| `shift` | success `<==>`; every word of table and totals |
| `fold_row` | exact nine sums and the next mask |
| `settle` | exact total and every one of the 64 bins |
| `fold_class` | exact mask, `matched` and all 64 bins; unchanged when there is no such class |

Limits of these contracts: sums are modulo 2^64. `add` takes the rank from the caller, so "the number of smaller keys" is a duty of Rust and not of the contract. Finding a row or class by key is also Rust.

**Does production run Rust instead of the port with the feature on?**

- Changes, `should_build` and queries: no. Outside tests `Kept` is `makoto::JointTable`, and `table.rs` has no other branch. No architecture or size fallback was found.
- New tables: **partly yes, by design.** `JointTable::build` calls the whole Rust `JointCounts::build` (choice of fields, join by ID, all counts, class totals from `posting.len()`) and the port only copies the counts and adds row totals (`load`). The first ranks are also set in Rust. The package README says this.
- The choice between both forms (`paired.rs`) exists only in test builds.

**Work that the port does and Rust does not**

- New table: one more allocation (72 bytes a row, at most 4,608) and one more pass over all counts, after the complete Rust build. The port therefore cannot be faster than Rust here.
- First change of a published table: the copy has 72 bytes a row instead of 64. The struct itself is smaller (ranks 8 bytes, Rust `order` 64).
- Each change: one more word (the row total).
- A change that brings the first document of a class: key comparisons for its rank at every such change. Rust only sets a flag and orders the classes once for each batch in `bind_order`. The port compares the keys in `bind_order` again.
- A new row: `push` and then `open` moves the later rows (Rust: `Vec::insert`, the same move).
- Query: nothing before the first row. After the last one, `settle` puts eight sums in key order.
- In return the port does not need the sum over the 64 bins (`matched`), or the scan for an empty row on removal.

**Flag reads and memory charges**

- The flag is read before each operand and once before each selected row or class, in both forms. The port takes the highest member first, Rust the lowest. The number of reads and the result are the same.
- Neither form charges memory for the table. `check_size` calls have the same order and arguments.
- Error order in `update` and `change` (filter key, then group key) is the same in both.

No difference in results was found by reading. One case was followed by hand: a move whose old class has one document or whose new class has none. Rust does it in one step, the port with `remove` and `add`. Both end with the same table for a consistent table.

## Stage 2(b), first half: the source check on a disconnected port (measured)

Planted in a second copy (`m61check/mut`): in `src/joint_counts.rs`, `use makoto::JointTable as Kept;` under `all(not(test), feature = "makoto-joint")` became `use JointCounts as Kept;`. The production library then runs Rust with the feature on.

- `check()` of `verification/lean/scripts/joint_table.py`, called directly without its self test: unchanged copy **accepted** (19.7 s), disconnected copy **rejected** ("joint_counts.rs changed, its digest is now ..."). The rejection comes from the digest of the whole file. This edit is also one of the script's own listed mutations, so it is not a hard test.

## Two points from the coordinator, by reading (not run)

- **`new_class` and `class_to_new` in a batch: confirmed.** `compare_inputs` runs every case once on both states before timing, and the batch cases insert and then remove the same class. Both forms keep the key of a class at total 0, so every timed insertion finds the key and never calls `place`. The two `batch` cases measure a class that becomes used again, on both sides alike. The `published` cases start from the unchanged table each time and do measure the first placement.
- Comparison with a new table: see the next section.
- **Random changes, comparison with a new table: confirmed, 60 checkpoints and not 3,600.** `random_changes_keep_both_forms_equal_to_a_new_table` has 6 seeds with 600 steps each. After each of the 3,600 changes it compares the port with the Rust table, word for word. `compare_sums`, which builds a new table and counts the documents, runs only if `step % 60 == 59`, so 10 times a seed. It compares the new table with the kept one only through the sums of the filters, not word for word.

## Hostile edits against the source check (measured, source check only)

Each edit was applied alone, in memory, and every check of `joint_table.py` that reads the edited file was run (`m61check/hostile.py`, log `hostile.log`). The unchanged tree is accepted. "Accepted" means that this script did not notice. Whether another script of `verification/lean/check.py` pins the same text was **not** checked. Whether the crate tests notice is recorded separately below, if it was reached.

| Edit | Origin | Script |
| --- | --- | --- |
| C1 `src/lib.rs:1055` without `disk_ids.is_none()` | coordinator | **accepted** |
| C2 `src/structured.rs:1383` limit `>` to `>=` | coordinator | **accepted** |
| C3 `src/paired_bench.rs:441` measures `[&control, &rust]` | coordinator | **accepted** |
| H1 `scalar.rs` `indexed_values`: index keys lose the kind of the field | own | **accepted** |
| H2 `structured.rs` `record_value`: null of an archived record reads as absent | own | **accepted** |
| H3 `group_counts/classify.rs`: class limit 8 to 7 | own | **accepted** (by reading: a build with the feature stops at the `const` assertion in `makoto.rs`) |
| H4 `MAX_FILTER_IN_VALUES` 256 to 255 | own | rejected |
| H5 `joint_calls.rs` no longer compares the calls | own | rejected |
| H6 `joint_calls.rs` tries no cancellation | own | rejected |
| H7 `paired_bench.rs`: ratio times 1.1 | own | **accepted** |
| H8 contract of `settle`: total only bounded | own | rejected |
| H9 contract of `add`: totals of lower classes free | own | rejected |
| H10 workspace dependency turns the feature on | own | rejected |

All three predictions of the coordinator hold for the script. Own edits: 6 rejected, 4 accepted. The package, its contracts, the binding and its tests are pinned. What is open: functions beside the pinned ones that decide which queries reach the table and which keys it gets, and the measuring half of `paired_bench.rs`, so the script does not protect the published ratios.
- Addition to C2, by reading: `predicate_program.py` also pins `plan` in `structured.rs`, so the whole suite would probably reject C2. For C1 and C3 a search of the other scripts found nothing that names the edited places.

## Stage 2(a). Crate tests, shipping profile, feature on (measured)

`cargo test --release --locked --offline -p kasumi-query --features makoto-joint --no-fail-fast` in the frozen copy: exit 0, **236 passed, 0 failed, 9 ignored** (8 in the library, one in `posting_residency`). Library 223, `joint_calls` 2, `joint_table` 2, `output_allocation` 4, `predicate_cancellation` 4, `topk_cancellation` 1. Build 10 min 30 s at load 226 to 406. Logs `/private/tmp/claude-501/s/929253801893/scratchpad/m61check/build.log`, `tests-on.log`. The feature-off tests were not run by me.

## Stage 2(b), second half: crate tests on the disconnected copy (measured)

The second copy had the disconnection and, in the same build, C1, C2 and C3. Same command and profile, exit 101. Log `/private/tmp/claude-501/s/929253801893/scratchpad/m61check/tests-mut.log`.

- **Disconnection: noticed.** Both tests of `tests/joint_calls.rs` fail (lines 214 and 274: the expected calls of the compiled functions are missing). The 223 library tests cannot see it, because a test build has another table module, and `tests/joint_table.rs` passes, because both forms give the same results. So `joint_calls.rs` is the only test that notices. The compiler also gives 25 warnings, mostly unused functions.
- **C1: noticed** by `joint_counts::tests::selected_external_posting_restricts_group_counts` (`tests.rs:357`), the only library test that failed. The attribution is by reading: none of the other edits touches an external posting.
- **C2: not noticed.** No test of the crate failed for it, so none tries exactly 256 operands.
- **C3: not noticed**, as expected: no test looks at what is measured.
- Addition to C2 (measured): `check()` of `predicate_program.py` **rejects** the copy with C2 ("fn plan_condition changed"). So C2 passes `joint_table.py` and the crate tests, but not the whole suite of scripts.

## Stage 3. Paired benchmark, shipping profile (measured)

Three processes, not seven. Workspace release profile (thin LTO, one codegen unit), frozen copy, binary SHA-256 `dfbee53f...7ae88`, 4 warm-up and 30 measured pairs, alternating. Load 356 at the start and 241 at the end. During most of process 1 my own build of the disconnected copy was also running. Ratio is Rust time divided by Makoto time (above 1: Makoto faster), median of the three processes for each case, geometric mean for each group. Raw: `joint-independent-bench-{1,2,3}.txt`, all cases below 1 in `joint-independent-bench-summary.txt`.

| Group | Cases | Ratio | Each process | Control | Lowest | Cases below 1.00 |
| --- | --- | --- | --- | --- | --- | --- |
| Sum over rows | 52 | **1.086** | 1.087 1.084 1.087 | 1.000 | 0.970 | 7 |
| Sum over classes | 44 | **1.084** | 1.083 1.084 1.085 | 1.000 | 0.887 | 5 |
| Change in a batch | 28 | **0.890** | 0.890 0.889 0.889 | 1.000 | 0.761 | 28 of 28 |
| Change of a published table | 28 | 1.013, **not resolved** | 0.993 1.014 1.112 | 1.000 | 0.892 | 14 |
| Complete write | 6 | **0.988** | 0.986 0.986 0.993 | 1.000 | 0.977 | 6 of 6 |
| New table | 2 | **0.986** | 0.989 0.986 0.986 | 1.000 | 0.981 | 2 of 2 |
| Complete query | 5 | 1.003 | 1.002 1.003 1.002 | 1.000 | 0.999 | 1 (`joint_ready` 0.999) |

Every case below 1.00:

- Sum over rows: 64x3 all 0.970, 32x8 all 0.987, 48x2 all 0.992, 64x3 not_half 0.994, 48x2 half 0.997, 48x2 not_half 0.997, 64x3 half 0.999.
- Sum over classes: 9x8 not_one 0.887, 9x8 all 0.959, 9x8 not_half 0.962, 9x8 half 0.967, 3x2 not_one 0.992.
- Batch: `class_to_new` 0.761 to 0.776, `new_class` 0.778 to 0.802, `class` 0.841 to 0.893, `new_first_row` 0.904 to 0.940, `new_last_row` 0.944 to 0.969, `row` 0.951 to 0.982, `insert` 0.958 to 0.997, each over the four table sizes.
- Published: `class` 0.892 to 0.942 (all four sizes), `insert` 3x2 0.920 and 32x7 0.971, `row` 32x7 0.987 and 63x7 0.988, `new_first_row` 3x2 0.972, 8x3 0.979 and 63x7 0.991, `new_last_row` 3x2 0.986, 63x7 0.988 and 8x3 0.989.
- Write: 63x7 class 0.977, 63x7 new_row 0.981, 8x3 new_row 0.989, 63x7 row 0.990, 8x3 class 0.994, 8x3 row 0.996.
- New table: 8x3 0.981, 63x7 0.992.

So Makoto is faster for the sums, slower for every change in a batch, slightly slower for writes and new tables, and equal for complete queries.

**The published group.** All cases of process 3 lie above those of processes 1 and 2 (for example 3x2 insert 0.920, 0.913, 1.149), and one case of process 1 is 0.648. Three processes do not settle its sign.

**What the control shows.** `compare_inputs` times the same Rust state with the same machine code for the control. It is 1.000 almost by construction. It cannot show a bias from where the two tables lie in memory, which is the likely (not tested) reason for the spread in the published group.

**Harness, by reading.**

- Folds, changes and new tables call `JointCounts` directly, which is the code of a feature-off build. Queries and writes go through the enum of the test build (`paired.rs`), an extra `match` on both sides that neither library build has.
- Everything the port adds is timed: ranks, `bind_order` and the copy and release of a published table, and `load` with its allocation for a new table (after the complete Rust build, also in the port's time).
- The fold cases return only the total and the first two bins, on both sides. A caller uses all of them.
- Batch `new_class` and `class_to_new` measure a class that is used again and not a new key (see above). A run with a fresh key for each pair was not made.

## Stage 4. The implementer's report against these results

Read only now: `benchmarks/makoto-port/joint-table.md` and entry 61 of `docs/makoto-port.md`.

**Contradicted**

1. Entry 61: "The tests compare the port with the Rust table and with a new table after each of 3,600 random changes ... and with a count of the documents". Only the comparison with the Rust table runs after each change. The new table, the cancellations at each read and the count of the documents run at **60** checkpoints (every 60th change), and the new table is compared through filter sums only.
2. Report: safe Rust with the same layout "is as fast or faster: against it the port has 1.020× on rows". On rows the port is faster by its own figure, by about 2% (I measured 1.022, with 49 of 52 cases above 1). Entry 61 calls 1.020 "the same". For classes (0.963 here, 0.960 there) and changes in a batch (0.957 here, 0.946 there) the statement holds.

**Not contradicted, but the text says less than it should**

3. Batch `new_class` and `class_to_new` are described as bringing "a new class". By reading they measure a class whose key the table still has at zero documents.
4. The batch cases never call `bind_order`. The Rust table puts off ordering its classes until then, so that cost is not in the Rust time, while the port's ranks are in its own. For the two class cases the 0.76 to 0.80 is therefore the worst view of the port. The published cases contain both sides' full cost.
5. "1.001× with the copy of a published table": my three processes gave 0.993, 1.014 and 1.112. The controls near 1.000 cannot show this kind of spread (see stage 3). Read it as "no measurable difference in the mean", not as three digits.
6. "Of 65 further edits it rejects 52", with the accepted ones described as harmless. Of my 10 it rejects 6, and it accepts the coordinator's 3. Accepted edits include one that changes results (C1, seen by a crate test), one that no crate test sees (C2, seen by another script) and two that falsify the measurement (C3, H7). The report does not say that the measuring code is unprotected.

**Confirmed by my measurements**

- Sums 1.088 and 1.086 (here 1.086 and 1.084), batch 0.884 (0.890), writes 0.987 (0.988), queries 1.002 (1.003), lowest case 0.761 (0.761). Cases below one: 65 of 165 there, 63 of 165 here.
- Instructions, nearly the same numbers: 63 of 64 rows 6,733 against 2,411, safe Rust 2,385; new class 1,499 against 1,112; a move between classes 32 more.
- 223 library tests with the feature on. `joint_calls.rs` fails for a disconnected port.

**Confirmed by reading**

- The same number and places of flag reads, no reservation, no work before the first read in a query, nine C functions and four inline ones, exact contracts, the join stays in Rust, 23 pinned Rust functions.

**Not checked by me**

- 954 obligations, 77 examples, 62 rejected mutations, equal C from v3 and v6: `regenerate.py --joint` was not run.
- The Lean proofs and their statements.
- The profile with LTO off and 16 units.
- 218 tests without the feature and 488 with all features.
- The self test of `joint_table.py` (67 tokens, 240 edits).
- The remarks on the machine code (no bounds check, no division, pairs of additions).
- Why `shift` costs 7 to 11 ns more.

## Batch changes with a class key that the table does not have (measured)

Separate copy whose benchmark has two more cases (`joint-independent-fresh-class.patch`, raw `joint-independent-fresh-class.txt`). With seven classes in use one place is free, and two keys take it from each other, so every insertion places a new key. Shipping profile, three processes, load 205 to 233, the old cases in the same processes. Batch only. Medians of three:

| Case | 32x7 old key | 32x7 fresh key | 63x7 old key | 63x7 fresh key |
| --- | --- | --- | --- | --- |
| A document of a new class (`new_class`, `fresh_class`) | 0.769 | **0.785** | 0.779 | **0.796** |
| A document moves to a new class (`class_to_new`, `class_to_fresh`) | 0.762 | **0.851** | 0.770 | **0.859** |

So the published cases do measure a reactivated key, and a real first placement is less bad for the port: 1 to 2 points for an insertion, 9 points for a move. The port is still slower in all of them (24 to 31 ns more for each change in the old cases, 24 to 30 ns in the new ones, from the medians of each process). The conclusion of the report does not change. For tables of 2 and 3 classes this was not measured.

## Stage 5. Flag reads, document reads and reservations (measured)

`benchmarks/makoto-port/joint-sequences.sh` from the frozen copy (its target directory was seeded with my build of the dependencies to save time). Library without `cfg(test)`, shipping profile, 5 tables, 3 generations, 38 filters each, whole and cancelled at every event.

- Without and with `makoto-joint`: **identical**, 186,018 lines, SHA-256 `2e687a6c1a26883e96fe830ef9a05b2a4a69fc7e417998e6056e8245c7e655ac` for both. 176,819 flag reads in whole queries, 6,698 of them in the table. These are the figures of the report.
- Limits, by reading: the log names the file of a flag read and not the line, and the script writes the port's file name as that of the Rust file. It covers queries on small keys and not writes, and the limit on candidates is not varied.
- The hostile edits of this stage were run earlier (see above).
- The two executables differ as they should: the one with the feature has 9 `makoto_6kasumi_5joint` symbols and the one without has none.

All build directories of this check were deleted. The 20 joint files of the live tree still had the hashes of the frozen copy at the end.
