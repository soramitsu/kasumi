# Range estimates and the strict one-eighth cutoff

On an Apple M2 Ultra, the strict cutoff on mixed inputs measured
**1.000× Rust** in the [archived suite](before-card.txt) and
**1.000×** in the [focused repeat](narrow-estimate-replay.txt).
The [previous suite](before-estimate.txt) measured 0.982×.
The [162 range estimate cases](README.md#range-estimates) include
36 resident comparisons that switch one decision at a time. These
measured **0.998–1.004×** in the suite and **0.999–1.003×**
in the [repeat](estimate-replay.txt). Use `summarize.py --before-card`
to replay that suite. The linked tables include subsequent ports.

Ratios divide Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Times and ratios have separate medians.
Ranges show the lowest and highest case medians. These numbers
describe one compiler build on a shared host. Compare the paired
ratios, especially for subnanosecond operations. For example, the
focused budget cap samples clustered around 0.42 and 1.12 ns.
The two time columns had different medians even though every
run's paired ratio was within 0.1% of one.

## Strict one-eighth cutoff

The [Makoto source](../../crates/kasumi-query/makoto/sparse/src/sparse.mkt)
asks whether the number of remaining IDs is below the rounded-up
eighth of the collection. The previous inline emitter kept
the quotient, remainder, conditional increment and strict test.
Makoto now recognizes the two complete helper calls and emits
`u8::from(v0.saturating_mul(8) < v1)` in the
[generated library](../../crates/kasumi-query/makoto/sparse/inline.rs).
The C export is unchanged.

For unsigned words and a positive divisor, `x < ceil(y / d)` holds
exactly when `x × d < y`. If the product overflows, the saturated
product equals the largest possible right operand, so the strict
comparison still returns false. A non-strict test could accept that
tie. The optimization requires the exact strict test, the zero and
one result tags, the same power of two in both arithmetic operations
and the original arguments in order. It applies to eligible pure
helpers independent of their names. Checked mode retains its usual
behavior.

| Mixed cutoff | Rust ns | Makoto ns | Ratio | Nine scalar cases | Eight resident cases |
| --- | ---: | ---: | ---: | ---: | ---: |
| Previous suite | 0.568 | 0.578 | 0.982 | 0.982–1.095 | 0.999–1.002 |
| New suite | 0.570 | 0.583 | 1.000 | 0.999–1.001 | 1.000–1.003 |
| New focused repeat | 0.581 | 0.580 | 1.000 | 0.999–1.001 | 1.001–1.002 |

For the mixed cutoff, the seven paired CPU ratios in the new suite
were 0.999, 1.000, 0.999, 1.000, 1.000, 1.001 and 1.001.
The two separately aggregated time columns obscure that consistency.
The focused repeat also placed all nine cutoff cases within 0.1% of
Rust. The resident queries show no clear speedup.

On mixed inputs in the standalone measurement, the ratio moved
from 0.989× to 1.000×. The new version measured
0.999–1.001× across the 12 workloads. The old implementation
had a faster median on the all-zero case. That result varied
between runs, as it did in the [original comparison](narrow.md).

The [standalone control](narrow-compiler.rs) isolates code generation
in one executable. It composes the original two unchanged helpers
and calls the new generated function. Both are paired with the
original Rust expression. The two Rust columns are the baselines
for their respective pairs. Times are nanoseconds per decision.
[Raw controls](narrow-compiler.txt) also retain wall time.

| Inputs | Old ns | Rust ns | Old ratio | New ns | Rust ns | New ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| zero | 1.215 | 1.342 | 1.102 | 0.572 | 0.573 | 1.000 |
| empty | 0.579 | 0.570 | 0.985 | 0.568 | 0.568 | 1.000 |
| below | 0.580 | 0.573 | 0.989 | 0.573 | 0.576 | 1.000 |
| equal | 0.581 | 0.571 | 0.986 | 0.571 | 0.571 | 1.000 |
| above | 0.579 | 0.569 | 0.982 | 0.568 | 0.569 | 1.000 |
| round | 0.580 | 0.571 | 0.983 | 0.567 | 0.566 | 1.000 |
| wide | 0.579 | 0.571 | 0.987 | 0.571 | 0.570 | 0.999 |
| overflow | 0.580 | 0.570 | 0.983 | 0.574 | 0.571 | 1.000 |
| mixed | 0.585 | 0.582 | 0.989 | 0.577 | 0.578 | 1.000 |
| varied | 0.582 | 0.584 | 0.986 | 0.576 | 0.577 | 1.001 |
| ties | 0.579 | 0.570 | 0.981 | 0.571 | 0.572 | 1.001 |
| survivors | 0.580 | 0.571 | 0.985 | 0.571 | 0.570 | 1.000 |

`round` tests eight of 65 and `equal` tests eight of 64.
`wide` uses the largest count whose product fits, and `overflow`
adds one. The mixed case interleaves all eight fixed pairs.
The three additional workloads vary both 64-bit operands, compare
exact eighths with collections one ID larger, and sample valid
subsets of collections with up to one million IDs. The harness
checks every input with a widened product before timing.

## Range estimates

[`Structured::estimate`](../../crates/kasumi-query/src/structured.rs)
helps choose which conjunct to execute first. It also informs the
decision to check surviving records directly. Its range arm now
uses four [inline operations](../../crates/kasumi-query/src/structured/sparse/estimate.rs)
under `makoto-counts`. Rust retains bound conversion, ordered index
iteration, error handling and the default implementation.

1. Cap the supplied budget at 4,096.
2. Add the next posting length with unsigned saturation, reusing
   [`posting::rows`](../../crates/kasumi-query/makoto/posting/src/posting.mkt).
3. Stop if the running total exceeds the limit or the zero-based
   posting ordinal reaches the limit. The last permitted posting
   can bring the total exactly to the limit.
4. On early exit return the larger of the universe and the
   observed total. Otherwise return the exact total.

For example, a budget of four admits lengths one and three.
A third posting of length two triggers an early exit. With five
remaining IDs the estimate is six. With 21 IDs it is 21.
An empty interval returns zero before starting the walk.

### Component measurements

Each row switches one operation. The control keeps all other
grouped operations on their Makoto paths. Cases that skip a
decision are omitted from that decision's comparisons.

| Full suite | Inline | C export | Prepared walk | Resident count |
| --- | ---: | ---: | ---: | ---: |
| Budget cap | 0.999–1.001 | 0.457–0.598 | 0.999–1.008 | 1.000–1.002 |
| Saturating addition | 1.000–1.002 | 0.430–0.641 | 0.999–1.000 | 0.998–1.004 |
| Stop after this posting | 0.997–1.002 | 0.825–0.938 | 1.000–1.008 | 1.000–1.003 |
| Broad estimate | 0.999–1.000 | 0.431–0.674 | 1.000 | 0.999–1.001 |

| Focused repeat | Inline | C export | Prepared walk | Resident count |
| --- | ---: | ---: | ---: | ---: |
| Budget cap | 0.999–1.001 | 0.456–0.899 | 1.000–1.009 | 1.000–1.003 |
| Saturating addition | 0.999–1.001 | 0.432–0.653 | 1.000 | 0.999–1.002 |
| Stop after this posting | 0.998–1.005 | 0.840–0.971 | 1.000–1.009 | 1.000–1.002 |
| Broad estimate | 0.999–1.001 | 0.431–0.597 | 1.000 | 0.999–1.001 |

The compiler emitted the same instructions as Rust for the limit,
saturating addition and stop test. The broad estimate uses a compare
and conditional select with the operands reversed. The separate C
export includes the cost of calling it for each input. Kasumi uses
the inline operations for all four decisions.

The [72 scalar comparisons](../../crates/kasumi-query/src/structured/sparse/estimate/kernels.rs)
cover eight fixed pairs or tuples and their mixture for each operation,
both inline and through a separate C call. Each sample visits 4,096
inputs 32 times. The next table uses the mixed inputs and shows CPU
nanoseconds per operation in the full suite.

| Mixed inputs | Rust ns | Makoto ns | Ratio | Repeat |
| --- | ---: | ---: | ---: | ---: |
| Budget cap | 0.869 | 0.847 | 1.000 | 1.000 |
| Saturating addition | 0.397 | 0.397 | 1.000 | 0.999 |
| Stop after this posting | 0.737 | 0.745 | 1.001 | 1.001 |
| Broad estimate | 0.400 | 0.400 | 1.000 | 1.000 |

### Switching all grouped operations

Both sides use the same indexes and data. These comparisons switch
all grouped operations exercised by the workload together. Other
feature choices stay fixed.

| Workload | Full suite | Focused repeat |
| --- | ---: | ---: |
| Prepared walks | 1.000–1.004 | 0.999–1.000 |
| Resident queries | 0.998–1.003 | 0.999–1.003 |

The [43 prepared measurements](../../crates/kasumi-query/src/structured/sparse/estimate_walks.rs)
run 16 range estimates per sample without reading documents. The
short fixture has posting lengths 1, 3, 2, 10, 1 and 4. The two
long walks visit 4,096 and 4,097 singleton postings, exercising
the exact cap and the first excess. Times are CPU nanoseconds
per estimate with all grouped operations switched together.

| Walk | Rust ns | Makoto ns | Ratio | Repeat |
| --- | ---: | ---: | ---: | ---: |
| cap | 18921.9 | 18924.4 | 1.000 | 0.999 |
| cap_over | 18739.6 | 18626.3 | 1.000 | 0.999 |
| exact | 145.8 | 145.8 | 1.000 | 1.000 |
| first | 151.0 | 166.6 | 1.000 | 1.000 |
| floor | 153.6 | 145.8 | 1.000 | 1.000 |
| miss | 114.6 | 114.6 | 1.000 | 1.000 |
| one | 156.2 | 153.7 | 1.003 | 1.000 |
| over | 148.4 | 147.2 | 1.000 | 1.000 |
| uneven | 158.9 | 158.9 | 1.000 | 1.000 |
| zero | 138.0 | 135.4 | 1.004 | 1.000 |

The [47 resident measurements](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/estimate.rs)
run 32 counts per sample. In the 64-document fixture a four-ID
posting sets the budget for a second filter. With four matching
range entries the posting walk remains eligible. A fifth causes
four direct reads. The three larger cases estimate 4,095, 4,096
and 4,097 rows from one to three postings over 4,098 documents.
The planner then chooses an empty range, keeping result construction
small. Times are CPU nanoseconds per resident count.

| Query | Rust ns | Makoto ns | Ratio | Repeat |
| --- | ---: | ---: | ---: | ---: |
| absent | 1694.0 | 1689.5 | 1.003 | 1.001 |
| cap_above | 1871.8 | 1858.7 | 0.999 | 1.000 |
| cap_below | 1796.2 | 1805.3 | 1.001 | 1.003 |
| cap_equal | 1809.9 | 1802.8 | 0.999 | 1.002 |
| cross | 3078.1 | 3087.9 | 0.998 | 0.999 |
| deferred | 2921.2 | 2932.3 | 0.998 | 1.000 |
| late | 5673.8 | 5668.0 | 0.999 | 1.000 |
| multi | 6013.7 | 6000.0 | 0.999 | 1.000 |
| short | 5623.7 | 5603.5 | 1.001 | 1.000 |
| single | 2994.8 | 3003.9 | 0.999 | 1.002 |
| tie | 2262.4 | 2250.0 | 0.999 | 1.001 |

Outside the timed loop the tests compare pages and counts with
full scans using neither indexes nor learned search. They check
the ID read sequence, exact candidate budgets and one-short
failures before any direct reads. A separate empty-bounds control
verifies that the range estimator skips all four decisions.

## Verification

The [sparse package](../../crates/kasumi-query/makoto/sparse/README.md#verification)
has 144 obligations, 62 examples and 20 negative controls.
The [narrow proof](../../verification/lean/Kasumi/GroupNarrow.lean)
connects the saturated multiplication to the original strict bound.
The [estimator proof](../../verification/lean/Kasumi/GroupEstimate.lean)
checks all 16 implementation selections, the stopping prefix and
the effect on direct reads. Its inputs include the outcome of bound
conversion and the ordered posting lengths. Index traversal and
the rest of query execution remain outside this model. See the
[proof boundary](../../verification/lean/README.md#proof-boundary).

## Reproduce

The host ran macOS 27.3 and Rust 1.97.1. Each process used four
warm-up pairs and 30 measured pairs in alternating order. The
tables use medians across seven process medians. Up to four
full suites ran concurrently. The focused repeats used the
same release test executable and ran sequentially. Other work
shared the host. The measurements exclude storage and network
traffic. Small deviations around one can reflect noise.

The [full recipe](README.md#reproduce) also covers the earlier
2,934 cases. From the Kasumi root with the [Makoto tools](../../crates/kasumi-query/makoto/README.md#reproduce)
available, run the following commands.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --sparse
python3 -B verification/lean/check.py
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    for part in estimate narrow
    do
        cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
            "bench_makoto_$part" -- --ignored --nocapture --test-threads=1 >"target/$part-$i.log" 2>&1
    done
done
python3 -B benchmarks/makoto-port/summarize.py --estimate target/estimate-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --narrow target/narrow-[1-7].log
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --test -C lto=off -C codegen-units=16 \
  --extern libc="$(ls "$out"/deps/liblibc-*.rlib | head -1)" \
  benchmarks/makoto-port/narrow-compiler.rs -o target/narrow-compiler
for i in 1 2 3 4 5 6 7; do
  target/narrow-compiler --nocapture --test-threads=1 >"target/control-$i.log" 2>&1
  grep 'test result: ok. 1 passed' "target/control-$i.log"
done
python3 -B benchmarks/makoto-port/summarize.py --narrow-compiler target/control-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --estimate
python3 -B benchmarks/makoto-port/summarize.py --estimate --clock wall
python3 -B benchmarks/makoto-port/summarize.py --estimate-replay
python3 -B benchmarks/makoto-port/summarize.py --narrow-estimate-replay
python3 -B benchmarks/makoto-port/summarize.py --before-estimate
python3 -B benchmarks/makoto-port/summarize.py --before-card
```

For the compiler regressions, run the following from the Makoto root.

```sh
cargo test --release --locked --offline -p makoto-cgen --lib bounded_ceil
```

### ARM64 comparison

On this ARM64 build Rust and Makoto share a single machine-code
body for the strict cutoff. Before fusion it took five instructions.
Both current versions take seven. The extra instructions handle
overflow without the dependent rounding step. The wrappers exclude
the ordered iterator, input preparation and benchmark switches.

```sh
set -eu
mkdir -p target/estimate-code
cat >target/estimate-code/compare.rs <<'RS'
#[allow(dead_code)]
mod sparse {
    include!("../../crates/kasumi-query/makoto/sparse/inline.rs");
}

#[allow(dead_code)]
mod posting {
    include!("../../crates/kasumi-query/makoto/posting/inline.rs");
}

#[unsafe(no_mangle)]
pub fn previous_cutoff(x: u64, y: u64) -> bool {
    sparse::makoto_6kasumi_6sparse_below(x, sparse::makoto_6kasumi_6sparse_cutoff(y)) == 1
}
#[unsafe(no_mangle)]
pub fn rust_cutoff(x: u64, y: u64) -> bool {
    x.saturating_mul(8) < y
}
#[unsafe(no_mangle)]
pub fn makoto_cutoff(x: u64, y: u64) -> bool {
    sparse::makoto_6kasumi_6sparse_narrow(x, y) == 1
}
#[unsafe(no_mangle)]
pub fn rust_limit(x: u64) -> u64 { x.min(4096) }
#[unsafe(no_mangle)]
pub fn makoto_limit(x: u64) -> u64 { sparse::makoto_6kasumi_6sparse_limit(x) }
#[unsafe(no_mangle)]
pub fn rust_add(x: u64, y: u64) -> u64 { x.saturating_add(y) }
#[unsafe(no_mangle)]
pub fn makoto_add(x: u64, y: u64) -> u64 { posting::makoto_6kasumi_7posting_rows(x, y) }
#[unsafe(no_mangle)]
pub fn rust_stop(x: u64, y: u64, z: u64) -> bool { x > z || y >= z }
#[unsafe(no_mangle)]
pub fn makoto_stop(x: u64, y: u64, z: u64) -> bool {
    sparse::makoto_6kasumi_6sparse_stop(x, y, z) == 1
}
#[unsafe(no_mangle)]
pub fn rust_broad(x: u64, y: u64) -> u64 { x.max(y) }
#[unsafe(no_mangle)]
pub fn makoto_broad(x: u64, y: u64) -> u64 { sparse::makoto_6kasumi_6sparse_broad(x, y) }
RS
rustc --edition 2024 -O --crate-type lib --emit asm target/estimate-code/compare.rs \
    -o target/estimate-code/compare.s
cat target/estimate-code/compare.s
```
