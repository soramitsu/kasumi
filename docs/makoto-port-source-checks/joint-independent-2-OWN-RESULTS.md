# Milestone 61, second independent check: own results

## Verdict

Shipping profile first; every number is my own measurement unless a line says otherwise. All timings ran on a loaded machine. **Milestone 61 is correct as far as I could test it, but it should not be called
checked before the first three items of the fix list are closed.** It gives no speed to a whole query. Writes lose up to
1.7 percent in the milestone's harness (8.2); two separate executables neither confirm nor exclude that (8.1).

**Confirmed**

- Regeneration with v6: 954 obligations, 77 examples, 62 rejected changes, C and inline Rust byte for byte.
- The complete `check.py` from an empty `.lake`: exit 0. No axioms beyond the standard three.
- Tests: 229 passed with the feature off, 236 with it on, 501 with all features, none failed, parallel and on one thread.
- Feature off against on in a build without `cfg(test)`: no result, error, reservation, charge or number of flag reads differs in 55,052 queries, 159,835 cancelled and 10,296 refused runs and 2,416 writes. The
  longest wait between two flag reads is the same (1.005).
- The implementer's shipping table: every group within 0.004 of mine, except changes of a published table.
- That the gain is the layout's: against safe Rust with the same layout the port has 1.002 on rows and 0.963 on classes when the caller uses every bin, and 0.944 on changes in a batch.
- Whole library, feature off against on: no gain and no loss can be shown. Queries 0.994 (control 1.010), writes 0.996 (0.994), index builds 0.982 (0.998); none of 31 cases has a direction. The port
  retires 0.2 percent fewer instructions in queries, 0.3 percent more in writes and 1.2 percent more in builds (8.1).

**Wrong in the implementer's report** (all in 9.2)

- "Change of a published table 1.001×" is an accident of the memory allocator. At equal allocator levels `class`, `row` and `insert` are slower in all twelve cases, 0.857 to 0.989 (8.7).
- Entry 61 presents the invariant after each change and the order of the ranks as proved. Lean proves them for single contracts with the right rank given. The binding's rank, a whole change and the totals of a new table are not
  proved.
- The correction taken over from the first check is half right: at the end of a write both sides bind, not only Rust.

**What must change before the milestone can be called checked**

Each item names the cause: **port** (more instructions or cycles than Rust needs for the same work), **layout** (safe Rust with the same layout pays it too), **harness**, **proof**, **test** or **source check**.
`H` stands for `cargo test --release --locked --offline -p kasumi-query --features makoto-joint --lib NAME -- --ignored --nocapture --test-threads=1`.

1. **Harness: changes of a published table.** Case `joint_update_published_32x7_class`. `H` with NAME `bench_makoto_joint_updates` in at least seven processes, then `python3 joint-independent-2-modes.py
   'published_32x7_class' FILES`. Rust executes 2,255, 2,322 or 2,389 instructions depending on the process (141, 145, 174 ns), the port always 2,326 (158 ns). So the ratio is 0.89 or 1.10. Give both sides an allocator with one
   path, print the instruction counts per process, and time the control against a second table. Then correct 1.001 in the report and in entry 61.
2. **Proof, and the text of entry 61: rank, whole change, totals.** `joint-independent-2-check.lean` shows a table for which `Add` and `Holds` hold with a wrong rank. Either prove that the binding's rank is `place lt key`,
   that find, open, choose, add and close together keep `Holds` and the order, and that a new table's totals are its sums, or say in entry 61 that these are tested only.
3. **Test: Rust compared with Rust.** Defect 51 (the test build makes the Rust table for both sides) passes all 236 tests. Assert in `random_changes_keep_both_forms_equal_to_a_new_table` that one side is the port.
4. **Port: a move between two classes in use**, `joint_update_batch_*_class`: 0.845, 0.861, 0.873, 0.886 on the four sizes. `H` with NAME `bench_makoto_joint_updates`. Only 32 instructions more than today's Rust (797 against
   765 on 3x2) but 13 to 18 percent more cycles, and 0.773 to 0.878 against safe Rust with the same layout. So it is not the amount of work. The cause is not found.
5. **Port: 23 to 50 instructions of call and conversion in every change** against safe Rust with the same layout, for example `insert` 3x2 589 against 566 (0.924), `row` 63x7 1,493 against 1,463 (0.951). Same command.
6. **Port: class groups on tables of 3 to 9 rows**, worst `joint_fold_classes_9x8_not_one` 0.886 (0.900 with every bin used), 1,463 against 1,280 instructions, and 0.803 (0.827) against safe Rust, 1,247. `H` with NAME
   `bench_makoto_joint_folds`.
7. **Layout: a class that comes into use**, `joint_update_batch_*_new_class` 0.778 to 0.800 and `_class_to_new` 0.761 to 0.769. Safe Rust with the same layout pays the same (1,499 against 1,515 instructions on 63x7). It buys the cheap
   binding: with both bindings timed the port has 1.004 to 1.632 for a really new class (`joint-independent-2-bench.patch`, NAME `bench_makoto_joint_fresh`). The report should show this pair of numbers together.
8. **Layout: rows of 72 bytes.** From 57 rows on a table's copy no longer fits into 4,096 bytes and the two allocations take 977 instead of 845 instructions (`joint-independent-2-alloc-table.c`, measured for 63 rows).
9. **Harness: a batch case with the binding of both sides**, and the class keys really new. The patch has both.
10. **Test: two holes.** Defect 34 (the flag is read after a row, not before) and defect 52 (a changed table is never bound) pass all 236 tests; only the digest in `joint_table.py` stops them.
11. **Source check: `summarize.py` is not pinned.** `python3 -I joint-independent-2-edits-more.py TREE N10` puts the best process in place of the median and is accepted. Everything else that nothing stopped on my frozen tree is refused by
   the live checks since the hardening (7.1): 13 of 13 hostile edits, and 11 of 12 new ones.
12. **Text of the report:** "the generated C keeps guards" should read "the machine code"; the C has them in `add`, `remove` and `shift` as well. The statement on 65 further edits should say that they are the implementer's.

**Every case below 1.00 against today's Rust in the milestone's harness, shipping** (58 of 165; 44 of them slower with a clear direction, see 8.2)

- **Change of an owned table, 28 cases:** 32x7_class_to_new 0.761, 8x3_class_to_new 0.768, 3x2_class_to_new 0.769, 63x7_class_to_new 0.769, 32x7_new_class 0.778, 63x7_new_class 0.790,
  3x2_new_class 0.792, 8x3_new_class 0.800, 3x2_class 0.845, 8x3_class 0.861, 32x7_class 0.873, 63x7_class 0.886, 8x3_new_first_row 0.897, 8x3_row 0.915, 3x2_insert 0.917, 32x7_new_first_row
  0.920, 63x7_new_first_row 0.933, 3x2_new_first_row 0.940, 8x3_new_last_row 0.944, 3x2_new_last_row 0.945, 3x2_row 0.949, 32x7_insert 0.951, 32x7_new_last_row 0.955, 63x7_row 0.964,
  63x7_new_last_row 0.965, 32x7_row 0.972, 8x3_insert 0.985, 63x7_insert 0.993
- **Change of a published table (allocator levels not separated), 10 cases:** 3x2_class 0.919, 3x2_insert 0.942, 63x7_insert 0.944, 8x3_class 0.947, 63x7_class 0.949, 3x2_new_first_row
  0.984, 8x3_new_first_row 0.984, 3x2_new_last_row 0.993, 63x7_new_last_row 0.993, 63x7_new_first_row 0.994
- **Row groups, 6 cases:** 64x3_all 0.970, 48x2_all 0.989, 48x2_half 0.996, 48x2_not_half 0.996, 64x3_half 0.997, 64x3_not_half 0.998
- **Class groups, 5 cases:** 9x8_not_one 0.886, 9x8_all 0.958, 9x8_not_half 0.964, 9x8_half 0.968, 3x2_not_one 0.990
- **Complete write, 6 cases:** 63x7_class 0.983, 63x7_row 0.983, 63x7_new_row 0.984, 8x3_new_row 0.985, 8x3_class 0.997, 8x3_row 0.998
- **New table, 2 cases:** 8x3 0.986, 63x7 0.992
- **Complete query, 1 cases:** eq 0.998

**Against safe Rust with the same layout** (93 of 152; 71 clearly slower)

- **Change of an owned table, 26 cases:** 3x2_class 0.773, 8x3_class 0.828, 32x7_class 0.845, 63x7_class 0.878, 8x3_row 0.922, 3x2_insert 0.924, 32x7_insert 0.929, 3x2_class_to_new 0.945,
  63x7_row 0.951, 3x2_new_first_row 0.959, 8x3_new_first_row 0.959, 3x2_new_last_row 0.960, 3x2_row 0.960, 8x3_new_last_row 0.964, 32x7_class_to_new 0.966, 8x3_insert 0.966,
  32x7_new_first_row 0.967, 63x7_class_to_new 0.969, 63x7_new_last_row 0.970, 32x7_row 0.971, 32x7_new_last_row 0.973, 63x7_new_first_row 0.973, 63x7_insert 0.974, 8x3_new_class 0.981,
  3x2_new_class 0.982, 8x3_class_to_new 0.989
- **Change of a published table (allocator levels not separated), 21 cases:** 3x2_class 0.871, 3x2_insert 0.893, 8x3_class 0.897, 32x7_class 0.902, 32x7_insert 0.938, 63x7_class 0.939,
  3x2_row 0.961, 8x3_row 0.971, 32x7_row 0.979, 8x3_insert 0.984, 8x3_new_last_row 0.992, 63x7_new_class 0.993, 3x2_new_first_row 0.994, 63x7_class_to_new 0.995, 63x7_insert 0.995,
  63x7_new_first_row 0.995, 32x7_new_first_row 0.997, 3x2_new_last_row 0.997, 63x7_new_last_row 0.998, 8x3_new_first_row 0.998, 32x7_new_last_row 0.999
- **Row groups, 4 cases:** 48x2_not_one 0.990, 64x3_not_one 0.992, 64x8_not_one 0.995, 64x3_all 0.999
- **Class groups, 42 cases:** 9x8_not_one 0.803, 8x3_not_one 0.894, 3x2_not_one 0.906, 3x2_one 0.915, 8x3_all 0.923, 8x3_two 0.928, 8x3_one 0.939, 9x8_two 0.940, 9x8_half 0.941, 9x8_not_half
  0.941, 9x8_all 0.944, 9x8_one 0.948, 16x4_not_one 0.950, 3x2_all 0.950, 3x2_two 0.953, 32x8_one 0.955, 16x8_not_one 0.960, 48x2_not_one 0.960, 16x4_one 0.963, 16x4_two 0.964, 16x8_one
  0.965, 64x8_one 0.966, 32x8_not_one 0.967, 16x8_two 0.968, 48x2_two 0.968, 16x4_all 0.970, 48x2_all 0.970, 48x2_one 0.970, 64x3_one 0.970, 64x3_not_one 0.972, 32x8_two 0.977, 64x3_two
  0.978, 16x8_not_half 0.980, 16x8_half 0.981, 32x8_not_half 0.981, 32x8_half 0.984, 64x8_two 0.987, 64x3_all 0.989, 32x8_all 0.992, 16x8_all 0.993, 64x8_not_half 0.996, 64x8_half 0.998

New keys and binding: 8.3. Folds with every bin used: 8.5. LTO off, 16 units: queued, not measured by me yet.

## How this file came about

Written in stages by the independent checker who finishes the check, before reading
`benchmarks/makoto-port/joint-table.md` and entry 61 of the inventory. Every statement is marked
**measured** (I ran it), **read** (from the sources) or **theirs** (from the first partial check).

Tree: a copy of the live tree taken at 20:26:46 on 2026-12-24, HEAD 157bed2a plus the 315 uncommitted
paths; SHA-256 of the list of its 6,410 file hashes: `071600cf2386c2c23c17e3ba294adbc8ea463cc85349cbc7f26e05be1fd35831`.
Compiler of record v6: kamotsu `2da471c2...`, makotoc `7ba32075...` (measured, equal to the record).
The host was not quiet: other sessions held the 1-minute load at 130-350 from 20:26 on.

## Stage 1. Reading the code (read)

- The port and the Rust table give the same results, errors and `None`s on every path that I could follow. `shift` refuses
  when the old class has one document or the new one none; `remove` and `add` then give the same table.
- Rust picks the lowest selected row or class and clears its bit before it reads the flag. The port reads the flag and then
  picks the highest. The number of flag reads and their positions are the same. Which row is folded after the k-th read is
  not. On a cancellation both throw the partial sums away.
- The contract of `add` takes the rank from the caller. A wrong rank from the binding satisfies it. The table then
  disagrees with the published dictionary, and `bind_order` drops it. The planted defects below test this.
- No public accounting names the table. Neither side reserves memory for it.

## Stage 2. Regeneration (measured)

`regenerate.py --joint` with v6 and an evidence cache that was empty at the start: exit 0 in 21 m 21 s at load 128 to 326.

| | Count |
| --- | ---: |
| Obligations, all accepted under `makoto-linear/4` | 954 |
| Examples in the contract file, all passed in the interpreter and in native code | 77 |
| Changed sources that must be refused, all refused | 62 |
| Axioms or assumptions reported | 0 |

`joint.c` (`d5ac7e22...`) and `inline.rs` (`34197c50...`) come out byte for byte as the tree has them.
The log says "954 cache hits" for the package itself. The hits come from the evidence that the changed copies had produced
minutes before in the same run, from the empty cache.

## Stage 3. What the Lean theorems establish

My own file `joint-independent-2-check.lean` (measured: Lean 4.30.0 accepts it against the three joint modules) takes a
concrete table of two rows and two classes, in which class 0 has the larger key.

- **The hypotheses can hold.** On this table `Valid`, `Holds`, `Ranked`, `Members` and `Add` hold together (measured). `add_holds`,
  `add_ranked`, `rows_rust` and `classes_rust` apply to it. The two folds give 2, 1 and 0 with two checks, and nothing with one.
- **The 17 principal theorems** use `propext`, `Quot.sound` and in most cases `Classical.choice`, no other axiom (measured).
- **Codex's first prediction is right** (measured, by counterexample). `Load`, `Open` and `Close` in `JointTable.lean` allow a
  refused call to change every word of the table. The contracts of the package forbid it. `Close` also says nothing about the last row,
  which the contract keeps. The theorems assume less than the contracts give, so nothing proved is wrong. The comment
  "The structures `Load` to `Shift` are the contracts of the package" is inexact for these three.
- **Codex's second prediction is right** (measured). `Holds` does not mention ranks. With rank 0 instead of 1 for a class
  between the two others, `Add` and `Holds` hold and no sorted list has these ranks. Only `add_ranked` excludes this,
  and it takes the right rank (`place lt key ...`) as given. That the binding computes this rank is not proved anywhere.
- **Not proved** (read): that a whole change (find the row, open it, choose the class, add, close) keeps `Holds`; the lookup of
  keys; `bind_order`; the join that supplies the counts of a new table; the totals of a new table (`load_holds` takes them as a
  hypothesis); the choice of the mask from a filter; when a table is built, dropped or used.
- Cancellation in the theorems is a number of remaining checks (read). They say that both folds stop after the same number of
  rows or classes. They say nothing about which row was folded or about the time between checks.

The host restarted at 21:45 and lost the copy, the builds and the logs. Stages 1 to 3 were written before. The logs of the
regeneration are gone; the numbers above are those that I had recorded. A second copy was taken at 23:30. Since 20:26:46 only the
handoff and my own four files in `docs/` had changed (measured, by modification time), so the code is the same. SHA-256 of
its list of 6,414 hashes: `3840d5d9186cb880fe40ef4df1fd6b7928285b297394b9a9f7b45afdd83f0c29`.

**The complete `verification/lean/check.py`** (measured, from an empty `.lake`, 01:04 to 02:07 at load 287 to 377): exit 0. It ran
125 source checks and the classifier mutations, built all 335 jobs, checked the axioms of 17,519 theorem declarations and
replayed the library in the kernel. There were no warnings.

## Stage 4. Tests (measured, shipping profile)

| Build | Parallel | One thread |
| --- | ---: | ---: |
| Feature on, before the restart | 236 passed, 0 failed, 9 ignored | not run |
| Feature on, second copy | 236 passed, 0 failed, 9 ignored | 236 passed, 0 failed, 9 ignored |
| Feature off, second copy | 229 passed, 0 failed, 5 ignored | 229 passed, 0 failed, 5 ignored |
| All features | 501 passed, 0 failed, 168 ignored | 501 passed, 0 failed, 168 ignored |

The 236 are 223 unit tests and 13 in the files under `tests/` (`joint_calls` 2, `joint_table` 2, `output_allocation` 4,
`predicate_cancellation` 4, `topk_cancellation` 1). Eight of the nine ignored ones are timings, the ninth is `posting_residency`.
With the feature off the same tests pass, less five unit tests of the port and the two of `joint_calls`, which need it.

## Stage 5. Planted defects (measured, shipping profile, feature on)

110 own defects: 54 in the binding, 2 in the routing, 43 in the generated C and 11 in the inline Rust. **99 are caught** by the crate's tests, all in the tests of the joint table. **11 survive** the complete
suite. List with outcomes: `joint-independent-2-defects.txt`; generator `joint-independent-2-plant.py`.

| Survivor | What a caller of the library can observe |
| --- | --- |
| 9, 10, 11: `bind_order` skips one of its three comparisons | Nothing while the ranks are right. One safeguard against a wrong rank is gone |
| 52: a changed table is never bound | Nothing while the ranks are right. With a wrong rank (1 to 5) groups then come in the wrong order |
| 13: a 65th row is tried | Nothing. `open` refuses it and the table is dropped as before |
| 29: the new class of a move is looked up first | Nothing. The old value cannot fail |
| 39: the two charges of NOT change places | Nothing. Both give the same error text |
| 116 (C): `add` accepts a class without a free rank | Nothing. The binding asks for no class when all are in use |
| 34: the flag is read after each row, not before | A longer time to the first flag read. Results and counts of reads stay |
| 130 (C): `shift` always refuses | Slower changes of a class. Results stay |
| 51: the test build makes the Rust table for both sides | Nothing in the product. The unit tests then compare Rust with Rust and still pass |

As plain edits 9, 10, 11, 13, 34, 39, 51, 52, 116 and 130 are all stopped by `joint_table.py` (measured; 29 was not run), because it holds
the digests of the binding, the routing and the C.

Three test holes follow. (a) No unit test fails when both sides of the comparison are the Rust table (51). The files `joint_table.rs` and
`joint_calls.rs` cover the library build: a library that never uses the table fails there (301, 305). (b) No test sees a flag read that moves
from the start to the end of a step (34). (c) No test shows that an index write binds the changed table (52).

A wrong rank alone (1 to 5) makes `bind_order` drop the table (read), so a query gives the right result without the table. The tests
see that the two forms no longer agree on having a table.

## Stage 6. Cancellation and accounting (measured, shipping profile, library without `cfg(test)`)

I instrumented a copy of the crate (`joint-independent-2-instrument.py`) and built it without and with the feature. Every flag read is
logged with its number, file and line. So are every reservation, release and refused growth of the working memory, every
charge with its size and limit, every document read, and the operand, row or class that either form of the table turns to
after a flag read. The driver (`joint-independent-2-sequence.rs`) uses 14 pairs of fields from 2 x 2 to 65 x 8 and strings,
numbers, decimals and booleans, with nulls and absent fields in seven of them. It asks some 33 filters per field in ten forms of request,
with limits around the true numbers. For seven tables it also cancels at every flag read (at every
seventh one in queries with more than 400) and refuses every reservation. Then
it makes 2,416 random writes and asks the old and the new generation after each. The logs are compared line by line. Nothing is
sorted, shortened or left out.

| | Each side |
| --- | ---: |
| Queries | 55,052 |
| Runs cancelled at a chosen flag read | 159,835 |
| Runs with a refused reservation | 10,296 |
| Writes | 2,416 |
| Lines of log | 23,396,657 |

- 23,110,959 lines are identical. Results, errors, live and peak bytes, reads, charges and reservations never differ.
- 223,982 flag reads come from another source line, at the same number and the same place in the log. The Rust line 360 (one per
  operand) is always line 393 of the port. The Rust line 399 (one per row or class) is line 431 for rows and 448 for classes.
- 61,716 lines name another row or class: 2,840 of the 3,792 folds have more than one step, and the port visits exactly the same rows or
  classes from the highest to the lowest, where Rust goes from the lowest to the highest.
- **Settled:** no result, error or number of a caller differs. After the k-th flag read the two sides fold different rows, and
  on a cancellation both drop the partial sums. The time between flag reads follows.

**Work between two polls** (`joint-independent-2-gaps.txt`, raw files beside it; same two instrumented libraries, 64 queries on eight table sizes, 5,500 timed runs of each query, three processes per
side alternating, clock of 24 MHz, middle half of the samples, load 202 to 308, one to three of our builds beside them):

- The longest stretch without a read of the flag is the same: on/off 1.005 as a geometric mean over the 64 queries. The longest of all is 1,240 ns without the port and 1,198 ns with it. On both
  sides it is the stretch between the first and the second read, before the fold begins.
- From the first to the last read a query takes 0.999 of the time (geometric mean).
- One stretch is longer with the port in every run: for a class filter on a table of 64 rows, the stretch around the fold (place 69 to 75) rises by 55 to 86 ns, from about 195 to about 260 ns. It
  stays well below the longest stretch, so no caller waits longer for a cancellation.
- Three queries show a longer first stretch in two of their three runs (48x2 one row: 474 to 656 ns). The runs disagree among themselves, and both sides run the same code there, so I count this
  as load.

## Stage 7. Hostile edits against the source check (measured)

66 edits of my own (`joint-independent-2-edits.py`, outcomes in `joint-independent-2-edits.txt`) against `joint_table.py` as it stood
when I froze the tree: 16 rejected, 50 accepted. Two of the 50 are harmless (E8, F2). I then put the accepted ones into copies of the tree
and ran the other 124 source checks of `check.py` on them. I also planted those that can stand behind a switch (34 of the 50) and ran the
crate's tests.

- **Which queries reach the table (A1 to A11, A19 to A21):** `joint_table.py` accepts all of them, but another source check stops each one, so the
  complete `check.py` fails. The crate's tests see five of these 14. Limits of 15 levels or 255 conditions, `in` cut to 255
  values, a table used only above 1,000 candidates and array fields as group keys pass all 236 tests.
- **What the index feeds to the table (A12 to A18, G2, G3):** stopped by another check or by a test, except A15. A15 costs memory only: a
  set of documents is no longer shared. Results stay.
- **Groups and budgets (B1 to B9):** each one is stopped by another check or by a test. Four depend on one of the two only: B1 and B2 on `group_request`,
  B6 (no flag read between groups) and B9 (cost of a document) on the one test `counts_reserve_and_stop_like_the_rust_table`.
- **The test fixture:** C2 and C3 are caught by one unit test. C6 (a workspace without a limit) is seen by nothing.
- **The measuring code (D1 to D7, D9, D10):** nothing stops any of them. Rust timed against Rust, a ratio raised by a tenth, the port always second, no
  warm-up, the best pair as the median, equal instruction counts, slow cores counted as fast ones, wall time as CPU time and a
  control that is always 1.000 pass the complete source check. D11 empties `joint-sequences.sh`, also unseen.
- **Build files:** a dev-dependency that turns another feature on in every test run (C10) changes `Cargo.lock`, and four checks that call Cargo with
  `--locked` stop. Other lints for the crate (E6) pass everything.
- **Documents (F4)** are not pinned.
- The first partial check's gaps in `joint_calls.rs` (its H5 and H6) are closed: C1, C4, C5, C7 and C9 are rejected.

Not run: the classifier mutations, the Lean build and the kernel replay with each edit. No accepted edit except F2 changes a file that they read (read).

### 7.1 The same edits against the live checks (measured, 2026-12-25, 12:12 to 14:02)

The live tree has a changed `joint_table.py`, `makoto_package.py` and `page_decode.py` (01:09 and 04:09); the crates' sources are those of my copy. On a fresh copy of the live tree
(`joint-independent-2-live-tree.sha256`) all 125 source scripts pass. Outcomes: `joint-independent-2-live-edits.txt`.

- **The 13 hostile edits that nothing stopped are all refused now** (A15, C6, D1 to D7, D9 to D11, E6), each run alone against every script that could see it. The nine changes of the measuring code D1 to D7,
  D9 and D10 are refused by all seven scripts of the ports. F4 is still accepted: documents are not pinned. F2 is accepted and harmless.
- **`joint_table.py` alone refuses 62 of my 66 edits; it was 16.** Left are B7 (one group more than the limit), which `group_topk.py` and five tests catch, F4, and the harmless E8 and F2. So the single
  lines of defense of stage 7 (B1, B2, B6, B9, C2, C3) are doubled.
- My list was in this directory before the hardening, so I wrote **twelve new edits** of the measuring code (`joint-independent-2-edits-more.py`): 11 refused. **N10 is accepted:** `summarize.py` prints the best process instead of the median. No
  source script reads this file (read), although every table of the reports comes from it.

## Stage 8. Speed (measured)

Method: release build of the frozen tree, alternating order, four warm-up pairs, thirty measured pairs, seven processes, CPU time of the thread, Rust / Makoto (above 1: the port is faster).
**Only pairs whose two batches ran wholly on performance cores count.** A process counts for a case with at least 8 such timed pairs and 4 such control pairs. A case needs three such processes, else it
is unresolved; there is no fallback to all cores. "Slower" and "faster" need every process but at most one on that side of 1, and a median farther from 1 than the control of any process. Otherwise the
case has no direction. Cycles and retired instructions are ratios of the same pairs. The analysis is `joint-independent-2-summary.py`.

**Every table is loaded.** Other projects held the load between 167 and 476 the whole time, and our own builds ran beside each campaign (listed with it). Differences of a few percent that a
decision depends on need an isolated run on a quiet machine. No group ratio below differs from its cycle ratio by more than 0.001, so I give cycles only where they say something.

### 8.1 Whole library, feature off against feature on (shipping)

Two executables of the library without `cfg(test)` (`examples/offon.rs` of the patch, driver `joint-independent-2-offon.py`), 31 cases of complete queries, writes and index builds.

Seven runs, none failed, 15:20:00 to 16:07:32, load 291 to 388, up to six of our builds beside them. m61check2-offon-ship2: 15:20:00 to 16:07:32: proto58-bench-ship 15:20:00 to 15:56:59 (78%); qfix-group-est2 15:22:53 to 16:03:56 (86%); guards-mbuild-h0-ship 15:20:00 to 16:07:32 (100%); pagesdb-instr3 15:20:00 to 16:07:32 (100%); qfix-group-ship2 15:22:39 to 16:07:32 (94%); qfix-plants 15:22:43 to 16:07:32 (94%); guards-ktraps 15:57:11 to 16:07:32 (22%); qfix-lib 16:04:17 to 16:07:32 (7%).
Raw: `joint-independent-2-offon-ship2/`. All 31 cases are resolved; each run adds pairs until sixteen (control: eight) ran on performance cores.

| Group | cases | off / on: CPU | cycles | instructions | control | faster / slower / no direction |
|---|---|---|---|---|---|---|
| Complete queries | 13 | 0.994 | 0.994 | 1.002 | 1.010 | 0 / 0 / 13 |
| Complete writes | 16 | 0.996 | 0.996 | 0.997 | 0.994 | 0 / 0 / 16 |
| Index builds | 2 | 0.982 | 0.981 | 0.988 | 0.998 | 0 / 0 / 2 |

- **For the whole library no gain and no loss can be shown.** No case has a direction: single cases move by up to 5 percent, and so do their controls.
- The instruction counts depend little on the load. The port retires 0.2 percent fewer in queries, 0.3 percent more in writes and 1.2 percent more in index builds. The largest losses are a batch of 20 changes on the small table
  (0.984), the build of the small index (0.986) and a query on a small table (`query_small_not_one` 0.982); the largest gain is `query_full_not_one` (1.059).
- A loss of 1 to 2 percent in writes and builds, as in 8.2, fits these numbers but needs an isolated run to be confirmed here.

21 cases below 1.00, none with a direction: query_small_not_one 0.957, query_ready 0.966, write_63x7_delete 0.968, query_in_8_top 0.973, query_in_8 0.981, build_63x7 0.982, build_8x3 0.982, write_63x7_row 0.984, write_63x7_insert
0.985, write_8x3_other_field 0.985, query_eq 0.988, write_8x3_new_row 0.990, write_8x3_row 0.991, write_63x7_batch_of_20 0.992, write_8x3_batch_of_20 0.993, query_small_by_row_not_one 0.994,
write_63x7_new_row 0.994, query_deferred 0.995, write_63x7_class 0.995, write_63x7_other_field 0.995, query_not 0.996.

    7 runs, load 291 to 388
    case                            off ns    cpu         range  cycles  instr.  control         range  runs
    query_ready                     3056.1  0.966   0.950-1.036   0.967   0.993    1.051   1.010-1.063   7/7  -
    query_deferred                  6911.5  0.995   0.982-1.020   0.995   1.000    1.004   0.965-1.038   7/7  -
    query_eq                        2994.4  0.988   0.963-1.000   0.987   0.990    1.005   0.986-1.027   6/7  -
    query_in_8                      3419.8  0.981   0.963-1.022   0.981   0.996    1.014   0.989-1.051   7/7  -
    query_not                       3147.6  0.996   0.961-1.008   0.997   1.008    1.024   1.003-1.036   6/7  -
    query_in_8_top                  2358.4  0.973   0.929-1.002   0.973   0.999    1.015   0.978-1.049   7/7  -
    query_by_row_eq                 7505.0  1.016   0.977-1.038   1.014   0.998    0.995   0.984-1.019   7/7  -
    query_by_row_not                7556.4  1.009   0.989-1.041   1.010   0.998    1.002   0.966-1.003   7/7  -
    query_small_not_one             1631.8  0.957   0.915-0.982   0.957   0.982    0.990   0.976-1.062   7/7  -
    query_small_by_row_not_one      3618.0  0.994   0.977-1.038   0.994   0.994    1.016   0.997-1.049   7/7  -
    query_full_half                 5876.3  1.013   0.971-1.046   1.014   1.012    1.002   0.981-1.094   7/7  -
    query_full_not_one              3908.3  1.028   0.964-1.085   1.028   1.059    1.019   0.994-1.044   7/7  -
    query_full_by_row_not_one      33838.1  1.009   0.993-1.024   1.009   1.004    0.998   0.975-1.020   6/7  -
    write_8x3_class                 2898.9  1.004   0.969-1.077   1.004   0.999    0.990   0.968-1.015   7/7  -
    write_8x3_row                   3169.2  0.991   0.928-1.048   0.992   0.998    1.000   0.957-1.031   7/7  -
    write_8x3_new_row               3365.5  0.990   0.918-1.009   0.990   0.994    0.989   0.959-1.028   7/7  -
    write_8x3_new_class             3185.7  1.001   0.965-1.042   1.001   0.999    1.006   0.980-1.045   7/7  -
    write_8x3_insert                3824.2  1.001   0.943-1.025   1.002   1.007    0.978   0.951-1.016   7/7  -
    write_8x3_delete                3131.0  1.013   0.961-1.037   1.014   1.003    0.985   0.951-1.018   7/7  -
    write_8x3_batch_of_20          40579.2  0.993   0.955-0.998   0.993   0.984    0.980   0.979-1.031   5/7  -
    write_8x3_other_field           1993.7  0.985   0.956-1.012   0.986   0.999    1.008   0.964-1.033   7/7  -
    write_63x7_class                3367.1  0.995   0.937-1.024   0.997   0.990    0.977   0.956-1.004   5/7  -
    write_63x7_row                  3559.9  0.984   0.945-1.027   0.983   0.995    0.996   0.974-1.044   6/7  -
    write_63x7_new_row              5618.6  0.994   0.982-1.008   0.994   0.996    0.995   0.957-1.016   6/7  -
    write_63x7_new_class            3974.3  1.042   0.977-1.070   1.043   1.017    1.005   0.981-1.027   6/7  -
    write_63x7_insert               4385.0  0.985   0.960-1.015   0.986   0.995    1.002   0.978-1.037   7/7  -
    write_63x7_delete               3961.6  0.968   0.953-1.008   0.967   0.990    0.997   0.969-1.058   6/7  -
    write_63x7_batch_of_20         56541.7  0.992   0.981-1.025   0.996   0.992    1.008   0.948-1.025   7/7  -
    write_63x7_other_field          2031.1  0.995   0.906-1.014   0.995   1.000    0.996   0.961-1.020   7/7  -
    build_8x3                     141946.4  0.982   0.933-0.997   0.982   0.986    0.994   0.940-1.014   6/7  -
    build_63x7                   1125604.5  0.982   0.953-1.012   0.981   0.991    1.001   0.974-1.034   7/7  -
    geometric mean query    cpu 0.994 cycles 0.994 instructions 1.002 control 1.010  cases 13, faster 0, slower 0, no direction 13
    geometric mean write    cpu 0.996 cycles 0.996 instructions 0.997 control 0.994  cases 16, faster 0, slower 0, no direction 16
    geometric mean build    cpu 0.982 cycles 0.981 instructions 0.988 control 0.998  cases 2, faster 0, slower 0, no direction 2

A first campaign (06:14:32 to 06:21:20, load 339 to 378, `joint-independent-2-offon-ship/`) had enough performance-core pairs for only 6 of the 31 cases. I draw nothing from it.

### 8.2 The milestone's harness as it is (shipping)

28 processes, none failed, load 253 to 476. m61check2-asis-ship-ungated: 06:45:51 to 07:39:58: live-check-first 06:45:51 to 06:52:49 (13%); replay-lean-fourth 06:52:50 to 06:54:18 (3%); m61check2-est 07:35:42 to 07:39:58 (8%); replay-ship-count 06:54:22 to 07:39:58 (84%); pagesdb-plain1g 06:45:51 to 07:39:58 (100%).
Raw: `joint-independent-2-asis-ship/`. All 317 comparisons are resolved. Geometric means; f / s / - counts the cases that are faster, slower and without a direction.

| Group | cases | today's Rust: CPU | instructions | f / s / - | safe Rust, same layout: CPU | instructions | f / s / - |
|---|---|---|---|---|---|---|---|
| Folds, row groups | 52 | 1.088 | 1.121 | 46 / 3 / 3 | 1.020 | 1.014 | 37 / 1 / 14 |
| Folds, class groups | 44 | 1.085 | 1.060 | 38 / 5 / 1 | 0.960 | 0.977 | 2 / 38 / 4 |
| Change of an owned table (batch) | 28 | 0.884 | 0.870 | 0 / 27 / 1 | 0.944 | 0.968 | 0 / 26 / 2 |
| Change of a published table | 28 | 1.035 | 1.015 | 12 / 4 / 12 | 0.975 | 0.991 | 3 / 6 / 19 |
| Complete write | 6 | 0.988 | 0.997 | 0 / 4 / 2 | - | - | - |
| New table | 2 | 0.989 | 0.990 | 0 / 1 / 1 | - | - | - |
| Complete query | 5 | 1.003 | 1.003 | 2 / 0 / 3 | - | - | - |

- **Every change of an owned table is below 1 against today's Rust**, 27 of 28 with a direction. The port also retires more instructions in all of them. With a class that is new to the write but whose
  key the table still holds it is 0.76 to 0.80.
- **Folds are faster than today's Rust, but folds of class groups are slower than safe Rust with the same layout** (0.960, 38 of 44 slower). That gain is the layout's.
- **The published group (1.035) is not a finding.** 12 of its 28 cases have no direction, and 8.4 and 8.7 show that the harness overstates it.
- Complete writes are 0.983 to 0.998. Four of six are slower, each by less than 2 percent. The port retires 0.3 percent more instructions.

Every case below 1.00:

    Against today's Rust, 44 of 165 cases slower (CPU ratio, instruction ratio):
      update_batch_32x7_class_to_new 0.761 0.731, update_batch_8x3_class_to_new 0.768 0.753, update_batch_3x2_class_to_new 0.769 0.756,
      update_batch_63x7_class_to_new 0.769 0.741, update_batch_32x7_new_class 0.778 0.729, update_batch_63x7_new_class 0.790 0.742, update_batch_3x2_new_class 0.792
      0.763, update_batch_8x3_new_class 0.800 0.758, update_batch_3x2_class 0.845 0.960, update_batch_8x3_class 0.861 0.963, update_batch_32x7_class 0.873 0.967,
      fold_classes_9x8_not_one 0.886 0.880, update_batch_63x7_class 0.886 0.969, update_batch_8x3_new_first_row 0.897 0.893, update_batch_8x3_row 0.915 0.916,
      update_batch_3x2_insert 0.917 0.918, update_published_3x2_class 0.919 1.021, update_batch_32x7_new_first_row 0.920 0.910, update_batch_63x7_new_first_row 0.933
      0.917, update_batch_3x2_new_first_row 0.940 0.883, update_batch_8x3_new_last_row 0.944 0.907, update_batch_3x2_new_last_row 0.945 0.899,
      update_published_8x3_class 0.947 1.045, update_batch_3x2_row 0.949 0.906, update_published_63x7_class 0.949 0.939, update_batch_32x7_insert 0.951 0.937,
      update_batch_32x7_new_last_row 0.955 0.916, fold_classes_9x8_all 0.958 0.966, fold_classes_9x8_not_half 0.964 0.984, update_batch_63x7_row 0.964 0.934,
      update_batch_63x7_new_last_row 0.965 0.918, fold_classes_9x8_half 0.968 0.980, fold_rows_64x3_all 0.970 1.004, update_batch_32x7_row 0.972 0.929,
      write_63x7_class 0.983 0.995, write_63x7_row 0.983 0.995, update_published_8x3_new_first_row 0.984 0.981, write_63x7_new_row 0.984 0.995,
      update_batch_8x3_insert 0.985 0.926, write_8x3_new_row 0.985 0.996, build_8x3 0.986 0.985, fold_rows_48x2_all 0.989 0.988, fold_classes_3x2_not_one 0.990
      1.068, fold_rows_48x2_half 0.996 0.990
    Against today's Rust, 14 of 165 cases below 1.00 without a direction (CPU ratio, instruction ratio):
      update_published_3x2_insert 0.942 1.051, update_published_63x7_insert 0.944 0.925, update_published_3x2_new_first_row 0.984 0.992, build_63x7 0.992 0.995,
      update_batch_63x7_insert 0.993 0.943, update_published_3x2_new_last_row 0.993 0.994, update_published_63x7_new_last_row 0.993 0.991,
      update_published_63x7_new_first_row 0.994 0.987, fold_rows_48x2_not_half 0.996 0.990, fold_rows_64x3_half 0.997 1.005, write_8x3_class 0.997 1.001,
      fold_rows_64x3_not_half 0.998 1.005, query_eq 0.998 1.000, write_8x3_row 0.998 0.999
    Against safe Rust with the same layout, 71 of 152 cases slower (CPU ratio, instruction ratio):
      update_batch_3x2_class 0.773 0.937, fold_classes_9x8_not_one 0.803 0.832, update_batch_8x3_class 0.828 0.942, update_batch_32x7_class 0.845 0.949,
      update_published_3x2_class 0.871 0.971, update_batch_63x7_class 0.878 0.952, update_published_3x2_insert 0.893 0.976, fold_classes_8x3_not_one 0.894 0.883,
      update_published_8x3_class 0.897 0.989, update_published_32x7_class 0.902 0.977, fold_classes_3x2_not_one 0.906 0.946, fold_classes_3x2_one 0.915 0.942,
      update_batch_8x3_row 0.922 0.974, fold_classes_8x3_all 0.923 0.896, update_batch_3x2_insert 0.924 0.962, fold_classes_8x3_two 0.928 0.900,
      update_batch_32x7_insert 0.929 0.971, update_published_32x7_insert 0.938 0.982, fold_classes_8x3_one 0.939 0.916, fold_classes_9x8_two 0.940 0.930,
      fold_classes_9x8_half 0.941 0.932, fold_classes_9x8_not_half 0.941 0.933, fold_classes_9x8_all 0.944 0.933, update_batch_3x2_class_to_new 0.945 0.928,
      fold_classes_9x8_one 0.948 0.928, fold_classes_16x4_not_one 0.950 0.950, fold_classes_3x2_all 0.950 0.939, update_batch_63x7_row 0.951 0.980,
      fold_classes_3x2_two 0.953 0.939, fold_classes_32x8_one 0.955 0.981, update_batch_3x2_new_first_row 0.959 0.950, update_batch_8x3_new_first_row 0.959 0.958,
      fold_classes_16x8_not_one 0.960 0.940, fold_classes_48x2_not_one 0.960 1.005, update_batch_3x2_new_last_row 0.960 0.967, update_batch_3x2_row 0.960 0.971,
      update_published_3x2_row 0.961 0.985, fold_classes_16x4_one 0.963 0.957, fold_classes_16x4_two 0.964 0.962, update_batch_8x3_new_last_row 0.964 0.969,
      fold_classes_16x8_one 0.965 0.957, fold_classes_64x8_one 0.966 1.019, update_batch_32x7_class_to_new 0.966 0.972, update_batch_8x3_insert 0.966 0.965,
      fold_classes_32x8_not_one 0.967 1.023, update_batch_32x7_new_first_row 0.967 0.975, fold_classes_16x8_two 0.968 0.966, fold_classes_48x2_two 0.968 1.023,
      update_batch_63x7_class_to_new 0.969 0.973, fold_classes_16x4_all 0.970 0.967, fold_classes_48x2_all 0.970 1.023, fold_classes_48x2_one 0.970 1.003,
      fold_classes_64x3_one 0.970 1.019, update_batch_63x7_new_last_row 0.970 0.974, update_batch_32x7_row 0.971 0.978, fold_classes_64x3_not_one 0.972 1.053,
      update_batch_32x7_new_last_row 0.973 0.973, update_batch_63x7_new_first_row 0.973 0.981, update_batch_63x7_insert 0.974 0.973, fold_classes_32x8_two 0.977
      0.995, fold_classes_64x3_two 0.978 1.044, fold_classes_16x8_not_half 0.980 0.973, fold_classes_16x8_half 0.981 0.972, fold_classes_32x8_not_half 0.981 1.006,
      update_batch_8x3_new_class 0.981 0.989, update_batch_3x2_new_class 0.982 0.981, fold_classes_32x8_half 0.984 1.005, fold_classes_64x8_two 0.987 1.039,
      fold_classes_64x3_all 0.989 1.056, update_batch_8x3_class_to_new 0.989 0.940, fold_rows_48x2_not_one 0.990 0.992
    Against safe Rust with the same layout, 22 of 152 cases below 1.00 without a direction (CPU ratio, instruction ratio):
      update_published_63x7_class 0.939 0.982, update_published_8x3_row 0.971 0.985, update_published_32x7_row 0.979 0.988, update_published_8x3_insert 0.984 0.978,
      fold_classes_32x8_all 0.992 1.011, fold_rows_64x3_not_one 0.992 0.987, update_published_8x3_new_last_row 0.992 0.992, fold_classes_16x8_all 0.993 0.976,
      update_published_63x7_new_class 0.993 1.002, update_published_3x2_new_first_row 0.994 0.987, fold_rows_64x8_not_one 0.995 0.989,
      update_published_63x7_class_to_new 0.995 1.007, update_published_63x7_insert 0.995 0.986, update_published_63x7_new_first_row 0.995 0.998,
      fold_classes_64x8_not_half 0.996 1.053, update_published_32x7_new_first_row 0.997 0.998, update_published_3x2_new_last_row 0.997 0.988, fold_classes_64x8_half
      0.998 1.052, update_published_63x7_new_last_row 0.998 0.998, update_published_8x3_new_first_row 0.998 0.991, fold_rows_64x3_all 0.999 0.999,
      update_published_32x7_new_last_row 0.999 1.000

### 8.3 New class keys and the binding of the order (shipping, private benchmark patch)

`bench_makoto_joint_fresh`: 16 class keys take turns in the one vacant place of the table, and the other places hold keys that never return, so every timed insertion brings a key that the table does not
know (asserted before each case). Seven processes, none failed, load 246 to 374. m61check2-fresh-ship: 08:30:31 to 08:53:36: guards-f1 08:30:31 to 08:33:11 (12%); pagesdb-plain1g 08:30:31 to 08:38:07 (33%); qfix-fast-lib2 08:38:11 to 08:41:16 (13%); qfix-bench-ship 08:33:19 to 08:53:36 (88%); pagesdb-instr2 08:30:31 to 08:53:36 (100%); harden4-accepted-2 08:41:23 to 08:53:36 (53%).
Raw: `joint-independent-2-fresh-ship/`. All 144 comparisons are resolved.

The brief asked for the binding on the Rust side only. In the library **both** forms bind at the end of a write (`table.rs:41`): Rust searches every class again, the port compares its ranks with the
dictionary's keys. So "both bind" is what a write with one change pays, "neither binds" is what every further change of the same batch pays, and "only Rust binds" leaves out work of the port.

Change and reversal in an owned table: CPU ratio (instruction ratio), f faster, s slower, - no direction.

| Change | against | 3x2 | 8x3 | 32x7 | 63x7 |
|---|---|---|---|---|---|
| fresh_class | today's Rust, both bind | 1.004 (0.963) f | 1.099 (1.036) f | 1.632 (1.469) f | 1.623 (1.457) f |
| fresh_class | today's Rust, neither binds | 0.843 (0.842) s | 0.845 (0.846) s | 0.852 (0.845) s | 0.861 (0.852) s |
| fresh_class | today's Rust, only Rust binds (flatters the port) | 1.540 (1.508) f | 1.717 (1.678) f | 2.797 (2.709) f | 2.724 (2.630) f |
| fresh_class | safe Rust, both bind | 0.990 (0.990) s | 0.994 (0.993) s | 1.004 (1.001) - | 1.005 (1.001) f |
| fresh_class | safe Rust, neither binds | 0.989 (0.984) s | 0.995 (0.989) s | 1.004 (1.003) f | 1.007 (1.003) f |
| class_to_fresh | today's Rust, both bind | 0.976 (0.949) s | 1.034 (1.001) f | 1.430 (1.323) f | 1.417 (1.311) f |
| class_to_fresh | today's Rust, neither binds | 0.869 (0.875) s | 0.879 (0.880) s | 0.879 (0.881) s | 0.884 (0.888) s |
| class_to_fresh | today's Rust, only Rust binds (flatters the port) | 1.247 (1.256) f | 1.358 (1.358) f | 1.977 (1.984) f | 1.930 (1.930) f |
| class_to_fresh | safe Rust, both bind | 0.982 (0.979) s | 0.985 (0.983) s | 0.996 (0.991) - | 0.994 (0.992) s |
| class_to_fresh | safe Rust, neither binds | 0.974 (0.972) s | 0.980 (0.976) s | 0.991 (0.987) s | 0.991 (0.988) - |
| class | today's Rust, both bind | 0.831 (0.960) s | 0.854 (0.963) s | 0.878 (0.967) s | 0.888 (0.969) s |
| class | today's Rust, neither binds | 0.819 (0.958) s | 0.850 (0.962) s | 0.879 (0.966) s | 0.883 (0.968) s |
| class | today's Rust, only Rust binds (flatters the port) | 0.841 (1.006) s | 0.864 (1.006) s | 0.901 (1.005) s | 0.907 (1.005) s |
| class | safe Rust, both bind | 0.790 (0.940) s | 0.824 (0.944) s | 0.870 (0.950) s | 0.872 (0.954) s |
| class | safe Rust, neither binds | 0.779 (0.937) s | 0.826 (0.942) s | 0.855 (0.949) s | 0.865 (0.952) s |
| row | today's Rust, both bind | 0.922 (0.908) s | 0.877 (0.917) s | 0.944 (0.930) s | 0.922 (0.935) s |
| row | today's Rust, neither binds | 0.921 (0.905) s | 0.877 (0.915) s | 0.944 (0.928) s | 0.920 (0.934) s |
| row | today's Rust, only Rust binds (flatters the port) | 0.944 (0.941) s | 0.904 (0.947) s | 0.962 (0.956) s | 0.932 (0.959) s |
| row | safe Rust, both bind | 0.964 (0.972) s | 0.911 (0.975) s | 0.975 (0.979) s | 0.949 (0.980) s |
| row | safe Rust, neither binds | 0.963 (0.971) s | 0.911 (0.974) s | 0.977 (0.978) s | 0.946 (0.980) s |
| insert | today's Rust, both bind | 0.855 (0.914) s | 0.931 (0.923) s | 0.898 (0.934) s | 0.955 (0.940) s |
| insert | today's Rust, neither binds | 0.846 (0.908) s | 0.933 (0.918) s | 0.886 (0.931) s | 0.953 (0.937) s |
| insert | today's Rust, only Rust binds (flatters the port) | 0.895 (0.979) s | 0.979 (0.982) s | 0.930 (0.985) s | 0.985 (0.986) s |
| insert | safe Rust, both bind | 0.878 (0.961) s | 0.952 (0.965) s | 0.924 (0.970) s | 0.968 (0.972) s |
| insert | safe Rust, neither binds | 0.881 (0.958) s | 0.951 (0.962) s | 0.932 (0.968) s | 0.966 (0.971) s |
| new_row | today's Rust, both bind | 0.912 (0.902) s | 0.919 (0.909) s | 0.929 (0.918) s | 0.947 (0.951) s |
| new_row | today's Rust, neither binds | 0.913 (0.897) s | 0.919 (0.905) s | 0.927 (0.914) s | 0.943 (0.948) s |
| new_row | today's Rust, only Rust binds (flatters the port) | 0.946 (0.943) s | 0.953 (0.948) s | 0.961 (0.953) s | 0.974 (0.986) s |
| new_row | safe Rust, both bind | 0.968 (0.968) s | 0.970 (0.971) s | 0.974 (0.973) s | 0.973 (0.974) s |
| new_row | safe Rust, neither binds | 0.961 (0.967) s | 0.966 (0.969) s | 0.968 (0.972) s | 0.966 (0.973) s |

- **A really new class is a loss as long as the binding stays outside:** 0.84 to 0.86 against today's Rust (0.87 to 0.88 for a move). With both bindings it is a gain on the large tables (1.63 and
  1.62; 1.43 and 1.42 for a move) and level on the smallest (1.004 and 0.976).
- **The gain is the layout's, not the compiler's:** the safe Rust with the same layout is within 2.6 percent of the port in the same cases.
- **All other changes are slower with either way of binding:** `class` 0.83 to 0.89, `insert` 0.86 to 0.96, `row` 0.88 to 0.94 and `new_row` 0.91 to 0.95 against today's Rust when both bind, 0.79 to 0.97
  against the safe Rust. These do not change the order, so the binding returns at once on both sides.
- **For `class` the instruction count does not explain the loss.** The port retires 3 to 4 percent more instructions than today's Rust and takes 13 to 22 percent more cycles. I did not look for
  the cause.
- **These losses do not depend on one executable.** The same changes in the harness as it is, built around other code (as it is / with the patch, neither binds):

| Change | 3x2 | 8x3 | 32x7 | 63x7 |
|---|---|---|---|---|
| class | 0.845 / 0.819 | 0.861 / 0.850 | 0.873 / 0.879 | 0.886 / 0.883 |
| row | 0.949 / 0.921 | 0.915 / 0.877 | 0.972 / 0.944 | 0.964 / 0.920 |
| insert | 0.917 / 0.846 | 0.985 / 0.933 | 0.951 / 0.886 | 0.993 / 0.953 |
| new_row | 0.945 / 0.913 | 0.944 / 0.919 | 0.955 / 0.927 | 0.965 / 0.943 |

  All sixteen are below 1 in both. The two differ by up to 0.071, so a single executable fixes such a ratio only to several percent.

Every case below 1.00:

    Against today's Rust, 57 of 72 cases slower (CPU ratio, instruction ratio):
      fresh_unbound_3x2_class 0.819 0.958, fresh_both_bind_3x2_class 0.831 0.960, fresh_rust_binds_3x2_class 0.841 1.006, fresh_unbound_3x2_fresh_class 0.843 0.842,
      fresh_unbound_8x3_fresh_class 0.845 0.846, fresh_unbound_3x2_insert 0.846 0.908, fresh_unbound_8x3_class 0.850 0.962, fresh_unbound_32x7_fresh_class 0.852
      0.845, fresh_both_bind_8x3_class 0.854 0.963, fresh_both_bind_3x2_insert 0.855 0.914, fresh_unbound_63x7_fresh_class 0.861 0.852, fresh_rust_binds_8x3_class
      0.864 1.006, fresh_unbound_3x2_class_to_fresh 0.869 0.875, fresh_both_bind_8x3_row 0.877 0.917, fresh_unbound_8x3_row 0.877 0.915, fresh_both_bind_32x7_class
      0.878 0.967, fresh_unbound_32x7_class 0.879 0.966, fresh_unbound_32x7_class_to_fresh 0.879 0.881, fresh_unbound_8x3_class_to_fresh 0.879 0.880,
      fresh_unbound_63x7_class 0.883 0.968, fresh_unbound_63x7_class_to_fresh 0.884 0.888, fresh_unbound_32x7_insert 0.886 0.931, fresh_both_bind_63x7_class 0.888
      0.969, fresh_rust_binds_3x2_insert 0.895 0.979, fresh_both_bind_32x7_insert 0.898 0.934, fresh_rust_binds_32x7_class 0.901 1.005, fresh_rust_binds_8x3_row
      0.904 0.947, fresh_rust_binds_63x7_class 0.907 1.005, fresh_both_bind_3x2_new_row 0.912 0.902, fresh_unbound_3x2_new_row 0.913 0.897,
      fresh_both_bind_8x3_new_row 0.919 0.909, fresh_unbound_8x3_new_row 0.919 0.905, fresh_unbound_63x7_row 0.920 0.934, fresh_unbound_3x2_row 0.921 0.905,
      fresh_both_bind_3x2_row 0.922 0.908, fresh_both_bind_63x7_row 0.922 0.935, fresh_unbound_32x7_new_row 0.927 0.914, fresh_both_bind_32x7_new_row 0.929 0.918,
      fresh_rust_binds_32x7_insert 0.930 0.985, fresh_both_bind_8x3_insert 0.931 0.923, fresh_rust_binds_63x7_row 0.932 0.959, fresh_unbound_8x3_insert 0.933 0.918,
      fresh_unbound_63x7_new_row 0.943 0.948, fresh_both_bind_32x7_row 0.944 0.930, fresh_rust_binds_3x2_row 0.944 0.941, fresh_unbound_32x7_row 0.944 0.928,
      fresh_rust_binds_3x2_new_row 0.946 0.943, fresh_both_bind_63x7_new_row 0.947 0.951, fresh_rust_binds_8x3_new_row 0.953 0.948, fresh_unbound_63x7_insert 0.953
      0.937, fresh_both_bind_63x7_insert 0.955 0.940, fresh_rust_binds_32x7_new_row 0.961 0.953, fresh_rust_binds_32x7_row 0.962 0.956, fresh_rust_binds_63x7_new_row
      0.974 0.986, fresh_both_bind_3x2_class_to_fresh 0.976 0.949, fresh_rust_binds_8x3_insert 0.979 0.982, fresh_rust_binds_63x7_insert 0.985 0.986
    Against today's Rust, 0 of 72 cases below 1.00 without a direction (CPU ratio, instruction ratio):
      none
    Against safe Rust with the same layout, 64 of 72 cases slower (CPU ratio, instruction ratio):
      fresh_unbound_3x2_class 0.779 0.937, fresh_rust_binds_3x2_class 0.781 0.937, fresh_both_bind_3x2_class 0.790 0.940, fresh_both_bind_8x3_class 0.824 0.944,
      fresh_unbound_8x3_class 0.826 0.942, fresh_rust_binds_8x3_class 0.846 0.942, fresh_rust_binds_32x7_class 0.854 0.949, fresh_unbound_32x7_class 0.855 0.949,
      fresh_unbound_63x7_class 0.865 0.952, fresh_both_bind_32x7_class 0.870 0.950, fresh_rust_binds_63x7_class 0.871 0.952, fresh_both_bind_63x7_class 0.872 0.954,
      fresh_rust_binds_3x2_insert 0.872 0.958, fresh_both_bind_3x2_insert 0.878 0.961, fresh_unbound_3x2_insert 0.881 0.958, fresh_both_bind_8x3_row 0.911 0.975,
      fresh_unbound_8x3_row 0.911 0.974, fresh_rust_binds_8x3_row 0.912 0.974, fresh_rust_binds_32x7_insert 0.922 0.968, fresh_both_bind_32x7_insert 0.924 0.970,
      fresh_unbound_32x7_insert 0.932 0.968, fresh_unbound_63x7_row 0.946 0.980, fresh_rust_binds_63x7_row 0.948 0.980, fresh_both_bind_63x7_row 0.949 0.980,
      fresh_rust_binds_8x3_insert 0.949 0.962, fresh_unbound_8x3_insert 0.951 0.962, fresh_both_bind_8x3_insert 0.952 0.965, fresh_rust_binds_3x2_new_row 0.959
      0.967, fresh_unbound_3x2_new_row 0.961 0.967, fresh_rust_binds_3x2_row 0.963 0.971, fresh_rust_binds_8x3_new_row 0.963 0.969, fresh_unbound_3x2_row 0.963
      0.971, fresh_both_bind_3x2_row 0.964 0.972, fresh_rust_binds_63x7_insert 0.966 0.971, fresh_unbound_63x7_insert 0.966 0.971, fresh_unbound_63x7_new_row 0.966
      0.973, fresh_unbound_8x3_new_row 0.966 0.969, fresh_both_bind_3x2_new_row 0.968 0.968, fresh_both_bind_63x7_insert 0.968 0.972, fresh_unbound_32x7_new_row
      0.968 0.972, fresh_rust_binds_32x7_new_row 0.969 0.972, fresh_rust_binds_63x7_new_row 0.969 0.973, fresh_both_bind_8x3_new_row 0.970 0.971,
      fresh_both_bind_63x7_new_row 0.973 0.974, fresh_both_bind_32x7_new_row 0.974 0.973, fresh_rust_binds_3x2_class_to_fresh 0.974 0.972,
      fresh_unbound_3x2_class_to_fresh 0.974 0.972, fresh_both_bind_32x7_row 0.975 0.979, fresh_rust_binds_32x7_row 0.976 0.978, fresh_unbound_32x7_row 0.977 0.978,
      fresh_unbound_8x3_class_to_fresh 0.980 0.976, fresh_both_bind_3x2_class_to_fresh 0.982 0.979, fresh_rust_binds_8x3_class_to_fresh 0.982 0.976,
      fresh_both_bind_8x3_class_to_fresh 0.985 0.983, fresh_rust_binds_3x2_fresh_class 0.989 0.984, fresh_unbound_3x2_fresh_class 0.989 0.984,
      fresh_both_bind_3x2_fresh_class 0.990 0.990, fresh_unbound_32x7_class_to_fresh 0.991 0.987, fresh_rust_binds_63x7_class_to_fresh 0.992 0.988,
      fresh_rust_binds_32x7_class_to_fresh 0.993 0.987, fresh_both_bind_63x7_class_to_fresh 0.994 0.992, fresh_both_bind_8x3_fresh_class 0.994 0.993,
      fresh_rust_binds_8x3_fresh_class 0.994 0.989, fresh_unbound_8x3_fresh_class 0.995 0.989
    Against safe Rust with the same layout, 2 of 72 cases below 1.00 without a direction (CPU ratio, instruction ratio):
      fresh_unbound_63x7_class_to_fresh 0.991 0.988, fresh_both_bind_32x7_class_to_fresh 0.996 0.991

### 8.4 The sign of "change of a published table" (shipping, private benchmark patch)

`bench_makoto_joint_placed`: the same change (copy the published table, change it, bind it, drop it) with the tables at six places in memory in each process, the port's table built first in three of them
and last in the other three, blocks of several sizes held and freed in between. The control pairs the timed Rust table with a **second** Rust table that lies elsewhere; the harness's own control uses the
same Rust table twice and cannot see an effect of the place. Seven processes, none failed, load 167 to 263. m61check2-placed-ship: 08:53:37 to 09:15:19: qfix-bench-ship 08:53:37 to 09:00:05 (30%); qfix-lean 09:00:12 to 09:02:22 (10%); qfix-group-debug 09:02:30 to 09:15:19 (59%); pagesdb-instr2 08:53:37 to 09:15:19 (100%); harden4-accepted-2 08:53:37 to 09:15:19 (100%).
Raw: `joint-independent-2-placed-ship/`.

7 processes, 6 places, 24 cases, 997 of 1008 cells with enough performance-core pairs

| Case | CPU | lowest, highest of the cells | cycles | instructions | Rust against Rust elsewhere: lowest, highest | processes above 1 | direction |
|---|---|---|---|---|---|---|---|
| 3x2 class | 0.873 | 0.849, 0.893 | 0.873 | 0.984 | 0.992, 1.004 | 0 of 7 | slower |
| 3x2 row | 0.931 | 0.902, 0.973 | 0.929 | 0.953 | 0.991, 1.007 | 0 of 7 | slower |
| 3x2 insert | 0.858 | 0.851, 0.907 | 0.858 | 0.966 | 0.992, 1.014 | 0 of 7 | slower |
| 3x2 new_class | 1.015 | 0.990, 1.107 | 1.014 | 0.989 | 0.996, 1.076 | 6 of 7 | faster |
| 3x2 class_to_new | 1.004 | 0.985, 1.037 | 1.003 | 0.984 | 0.993, 1.029 | 6 of 7 | none |
| 3x2 new_last_row | 0.970 | 0.881, 0.987 | 0.968 | 0.959 | 0.994, 1.072 | 0 of 7 | slower |
| 8x3 class | 0.909 | 0.886, 1.142 | 0.908 | 1.010 | 0.992, 1.213 | 0 of 7 | slower |
| 8x3 row | 0.966 | 0.940, 1.044 | 0.964 | 0.980 | 0.994, 1.107 | 0 of 7 | slower |
| 8x3 insert | 0.994 | 0.969, 1.026 | 0.995 | 0.997 | 0.995, 1.124 | 2 of 7 | none |
| 8x3 new_class | 1.058 | 1.029, 1.174 | 1.055 | 1.015 | 0.985, 1.089 | 7 of 7 | faster |
| 8x3 class_to_new | 1.042 | 1.014, 1.125 | 1.038 | 1.007 | 0.988, 1.033 | 7 of 7 | faster |
| 8x3 new_last_row | 0.991 | 0.952, 1.041 | 0.990 | 0.983 | 0.989, 1.065 | 1 of 7 | none |
| 32x7 class | 0.918 | 0.876, 1.016 | 0.917 | 0.998 | 0.957, 1.047 | 0 of 7 | slower |
| 32x7 row | 0.978 | 0.953, 1.067 | 0.976 | 0.974 | 0.961, 1.026 | 0 of 7 | slower |
| 32x7 insert | 0.916 | 0.889, 1.033 | 0.915 | 0.986 | 0.950, 1.055 | 0 of 7 | slower |
| 32x7 new_class | 1.239 | 1.196, 1.298 | 1.236 | 1.118 | 0.981, 1.030 | 7 of 7 | faster |
| 32x7 class_to_new | 1.185 | 1.156, 1.241 | 1.184 | 1.097 | 0.994, 1.034 | 7 of 7 | faster |
| 32x7 new_last_row | 1.050 | 1.033, 1.073 | 1.049 | 1.030 | 0.991, 1.029 | 7 of 7 | faster |
| 63x7 class | 0.909 | 0.637, 1.380 | 0.907 | 0.938 | 0.976, 1.005 | 0 of 7 | slower |
| 63x7 row | 0.984 | 0.719, 1.234 | 0.986 | 0.927 | 0.985, 1.011 | 0 of 7 | slower |
| 63x7 insert | 0.979 | 0.683, 1.473 | 0.988 | 0.925 | 0.980, 1.007 | 1 of 7 | slower |
| 63x7 new_class | 1.159 | 1.061, 1.283 | 1.161 | 1.093 | 0.988, 1.034 | 7 of 7 | faster |
| 63x7 class_to_new | 1.136 | 1.029, 1.253 | 1.143 | 1.076 | 0.991, 1.039 | 7 of 7 | faster |
| 63x7 new_last_row | 0.991 | 0.963, 1.023 | 0.990 | 0.991 | 0.990, 1.013 | 0 of 7 | slower |

Geometric means over all cases
  by place  : 1.000 0.990 0.989 1.002 0.999 1.003 | control 1.000 1.005 1.001 1.003 1.003 1.004
  by process: 1.013 1.000 1.004 0.982 0.994 0.997 0.990 | control 1.000 1.000 1.014 1.001 1.002 1.001 1.000
  port built first (even places), last (odd): 0.996 0.998
  3x2  : 0.940, by process 0.938 0.951 0.945 0.937 0.938 0.938 0.933
  8x3  : 0.995, by process 1.003 0.994 1.015 0.979 1.003 0.996 0.978
  32x7 : 1.039, by process 1.050 1.052 1.051 1.018 1.045 1.037 1.019
  63x7 : 1.017, by process 1.062 1.008 1.008 0.994 0.993 1.020 1.035
  all  : CPU 0.997, cycles 0.997, instructions 0.994, control 1.003
  spread (standard deviation of the logarithm): between places in one process 0.026, between processes at one place 0.030, control between places 0.006
  the same six changes in the harness as it is, by process: 1.053 1.016 1.043 1.016 1.029 1.040 1.076 geometric mean 1.039

- **The group is level, not faster: 0.997 (control 1.003).** The seven processes give 0.982 to 1.013, the six places 0.989 to 1.003.
- **Its cases have directions.** Against today's Rust `class` and `row` are slower on all four tables (0.87 to 0.98), `insert` on three (0.86 to 0.98). `new_class` and `class_to_new` are faster on all tables but
  the smallest (1.04 to 1.24). `new_last_row` is 0.97 to 0.99 and only on 32x7 faster (1.050).
- **The harness as it is overstates the group.** For the same six changes it gives 1.039 (1.016 to 1.076). The port's times agree in both. Today's Rust has two speeds in the harness: 32x7 `class` takes 144
  to 147 ns in three processes and 170 to 179 ns in four, while the port takes 158 to 160 in all seven (`sides.txt`). At my 42 placements it took 140 to 159 ns, never the slow speed. The speed does
  not change while a process runs, so the process's own pairs and its control show nothing. The 0.993, 1.014 and 1.112 of the first check fit this (inferred).
- **On 63 rows single cells swing from 0.64 to 1.47** on `class`, `row` and `insert`, while Rust against Rust elsewhere stays within 0.976 to 1.011. One process says nothing about these.
- What decides the speed of a process is not settled by this run: moving the tables did not bring the slow speed back. 8.7 gives the answer: the allocator.

### 8.5 Folds whose caller uses every bin (shipping, private benchmark patch)

The harness as it is returns the matched count and two bins of each fold. The patch passes all bins that a caller gets to the caller and combines them, and asserts before each case that the three
forms return the same bins. Seven processes, none failed, load 228 to 321. m61check2-folds-ship: 09:15:19 to 09:42:49: qfix-group-debug 09:15:19 to 09:20:55 (20%); pagesdb-instr2 09:15:19 to 09:42:49 (100%); harden4-accepted-2 09:15:19 to 09:42:49 (100%); qfix-group-ship 09:21:09 to 09:42:49 (79%).
Raw: `joint-independent-2-folds-ship/`. All 192 comparisons are resolved.

| Group | cases | today's Rust: CPU | instructions | f / s / - | safe Rust, same layout: CPU | instructions | f / s / - |
|---|---|---|---|---|---|---|---|
| Row groups, every bin used | 52 | 1.090 | 1.112 | 51 / 0 / 1 | 1.002 | 1.012 | 24 / 14 / 14 |
| Row groups, as it is (8.2) | 52 | 1.088 | 1.121 | 46 / 3 / 3 | 1.020 | 1.014 | 37 / 1 / 14 |
| Class groups, every bin used | 44 | 1.075 | 1.049 | 38 / 6 / 0 | 0.963 | 0.981 | 1 / 39 / 4 |
| Class groups, as it is (8.2) | 44 | 1.085 | 1.060 | 38 / 5 / 1 | 0.960 | 0.977 | 2 / 38 / 4 |

- Leaving bins unused did not flatter the port against today's Rust. Row groups lose all their slower cases, class groups have six instead of five.
- Against the safe Rust the row groups fall from 1.020 to 1.002: level.

Every case below 1.00:

    Against today's Rust, 6 of 96 cases slower (CPU ratio, instruction ratio):
      fold_classes_9x8_not_one 0.900 0.875, fold_classes_9x8_all 0.961 0.959, fold_classes_9x8_not_half 0.967 0.978, fold_classes_3x2_not_one 0.969 1.054,
      fold_classes_9x8_half 0.969 0.974, fold_classes_3x2_one 0.979 1.046
    Against today's Rust, 0 of 96 cases below 1.00 without a direction (CPU ratio, instruction ratio):
      none
    Against safe Rust with the same layout, 53 of 96 cases slower (CPU ratio, instruction ratio):
      fold_classes_9x8_not_one 0.827 0.852, fold_rows_64x3_not_one 0.877 0.988, fold_rows_64x8_not_one 0.885 0.990, fold_rows_48x2_not_one 0.891 0.993,
      fold_classes_3x2_not_one 0.897 0.956, fold_classes_3x2_one 0.904 0.954, fold_classes_8x3_not_one 0.911 0.904, fold_classes_8x3_all 0.921 0.908,
      fold_rows_32x8_not_one 0.935 1.003, fold_classes_8x3_two 0.936 0.915, fold_classes_9x8_half 0.941 0.937, fold_classes_9x8_one 0.942 0.942,
      fold_classes_9x8_not_half 0.943 0.938, fold_classes_8x3_one 0.947 0.932, fold_classes_9x8_all 0.948 0.936, fold_classes_9x8_two 0.948 0.940,
      fold_classes_3x2_all 0.954 0.948, fold_classes_3x2_two 0.956 0.948, fold_classes_32x8_one 0.964 0.985, fold_classes_16x4_not_one 0.966 0.959,
      fold_classes_48x2_one 0.966 1.002, fold_classes_16x4_two 0.967 0.968, fold_classes_16x8_not_one 0.967 0.947, fold_classes_48x2_not_one 0.967 1.004,
      fold_classes_16x4_one 0.969 0.965, fold_classes_16x8_one 0.969 0.965, fold_classes_32x8_not_one 0.970 1.020, fold_classes_16x8_two 0.972 0.970,
      fold_classes_64x3_one 0.972 1.015, fold_classes_48x2_two 0.973 1.020, fold_classes_16x4_all 0.974 0.970, fold_classes_48x2_all 0.974 1.020,
      fold_classes_64x8_one 0.976 1.015, fold_classes_16x8_half 0.977 0.975, fold_classes_64x3_two 0.978 1.038, fold_rows_16x4_not_one 0.978 1.013,
      fold_rows_16x8_not_one 0.978 1.016, fold_classes_32x8_two 0.980 0.996, fold_classes_16x8_not_half 0.981 0.976, fold_classes_64x3_not_one 0.981 1.044,
      fold_classes_64x8_two 0.984 1.034, fold_classes_32x8_half 0.985 1.004, fold_classes_32x8_not_half 0.986 1.005, fold_classes_32x8_all 0.991 1.010,
      fold_classes_64x3_all 0.992 1.049, fold_rows_48x2_all 0.992 0.999, fold_rows_64x3_all 0.992 0.999, fold_rows_64x3_half 0.994 1.000, fold_rows_64x8_half 0.994
      1.000, fold_rows_64x8_not_half 0.994 1.000, fold_rows_32x8_all 0.995 1.000, fold_rows_48x2_not_half 0.995 1.001, fold_rows_16x4_all 0.996 1.002
    Against safe Rust with the same layout, 9 of 96 cases below 1.00 without a direction (CPU ratio, instruction ratio):
      fold_classes_16x8_all 0.992 0.977, fold_rows_64x8_all 0.993 0.999, fold_classes_64x8_half 0.994 1.048, fold_classes_64x8_not_half 0.995 1.049,
      fold_rows_64x3_not_half 0.995 1.000, fold_rows_48x2_half 0.996 1.000, fold_rows_16x8_all 0.997 1.003, fold_rows_32x8_not_half 0.997 1.003, fold_rows_32x8_half
      0.998 1.002

### 8.6 Freeze before the comparison

At 2026-12-25 11:55:01, before I opened `benchmarks/makoto-port/joint-table.md` or entry 61 of `docs/makoto-port.md`, I froze the analysis scripts, the benchmark patch and every raw and summarized shipping result:
`joint-independent-2-freeze.sha256` (sha256 7baa51e8a339d56dfac0436d8cbb7e57c8309f90c5eff3fb7bfc958c34298e89). This file, up to the end of 8.5, had sha256
e89d90d63ec3dfcca7b9dbc54d7781c70ca9aa12c0fd3c9cdf28a850e15aad6e. The coordinator allowed the comparison before the established campaigns, which are
queued and will be evaluated with the frozen scripts only. The repeated campaign of 8.1 (feature off against on) was also still waiting then; 8.1 was written after it, with the frozen `offon-summary.py`.

    summary.py        274b60202135c249a10338f5173088a57c6e5fe0df2008f37bd21b8c2965af6e
    offon-summary.py  622710ea6b3346b7e6e28e58a5c7f85d5306c08858c201909f6cf70667e51b54
    fresh-table.py    5de5a1a90330fb91d469198085b96fd64cea60ef9005bd76d3355e586d538b15
    below.py          af1417651afe602f68f01c2f0c49379c5715649a1cfb9583ce4679fd34efe15b

### 8.7 Why the published group has two speeds (measured; written after the freeze, changes no table above)

**The allocator decides it, not the place in memory.** The raw files give the instructions of each process, and I had not looked at them one by one before.

- A change of an owned table allocates nothing. Its instruction count is the same in all 14 processes (seven of mine, seven of the implementer's): 942 for Rust and 974 for the port, 32x7 `class`.
- A change of a published table allocates the copy. Today's Rust then takes **2,255, 2,322 or 2,389 instructions**, steps of 67. On 32x7 the three levels mean about 141, 145 and 174 ns.
  The port has 2,326 and about 158 ns in all 14. In 28 of 32 cases a process has the same level for `class`, `row` and `insert` of one table size.
- A program of 25 lines that only calls `malloc` and `free` (`joint-independent-2-alloc.c`) shows the same step: a pair for 64 bytes takes 357 or 424 instructions, fixed for a process. With
  `MallocNanoZone=1` all eight processes gave 244 to 250. That the step in the harness comes from the same place in the system's allocator is inferred from its size and from where it appears.
- The two sides allocate different sizes (rows of 64 against 72 bytes), so luck can hit one side of a process and not the other. The control uses one side only and stays at 1.000.
- My runs at six places (8.4) had the extra 134 instructions in none of 504 process medians, probably because the blocks that I held changed the state of the allocator. So 8.4 is an average over the lower two levels.
- The 72-byte rows have a cost of their own here. For 63 rows the copy is 4,536 bytes instead of 4,032, which is another size class: 977 instead of 845 instructions for the two allocations
  (`joint-independent-2-alloc-table.c`). That belongs to the layout.

**At equal levels the port is slower in all twelve cases of `class`, `row` and `insert`: 0.857 to 0.989** (both sides at their lowest level; as-is runs, placed runs and the implementer's file together,
`joint-independent-2-levels.py`):

    case           extra instructions: Rust as is   Rust placed    port as is   port placed  both lowest  Rust ns  port ns  ratio instr.
    3x2 class      0:2 67:7 134:5                   0:40 67:2      0:12 67:2    0:36 67:6             38     99.7    114.1  0.873 0.984
    3x2 insert     0:2 67:7 134:5                   0:40 67:2      0:14         0:42                  42     85.9    100.1  0.857 0.966
    3x2 row        0:2 67:7 134:5                   0:40 67:2      0:14         0:42                  42    112.9    122.4  0.926 0.953
    8x3 class      0:1 67:6 134:7                   0:10 67:32     0:12 67:2    0:42                  11    117.9    132.5  0.891 0.976
    8x3 insert     0:1 67:6 134:7                   0:10 67:32     0:12 67:2    0:42                  11    104.0    107.3  0.970 0.959
    8x3 row        0:1 67:6 134:7                   0:10 67:32     0:14         0:42                  11    138.1    145.4  0.948 0.950
    32x7 class     0:5 67:4 134:5                   0:12 67:30     0:14         0:35 67:7             15    140.8    156.9  0.896 0.969
    32x7 insert    0:5 67:4 134:5                   0:12 67:30     0:14         0:42                  17    127.6    142.1  0.894 0.955
    32x7 row       0:5 67:4 134:5                   0:12 67:30     0:14         0:42                  17    169.3    176.6  0.960 0.950
    63x7 class     0:5 67:8 134:1                   0:12 67:30     0:14         0:35 67:7             15    242.6    268.7  0.894 0.916
    63x7 insert    0:5 67:8 134:1                   0:12 67:30     0:14         0:42                  17    236.0    239.6  0.989 0.900
    63x7 row       0:5 67:8 134:1                   0:12 67:30     0:14         0:42                  17    282.3    287.7  0.966 0.907

What the harness must change:

1. Give the changes of a published table an allocator with one path: a `#[global_allocator]` for the benchmark that keeps one free list per size, for both sides, or at the least `MallocNanoZone=1`
   and a check that each side has one instruction count in all processes. I have not tried either in the harness.
2. Print the instruction counts of every process beside the ratio, and do not take a median over processes whose counts differ by 67 or 134.
3. Time the control against a second Rust table that is built apart, not against the same one.

I had written a benchmark that prints addresses (`bench_makoto_joint_where` in the patch). It was never run, and it is no longer needed. The other executables were built before it was added.

### 8.8 The established profile (LTO off, 16 units): queued, not measured

Three campaigns of mine wait in the line of `heavy.sh`: `m61check2-asis-est`, `m61check2-offon-est` and `m61check2-fresh-est` (scripts `one-asis-est.sh`, `one-offon-est.sh`, `one-fresh-est.sh` in
`target/makoto-port/m61check2/bin/`, executables in the scratch directory). Evaluate them with the frozen scripts only:

    python3 joint-independent-2-summary.py RAW/asis-est > RAW/asis-est/summary.txt;  python3 joint-independent-2-below.py RAW/asis-est/summary.txt
    python3 joint-independent-2-summary.py RAW/fresh-est > RAW/fresh-est/summary.txt;  python3 joint-independent-2-fresh-table.py RAW/fresh-est/summary.txt
    python3 joint-independent-2-offon-summary.py RAW/offon-est;  python3 joint-independent-2-compare-report.py RAW/asis-est/summary.txt est

with RAW = `target/makoto-port/m61check2/raw`. Not planned in this profile: the six places (8.4) and the folds with every bin used (8.5).

## Stage 9. The implementer's report and entry 61 against my results (read after the freeze)

Both files are unchanged since my copy of 20:26:46 on 24 December. My numbers for the comparison are in `joint-independent-2-compare-report-ship.txt`.

### 9.1 Confirmed

| Statement | Mine |
| --- | --- |
| Shipping, today's Rust: rows 1.088, classes 1.086, batch 0.884, writes 0.987, new tables 0.986, queries 1.002 | 1.088, 1.085, 0.884, 0.988, 0.989, 1.003. No case outside "published" differs by more than 0.019 |
| Shipping, safe Rust with the same layout: rows 1.020, classes 0.960, batch 0.946 | 1.020, 0.960, 0.944. No case differs by more than 0.027 |
| "The gain comes from the layout, not from Makoto" | Yes. With every bin used even the 1.020 on rows is 1.002 (8.5) |
| "A write loses 1 to 2%", queries level | 0.983 to 0.998, 1.003 |
| 63 of 64 rows: 6,733 instructions in Rust, 2,411 in the port, 2,385 in safe Rust | 6,730, 2,408, 2,382 |
| A new class: 1,499 against 1,112 instructions. `class`: 32 more than Rust | The same numbers |
| `shift` has 42 instructions and no division; `open` has two guarded divisions and `close` one; four functions are inline Rust, nine are C | The same in the machine code: `open` 2 divisions, `close` 1, the other seven none. The C text itself also has such guards in `add`, `remove` and `shift` (four each), so "the generated C" should read "the machine code" |
| 954 obligations, 77 examples, 62 rejected changes; the C and the inline Rust | The same, byte for byte, with v6. I did not run v3 |
| Library tests 223 with the feature, 218 without, 488 with all | The same, parallel and on one thread (236, 229 and 501 with the files under `tests/`) |
| The flag is read as often as in Rust and at the same points, nothing reserved, same errors | The same in 23,396,657 lines of my own logs, with 159,835 cancelled and 10,296 refused runs. Rows and classes are visited in the other order, as the report says |
| 67 changed tokens rejected by the self-test | The same in my run of `check.py`. I did not count the 240 other edits |
| "Separate executables with and without the feature were not compared" | True. 8.1 does it |

### 9.2 Wrong or misleading

1. **"A change of a published table ... 1.001×".** The number is an average over allocator levels that a process gets by luck (8.7). The implementer's own file has them: 32x7 `class` 0.893 to 0.913 in six
   processes and 1.101 in one. The same harness gave me 1.035 and the first check 1.013. At equal levels `class`, `row` and `insert` are 0.857 to 0.989. The three digits, and the cases of this group in the two
   lists "below one", mean nothing without the levels.
2. **Entry 61: "After each change the table holds the counts of the Rust table, every total is the sum of its cells and the ranks list the classes in use in the order of their keys."** Lean proves this for
   each contract by itself, given the right rank. It does not prove that the binding computes the right rank, nor that the calls of one change together keep the invariant, nor the totals of a new table (stage 3).
   The entry's list of what is not proved leaves these three out.
3. **"All tests" compare the port with the Rust table.** They do, but no unit test notices if both sides are the Rust table (defect 51). The source check does.
4. **"The first partial check" on fresh keys: 0.785 to 0.859.** Those are changes of a batch without the binding. With my 16 rotating keys the same cases give 0.843 to 0.884, and a write with one new class, binding
   included on both sides, gives 1.004 to 1.632 and 0.976 to 1.430 for a move (8.3).
5. **"The batch cases leave out `bind_order`, where Rust orders its classes, while the port's ranks are timed."** Half of it: the port also binds at the end of a write, and that is left out too. Timing only
   Rust's binding would flatter the port (1.540 to 2.797 for a new class).
6. **"It comes from the call of the compiled function and what the binding does for it"** (`class`, 0.829 to 0.893). Plausible, not shown. I see the same loss with 3 to 4 percent more instructions and 13 to 22 percent more
   cycles, and did not find the cause either.
7. **Entry 61: "Eleven of the others change a comment, a proof step, an unaudited lemma ..."** describes the implementer's own list. Of my 66 edits the script accepted 50, and only two of them are harmless. Other checks and tests
   stop most of the rest (stage 7).

### 9.3 Cannot support

- The column "LTO off, 16 units": my established campaigns are still queued.
- That v3 and v6 give the same code, the 240 other edits, and the 186,018 lines of `joint-sequences.sh` (I used my own harness).
- The figures before the last change to the binding (`joint-earlier.txt`).
