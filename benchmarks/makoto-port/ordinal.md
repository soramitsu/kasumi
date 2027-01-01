# Deferred string ordinals and the rank cutoff

**Complete grouped queries measured 1.000× Rust** when switching
one component at a time. [Seven focused repeats](ordinal-replay.txt)
gave 0.999–1.001×. These results are consistent with parity on this
shared Apple M2 Ultra.

| Component | Full suite | Focused repeat |
| --- | ---: | ---: |
| Nonempty count | 0.999–1.000 | 1.000–1.002 |
| Total position increment | 0.999–1.000 | 1.000–1.001 |
| Valid slot increment | 1.000–1.001 | 1.000–1.001 |
| Rank cutoff | 0.999–1.001 | 0.999–1.000 |
| Nonempty count via C | 0.458–0.824 | 0.456–0.458 |
| Total position increment via C | 0.456–0.457 | 0.457–0.458 |
| Rank cutoff via C | 0.430–0.579 | 0.431–0.438 |
| Collect ordinals | 0.999–1.021 | 1.000–1.064 |
| Selection, collection only | 1.000–1.001 | 0.999–1.003 |
| Selection, cutoff only | 1.000–1.003 | 1.000–1.006 |
| Selection, all grouped operations | 1.000–1.001 | 1.000 |
| Queries, collection only | 1.000 | 1.000 |
| Queries, cutoff only | 1.000 | 0.999–1.001 |
| Queries, all grouped operations | 0.999–1.000 | 0.999–1.001 |

Each cell shows the range of median paired Rust / Makoto thread CPU
time ratios across workloads. Above one favors Makoto. The [80 individual
results](README.md#deferred-string-ordinals) include CPU nanoseconds per
operation in the current build. The [original suite](before-runpage.txt)
covers 1,548 cases, including
[1,468 from the preceding milestone](before-ordinal.txt).

## What the comparisons isolate

The [Makoto functions](../../crates/kasumi-query/makoto/ordinal/src/ordinal.mkt)
decide whether a string still has hits, advance the output position and
test `limit < used`. For each positive count, the collector writes the
original string index into a 64-byte buffer. The [Rust caller](../../crates/kasumi-query/src/group_counts/runs/ordinal.rs)
passes only dictionary strings after earlier groups have received their
pending counts. Cleared entries, missing fields and nulls cannot enter
the list. Returning the prefix before the pivot retains the same winners
and visit order as the earlier Rust loop.

* **Individual operations** repeat 4,096 values 32 times. Both the
  inline and C exports accept the entire unsigned input range. The
  valid slot benchmark starts with a position below 64. The collection
  measurement includes the check and the actual array write. The C
  timings include an external call. Kasumi uses the inline entries.
* **Collection** returns the scratch array and its populated length
  for 256 dictionaries repeated 16 times. The cases cover an empty
  dictionary, all zeros, four sparse hits, eight cleared sample slots,
  alternating hits, equal maximum counts, varied positive counts and a
  pseudorandom mix with about half the entries zero.
* **Winner selection** repeats 256 dictionaries four times. With 32
  positive entries it tests limits 31, 32 and 33. At equality all
  entries stay in dictionary order. Equal maximum counts exercise
  both tie directions. [The tests](../../crates/kasumi-query/src/group_counts/runs/ordinal/selection.rs)
  compare the exact visitation sequence with the previous implementation
  and the winner set with an independent full sort for widths 0 through 64.
* **Complete queries** select 256 of 4,096 indexed resident documents,
  four requests per batch. A fixed limit of five covers zero, four,
  five and six deferred strings. The eight seeds include missing and
  null groups and two strings, all of which recur after sampling.
  Two further cases use all 64 strings with four hits each, four
  already sampled keys and 60 deferred strings. [The fixtures](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/ordinal.rs)
  check the actual cutoff, compare with a document scan, exercise a
  group budget one short and check workspace release on cancellation.

Collection-only comparisons switch both the count test and valid slot
increment. Cutoff-only comparisons switch the strict inequality.
Switching all grouped operations also changes the priority calculation
and, in queries, upstream grouped-count decisions. Rust retains the
scratch buffer, selection routine and group admission. The [Lean proof](../../verification/lean/Kasumi/GroupOrdinal.lean)
establishes the ordered list, bounds and cutoff. It assumes the host
partitions the list by priority without losing or duplicating entries.

## Interpreting the mixed case

The mixed collection ratio was 1.021 in the full suite,
with individual runs spanning 0.926–1.193. The focused repeat
gave 1.064. In the measured binary both timing functions
call the **same** `Output::collected` routine. They pass different
selector values in `w2`, which the routine never reads. The loop skips
zeros, checks the output index once per hit, stores one byte and
increments the index. The difference between timings cannot be
attributed to a different collection algorithm. Standalone compilation
also produced identical instructions for each scalar pair.

## Reproduce

The [harness](../../crates/kasumi-query/src/paired_bench.rs) checks both
results, warms up on four pairs and alternates the order for 30 measured
pairs. The [full suite](README.md#reproduce) ran up to three processes
at once. The focused repeat used seven sequential invocations of the
same single-threaded release executable. Both ran on a shared macOS
27.3 host with rustc 1.97.1 and LLVM 22.1.6. Wall time includes
scheduling delays. The measurements exclude storage and network I/O.

Run from the Kasumi root.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
mkdir -p target
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib ordinal
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_ordinal -- --ignored --nocapture --test-threads=1 \
        >"target/ordinal-$i.log" 2>&1
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --ordinal target/ordinal-[1-7].log
python3 -B "$summary" --before-runpage | grep '^| ordinal_'
python3 -B "$summary" --ordinal
python3 -B "$summary" --ordinal-replay
python3 -B "$summary" --ordinal-replay --clock wall
python3 -B "$summary" --before-ordinal
```

On macOS, inspect the timing functions and their shared target in
that build. Inlining and symbol names can vary by toolchain.

```sh
set -eu
bin=$(sed -nE 's#^ +Running unittests src/lib.rs \((.*)\)$#\1#p' target/ordinal-1.log | tail -1)
symbols=$(nm "$bin" | awk '/paired_bench4time.*bench_makoto_ordinal_collect|ordinal.*selection.*Output9collected$/ {print $3}' | paste -sd, -)
test -n "$symbols"
xcrun llvm-objdump --disassemble-symbols="$symbols" --no-show-raw-insn "$bin"
```

To compare the standalone Rust loop with the production collection code,
extract the helpers from the binding and include the generated module.

```sh
set -eu
mkdir -p target/ordinal
file=target/ordinal/compare.rs
cat > "$file" <<'RS'
#![allow(dead_code)]
const MAX_STRINGS: usize = 64;
mod inline {
    include!("../../crates/kasumi-query/makoto/ordinal/inline.rs");
}
#[inline]
RS
sed -n '/^fn nonempty(/,/^    used$/p' \
    crates/kasumi-query/src/group_counts/runs/ordinal.rs >> "$file"
cat >> "$file" <<'RS'
}

#[unsafe(no_mangle)]
pub fn rust_collect(counts: &[u64], out: &mut [u8; 64]) -> usize {
    let mut used = 0;
    for (i, &count) in counts.iter().enumerate() {
        if count > 0 {
            out[used] = i as u8;
            used += 1;
        }
    }
    used
}
#[unsafe(no_mangle)]
pub fn makoto_collect(counts: &[u64], out: &mut [u8; 64]) -> usize {
    collect(counts, out, false)
}
#[unsafe(no_mangle)]
pub fn rust_split(limit: usize, used: usize) -> bool { limit < used }
#[unsafe(no_mangle)]
pub fn makoto_split(limit: usize, used: usize) -> bool {
    partition(limit, used, false)
}
#[unsafe(no_mangle)]
pub fn rust_hit(count: u64) -> bool { count > 0 }
#[unsafe(no_mangle)]
pub fn makoto_hit(count: u64) -> bool { nonempty(count, false) }
#[unsafe(no_mangle)]
pub fn rust_next(n: u64) -> u64 { if n < 64 { n + 1 } else { n } }
#[unsafe(no_mangle)]
pub fn makoto_next(n: u64) -> u64 { inline::makoto_6kasumi_7ordinal_advance(n) }
RS
rustc --edition 2024 -O --crate-type lib --emit asm "$file" \
    --cfg 'feature="makoto-counts"' -o target/ordinal/compare.s
cat target/ordinal/compare.s
```
