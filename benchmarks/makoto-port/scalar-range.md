# Fresh slots and scalar ranges

This report records the [previous suite](before-row.txt). Use
`summarize.py --before-row` for its full table. See the
[row count report](row-count.md) for the revised block order and
the current fresh slot results.

[Makoto](../../crates/kasumi-query/makoto/posting/src/posting.mkt) now
makes four decisions in [Kasumi's scalar range walks](../../crates/kasumi-query/src/structured.rs).
The 25 resident query comparisons switching one decision at a time
measured **0.998–1.003× Rust** and 0.997–1.005× in the
[focused repeat](scalar-range-replay.txt). Rust is the default and
`makoto-counts` selects the generated inline code.

Ratios divide Rust thread CPU time by Makoto thread CPU time. Above
one favors Makoto. All ranges span test cases. The [2,296 cases](before-row.txt)
include [all 2,118 prior workloads](before-scalar-range.txt) with their
original batch sizes. The new cases cover 54 fresh slot comparisons,
56 scalar range operations, 36 walks and 32 queries.

## Fresh slot validation

The Makoto inline emitter recognizes the guarded predicate
`index < end && index + 1 == end`. Its new [array entry](../../crates/kasumi-query/makoto/posting/inline.rs)
accepts raw pairs and returns one Boolean per pair in order.
For arrays of eight or more it evaluates
`end.saturating_sub(index) == 1`. The difference is zero for an index
at or beyond the end. Below the end, a difference of one is exactly
the original condition. This includes the largest index with capacity
zero, where a wrapping successor would give the wrong answer.

In the [focused repeat](fresh-replay.txt), mixed 16-pair blocks moved
from 0.766× to 1.000× Rust and 32-pair blocks from
0.658× to 1.000×. Eight-pair and 64-pair blocks reached
0.933× and 0.845×. The two smallest widths
still use scalar checks.

The [harness](../../crates/kasumi-query/src/structured/posting/kernels/fresh.rs)
evaluates the previous and new implementations separately against
Rust. Each uses the same indexed loop, with all increments and checks
inside the timer. A preliminary version using array `map` left a call to
`try_map` in the large release binary. The explicit loop keeps the
comparisons visible to the optimizer. Arrays shorter than eight use the
guarded scalar expression. Results depend on width and host compiler.

**Mixed pairs, CPU nanoseconds per pair and paired ratios**

| Pairs per call | Previous ns | New ns | Rust ns in new test | Previous ratio | New ratio | Repeat, new |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2 | 0.397 | 0.398 | 0.309 | 0.782 | 0.780 | 0.781 |
| 4 | 0.366 | 0.365 | 0.270 | 0.744 | 0.740 | 0.741 |
| 8 | 0.358 | 0.289 | 0.270 | 0.760 | 0.933 | 0.933 |
| 16 | 0.327 | 0.251 | 0.252 | 0.765 | 1.000 | 1.000 |
| 32 | 0.366 | 0.241 | 0.241 | 0.659 | 1.000 | 1.000 |
| 64 | 0.323 | 0.285 | 0.241 | 0.744 | 0.845 | 0.845 |

**Six fixed pairs and the mixed sequence**

| Pairs per call | Previous ratio | New ratio | Repeat, new | Overflow control, new |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 0.760–0.761 | 0.933–0.934 | 0.933 | 1.224 |
| 16 | 0.765–0.766 | 0.999–1.000 | 1.000 | 1.306 |
| 32 | 0.659 | 1.000 | 1.000 | 1.517 |

Each case uses 256 passes over 4,096 pairs. The six fixed inputs are
(0, 128), (126, 128), (127, 128), (128, 128), (0, 1) and (M−1, M),
where M is the largest 64-bit unsigned integer. The mixed case also
includes (0, 0) and (127, 129). As in the [original check](probe.md#compiler-comparison),
Rust tests `index + 1 == end` on those inputs. The overflow control
replaces the first two pairs with (M, 0) and (M, M), and uses Rust's
`checked_add` so the reference handles both correctly.

[Full tables](README.md#fresh-slot-validation) and the [repeat](fresh-replay.txt)
record times per array. The table above divides those times by the
array length. Separate medians of CPU time can differ from the median
of paired ratios.

**Single-pair limit.** A fresh mixed pair measured 0.873× Rust in
the original scalar test. A reused checked slot measured
1.000× and the fixed 128-slot refill measured
1.000×. Kasumi's iterator still checks each
slot as it visits it. It cannot assume future slots are available
before cancellation or exhaustion. The batch timings apply only to
independent pairs. The raw scalar wrapper and a Rust wrapper using
`checked_add` shared the same ARM64 body. The original Rust comparison
assumes the increment fits.

## Range visits and counts

The [checked source](../../crates/kasumi-query/makoto/posting/src/posting.spec.mkt)
distinguishes visited field values from matching IDs. Each value first
polls cancellation. A present visit limit is tested before handing
the posting to the callback. The cardinality callback then adds the
posting length to the row count, increments the value count and checks
the inclusive row limit. Disjoint nonempty scalar postings bound both
counters by the number of documents. The host uses inline sums with a
debug carry check. The total C exports saturate.

**Full suite**

| Decision | Inline | C call | Prepared walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Visit limit | 1.003–1.071 | 0.460–0.461 | 0.992–1.004 | 0.999–1.002 |
| Row addition | 1.000 | 0.442–0.874 | 0.999–1.002 | 0.998–1.003 |
| Value increment | 0.999–1.001 | 0.446–0.449 | 0.999–1.002 | 0.998–1.000 |
| Row limit | 0.999–1.001 | 0.430–0.455 | 1.000–1.002 | 0.998–1.001 |

**Focused repeat**

| Decision | Inline | C call | Prepared walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Visit limit | 0.981–1.071 | 0.460 | 1.000–1.004 | 0.999–1.001 |
| Row addition | 0.999–1.000 | 0.441–0.610 | 0.998–1.001 | 0.999–1.001 |
| Value increment | 0.999–1.001 | 0.446–0.456 | 1.000–1.002 | 0.998–1.001 |
| Row limit | 0.999–1.000 | 0.429–0.608 | 1.000–1.003 | 0.997–1.005 |

| All grouped operations switched | Full suite | Focused repeat |
| --- | ---: | ---: |
| Prepared walks | 1.000–1.004 | 1.000–1.004 |
| Resident queries | 0.999–1.000 | 1.000–1.002 |

**Mixed inputs, single operations**

| Decision | Inline | Focused repeat | C call |
| --- | ---: | ---: | ---: |
| Visit limit | 1.071 | 1.070 | 0.460 |
| Row addition | 1.000 | 0.999 | 0.519 |
| Value increment | 1.001 | 0.999 | 0.446 |
| Row limit | 1.001 | 1.000 | 0.431 |

The C column includes a separate function call against inline Rust.
Walks and queries use inline code. Both sides include common Rust
work and the same test instrumentation. See the [complete tables](README.md#scalar-range-accounting)
for individual CPU times.

### Scalar inputs

Each of the [four operations](../../crates/kasumi-query/src/structured/posting/kernels.rs)
runs inline and through C. Each batch makes 32 passes over 4,096
inputs. The mixed sequence includes the six fixed cases and two more.

| Operation | Six fixed inputs | Additional inputs |
| --- | --- | --- |
| Visit and row limit | (0, 0), (0, 1), (7, 8), (8, 8), (9, 8), (M−1, M) | (1, 0), (M−1, 0) |
| Row addition | (0, 1), (8, 1), (16, 64), (37, 13), (2⁶³, 1), (M−1, 1) | (0, M), (M−127, 127) |
| Value increment | 0, 1, 7, 127, 2⁶³, M−1 | 31, 1023 |

### Prepared walks

The [prepared index](../../crates/kasumi-query/src/structured/posting/range_walks.rs)
contains 512 IDs. Each batch runs 256 walks, or 32 in the long case.
Visit-only callbacks sum IDs without enforcing a row limit. Tests also
cancel at the last poll, exercise empty and uncapped visits and check
callback errors.

| Case | Rows | Values | Cap | Outcome |
| --- | ---: | ---: | ---: | --- |
| capped | 9 | 4 | 4 | Four callbacks |
| capped_over | 9 | 4 | 3 | Fourth visit fails before callback |
| zero | 1 | 1 | 0 | First visit fails |
| one | 1 | 1 | 1 | Exact count |
| exact | 8 | 2 | 8 | Exact count |
| mixed | 11 | 7 | M | Exact count |
| long | 257 | 129 | 257 | Exact count |
| visit_over | 8 | 8 | 7 | Eighth visit fails |
| row_over | 10 | 4 | 7 | Posting three brings the row count to eight |

### Resident queries

The [query fixture](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/range.rs)
has 256 documents. Each batch runs two requests. Six cases group by
the range field, and the candidates case requests rows directly.
Every request is checked against a scan with indexes and learned
bounds disabled. The tight-budget tests reduce the exact cap by one
and require failure before document reads, with no workspace retained.

| Case | Rows | Values | First failure with a tight budget |
| --- | ---: | ---: | --- |
| one | 56 | 1 | Row count |
| unique | 128 | 128 | Visit |
| dense | 64 | 16 | Row count |
| mixed | 123 | 20 | Row count |
| head | 16 | 16 | Visit |
| tail | 64 | 3 | Row count |
| candidates | 32 | 32 | Visit |

An empty range and a filtered subset are untimed controls. The subset
visits 128 keys after selecting 32 IDs by equality and returns 16 IDs.
Only surviving IDs count against its budget.

The [range proof](../../verification/lean/Kasumi/GroupRange.lean) covers
the charge order and no-carry conditions under the scalar posting
assumptions. The [refill proof](../../verification/lean/Kasumi/GroupRefill.lean)
also checks both batch cases. The generated machine code and the
surrounding server remain outside the source proofs.

## Reproduce

The release tests check results first, warm up on four pairs and
alternate order for 30 measured pairs. Each reported ratio is the
median of seven per-process median paired ratios. The full suite ran
up to three single-threaded test processes concurrently. Focused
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
    for part in range fresh
    do
        cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
            "bench_makoto_$part" -- --ignored --nocapture --test-threads=1 \
            >"target/$part-$i.log" 2>&1
    done
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --scalar-range target/range-[1-7].log
python3 -B "$summary" --fresh target/fresh-[1-7].log
python3 -B "$summary" --scalar-range-replay
python3 -B "$summary" --fresh-replay
python3 -B "$summary" --fresh --clock wall
python3 -B "$summary" --before-scalar-range
```

### ARM64 comparison

The standalone comparison below shows the bounded visit as one
comparison without the extra increment. Row addition, value increment
and the row limit share instruction bodies with Rust. For fresh pairs,
inspect the 16-pair body for vector unsigned saturating subtraction
(`uqsub.2d`). The actual timed function also contained eight such
instructions for 16 pairs and sixteen for 32 pairs. At width eight
the measured loop used three vector subtractions and two scalar ones.
At width 64 it used 32 vector subtractions. Vectorizing all pairs alone
does not guarantee equal throughput. Inlining and register allocation
vary with the caller.

```sh
set -eu
mkdir -p target/slot-code
cat >target/slot-code/compare.rs <<'RS'
#[path = "../../crates/kasumi-query/src/structured/posting.rs"]
mod posting;
use posting::Policy;

use std::cmp::Ordering;
mod inline {
    #![allow(dead_code)]
    include!("../../crates/kasumi-query/makoto/posting/inline.rs");
}
use inline::slot_makoto_6kasumi_7posting_full::Slot;

#[unsafe(no_mangle)]
pub fn rust_full(slot: usize, capacity: usize) -> bool { slot + 1 == capacity }
#[unsafe(no_mangle)]
pub fn makoto_full(slot: usize, capacity: usize) -> bool {
    Policy::current().full(slot, capacity)
}
#[unsafe(no_mangle)]
pub fn rust_validated(slot: usize, capacity: usize) -> bool {
    slot.checked_add(1) == Some(capacity)
}
#[unsafe(no_mangle)]
pub fn rust_page(slot: usize) -> bool { slot + 1 == 128 }
#[unsafe(no_mangle)]
pub fn makoto_page(slot: usize) -> bool { Policy::current().full(slot, 128) }
#[unsafe(no_mangle)]
pub fn rust_resume(order: Ordering) -> bool { order.is_lt() }
#[unsafe(no_mangle)]
pub fn makoto_resume(order: Ordering) -> bool { Policy::current().resume(order) }
#[unsafe(no_mangle)]
pub fn makoto_checked(slot: Slot, capacity: u64) -> bool { slot.precedes(capacity) }
#[unsafe(no_mangle)]
pub fn rust_checked(slot: Slot, capacity: u64) -> bool { slot.index() + 1 == capacity }
#[unsafe(no_mangle)]
pub fn makoto_nonempty(matches: usize) -> bool { Policy::current().nonempty(matches) }
#[unsafe(no_mangle)]
pub fn rust_nonempty(matches: usize) -> bool { matches != 0 }
#[unsafe(no_mangle)]
pub fn makoto_size(other: usize, matches: usize) -> bool {
    Policy::current().smaller(other, matches)
}
#[unsafe(no_mangle)]
pub fn rust_size(other: usize, matches: usize) -> bool { other <= matches }
#[unsafe(no_mangle)]
pub fn makoto_visit(n: usize, cap: usize) -> bool { Policy::current().visit(n, cap) }
#[unsafe(no_mangle)]
pub fn rust_visit(n: usize, cap: usize) -> bool { n + 1 <= cap }
#[unsafe(no_mangle)]
pub fn rust_bounded_visit(n: usize, cap: usize) -> bool { n < cap }
#[unsafe(no_mangle)]
pub fn makoto_rows(n: usize, len: usize) -> usize { Policy::current().rows(n, len) }
#[unsafe(no_mangle)]
pub fn rust_rows(n: usize, len: usize) -> usize { n + len }
#[unsafe(no_mangle)]
pub fn makoto_values(n: usize) -> usize { Policy::current().values(n) }
#[unsafe(no_mangle)]
pub fn rust_values(n: usize) -> usize { n + 1 }
#[unsafe(no_mangle)]
pub fn makoto_over(n: usize, cap: usize) -> bool { Policy::current().over(n, cap) }
#[unsafe(no_mangle)]
pub fn rust_over(n: usize, cap: usize) -> bool { n > cap }
#[unsafe(no_mangle)]
pub fn makoto_fresh(pairs: [(u64, u64); 16]) -> [bool; 16] {
    Slot::check(pairs)
}
#[unsafe(no_mangle)]
pub fn rust_fresh(pairs: [(u64, u64); 16]) -> [bool; 16] {
    let mut results = [false;16];
    for (j,(i,end)) in pairs.into_iter().enumerate() { results[j] = i + 1 == end; }
    results
}
#[unsafe(no_mangle)]
pub fn previous_fresh(pairs: [(u64, u64); 16]) -> [bool; 16] {
    let mut results = [false;16];
    for (j,(i,end)) in pairs.into_iter().enumerate() { results[j] = Policy::current().full(i as usize, end as usize); }
    results
}
RS
cargo build --release --offline --locked -p kasumi-types
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --crate-type lib --emit asm target/slot-code/compare.rs \
    --extern "kasumi_types=$out/libkasumi_types.rlib" -L "dependency=$out/deps" \
    --cfg 'feature="makoto-counts"' -o target/slot-code/compare.s
cat target/slot-code/compare.s
```
