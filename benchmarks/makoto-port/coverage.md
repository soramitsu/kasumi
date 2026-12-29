# Grouped posting coverage

[Makoto](../../crates/kasumi-query/makoto/posting/src/posting.mkt) now
checks the length of an equality posting, stops ranges with too many
postings and checks the final sum of posting lengths. The default
build uses Rust. The `makoto-counts` feature selects inline code
generated from the checked Makoto source.

The 13 resident query comparisons that switch just one check measured
0.999–1.002× Rust in the full suite and 0.998–1.003× in
the [focused repeat](coverage-replay.txt). The inline checks compiled
to the same standalone ARM64 instructions as Rust. Calling the C exports
separately was slower across all three checks.

## Results

Each cell spans the median ratios for the inputs in that category.
A ratio divides Rust thread CPU time by Makoto thread CPU time. Above
one favors Makoto. The C column includes the call to a separately
compiled export and compares it with inline Rust.

**Full suite**

| Component | Inline | C | Posting walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Equality posting length | 1.000 | 0.431–0.540 | 1.009–1.011 | 1.000–1.002 |
| Range posting cutoff | 0.999–1.001 | 0.488–0.698 | 1.000–1.006 | 0.999–1.001 |
| Final coverage | 1.000–1.001 | 0.430–0.690 | 1.000–1.005 | 0.999–1.002 |

**Focused repeat**

| Component | Inline | C | Posting walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Equality posting length | 0.999–1.000 | 0.430–0.642 | 1.010–1.012 | 0.999–1.001 |
| Range posting cutoff | 1.000–1.001 | 0.489–0.932 | 1.000–1.005 | 0.999–1.002 |
| Final coverage | 1.000–1.001 | 0.434–0.839 | 1.000–1.005 | 0.998–1.003 |

**Combined operations**

| Workload | Full suite | Focused repeat |
| --- | ---: | ---: |
| Walks with all grouped operations | 1.001–1.008 | 1.000–1.008 |
| Queries with all grouped operations | 0.998–1.002 | 0.992–1.001 |

**Selected full-suite times**

In the last two range queries below, posting 129 is decisive. With 257
matches Kasumi rejects the selection and falls back to reading documents.
With 258 it accepts the range after confirming the total. The latter
query uses one group per pair of IDs. Compare Rust and Makoto within
each row because the two requests do different work.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_equal_mixed | 0.40 | 0.40 | 1.000 |
| coverage_cutoff_mixed | 0.45 | 0.46 | 0.999 |
| coverage_final_mixed | 0.41 | 0.41 | 1.000 |
| coverage_equal_query_large | 215,573.00 | 215,448.00 | 1.000 |
| coverage_cutoff_query_late | 250,156.25 | 250,271.00 | 1.000 |
| coverage_final_query_refill | 145,541.50 | 145,781.25 | 0.999 |

The times are median thread CPU nanoseconds per operation. The ratio
is summarized separately over paired observations. Differences close to
one can reflect measurement noise. The walks and queries include Rust
work shared by both paths, including test instrumentation to observe
which checks ran. A whole query gives limited resolution on the cost of
a single comparison. These measurements show no consistent query speedup.

See [all 100 cases](README.md#grouped-posting-coverage), the [seven full
runs](before-refill.txt) and the [previous suite](before-coverage.txt).

## What the cases exercise

The [42 scalar cases](../../crates/kasumi-query/src/structured/posting/kernels.rs)
compare the inline and C exports separately against Rust. Each pair
below gives the observed count and the requested number of matches.
The observed count is the number of postings for the cutoff and the
number of IDs for both length checks. M is the maximum 64-bit unsigned
integer. Mixed cases draw from the six fixed pairs plus the two extra
pairs. Each batch makes 32 passes over 4,096 prepared inputs.

| Check | Fixed pairs | Extra pairs for mixed inputs |
| --- | --- | --- |
| Equality | (0, 0), (2, 2), (7, 8), (8, 8), (9, 8), (M, M) | (M−1, M), (1, 2) |
| Cutoff | (4, 8), (4, 9), (5, 9), (129, 257), (129, 258), (2⁶³, M) | (⌊M/2⌋, M), (1, 1) |
| Final | (0, 8), (256, 256), (257, 258), (258, 258), (259, 258), (M−1, M) | (M, M), (9, 9) |

The [36 posting walks](../../crates/kasumi-query/src/structured/posting/coverage_walks.rs)
use a prepared scalar index. Each invocation creates fresh workspace
and calls [`Structured::group_postings`](../../crates/kasumi-query/src/structured.rs).
Checks outside the timer drain any tail and compare borrowed postings
in order. The smaller cases use 64 IDs and 256 calls per batch. Cases
with 128 or more postings use 520 IDs and 16 calls. Missing and null
entries precede the first selected key.

| Walk | Actual IDs | Postings | Supplied matches | Expected result |
| --- | ---: | ---: | ---: | --- |
| eq_exact, eq_short, eq_long | 8, 7, 9 | 1 | 8 | Only the exact length passes |
| even, odd | 8, 9 | 4 | 8, 9 | Both pass |
| thin, early | 9, 10 | 5, 7 | 9, 10 | Stop on posting 5 or 6 |
| short, long | 7, 9 | 3 | 8 | Reject the total |
| full | 256 | 128 | 256 | Fill the first page |
| refill | 258 | 129 | 258 | Resume after the first page |
| limit | 257 | 129 | 257 | Stop before retaining posting 129 |
| late_short, late_long | 257, 259 | 129 | 258 | Reject the total after recording resume keys |

The walks deliberately supply incorrect match counts to exercise both
sides of the length test. They also check cancellation immediately before
the decisive posting, refused workspace and empty lookups. The
[Lean proof](../../verification/lean/Kasumi/GroupPosting.lean) connects
length to set coverage under the assumption that the selected IDs are
distinct members of the candidate set. The proof ends before iteration
over the retained page and tail.

The [22 resident query cases](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/coverage.rs)
make two requests per batch against 2,047 indexed documents with
1,918 distinct group keys. These requests use real filter cardinalities.
The tests compare results with a forced document scan and check the last
decision, route and number of document reads. A tight candidate budget
and pre-cancelled work must fail before a coverage check or document
read, leaving no live workspace.

| Request | Matches | Postings | Last check |
| --- | ---: | ---: | --- |
| two, odd, large | 2, 17, 256 | 1 | Equality passes |
| single | 256 | 1 | Final count passes |
| full, uneven | 256, 257 | 128 | Final count passes |
| refill | 258 | 129 | Final count passes and 129 seed IDs are read in order |
| late | 257 | 129 | Stop on posting 129 |
| thin | 3 | 3 | Stop on posting 2 |

The harness switches one reached decision or all grouped operations.
A rejected range has no final check to time. The 36 walks therefore
include 3 equality, 11 cutoff, 8 final and 14 combined comparisons.
The 22 queries include 3 equality, 6 cutoff, 4 final and 9 combined
comparisons.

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
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib coverage
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_coverage -- --ignored --nocapture --test-threads=1 \
        >"target/coverage-$i.log" 2>&1
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --coverage target/coverage-[1-7].log
python3 -B "$summary" --coverage
python3 -B "$summary" --coverage-replay
python3 -B "$summary" --coverage-replay --clock wall
python3 -B "$summary" --before-refill
python3 -B "$summary" --before-coverage
```

### Standalone code generation

On this host the optimizer gave the Rust and Makoto cutoff functions
one body with a shifted comparison and a conditional set. Both length
checks shared a second body with an equality comparison and conditional
set. This check uses the production [binding](../../crates/kasumi-query/src/structured/posting.rs)
without the test selector. It covers the isolated functions only.

```sh
set -eu
mkdir -p target/coverage
cat >target/coverage/compare.rs <<'RS'
#[path = "../../crates/kasumi-query/src/structured/posting.rs"]
mod posting;
use posting::Policy;

#[unsafe(no_mangle)]
pub fn rust_equal(n: usize, matches: usize) -> bool { n == matches }
#[unsafe(no_mangle)]
pub fn makoto_equal(n: usize, matches: usize) -> bool { Policy::current().equal(n, matches) }
#[unsafe(no_mangle)]
pub fn rust_cutoff(count: usize, matches: usize) -> bool { count > matches / 2 }
#[unsafe(no_mangle)]
pub fn makoto_cutoff(count: usize, matches: usize) -> bool {
    Policy::current().too_many(count, matches)
}
#[unsafe(no_mangle)]
pub fn rust_final(n: usize, matches: usize) -> bool { n == matches }
#[unsafe(no_mangle)]
pub fn makoto_final(n: usize, matches: usize) -> bool { Policy::current().covered(n, matches) }
RS
cargo build --release --offline --locked -p kasumi-types
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --crate-type lib --emit asm target/coverage/compare.rs \
    --extern "kasumi_types=$out/libkasumi_types.rlib" -L "dependency=$out/deps" \
    --cfg 'feature="makoto-counts"' -o target/coverage/compare.s
cat target/coverage/compare.s
```
