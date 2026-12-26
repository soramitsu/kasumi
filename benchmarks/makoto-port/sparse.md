# Sparse range eligibility

The [four Makoto functions](../../crates/kasumi-query/makoto/sparse/src/sparse.mkt)
in [`Structured::sparse_run_postings`](../../crates/kasumi-query/src/structured.rs)
compiled to the same standalone ARM64 instructions as Rust. In the
resident executor, switching one decision at a time gave 0.997–1.003×
Rust across 26 comparisons. The [focused repeat](sparse-replay.txt)
gave 0.997–1.003×. The default build uses Rust. The `makoto-counts`
feature uses the inline bindings.

## Results

Each cell shows the range of case medians for the named component. Each
case has seven runs. Ratios divide Rust thread CPU time by Makoto thread
CPU time. Above one favors Makoto. The C column compares separately
compiled exports with inline Rust. It includes call overhead.

**Full suite**

| Component | Inline | C | Posting walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Rounded one-eighth cutoff | 1.000 | 0.435–0.530 | 0.999–1.005 | 0.997–1.001 |
| Single posting | 0.999–1.000 | 0.505–0.507 | 0.994–1.000 | 1.000–1.003 |
| Cumulative row count | 0.999–1.000 | 0.323–0.681 | 0.998–1.002 | 0.999–1.002 |
| Final density | 0.999–1.001 | 0.487–0.495 | 0.998–1.003 | 0.999–1.001 |

**Focused repeat**

| Component | Inline | C | Posting walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Rounded one-eighth cutoff | 1.000 | 0.435–0.563 | 0.997–1.002 | 0.997–1.002 |
| Single posting | 0.999–1.000 | 0.505–0.861 | 0.994–1.000 | 1.000–1.001 |
| Cumulative row count | 1.000 | 0.324–0.680 | 0.999–1.003 | 0.998–1.001 |
| Final density | 1.000–1.001 | 0.490–0.954 | 1.000–1.003 | 1.000–1.003 |

**Combined operations**

| Workload | Full suite | Focused repeat |
| --- | ---: | ---: |
| Posting walks with all four decisions | 0.996–1.004 | 0.997–1.002 |
| Queries with all grouped operations | 0.996–1.002 | 0.997–1.002 |

See [all 126 comparisons with timings](README.md#sparse-range-eligibility),
the [original full run data](before-posting.txt) and the [previous suite](before-sparse.txt).
The ranges above describe different inputs. The lowest isolated walk
median came from a single posting of eight rows in a collection of 64.
It measured 0.994 in the full suite and 0.998 in the focused repeat.
Individual runs ranged from 0.990 to 1.005 and from 0.988 to 1.009,
respectively. These results are consistent with similar performance
on this shared host. Calls through C were slower across all 24 scalar
cases, so the inline results best describe the integration.

## Inputs and checks

[Scalar tests](../../crates/kasumi-query/src/structured/sparse/kernels.rs)
exercise 24 cases inline and the same 24 through C. Each batch visits
4,096 inputs 32 times. The mixed cases draw from eight prepared inputs.
Untimed checks use wider arithmetic to test the strict inequality
`8 × rows < universe` and the inclusive density test `2 × values ≤ rows`
near the unsigned limit.

[Posting walks](../../crates/kasumi-query/src/structured/sparse/walks.rs)
start with prepared indexes. The 41 cases include the range seek,
workspace reservation, cancellation checks, candidate cap and page
construction. The harness checks the returned posting addresses and
drains any tail outside the timed loop. Each batch runs 256 walks or
16 for the 129-posting cases.

| Walks | Collection size | Matches | Postings | Expected outcome |
| --- | ---: | ---: | ---: | --- |
| one, pair | 64 | 1, 2 | 1 | Decline one row and accept two |
| single_edge, single_round | 64, 65 | 8 | 1 | Decline equality and accept after rounding |
| thin, even, odd | 64 | 5, 6, 7 | 3 | Decline five and accept six or seven |
| edge, round | 64, 65 | 8 | 4 | Stop on the fourth posting or admit all four |
| early | 64 | 10 | 5 | Stop after four postings and eight rows |
| refill, late | 2,065, 2,064 | 258 | 129 | Return a page and tail or stop at the last posting |

[Resident queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/sparse.rs)
run twice per batch on 4,097 indexed documents grouped by up to 64
strings. The 37 cases include both successful direct counts and ordinary
candidate fallback. Each comparison actually reaches the named decision.
The cutoff is 513, so a selection of 512 matches still qualifies if it
passes the average length test.

| Queries | Matches | Postings | Expected outcome |
| --- | ---: | ---: | --- |
| one, two | 1, 2 | 1 | Decline one and accept two |
| rounded, exact | 512, 513 | 1 | Accept 512 and decline 513 |
| pair, thin | 64, 63 | 32 | Accept two per value and decline one row short |
| paged | 258 | 129 | Accept and resume after the first page |
| below, edge, above | 512, 513, 514 | 32 | Accept only 512 |
| early | 640 | 40 | Stop after 33 postings and 528 rows |

Untimed queries compare the response with a forced scan and verify
the actual admission decision. Cancellation takes precedence over
the cap, which takes precedence over fallback on each visited posting.
An early decline still has to respect the cap for the complete range.
The tests check cancellation during the paged query, no document reads
on those errors and release of workspace. The [Lean model](../../verification/lean/Kasumi/GroupSparse.lean)
assumes successful range setup and nonempty disjoint postings in
dictionary order. Rust owns traversal, allocation and cancellation.

## Reproduce

Each case checks both results, warms up on four pairs and alternates
execution order for 30 measured pairs. The [full suite](README.md#reproduce)
used up to three concurrent single-threaded processes. The focused
repeat used seven sequential invocations of the same release executable.
These runs used a shared Apple M2 Ultra with macOS 27.3, rustc 1.97.1
and LLVM 22.1.6. The measurements exclude storage and network I/O.

Run from the Kasumi root.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
mkdir -p target
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib sparse
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_sparse -- --ignored --nocapture --test-threads=1 \
        >"target/sparse-$i.log" 2>&1
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --sparse target/sparse-[1-7].log
python3 -B "$summary" --sparse
python3 -B "$summary" --sparse-replay
python3 -B "$summary" --sparse-replay --clock wall
python3 -B "$summary" --before-posting
python3 -B "$summary" --before-sparse
```

To inspect the standalone decisions with the test selector removed,
compile the generated scalar helpers directly. For each pair this ARM64
build emitted one body with both names. This check does not cover
code layout in the complete planner.

```sh
set -eu
mkdir -p target/sparse
cat >target/sparse/compare.rs <<'RS'
#[allow(dead_code)]
mod inline {
    include!("../../crates/kasumi-query/makoto/sparse/inline.rs");
}
use inline::*;

#[unsafe(no_mangle)]
pub fn rust_cutoff(n: usize) -> usize { n.div_ceil(8) }
#[unsafe(no_mangle)]
pub fn makoto_cutoff(n: usize) -> usize { makoto_6kasumi_6sparse_cutoff(n as u64) as usize }
#[unsafe(no_mangle)]
pub fn rust_single(n: usize, limit: usize) -> bool { n >= 2 && n < limit }
#[unsafe(no_mangle)]
pub fn makoto_single(n: usize, limit: usize) -> bool { makoto_6kasumi_6sparse_single(n as u64, limit as u64) == 1 }
#[unsafe(no_mangle)]
pub fn rust_below(n: usize, limit: usize) -> bool { n < limit }
#[unsafe(no_mangle)]
pub fn makoto_below(n: usize, limit: usize) -> bool { predicate_makoto_6kasumi_6sparse_below(n as u64, limit as u64) }
#[unsafe(no_mangle)]
pub fn rust_multiple(v: usize, n: usize) -> bool { v != 0 && v <= n / 2 }
#[unsafe(no_mangle)]
pub fn makoto_multiple(v: usize, n: usize) -> bool { makoto_6kasumi_6sparse_multiple(v as u64, n as u64) == 1 }
RS
rustc --edition 2024 -O --crate-type lib --emit asm target/sparse/compare.rs \
    --cfg 'feature="makoto-counts"' -o target/sparse/compare.s
cat target/sparse/compare.s
```
