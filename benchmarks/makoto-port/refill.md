# Posting page refills

These measurements use the [previous compiler and suite](before-probe.txt).
See the [compiler comparison](probe.md#compiler-comparison) for the
checked slot and native ordering results.

At 256 selected postings the second page ends on the last key. At
257 the same slot must save a continuation so the next call returns
posting 257. [Makoto](../../crates/kasumi-query/makoto/posting/src/posting.mkt)
now makes both the capacity and resume decisions on the ordinary and
sparse paths. Rust still traverses the dictionary, compares keys and
holds the borrowed postings. The default build uses Rust and
`makoto-counts` selects the generated inline functions.

Across 13 resident query comparisons, changing one decision measured
0.998–1.001× Rust in the full suite and 0.999–1.001× in the
[focused repeat](refill-replay.txt). Both routes reached the third page.
With all grouped operations switched, the two 257-posting queries
measured 0.999–1.000× in the full suite and 0.999–1.000× in the repeat.

## Results

Each cell spans median paired ratios across the cases in that category.
Ratios divide Rust thread CPU time by Makoto thread CPU time. Above
one favors Makoto. The C column includes a separate call to the exported
function. The walks and queries use inline functions.

**Full suite**

| Decision | Inline | C | Iteration | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Page capacity | 0.874–1.001 | 0.460–0.516 | 1.000–1.003 | 0.999–1.001 |
| Resume after the last key on the page | 0.976–0.980 | 0.447–0.453 | 0.999–1.001 | 0.998–1.000 |

**Focused repeat**

| Decision | Inline | C | Iteration | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Page capacity | 0.871–1.000 | 0.460–0.520 | 0.999–1.001 | 0.999–1.001 |
| Resume after the last key on the page | 0.977–1.027 | 0.447–0.593 | 1.000–1.002 | 1.000–1.001 |

**Capacity and combined workloads**

| Workload | Full suite | Focused repeat |
| --- | ---: | ---: |
| Inline capacity fixed at 128 | 1.001 | 1.000 |
| Inline capacity passed at runtime | 0.874–0.998 | 0.871–0.996 |
| Walks with all grouped operations | 0.999–1.002 | 0.999–1.001 |
| Queries with all grouped operations | 0.997–1.001 | 0.998–1.002 |

The production capacity is fixed. Both implementations compile to the
same ARM64 comparison against slot 127 in isolation. With a variable
capacity Makoto guards the increment on every input, including the
largest possible slot. Rust can rely on the bounded iterator. The extra
comparison is visible in the [generated instructions](#standalone-code-generation).
Only full pages pay for the key comparison and the resume decision.

**Selected full-suite times**

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_full_cycle | 0.49 | 0.49 | 1.001 |
| refill_full_mixed | 0.42 | 0.49 | 0.874 |
| refill_resume_mixed | 0.41 | 0.42 | 0.978 |
| refill_walk_256 | 1,522.16 | 1,519.53 | 1.000 |
| refill_walk_257 | 1,753.91 | 1,750.00 | 1.001 |
| refill_query_grouped_257 | 344,687.50 | 343,531.50 | 1.000 |
| refill_query_sparse_257 | 264,666.50 | 264,760.50 | 0.999 |
| refill_query_sparse_385 | 399,229.25 | 401,323.00 | 0.997 |

Times are thread CPU nanoseconds per operation. Each column is summarized
independently. Results close to one can reflect noise. Compare the
implementations within a row because the ordinary and sparse queries
use different collections and ordering. The tests include path selection
and observation on both sides. Whole-query times give limited resolution
on a check that runs just once per 128 refilled postings.

See [all 65 measurements](README.md#posting-page-refills), the [seven
full runs](before-probe.txt) and the [previous suite](before-refill.txt).

## Inputs and checks

The [24 scalar cases](../../crates/kasumi-query/src/structured/posting/kernels.rs)
compare inline and C functions separately with Rust. Each measured
batch checks 131,072 inputs. The fixed-capacity cycle repeats the
128 slots in order 1,024 times. The other cases repeat 4,096 inputs
32 times. Variable capacity inputs are pairs of zero-based slot and
capacity. M is the largest unsigned 64-bit value.

| Cases | Inputs |
| --- | --- |
| first, near, last, past | (0, 128), (126, 128), (127, 128), (128, 128) |
| one, wide | (0, 1), (M−1, M) |
| mixed capacity | The six pairs above plus (0, 0) and (127, 129) |
| before, at, after | Less, equal or greater than the inclusive last key |
| mixed resume | A deterministic mix of all three orderings |

Out-of-range slots and a key above the last key are defensive controls.
The tests also check both Makoto exports at slot M and every byte tag
for the ordering. Rust's actual bounded loop only supplies valid slots.

The [20 walks](../../crates/kasumi-query/src/structured/posting/refill_walks.rs)
use 8,192 indexed IDs. Each selected posting has two owners. Each timed
batch clones and consumes a prepared ordinary selection 16 times,
observing each posting reference and summing its length. Setup, selection
and checking borrowed references against the dictionary are outside the
timer. Tests check both ordinary and sparse selections, neighboring keys,
the saved endpoints at each boundary and repeated calls after exhaustion.

| Postings | Refilled slots | Key comparisons | New resume keys | Last page |
| ---: | ---: | ---: | ---: | --- |
| 128 | 0 | 0 | 0 | First, full |
| 129 | 1 | 0 | 0 | Second, one posting |
| 255 | 127 | 0 | 0 | Second, partial |
| 256 | 128 | 1 | 0 | Second, full |
| 257 | 129 | 1 | 1 | Third, one posting |
| 383 | 255 | 1 | 1 | Third, partial |
| 384 | 256 | 2 | 1 | Third, full |
| 385 | 257 | 2 | 2 | Fourth, one posting |

The first page is already present and its resume key is excluded from
the counters above. The [Lean proof](../../verification/lean/Kasumi/GroupRefill.lean)
assumes a correct first page and bounds, a stable dictionary and a
consistent ordering for key comparison and range traversal.

The [21 resident query cases](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/refill.rs)
execute two requests per batch. Sparse queries select 129, 255, 256,
257, 384 or 385 postings from 8,191 documents. Ordinary queries select
129 from 2,047 documents or 257 from 4,095. They order by group key,
then descending row count, with a limit equal to the number of groups.

Each key owns two IDs in the same group. Seed IDs decrease as dictionary
keys increase. The tests verify the read sequence, the route and refill
counters, and compare responses against a forced document scan. Reducing
the group budget by one must fail at the last seed and release workspace.

Only reached checks are timed in isolation. Seven walks switch the
capacity check and five switch the resume decision. Eight queries switch
capacity and five switch resume. Each workload also runs once with all
grouped operations switched, including the 128-posting control.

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
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib refill
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_refill -- --ignored --nocapture --test-threads=1 \
        >"target/refill-$i.log" 2>&1
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --refill-replay target/refill-[1-7].log
python3 -B "$summary" --before-probe
python3 -B "$summary" --refill-replay
python3 -B "$summary" --refill-replay --clock wall
python3 -B "$summary" --before-refill
```

### Standalone code generation

These wrappers compile the production [binding](../../crates/kasumi-query/src/structured/posting.rs)
without the test selector. On this ARM64 host the fixed-capacity Rust
and Makoto symbols shared a body with `cmp` and `cset`. For a runtime
capacity the Makoto sequence included `ccmp` for the guarded comparison.
For resume Rust extracted the sign bit of the ordering. Makoto used a
mask and conditional set to test its encoded tag. Inlining into a whole
iterator can change these sequences.

```sh
set -eu
mkdir -p target/refill
cat >target/refill/compare.rs <<'RS'
#[path = "../../crates/kasumi-query/src/structured/posting.rs"]
mod posting;
use posting::Policy;

use std::cmp::Ordering;

#[unsafe(no_mangle)]
pub fn rust_full(slot: usize, capacity: usize) -> bool { slot + 1 == capacity }
#[unsafe(no_mangle)]
pub fn makoto_full(slot: usize, capacity: usize) -> bool {
    Policy::current().full(slot, capacity)
}
#[unsafe(no_mangle)]
pub fn rust_page(slot: usize) -> bool { slot + 1 == 128 }
#[unsafe(no_mangle)]
pub fn makoto_page(slot: usize) -> bool { Policy::current().full(slot, 128) }
#[unsafe(no_mangle)]
pub fn rust_resume(order: Ordering) -> bool { order.is_lt() }
#[unsafe(no_mangle)]
pub fn makoto_resume(order: Ordering) -> bool { Policy::current().resume(order) }
RS
cargo build --release --offline --locked -p kasumi-types
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --crate-type lib --emit asm target/refill/compare.rs \
    --extern "kasumi_types=$out/libkasumi_types.rlib" -L "dependency=$out/deps" \
    --cfg 'feature="makoto-counts"' -o target/refill/compare.s
cat target/refill/compare.s
```
