# Boolean candidates and two-pair slot validation

This report uses the [suite before narrow subsets](before-narrow.txt).
Run `summarize.py --before-narrow` for that table. The
[narrow subset report](narrow.md) covers the next range decisions.

On an Apple M2 Ultra, two-pair validation reached **1.000× Rust**
in the full suite and **0.999×** in the focused repeat.
Four pairs measured 1.166× in both runs. The compiler now gathers
one byte per comparison before shifting the bits. In the
[same-executable comparison](fresh-masks.txt), time for a two-pair
array fell from 0.655 ns to 0.618 ns, a reduction of about 5.6%.

The [200 Boolean cases](README.md#boolean-candidates) cover six
decisions in `Structured::candidates`. The 44 resident comparisons
switching one decision at a time measured 0.998–1.004× Rust
in the [full suite](before-narrow.txt) and 0.999–1.002× in the
[focused repeat](boolean-replay.txt).
The inline decisions measured 0.999–1.001× across all 42 scalar cases
in the full suite. Calling the same operations through C measured
0.430–0.890×. Kasumi keeps these decisions inline.

All ratios divide Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Ranges give the lowest and highest case
medians unless specified. Times and paired ratios have separate
medians. Timing is specific to this host and compiler build.

## Fresh slot validation

Each independent pair contains an index and an end. We want
`index.checked_add(1) == Some(end)`. Unsigned saturating subtraction
of the index from the end equals one precisely for valid matches.
An invalid pair such as `(u64::MAX, 0)` cannot wrap into a match.

The [previous NEON helper](candidate.md#fresh-slot-validation) masked
each 64-bit comparison to one bit and gathered bytes 0 and 8. For two
pairs LLVM generated a mask, an extract and an interleave. Every bit
of a comparison lane is identical. The [new helper](../../crates/kasumi-query/makoto/posting/inline.rs)
therefore gathers bytes 7 and 15, adding 23 and 31 for four pairs,
then shifts each selected byte right by seven. In the measured build
the pack step uses one table lookup and one unsigned shift.
The [ARM64 comparison](#arm64-comparison) reproduces the standalone
wrappers. Inspection of the timed binary also found `uqsub`, `tbl`
and `ushr` in both short loops.

The specialization is confined to two or four `u64` pairs on
little-endian AArch64 with NEON. It retains a target-gated Rust
`unsafe` block for register intrinsics. The subtract can set the ARM
cumulative saturation flag. Other configurations retain the portable
path. The [Lean proof](../../verification/lean/Kasumi/GroupRefill.lean)
covers the returned Booleans and lane order under the
[documented assumptions](../../verification/lean/README.md). The
[execution tests](../../crates/kasumi-query/src/structured/posting/kernels/fresh.rs)
include overflowing and out-of-order inputs.

### Same-executable comparison

The [standalone harness](fresh-blocks.rs) keeps the first NEON helper
as `low` and the current generated helper as `current`. The next table
uses mixed valid inputs. Times are per **array**. Both raw comparisons
use the Rust loop that assumes addition fits. The final column uses
Rust's checked addition on the same inputs.

| Pairs | Prior ns | Current ns | Prior vs raw | Current vs raw | Current vs checked |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 2 | 0.655 | 0.618 | 0.943 | 1.001 | 1.281 |
| 4 | 0.931 | 0.928 | 1.165 | 1.165 | 1.570 |

Across the seven individual processes the current two-pair ratio
spanned 0.997–1.002× against raw Rust. The first six fixed
distributions exercise first, near, last, past, one and wide.
The overflow mix uses checked addition as its reference.

| Pairs | Prior fixed | Current fixed | Prior overflow | Current overflow |
| ---: | ---: | ---: | ---: | ---: |
| 2 | 0.942–0.943 | 1.000–1.002 | 1.565 | 1.662 |
| 4 | 1.164–1.166 | 1.165–1.166 | 2.085 | 2.088 |

### Full suite and repeat

For comparison across widths, these mixed times are **per pair**.
The [prior build](before-boolean.txt) and the [Boolean build](before-narrow.txt)
are separate executables. The [focused repeat](fresh-boolean-replay.txt)
uses the current executable.

| Pairs | Prior Makoto ns | Makoto ns | Rust ns | Prior ratio | Ratio | Repeat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2 | 0.328 | 0.309 | 0.310 | 0.942 | 1.000 | 0.999 |
| 4 | 0.232 | 0.232 | 0.271 | 1.166 | 1.166 | 1.166 |
| 8 | 0.264 | 0.263 | 0.271 | 1.027 | 1.032 | 1.025 |
| 16 | 0.252 | 0.250 | 0.250 | 1.000 | 1.000 | 1.000 |
| 32 | 0.242 | 0.243 | 0.242 | 1.000 | 1.000 | 1.000 |
| 64 | 0.232 | 0.232 | 0.242 | 1.037 | 1.040 | 1.040 |

One raw slot still measured 0.874× the original Rust loop and
0.999× checked Rust in the standalone control. The fixed
128-slot refill uses a scalar condition on a validated index and
measured 1.001×. The short-array improvement
does not imply a faster refill or a faster end-to-end query.

## Boolean candidates

With `makoto-counts` enabled, the [recursive host](../../crates/kasumi-query/src/structured.rs)
uses [six Makoto operations](../../crates/kasumi-query/makoto/posting/README.md#boolean-candidates)
through the [inline bindings](../../crates/kasumi-query/src/structured/posting.rs).
Rust retains child evaluation, traversal order, set ownership, pointer
identity, document access and cancellation. The default build uses Rust.

| Decision | Makoto operation | Effect |
| --- | --- | --- |
| Choose union root | `replace` | Adopt the larger child. A tie keeps the current root. |
| Skip empty side | `nonempty` | Walk only a nonempty smaller set. Rust also skips shared roots. |
| Check budget | `over` | Reject strictly above the cap after each union or before building a complement. |
| Complement size | `minus` | Subtract the excluded size with saturation. |
| Choose complement walk | `half` | At or below half, remove excluded IDs from a clone. Otherwise scan the universe. |
| Stop conjunction | `empty` | Stop after the first child that returns no survivors. |

The [posting contracts](../../crates/kasumi-query/makoto/posting/src/posting.spec.mkt)
passed 406 obligations, 167 examples and 67 mutation checks.
The [Lean development](../../verification/lean/Kasumi/GroupBoolean.lean)
covers union membership, budget and cancellation order, complement
size and traversal, and conjunction stopping under assumptions on
the child results. Pointer sharing is also tested in Rust.

### Measurements

Each row changes only the indicated decision. The inline and C
columns each span seven input distributions. The C timings include
the separate call. Kasumi uses inline code for all six decisions.

| Full suite | Inline | C call | Walk | Query |
| --- | ---: | ---: | ---: | ---: |
| Choose union root | 0.999–1.001 | 0.430–0.890 | 1.000–1.012 | 1.000–1.004 |
| Skip empty side | 1.000–1.001 | 0.458–0.572 | 0.999–1.013 | 0.999–1.002 |
| Check budget | 0.999–1.001 | 0.431–0.486 | 0.999–1.012 | 0.998–1.002 |
| Complement size | 1.000–1.001 | 0.430–0.882 | 1.000–1.001 | 0.999–1.001 |
| Choose complement walk | 1.000–1.001 | 0.487–0.860 | 0.999–1.001 | 0.999–1.002 |
| Stop conjunction | 0.999–1.001 | 0.458–0.518 | 1.000–1.005 | 1.000–1.001 |

| Focused repeat | Inline | C call | Walk | Query |
| --- | ---: | ---: | ---: | ---: |
| Choose union root | 1.000–1.001 | 0.431–0.902 | 1.000–1.006 | 1.000–1.002 |
| Skip empty side | 0.999–1.002 | 0.457–0.611 | 1.000–1.008 | 0.999–1.001 |
| Check budget | 1.000 | 0.432–0.619 | 1.000–1.006 | 1.000–1.002 |
| Complement size | 0.999–1.001 | 0.430–0.878 | 1.000–1.005 | 1.000–1.002 |
| Choose complement walk | 0.999–1.000 | 0.491–0.676 | 1.000 | 1.000–1.001 |
| Stop conjunction | 1.000 | 0.457–0.627 | 1.000–1.002 | 1.000–1.002 |

The mixed inline inputs give these per-decision times. The six
standalone ARM64 wrapper pairs each share a machine-code body.

| Decision | Rust CPU ns | Makoto CPU ns | Ratio | Repeat |
| --- | ---: | ---: | ---: | ---: |
| Choose union root | 0.397 | 0.399 | 1.000 | 1.000 |
| Skip empty side | 0.423 | 0.423 | 1.000 | 1.000 |
| Check budget | 0.399 | 0.400 | 1.000 | 1.000 |
| Complement size | 0.396 | 0.396 | 1.000 | 1.001 |
| Choose complement walk | 0.600 | 0.480 | 1.000 | 1.000 |
| Stop conjunction | 0.424 | 0.424 | 1.001 | 1.000 |

Switching all grouped operations together includes other grouped
decisions encountered by the same workloads.

| Workload | Full suite | Focused repeat |
| --- | ---: | ---: |
| Prepared walks | 1.000–1.006 | 1.000–1.002 |
| Resident queries | 0.997–1.002 | 0.998–1.002 |

### Coverage

* The [84 scalar cases](../../crates/kasumi-query/src/structured/posting/kernels/boolean.rs)
  compare 4,096 inputs repeated 32 times. The checks include zero,
  equality, odd half sizes, underflow and the largest unsigned value.
* The [58 prepared cases](../../crates/kasumi-query/src/structured/posting/boolean_walks.rs)
  execute 16 walks per sample over 48 IDs. Unions cover empty and
  growing roots, ties, overlaps, shared roots and independently allocated
  equal sets. The tests verify the owner of each returned ID, exact
  cancellation polls and the order of failure with one less candidate
  available. Complements exclude 0, 23, 24, 25 or 48 IDs. Conjunctions
  test complete walks and stops after the first or second child.
  Separate tests cover an empty disjunction and `Not(All)`.
* The [58 resident cases](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/boolean.rs)
  execute 32 counts per sample over 64 documents. Full pages and counts
  are compared to scans with indexes and learning disabled. The tests
  check which decisions run, zero document reads for indexed counts,
  exact admission and failure one below the cap.

Some child sets need more budget than the final result. For example,
excluding 48 of 64 documents still requires admitting the 48 exclusions.

| Fixture | Exact budget | Matches |
| --- | ---: | ---: |
| Grow | 16 | 16 |
| Keep | 16 | 16 |
| Tie | 32 | 32 |
| Overlap | 32 | 32 |
| Shared | 24 | 24 |
| Empty child | 4 | 4 |
| Small exclusion | 40 | 40 |
| Half excluded | 32 | 32 |
| Large exclusion | 48 | 16 |
| Nested | 48 | 48 |
| Survive | 24 | 16 |
| Halt | 4 | 0 |
| Subset | 24 | 12 |
| Mixed | 24 | 12 |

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
    for part in boolean fresh
    do
        cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
            "bench_makoto_$part" -- --ignored --nocapture --test-threads=1 \
            >"target/$part-$i.log" 2>&1
    done
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --boolean target/boolean-[1-7].log
python3 -B "$summary" --fresh target/fresh-[1-7].log
python3 -B "$summary" --boolean-replay
python3 -B "$summary" --fresh-boolean-replay
python3 -B "$summary" --fresh --clock wall
python3 -B "$summary" --before-boolean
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
python3 -B benchmarks/makoto-port/summarize.py --fresh-masks target/blocks-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --fresh-masks
```

### ARM64 comparison

From the Kasumi root on Apple Silicon, inspect the six aliases and
the slot instructions in `target/boolean-code/compare.s`.

```sh
set -eu
mkdir -p target/boolean-code
cat >target/boolean-code/compare.rs <<'RS'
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
pub fn rust_boolean_swap(total: usize, length: usize) -> bool { total < length }
#[unsafe(no_mangle)]
pub fn makoto_boolean_swap(total: usize, length: usize) -> bool {
    posting::BooleanPolicy::current().swap(total, length)
}
#[unsafe(no_mangle)]
pub fn rust_boolean_walk(other: usize) -> bool { other != 0 }
#[unsafe(no_mangle)]
pub fn makoto_boolean_walk(other: usize) -> bool {
    posting::BooleanPolicy::current().walk(other)
}
#[unsafe(no_mangle)]
pub fn rust_boolean_limit(size: usize, cap: usize) -> bool { size > cap }
#[unsafe(no_mangle)]
pub fn makoto_boolean_limit(size: usize, cap: usize) -> bool {
    posting::BooleanPolicy::current().limit(size, cap)
}
#[unsafe(no_mangle)]
pub fn rust_boolean_minus(universe: usize, excluded: usize) -> usize { universe.saturating_sub(excluded) }
#[unsafe(no_mangle)]
pub fn makoto_boolean_minus(universe: usize, excluded: usize) -> usize {
    posting::BooleanPolicy::current().minus(universe, excluded)
}
#[unsafe(no_mangle)]
pub fn rust_boolean_half(excluded: usize, total: usize) -> bool { excluded <= total / 2 }
#[unsafe(no_mangle)]
pub fn makoto_boolean_half(excluded: usize, total: usize) -> bool {
    posting::BooleanPolicy::current().half(excluded, total)
}
#[unsafe(no_mangle)]
pub fn rust_boolean_stop(next: usize) -> bool { next == 0 }
#[unsafe(no_mangle)]
pub fn makoto_boolean_stop(next: usize) -> bool {
    posting::BooleanPolicy::current().stop(next)
}
RS
cargo build --release --offline --locked -p kasumi-types
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --crate-type lib --emit asm target/boolean-code/compare.rs \
    --extern "kasumi_types=$out/libkasumi_types.rlib" -L "dependency=$out/deps" \
    --cfg 'feature="makoto-counts"' -o target/boolean-code/compare.s
grep -E 'boolean_|_fresh_|uqsub|tbl|ushr' target/boolean-code/compare.s
```
