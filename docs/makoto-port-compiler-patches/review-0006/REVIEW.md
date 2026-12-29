# Independent review of 0006 (load the tail word only on a tie)

Patch `patches/tie-load/0006-load-the-tail-word-only-on-a-tie.patch`, sha256 `70b92cf6…`. Base: `2388a218` plus the
uncommitted 0004, 0005 and 0005a, copied 21:08–21:16 on 2026-12-23. The owner committed those three as `78e31657` and merged
`origin/master` (`7e00a647`) at 21:12, during my copy. I compared the copy with `git archive` of both revisions: its code is
the base named above. `makoto-cgen` in `7e00a647` differs from it only in two test files, and 0006 applies there cleanly
(dry run, not built).

## Verdict: ACCEPT WITH CHANGES

- **The compiler change is sound.** I found no program or input for which it changes a value, a panic, an effect or an evaluation count of the
  checked program, and no existing output changes. Its Rust needs no edit.
- **Change asked for:** land `0006a-late-words-of-every-type.patch` with it (tests only). The patch's own tests let 11 wrong versions of the compiler pass.
- **The Kasumi binding is a separate decision, and it depends on the workload.** In the shipping profile on P cores, complete queries with many different
  selections are 8 to 11% faster with the patched binding than with the shipped one. The standing benchmark, which repeats one selection, is 6 to 9%
  slower. Against Rust the patched binding is level on the first and 3 to 9% slower on the second. Section E.
- Sections A to E were on disk before I read the author's notes, results, mutants or lab files. Section F compares.

## A. Soundness: I found no unsoundness in 0006

What it emits. For an exported pair order the inline Rust gets one more function, `lazy_ordering_SYMBOL(a, c, tails)`. It
compares `a` with `c`. With `None`, or if they differ, it returns that order. Otherwise it calls the closure once and
returns the order of its two words. The checked program is `if a == c { rank(b, d) } else { rank(a, c) }`, and nothing
else can get the entry: `scalar_order::pair` is unchanged and matches the complete body (3 statements, 8 locals, 4 value
parameters of one integer type, both calls to one comparator with the exact arguments, no contract, effect, `partial`,
`decreases`, `requires` or `#[clear_registers]` on the comparator).

- Recognition does not change. The patch adds one call after the existing `emit_optional_tail`, behind the same match.
- The operands `b` and `d` are plain value parameters in Core. The tie arm is the only statement that reads them, so the
  checked program has no fault or effect to preserve there. 0003's mistake (an effectful condition emitted twice) cannot occur:
  the entry contains one call of the closure, in one place, and `FnOnce` makes a second call a type error.
- Closure cases, all run at opt-level 0 and 3: called exactly once on a tie and never otherwise; its panic propagates with its
  own payload, only on a tie; what it owns is dropped exactly once in both cases; its side effects happen at most once.
- What the signature lets a host do that the checked program cannot: pass a closure with effects, a panic or an endless loop,
  and pass `None`. All of it is the host's code. `None` has the meaning it already has in `ordering_SYMBOL`. One consequence
  for a host that moves to this entry: a fault in reading the tails (a short slice) is no longer seen when the first words
  differ. The Kasumi binding is not affected, because `first_chunk().unwrap()` on the same bytes already requires 8 bytes.
- It is general. No name, package, constant or type of Kasumi occurs in the compiler change.

### What differs between base and base + 0006

Compared byte for byte: release and checked C, headers, both C-library forms and every `rust_inline` entry.

| Corpus | Compared | Different |
|---|---|---|
| Core programs dumped from all `makoto-cgen` tests of base + 0006 | 767 (623 inline definitions) | 2: the patch's own test pairs, by the new entry only |
| Makoto packages: examples, libraries, test and conformance packages | 424 loaded of 491 | 0 |
| Kasumi packages, frozen copy | 93 loaded of 99 | 1: `words`, by the new entry of `makoto_6kasumi_5words_pair` only |
| `regenerate.py`, all 32 modules (349 negative controls each), both compilers, private caches | 61 files each | 1: `words/inline.rs` |

The 67 Makoto packages that did not load are packages meant to be rejected, or their dependencies are missing from the archive (42 of `K0003`). Of the 6 of
Kasumi, 5 have no `src` and `primary` is covered by `regenerate.py`. The base compiler reproduced the 61 vendored files exactly, and the patched
one all but `words/inline.rs`, which equals the file in `kasumi-binding-not-applied.patch`.

## B. Acceptance script, mutants and test gap

`accept.sh TREE WORK [--base BASE] [--full] [--allow-clear-pair]` builds a small driver against a tree and checks:

- 132 public pair orders: all 11 integer types that the front end accepts (`isize` is refused, E0218), rank types `u8` to
  `u128`, first rank 0, 1 or 2. Each function runs in five forms: the entry with a counting closure, the entry with `None`, the C export, the
  existing inline definitions and a direct Rust transcription of the source semantics. Closures that count, panic and own a value.
- 124 near misses, none of which may have the entry, and 5 rewritings that must keep it.
- Every other output byte equal to the base, and 8,800 inputs through the interpreter.

Results on base + 0006, all run by me: fast mode 88,119,576 comparisons at opt-level 0 and again at opt-level 3, 0 failed. `--full` 25,782,425,880 comparisons at opt-level 3, 0
failed: every quadruple of `u8` and of `i8`, and all pairs of first words and all pairs of last words for `u16` and `i16`. The wider types have boundary and
fixed-seed random inputs, so they are sampled, not exhaustive.

56 mutants (`mutants/mutants.py`; 49 meant to be wrong, 5 meant to be equivalent, 2 of style), each against three checks:

| Check | Killed |
|---|---|
| The patch's `makoto-cgen` tests | 40 |
| The patch's `word_order` test in `kamotsu` | 27 |
| Either of the two | 41 |
| My checks, first version | 46 |
| My checks with the near misses added after that run | 48 |

15 mutants survive the patch's own tests. 4 are equivalent for every checked program (`m42`, `m45`, `e03`, `e04`: `function` or the front end already refuses such a caller).
The other 11 are real gaps:

- 7 break the entry for some types only: wrong order or a missing entry for `u128` and `i128`, reversed last words for `i8` and `usize`, unneeded calls for `u16`
  (`m27`, `m30`–`m35`). The patch tests `u8`, `i16`, `u32`, `u64`, `i32` and `i64`.
- 3 remove a condition on the comparator (`m41` cleared, `m43` trait contract, `m44` `requires`), and one accepts `a <= c` as the tie test (`m47`). These
  conditions are older than 0006, and the selecting entry depends on them as well.

`0006a-late-words-of-every-type.patch` adds three tests and no compiler change. The full 305-test run used its first version. The final one adds three guards to one test, and I reran that file only (13 passed). With it all 11 are killed (`mutants/results-0006a.txt`). It applies after 0006.
My first harness missed `m44` and `m48`. The patch's test killed `m48`.

## C. Suites on base + 0006

`cargo test --locked --offline`, debug, 21:27 to 00:01, load average 220 to 345 for most of it and 100 to 180 at the end. 29 targets, 513 passed, 0 failed, 38 ignored
(all ignored by the tree itself). 0006 adds no ignored test.

| Target | Passed | Failed | Ignored |
|---|---|---|---|
| `makoto-cgen` | 300 | 0 | 1 |
| `makotoc` | 17 | 0 | 1 |
| `kamotsu` word_order | 1 | 0 | 0 |
| `kamotsu` byte_order | 1 | 0 | 0 |
| `kamotsu` byte_loops | 1 | 0 | 0 |
| `kamotsu` signed_product | 1 | 0 | 0 |
| `kamotsu` projected_calls | 2 | 0 | 0 |
| `kamotsu` range_checks | 13 | 0 | 0 |
| `kamotsu` utf8_words | 4 | 0 | 0 |
| `kamotsu` parallel_loops | 17 | 0 | 0 |
| `kamotsu` slice_sum | 2 | 0 | 0 |
| `kamotsu` slice_compare | 4 | 0 | 0 |
| `kamotsu` services_reserve | 4 | 0 | 0 |
| `kamotsu` predicate_reuse | 1 | 0 | 0 |
| `kamotsu` sha256_block | 11 | 0 | 0 |
| `kamotsu` delimiter_scan | 8 | 0 | 0 |
| `kamotsu` bigint | 7 | 0 | 0 |
| `kamotsu` services_acceptance | 46 | 0 | 18 |
| `kamotsu` binary_input | 7 | 0 | 2 |
| `kamotsu` constant_tables | 3 | 0 | 0 |
| `kamotsu` crc_loop | 12 | 0 | 0 |
| `kamotsu` compat | 27 | 0 | 0 |
| `kamotsu` checked_cast | 1 | 0 | 0 |
| `kamotsu` checked_sum | 1 | 0 | 0 |
| `kamotsu` byte_count | 4 | 0 | 0 |
| `kamotsu` directional_copy | 4 | 0 | 0 |
| `kamotsu` core_golden | 1 | 0 | 1 |
| `kamotsu` gate | 3 | 0 | 12 |
| `kamotsu` replace_and_approval | 10 | 0 | 3 |

Not run: `services_digests` and `uint_arithmetic`, which fail on the base for reasons named in the brief, and the other `kamotsu` files, which do not compile or link
inline Rust as far as I could tell from a search. The ignored tests were not run.

## D. `#[clear_registers]`

True on the base, not caused by 0006. See `../patches/clear-registers/FINDINGS.md`. The fix is `0007`, a separate patch.

## E. Complete word queries

Method. A frozen copy of the Kasumi working tree (21:34, after `harness-landed.patch`) plus `kasumi-binding-not-applied.patch` and one more benchmark
(`measure/review-bench-DO-NOT-APPLY.patch`). One executable holds all three versions: Rust, the shipped binding (`ordering_`, both tails read
before the comparison) and the patched binding (`lazy_ordering_`). Harness of the tree: alternating order, 4 warm-up pairs, 30 pairs, median of paired ratios of thread
CPU time, then the second version against itself as control. 7 processes one after another. The harness assigns a pair to P or E cores from the
thread's own counters and drops mixed pairs. The device tree lists CPUs 0 to 3 and 12 to 15 as E, the rest as P.

| Workload | Selections in a batch | Which documents |
|---|---|---|
| `standing` | 1, four times | the fixture of `word_query_*`: the first 158 (62 for `short8`) IDs, groups in rotation |
| `one` | 1, 250 times | 158 random documents of 4,096 |
| `many` | 250, once each | 158 random documents each, over 10 indexed fields |

Every query of every version equals the document plan (`review_word_workloads_agree`, both profiles), and all use the classifier. `fixed7` never reaches the changed
function and `short8` never reads a second word, so they are controls.

Cells: median over processes (range; processes and pairs used; median control). Above 1 the version after the slash is faster. A process counts
with 5 or more pairs of that core type.

### Shipping profile (thin LTO, one codegen unit), load average 118 to 218

**P cores**

| Workload | Shape | Rust / shipped | Rust / patched | shipped / patched |
|---|---|---|---|---|
| many | short8 | 1.005 (0.978-1.012; 7p 89; c 0.995) | 1.014 (0.980-1.069; 7p 68; c 0.998) | 1.017 (1.008-1.032; 7p 80; c 1.004) |
| many | overlap9 | 0.903 (0.882-0.913; 5p 49; c 0.994) | 1.002 (0.991-1.009; 3p 17; c 1.007) | 1.095 (1.089-1.112; 4p 31; c 1.042) |
| many | overlap15 | 0.914 (0.912-0.917; 3p 25; c 0.998) | 0.996 (0.967-1.015; 7p 71; c 1.001) | 1.104 (1.095-1.128; 3p 44; c 0.989) |
| many | pair16 | 0.915 (0.908-0.917; 3p 24; c 1.030) | 0.999 (0.976-1.018; 4p 31; c 1.000) | 1.111 (1.079-1.120; 4p 22; c 1.028) |
| many | mixed15 | 0.934 (0.929-0.955; 5p 54; c 1.002) | 1.012 (1.004-1.038; 6p 71; c 1.001) | 1.076 (1.059-1.086; 5p 53; c 0.977) |
| many | fixed7 | 0.998 (0.995-1.010; 4p 78; c 1.002) | 0.992 (0.946-1.011; 4p 73; c 1.004) | 0.996 (0.987-1.010; 6p 114; c 0.962) |
| one | short8 | 1.053 (1.049-1.055; 7p 127; c 1.000) | 1.052 (1.050-1.057; 7p 150; c 1.001) | 1.000 (0.998-1.006; 7p 161; c 1.000) |
| one | overlap9 | 0.978 (0.961-0.989; 7p 77; c 1.001) | 0.993 (0.979-1.014; 7p 98; c 0.998) | 1.016 (0.996-1.017; 7p 93; c 1.001) |
| one | overlap15 | 0.974 (0.961-0.999; 7p 94; c 0.999) | 0.989 (0.977-1.007; 7p 103; c 1.000) | 1.014 (0.997-1.020; 7p 129; c 1.000) |
| one | pair16 | 0.975 (0.965-0.982; 7p 113; c 1.001) | 0.989 (0.984-0.998; 7p 129; c 1.001) | 1.014 (1.008-1.018; 7p 129; c 1.001) |
| one | mixed15 | 0.981 (0.974-0.985; 7p 94; c 1.000) | 0.990 (0.972-0.996; 7p 103; c 1.001) | 1.007 (1.002-1.034; 7p 117; c 0.999) |
| one | fixed7 | 0.999 (0.996-1.041; 7p 113; c 1.002) | 0.998 (0.982-1.021; 7p 122; c 0.997) | 0.998 (0.995-1.001; 7p 134; c 0.999) |
| standing | short8 | 1.145 (1.137-1.154; 7p 209; c 0.998) | 1.134 (1.125-1.160; 6p 153; c 1.000) | 1.014 (0.987-1.020; 6p 157; c 1.000) |
| standing | overlap9 | 1.045 (1.039-1.082; 7p 183; c 1.000) | 0.917 (0.883-0.981; 7p 197; c 0.999) | 0.922 (0.896-0.946; 7p 202; c 0.999) |
| standing | overlap15 | 1.070 (1.023-1.238; 7p 185; c 1.001) | 0.968 (0.927-0.991; 7p 180; c 0.999) | 0.937 (0.861-0.958; 7p 154; c 0.999) |
| standing | pair16 | 1.044 (1.021-1.104; 6p 142; c 1.000) | 0.963 (0.928-1.041; 7p 149; c 1.000) | 0.916 (0.880-0.947; 7p 175; c 1.000) |
| standing | mixed15 | 1.044 (1.011-1.068; 6p 148; c 1.000) | 0.974 (0.907-1.073; 7p 195; c 1.000) | 0.945 (0.851-0.990; 7p 204; c 1.000) |
| standing | fixed7 | 1.006 (0.929-1.089; 7p 192; c 0.998) | 0.990 (0.867-1.019; 7p 191; c 1.003) | 1.000 (0.999-1.003; 6p 180; c 1.000) |

**E cores**

| Workload | Shape | Rust / shipped | Rust / patched | shipped / patched |
|---|---|---|---|---|
| standing | short8 | - | 1.042 (1.027-1.050; 3p 48; c 1.002) | 1.022 (1.021-1.023; 2p 44; c 1.002) |
| standing | overlap9 | 0.914 (0.908-0.920; 2p 19; c -) | 0.998 (0.998-0.998; 1p 10; c -) | 1.081 (1.081-1.081; 1p 7; c 1.001) |
| standing | overlap15 | 0.932 (0.932-0.932; 1p 24; c -) | 0.996 (0.987-1.004; 2p 19; c 0.597) | 1.096 (1.093-1.105; 4p 50; c 1.002) |
| standing | pair16 | 0.935 (0.923-0.948; 3p 65; c 0.992) | 0.992 (0.986-0.999; 3p 40; c 1.188) | 1.093 (1.062-1.096; 3p 28; c -) |
| standing | mixed15 | 0.946 (0.930-0.983; 4p 53; c 1.000) | 0.975 (0.975-0.975; 1p 10; c 1.027) | 1.049 (1.049-1.049; 1p 5; c 1.001) |
| standing | fixed7 | - | 1.010 (1.010-1.010; 1p 10; c 1.001) | 0.999 (0.999-0.999; 1p 26; c -) |

### Shipping profile again, 7 more processes at load average 65 to 88 (00:20 to 00:26, `many` and `standing` only)

**P cores**

| Workload | Shape | Rust / shipped | Rust / patched | shipped / patched |
|---|---|---|---|---|
| many | overlap9 | 0.904 (0.895-0.930; 5p 61; c 1.006) | 1.012 (0.998-1.014; 3p 27; c 0.986) | 1.106 (1.086-1.108; 3p 22; c 0.997) |
| many | overlap15 | 0.909 (0.904-0.915; 2p 14; c 0.991) | 1.017 (1.008-1.026; 2p 18; c 0.976) | 1.094 (1.087-1.108; 4p 54; c 0.996) |
| many | pair16 | 0.909 (0.906-0.930; 3p 52; c 0.995) | 1.002 (0.999-1.012; 4p 66; c 1.008) | 1.106 (1.073-1.131; 4p 51; c 1.010) |
| many | mixed15 | 0.940 (0.930-0.950; 4p 43; c 1.002) | 1.014 (0.993-1.033; 6p 87; c 0.995) | 1.069 (1.058-1.081; 3p 80; c 1.007) |
| many | fixed7 | 0.996 (0.995-1.018; 4p 70; c 0.998) | 1.004 (0.974-1.020; 5p 80; c 1.010) | 1.002 (0.998-1.010; 5p 92; c 1.005) |
| standing | overlap9 | 1.047 (1.030-1.075; 5p 128; c 1.000) | 0.942 (0.901-1.009; 5p 130; c 1.000) | 0.905 (0.733-0.932; 6p 154; c 1.000) |
| standing | overlap15 | 1.052 (1.005-1.104; 6p 150; c 1.002) | 0.957 (0.885-0.982; 7p 154; c 1.000) | 0.916 (0.874-0.953; 7p 168; c 0.999) |
| standing | pair16 | 1.049 (1.018-1.109; 7p 167; c 1.000) | 0.926 (0.825-0.986; 7p 156; c 0.999) | 0.915 (0.889-0.934; 7p 165; c 0.998) |
| standing | mixed15 | 1.078 (1.054-1.123; 7p 204; c 1.001) | 1.009 (0.918-1.093; 6p 174; c 1.000) | 0.944 (0.929-0.961; 4p 110; c 0.998) |
| standing | fixed7 | 0.948 (0.888-1.083; 7p 140; c 1.000) | 0.988 (0.888-1.083; 6p 162; c 0.998) | 1.000 (0.996-1.001; 6p 180; c 1.000) |

**E cores**

| Workload | Shape | Rust / shipped | Rust / patched | shipped / patched |
|---|---|---|---|---|
| standing | overlap9 | 0.921 (0.912-0.935; 3p 80; c 1.000) | 1.003 (0.998-1.015; 3p 68; c -) | 1.102 (1.091-1.113; 2p 47; c 1.145) |
| standing | overlap15 | 0.927 (0.921-0.932; 2p 49; c 1.122) | 1.002 (0.992-1.003; 3p 51; c -) | 1.092 (1.086-1.098; 2p 38; c 0.995) |
| standing | pair16 | 0.923 (0.920-0.935; 3p 39; c 1.000) | 1.002 (1.001-1.006; 3p 40; c 1.000) | 1.115 (1.089-1.120; 3p 42; c 0.691) |
| standing | mixed15 | 0.945 (0.945-0.945; 1p 5; c -) | 1.002 (1.002-1.002; 1p 29; c -) | 1.048 (1.037-1.070; 4p 86; c 1.002) |
| standing | fixed7 | 1.005 (0.990-1.013; 3p 62; c 1.000) | 0.998 (0.989-1.008; 2p 46; c 0.995) | 1.001 (1.001-1.001; 1p 28; c 1.002) |

### Established profile (no LTO, 16 codegen units), load average 230 to 305

**P cores**

| Workload | Shape | Rust / shipped | Rust / patched | shipped / patched |
|---|---|---|---|---|
| many | short8 | 1.022 (1.020-1.044; 7p 54; c 0.993) | 1.010 (0.988-1.016; 7p 71; c 1.001) | 0.983 (0.977-0.987; 7p 65; c 0.997) |
| many | overlap9 | - | 0.992 (0.986-1.018; 4p 29; c 1.005) | 1.101 (1.099-1.102; 2p 20; c 0.988) |
| many | overlap15 | 0.921 (0.909-0.933; 2p 12; c 1.005) | 0.978 (0.972-1.022; 3p 17; c 0.992) | 1.096 (1.055-1.147; 5p 34; c 1.001) |
| many | pair16 | 0.908 (0.879-0.912; 6p 39; c 1.004) | 1.001 (0.996-1.007; 4p 24; c 0.999) | 1.094 (1.083-1.125; 5p 54; c 1.009) |
| many | mixed15 | 0.935 (0.925-0.959; 4p 31; c 0.994) | 1.009 (0.974-1.040; 5p 37; c 0.989) | 1.072 (1.068-1.076; 4p 57; c 1.002) |
| many | fixed7 | 1.004 (1.000-1.024; 3p 47; c 1.011) | 0.999 (0.977-1.037; 5p 56; c 1.021) | 1.000 (0.978-1.006; 5p 75; c 0.995) |
| one | short8 | 1.036 (1.032-1.040; 7p 150; c 1.002) | 1.036 (1.031-1.038; 7p 131; c 0.999) | 0.998 (0.994-1.008; 7p 130; c 1.000) |
| one | overlap9 | 0.974 (0.961-0.979; 6p 76; c 1.002) | 0.996 (0.990-1.007; 7p 87; c 1.002) | 1.023 (1.016-1.040; 7p 101; c 0.999) |
| one | overlap15 | 0.967 (0.951-0.997; 7p 82; c 0.998) | 1.002 (0.979-1.005; 7p 84; c 0.997) | 1.017 (0.985-1.032; 7p 92; c 1.001) |
| one | pair16 | 0.974 (0.966-0.987; 7p 80; c 0.998) | 1.000 (0.980-1.014; 7p 93; c 0.999) | 1.017 (1.003-1.038; 7p 96; c 1.003) |
| one | mixed15 | 0.990 (0.987-1.010; 7p 87; c 0.999) | 0.990 (0.984-1.002; 7p 64; c 0.996) | 0.999 (0.991-1.009; 7p 85; c 1.001) |
| one | fixed7 | 1.001 (0.980-1.007; 7p 101; c 1.002) | 1.004 (0.997-1.012; 7p 103; c 1.002) | 1.000 (0.988-1.008; 7p 109; c 1.001) |
| standing | short8 | 1.121 (1.102-1.133; 6p 164; c 1.000) | 1.131 (1.114-1.166; 7p 205; c 0.998) | 1.012 (1.004-1.019; 4p 120; c 0.999) |
| standing | overlap9 | 1.108 (1.089-1.117; 6p 139; c 0.998) | 0.994 (0.975-1.007; 7p 171; c 1.001) | 0.920 (0.881-0.964; 7p 186; c 1.001) |
| standing | overlap15 | 1.128 (1.109-1.136; 7p 210; c 1.001) | 1.003 (0.965-1.024; 6p 180; c 1.000) | 0.925 (0.918-0.977; 6p 125; c 0.998) |
| standing | pair16 | 1.102 (1.096-1.114; 7p 201; c 1.001) | 1.004 (0.961-1.039; 5p 110; c 0.999) | 0.923 (0.886-0.962; 7p 144; c 0.999) |
| standing | mixed15 | 1.060 (1.044-1.181; 6p 151; c 1.000) | 0.995 (0.929-1.022; 6p 144; c 1.000) | 0.941 (0.913-0.967; 7p 182; c 1.001) |
| standing | fixed7 | 1.040 (0.942-1.071; 6p 178; c 1.001) | 0.993 (0.957-1.038; 6p 162; c 1.000) | 0.999 (0.998-1.000; 6p 172; c 1.000) |

**E cores**

| Workload | Shape | Rust / shipped | Rust / patched | shipped / patched |
|---|---|---|---|---|
| standing | short8 | 1.055 (1.051-1.060; 2p 38; c 0.999) | - | 1.008 (0.999-1.010; 3p 89; c 1.002) |
| standing | overlap9 | 0.964 (0.961-0.965; 4p 55; c 0.997) | 1.007 (1.000-1.015; 2p 26; c 1.002) | 1.078 (1.078-1.078; 1p 11; c 1.025) |
| standing | overlap15 | - | 1.017 (1.017-1.017; 1p 28; c 0.999) | 1.062 (1.036-1.070; 5p 74; c 0.936) |
| standing | pair16 | 0.953 (0.953-0.953; 1p 6; c -) | 1.002 (0.991-1.004; 4p 91; c 1.000) | 1.070 (1.069-1.074; 4p 59; c 1.375) |
| standing | mixed15 | 0.980 (0.972-0.987; 2p 42; c -) | 1.012 (0.982-1.027; 4p 57; c 0.999) | 1.050 (1.029-1.071; 2p 23; c 1.002) |
| standing | fixed7 | 1.010 (1.010-1.010; 1p 29; c 0.997) | 0.970 (0.969-0.971; 2p 45; c 1.000) | 1.001 (1.001-1.001; 1p 26; c 0.959) |

### What I conclude

- **The answer depends on the workload**. Both profiles and both shipping sets agree. The ranges here are of the first shipping set. P cores, shipping, the four shapes that use the function: `many` 1.076 to 1.111 for the patched
  binding over the shipped one, `one` 1.007 to 1.016, `standing` 0.916 to 0.945. E cores: `standing` 1.049 to 1.096, from few pairs.
- Against Rust, the patched binding is level where selections vary (0.996 to 1.012) and nearly so for one random selection (0.989 to 0.993). The shipped binding loses 7 to 11%
  on `many` and gains 4 to 7% on `standing`.
- **`many` represents a database better.** Consecutive queries of a server rarely filter on the same value, and other work runs between two equal ones. A batch that repeats one
  sequence of comparisons lets the core learn it. `one` against `many` changes only the repetition, and the patched binding gains 6 to 10% from
  that change alone.
- The patched binding runs fewer instructions in every workload (`many_pair16` 176,650 against 181,306, `standing_pair16` 197,660 against 205,606) and still needs more cycles
  on `standing`. Extra branch misses on the tie would explain that. **This is inferred.** The branch counters need root, and I did not read them.

### What I could not determine

- `standing` differs from `one` in more than repetition: its documents are contiguous in ID order. I did not measure many different contiguous ranges, which IDs in order of time
  would give. The patched binding might lose there.
- `many` on E cores: in the ordinary runs a batch takes too long to stay on one core type. Two processes under `taskpolicy -b`, which macOS keeps on E cores, gave
  1.055 and 1.011 for `overlap15` and 1.037 and 0.938 for `pair16`, with controls from 0.96 to 1.06. That shows nothing either way.
- `many` has few pairs on P cores for some cells (17 to 89), for the same reason.
- `short8` on `many`, which has the same code path in both bindings, reads 1.017 in one profile and 0.983 in the other. Take 2% as the noise of that workload.
- Rust against Makoto on `standing` is noisy beyond its control: `fixed7`, where the bindings do not differ, ranges from 0.87 to 1.09 over processes. The direct comparison of
  the two bindings does not have that problem (`fixed7` 0.999 to 1.003).
- Three processes of the tree's own `bench_makoto_word_queries` with the patched binding, shipping profile, P cores: overlap9 0.984, overlap15 0.958, pair16 0.967,
  mixed15 0.991 (Rust over patched), in line with the table.

## F. Against the author's notes (read after everything above was written)

Agree, after my own check:

- Sound, recognition unchanged, no existing output changes, `words/inline.rs` alone changes in Kasumi (`8f1414a8` to `a2aaf661`).
- `makoto-cgen` 300 / 0 / 1 and the three named `kamotsu` files.
- `#[clear_registers]` functions get inline bodies, and that predates 0006.
- Repeated selection: the patched binding is slower than the shipped one on P cores and faster on E cores. My `standing` figures 0.916 to 0.945 against
  the author's 0.924 to 0.959.
- Many selections: the patched binding is faster and level with Rust. The mechanism is not established by either of us.

Differ:

- **Size of the gain on varied queries.** The author has 1.036 to 1.049 (`mixed15` 1.001) for 25 selections of neighbouring IDs. I have 1.076 to 1.111 for 250 selections of random documents,
  `mixed15` included. The fixtures differ, so both can be right. The author's covers the contiguous ranges that I list as not measured: there the patched binding still gains, less.
- **Mutants.** The notes report 24 of 25 killed and one equivalent. That set has no mutant for a single integer type or for the conditions on the comparator. 11 of mine survive
  the same tests. The notes do say that `u128` and `i128` were checked once by hand and are not in the suite.
- **`word_lookup_*` kernels.** The notes give 1.091 to 1.108 for the real binding. With the harness that has landed since, which probes 32,768 random IDs,
  I get 0.997 to 1.008 (3 processes), `short8` 1.033. The older figure should not be quoted.

I checked and the notes do not mention: drops of what the closure owns, all 11 types against the C export, 8-bit words exhaustively, 424 Makoto packages, 24 more
`kamotsu` files, and the extent and fix of the register defect.

The notes report and I did not check: the Lean verification of the Kasumi binding, the 38 classifier tests, the C sanitizer runs on their own, and the isolated comparison kernels (G).

## G. For the owner

1. Commit 0006 with 0006a. It adds an unused entry until a host calls it.
2. Commit 0007 for the register defect. It is independent.
3. Adopt the Kasumi binding or not. Measured above: it helps varied queries and hurts a repeated one. I would weigh varied queries more, but the project's own
   `word_query_*` figures would fall below Rust, and those cases repeat one selection.
