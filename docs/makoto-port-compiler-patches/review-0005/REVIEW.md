# Independent review of 0005-compare-sixteen-bytes-inline.patch

**Verdict: ACCEPT WITH CHANGES.** The compiler change is sound as submitted; I found no input on which it
changes a result, a fault or an effect. The change to add is tests only:
`0005a-test-the-guards-of-an-inline-skip.patch` (sha256 `95118406b882725cf523e82a430c5c72b40cd7648d6aa82207d7c49af6d5e3f6`), to land with 0005.
It closes one gap that 0005 opens in the existing tests, one weakened guard in the two edited tests, and one
missing check of position loops. 0005 itself is not modified.

Performance was not reviewed or measured. See "Not checked".

## What was reviewed
| Item | Value |
|---|---|
| Patch | `9f250c427421ed9b67c3cc9e57eb385cf24476e84e28f04e5cffaf54f15df5f3`, on 0004 `93b7a70d6d5df09145b427bd014813ba28640efc647633b35aadbc00b2b221b1` |
| Makoto revision | `2388a218ee3be01b468c52d540774907f81b65347ef284300b29c8516c4f9e49`, `git archive` snapshots |
| Control ("base") | revision + 0004 |
| Candidate ("cand") | revision + 0004 + 0005. Both patches apply without fuzz |
| "Source loop" | cand with every skip plan discarded (`noskip`): the plain loop that follows a skip |
| Work directory | `/private/tmp/claude-501/s/929253801893/scratchpad/review0005` (`W` below), logs in `W/logs` |
| Machine | shared, load average 200 to 410 during the runs; rustc 1.95.0, Apple clang 21, arm64 |

My analysis (`W/ANALYSIS.md`) was written before I opened the author's notes, and my mutants before I read his.

## What the patch changes
Only the text that `Body::skip_common_prefix` emits. The recognizer, the C emitter and the source loop after
the skip are untouched. Two things differ in the emitted Rust:
1. **Ranges, for every exit including positions.** `shared != 0 && start <= len && shared <= len - start` and
   `&s[start..start + shared]` become `s.get(start..).and_then(|s| s.get(..shared))` for both streams, zipped.
   This has a value exactly if the old test held, or if `shared == 0` and the start is within the slice.
2. **Orders and equalities.** The first 16 bytes are compared as one big-endian number, shorter ranges as two
   overlapping words or three bytes, and later bytes with the slice comparison of the standard library.

The one new path is an empty range, for every exit: the body now runs with `shared == 0`. It compares two empty
slices, moves the cursors by 0 and cannot return (`0 < 0` for a position). **This is harmless only because no
skip moves cursors by `skipped - 1`. The shelved 0003 did. Anyone who revives it must restore the guard.**

## 1. Semantics: no difference found
| Check | Size | Result | Log |
|---|---|---|---|
| Emitted 16-byte template against a byte loop: all contents over 3 values up to 7 bytes, all byte pairs at every position up to 20, one and two differences up to 70 | 22,960,360 range pairs | equal | `template.log` |
| Exhaustive small domains, 13 loop shapes, 8 of them positions: every start and limit in {0..5, MAX-1, MAX} for 0 to 4 bytes, and ranges of 14 to 18 bytes ending just past, at, or before the end of the buffer | 2,075,008 inputs, 1,082,791 panics | base = cand = source loop | `exh.log` |
| Random programs and boundary-weighted inputs, 30 seeds, 2,614 functions, 1,456 of them with a skip | on skips: 9,710,000 release and 2,427,500 debug cases, 3,564,085 panics | base = cand = source loop | `diff_*.log` |
| The same against the interpreter | 255,530 returns, 110,844 faults | see below | `diff_*.log` |

Compared each time: result or panic, and the values of the `&mut` parameters, also after a panic. Debug builds had
overflow checks and debug assertions. Inputs include the same buffer passed twice, overlapping ranges, starts
at and past the end, wrapping starts, start > end, limits past the length, and a range that is a prefix of the other.

- Interpreter: 7 reported differences, all from one near miss with a deliberate shift count of 64 or more. The
  interpreter faults and a release masks the count. The function has no skip and its text is the same in base.
  No program whose proofs close can do this. I then counted such cases separately (56 more). 3,470 sampled cases
  where the interpreter reports an arithmetic overflow have no reference, because release arithmetic wraps.
- The emitted Rust is safe Rust (`forbid(unsafe_code)` compiles), so an out-of-range read can only be a panic.
  Miri is not installed and would add nothing here. Sanitizers ran on the C in `accept.sh`.
- No expression is evaluated twice. Starts, limits and guards are sums or lengths without effects.

## 2. The two edited tests: not loosened, but one guard is weaker
Both edits in `emission_tests/stream_prefix.rs` only change the text that switches the skip off in the "slow" copy.
`W/edits/check.py` put a counter in the skip body: in all 20 shapes with inline Rust, on base and cand, the fast copy
enters it and the slow copy never does (`edits.log`). What the tests compare is unchanged. The `ordered_ranges.rs`
edits (a file that 0004 adds) remove no assertion and add several, and one test.

**Weaker guard.** Before, the tests counted and replaced the same string. Now they count `if let Some((a, b)) = ranges`
and replace `= ranges {`. If the emitted guard changes, the replacement can do nothing and a function is
compared with itself. Demonstrated (`demo.log`): with the guard written `ranges.into_iter().next()` and a real defect
behind it (a range cut to its slice), both tests **pass** with 0005 and **fail** with 0005a.

**What 0005a contains:** one helper that counts and replaces the same text, a shape with two other reads, and a position loop
in `byte_order`, which so far compared only orders and equalities with the interpreter. With 0005 + 0005a, `ordered_ranges` and
`stream_prefix` pass (12 tests) and `byte_order` passes (`prop2.log`). I did not rerun the full suite with 0005a.

## 3. Near misses are left alone
32 near misses, one program each, all accepted by the front end: no skip in Rust or C, and text identical to base
(`near.log`). The unedited shape is skipped, as a positive control. They cover effects in the condition, in the body and before
the comparison, a caller's value as cursor, data-dependent subscripts, strides 0 and 2, falling streams, extra exits, carried
sums, bytes and products, a missing or an equal exit, signed and masked bytes, big-integer limits, inclusive,
falling and missing limits, faulting operations, and narrow cursors. Slices of `i8`, `u16`, `u32`, `u64` and `bool` have no inline
form. In the random programs 662 further near misses were not skipped, and all 1,010 definitions without a skip equal base.

## 4. Generality
Nothing refers to Kasumi, a package or a benchmark. The rewrite depends only on the checked plan.

## 5. Regression
| Run | base | cand |
|---|---|---|
| Full `makoto-cgen` suite | 296 passed, 0 failed, 1 ignored | 297 passed, 0 failed, 1 ignored (the extra one is new in 0005) |
| kamotsu `byte_order`, `byte_loops` | pass, pass | pass, pass |
| `ear_repro`, `ser_repro` | results as proved | results as proved |

`accept.sh`, seeds 710 to 711 (default): 8 of 8 PASS. Fresh seeds 90100 to 90102: 8 of 8 PASS (`accept-710.log`,
`accept-90100.log`): 1,156 functions, 69,360 inputs, no bad function. 2,776 results past the time
limit of its C harness were not compared. Changes to my copy: paths, a start seed, and
no rewriting of dereferences in the emitted Rust. `byte_loops` only runs C, so it says nothing about 0005.

C and headers are byte-identical between base and cand in all 75 pairs of units I compared.

## 6. Mutants
50 mutants of the patch (`W/mine/mutants_0005.py`), 43 that change behaviour and 7 equivalent ones. All live in one tree and an
environment variable selects one at run time (`schemata.py`, `run_mutants.py`); without it the tree passes every test here.
Each ran against the inline tests of `ordered_ranges` and `stream_prefix`, `byte_order`, and 60 of my programs. "Tests" says whose tests ran.

- **Against 0005's own tests: 37 behavioural mutants, 36 fail, 1 survives: E07.** It joins the guards of the other reads with `||`, so the skip passes
  over a subscript that should have panicked. In base the same list also held `shared != 0` and the range tests, and the same
  mutation fails both inline tests of the control (`basemut.log`). 0005 leaves only the other reads in it, and no test has two.
  My first programs had at most one too, and missed it.
- **Against 0005a's tests: 9 behavioural mutants, all fail, E07 included.** Only the position loop that 0005a adds to `byte_order` makes E29 fail there.
- My programs find all 43, E07 only since they have up to three other reads. With those reads and 0005 as submitted, 523 functions show no difference (`diff_u*.log`).
- E31 is of the same kind as E07. I ran it, E28, E29, E32, E33 and T15 only against 0005a's tests. T15 first did not compile and was corrected.

Equivalent, and why:
- E04: a start past the end gives an empty slice, so there is a value only for `shared == 0`, which has no effect. I first expected it to be found.
- E24 and E26: the values are already known to differ. E25: an empty range has no effect. E27: the range expression has no effects.
- T18: a short range is compared again after it was found equal. T19: the library compares bytes 8 to 15 instead. Only speed changes.
- E04 and E24 still fail one test, which compares the emitted text.

| Mutant | Tests | `makoto-cgen` | `byte_order` | my programs |
|---|---|---|---|---|
| 0005 as submitted | 0005 | pass | pass | no difference |
| 0005 as submitted | 0005a | pass | pass | no difference |
| 0005 as submitted | 0005a | pass | pass | no difference |
| T01 high word shifted by 56 | 0005 | 1 fail | fail | 2 functions differ |
| T02 high half shifted by 24 | 0005 | 1 fail | fail | 4 functions differ |
| T03 8 to 15 bytes: last word is the first word again | 0005 | 1 fail | fail | 23 functions differ |
| T04 4 to 7 bytes: last word is the first word again | 0005 | 1 fail | fail | 20 functions differ |
| T05 8 to 15 bytes little endian | 0005 | 1 fail | fail | 18 functions differ |
| T06 8 to 15 bytes, last word little endian | 0005 | 1 fail | fail | 12 functions differ |
| T07 4 to 7 bytes little endian | 0005 | 1 fail | fail | 17 functions differ |
| T08 16 bytes little endian | 0005 | 1 fail | fail | 18 functions differ |
| T09 3 bytes: the middle byte not read | 0005 | 1 fail | fail | 13 functions differ |
| T10 2 and 3 bytes: the last byte not read | 0005 | 1 fail | fail | 20 functions differ |
| T11 an empty range panics | 0005 | 1 fail | fail | 28 functions differ |
| T12 later bytes swapped | 0005 | 1 fail | fail | 18 functions differ |
| T13 short ranges swapped | 0005 | 1 fail | fail | 19 functions differ |
| T14 no path for 16 bytes and more | 0005 | 1 fail | fail | 25 functions differ |
| T15 the first 16 bytes compared with themselves | 0005a | 1 fail | fail | 20 functions differ |
| T16 later bytes forgotten | 0005 | 1 fail | fail | 25 functions differ |
| T17 17 bytes and more: 15 bytes in the first number | 0005 | 1 fail | fail | 23 functions differ |
| T18 a short range compared twice (equivalent) | 0005 | pass | pass | no difference |
| T19 8 bytes in the first number (equivalent) | 0005 | pass | pass | no difference |
| E01 the start one too low | 0005 | 3 fail | fail | 36 functions differ |
| E02 the last byte not compared | 0005 | 2 fail | fail | 29 functions differ |
| E03 a long range clamped to its slice | 0005 | 2 fail | fail | 34 functions differ |
| E04 the start clamped to the slice (equivalent) | 0005 | 1 fail | pass | no difference |
| E05 no upper bound | 0005 | 2 fail | fail | 36 functions differ |
| E06 the guards of the other reads dropped | 0005 | 1 fail | pass | 9 functions differ |
| E06 the guards of the other reads dropped | 0005a | 1 fail | pass | 25 functions differ |
| E07 one guard of the other reads suffices | 0005 | pass | pass | no difference |
| E07 one guard of the other reads suffices | 0005a | 1 fail | pass | 17 functions differ |
| E09 the streams swapped | 0005 | 1 fail | fail | 19 functions differ |
| E10 equality ignores later bytes | 0005 | 1 fail | fail | 7 functions differ |
| E11 equality compares later bytes only if there are none | 0005 | 1 fail | fail | 7 functions differ |
| E12 equality ignores the first bytes | 0005 | 1 fail | fail | 8 functions differ |
| E13 equality needs both to differ | 0005 | 1 fail | fail | 8 functions differ |
| E14 the order of the first bytes reversed | 0005 | 2 fail | fail | 19 functions differ |
| E15 only a larger left number returns | 0005 | 2 fail | fail | 19 functions differ |
| E16 later bytes ordered only if there are none | 0005 | 2 fail | fail | 18 functions differ |
| E17 the order of later bytes reversed | 0005 | 2 fail | fail | 18 functions differ |
| E18 later bytes only return a smaller left range | 0005 | 1 fail | fail | 14 functions differ |
| E19 an order emitted as an equality | 0005 | 2 fail | fail | 19 functions differ |
| E20 the first stream compared with itself | 0005 | 2 fail | fail | 36 functions differ |
| E21 a fixed read may be at the length | 0005 | 1 fail | pass | 4 functions differ |
| E22 a moving read may leave its slice by one | 0005 | 1 fail | pass | 5 functions differ |
| E22 a moving read may leave its slice by one | 0005a | 1 fail | pass | 14 functions differ |
| E23 a position returned with no difference | 0005 | 2 fail | pass | 1 functions differ |
| E24 x <= y after x != y (equivalent) | 0005 | 1 fail | pass | no difference |
| E25 an empty range is not entered (the old guard) (equivalent) | 0005 | pass | pass | no difference |
| E26 order.is_le() after is_ne() (equivalent) | 0005 | pass | pass | no difference |
| E27 the ranges tested before the other reads (equivalent) | 0005 | pass | pass | no difference |
| E28 one byte too many | 0005a | 2 fail | fail | 26 functions differ |
| E29 a long range clamped for positions and resumed loops only | 0005a | 2 fail | fail | 8 functions differ |
| E31 only the first guard of the other reads tested | 0005a | 1 fail | pass | 12 functions differ |
| E32 a failed guard skips without a comparison | 0005a | 1 fail | pass | 21 functions differ |
| E33 the first bytes compared as signed numbers | 0005a | 2 fail | fail | 17 functions differ |

## 7. Differential testing
Covered by section 1 (base, cand, source loop, interpreter) and by `accept.sh` (C, sanitized C, checked C, inline Rust, interpreter).

## The author's claims
| Claim | Finding |
|---|---|
| C and headers are identical | Confirmed on 75 pairs of my own units |
| "What they compare did not change" (edited tests) | True for the emitted code of today; the guard is weaker, see 2 |
| The old length tests had a second copy that the compiler did not always remove | Confirmed: 10 of 13 shapes had 1 or 2 slice-range panics in arm64 code, none has one now (`W/exh/asm_*.s`) |
| All existing tests pass, 8 of 8 parts of `accept.sh` | Confirmed on the current revision |
| His 13 mutants fail `byte_order` | Not rerun. My set covers most of the same kinds |
| His timings | Not checked |

## Notes, no change needed
- `x < y { true } else { false }` for `bool` constants triggers `clippy::needless_bool` in a consumer. Base has this too.
- Two lines of the edited tests are not in rustfmt style. 0005a replaces them.
- 0004: I noticed nothing against it. The guard excludes a zero length before `memcmp` in C.

## Not checked
- Speed, code size and compile time. The notes report position loops that differ at byte 0 or 1 at 0.61 to 0.69 of Rust.
- Regeneration and proofs of the Kasumi packages with this revision.
- Other architectures. The template uses `from_be_bytes`, so its result does not depend on the byte order of the target, but only arm64 ran.
- The recognizer beyond the near misses above. 0005 does not change it.
- kamotsu test files other than `byte_order` and `byte_loops`.
