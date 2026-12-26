# Milestone 55: my results before I read any claim

Written 2026-12-24 03:10 JST, before I opened entry 55 of `docs/makoto-port.md`,
`benchmarks/makoto-port/kv-directory.md`, `crates/kasumi-kv/makoto/README.md`, the
"Directory pages" section of `verification/lean/README.md` or any
`kv-directory-*.txt`. Everything was run on a frozen copy (Kasumi 157bed2a plus the
working tree of 02:11) unless a line says that it was read.

## Benchmarks

Host: Apple M2 Ultra. Logical CPUs 0-3 and 12-15 are efficiency cores (measured).
Rust time divided by Makoto time, median of paired ratios of thread CPU time, pairs on
performance cores only, median over seven processes. All 56 processes exit 0.

My harness puts six builds of the crate in one process: feature off (twice), feature
on (twice, the second with its own copy of the C), and two improved Rust versions
without the feature. No REFERENCE switch and no test-utils. Every round has inputs that
no earlier round used, and reads the pages in an untimed pass before each half.
6 warm-up and 36 measured rounds, order rotating and reversing.

| Operation | shipping (load 45-80) | established (load 40-62) |
|---|---|---|
| validate a page, full or part full | 1.73-3.48 | 1.91-3.65 |
| validate a page of 7 or 11 entries | 13.7-15.9 | 13.6-14.9 |
| search in a page | 1.56-4.12 | 1.75-4.32 |
| entry by index | 0.81-5.72 | 1.20-5.64 |
| range check | 2.49-6.08 | 2.42-5.64 |
| `floor_child` and `child_at` | 1.38-6.28 | 1.36-6.11 |
| get, hit | 1.40-1.64 | 1.46-1.67 |
| get, miss | 1.41-1.53 | 1.47-1.58 |
| get, pages not cached | 1.33-1.41 | 1.36-1.46 |
| next | 2.16-2.35 | 2.16-2.34 |
| previous | 1.41-1.51 | 1.44-1.59 |
| at_ordinal | 1.17-1.39 | 1.14-1.43 |
| ordinal_after | 1.19-1.45 | 1.21-1.49 |
| leaf_after | 2.20-2.35 | 2.23-2.38 |
| 100 steps of the reverse cursor | 1.02-1.07 | 1.03-1.08 |
| one edit | 1.06 | 1.06-1.07 |

The one loss: entry by index on a page of 7 children, 12.8 against 15.8 ns (0.81).
Controls, geometric means by operation: Rust/Rust 0.985-1.020 shipping (single cases
0.96-1.06, from the placement of equal code), 0.994-1.011 established; Makoto/Makoto
0.989-1.005 and 0.992-1.008.

The repository's harness from the frozen tree, same method, shipping (load 50-73) and
established (load 32-46), seven processes each, Rust/Rust 0.99-1.02:

| | shipping | established |
|---|---|---|
| validate, 127-320 entries | 1.56-2.89 | 1.97-3.28 |
| validate, 5-7 entries | 17.4-18.8 | 17.3-18.1 |
| search | 1.45-2.44 | 1.60-2.66 |
| range | 3.27-4.73 | 3.05-4.42 |
| nth | 1.00-2.86 | 1.00-3.85 |
| child / rank / sum | 1.28-2.06 / 1.59-2.16 / 1.65-2.50 | 1.39-2.20 / 2.01-3.11 / 2.48-3.30 |
| get hit, miss | 1.45-1.58, 1.46-1.58 | 1.47-1.64, 1.51-1.66 |
| get uncached | 1.35-1.45 | 1.40-1.51 |
| next | 1.95-2.52 | 2.03-2.62 |
| previous | 1.43-1.58 | 1.48-1.63 |
| at-ordinal | 1.17-1.29 | 1.18-1.29 |
| ordinal-after | 1.23-1.39 | 1.25-1.43 |
| ascend-leaf | 1.76-2.07 | 1.66-1.98 |
| descend-100 | 1.02-1.09 | 1.02-1.09 |

### Bias of the repository's harness (measured)

- Its Rust side runs inside a feature-on, test-utils build behind a run-time switch.
  Against a real feature-off build that reference is slower by 1-5% in whole reads and
  searches, 8-15% in the range check and up to 40% (4 ns) in `nth` on a tiny page.
- Each half finds the pages that the other half has just read, for the same probes, and
  both sides share one tree. With inputs repeated in the same way my ratios rise: get
  on 300,000 keys 1.43 to 1.55, next 2.33 to 2.74, previous 1.49 to 1.59; validation and
  searches by at most 3%, small trees not at all. It favors Makoto on large trees.
- `range` and `validate` repeat 64 inputs. The effect is within the last item's.
- No Makoto/Makoto control. Mine shows nothing beyond 1%.
- The order alternates and both halves are called from one place. No order bias found.
- `child` compares with a search from the quartile window that production Rust does not
  use there (`floor_child` reads from entry 0), so it understates the landed difference.

### Fairness of the reference

The Rust code decodes entries of a page that it has already validated with every length
check and UTF-8 test again, tests the zero tail byte by byte, and in `next`, `leaf_after`
and `floor_child` searches from entry 0 although the quartile window exists. Ratios that
remain against improved Rust (geometric mean and range over shapes, shipping):

| | landed Rust | small edits (level 1) | careful Rust (level 2) |
|---|---|---|---|
| validate | 3.20 | 1.64 (1.25-2.86) | 1.33 (1.23-1.48) |
| search | 2.18 | 1.20 (0.88-1.41) | 1.16 (0.86-1.33) |
| nth | 2.31 | 1.21 | 0.75 |
| range | 2.96 | 2.02 | 0.89 |
| get hit | 1.51 | 1.11 (1.01-1.18) | 1.02 (0.92-1.09) |
| get uncached | 1.38 | 1.07 | 1.05 |
| next | 2.28 | 1.09 | 1.02 |
| previous | 1.46 | 1.19 | 1.13 |
| leaf_after | 2.25 | 1.19 | 1.14 |
| ordinal_after | 1.35 | 1.09 | 1.02 |
| at_ordinal | 1.27 | 1.07 | 0.96 |
| reverse cursor | 1.05 | 0.74 | 0.70 |
| edit | 1.06 | 0.95 | 0.95 |

Level 1: no second UTF-8 test, tail in blocks of 64 bytes, window in the three searches.
Level 2: also no second length checks, offset-only walks for ranks, one table comparison
per repeated table, range minimum compared as bytes. So most of the gain in whole reads
comes from work that Rust need not do. What survives level 2 in shipping: validation
(1.2-1.5), searches where tables are few (1.1-1.3), previous and leaf_after (1.1-1.2).
On pages of many short tables the improved Rust search is faster than Makoto. The
reverse cursor and edits gain more from the Rust edits than from Makoto, because their
loops still use `page_entry`.

## Regeneration

`regenerate.py` without `--write`, compiler v3, private cache: exit 0. 955 obligations,
955 replayed with no assumptions, 43 functions, 48 specification functions, 38 lemmas,
20 examples in interpreter and native code, 33 negative controls, verify, locked rebuild
of the same generation, C equal byte for byte. Review stage S0 (`--unreviewed`).

## Contracts and binding (read)

- The exports have no `requires`. The `ensures` fix the result for every input. None is
  vacuous. Status codes 2-15, their messages and their order equal the Rust validator's.
- `floor`, `nth` and `within` take the sampled offsets on trust. Any offset is memory
  safe, and the contract states the answer for it, but the answer is right only for the
  offsets of a validated page. These come from `validate` or from
  `CachedBytes::validated`, which is an atomic in `cache.rs`.
- A result of 1 sends the caller to the Rust code, which names the error.
- `validate` accepts 64 to 16,384 bytes. Rust checks for 16,384 before the call.
- Production still decodes in Rust: `child_at`, `next` after the successor, the reverse
  cursor, and all of update, pack, walk, batch and reachability.

## Behaviour

Own driver (own generators, own oracle, feature-off crate, feature-on crate and C alone
in one process): 168,346,926 comparisons at -O3 and 23,140,824 with the C under ASan and
UBSan, 0 differences. 2.9 million damaged pages over 34 kinds of damage, every status
2-15 (status 1 by other lengths), 48,040 sound trees and damaged trees, reads, edits and
batches with equal results, admission calls and appended pages.

38 planted defects (23 in the C, 11 in the binding, 4 in callers) and one over-read for
ASan: 36 of 38 and the over-read caught. One of the 36 (F4 90 as UTF-8) needs the driver's
`full` phase; the short run missed it. The two missed ones change no result: `nth(0)`
answering None falls back to Rust, and `leaf_after` searching exclusively starts one entry
earlier.

## Tests

- `kasumi-kv` release: 702 + 1 + 4 + 13 + 4 + 9 + 8 passed with the feature off, 708 + the
  same with it on, 1 ignored in each. fmt and clippy `-D warnings` (no feature, feature,
  feature with test-utils): clean.
- `kasumi-store` has no forward of the feature. Cargo feature unification reaches it:
  `cargo test -p kasumi-store --release --features test-utils,kasumi-kv/makoto-directory`
  (the six C symbols are in the test binary). 1007 + 4 + 2 passed, 9 ignored, off and on.
  Without `test-utils` the package's `openbao_live` test does not compile on its own.
- `node_disk` tests alone fail at times with `RegistryBusy` with the feature off and on;
  rates below.

## Lean

`check.py` exit 0, 313 jobs, 15,043 theorems audited. No `sorry`, `admit`, `axiom` or
`native_decide` in the seven DirectoryPage files. Established about Lean models:
the model of the Rust validator equals the page status for 16,384 bytes
(`validators_agree`); an accepted page has sorted keys in bounds and true samples; the
sampled search equals a linear search and the model of the Rust search; `nth`, `pick`,
`preceding`, `within` answer the ordinal questions; a walk down a tree of accepted pages by
ordinal gives key number `ordinal`. No theorem connects the models with the sources. Rust
is connected by pinned tokens, the Makoto contract by pinned text (Kamotsu proves the
Makoto code against it), the C by its SHA-256 and regeneration. Not modelled:
`ordinal_after`, `get_in`, `next`, `previous`, `child_at` as programs, edits, the cache.

## Source check

108 own edits, 3 of them not applicable. Rejected 67, accepted 38. See the mutation file.
Accepted and harmful:
- `makoto/subprocess.pyc` beside `regenerate.py`: Python imports it in place of the
  standard module. With it the script reported success for an edited C file without any
  compiler (run). `.gitignore` hides the file.
- six Rust functions with `export_name = "makoto_6kasumi_9\u{64}irectory_..."` in place of
  the C.
- edits of `cache.rs` (stored offsets), `Bounds::child`, `encoded_len`, `page_digest`,
  `fresh_child`, and of batch, update, walk, pack, reachability and page_cache.
- `assert_eq` replaced by a glob import in the test module.
- `Audit.lean` skipped in `check.py`, `srcDir` in the lakefile, a toolchain path.
- a `.cargo/config.toml` in another crate, the release profile of `kasumi-kv`.
Rejected: every Lean shadow (6 forms), wrappers inside the script, disabled cfg beside
live text, CC in the root `.cargo/config.toml`, the axiom list.

---

# After reading the claims (03:10 to 03:50 JST)

The part above is unchanged since its SHA-256 went into my log
(c0a394a1ca4189104078c68ff8d6a82ff0fb6d7d60ada9e08f529d8d7df98ba5).

## Runs that finished later

- **Edits that the source check accepts, against the 708 library tests** (feature on).
  Ten fail them: `Bounds::child` 77 tests, `encoded_len` 341, offsets in `cache.rs` 56,
  every page validated 74, batch 4, update 1, page_cache digest 7, `fresh_child` 45, longer
  rows 1, and six constant Rust functions in place of the C 345. The last one shows that such
  symbols link and win over the C library. Three pass: the candidate bounds of reachability,
  the digest check of the walk, and a `PageInfo` that equals anything. The `assert_eq` import
  does not compile (E0659), so it does no harm. The other accepted edits were not tested.
- **`node_disk`**, the tests of kasumi-store that failed for the implementer: 64 of 125 runs
  fail with the feature, 61 of 125 without (45 runs in turn, then 80 pairs started
  together). Nearly all the panics are `RegistryBusy`. The registry lock is a `try_lock`.
  8 of 8 runs on one thread pass. The feature makes no difference.
- **My faster Rust versions, feature off**: level 1 passes all 702 library tests. Level 2
  passes 701. The other test counts decoded entries, and level 2 does not feed that counter.
- **The milestone's trial, repeated from the frozen copy**: its patch applies, 129
  directory tests pass with the feature and 123 without.

## The claims

All 393 cells of the tables in `kv-directory.md` follow from the raw files
(`directory-independent-recompute.py`), as do the loads, controls, core shares and the
figures in the text that I recomputed. My runs of the same harness, seven processes per
profile at a load of 32 to 86, against the claimed 92 to 347:

| Geometric means | shipping, claimed | mine | LTO off, claimed | mine | faster Rust, claimed | mine |
|---|---|---|---|---|---|---|
| Validate | 2.832 | 2.833 | 3.320 | 3.311 | 1.582 | 1.588 |
| Search | 2.028 | 2.026 | 2.268 | 2.272 | 1.345 | 1.344 |
| Child by key | 1.732 | 1.735 | 1.893 | 1.900 | 1.283 | 1.282 |
| Child by rank | 1.786 | 1.782 | 2.550 | 2.540 | 1.024 | 1.028 |
| Sum of counts | 2.058 | 2.044 | 2.895 | 2.839 | 1.090 | 1.092 |
| Range | 3.711 | 3.687 | 3.440 | 3.440 | 2.736 | 2.720 |
| Entry by number | 1.547 | 1.549 | 2.298 | 2.294 | 1.187 | 1.187 |
| Point reads | 1.479 | 1.492 | 1.535 | 1.536 | 1.189 | 1.195 |
| Next, previous | 1.794 | 1.835 | 1.870 | 1.896 | 1.218 | 1.223 |
| By rank | 1.264 | 1.263 | 1.277 | 1.275 | 1.128 | 1.129 |
| Walks | 1.403 | 1.419 | 1.369 | 1.379 | 1.123 | 1.125 |

Single cases differ by 0.4% in the median and at most 5.7%.

Contradicted or in need of a limit:

1. "A point read in the cache 1.205 to 1.289" against a faster Rust. The harness repeats it. My
   benchmark gives 1.13 to 1.18 for the same kind of tree and 1.01 to 1.05 for a tree of many
   tables, with the same three changes to Rust. Causes: inputs read just before, and a
   reference behind a run-time switch. A limit is now in the report.
2. "The cause is not known" (kasumi-store failures). Corrected in entry 55.
3. "Digests of the Rust callers". It holds 18 functions. The writers, the walks, the cache,
   `Bounds::child` and `encoded_len` are not among them. Corrected in entry 55. The same words
   are in `verification/lean/README.md`, which I may not edit.
4. "No one has repeated these results". Corrected in entry 55.
5. The second campaign's trial file has a fourth run with all 103 cases, but the load log
   records it as stopped 8 seconds into its reads and has no exit code for it. The report
   uses three runs. The figure 0.669 is the median of those three.
6. An entry by number on a tiny branch page is even in the report (0.999, five entries) and
   0.81 in mine (seven entries, 12.8 against 15.8 ns).

Not confirmed: the sanitizer run with 100,000 pages, the three lists of 216 outside edits, the
instruction counts in the compiler notes, the history of the first and second campaign beyond
their raw files. Not run: the embedded database driver, x86, Linux, a build with other
features of the workspace, the integration tests on the accepted edits.

## Files

All names start with `directory-independent-`.

- `setup.sh` makes the driver and benchmark workspaces from a frozen copy. `driver.rs`,
  `oracle.rs`, `m55probe.rs`, `run-driver.sh`, `build-asan.sh`, `plant.py`: differential driver
  and planted defects.
- `bench.rs`, `m55bench.rs`, `m55bench-reference.rs`, `improve.py`, `summarize.py`, `groups.py`:
  own benchmark. `TRAIN=1` repeats inputs.
- `mutate.py`, `mutant-tests.py`, `mutations.txt`: edits for the source check and results.
- `own-*.txt`, `repo-*.txt`, `bias.txt`: raw output of 90 benchmark processes with load and
  exit codes. `recompute.py` checks the tables of the report.
- `node-disk.txt`, `node-disk-pairs.sh`: repeated tests of kasumi-store.
- The scripts name their work directory at the top. Change it before a run.
