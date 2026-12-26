# Batched row counts and fresh slot validation

This report records the [suite before field candidates](before-candidate.txt).
Use `summarize.py --before-candidate` for that table. See the
[field candidate report](candidate.md) for the NEON short-block
measurements and current bindings.

[Kasumi's resident count queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/row.rs)
measured **1.000–1.004× Rust** across 49 comparisons switching
one Makoto operation at a time. All ratios rounded to 1.000× in the
[focused repeat](row-count-replay.txt). With [256 queries per sample](#longer-resident-samples),
the ratios ranged from **0.996× to 1.002×** for individual operations
and from 0.998× to 1.001× with all grouped operations switched together.
These results show little change to overall query time on this fixture.

Ratios divide Rust thread CPU time by Makoto thread CPU time. Above one
favors Makoto. Ranges span different inputs. The [full suite](before-candidate.txt)
retains the [2,296 previous cases](before-row.txt) and adds 102 isolated
measurements, 57 dictionary walks and 57 resident query comparisons.
The [44 slot controls](fresh-blocks.txt) and [57 longer samples](row-count-long.txt)
are separate experiments.

## Fresh slot validation

The Makoto inline emitter recognizes the checked condition
`index < end && index + 1 == end` for unsigned words through 64 bits.
Its [array helper](../../crates/kasumi-query/makoto/posting/inline.rs)
accepts fresh pairs, including the maximum word with end zero.
Saturating `end - index` equals one exactly when the original predicate
holds. No overflow or prior validation is required.

The new helper uses that difference starting at four pairs. For four
or eight pairs it visits the second half first. Above 32 pairs it
visits 16-pair blocks from the end only when the length is divisible
by 16. An earlier experiment slowed 63 and 65 pairs by moving a short
block to the front. Other lengths keep a forward loop. Each block
reads forward and stores results by original position. This gives
the host compiler opportunities to use packed subtraction without
target-specific code. The [Lean model](../../verification/lean/Kasumi/GroupRefill.lean)
checks progress, alignment and the result at every position.

### Mixed inputs

CPU times are in nanoseconds **per pair**. The previous column uses
`fresh_new` from the [earlier suite](before-row.txt). The current column
uses the same labels in [this suite](results.txt), and the last column
uses a [focused repeat](fresh-row-replay.txt). The two builds can differ
in code layout and host load. Each ratio uses its own paired Rust control.

| Pairs | Previous ns | Current ns | Rust ns in current test | Previous ratio | Current ratio | Repeat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2 | 0.398 | 0.397 | 0.309 | 0.780 | 0.781 | 0.780 |
| 4 | 0.365 | 0.290 | 0.270 | 0.740 | 0.933 | 0.933 |
| 8 | 0.289 | 0.265 | 0.270 | 0.933 | 1.019 | 1.022 |
| 16 | 0.251 | 0.251 | 0.251 | 1.000 | 1.000 | 1.000 |
| 32 | 0.241 | 0.242 | 0.243 | 1.000 | 1.000 | 1.000 |
| 64 | 0.285 | 0.231 | 0.240 | 0.845 | 1.037 | 1.036 |

The [comparison](../../crates/kasumi-query/src/structured/posting/kernels/fresh.rs)
also runs the scalar constructor and comparison once per pair in a
forward loop (`fresh_old`). Both references use the original Rust
successor test on inputs with representable successors. Only the
overflow control includes the maximum index and uses checked Rust.

| Pairs | Scalar loop | Array helper | Array repeat | Array vs checked Rust on overflow inputs |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 0.760–0.761 | 1.018–1.027 | 1.006–1.026 | 1.346 |
| 16 | 0.765–0.766 | 1.000 | 1.000 | 1.307 |
| 32 | 0.658–0.659 | 0.999–1.000 | 1.000 | 1.518 |

The first three columns of ratios span six fixed inputs and one mixed
sequence. The overflow column reports one mixed sequence. Disassembly
of the timed ARM64 code showed packed `uqsub.2d` instructions, including
eight for 16 pairs and 32 in the function called for 64 pairs.
The two-pair implementation retains the guarded addition.

### Same executable controls

The [standalone test](fresh-blocks.rs) includes the previous generated
loop and the current helper alongside the same Rust loop. It uses
complete blocks from the same 4,096-pair mixed sequence. The last
column compares the current helper with a Rust loop that uses
`checked_add` on every pair. The compiler tests also cover empty input.

| Pairs | Previous vs Rust | Current vs Rust | Current vs checked Rust |
| ---: | ---: | ---: | ---: |
| 2 | 0.782 | 0.782 | 0.998 |
| 4 | 0.740 | 0.932 | 1.260 |
| 5 | 0.853 | 1.000 | 1.166 |
| 7 | 0.866 | 0.999 | 1.146 |
| 8 | 0.933 | 1.024 | 1.344 |
| 16 | 1.000 | 0.999 | 1.307 |
| 32 | 1.000 | 0.999 | 1.522 |
| 33 | 1.000 | 0.999 | 1.560 |
| 47 | 0.996 | 0.996 | 1.303 |
| 63 | 1.043 | 1.042 | 1.280 |
| 64 | 0.849 | 1.039 | 1.392 |
| 65 | 1.000 | 1.000 | 1.340 |
| 96 | 1.057 | 1.066 | 1.337 |
| 128 | 1.000 | 1.122 | 1.477 |

The scalar constructor and comparison measured 0.874× the
original Rust addition and 1.000× Rust's `checked_add`.
At two pairs the helper measured 0.782× the original loop and
0.998× the checked loop. At four it measured 0.932× and 1.260× respectively.
On this host, the standalone ARM64 functions for checked Rust and the
fresh Makoto test shared a body. That body tests for overflow before
accepting equality. The cheaper Rust expression assumes that the index
can advance. Dropping validation would accept the maximum word followed
by zero in a wrapping build.

The full suite measured 0.880× for the fresh scalar check,
1.000× for a checked slot and
1.000× for the fixed-capacity cycle.
The [posting iterator](../../crates/kasumi-query/src/structured.rs)
still visits one slot at a time. Its capacity of 128 lets the host
compiler eliminate the extra guard. The array speedups apply to
independent pairs and do not predict a page refill speedup.

## Batched row counts

With `makoto-counts`, [the binding](../../crates/kasumi-query/src/structured/posting.rs)
uses the [checked operations](../../crates/kasumi-query/makoto/posting/src/posting.mkt)
inside `ScalarRange::row_count` and `excluded_tail`. Rust retains the
ordered map, bounds, iterators, cancellation and error handling. The
default build uses Rust. Each [benchmark selector](../../crates/kasumi-query/src/paired_bench.rs)
switches just the named operation back to Rust. The combined comparisons
switch all grouped operations that the input reaches.

### Component results

| Operation | Inline | C call | Prepared walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| 32-key batch | 1.000–1.001 | 0.456–0.904 | 0.999–1.001 | 1.000 |
| Selected rows | 1.000 | 0.442–0.867 | 1.000–1.002 | 1.000–1.003 |
| Row budget | 1.000 | 0.430–0.639 | 1.000–1.001 | 1.000–1.004 |
| Tail direction | 1.000–1.001 | 0.464–0.465 | 1.000–1.002 | 1.000 |
| Eight-key probe | 1.000 | 0.456–0.458 | 1.000–1.001 | 1.000 |
| Present key | 0.999–1.002 | 0.459–1.361 | 0.998–1.001 | 1.000 |
| Excluded rows | 0.999–1.000 | 0.442–0.615 | 1.000–1.001 | 1.000 |
| Complement | 0.961–1.328 | 0.911–1.182 | 1.000 | 1.000 |

The [scalar cases](../../crates/kasumi-query/src/structured/posting/kernels/row.rs)
use 32 passes over 4,096 inputs. They include fixed boundary values
and a deterministic mixture. The C timings include a separate function
call and conversion of its result. The live path uses inline code.

**Mixed inputs in CPU nanoseconds per operation**

Each ratio comes from paired samples. The two time columns are
independent medians. Their quotient can differ substantially from
the paired ratio when work moves between cores on this shared host.

| Operation | Rust ns | Inline ns | Ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| 32-key batch | 0.422 | 0.422 | 1.000 | 1.000 |
| Selected rows | 0.408 | 0.407 | 1.000 | 1.001 |
| Row budget | 0.474 | 0.408 | 1.000 | 1.000 |
| Tail direction | 0.426 | 0.425 | 1.000 | 1.000 |
| Eight-key probe | 0.422 | 0.421 | 1.000 | 1.000 |
| Present key | 0.423 | 0.423 | 1.000 | 1.000 |
| Excluded rows | 0.476 | 0.520 | 0.999 | 1.000 |
| Complement | 1.282 | 0.686 | 0.966 | 1.043 |

In optimized ARM64 wrappers the seven operations above the complement
shared code with their Rust counterparts. The two sums use the same
Makoto posting addition at different sites. Disjoint postings bound
the sums and debug builds assert there is no carry. The complement
subtracts null and outside counts, clamping either underflow to zero.
Its wrapper retained both checks. Rust relies on those sets being
disjoint subsets of the present IDs. The small standalone timings vary
with code placement and scheduling. Compare the loops and queries to
assess their effect.

**Focused repeat**

| Operation | Inline | C call | Prepared walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| 32-key batch | 1.000–1.001 | 0.456–0.457 | 0.999–1.001 | 1.000 |
| Selected rows | 1.000–1.001 | 0.441–0.599 | 0.998–1.001 | 1.000 |
| Row budget | 1.000–1.001 | 0.431–0.576 | 1.000 | 1.000 |
| Tail direction | 1.000 | 0.462–0.465 | 0.999–1.002 | 1.000 |
| Eight-key probe | 0.998–1.000 | 0.456–0.458 | 1.000–1.001 | 1.000 |
| Present key | 0.999–1.000 | 0.457–0.467 | 0.999–1.001 | 1.000 |
| Excluded rows | 0.999–1.001 | 0.442–0.757 | 1.000–1.001 | 1.000 |
| Complement | 0.969–1.493 | 0.948–1.056 | 0.999–1.001 | 1.000 |

**All grouped operations switched together**

| Scope | Full suite | Focused repeat |
| --- | ---: | ---: |
| Prepared walks | 0.998–1.002 | 0.999–1.001 |
| Resident queries | 1.000 | 1.000 |

### Longer resident samples

The resident comparisons time two queries per sample to retain the
suite's workload. At this duration, rounding and clock resolution
can obscure small differences. I also ran the same 57 comparisons
in a separate executable with [one change](row-count-long.patch)
to time 256 queries per sample. The [seven longer runs](row-count-long.txt)
measured 0.996–1.002× Rust over the 49 isolated comparisons.

| Operation | Cases | Two queries | 256 queries |
| --- | ---: | ---: | ---: |
| 32-key batch | 8 | 1.000 | 0.999–1.000 |
| Selected rows | 8 | 1.000–1.003 | 0.998–1.000 |
| Row budget | 8 | 1.000–1.004 | 0.999–1.000 |
| Tail direction | 8 | 1.000 | 0.998–1.001 |
| Eight-key probe | 5 | 1.000 | 0.996–1.001 |
| Present key | 5 | 1.000 | 0.998–1.000 |
| Excluded rows | 4 | 1.000 | 0.999–1.001 |
| Complement | 3 | 1.000 | 0.998–1.002 |
| All grouped operations | 8 | 1.000 | 0.998–1.001 |

### Batches and complementary probes

The [prepared walks](../../crates/kasumi-query/src/structured/posting/row_walks.rs)
use 96 string keys with posting sizes cycling through 1, 2, 3 and 4,
three null IDs and two missing IDs. Each timed sample repeats a walk
128 times. The resident fixture has 64 numeric keys with three IDs
each, three null IDs and five missing IDs. Each sample executes two
count queries. Index construction and the forced scan oracle are outside
the timer. No network or storage traffic is measured.

| Scenario | Prepared rows | Resident rows | Decision |
| --- | ---: | ---: | --- |
| 31 keys | 76 | 93 | Exhaustion before the first full batch |
| 32 keys | 80 | 96 | Full batch and a final exhaustion poll |
| 33 keys | 81 | 99 | One more key after the first charge |
| All non-null values | 240 | 192 | First present key resolves the probe |
| Forward | 229 | 177 | Probe eight finds the lower boundary |
| Forward resume | 227 | 174 | Eight keys consumed, continue counting |
| Reverse | 221 | 171 | Probe eight finds the upper boundary |
| Reverse resume | 220 | 168 | Eight keys consumed, continue counting |

The budget includes the exact count. Each full batch checks cancellation
before the budget. An unbounded upper end selects a low-edge probe.
Otherwise a lower end excluding null selects the high edge. Missing and
null keys consume probe positions without adding rows. A successful
probe charges the complement before returning it. An unresolved probe
resumes strictly after the last counted key and cannot trigger a second
probe. Tests include one-row-short budgets, poll order, empty ranges,
no matches and a subset that cannot use this shortcut.

The [posting package](../../crates/kasumi-query/makoto/posting/README.md)
has 309 replayed obligations, 127 examples and 53 rejected mutations.
The [row count proof](../../verification/lean/Kasumi/GroupRow.lean)
compares the charge sequence, results and first failure with Rust
under [the stated iterator and posting assumptions](../../verification/lean/README.md).
It assumes host cancellation results and a stable, ordered dictionary.
It does not prove the machine code or allocator.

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
    for part in row fresh
    do
        cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
            "bench_makoto_$part" -- --ignored --nocapture --test-threads=1 \
            >"target/$part-$i.log" 2>&1
    done
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --row-count target/row-[1-7].log
python3 -B "$summary" --fresh target/fresh-[1-7].log
python3 -B "$summary" --row-count-replay
python3 -B "$summary" --fresh-row-replay
python3 -B "$summary" --fresh --clock wall
python3 -B "$summary" --before-row
```

The focused repeats ran sequentially alongside the suite on a shared
machine. Small differences can change sign across invocations. The
same-executable control uses the same paired timing code and an explicit
copy of the previous generated loop. From the Kasumi root after the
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
python3 -B benchmarks/makoto-port/summarize.py --fresh-blocks target/blocks-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --fresh-blocks
```

To replay the longer resident samples, use a disposable Kasumi
copy with the same sources, generated code, feature flags and Cargo
profile as above. Apply the patch only in that copy.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
git apply benchmarks/makoto-port/row-count-long.patch
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_row_queries -- --ignored --nocapture --test-threads=1 \
        >"target/long-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --row-count-long target/long-[1-7].log
```

Use [the posting checks](../../crates/kasumi-query/makoto/posting/README.md#verification)
to regenerate the bindings. The [ARM64 inspection recipe](scalar-range.md#arm64-comparison)
shows the scalar wrappers. To inspect the row operations add these
wrappers to the same Rust file before compiling it. For a block of
64 pairs replace `16` by `64` in the array types and initializers.

```rust
#[unsafe(no_mangle)]
pub fn rust_row_batch(n: usize) -> bool { n < 32 }
#[unsafe(no_mangle)]
pub fn makoto_row_batch(n: usize) -> bool { posting::RowPolicy::current().batch(n) }
#[unsafe(no_mangle)]
pub fn rust_row_sum(x: usize, y: usize) -> usize { x + y }
#[unsafe(no_mangle)]
pub fn makoto_row_sum(x: usize, y: usize) -> usize { posting::RowPolicy::current().sum(x, y) }
#[unsafe(no_mangle)]
pub fn rust_row_limit(x: usize, y: usize) -> bool { x > y }
#[unsafe(no_mangle)]
pub fn makoto_row_limit(x: usize, y: usize) -> bool { posting::RowPolicy::current().limit(x, y) }
#[unsafe(no_mangle)]
pub fn rust_row_route(x: bool, y: bool) -> u8 { if x {1} else if y {2} else {0} }
#[unsafe(no_mangle)]
pub fn makoto_row_route(x: bool, y: bool) -> u8 { posting::RowPolicy::current().route(x, y) }
#[unsafe(no_mangle)]
pub fn rust_row_edge(n: usize) -> bool { n < 8 }
#[unsafe(no_mangle)]
pub fn makoto_row_edge(n: usize) -> bool { posting::RowPolicy::current().edge(n) }
#[unsafe(no_mangle)]
pub fn rust_row_present(o: Ordering) -> bool { o.is_gt() }
#[unsafe(no_mangle)]
pub fn makoto_row_present(o: Ordering) -> bool { posting::RowPolicy::current().present(o) }
#[unsafe(no_mangle)]
pub fn rust_row_outside(x: usize, y: usize) -> usize { x + y }
#[unsafe(no_mangle)]
pub fn makoto_row_outside(x: usize, y: usize) -> usize { posting::RowPolicy::current().outside(x, y) }
#[unsafe(no_mangle)]
pub fn rust_row_net(x: usize, y: usize, z: usize) -> usize { x - y - z }
#[unsafe(no_mangle)]
pub fn makoto_row_net(x: usize, y: usize, z: usize) -> usize { posting::RowPolicy::current().net(x, y, z) }
```
