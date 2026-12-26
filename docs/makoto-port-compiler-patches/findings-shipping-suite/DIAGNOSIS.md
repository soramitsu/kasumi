# Shipping-profile shortfalls of the full kasumi-query suite

24 December 2026. Ratio = Rust time / Makoto time, so below 1 Makoto is slower.
Shipping = thin LTO, one codegen unit. Established = no LTO, 16 units.
Performance cores (P) unless stated, Apple M2 Ultra.

- **Suite** columns are read from `benchmarks/makoto-port/harness-full-*.txt`
  (seven processes, measured by another agent).
- **Confirmed** means I changed the code in a private copy of the measured
  tree, built it in the shipping profile and measured it: three processes
  each of the changed and the unmodified executable, run side by side, load
  31–53. The changes are in `raw/hand-edits.diff`, the output in `raw/`.
- **Read** means inferred from source, assembly and instruction counts.

No Kasumi crate, Makoto source or compiler was changed.

## Causes

| Case or family | Shipping (suite) | Cause | Class | Status | Compiler change |
| --- | ---: | --- | --- | --- | --- |
| `request_keys_{none,short,group,value,second}` | 0.537–0.771 | The emitter marks the key comparison `#[inline(never)]`: a call per test, with the constant rebuilt inside | 1. Helper forced out of line | Confirmed: 0.536–0.771 → 1.000 | Emit `#[inline]` in `guarded_predicate.rs:128` |
| `exact_group_mixed_sum` | 0.771 | The shortcut `if exponent == 0` gives two branches per row that depend on the data | 2. Redundant shortcut kept as a branch | Confirmed that removing it cures the case: 0.798 → 1.909. Why the branches cost so much here is open | Drop a shortcut whose result the general path provably gives |
| `field_fixed` | 0.737 | (a) The binding moves a 728-byte struct; (b) release C keeps the index guard on every byte | (a) binding, (b) 3. Guards kept on proved accesses (recorded) | Confirmed: 0.741 → 0.857 with (a) removed, 0.791 with (b), 1.016 with both | (b) Store directly where the index is proved |
| `first_unequal` | 0.621 | The first bytes differ. Rust stops after one byte, Makoto always loads two words | 4. Work done before the first exit | Confirmed: 0.619 → 1.01–1.11 with a first-byte test | None recommended (trade-off) |
| `word_lookup_*`, `short_plan_{nine,sixteen,inspect}` | 0.886–0.960 | The tie word is loaded and compared even when the first word decides | 4, tie load (recorded, patch 0006) | Read; instruction counts agree | 0006 |
| `inclusive` | 0.838 | The binding passes three flags by value, so all are loaded | 4. Eager arguments | Read | Take arguments used on one path only as closures |
| `valid_step_short`, `valid_row_*`, `window_*` | 0.850–0.966 | Flags as above, and an order stored as a byte and tested again | 4 | Read | As above |
| `winner_{hit,miss,mixed,stop}` | 0.658–0.672 | The total entry tests `winners >= limit` on every call | 5. Precondition tested at a total entry | Read; the production form matches Rust's instruction count | None needed |
| `fresh_old_*` (24) | 0.659–0.782 | Guard `slot < MAX` before `slot + 1 == cap` | 5 | Read | One comparison (below) |
| `primary_insert_*` (8), `refill_full_*` (6) | 0.834–0.968 | One or two extra instructions; the insert keeps a test for `slots = usize::MAX` | 5 | Read; some controls are 0.91 | – |
| `learned_windows_1`, `learned_predict_{1,2,3}_*` (5) | 0.778–0.937 | C call, buffer and iterator in memory | 6. C boundary, binding (recorded in `shipping-diagnosis.md`) | Recorded | – |
| 9 `pages` cases | 0.941–0.975 | Partly placement: both versions are inlined into one function | Benchmark | Confirmed in part: 7 of 9 rise by 0.02–0.04, 2 do not move | None |
| 734 C cases | median 0.457 | Call, result in a register or memory, test of the result | 6. C boundary | From raw data and assembly | Inline Rust, which exists |

117 of the 3,463 cases outside the C export are below 0.98. The table covers 78
of them. Five more are the `request_plan_*` cases (0.969–0.975, 0.1 ns, equal
instruction counts). The remaining 34 are listed under "Not explained".

## Why the two profiles disagree

Makoto's inline Rust is `#[inline(always)]`, so both profiles contain the same
code. The reference changes: with 16 units its library helpers
(`<[u8]>::starts_with`, `Zip::new`, iterators) are compiled in another unit and
called. With one unit they are inlined.

| Case | Makoto, shipping / established | Rust, shipping / established |
| --- | ---: | ---: |
| `request_keys_group` | 1.54 / 1.54 ns | 0.88 / 3.07 ns |
| `first_unequal` | 1.26 / 1.26 ns | 0.78 / 2.78 ns |

The symbol names suggest that the single codegen unit does this rather than
LTO. I did not build the two settings separately. `winner_*`, `fresh_old_*`
and `inclusive` lose equally in both profiles, `field_fixed` nearly so.
`exact_group_mixed_sum` is the exception: there Makoto's own time changes
(423 / 277 ns), see class 2.

## 1. Helper forced out of line

`crates/makoto-cgen/src/guarded_predicate.rs:128` writes `#[inline(never)]`
above `fn matches`, on purpose: the comment wants a small bypass and one shared
copy of the key. In a loop Rust keeps the key in a register, so Makoto pays for
the call, the length test and four instructions of constant each time (24 against
19 instructions). Production uses this entry in `request.rs::ranked`.

With `#[inline(always)]` the code becomes the same as Rust's:

| Case | Before | After | Makoto ns |
| --- | ---: | ---: | ---: |
| `unlimited` | 1.522 | 1.000 | 0.42 → 0.65 |
| `none` | 0.771 | 1.000 | 0.65 → 0.50 |
| `short` | 0.536 | 1.001 | 1.23 → 0.66 |
| `group`, `value`, `second` | 0.565–0.569 | 1.000 | 1.54 → 0.88 |

The cost is the bypass case, which loses its lead. In the unmodified executable
one process in three ran partly on efficiency cores, where the loss is small
(all-core ratio 0.94–1.09), so those rows have one to three P samples. A separate small
crate gives the same result in three processes (0.538–0.773 → 1.000).

Reproducer: `reproducers/prefix.mkt`.

## 2. Redundant shortcut kept as a branch

`scaled` in the Makoto source returns early for `exponent == 0`. Table entry 0
has factor 1 and accepts every value, so the general path gives the same result.
The shortcut saves instructions (4,063 against 6,425 per 64 rows) but adds two
branches per row whose outcome depends on the scales. Rust multiplies both sides
always.

Measured in the shipping profile:

| 64-row sum | Unchanged kernel | Without the shortcut |
| --- | ---: | ---: |
| Same scale in every row (`fixed`) | 2.055, 145 ns | 1.749, 170 ns |
| Random scales (`mixed`) | 0.798, 407 ns | 1.909, 171 ns |
| First row scale 7, the rest 3 (`skew`) | 1.685, 193 ns | – |
| First row scale 3, the rest 7 (`flip`) | 2.025, 147 ns | – |
| Random scales, never the largest (`below`) | 1.702, 193 ns | – |

The unchanged kernel is slow only when the outcome of its branches varies from
row to row. The size of the loss is not a property of the function's code. I
copied its machine code byte for byte into a small program (`micro/asm.py`):

| Same bytes, same rows | `fixed` | `below` | `mixed` |
| --- | ---: | ---: | ---: |
| In the suite's shipping executable | 144 | 193 | 407–420 |
| In the small program, six alignments | 147 | 193 | 237–251 |
| In the small program with another calling loop | – | 193–197 | 351–365 |

**Open:** why the branches cost this much. About ten hard-to-predict outcomes
per 64 rows would need roughly 75 cycles each (an estimate at 3.5 GHz), more
than one ordinary misprediction. I did not read branch counters. On efficiency cores Makoto
is 1.83 times faster (one process of the suite).

**Compiler change.** For `if x == c { A } else { B }`, emit only `B` when `B`
with `x = c` provably equals `A`. The emitter already recognizes this power
table and can check entry 0 when it generates code. It costs 17% on equal
scales, so apply it only where the general path has no loop or call. Removing the
shortcut from the Makoto source has the same effect without a compiler change,
but needs a new proof run.

Reproducer: `reproducers/shortcut.mkt`.

## 3. Index guards kept on proved accesses

Recorded in `docs/makoto-port-compiler-notes.md`, milestones 55 and 56. `part`
writes through a cursor that can advance twice per input byte. The test
`pos == out.len()` and the invariant prove the store, yet release C stores to
`pos < len ? pos : pos % len`. If the cursor advances once per input byte, the
emitter already writes a second loop without the guard, so the missing piece is
the invariant, not the store.

| Variant of `field_fixed` | Ratio | Makoto ns | Instructions |
| --- | ---: | ---: | ---: |
| Unchanged | 0.741 | 53.7 | 991 |
| No struct copy (binding) | 0.857 | 46.3 | 887 |
| No index guards | 0.791 | 50.1 | 1,007 |
| Both | 1.016 | 39.0 | 769 |

The copy is the larger part and is a Kasumi change: let `finish` borrow.
`field_fixed` compares with a specialized Rust version. Against the reference
the same kernel is already 1.58 times faster (`field`), 1.39 for `encode`.

Reproducer: `reproducers/append.mkt`.

## 4. Work done before the first exit

Rust's `&&`, `||` and iterators read an operand when they need it. A Makoto
entry takes values, so the binding loads every argument first.

- **Tie load:** recorded as patch 0006 and not repeated here. `short_plan_*` runs
  53,664 instructions with or without ties. Rust runs 46,917 without and
  55,975 with them, and there Makoto wins (`short_plan_ties` 1.051).
- **`inclusive`:** three loads and a select, against a branch and one of two
  loads. 0.09 ns per call.
- **`first_unequal`:** the only one of ten shapes that loses. The others were
  1.59 to 2.77 times faster in my runs. A first-byte test helped every shape here, but these
  inputs nearly always differ in the first byte. Fields with a common prefix would
  pay for the extra test, which I did not measure.

**Compiler change.** Emit an argument used on one path only as
`impl FnOnce() -> T`, evaluated there. `prefix_*` entries already do this for a
key. The analysis is the same: the use is dominated by a branch and nothing in
between has an effect.

Reproducers: `reproducers/eager.mkt`, `reproducers/short_first.mkt`.

## 5. Precondition tested at a total entry

- **`winner_*`:** production uses the generated `Counter`, whose
  `winner_active_*` cases match Rust's instruction count (0.980–0.995). The total
  entry serves tests and benchmarks only.
- **`fresh_old_*`:** the old form kept as a baseline, but `Policy::full` calls the
  same `Slot` entry. `slot < MAX && slot + 1 == cap` equals
  `cap.saturating_sub(slot) == 1`, one comparison instead of two. A peephole on
  checked increments would emit that. Not tried.

## 6. The C export

730 cases can be paired with their inline form (computed from the suite's raw
data):

| Per call | Median | 10%–90% |
| --- | ---: | ---: |
| Extra time | 0.51 ns | 0.32–0.81 ns |
| Extra instructions | 4 | 2–9.4 |
| Ratio of the inline form | 1.000 | – |

From the assembly:

- **`request_c_within_equal`** (0.92 against 0.45 ns): the callee is compare, set,
  return. The caller adds the call, compares the result with 1 and sets a flag again.
- **`inclusive_c`** (0.94 against 0.44 ns): the same, with the flags moved into
  argument registers.
- **`winner_c_hit`** (1.43 against 0.70 ns): the counter also goes through memory,
  a store in the callee and a load in the caller.

LTO does not help, because `cc` compiles the C without LLVM bitcode. The low
ratios are therefore a fixed 0.5 ns on functions that take 0.4 ns. A few
longer C kernels beat the inline form (`offset_c_common_long` 7.5 against 20 ns).

Production code calls the C export only here. Every other C function is used by
tests and benchmarks alone.

| Crate | C functions | Feature |
| --- | --- | --- |
| kasumi-query | `field::{fit,predict,windows}` | `learned-scan` |
| kasumi-query | `tuple_part` | `makoto-tuples`, `makoto-seek` |
| kasumi-query | `decimal_limits` | `makoto-decimal` |
| kasumi-query | `topk_offer`, `topk_drain` | `makoto-topk` |
| kasumi-kv | `directory_{validate,floor,nth,pick,preceding,within}` | `makoto-directory` |
| kasumi-store | `page_{header,entries}` | `makoto-pages` |

Only `field::predict` is short enough for 0.5 ns to show: 1.4–1.6 ns for one
range. `tuple_part` takes 56 ns and `decimal_limits` 8–20 ns in the suite. I
did not measure the kv and store functions.

## Larger units

| Family below 0.98 | Cases | Explained by a single function |
| --- | ---: | --- |
| `queries` | 11 | 4 `word_lookup_*`, by the tie load. The other 7 have equal instruction counts |
| `plans` | 12 | 3 `short_plan_*`, by the tie load. 5 `request_plan_*` lose 0.1 ns. The other 4 have equal counts |
| `pages` | 9 | None |

The key comparison of class 1 explains none of them.

For the pages, instruction counts differ by at most 0.6%, except
`remaining_page_low_dense` (+1.7%). Compiling each version of the collector as its
own function gave:

| Page case | Before | After |
| --- | ---: | ---: |
| `admission_page_high_ties` | 0.965 | 1.002 |
| `admission_page_high_replace` | 0.975 | 1.004 |
| `admission_page_low_ties` | 0.942 | 0.983 |
| `admission_page_low_replace` | 0.954 | 0.980 |
| `direction_page_high_default` | 0.953 | 0.980 |
| `direction_page_high_conflict` | 0.962 | 0.980 |
| `direction_page_low_alias` | 0.936 | 0.961 |
| `direction_page_low_conflict_reverse` | 0.959 | 0.957 |
| `remaining_page_low_dense` | 0.960 | 0.961 |

## Not explained

- The 2–4% left in seven page cases.
- 11 plans and queries (0.961–0.978) with equal instruction counts. The query
  ratios scatter from 0.89 to 1.05 between processes; the plans are steadier.
- 23 other cases, 0.894–0.979. Most take under 1 ns and differ by at most one
  instruction, for example `posting_scalar_*` (0.97, one fewer) and
  `conjunct_compare_*` (0.903, equal). `winner_run_reverse_beyond` (0.931) and
  `cutoff_run_upper` (0.966) repeat in every process and I did not look into them.
- The cost of a data-dependent branch in class 2.

## Reproducing

The five packages in `reproducers/` pass the frozen compiler v3 and show the
pattern in the emitted code. The comment in each gives the code wanted. Build the
private copy by applying `raw/hand-edits.diff` to `crates/kasumi-query` of the
measured tree. `micro/main.rs` and `micro/asm-main.rs` need the timing harness
from `paired_bench.rs`.

A first run of the small crate loaded the running scale and coefficient with one
instruction and was slow for `below` too. The measured executables do not do that, so
those rows (`sum_*` in `raw/micro-*.txt`) say nothing about the suite.
