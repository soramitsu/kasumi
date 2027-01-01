# Checked slots, native ordering and range intersections

Makoto now emits a checked slot that can be compared with different
capacities, and a Rust `Ordering` entry for a comparison on an ordering
tag. Both operations compile to the same standalone ARM64 instructions
as Rust. Validating a new slot on every call still requires an extra
comparison when capacity is unknown at compile time.

Kasumi also uses two [Makoto predicates](../../crates/kasumi-query/makoto/posting/src/posting.mkt)
in [`Structured::intersect_range_posting`](../../crates/kasumi-query/src/structured.rs).
The 15 whole-query comparisons that switch one predicate measured
0.999–1.003× Rust in the full suite and 0.999–1.003× in the
[focused repeat](probe-replay.txt). Rust remains the default. The
`makoto-counts` feature selects inline Makoto.

## Compiler comparison

Each number is the median paired ratio of Rust thread CPU time to
Makoto thread CPU time over seven runs. Above one favors Makoto.
Ranges span different cases. Small differences can reflect measurement
noise on this shared host.

| Workload | Previous exports | New exports | New exports in full suite |
| --- | ---: | ---: | ---: |
| Variable capacity, checked slot reused | 0.866–0.877 | 1.000–1.001 | 1.000 |
| Variable capacity, raw pair | 0.872–0.994 | 0.870–1.021 | 0.863–0.980 |
| Fixed capacity of 128 | 1.000 | 1.000 | 1.001 |
| Resume from an ordering | 0.971–1.002 | 1.000–1.001 | 1.000 |
| Complete posting iteration | 0.998–1.002 | 1.000–1.001 | 0.998–1.002 |
| Resident queries | 0.997–1.002 | 0.999–1.001 | 0.999–1.001 |

The [control](refill-control.txt) and [current](refill-current.txt)
builds use the same test sources, release settings, Makoto source
and C exports. The [control patch](refill-control.patch) selects the
original byte-based checks. For checked inputs it passes the stored
index to the original total function. The current code calls
`slot.precedes(end)` and tests the native ordering. The builds alternate
first position across seven rounds. The [earlier report](refill.md)
predates the seven slot-reuse comparisons.

**Matched times with previous exports**

| Case | Rust CPU ns | Makoto CPU ns | Rust / Makoto |
| --- | ---: | ---: | ---: |
| `refill_full_mixed` | 0.425 | 0.526 | 0.873 |
| `refill_slot_mixed` | 0.426 | 0.497 | 0.871 |
| `refill_full_cycle` | 1.006 | 1.061 | 1.000 |
| `refill_resume_mixed` | 0.416 | 0.423 | 0.981 |

**Matched times with new exports**

| Case | Rust CPU ns | Makoto CPU ns | Rust / Makoto |
| --- | ---: | ---: | ---: |
| `refill_full_mixed` | 0.424 | 0.585 | 0.875 |
| `refill_slot_mixed` | 0.426 | 0.426 | 1.000 |
| `refill_full_cycle` | 0.493 | 0.492 | 1.000 |
| `refill_resume_mixed` | 0.414 | 0.415 | 1.001 |

On the mixed sequence, reusing a checked slot moved the ratio from
0.871× to 1.000×. Checking a fresh pair each time still measured
0.875×. Resume moved from 0.981× to 1.001×. The CPU columns
use separate medians, so dividing those columns can give a different
answer from the median of the paired ratios.

The [scalar harness](../../crates/kasumi-query/src/structured/posting/kernels.rs)
keeps the original full-width pairs. It measures the same six fixed
pairs and mixed sequence again with a validated slot. Construction
rejects only the largest unsigned slot, which has no representable
successor. The checked type stores the original index. The increment
and comparison stay inside the timed call on both sides.

The raw-pair cases include validation every time. A zero capacity and
a slot outside the page both return false. The original Rust expression
assumes the slot can be incremented. The tests use a wider oracle at
the largest slot, including capacity zero. The actual refill loop has
a fixed-size page and bounds each slot before using it. The compiler
eliminates the slot check in that context.

The resume entry accepts less, equal or greater directly. The ordinary
byte interface still works for all 256 tag values. Only a full refill
compares the last key. The full suite includes each of the original
[20 walks and 21 queries](README.md#posting-page-refills) through the
third and fourth pages. The [Lean proof](../../verification/lean/Kasumi/GroupRefill.lean)
checks the generated operations and iterator under the stated
dictionary assumptions.

## Range intersections

A scalar range paired with equality, array membership or a missing-field
test can avoid constructing the entire candidate set. Kasumi first
charges all range matches against the candidate cap. For an empty range
it returns an empty set without converting the second key. A missing
posting also produces an empty set. A second posting no larger than
the range takes priority and triggers fallback. For a larger posting
the existing cost model can still choose a merge. Otherwise Kasumi
tests membership and keeps the original range owners.

**Full suite**

| Decision | Inline | C | Intersection | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Nonempty range | 1.000–1.001 | 0.456–0.490 | 0.999–1.010 | 0.999–1.003 |
| Second posting size | 0.999–1.001 | 0.430–0.433 | 1.001–1.004 | 0.999–1.001 |

**Focused repeat**

| Decision | Inline | C | Intersection | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Nonempty range | 0.999–1.001 | 0.456–0.463 | 1.000–1.011 | 0.999–1.001 |
| Second posting size | 0.999–1.001 | 0.430–0.589 | 1.000–1.004 | 0.999–1.003 |

| Combined workload | Full suite | Focused repeat |
| --- | ---: | ---: |
| Intersections with all grouped operations | 1.000–1.008 | 1.000–1.009 |
| Queries with all grouped operations | 0.998–1.001 | 0.998–1.002 |

The C column measures a separate function call against inline Rust.
The intersections and queries use inline code. Times include shared
Rust work and test instrumentation on both paths. See [all 82 cases](README.md#range-and-posting-intersections),
the [seven complete runs](before-scalar-range.txt) and the [original suite](before-probe.txt).

### Scalar inputs

The 28 comparisons include the inline and C versions of each predicate.
Each batch makes 32 passes over 4,096 inputs. M is the largest 64-bit
unsigned integer. Pairs give the second posting length and the first
range cardinality.

| Check | Six inputs | Extra inputs in the mixed case |
| --- | --- | --- |
| Nonempty | 0, 1, 2, 8, 16, M | 0, 0 |
| Second size | (7, 8), (8, 8), (9, 8), (39, 8), (40, 8), (M, M) | (M, M−1), (0, 0) |

### Prepared intersections

The [31 walks](../../crates/kasumi-query/src/structured/posting/probe_walks.rs)
use 64 IDs. Nonempty ranges cover eight IDs at two keys. The second
index allocates its ID strings independently. The tests check the
addresses of the surviving IDs, cancellation on the last key and ID,
and failure before second-key conversion on an insufficient budget.
Each timed batch performs 128 intersections.

| Case | Second posting length | Expected behavior |
| --- | ---: | --- |
| empty, absent | 40, 0 | Return empty before the size check |
| shorter, tie | 7, 8 | Fall back before comparing costs |
| larger, merge | 9, 39 | A merge costs less |
| boundary | 40 | Costs tie at 48 and direct probes keep four owners |
| hit, miss | 41 | Keep all eight or none |
| contains, missing | 40 | Keep four, including with duplicate array values or nulls outside the missing set |

All eleven cases switch the nonempty check and all grouped operations
separately. Nine reach the size comparison.

### Resident queries

The [23 query cases](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/probe.rs)
use 512 documents and two requests per batch. Grouping by a unique
bucket exposes every surviving ID. A separate fixture strips indexes
and disables learned bounds to scan both conditions. The tests verify
the selected branch and check that a one-row candidate deficit fails
before either guard. A strictly smaller or absent posting runs first
in the planner, so those queries are untimed controls.

| Case | Range IDs | Second posting | Survivors | Stage |
| --- | ---: | ---: | ---: | --- |
| empty | 0 | 16 | 0 | Empty range |
| tie | 16 | 16 | 8 | Size fallback |
| merge | 16 | 95 | 8 | Merge costs 111 against 112 for probes |
| probe | 16 | 96 | 8 | Costs tie at 112 |
| all, miss | 16 | 96 | 16, 0 | Direct probes |
| contains | 32 | 256 | 16 | Array membership |
| missing | 32 | 305 | 16 | Absent field |

Eight cases switch the nonempty check and all grouped operations
separately. Seven reach the size comparison. The
[Lean proof](../../verification/lean/Kasumi/GroupProbe.lean) checks the
charge, fallback, cancellation and direct result given consistent
lookup observations, stable postings and the existing merge decision.

## Reproduce

Each comparison checks both results and warms up on four pairs.
The harness alternates order for 30 measured pairs, then takes the
median paired ratio. Each case reports the median over seven runs.
The [full suite](README.md#reproduce) ran up to three single-threaded
processes at once. The focused repeat used sequential invocations
of the same executable. The shared machine was an Apple M2 Ultra
with macOS 27.3, rustc 1.97.1 and LLVM 22.1.6. These measurements
exclude storage and network I/O.

Run from the Kasumi root.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
mkdir -p target
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib probe
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_probe -- --ignored --nocapture --test-threads=1 \
        >"target/probe-$i.log" 2>&1
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --probe target/probe-[1-7].log
python3 -B "$summary" --probe
python3 -B "$summary" --probe-replay
python3 -B "$summary" --probe-replay --clock wall
python3 -B "$summary" --before-probe
```

### Matched compiler runs

Run after setting the release variables above. Use a disposable
workspace for the control. The patch changes the chosen compiler
exports while keeping the measured workloads fixed.

```sh
set -eu
root=$PWD
work=$(mktemp -d)
cp -R crates Cargo.lock Cargo.toml "$work/"
ln -s "$root/vendor" "$work/vendor"
(cd "$work" && git apply "$root/benchmarks/makoto-port/refill-control.patch")
for i in 1 2 3 4 5 6 7
do
    if [ $((i % 2)) = 1 ]; then pair="control current"; else pair="current control"; fi
    for tag in $pair
    do
        dir=$root
        if [ "$tag" = control ]; then dir=$work; fi
        (cd "$dir" && cargo test --release --locked --offline -p kasumi-query \
            --features "$features" --lib bench_makoto_refill -- \
            --ignored --nocapture --test-threads=1) >"target/refill-$tag-$i.log" 2>&1
    done
done
python3 -B "$summary" --refill-compiler control target/refill-control-[1-7].log
python3 -B "$summary" --refill-compiler current target/refill-current-[1-7].log
```

### Standalone code generation

The following wrappers omit the test selector. On the measured ARM64
host each Rust and Makoto pair shared a body for the checked slot,
the fixed page, the native ordering and both intersection checks.
The raw Makoto pair shared a body with Rust's checked addition in
`rust_validated`. Both keep an overflow guard. The timed Rust baseline
uses `slot + 1 == capacity` and omits that guard. Inlining into the
iterator can change these sequences.

```sh
set -eu
mkdir -p target/probe
cat >target/probe/compare.rs <<'RS'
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
RS
cargo build --release --offline --locked -p kasumi-types
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --crate-type lib --emit asm target/probe/compare.rs \
    --extern "kasumi_types=$out/libkasumi_types.rlib" -L "dependency=$out/deps" \
    --cfg 'feature="makoto-counts"' -o target/probe/compare.s
cat target/probe/compare.s
```
