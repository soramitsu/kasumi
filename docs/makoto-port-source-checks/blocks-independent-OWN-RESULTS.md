# Milestone 63 (frozen-run blocks): independent results

24 December 2026, Apple M2 Ultra, `rustc` 1.97.1, frozen compiler `v3`. Everything here was measured by
the checker unless a line says "read". Ratios are Rust thread CPU time / Makoto thread CPU time, so
above 1 favors Makoto. My results were formed before I read `frozen-blocks.md` and entry 63.

Source: a private copy of the live tree taken at 09:58:40. The SHA-256 of its list of the milestone's
65 files is `47ab7217…`.

## 1. Regeneration and proofs

- `regenerate.py` with `v3`, a private cache and `KAMOTSU_EVIDENCE_CACHE=off`: exit 0 in 3 min 16 s,
  C identical byte for byte. 2,144 obligations under `makoto-linear/4`, 17 of 17 examples in the
  interpreter and natively, 42 negative controls. Nothing open, assumed, trusted or partial.
- Complete `check.py` from an empty `.lake`: exit 0 in 5 min 10 s, 328 jobs, axiom audit of 16,494
  declarations, kernel replay.
- Contracts, by reading: status codes and the order of the errors are those of the Rust code. They say
  nothing about buffer contents after a failure. The binding clears them, Rust leaves the rows before
  the failure, and no caller reads them (documented).
- Lean, by reading: no vacuous hypothesis found. The theorems take the contract of the C function as a
  hypothesis. The Rust and the contracts are transcriptions by hand that token digests tie to the text.
  Not modelled: the binding's descriptors and `set_len`, the C compiler. `partition_point` and
  `binary_search_by` are modelled from their documentation.

## 2. Behaviour

- `blocks-independent-own.rs` calls the binding, the Rust reference and the C itself, with every slice
  between inaccessible pages. Exhaustive pass over 2.24 million short coded blocks and six seeds of
  12,000 rounds: no difference in result, error, error order, offsets, heads or found rows, and no
  access outside a slice. The only calls left to Rust were the documented inputs above 65,535 bytes.
- The same harness with undefined-behaviour traps in the C (10 trap sites, none in the normal build):
  exhaustive pass and 6,000 rounds, no trap.
- Files: four stores written by both builds (200,000 rows LZ4, 60,000 rows Zstandard, 100,000 live
  rows, 20,000 written blocks). All run files are equal byte for byte. `MANIFEST` and the log differ
  through the random store id. Each build reads the first three stores of the other.

- Planted defects (`blocks-independent-plant.py`): 53 in the C, the binding and its connections. Two (11, 24)
  turned out to change nothing and were replaced by three (50-52). Of the 51 that remain:
  **44 caught, 7 not.**
  Every defect that gives a wrong result on a block that the crate can meet was caught, by the block tests alone (one by an endless loop).
  Not caught:
  - 45 (the binding always asks for Rust outside of tests), 46-49 (the reader or the writer calls Rust in place
    of the binding). The tests compare results, so **a port that production does not call passes
    them**. The source check rejects all five (I ran it).
  - 35 and 44, answers for damaged offsets and heads, which no verified block has.
- Five further edits of Rust code around the blocks: the tests catch four. They miss a parallel
  writer that never asks for a coded block (see 4).

- Crate tests: without the feature three parallel and three single-threaded complete runs (the exit
  status of the last was not recorded, its log has every test as passed), with it four parallel and one single-threaded, and two of
  the library tests alone. 116 tests without and 125 with. No failure, so the busy lock that the
  implementer saw once did not recur. A second and third single-threaded run with the feature were not done.

## 3. Measurement

Seven processes a harness and profile, four warm-up and thirty measured pairs a case, alternating
order. Raw runs in `blocks-independent-runs/`, every case and every loss in
`blocks-independent-summary.txt`.

### Shipping profile

| Operation | My harness: mean (range), cases | Repository's harness, my build |
| --- | --- | --- |
| Encode | 1.206 (0.658–2.995), 16 | 1.399 (0.859–2.283), 13 |
| Decode | 1.367 (0.893–2.521), 16 | 1.420 (0.940–2.489), 13 |
| Index a plain block | 0.931 (0.852–1.074), 16 | 0.953 (0.779–1.071), 13 |
| Key heads | 1.109 (0.954–2.628), 12 | 1.294 (0.848–5.620), 10 |
| Search with heads: hit | 1.137 (1.005–1.464), 12 | 1.060 (0.963–1.228), 12 |
| Search with heads: miss | 1.119 (0.919–1.401), 12 | 1.010 (0.867–1.190), 12 |
| Search with heads: first row, last row | 1.004 (0.875–1.670), 1.276 (0.991–1.503) | – |
| Search without heads: hit, miss | 1.242 (0.956–1.550), 1.193 (1.041–1.471), 15 | 1.232 (1.099–1.312), 10 |
| Search without heads: first row, last row | 2.160 (1.032–3.463), 2.456 (1.321–3.836) | – |
| All | 1.306, 42 of 168 below 1 | 1.180, 26 of 83 below 1 |

Controls: group means 0.994–1.002 (mine) and 0.997–1.001. Load 15–19 (mine) and 30–37.

Below 1 in my harness: encode `k33-v33` 0.658, `rest65` 0.660, `k64-same0` 0.839, `mixed` 0.850,
`v64-99` 0.854, `two-rows` 0.876, `v300` 0.891, `v2000` 0.998. Decode `two-rows` 0.893, `v2000` 0.982.
Index 14 of 16 shapes, 0.852–0.990. The rest are in the summary file.

### Established profile (no LTO, 16 units)

| Operation | My harness | Repository's harness |
| --- | --- | --- |
| Encode | 2.383 (1.168–7.168) | 2.592 (1.038–4.594) |
| Decode | 2.010 (1.088–3.679) | 2.021 (1.022–3.565) |
| Index | 2.020 (1.134–3.156) | 1.885 (1.156–2.992) |
| Heads | 1.376 (1.114–2.057) | 1.605 (1.141–5.382) |
| Search with heads: hit, miss | 1.160, 1.142 | 1.084, 1.058 |
| Search without heads: hit, miss | 1.230, 1.185 | 1.282 |
| All | 1.585, 11 of 168 below 1 | 1.593, 7 of 83 below 1 |

Load 32–44.

### Bias

- Always Makoto first 1.293, always Rust first 1.312, alternating 1.306. The control shifts by up to 3%
  for searches in a fixed order (0.974, 1.023), which alternation cancels.
- Both sides on the same inputs 1.309, on separate inputs 1.306.
- The Rust half of the pairs is not slowed by the feature. Against a build without it, by the fastest
  process, it takes 0.93–0.99 times as long in my harness and 0.967 in the repository's (three
  processes, other loads).

### Complete stores, shipping profile

Rust / Makoto, with Rust against Rust and Makoto against Makoto in every round. Nine rounds for
reads, five for imports and writes. Each round gives two ratios.

| Workload | Ratio (range) | Controls |
| --- | --- | --- |
| Cold lookup, LZ4 | 0.995 (0.881-1.090) | 0.998, 0.998 |
| Cold lookup, Zstandard | 0.993 (0.905-1.078) | 1.004, 0.982 |
| Point read, 1 MiB cache | 0.997 (0.886-1.145) | 1.010, 1.003 |
| Point read, 256 MiB cache | 1.009 (0.924-1.048) | 1.010, 1.009 |
| Scan, 1 MiB and 256 MiB | 1.025, 1.006 | 0.997/1.044, 1.016/1.001 |
| Import 40,000 rows LZ4, all CPU / user time | 0.977 / 0.994 | 0.857, 0.913 / 0.991, 0.985 |
| Import 20,000 rows Zstandard, all CPU / user time | 0.983 / 0.973 | 1.018, 0.962 / 0.974, 0.957 |
| Write 1,500 blocks, all CPU / user time | 1.003 / 0.994 | 0.987, 1.352 / 0.938, 1.060 |

No workload differs by more than its controls. Load 9-35. The established profile was not run for stores.

### Where the differences come from (assembly and `CORE` counts)

- Encode and decode: Rust makes one `memcpy` call for the rest of each row and several capacity checks.
  The C moves up to 64 bytes inline. Above 64 bytes it calls `memcpy` too, after more tests, which is
  why rows that copy 65 to 100 bytes are the worst case (0.66).
- Index: both sides call `memcmp` once a row. The C adds about eight instructions a row (range tests
  that the proof makes redundant, a capacity test, reloaded constants).
- Search without heads: `binary_search_by` never stops at an equal row and selects without a branch.
  Most of the gain for the first and last row comes from this.

### Against better Rust

`blocks-independent-bench.rs` has two versions of the five functions, both checked against the reference.
Shipping profile, Rust / Makoto:

| | Safe Rust | With `unsafe` |
| --- | --- | --- |
| Encode | 0.953 (0.620–2.206) | 0.861 |
| Decode | 0.976 (0.754–1.299) | 0.868 |
| Index | 0.976 | 0.946 |
| Heads | 0.934 | – |
| Search with heads: hit, miss | 0.896, 0.909 | 0.879, 0.898 |
| Search without heads: hit, miss | 0.964, 0.966 | 0.943, 0.943 |
| All | 0.950, 71 of 114 below 1 | 0.905, 85 of 102 below 1 |

The safe version has no `unsafe`. It keeps the buffer's length instead of clearing it, moves 16, 32
or 64 bytes with `first_chunk` and `copy_from_slice`, compares eight bytes before `memcmp` and
stops at an equal row. With only its two coders in place of the Rust reference, the **repository's own
harness** gives encode **0.983** (0.685–2.317) and decode **0.926** (0.738–1.065), three processes.

## 4. Source check

`blocks-independent-edits.py`: 155 edits, 5 did not apply, 150 ran against `frozen_block.py --check`.
Two are harmless on purpose. **107 rejected, 43 accepted.** Of the accepted:

- **Caught elsewhere, run by me (7)**: a weakened `Partition` in model and generator (`lake build`), `sorry` in a
  shared lemma file (axiom audit), `ast.py` and `hashlib.py` beside the scripts (inventory of `check.py`), an
  extra binary (binary coverage of `check.py`), another `cc` version in `Cargo.lock` (`cargo --locked`), edition 2021 (does not
  compile).
- **Caught by the crate's tests, run by me (4)**: `flush_block` or `check_block` without coded blocks,
  boundary keys out of order, a wrong length in the directory.
- **Gaps (9)**:
  - 120: the parallel writer never asks for a coded block. Neither this check nor the tests notice (block
    and unit tests without `live`, the import, bulk and level tests, all three integration test files).
    Imports then never call the ported encoder. 20,000 rows give 10,978,311 bytes instead of 10,949,115
    and read back.
  - 34, 147, 148: `extern crate X as std` is refused in `lib.rs` only. In `read_chunked.rs` the
    compiler then looks up the `std::cmp::Ordering` of the pinned search in crate X (shown by its errors). It needs
    a crate with such modules to have an effect.
  - 73, 74, 107, 149: the live or integration tests can be compiled away or switched to the Rust
    reference. The block tests themselves are pinned.
  - 96: a changed `build.rs` whose digest is updated in both scripts. By design a matter for review.
- **No effect, by reading (23)**: comments, white space, documentation, unused names, imports, modules and
  metadata, an unimported Lean file, `test-utils` turned on in production (adds a switch that only
  benchmarks set), `MAX_RAW` one larger (a known open item), the contract comparison left out of
  the checker (digests of the same text remain).

## 5. Compared with `frozen-blocks.md` and entry 63

Agreed, by my rerun: every group mean of the shipping table within 0.02 and of the other profile
within 0.05, the losses, file equality, no visible effect on reads, 2,144 obligations,
17 examples, 42 rejected changes.

Disagreements:

1. **"This needs `unsafe`"** (`frozen-blocks.md`, and "which Rust can do with `unsafe` pointers" in entry 63).
   It does not. Safe Rust with fixed-size moves takes encoding to 0.983 and decoding to 0.926 in the
   repository's harness and to 0.953 and 0.976 in mine. The report's "safe changes" column (1.394 and
   1.416) tried only the row header and the key heads.
2. **The worst case is not 0.851.** The thirteen shapes have none whose rows copy 65 to 100
   bytes. There encoding measures 0.66 (`k33-v33`, `rest65`) and 0.85 (`v64-99`).
3. **Imports "take 4% more CPU time".** The report's control for that row is 1.041 with a range of
   0.935-1.171, so the figure does not stand out. Kernel time is over half of an import and varies with the
   load. In user time I measure 0.994 (LZ4, 40,000 rows) and 0.973 (Zstandard) with controls of
   0.991/0.985 and 0.974/0.957, and 0.987 at 200,000 rows (four runs each, no control). The report's 2.3% more
   instructions do show: 16.36 against 15.94 billion, medians of four, 2.6%. I did not find the cause
   either. The two executables differ in the size of only ten functions: the port's five, its two
   helpers and their three callers. So it is not another inlining of other code.
4. "Of 82 random defects the block tests find 57, the others change a branch that no block reaches, or
   no result": read, not checked. Mine fit it except for the disconnected port, which entry 63 does not mention.
5. "Of 180 outside edits it rejects 168", the other 12 without effect: mine found accepted edits
   with an effect (see 4).

## 6. Not done

Stores in the established profile, the address sanitizer (guard pages and undefined-behaviour traps
instead), the implementer's 82 defects and 180 edits, `v5`, and the cause of the additional
instructions of an import. No fault of the compiler was found that the findings of milestone 63 do not have.
