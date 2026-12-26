# Ordered ID pages

The two inline Makoto comparisons in
[`OrderedRunIds::from_page`](../../crates/kasumi-query/src/group_counts/runs.rs)
matched Rust on this host. The compiler merged each standalone comparison
with its Rust equivalent. Across six resident queries the paired ratios
were 0.999–1.000 for the workspace check alone and 0.999–1.001 for the
sort cutoff alone. The timings show no consistent advantage for either
implementation. Separate calls through C cost more than inline Rust.
The `makoto-counts` feature uses the inline versions. Rust is the default.

## Paired measurements

Ratios divide Rust thread CPU time by Makoto thread CPU time. Above one
favors Makoto. Each range spans the median ratios for the cases in one
row, with seven runs per case. These ranges describe different inputs.
Run-to-run variation can be much larger. For example, the exact-fit
charge calculation ranged from 0.584–1.711 across the full runs,
with a median of 0.999.

| Component | Full suite | Focused repeat |
| --- | ---: | ---: |
| Prepaid allowance | 0.999–1.000 | 0.999–1.001 |
| Sort cutoff | 0.999–1.000 | 1.000–1.001 |
| Prepaid allowance via C | 0.430–0.580 | 0.430–0.610 |
| Sort cutoff via C | 0.457–0.494 | 0.457–0.458 |
| Byte charge and admission | 0.998–1.000 | 0.999–1.001 |
| Build, allowance only | 1.000–1.001 | 0.999–1.000 |
| Build, cutoff only | 0.999–1.000 | 0.999–1.001 |
| Build, both decisions | 0.999–1.002 | 0.999–1.000 |
| Queries, allowance only | 0.999–1.000 | 1.000–1.001 |
| Queries, cutoff only | 0.999–1.001 | 0.999–1.001 |
| Queries, all grouped operations | 1.000–1.001 | 0.999–1.001 |

See [all 72 cases with times](README.md#ordered-id-pages), the
[original full suite](before-sparse.txt), [focused repeat](runpage-replay.txt) and
[previous suite](before-runpage.txt). For the three boundary cases
the following times include allocation, gathering, cancellation checks
and sorting, with both comparisons switched.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_build_below | 42,601.56 | 42,630.19 | 1.000 |
| runpage_build_equal | 42,802.12 | 42,864.56 | 1.000 |
| runpage_build_above | 92,937.50 | 93,020.75 | 0.999 |

At 1,025 IDs, both implementations take about 93 µs to build a page,
up from about 43 µs at 1,024. The allocation charge doubles from
8,192 to 16,384 bytes before the fixed 64-byte
overhead. The sort also changes from Rust's `sort_unstable` with a final
cancellation check to a heap sort that checks during comparisons.
Both implementations use the same Rust allocator and sorting routines.

## What ran

* [Decisions and admission](../../crates/kasumi-query/src/group_counts/request/runpage.rs)
  include 24 comparison cases and eight that compute the allocation
  charge first. The inline and C batches each visit 4,096 prepared inputs
  32 times. Each charge batch visits them once. The prepaid check
  compares two full-width unsigned byte counts, including exact equality
  and a one-byte shortfall. The cutoff uses the actual gathered length.
  The charge is zero for an empty page. On this 64-bit host a nonempty
  page rounds eight bytes per borrowed ID up to a power of two and adds
  64 bytes. The last representable count is 2⁶⁰. The next count overflows
  rounding and the maximum count overflows multiplication. Tests compare
  with wider arithmetic at each power of two and its neighbors. Large
  synthetic cases exercise arithmetic and error creation only.
* [Page construction](../../crates/kasumi-query/src/group_counts/runs/runpage.rs)
  covers 22 cases. Each operation clones a prepared posting iterator.
  Empty pages and declined allowances run 4,096 times per batch.
  A sorted single posting of 64 IDs runs 256 times with an exact fit.
  Eight interleaved postings yield the three boundary sizes above.
  A 2,048-ID case forces a refill after 128 of 129 postings. Batches
  build eight pages below or at 1,024 and two above it. A short
  allowance returns `None` before gathering. Those cases omit the
  unreachable sort comparison. Tests check borrowed pointer identity,
  sorted order, cancellation on both paths and the precedence of size
  overflow over fallback.
* [Resident requests](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/runpage.rs)
  cover 18 cases. Each batch runs two grouped requests on 16,384 indexed
  documents with up to 64 groups. Selections contain 9, 256, 1,023,
  1,024, 1,025 and 1,280 IDs over 3, 32, 32, 32, 32 and 160 postings.
  The first two comparisons switch one decision at a time. The third
  switches all grouped operations. Untimed assertions compare results
  with a document scan and verify the sort path, eight initial reads,
  remaining reads in global order and rejection one candidate over
  budget. Interrupting either large sort leaves just the eight seed
  reads and releases the workspace.

The [source contracts](../../crates/kasumi-query/makoto/request/README.md#ordered-id-pages)
and [Lean checks](../../verification/lean/Kasumi/GroupRunPage.lean)
cover the page decisions. The page result relies on host assumptions
including disjoint postings, sufficient addressable storage, sorting
and cancellation behavior.

## Reproduce

Each case checks both results, warms up on four pairs, then alternates
execution order for 30 measured pairs. The [full suite](README.md#reproduce)
ran up to three single-threaded processes concurrently. The focused
repeat ran seven sequential invocations of the same release executable.
These measurements used a shared Apple M2 Ultra with macOS 27.3,
rustc 1.97.1 and LLVM 22.1.6. They exclude storage and network I/O.

Run from the Kasumi root.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
mkdir -p target
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib runpage
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_runpage -- --ignored --nocapture --test-threads=1 \
        >"target/runpage-$i.log" 2>&1
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --runpage target/runpage-[1-7].log
python3 -B "$summary" --runpage
python3 -B "$summary" --runpage-replay
python3 -B "$summary" --runpage-replay --clock wall
python3 -B "$summary" --before-sparse
python3 -B "$summary" --before-runpage
```

For a separate code generation check, compile the same bindings without
the test switches. On ARM64 the workspace check compiled to `cmp x0, x1`
and `cset w0, ls`. The sort cutoff compiled to `cmp x0, #1025` and
`cset w0, lo`. Each Rust symbol aliases its Makoto counterpart in this
build. This comparison covers the standalone predicates only.

```sh
set -eu
mkdir -p target/runpage
file=target/runpage/compare.rs
cat > "$file" <<'RS'
#![allow(dead_code)]
mod page {
    mod inline {
        include!("../../crates/kasumi-query/makoto/request/inline.rs");
    }
    #[inline]
RS
sed -n '/^pub(super) fn prepaid(/,$p' \
    crates/kasumi-query/src/group_counts/request.rs >> "$file"
cat >> "$file" <<'RS'
}

#[unsafe(no_mangle)]
pub fn rust_prepaid(bytes: u64, allowance: u64) -> bool { bytes <= allowance }
#[unsafe(no_mangle)]
pub fn makoto_prepaid(bytes: u64, allowance: u64) -> bool {
    page::prepaid(bytes, allowance, false)
}
#[unsafe(no_mangle)]
pub fn rust_small(ids: usize) -> bool { ids <= 1024 }
#[unsafe(no_mangle)]
pub fn makoto_small(ids: usize) -> bool { page::small_page(ids, false) }
RS
rustc --edition 2024 -O --crate-type lib --emit asm "$file" \
    --cfg 'feature="makoto-counts"' -o target/runpage/compare.s
cat target/runpage/compare.s
```
