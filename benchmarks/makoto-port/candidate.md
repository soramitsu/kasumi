# Field candidates and short slot arrays

This report uses the [suite before Boolean candidates](before-boolean.txt).
Run `summarize.py --before-boolean` for its table. See the
[new report](boolean.md) for the current slot implementation.

On the Apple M2 Ultra the new compiler cut validation time by
17.2% for two pairs and 19.9% for four in the
[same-executable comparison](fresh-short.txt). Four pairs now beat
the Rust loop that assumes the successor fits. Two pairs still trail
that loop by about 6% in time.
Both widths beat Rust's checked addition.

The [130 new cases](README.md#field-candidates) measure four decisions
in [`FieldIndex::candidates`](../../crates/kasumi-query/src/structured.rs).
The 25 resident cases switching one decision at a time measured
0.999–1.003× Rust in the [full suite](before-boolean.txt) and
0.998–1.003× in the [focused repeat](candidate-replay.txt).
The feature remains opt-in. All ratios below divide Rust thread CPU
time by Makoto thread CPU time. **Above one favors Makoto.** Ranges
give the lowest and highest case medians.

## Fresh slot validation

The compiler recognizes a bounded unsigned successor and emits a
`Slot::check` helper for independent raw pairs. For `u64` the predicate
is `index.checked_add(1) == Some(end)`. Unsigned saturating subtraction
equals one exactly when the successor exists and equals the end.
In particular, `(u64::MAX, 0)` fails.

For two or four pairs on little-endian AArch64 with NEON enabled,
the [generated helper](../../crates/kasumi-query/makoto/posting/inline.rs)
compares two unsigned differences per vector and gathers one byte
per lane in input order. It uses a target-gated unsafe block for
register intrinsics with ordinary Rust indexing. This requires a host
that permits that block. A saturating instruction can set the ARM
cumulative saturation flag. Other widths, targets and smaller integer
types retain the portable implementation. The production 128-slot
refill tests one validated slot at a time. Its cycle measured
1.000×. No refill speedup follows from the array timings.

The [standalone test](fresh-blocks.rs) covers 14 array lengths. In the
first two columns Rust assumes no overflow. The last column uses
`checked_add` on the same valid inputs. `portable` freezes the code
before this change. `previous` in the raw log is the older schedule
from the [row count comparison](row-count.md). Only sizes two and four
change here.

| Pairs | Portable vs raw Rust | Current vs raw Rust | Current vs checked Rust |
| ---: | ---: | ---: | ---: |
| 2 | 0.781 | 0.942 | 1.204 |
| 4 | 0.933 | 1.164 | 1.569 |
| 5 | 1.000 | 1.000 | 1.165 |
| 7 | 0.999 | 0.999 | 1.144 |
| 8 | 1.030 | 1.028 | 1.348 |
| 16 | 1.000 | 1.000 | 1.307 |
| 32 | 0.999 | 1.000 | 1.522 |
| 33 | 0.999 | 1.000 | 1.560 |
| 47 | 1.004 | 1.004 | 1.307 |
| 63 | 1.039 | 1.039 | 1.281 |
| 64 | 1.036 | 1.036 | 1.393 |
| 65 | 1.000 | 1.000 | 1.341 |
| 96 | 1.067 | 1.067 | 1.337 |
| 128 | 1.125 | 1.125 | 1.477 |

The six fixed inputs cover first, near, last, past, one and wide.
The overflow mix includes invalid indices and uses checked Rust.

| Pairs | Fixed vs raw | Overflow mix vs checked |
| ---: | ---: | ---: |
| 2 | 0.941–0.943 | 1.563 |
| 4 | 1.163–1.166 | 2.086 |

A single raw validation measured 0.874× against the original
loop and 1.000× against checked Rust. The [suite](README.md)
times whole arrays. This table divides the mixed times by the number
of pairs. The [prior release](before-candidate.txt) used a separate build.
The [focused repeat](fresh-candidate-replay.txt) used the current binary.

| Pairs | Prior Makoto ns/pair | Makoto ns/pair | Rust ns/pair | Prior ratio | Ratio | Repeat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2 | 0.397 | 0.328 | 0.309 | 0.781 | 0.942 | 0.942 |
| 4 | 0.290 | 0.232 | 0.270 | 0.933 | 1.166 | 1.165 |
| 8 | 0.265 | 0.264 | 0.270 | 1.019 | 1.027 | 1.026 |
| 16 | 0.251 | 0.252 | 0.252 | 1.000 | 1.000 | 1.000 |
| 32 | 0.242 | 0.242 | 0.241 | 1.000 | 1.000 | 1.000 |
| 64 | 0.231 | 0.232 | 0.240 | 1.037 | 1.037 | 1.035 |

The timed binary contains vector saturating subtraction in both short
loops and in the 16-pair control. The [tests](../../crates/kasumi-query/src/structured/posting/kernels/fresh.rs)
also compare the results lane by lane with checked Rust. The [Lean proof](../../verification/lean/Kasumi/GroupRefill.lean)
checks the arithmetic and the lane order under the
[documented assumptions](../../verification/lean/README.md). The instruction selection and execution checks
are separate from the source proof.

## Field candidates

The [Makoto source](../../crates/kasumi-query/makoto/posting/src/posting.mkt)
and [contracts](../../crates/kasumi-query/makoto/posting/src/posting.spec.mkt)
cover four operations.

* `estimate` caps the saturating sum of two sizes at the universe size.
  The whole-set path charges this upper bound before copying IDs.
* `replace` chooses the incoming posting as the union root only if it
  is strictly larger. A tie keeps the current root.
* `smaller` selects the posting first when it is shorter or equally
  long. This decides the order of the subset intersection.
* `over` rejects a size strictly above the budget. The host applies
  this test at all five original charge sites.

Rust owns the index and ID sets, cancellation, memory reservations
and cursor fallback. The [Lean development](../../verification/lean/Kasumi/GroupCandidate.lean)
covers the union bound, ordering and admission rules. The posting
package passed 350 obligations, 145 examples and 58 mutation checks.

### Measurements

Each row switches only that decision against Rust. The inline and C
columns each cover seven shapes. Prepared walks and resident counts
include only workloads reaching that decision.

| Full suite | Inline | C call | Walk | Query |
| --- | ---: | ---: | ---: | ---: |
| Whole-set estimate | 0.999–1.001 | 0.630–0.945 | 0.999–1.001 | 0.999–1.001 |
| Replace root | 1.000 | 0.430–0.506 | 1.000–1.002 | 0.999–1.001 |
| Choose shorter side | 0.999–1.001 | 0.438–0.822 | 1.000–1.001 | 1.000 |
| Candidate budget | 1.000 | 0.431–0.582 | 1.000–1.030 | 0.999–1.003 |

| Focused repeat | Inline | C call | Walk | Query |
| --- | ---: | ---: | ---: | ---: |
| Whole-set estimate | 0.999–1.001 | 0.629–0.961 | 1.000–1.002 | 0.998–1.003 |
| Replace root | 0.999–1.001 | 0.430–0.900 | 1.000–1.003 | 0.999–1.001 |
| Choose shorter side | 0.999–1.001 | 0.432–0.626 | 1.000 | 1.000–1.001 |
| Candidate budget | 0.999–1.001 | 0.432–0.902 | 1.000–1.014 | 0.999–1.002 |

The mixed inline scalar inputs gave these per-decision timings.
Each time column and each paired ratio has its own median. On the
shared host the Rust shorter-side check alone ranged from
0.396–1.154 ns across processes. Compare the paired ratios within a row.

| Decision | Rust CPU ns | Makoto CPU ns | Ratio | Repeat |
| --- | ---: | ---: | ---: | ---: |
| Whole-set estimate | 0.772 | 0.792 | 1.000 | 1.000 |
| Replace root | 0.397 | 0.397 | 1.000 | 1.000 |
| Choose shorter side | 1.129 | 1.129 | 0.999 | 1.000 |
| Candidate budget | 0.399 | 0.398 | 1.000 | 1.001 |

For isolated ARM64 wrappers the compiler emitted one shared function
per Rust and Makoto pair for replacement, shorter-side selection and
budget rejection. Both estimates use add with carry detection,
saturation, compare and select. The final comparison reverses its
operands and the select reverses its two alternatives.

The separately compiled C calls include the call boundary. Kasumi uses
the inline path for these four decisions. Switching all grouped
operations together gives a second comparison.

| Workload | Full suite | Focused repeat |
| --- | ---: | ---: |
| Prepared walks | 0.997–1.001 | 0.998–1.002 |
| Resident queries | 0.999–1.001 | 0.998–1.001 |

### Coverage

The [scalar cases](../../crates/kasumi-query/src/structured/posting/kernels/candidate.rs)
use 4,096 inputs repeated 32 times. They include zero, equality,
extreme unsigned sizes and sums overflowing 64 bits. The correctness
test computes the expected sum in 128 bits.

The [41 prepared cases](../../crates/kasumi-query/src/structured/posting/candidate_walks.rs)
start with the field, filter and universe in memory. Each sample
executes 16 walks. Over a 48-ID universe the whole-set cases cover
an initial posting of 32, sizes 16 and 32 in both orders, a 24–24 tie
and two 32-ID postings with 16 shared IDs. The last case exercises
the private helper directly because public array filters restrict
that form. Tests check ID ownership, repeated keys, cancellation
order, exact and one-short budgets and restored workspace. Subset
cases include both size orders, ties, a denied second cursor, direct
membership probes, singleton hits and misses and an absence scan.

The [33 resident cases](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/candidate.rs)
execute 32 counts per sample on 64 documents. Expected pages and counts
come from scans with the indexes and learned route disabled. The tests
check which operations run, zero document reads during indexed counts
and rejection one candidate below the cap.

| Fixture | Exact budget | Matches |
| --- | ---: | ---: |
| Single | 1 | 1 |
| Grow | 16 | 16 |
| Equal | 32 | 32 |
| Keep | 44 | 44 |
| All | 64 | 64 |
| Posting | 24 | 24 |
| Tie | 24 | 16 |
| Overlap | 24 | 12 |

## Reproduce

The release tests check results first, warm up on four pairs and
alternate order for 30 measured pairs. Each reported ratio is the
median of seven per-process median paired ratios. The full suite ran
up to four single-threaded test processes concurrently. Focused
repeats used sequential invocations of the same executable. The shared
host was an Apple M2 Ultra running macOS 27.3 and Rust 1.97.1.
Thread CPU time excludes scheduling delays. The resident tests
exclude networking and storage I/O.

Run from the Kasumi root. The [suite instructions](README.md#reproduce)
also cover the original workloads.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
mkdir -p target
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib
for i in 1 2 3 4 5 6 7
do
    for part in candidate fresh
    do
        cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
            "bench_makoto_$part" -- --ignored --nocapture --test-threads=1 \
            >"target/$part-$i.log" 2>&1
    done
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --candidate target/candidate-[1-7].log
python3 -B "$summary" --fresh target/fresh-[1-7].log
python3 -B "$summary" --candidate-replay
python3 -B "$summary" --fresh-candidate-replay
python3 -B "$summary" --fresh --clock wall
python3 -B "$summary" --before-candidate
```

The focused repeats ran sequentially alongside the suite on a shared
machine. Small differences can change sign across invocations. The
same-executable control uses the same paired timing code and an explicit
copy of each previous loop. From the Kasumi root after the
release build above, run the following commands.

```sh
set -eu
deps="${CARGO_TARGET_DIR:-target}/release/deps"
rustc --edition 2024 -O --test -C lto=off -C codegen-units=16 \
    --extern libc="$(ls "$deps"/liblibc-*.rlib | head -1)" \
    benchmarks/makoto-port/fresh-blocks.rs -o target/fresh-blocks
for i in 1 2 3 4 5 6 7
do
    target/fresh-blocks --nocapture --test-threads=1 >"target/blocks-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --fresh-short target/blocks-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --fresh-short
```

### ARM64 comparison

On Apple Silicon, run these commands from the Kasumi root. Check
`target/field-code/compare.s` for the two estimate bodies and the
aliases for the three Boolean comparisons. The two slot wrappers
should show one and two vector saturating subtractions. These
standalone wrappers let you inspect what the compiler emits outside
the benchmark harness.

```sh
set -eu
mkdir -p target/field-code
cat >target/field-code/compare.rs <<'RS'
#[path = "../../crates/kasumi-query/src/structured/posting.rs"]
#[allow(dead_code)]
mod posting;
mod inline {
    #![allow(dead_code)]
    include!("../../crates/kasumi-query/makoto/posting/inline.rs");
}
use inline::slot_makoto_6kasumi_7posting_full::Slot;

#[unsafe(no_mangle)]
pub fn makoto_fresh_4(pairs: [(u64, u64); 4]) -> [bool; 4] { Slot::check(pairs) }
#[unsafe(no_mangle)]
pub fn makoto_fresh_2(pairs: [(u64, u64); 2]) -> [bool; 2] { Slot::check(pairs) }
#[unsafe(no_mangle)]
pub fn rust_candidate_estimate(x: usize, y: usize, z: usize) -> usize { x.saturating_add(y).min(z) }
#[unsafe(no_mangle)]
pub fn makoto_candidate_estimate(x: usize, y: usize, z: usize) -> usize { posting::CandidatePolicy::current().estimate(x, y, z) }
#[unsafe(no_mangle)]
pub fn rust_candidate_replace(x: usize, y: usize) -> bool { x < y }
#[unsafe(no_mangle)]
pub fn makoto_candidate_replace(x: usize, y: usize) -> bool { posting::CandidatePolicy::current().replace(x, y) }
#[unsafe(no_mangle)]
pub fn rust_candidate_shorter(x: usize, y: usize) -> bool { x <= y }
#[unsafe(no_mangle)]
pub fn makoto_candidate_shorter(x: usize, y: usize) -> bool { posting::CandidatePolicy::current().shorter(x, y) }
#[unsafe(no_mangle)]
pub fn rust_candidate_limit(x: usize, y: usize) -> bool { x > y }
#[unsafe(no_mangle)]
pub fn makoto_candidate_limit(x: usize, y: usize) -> bool { posting::CandidatePolicy::current().limit(x, y) }
RS
cargo build --release --offline --locked -p kasumi-types
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --crate-type lib --emit asm target/field-code/compare.rs \
    --extern "kasumi_types=$out/libkasumi_types.rlib" -L "dependency=$out/deps" \
    --cfg 'feature="makoto-counts"' -o target/field-code/compare.s
grep -E 'candidate_|_fresh_|uqsub' target/field-code/compare.s
```
