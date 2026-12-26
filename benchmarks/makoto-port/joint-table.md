# Joint count table

**Correction, 2026-12-25.** The
[second independent check](../../docs/makoto-port-source-checks/joint-independent-2-OWN-RESULTS.md)
found that "1.001× with the copy of a published table" below averages over three allocator paths
of the Rust side (2,255, 2,322 or 2,389 instructions for one case, by process; the port always
2,326). At equal paths the port is slower in all twelve `class`, `row` and `insert` cases,
0.857–0.989. The other groups of the shipping table reproduce within 0.004. "The generated C keeps
guards" should read "the machine code keeps guards". The numbers below are unchanged until the
harness is fixed and the cases are measured again.

In the release profile, `makoto-joint` adds up selected rows of the table **1.088×** as fast as the current
Rust code and selected classes **1.086×**, geometric means over 52 and 44 cases. A
change of the table takes longer, **0.884×** in a batch and 1.001× with the copy of a published table.
Complete writes have **0.987×** and complete queries **1.002×**.
65 of 165 cases are below one, and the lowest has 0.761×.

**In a query or a write none of this helps.** A sum over one row takes 44 to 65 ns with the search
for its key, and a complete query 4 to 14 µs. A write loses 1 to 2%.

**The gain comes from the layout, not from Makoto.** Safe Rust with a total beside each row and the
classes in order is as fast or faster on classes and changes, and about 2% slower on rows: against it the port has 1.020× on rows, 0.960× on classes and
0.946× on changes. What the port adds over such Rust code is the proof, not speed. `makoto-joint` stays off by default.

Ratios divide Rust thread CPU time by Makoto thread CPU time. **Above one
favors Makoto.** Each figure is the median of seven process runs.

## What moved to Makoto

An index keeps how many documents have each pair of values of two of its fields, for
at most 64 rows and 8 classes. Grouped counts with a filter on one of the two fields read
this table and no document. With `makoto-joint`, [Makoto](../../crates/kasumi-query/makoto/joint/README.md)
owns the counts, the totals, the places of the classes and their order, and adds up the selected
rows and classes.

These stay in Rust, so their cost is the same with the feature:

- The choice of the two fields and the join by ID that builds a table.
- Keys and the search for them, and the mask that a filter gives.
- Every read of the cancellation flag, and the limits on candidates.

`rebuild`, `others`, `highest` and `fold_row` are inline Rust, the other nine functions C.

## Release profile

| Work | Cases | Shipping, geometric mean (lowest–highest) | LTO off, 16 units | Below 1, shipping |
| --- | ---: | ---: | ---: | ---: |
| Sum over rows | 52 | 1.088 (0.973–2.016) | 1.255 (1.066–2.127) | 6 |
| Sum over classes | 44 | 1.086 (0.885–1.254) | 1.313 (1.073–1.738) | 5 |
| Change in a batch | 28 | 0.884 (0.761–0.997) | 0.875 (0.750–0.971) | 28 |
| Change of a published table | 28 | 1.001 (0.896–1.198) | 0.994 (0.866–1.198) | 17 |
| Complete write | 6 | 0.987 (0.978–0.994) | 0.988 (0.981–0.992) | 6 |
| New table | 2 | 0.986 (0.983–0.990) | 0.989 (0.987–0.992) | 2 |
| Complete query | 5 | 1.002 (0.998–1.010) | 1.005 (1.001–1.016) | 1 |
| Sum over rows, against the same layout in Rust | 52 | 1.020 (0.990–1.058) | 1.120 (1.018–1.353) | 3 |
| Sum over classes, against the same layout in Rust | 44 | 0.960 (0.804–1.039) | 1.364 (1.099–2.084) | 42 |
| Change in a batch, against the same layout in Rust | 28 | 0.946 (0.793–1.003) | 1.012 (0.892–1.070) | 26 |
| Change of a published table, against the same layout in Rust | 28 | 0.967 (0.870–1.004) | 1.001 (0.910–1.038) | 26 |

- **Shipping** is the workspace release profile, with thin LTO and one codegen
  unit.
- **The cancellation check** of test builds, which the harness uses, reads a second flag, on both
  sides. The check that ships was measured before the last change to the binding, with the same compiled
  functions: 1.086 on rows, 1.039 on classes, 0.872 for changes in a batch and 1.002 for queries, where the release profile then
  had 1.086, 1.084, 0.888 and 1.003 ([log](joint-earlier.txt)).
- **LTO off, 16 units** is the profile of the older reports.
- **The Rust table** is the code of a build without the feature. **The same layout in
  Rust** is [safe Rust](#where-the-difference-comes-from) with the row totals and ranks of the port.

The spread of the controls, which time Rust against itself, and the machine load were:

- Shipping: control medians 0.995–1.004, single processes 0.794–1.207; pairs on P, E and both 64%, 4%, 32%; load 136–218
- LTO off, 16 units: control medians 0.994–1.007, single processes 0.814–1.275; pairs on P, E and both 62%, 4%, 34%; load 216–287

## Where the difference comes from

[A third table](../../crates/kasumi-query/src/joint_counts/makoto/bench/improved.rs) has the
layout of the port and safe Rust in place of each compiled function. It is only built
for tests. Machine code and instruction counts are those of the shipping executable.

- **Sums over rows gain from the order of the words, not from Makoto.** The Rust table finds
  the class of each published group through a list of places, for every selected row and with a bounds check. For 63
  of 64 rows with 8 classes it executes 6,733 instructions and the port 2,411. The port adds the nine words of
  a row as they lie, four additions of pairs and one of a single word, and puts the eight sums in
  order once at the end. Safe Rust with this layout takes 2,385 instructions and the same time
  (0.998×). With one or two selected rows, most of the time goes to the search for keys and both are close to
  the Rust table.
- **Sums over classes gain in tables of 16 and more rows**, at 1.041–1.254×, where the compiled
  loop adds in pairs without a bounds check. Tables of 3 to 9 rows have 0.885–1.069×. Rust has no call there and
  its loop is short. Safe Rust with the row totals of the port is faster than both on them, and the port has
  0.804–0.955× of its speed.
- **Changes lose.** The port keeps the total of each row and the order of the classes with every change.
  The Rust table finds an empty row by a look at its eight counts, and sorts nothing until a batch
  is published. A new class costs 1,499 instructions instead of 1,112 in the largest table, and safe Rust with
  the same layout costs as much as the port (1.003×).
- **A move between two classes in use** has 0.829–0.893×, although the port executes only 32
  instructions more than the Rust table. Safe Rust with the same layout does not have this loss: the port has 0.793–0.885× of
  its speed. So it comes from the call of the compiled function and what the binding does for it. `shift` has 42
  instructions, no division and only the tests of its source. Which step costs the 7 to 11 ns was not found.
- **A published table** pays the same and gets some of it back in `bind_order`. The port compares the
  classes in order with the new dictionary, where Rust searches each one. A new class has
  1.004–1.198× there.
- **Complete writes, new tables and queries.** The table is a small part of them. Writes and builds
  lose 1–2%, which is a little more than the instructions that the port adds (up to 1.6%). Queries are level.

The generated C keeps guards of the form `i < len ? i : i % len` in `open` (two) and `close` (one), which move the
rows behind a new or an empty one. A position in bounds never reaches the division. The other seven C functions
contain none. In a build with LTO off the binding decides more than the kernel: converting the nine words of a row with `array::map` was not inlined there and
gave 0.811× for sums over rows, and naming the nine words gives 1.255×. [An earlier
log](joint-earlier.txt) has the figures before this and one other change to the binding.

## Cases below one

**Shipping**, 65 of 165 cases against the Rust table:

- `joint_update_batch_`: `32x7_class_to_new` 0.761, `63x7_class_to_new` 0.767, `8x3_class_to_new` 0.768, `3x2_class_to_new` 0.770, `32x7_new_class` 0.778, `63x7_new_class` 0.788, `3x2_new_class` 0.795, `8x3_new_class` 0.799, `3x2_class` 0.829, `8x3_class` 0.851, `32x7_class` 0.876, `63x7_class` 0.893, `8x3_new_first_row` 0.899, `3x2_insert` 0.917, `8x3_row` 0.918, `32x7_new_first_row` 0.923, `63x7_new_first_row` 0.935, `3x2_new_first_row` 0.939, `3x2_new_last_row` 0.944, `3x2_row` 0.948, `8x3_new_last_row` 0.949, `32x7_insert` 0.953, `32x7_new_last_row` 0.963, `63x7_new_last_row` 0.963, `63x7_row` 0.968, `32x7_row` 0.969, `63x7_insert` 0.994, `8x3_insert` 0.997
- `joint_fold_classes_`: `9x8_not_one` 0.885, `9x8_all` 0.956, `9x8_not_half` 0.966, `9x8_half` 0.972, `3x2_not_one` 0.991
- `joint_update_published_`: `32x7_class` 0.896, `3x2_class` 0.900, `3x2_insert` 0.904, `63x7_class` 0.906, `32x7_insert` 0.908, `8x3_class` 0.912, `32x7_row` 0.973, `63x7_row` 0.978, `3x2_new_first_row` 0.985, `63x7_new_last_row` 0.987, `8x3_new_first_row` 0.988, `3x2_row` 0.989, `63x7_new_first_row` 0.989, `8x3_row` 0.990, `8x3_new_last_row` 0.994, `63x7_insert` 0.995, `3x2_new_last_row` 0.996
- `joint_fold_rows_`: `64x3_all` 0.973, `48x2_all` 0.985, `64x3_not_half` 0.990, `48x2_half` 0.995, `64x3_half` 0.995, `48x2_not_half` 0.997
- `joint_write_`: `63x7_row` 0.978, `63x7_new_row` 0.982, `63x7_class` 0.988, `8x3_new_row` 0.990, `8x3_row` 0.992, `8x3_class` 0.994
- `joint_build_`: `8x3` 0.983, `63x7` 0.990
- `cutoff_query_joint_`: `in_8` 0.998

**LTO off, 16 units**, 54 of 165 cases against the Rust table:

- `joint_update_batch_`: `32x7_class_to_new` 0.750, `32x7_new_class` 0.750, `3x2_class_to_new` 0.751, `8x3_class_to_new` 0.752, `63x7_class_to_new` 0.756, `63x7_new_class` 0.759, `8x3_new_class` 0.768, `3x2_new_class` 0.775, `3x2_class` 0.850, `8x3_class` 0.861, `32x7_class` 0.884, `63x7_class` 0.891, `3x2_insert` 0.910, `8x3_row` 0.918, `3x2_row` 0.921, `8x3_new_first_row` 0.927, `32x7_insert` 0.932, `32x7_new_first_row` 0.937, `63x7_new_first_row` 0.937, `3x2_new_first_row` 0.938, `63x7_row` 0.939, `8x3_insert` 0.944, `3x2_new_last_row` 0.955, `63x7_insert` 0.955, `32x7_row` 0.957, `8x3_new_last_row` 0.961, `32x7_new_last_row` 0.969, `63x7_new_last_row` 0.971
- `joint_update_published_`: `3x2_class` 0.866, `8x3_class` 0.883, `3x2_insert` 0.888, `32x7_class` 0.916, `3x2_row` 0.935, `32x7_insert` 0.942, `8x3_insert` 0.948, `8x3_row` 0.952, `63x7_class` 0.963, `3x2_new_first_row` 0.970, `63x7_row` 0.973, `8x3_new_first_row` 0.973, `3x2_new_last_row` 0.974, `63x7_insert` 0.975, `8x3_new_last_row` 0.980, `32x7_row` 0.983, `63x7_new_first_row` 0.990, `63x7_new_last_row` 0.996
- `joint_write_`: `63x7_class` 0.981, `63x7_row` 0.987, `8x3_new_row` 0.988, `63x7_new_row` 0.989, `8x3_row` 0.991, `8x3_class` 0.992
- `joint_build_`: `8x3` 0.987, `63x7` 0.992

**Shipping, against the same layout in Rust**, 97 of 152 cases:

- `joint_safe_update_batch_`: `3x2_class` 0.793, `8x3_class` 0.842, `32x7_class` 0.867, `63x7_class` 0.885, `3x2_insert` 0.917, `8x3_row` 0.917, `8x3_new_first_row` 0.934, `32x7_insert` 0.936, `3x2_class_to_new` 0.943, `63x7_row` 0.956, `3x2_new_last_row` 0.959, `3x2_new_first_row` 0.960, `3x2_row` 0.960, `8x3_new_last_row` 0.962, `32x7_new_last_row` 0.966, `8x3_insert` 0.966, `63x7_new_last_row` 0.967, `32x7_new_first_row` 0.968, `32x7_class_to_new` 0.970, `63x7_class_to_new` 0.970, `32x7_row` 0.973, `63x7_insert` 0.977, `63x7_new_first_row` 0.977, `3x2_new_class` 0.980, `8x3_new_class` 0.981, `8x3_class_to_new` 0.994
- `joint_safe_fold_classes_`: `9x8_not_one` 0.804, `8x3_not_one` 0.898, `3x2_not_one` 0.908, `3x2_one` 0.913, `8x3_all` 0.921, `8x3_two` 0.933, `8x3_one` 0.941, `9x8_half` 0.941, `9x8_not_half` 0.941, `9x8_two` 0.941, `9x8_all` 0.942, `3x2_all` 0.952, `3x2_two` 0.952, `16x4_not_one` 0.953, `48x2_not_one` 0.955, `9x8_one` 0.955, `32x8_one` 0.960, `16x4_one` 0.962, `16x4_two` 0.962, `64x3_one` 0.964, `16x8_one` 0.967, `48x2_two` 0.968, `48x2_all` 0.969, `64x8_one` 0.969, `32x8_not_one` 0.970, `16x8_not_one` 0.971, `16x8_two` 0.972, `48x2_one` 0.972, `16x4_all` 0.974, `32x8_two` 0.974, `64x3_not_one` 0.974, `64x3_two` 0.979, `16x8_not_half` 0.980, `32x8_not_half` 0.981, `16x8_half` 0.982, `32x8_half` 0.983, `64x8_two` 0.984, `64x3_all` 0.989, `16x8_all` 0.993, `64x8_not_half` 0.994, `32x8_all` 0.996, `64x8_half` 0.997
- `joint_safe_update_published_`: `3x2_class` 0.870, `8x3_class` 0.873, `3x2_insert` 0.879, `32x7_class` 0.897, `32x7_insert` 0.918, `63x7_class` 0.926, `3x2_row` 0.968, `8x3_row` 0.971, `8x3_new_last_row` 0.973, `3x2_new_last_row` 0.979, `8x3_new_first_row` 0.980, `32x7_row` 0.981, `8x3_insert` 0.983, `8x3_class_to_new` 0.984, `3x2_new_first_row` 0.988, `63x7_new_class` 0.988, `8x3_new_class` 0.988, `63x7_insert` 0.990, `32x7_new_class` 0.991, `32x7_class_to_new` 0.992, `32x7_new_first_row` 0.992, `63x7_class_to_new` 0.992, `63x7_row` 0.992, `63x7_new_first_row` 0.995, `32x7_new_last_row` 0.997, `63x7_new_last_row` 0.999
- `joint_safe_fold_rows_`: `64x3_not_one` 0.990, `48x2_not_one` 0.992, `64x8_not_one` 0.998

## Cancellation and memory

Both sides read the flag once before each operand of a filter and once before each selected row or
class. The port keeps the number of reads and takes the highest row or class first, where Rust takes the
lowest. Neither side reserves memory for the table or for a sum, and the port does no work
before the first read that Rust does not do.

[One harness](joint-sequences.sh) builds the library without `cfg(test)` from a copy that logs every
flag read with its file, every document read and every reservation. It runs 5 tables through
two changes and counts with 38 filters on each generation, whole and cancelled at each event. Builds with and
without the feature gave the same 186,018 lines, SHA-256 `2e687a6c…`. The whole queries make
176,819 flag reads, 6,698 of them in the table.

## Cases

A name gives the rows and classes of the table and then the filter: one, two, half or all keys, or
the complement of one or of half. A change in a batch goes to a table that the batch owns, and the time is that
of one change. A change of a published table copies it first and binds it to the next dictionaries, as a write
does. `class` moves a document to another class of its row, `row` to another row, `insert` adds one, and
the others bring a new class or row.

### Sum over rows

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_fold_rows_3x2_one` | 44.5 | 47.8 | 1.070 | 1.101 |
| `joint_fold_rows_3x2_two` | 64.8 | 67.7 | 1.042 | 1.101 |
| `joint_fold_rows_3x2_all` | 86.2 | 88.0 | 1.026 | 1.251 |
| `joint_fold_rows_3x2_not_one` | 46.7 | 49.5 | 1.060 | 1.161 |
| `joint_fold_rows_8x3_one` | 51.0 | 54.0 | 1.061 | 1.342 |
| `joint_fold_rows_8x3_two` | 75.7 | 78.9 | 1.043 | 1.278 |
| `joint_fold_rows_8x3_all` | 232.5 | 236.5 | 1.013 | 1.168 |
| `joint_fold_rows_8x3_not_one` | 59.4 | 65.9 | 1.105 | 1.562 |
| `joint_fold_rows_8x3_half` | 124.3 | 127.7 | 1.024 | 1.246 |
| `joint_fold_rows_8x3_not_half` | 126.1 | 128.4 | 1.019 | 1.238 |
| `joint_fold_rows_9x8_one` | 56.9 | 61.7 | 1.082 | 1.278 |
| `joint_fold_rows_9x8_two` | 89.1 | 96.2 | 1.069 | 1.212 |
| `joint_fold_rows_9x8_all` | 307.3 | 328.2 | 1.058 | 1.171 |
| `joint_fold_rows_9x8_not_one` | 66.0 | 86.2 | 1.305 | 1.656 |
| `joint_fold_rows_9x8_half` | 148.1 | 157.4 | 1.063 | 1.188 |
| `joint_fold_rows_9x8_not_half` | 150.1 | 161.5 | 1.074 | 1.246 |
| `joint_fold_rows_16x4_one` | 56.1 | 59.5 | 1.061 | 1.302 |
| `joint_fold_rows_16x4_two` | 85.9 | 89.8 | 1.044 | 1.102 |
| `joint_fold_rows_16x4_all` | 518.1 | 527.5 | 1.018 | 1.146 |
| `joint_fold_rows_16x4_not_one` | 74.0 | 90.9 | 1.232 | 1.849 |
| `joint_fold_rows_16x4_half` | 264.3 | 269.5 | 1.020 | 1.166 |
| `joint_fold_rows_16x4_not_half` | 267.2 | 269.9 | 1.019 | 1.170 |
| `joint_fold_rows_16x8_one` | 57.8 | 69.4 | 1.087 | 1.276 |
| `joint_fold_rows_16x8_two` | 86.2 | 92.2 | 1.069 | 1.174 |
| `joint_fold_rows_16x8_all` | 534.6 | 577.6 | 1.051 | 1.152 |
| `joint_fold_rows_16x8_not_one` | 75.3 | 111.1 | 1.494 | 1.856 |
| `joint_fold_rows_16x8_half` | 272.6 | 285.6 | 1.060 | 1.184 |
| `joint_fold_rows_16x8_not_half` | 264.9 | 281.0 | 1.058 | 1.186 |
| `joint_fold_rows_32x8_one` | 60.8 | 65.7 | 1.074 | 1.259 |
| `joint_fold_rows_32x8_two` | 95.8 | 102.1 | 1.063 | 1.213 |
| `joint_fold_rows_32x8_all` | 1,195.5 | 1,228.5 | 1.019 | 1.133 |
| `joint_fold_rows_32x8_not_one` | 98.6 | 173.4 | 1.761 | 2.003 |
| `joint_fold_rows_32x8_half` | 595.3 | 623.2 | 1.038 | 1.139 |
| `joint_fold_rows_32x8_not_half` | 594.9 | 627.8 | 1.047 | 1.155 |
| `joint_fold_rows_48x2_one` | 63.7 | 67.0 | 1.050 | 1.074 |
| `joint_fold_rows_48x2_two` | 108.4 | 107.7 | 1.029 | 1.066 |
| `joint_fold_rows_48x2_all` | 2,007.3 | 1,972.2 | 0.985 | 1.085 |
| `joint_fold_rows_48x2_not_one` | 129.5 | 151.3 | 1.168 | 1.785 |
| `joint_fold_rows_48x2_half` | 1,002.2 | 1,002.3 | 0.995 | 1.078 |
| `joint_fold_rows_48x2_not_half` | 1,002.5 | 996.3 | 0.997 | 1.071 |
| `joint_fold_rows_64x3_one` | 64.0 | 67.0 | 1.049 | 1.271 |
| `joint_fold_rows_64x3_two` | 105.6 | 108.2 | 1.035 | 1.202 |
| `joint_fold_rows_64x3_all` | 2,756.2 | 2,648.3 | 0.973 | 1.078 |
| `joint_fold_rows_64x3_not_one` | 148.5 | 198.0 | 1.330 | 1.942 |
| `joint_fold_rows_64x3_half` | 1,336.4 | 1,316.0 | 0.995 | 1.098 |
| `joint_fold_rows_64x3_not_half` | 1,320.2 | 1,302.1 | 0.990 | 1.099 |
| `joint_fold_rows_64x8_one` | 65.5 | 70.1 | 1.070 | 1.246 |
| `joint_fold_rows_64x8_two` | 107.2 | 113.1 | 1.062 | 1.140 |
| `joint_fold_rows_64x8_all` | 2,829.0 | 2,797.9 | 1.008 | 1.113 |
| `joint_fold_rows_64x8_not_one` | 148.5 | 298.9 | 2.016 | 2.127 |
| `joint_fold_rows_64x8_half` | 1,347.1 | 1,383.5 | 1.034 | 1.130 |
| `joint_fold_rows_64x8_not_half` | 1,326.2 | 1,382.4 | 1.029 | 1.134 |

### Sum over classes

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_fold_classes_3x2_one` | 41.8 | 42.2 | 1.009 | 1.444 |
| `joint_fold_classes_3x2_two` | 56.6 | 57.5 | 1.023 | 1.223 |
| `joint_fold_classes_3x2_all` | 56.2 | 57.2 | 1.025 | 1.227 |
| `joint_fold_classes_3x2_not_one` | 42.0 | 41.6 | 0.991 | 1.461 |
| `joint_fold_classes_8x3_one` | 41.1 | 44.2 | 1.069 | 1.388 |
| `joint_fold_classes_8x3_two` | 59.2 | 61.2 | 1.026 | 1.227 |
| `joint_fold_classes_8x3_all` | 82.3 | 83.0 | 1.016 | 1.225 |
| `joint_fold_classes_8x3_not_one` | 46.7 | 48.4 | 1.031 | 1.318 |
| `joint_fold_classes_9x8_one` | 41.6 | 42.9 | 1.026 | 1.457 |
| `joint_fold_classes_9x8_two` | 74.9 | 74.9 | 1.003 | 1.252 |
| `joint_fold_classes_9x8_all` | 285.3 | 274.5 | 0.956 | 1.073 |
| `joint_fold_classes_9x8_not_one` | 71.8 | 63.6 | 0.885 | 1.316 |
| `joint_fold_classes_9x8_half` | 137.9 | 133.0 | 0.972 | 1.156 |
| `joint_fold_classes_9x8_not_half` | 140.0 | 135.7 | 0.966 | 1.160 |
| `joint_fold_classes_16x4_one` | 42.2 | 52.8 | 1.254 | 1.439 |
| `joint_fold_classes_16x4_two` | 65.5 | 73.9 | 1.133 | 1.393 |
| `joint_fold_classes_16x4_all` | 107.1 | 115.2 | 1.075 | 1.365 |
| `joint_fold_classes_16x4_not_one` | 51.6 | 59.1 | 1.141 | 1.648 |
| `joint_fold_classes_16x8_one` | 42.0 | 52.7 | 1.240 | 1.438 |
| `joint_fold_classes_16x8_two` | 73.9 | 82.0 | 1.109 | 1.347 |
| `joint_fold_classes_16x8_all` | 279.9 | 293.6 | 1.048 | 1.209 |
| `joint_fold_classes_16x8_not_one` | 69.2 | 81.9 | 1.189 | 1.738 |
| `joint_fold_classes_16x8_half` | 135.8 | 145.1 | 1.068 | 1.287 |
| `joint_fold_classes_16x8_not_half` | 135.2 | 146.7 | 1.067 | 1.288 |
| `joint_fold_classes_32x8_one` | 45.0 | 50.1 | 1.110 | 1.254 |
| `joint_fold_classes_32x8_two` | 79.8 | 84.8 | 1.066 | 1.240 |
| `joint_fold_classes_32x8_all` | 300.8 | 313.0 | 1.041 | 1.234 |
| `joint_fold_classes_32x8_not_one` | 88.2 | 99.3 | 1.131 | 1.672 |
| `joint_fold_classes_32x8_half` | 146.9 | 154.8 | 1.051 | 1.241 |
| `joint_fold_classes_32x8_not_half` | 149.0 | 157.1 | 1.044 | 1.247 |
| `joint_fold_classes_48x2_one` | 48.0 | 59.0 | 1.226 | 1.253 |
| `joint_fold_classes_48x2_two` | 69.7 | 81.8 | 1.166 | 1.294 |
| `joint_fold_classes_48x2_all` | 69.4 | 81.1 | 1.165 | 1.299 |
| `joint_fold_classes_48x2_not_one` | 47.4 | 58.0 | 1.219 | 1.266 |
| `joint_fold_classes_64x3_one` | 49.6 | 59.6 | 1.194 | 1.238 |
| `joint_fold_classes_64x3_two` | 74.5 | 85.3 | 1.141 | 1.280 |
| `joint_fold_classes_64x3_all` | 104.5 | 117.8 | 1.132 | 1.289 |
| `joint_fold_classes_64x3_not_one` | 62.8 | 74.9 | 1.189 | 1.352 |
| `joint_fold_classes_64x8_one` | 49.5 | 59.8 | 1.202 | 1.239 |
| `joint_fold_classes_64x8_two` | 91.0 | 101.1 | 1.123 | 1.237 |
| `joint_fold_classes_64x8_all` | 342.0 | 361.6 | 1.059 | 1.251 |
| `joint_fold_classes_64x8_not_one` | 121.3 | 145.5 | 1.180 | 1.606 |
| `joint_fold_classes_64x8_half` | 166.4 | 181.5 | 1.086 | 1.240 |
| `joint_fold_classes_64x8_not_half` | 167.8 | 180.2 | 1.080 | 1.245 |

### Change in a batch

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_update_batch_3x2_class` | 60.4 | 49.3 | 0.829 | 0.850 |
| `joint_update_batch_3x2_row` | 68.8 | 64.3 | 0.948 | 0.921 |
| `joint_update_batch_3x2_insert` | 41.3 | 37.5 | 0.917 | 0.910 |
| `joint_update_batch_3x2_new_class` | 52.2 | 41.5 | 0.795 | 0.775 |
| `joint_update_batch_3x2_class_to_new` | 70.8 | 54.5 | 0.770 | 0.751 |
| `joint_update_batch_3x2_new_first_row` | 54.6 | 51.6 | 0.939 | 0.938 |
| `joint_update_batch_3x2_new_last_row` | 48.3 | 44.9 | 0.944 | 0.955 |
| `joint_update_batch_8x3_class` | 67.6 | 54.3 | 0.851 | 0.861 |
| `joint_update_batch_8x3_row` | 84.6 | 77.0 | 0.918 | 0.918 |
| `joint_update_batch_8x3_insert` | 42.9 | 42.7 | 0.997 | 0.944 |
| `joint_update_batch_8x3_new_class` | 66.2 | 53.0 | 0.799 | 0.768 |
| `joint_update_batch_8x3_class_to_new` | 83.0 | 64.3 | 0.768 | 0.752 |
| `joint_update_batch_8x3_new_first_row` | 69.8 | 61.7 | 0.899 | 0.927 |
| `joint_update_batch_8x3_new_last_row` | 55.1 | 53.9 | 0.949 | 0.961 |
| `joint_update_batch_32x7_class` | 80.1 | 68.3 | 0.876 | 0.884 |
| `joint_update_batch_32x7_row` | 100.1 | 94.6 | 0.969 | 0.957 |
| `joint_update_batch_32x7_insert` | 56.1 | 52.5 | 0.953 | 0.932 |
| `joint_update_batch_32x7_new_class` | 106.4 | 82.5 | 0.778 | 0.750 |
| `joint_update_batch_32x7_class_to_new` | 127.0 | 96.9 | 0.761 | 0.750 |
| `joint_update_batch_32x7_new_first_row` | 106.3 | 97.8 | 0.923 | 0.937 |
| `joint_update_batch_32x7_new_last_row` | 62.3 | 59.6 | 0.963 | 0.969 |
| `joint_update_batch_63x7_class` | 82.3 | 72.9 | 0.893 | 0.891 |
| `joint_update_batch_63x7_row` | 110.3 | 104.5 | 0.968 | 0.939 |
| `joint_update_batch_63x7_insert` | 60.7 | 59.8 | 0.994 | 0.955 |
| `joint_update_batch_63x7_new_class` | 111.6 | 87.8 | 0.788 | 0.759 |
| `joint_update_batch_63x7_class_to_new` | 131.2 | 101.3 | 0.767 | 0.756 |
| `joint_update_batch_63x7_new_first_row` | 153.7 | 144.0 | 0.935 | 0.937 |
| `joint_update_batch_63x7_new_last_row` | 62.9 | 61.0 | 0.963 | 0.971 |

### Change of a published table

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_update_published_3x2_class` | 115.8 | 107.1 | 0.900 | 0.866 |
| `joint_update_published_3x2_row` | 124.1 | 123.9 | 0.989 | 0.935 |
| `joint_update_published_3x2_insert` | 100.3 | 92.4 | 0.904 | 0.888 |
| `joint_update_published_3x2_new_class` | 297.2 | 300.3 | 1.017 | 1.024 |
| `joint_update_published_3x2_class_to_new` | 372.8 | 378.7 | 1.004 | 1.005 |
| `joint_update_published_3x2_new_first_row` | 309.6 | 301.6 | 0.985 | 0.970 |
| `joint_update_published_3x2_new_last_row` | 297.6 | 294.5 | 0.996 | 0.974 |
| `joint_update_published_8x3_class` | 133.7 | 125.5 | 0.912 | 0.883 |
| `joint_update_published_8x3_row` | 148.5 | 145.9 | 0.990 | 0.952 |
| `joint_update_published_8x3_insert` | 109.3 | 111.1 | 1.016 | 0.948 |
| `joint_update_published_8x3_new_class` | 357.7 | 373.7 | 1.044 | 1.045 |
| `joint_update_published_8x3_class_to_new` | 457.8 | 461.4 | 1.024 | 1.033 |
| `joint_update_published_8x3_new_first_row` | 482.1 | 473.6 | 0.988 | 0.973 |
| `joint_update_published_8x3_new_last_row` | 457.7 | 455.3 | 0.994 | 0.980 |
| `joint_update_published_32x7_class` | 159.3 | 143.7 | 0.896 | 0.916 |
| `joint_update_published_32x7_row` | 178.4 | 173.5 | 0.973 | 0.983 |
| `joint_update_published_32x7_insert` | 142.5 | 131.1 | 0.908 | 0.942 |
| `joint_update_published_32x7_new_class` | 568.1 | 694.5 | 1.198 | 1.198 |
| `joint_update_published_32x7_class_to_new` | 685.9 | 796.6 | 1.163 | 1.157 |
| `joint_update_published_32x7_new_first_row` | 1,014.9 | 1,069.0 | 1.049 | 1.039 |
| `joint_update_published_32x7_new_last_row` | 967.2 | 1,010.3 | 1.042 | 1.050 |
| `joint_update_published_63x7_class` | 278.9 | 256.8 | 0.906 | 0.963 |
| `joint_update_published_63x7_row` | 294.5 | 295.6 | 0.978 | 0.973 |
| `joint_update_published_63x7_insert` | 249.6 | 246.5 | 0.995 | 0.975 |
| `joint_update_published_63x7_new_class` | 700.5 | 820.7 | 1.151 | 1.146 |
| `joint_update_published_63x7_class_to_new` | 837.1 | 946.3 | 1.124 | 1.121 |
| `joint_update_published_63x7_new_first_row` | 1,741.6 | 1,724.6 | 0.989 | 0.990 |
| `joint_update_published_63x7_new_last_row` | 1,751.0 | 1,716.0 | 0.987 | 0.996 |

### Complete write

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_write_8x3_class` | 3,203.6 | 3,197.0 | 0.994 | 0.992 |
| `joint_write_8x3_row` | 3,444.1 | 3,410.8 | 0.992 | 0.991 |
| `joint_write_8x3_new_row` | 3,696.4 | 3,655.7 | 0.990 | 0.988 |
| `joint_write_63x7_class` | 3,691.8 | 3,597.0 | 0.988 | 0.981 |
| `joint_write_63x7_row` | 3,965.3 | 3,895.6 | 0.978 | 0.987 |
| `joint_write_63x7_new_row` | 5,815.4 | 5,669.7 | 0.982 | 0.989 |

### New table

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_build_8x3` | 6,889.3 | 6,760.9 | 0.983 | 0.987 |
| `joint_build_63x7` | 51,006.6 | 50,575.5 | 0.990 | 0.992 |

### Complete query

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `cutoff_query_joint_ready` | 4,320.5 | 4,312.8 | 1.001 | 1.003 |
| `cutoff_query_joint_deferred` | 14,138.2 | 14,121.1 | 1.000 | 1.001 |
| `cutoff_query_joint_eq` | 4,315.0 | 4,324.9 | 1.000 | 1.002 |
| `cutoff_query_joint_in_8` | 4,743.3 | 4,722.8 | 0.998 | 1.005 |
| `cutoff_query_joint_not` | 4,427.5 | 4,462.1 | 1.010 | 1.016 |

### Sum over rows, against the same layout in Rust

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_safe_fold_rows_3x2_one` | 44.4 | 47.1 | 1.058 | 1.135 |
| `joint_safe_fold_rows_3x2_two` | 64.5 | 67.0 | 1.039 | 1.141 |
| `joint_safe_fold_rows_3x2_all` | 86.0 | 88.2 | 1.025 | 1.108 |
| `joint_safe_fold_rows_3x2_not_one` | 46.3 | 48.4 | 1.047 | 1.140 |
| `joint_safe_fold_rows_8x3_one` | 50.3 | 53.4 | 1.051 | 1.353 |
| `joint_safe_fold_rows_8x3_two` | 76.7 | 78.4 | 1.033 | 1.278 |
| `joint_safe_fold_rows_8x3_all` | 233.0 | 234.4 | 1.009 | 1.093 |
| `joint_safe_fold_rows_8x3_not_one` | 58.8 | 60.4 | 1.028 | 1.199 |
| `joint_safe_fold_rows_8x3_half` | 125.9 | 127.8 | 1.015 | 1.167 |
| `joint_safe_fold_rows_8x3_not_half` | 125.0 | 127.6 | 1.014 | 1.164 |
| `joint_safe_fold_rows_9x8_one` | 57.7 | 60.8 | 1.047 | 1.297 |
| `joint_safe_fold_rows_9x8_two` | 89.1 | 92.0 | 1.032 | 1.214 |
| `joint_safe_fold_rows_9x8_all` | 304.8 | 305.8 | 1.008 | 1.056 |
| `joint_safe_fold_rows_9x8_not_one` | 66.3 | 69.0 | 1.035 | 1.096 |
| `joint_safe_fold_rows_9x8_half` | 148.1 | 151.6 | 1.018 | 1.125 |
| `joint_safe_fold_rows_9x8_not_half` | 151.3 | 154.9 | 1.016 | 1.085 |
| `joint_safe_fold_rows_16x4_one` | 55.7 | 59.1 | 1.058 | 1.317 |
| `joint_safe_fold_rows_16x4_two` | 85.3 | 88.8 | 1.035 | 1.234 |
| `joint_safe_fold_rows_16x4_all` | 524.6 | 527.8 | 1.004 | 1.052 |
| `joint_safe_fold_rows_16x4_not_one` | 73.2 | 74.7 | 1.026 | 1.088 |
| `joint_safe_fold_rows_16x4_half` | 266.6 | 268.0 | 1.008 | 1.079 |
| `joint_safe_fold_rows_16x4_not_half` | 266.3 | 267.3 | 1.007 | 1.069 |
| `joint_safe_fold_rows_16x8_one` | 56.4 | 59.3 | 1.052 | 1.298 |
| `joint_safe_fold_rows_16x8_two` | 86.5 | 90.2 | 1.030 | 1.214 |
| `joint_safe_fold_rows_16x8_all` | 522.6 | 523.2 | 1.005 | 1.046 |
| `joint_safe_fold_rows_16x8_not_one` | 74.8 | 76.7 | 1.030 | 1.069 |
| `joint_safe_fold_rows_16x8_half` | 268.2 | 270.3 | 1.009 | 1.060 |
| `joint_safe_fold_rows_16x8_not_half` | 265.8 | 268.0 | 1.008 | 1.058 |
| `joint_safe_fold_rows_32x8_one` | 60.6 | 63.6 | 1.045 | 1.278 |
| `joint_safe_fold_rows_32x8_two` | 96.9 | 99.0 | 1.027 | 1.202 |
| `joint_safe_fold_rows_32x8_all` | 1,202.3 | 1,197.6 | 1.003 | 1.047 |
| `joint_safe_fold_rows_32x8_not_one` | 98.4 | 100.7 | 1.021 | 1.046 |
| `joint_safe_fold_rows_32x8_half` | 587.7 | 590.3 | 1.004 | 1.047 |
| `joint_safe_fold_rows_32x8_not_half` | 593.0 | 595.8 | 1.004 | 1.056 |
| `joint_safe_fold_rows_48x2_one` | 64.2 | 67.2 | 1.041 | 1.093 |
| `joint_safe_fold_rows_48x2_two` | 104.1 | 108.2 | 1.024 | 1.096 |
| `joint_safe_fold_rows_48x2_all` | 1,987.5 | 2,004.0 | 1.001 | 1.027 |
| `joint_safe_fold_rows_48x2_not_one` | 131.2 | 127.7 | 0.992 | 1.038 |
| `joint_safe_fold_rows_48x2_half` | 993.2 | 996.6 | 1.002 | 1.035 |
| `joint_safe_fold_rows_48x2_not_half` | 1,005.0 | 1,004.6 | 1.002 | 1.035 |
| `joint_safe_fold_rows_64x3_one` | 64.0 | 66.7 | 1.039 | 1.280 |
| `joint_safe_fold_rows_64x3_two` | 104.5 | 106.9 | 1.023 | 1.212 |
| `joint_safe_fold_rows_64x3_all` | 2,730.3 | 2,735.9 | 1.000 | 1.029 |
| `joint_safe_fold_rows_64x3_not_one` | 149.4 | 147.1 | 0.990 | 1.039 |
| `joint_safe_fold_rows_64x3_half` | 1,317.4 | 1,318.0 | 1.001 | 1.035 |
| `joint_safe_fold_rows_64x3_not_half` | 1,314.1 | 1,318.5 | 1.001 | 1.041 |
| `joint_safe_fold_rows_64x8_one` | 66.5 | 69.7 | 1.046 | 1.259 |
| `joint_safe_fold_rows_64x8_two` | 107.5 | 108.3 | 1.025 | 1.193 |
| `joint_safe_fold_rows_64x8_all` | 2,813.6 | 2,813.2 | 1.001 | 1.018 |
| `joint_safe_fold_rows_64x8_not_one` | 148.6 | 148.5 | 0.998 | 1.026 |
| `joint_safe_fold_rows_64x8_half` | 1,318.9 | 1,321.6 | 1.002 | 1.048 |
| `joint_safe_fold_rows_64x8_not_half` | 1,324.8 | 1,325.5 | 1.002 | 1.025 |

### Sum over classes, against the same layout in Rust

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_safe_fold_classes_3x2_one` | 42.0 | 38.3 | 0.913 | 1.392 |
| `joint_safe_fold_classes_3x2_two` | 57.4 | 53.7 | 0.952 | 1.116 |
| `joint_safe_fold_classes_3x2_all` | 56.2 | 53.4 | 0.952 | 1.120 |
| `joint_safe_fold_classes_3x2_not_one` | 42.0 | 38.3 | 0.908 | 1.398 |
| `joint_safe_fold_classes_8x3_one` | 40.7 | 38.4 | 0.941 | 1.347 |
| `joint_safe_fold_classes_8x3_two` | 59.3 | 55.0 | 0.933 | 1.193 |
| `joint_safe_fold_classes_8x3_all` | 81.5 | 74.8 | 0.921 | 1.222 |
| `joint_safe_fold_classes_8x3_not_one` | 46.6 | 42.1 | 0.898 | 1.195 |
| `joint_safe_fold_classes_9x8_one` | 41.8 | 39.4 | 0.955 | 1.343 |
| `joint_safe_fold_classes_9x8_two` | 74.9 | 70.5 | 0.941 | 1.149 |
| `joint_safe_fold_classes_9x8_all` | 285.1 | 270.5 | 0.942 | 1.099 |
| `joint_safe_fold_classes_9x8_not_one` | 72.7 | 58.6 | 0.804 | 1.310 |
| `joint_safe_fold_classes_9x8_half` | 142.1 | 131.5 | 0.941 | 1.134 |
| `joint_safe_fold_classes_9x8_not_half` | 137.3 | 129.3 | 0.941 | 1.130 |
| `joint_safe_fold_classes_16x4_one` | 42.0 | 40.5 | 0.962 | 1.341 |
| `joint_safe_fold_classes_16x4_two` | 64.8 | 62.4 | 0.962 | 1.308 |
| `joint_safe_fold_classes_16x4_all` | 106.8 | 104.2 | 0.974 | 1.342 |
| `joint_safe_fold_classes_16x4_not_one` | 51.2 | 48.7 | 0.953 | 1.481 |
| `joint_safe_fold_classes_16x8_one` | 42.3 | 40.7 | 0.967 | 1.329 |
| `joint_safe_fold_classes_16x8_two` | 74.1 | 71.7 | 0.972 | 1.253 |
| `joint_safe_fold_classes_16x8_all` | 279.7 | 278.8 | 0.993 | 1.251 |
| `joint_safe_fold_classes_16x8_not_one` | 68.2 | 66.8 | 0.971 | 1.780 |
| `joint_safe_fold_classes_16x8_half` | 136.0 | 133.1 | 0.982 | 1.263 |
| `joint_safe_fold_classes_16x8_not_half` | 135.6 | 133.5 | 0.980 | 1.241 |
| `joint_safe_fold_classes_32x8_one` | 44.8 | 42.9 | 0.960 | 1.325 |
| `joint_safe_fold_classes_32x8_two` | 79.5 | 77.9 | 0.974 | 1.343 |
| `joint_safe_fold_classes_32x8_all` | 304.2 | 302.6 | 0.996 | 1.346 |
| `joint_safe_fold_classes_32x8_not_one` | 87.8 | 84.6 | 0.970 | 2.024 |
| `joint_safe_fold_classes_32x8_half` | 146.0 | 144.3 | 0.983 | 1.385 |
| `joint_safe_fold_classes_32x8_not_half` | 147.5 | 144.2 | 0.981 | 1.379 |
| `joint_safe_fold_classes_48x2_one` | 47.1 | 46.2 | 0.972 | 1.357 |
| `joint_safe_fold_classes_48x2_two` | 69.7 | 67.2 | 0.968 | 1.468 |
| `joint_safe_fold_classes_48x2_all` | 71.5 | 67.8 | 0.969 | 1.470 |
| `joint_safe_fold_classes_48x2_not_one` | 47.3 | 45.6 | 0.955 | 1.369 |
| `joint_safe_fold_classes_64x3_one` | 49.9 | 48.1 | 0.964 | 1.389 |
| `joint_safe_fold_classes_64x3_two` | 74.9 | 73.2 | 0.979 | 1.508 |
| `joint_safe_fold_classes_64x3_all` | 104.3 | 104.1 | 0.989 | 1.600 |
| `joint_safe_fold_classes_64x3_not_one` | 63.3 | 61.7 | 0.974 | 1.603 |
| `joint_safe_fold_classes_64x8_one` | 50.3 | 48.8 | 0.969 | 1.389 |
| `joint_safe_fold_classes_64x8_two` | 90.2 | 89.3 | 0.984 | 1.422 |
| `joint_safe_fold_classes_64x8_all` | 342.0 | 348.5 | 1.016 | 1.453 |
| `joint_safe_fold_classes_64x8_not_one` | 121.1 | 126.4 | 1.039 | 2.084 |
| `joint_safe_fold_classes_64x8_half` | 166.0 | 166.1 | 0.997 | 1.477 |
| `joint_safe_fold_classes_64x8_not_half` | 166.8 | 164.9 | 0.994 | 1.481 |

### Change in a batch, against the same layout in Rust

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_safe_update_batch_3x2_class` | 62.9 | 48.6 | 0.793 | 0.892 |
| `joint_safe_update_batch_3x2_row` | 69.7 | 65.8 | 0.960 | 1.062 |
| `joint_safe_update_batch_3x2_insert` | 41.0 | 37.1 | 0.917 | 1.020 |
| `joint_safe_update_batch_3x2_new_class` | 52.2 | 51.1 | 0.980 | 1.057 |
| `joint_safe_update_batch_3x2_class_to_new` | 71.1 | 66.9 | 0.943 | 0.994 |
| `joint_safe_update_batch_3x2_new_first_row` | 54.8 | 52.5 | 0.960 | 1.018 |
| `joint_safe_update_batch_3x2_new_last_row` | 47.8 | 46.1 | 0.959 | 1.045 |
| `joint_safe_update_batch_8x3_class` | 67.2 | 53.5 | 0.842 | 0.903 |
| `joint_safe_update_batch_8x3_row` | 85.2 | 76.8 | 0.917 | 1.038 |
| `joint_safe_update_batch_8x3_insert` | 43.0 | 41.7 | 0.966 | 1.034 |
| `joint_safe_update_batch_8x3_new_class` | 66.0 | 64.6 | 0.981 | 1.070 |
| `joint_safe_update_batch_8x3_class_to_new` | 83.3 | 82.9 | 0.994 | 0.989 |
| `joint_safe_update_batch_8x3_new_first_row` | 69.2 | 64.9 | 0.934 | 1.005 |
| `joint_safe_update_batch_8x3_new_last_row` | 53.8 | 51.9 | 0.962 | 1.050 |
| `joint_safe_update_batch_32x7_class` | 77.9 | 66.5 | 0.867 | 0.920 |
| `joint_safe_update_batch_32x7_row` | 97.2 | 95.2 | 0.973 | 1.048 |
| `joint_safe_update_batch_32x7_insert` | 56.3 | 51.5 | 0.936 | 1.061 |
| `joint_safe_update_batch_32x7_new_class` | 105.7 | 105.3 | 1.002 | 1.019 |
| `joint_safe_update_batch_32x7_class_to_new` | 126.1 | 121.6 | 0.970 | 0.999 |
| `joint_safe_update_batch_32x7_new_first_row` | 106.2 | 104.0 | 0.968 | 1.002 |
| `joint_safe_update_batch_32x7_new_last_row` | 60.9 | 59.1 | 0.966 | 1.040 |
| `joint_safe_update_batch_63x7_class` | 82.3 | 72.1 | 0.885 | 0.927 |
| `joint_safe_update_batch_63x7_row` | 108.9 | 102.9 | 0.956 | 1.055 |
| `joint_safe_update_batch_63x7_insert` | 60.5 | 59.0 | 0.977 | 1.025 |
| `joint_safe_update_batch_63x7_new_class` | 111.1 | 110.3 | 1.003 | 1.018 |
| `joint_safe_update_batch_63x7_class_to_new` | 131.4 | 126.9 | 0.970 | 0.999 |
| `joint_safe_update_batch_63x7_new_first_row` | 152.7 | 148.3 | 0.977 | 1.046 |
| `joint_safe_update_batch_63x7_new_last_row` | 63.0 | 60.9 | 0.967 | 1.038 |

### Change of a published table, against the same layout in Rust

| Case | Makoto ns | Rust ns | Shipping | LTO off |
| --- | ---: | ---: | ---: | ---: |
| `joint_safe_update_published_3x2_class` | 115.6 | 100.9 | 0.870 | 0.910 |
| `joint_safe_update_published_3x2_row` | 121.3 | 115.8 | 0.968 | 1.038 |
| `joint_safe_update_published_3x2_insert` | 101.3 | 88.8 | 0.879 | 0.965 |
| `joint_safe_update_published_3x2_new_class` | 291.9 | 290.9 | 1.001 | 1.031 |
| `joint_safe_update_published_3x2_class_to_new` | 367.3 | 369.9 | 1.004 | 1.032 |
| `joint_safe_update_published_3x2_new_first_row` | 309.7 | 301.3 | 0.988 | 1.017 |
| `joint_safe_update_published_3x2_new_last_row` | 303.1 | 297.7 | 0.979 | 1.022 |
| `joint_safe_update_published_8x3_class` | 135.1 | 117.7 | 0.873 | 0.924 |
| `joint_safe_update_published_8x3_row` | 148.6 | 143.6 | 0.971 | 1.034 |
| `joint_safe_update_published_8x3_insert` | 108.8 | 105.9 | 0.983 | 1.018 |
| `joint_safe_update_published_8x3_new_class` | 366.9 | 356.9 | 0.988 | 1.018 |
| `joint_safe_update_published_8x3_class_to_new` | 449.6 | 445.9 | 0.984 | 1.027 |
| `joint_safe_update_published_8x3_new_first_row` | 485.9 | 474.0 | 0.980 | 1.007 |
| `joint_safe_update_published_8x3_new_last_row` | 460.3 | 450.3 | 0.973 | 1.012 |
| `joint_safe_update_published_32x7_class` | 158.0 | 141.6 | 0.897 | 0.933 |
| `joint_safe_update_published_32x7_row` | 177.1 | 173.0 | 0.981 | 1.028 |
| `joint_safe_update_published_32x7_insert` | 142.1 | 130.5 | 0.918 | 0.968 |
| `joint_safe_update_published_32x7_new_class` | 561.8 | 556.5 | 0.991 | 1.021 |
| `joint_safe_update_published_32x7_class_to_new` | 701.6 | 680.4 | 0.992 | 1.021 |
| `joint_safe_update_published_32x7_new_first_row` | 1,018.5 | 1,006.6 | 0.992 | 1.014 |
| `joint_safe_update_published_32x7_new_last_row` | 964.4 | 956.3 | 0.997 | 1.010 |
| `joint_safe_update_published_63x7_class` | 271.2 | 252.4 | 0.926 | 0.946 |
| `joint_safe_update_published_63x7_row` | 294.1 | 288.1 | 0.992 | 1.018 |
| `joint_safe_update_published_63x7_insert` | 243.0 | 238.5 | 0.990 | 1.005 |
| `joint_safe_update_published_63x7_new_class` | 695.9 | 683.0 | 0.988 | 1.011 |
| `joint_safe_update_published_63x7_class_to_new` | 821.2 | 821.5 | 0.992 | 1.015 |
| `joint_safe_update_published_63x7_new_first_row` | 1,709.9 | 1,714.8 | 0.995 | 1.003 |
| `joint_safe_update_published_63x7_new_last_row` | 1,748.9 | 1,730.9 | 0.999 | 0.998 |

## Method

- **Pairs.** Release builds, four warm-up pairs and thirty measured pairs in
  alternating order, 15 control pairs of Rust against itself, seven processes for each column. A figure is
  the median of the seven medians of paired ratios of thread CPU time.
- **What is timed.** The folds include the filter's operands, their search, the mask, all
  flag reads and the limits. A change includes the search for its keys and, for a published
  table, the copy, `bind_order` and the release of the copy. A build includes the join by ID.
- **The Rust side** is `JointCounts`, the type that a build without the feature keeps. In test builds a
  switch chooses the table of an index, so complete queries and writes pay for one `match` on both
  sides. Separate executables with and without the feature were not compared.
- **Load.** One process ran at once, together with unrelated work, at loads of 136–287.
- **Source.** Both executables come from one frozen copy.

## Reproduce

```sh
cargo test --release --locked --offline -p kasumi-query --features makoto-joint --lib \
  joint_counts::makoto::bench::bench_ -- --ignored --nocapture --test-threads=1
python3 -B benchmarks/makoto-port/summarize.py --joint
python3 -B benchmarks/makoto-port/summarize.py --joint shipping
bash benchmarks/makoto-port/joint-sequences.sh "$PWD" /tmp/joint-sequences
```

The first form of `summarize.py` prints the tables above, the second every case
of one column with times, ranges, instructions and controls. For the other profile set
`CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`. The raw files are the
[release](joint-shipping.txt) and [other
profile](joint-established.txt) runs. The [load log](joint-load.txt) has the times, exit codes
and load averages of all processes and the SHA-256 of the executables.

Measured on 24 December 2026 on an Apple M2 Ultra with 24 cores, Rust 1.97.1
and Apple clang 21.0.0. All results are the implementer's.

## Independent check, 2026-12-24

A partial check by a second agent, from a frozen copy: three processes instead of seven, shipping
profile only, load 241 to 356. Its files are
[joint-independent-OWN-RESULTS.md](../../docs/makoto-port-source-checks/joint-independent-OWN-RESULTS.md)
and the `joint-independent-*` files beside it. A read-only review by a second model is in
[2026-12-24-m61-answers-codex.md](../../docs/makoto-port-questions/2026-12-24-m61-answers-codex.md).

| Group | Cases | Rust / Makoto, median of 3 | Each process | Below 1 |
| --- | ---: | ---: | --- | ---: |
| Sum over rows | 52 | 1.086 | 1.087, 1.084, 1.087 | 7 |
| Sum over classes | 44 | 1.084 | 1.083, 1.084, 1.085 | 5 |
| Change in a batch | 28 | 0.890 | 0.890, 0.889, 0.889 | 28 |
| Change of a published table | 28 | 1.013, not resolved | 0.993, 1.014, 1.112 | 14 |
| Complete write | 6 | 0.988 | 0.986, 0.986, 0.993 | 6 |
| New table | 2 | 0.986 | 0.989, 0.986, 0.986 | 2 |
| Complete query | 5 | 1.003 | 1.002, 1.003, 1.002 | 1 |

What holds: the crate tests with the feature (236 passed, 0 failed, 9 ignored); identical flag-read and
reservation logs with the feature off and on (186,018 lines); a planted disconnection is noticed by
`tests/joint_calls.rs` and by `joint_table.py`; by reading, all 13 contracts are exact and no change or
query falls back to Rust.

What this report gets wrong or leaves out:

- Batch `new_class` and `class_to_new` time a class that is used again, because the comparison before
  timing leaves its key in both tables. With a fresh key at each insertion (32x7 and 63x7):
  `new_class` 0.769 and 0.779 become 0.785 and 0.796; `class_to_new` 0.762 and 0.770 become 0.851 and
  0.859. The port is still slower.
- The batch cases leave out `bind_order`, where Rust orders its classes, while the port's ranks are timed.
- The port is about 2% faster than the same layout in safe Rust on rows (1.022 in the check); "as fast
  or faster" holds for classes and changes only.
- 1.001 for changes of a published table should not be read to three digits.
- The control is the same Rust state running the same code, so it cannot show an effect of memory placement.
- The measuring code is not protected by the source check: changing the timed pair in `paired_bench.rs`
  to Rust against Rust passes every script and test.
- A new table runs the whole Rust build first and then copies it, so the port cannot be faster there.

Not checked: regeneration, the Lean proofs, the profile with LTO off, the tests with the feature off and
with all features, and the remarks on machine code.

