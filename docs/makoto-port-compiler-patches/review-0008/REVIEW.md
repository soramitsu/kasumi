# Independent review of 0008 (let the optimizer inline the prefix comparison)

Patch `patches/request-prefix/0008-let-the-optimizer-inline-the-prefix-comparison.patch`, sha256 `d040a9a5…`. Base: `git archive 1543acad` plus 0006,
0006a and 0007. The three existing files that 0008 edits, and the seven compiler files changed in the shared checkout, equal this base byte for byte (`cmp`).

## Verdict: ACCEPT WITH CHANGES

- **The compiler change is sound.** It replaces one attribute, `#[inline(never)]` by `#[inline]`, on the private helper of `prefix_X`. No answer, callback count
  or recognition changes, and no C, header, goal or proof. Its Rust and documentation need no edit.
- **Change asked for:** land `0008a-test-the-arms-and-parameters-of-a-guarded-prefix.patch` with it (tests only). Four wrong versions of the recognizer
  pass 0008's own tests. Three of them compile a different program into the entry. The recognizer itself is correct and unchanged by 0008.
- **The speed trade is acceptable.** Production asks this question once per call site and branches on the answer. There no key shape gets slower, and a
  present key gets 22% faster. The one case that loses, `request_keys_unlimited`, needs a loop that copies the test and stores each answer.
- **Adoption in Kasumi is a separate step** and needs two edits together (section F).

## A. Soundness

`accept.sh BASE PATCHED WORK [CORE_DIR]` builds a small driver against each tree and checks, exit 0 only if all pass:

| Check | Result |
|---|---|
| Text, 44 keys of 16, 32 and 64 bits (1, 0x80, 0xff, top bit, all ones, palindrome, ASCII, random), two naming schemes | differ from the base in the attribute only, once each |
| Text, 381 neighbours: widths 8 to 128, signed and unsigned, three flag types, 12 conditions, the other guarded forms | 3 get the entry (u16, u32, u64 with a u8 flag), the same 3 as in the base. All other text identical |
| Text, 683 Core programs dumped from every `makoto-cgen` test (592 inline definitions) | 7 contain a prefix entry and differ in the attribute only. The other 676 are identical, release and checked C and headers included |
| Interpreter, 35,680 calls: every flag 0 to 255 for the zero word and the key, every one-bit neighbour | agree with the oracle |
| Differential, 226,239,976 cases in 9 builds: Rust at 0, 1, 2, 3 (1 and 16 units, debug assertions, native CPU), s and z; C at O0 to O3 and Os | all agree |

The differential part compares the patched entry, the base entry, both scalar Rust functions, the C export and a bytewise oracle that uses no word. It covers: an absent
key; the flag clear and set (C: 0, 1, 2, 128, 255); every length from 0 to nine past the word; every value of every byte position at the lengths around that position and
the width, over all eight start alignments; all 65,536 words of 16 bits at lengths 0 to 3; pairs of differing bytes; the reversed key; slices that end at an
unreadable page; up to a million random slices per key; one loop over 5,000 slices, where the comparison is copied in. The callback runs exactly once with the flag
set and never without it. Its panic passes through with its payload and what it owns is dropped once.

Does the script notice a wrong compiler? With the base in place of the patched tree it exits 1. Eight wrong entries put in after the text comparison are all refused by execution
(`mutants/harness_controls.py`): little-endian key, last chunk, short slice accepted, absent key accepted, exact length, eager callback, no length test, first byte ignored.

The patch touches four files: `guarded_predicate.rs`, its emission tests, a new `kamotsu` test and `kotowari/05-toolchain.md`. No proof rule, goal translation, kernel, wire decoder,
frontend or interpreter file. `AUDITED_CORE_DIGEST` is not affected.

## B. Generality and documentation

No name, package, constant or type of Kasumi occurs in the compiler change. My keys and names have nothing in common with Kasumi's and get the same entry. The added
sentence of `05-toolchain.md` matches: the helper is private, carries a hint, and rustc copies or calls it. The comment in the emitter is accurate.

`#[inline]` is the right spelling among the forms with equal code. `always` would force a copy where the optimizer declines. No attribute would leave other crates
without the body, because the helper is not generic while the entry around it is.

## C. Tests

| Suite, debug profile, private target directories | Base | Patched | Patched + 0008a |
|---|---|---|---|
| makoto-cgen | 305 passed, 1 ignored | 307 passed, 1 ignored | 307 passed, 1 ignored |
| makotoc | 17 passed, 1 ignored | 17 passed, 1 ignored | not run |
| kamotsu byte_loops, byte_order, word_order | 3 passed | 3 passed | not run |
| kamotsu word_prefix | absent | 1 passed | not run |

34 mutants of mine (`mutants/mutants.py`; results in `mutants/results-0008.txt`, `results-with-0008a.txt`), run against the `makoto-cgen` predicate tests and, for a survivor, `word_prefix`:

| Mutants | 0008 alone | With 0008a |
|---|---|---|
| E01 to E15: emitted entry (attribute, byte order, chunk, length, laziness, flag, callback type) | 15 killed | not rerun |
| R01, R02, R04, R06, R09, R10, R13, R14, R18: recognizer | 9 killed | R18 rerun, killed |
| R07: value stored when the flag is 0 not checked | **survives** | killed |
| R08: value stored after the comparison not checked | **survives** | killed |
| R19: condition of a branch not checked | **survives** | killed |
| R12: parameter modes not checked | **survives** | killed |
| R03, R11, R15, R16, R17: flag type, return type, destination, literal type, number of locals | survive, equivalent | the same |
| R05: 128-bit words accepted | survives | survives; `accept.sh` checks it |

- R07, R08 and R19 are gaps that matter. `if f == 0 { false } else { let t = x == 8; t }` and `let a = f == 0; a || x == 8; if a { 1 } else { 0 }` lower to exactly the recognized statements and
  locals apart from the unchecked part. Such a compiler would emit an entry with other answers. 0008 tried a `false` arm without the temporary, which
  lowers differently and is refused for that reason. The author reports this survivor (R3 in the notes) as open.
- The equivalent ones: a literal's type is checked against the flag, the result tags are checked as `u8`, and Core that passes validation cannot store the comparison elsewhere, mix integer types or
  add a local without a statement. I reasoned this from the code and did not prove it.
- R05 would emit a correct 16-byte entry that the documentation does not promise. The emission tests use the 0.1 language profile, which has no `u128`, so 0008a does not cover it.
- `results-0008.txt` shows R18 as a failed build, a mistake in my replacement text. The corrected mutant is killed by tests that were there before 0008 too.
- The attribute mutants E01 to E04 are killed by the exact text only. That is right: they change no answer.

## D. Generated code

All 33 modules of `kasumi-query/makoto/regenerate.py`, with both compilers, private caches and a private copy of Kasumi: 33 of 33 passed for each, 405
negative controls each. 64 generated files (33 C, 30 `inline.rs`, `model.rs`).

- Base against patched: **one file differs, `request/inline.rs`, by one line** (line 6). `request`: 65 obligations and the same definitions digest from both.
- Against the checked-in files: also `words/inline.rs`, the same from both compilers. That is patch 0006, whose binding is not applied.
- No C file differs. The obligation counts, definitions digests and proof acceptance lines of all 33 logs are the same. `regenerate.py` returns no headers; `accept.sh` compares those.
- `offset`, `eligibility` and others that use guarded or prefix forms are identical.

## E. Measurement

Test executables of `kasumi-query` from two private copies that differ in that one line. Apple M2 Ultra, rustc 1.97.1. Seven processes of each, alternating, one at a time, paired thread CPU
time, medians over processes on P cores, ratio Rust / Makoto. The machine was busy: load 109 to 122 (shipping), 142 to 153 (established), 131 to 134 and 181 to 186 (repeats), 203 to 229 (last
established run). Every process exited 0 with 69 cases. Tables and raw output in `measure/`.

### Shipping profile (thin LTO, one unit), `ship-table.txt`

| Case | Ratio before | After | Control before/after | Makoto ns |
|---|---|---|---|---|
| request_keys_unlimited | 1.515 | **0.998** | 1.002/1.000 | 0.43 to 0.65, **slower** (P pairs in 2 and 3 of 7 processes; the repeat has 6 and 6: 1.522 to 1.000) |
| request_keys_none | 0.772 | 1.000 | 1.000/0.996 | 0.65 to 0.50 |
| request_keys_short | 0.564 | 1.000 | 1.000/1.000 | 1.23 to 0.66 |
| request_keys_group | 0.641 | 1.000 | 1.000/0.999 | 1.54 to 0.88 |
| request_keys_value | 0.585 | 1.001 | 1.000/0.997 | 1.54 to 0.88 |
| request_keys_second | 0.650 | 1.001 | 1.000/1.001 | 1.54 to 0.90 |
| plan_ordered_* (4) | 1.068-1.116 | 1.090-1.160 | 1.000 | 7 to 8% faster |
| plan_classify_* (4) | 1.145-1.157 | 1.170-1.190 | 1.000 | 5 to 7% faster |
| plan_count_first, group_first, unsupported (6) | 0.976-1.074 | 1.108-1.174 | 1.000 | 10 to 12% faster |
| plan_saturated (2) | 1.056, 1.105 | 1.028, 1.094 | 1.000 | 2% faster, ratio lower because Rust gains 3 to 5% |
| plan_empty, plan_whole (4) | 0.969 | **0.875** | 1.000 | 2.46, unchanged. Rust falls from 2.38 to 2.15 |
| 16 complete queries | 0.999-1.059 | 0.994-1.081 | 0.998-1.005 | within 5%, except the next row |
| query_selective_group (2) | 1.000, 0.999 | 1.000, 1.001 | 1.000 | 26.6 to 28.3 us, **6% slower on both sides**: placement, see below |

Also marked slower or lower, all from code that 0008 does not change and with controls far from 1 or no repeat: `selective_unranked` (0.47 to 0.72 ns on both sides, not in the repeat), `within_mixed`
and `selective_mixed` (only in the repeat), and the ratio of `c_selective_half`, `_over`, `_unranked` (Makoto time unchanged).

**The 6% of `query_selective_group` is code placement, not this patch.** The author left its cause open. I added one unrelated function of 32 bytes in front of the grouped-query code
(`measure/pad2.sh`) to both copies, seven more processes of each (`ship3-table.txt`):

| us, two cases | Old form | New form |
|---|---|---|
| as built | 26.38, 26.40 | 27.82, 27.94 |
| with the unrelated function | 27.47, 27.44 | 27.04, 26.86 |

The same bytes make the old form 4% slower and the new one 3 to 4% faster. The fall of `plan_empty`'s ratio does not go away with padding. It is Rust's side that got faster.

### Established profile (no LTO, 16 units), `est-table.txt`

`keys_unlimited` 1.002 to **0.658** (0.42 to 0.65 ns, slower). The other five keys gain: none 1.000 to 1.297, short 1.000 to 1.760, group 1.997 to 3.258, value 2.196 to 3.574, second 1.997 to 3.124.
Slower in time: `plan_empty`, `plan_whole` and their `only_` forms (+11%, 0.743 to 0.668 and 0.943 to 0.847), `plan_ordered_over` (+7%), `plan_classify_*` (+6%), `plan_count_first` and
`plan_group_first` (+3%), `c_within_*` (+33%, C code that did not change).
With an unrelated 32-byte function beside the request module (`measure/pad.sh`, `est2-table.txt`) the new form runs `plan_empty` in 10.73 ns, `ordered_over` in 16.87, `count_first` in 23.62 and `c_within` in 0.92, all as
before the patch. So these are placement too. Left over: `keys_unlimited`, +1.3% on `classify_*` and +2% on `saturated`. This confirms the author's explanation with another control.
Complete queries: within 1.3%.

### The production path

`ranked` is reached from `ranks_counts` (three planner routes) and from `posting`. Each asks once and branches. `GroupOrder::new` validates every sort key first (`lib.rs` 924), so an
aggregate query reaches it with four shapes only: no limit, a limit without a sort, `/group/...` and `/values/...`. A key shorter than 8 bytes needs a `group_by` path of `/`. A loop over many requests does not occur.
`measure/caller.py` times that shape, one out-of-line caller per request with two separate routes, without the test switch (wall time, ns per call, 7 processes, load 178):

| Shipping | Before | After | Rust |
|---|---|---|---|
| no limit | 2.156 | 2.157 | 1.920 |
| limit, no sort | 2.013 | 1.984 | 2.153 |
| `/group/region` | 2.774 | 2.155 | 2.159 |
| `/values/rows` | 2.774 | 2.158 | 2.155 |
| all four at random | 3.398 | 2.892 | 2.764 |

The established profile gives the same, except for the mixture (3.058 to 3.035). The loss without a limit does not appear, because the old form's lead came from the loop. In a first version of this
test both routes shared their code. There the optimizer turned the comparison into a select, and one repeated key was 0.19 ns slower and the mixture 0.22 ns faster (`caller-shared-arm.txt`).
A complete query takes 1.6 to 38 us, so a change of 0.6 ns cannot be seen there in either direction. **The trade is acceptable.**

**A better form?** I found none. From the author's table of ten forms, which I read and did not repeat, only "cold miss" keeps the lead without a limit, and it loses for a missing key. The production shape has no such lead to keep.

## F. Conditions for applying

1. Apply 0008, then 0008a (`git apply`; checked on a fresh archive with 0006, 0006a and 0007). 0008 passes `git apply --check` in the shared checkout as it stands.
2. In Kasumi, later and together: the regenerated line in `makoto/request/inline.rs` (`kasumi-regenerated-not-applied.patch`) and line 24 of `verification/lean/scripts/group_request.py`,
   `#[inline(never)]` to `#[inline]`. In a private copy the script refuses the new file without that edit, passes with it, and then refuses the old file. `group_run_page.py` passes either way.

## G. The author's notes

I read them after sections A to C were done. Their numbers for the text, tests, regeneration and both profiles agree with mine. Two open points are closed here: survivor R3 (0008a) and the 6% of `query_selective_group` (placement).

## Not done

The rest of the `kamotsu` suite, the full `verification/lean/check.py`, x86-64, E cores on their own, a production executable of Kasumi, the author's ten forms, and the generator modules of the other crates.
`accept.sh` was run on base and patched, not on the tree with 0008a, whose compiler source is the same.
