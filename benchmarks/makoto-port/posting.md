# Grouped posting eligibility

[Makoto](../../crates/kasumi-query/makoto/posting/src/posting.mkt) now
checks match bounds, dictionary size and field kind before Kasumi tries
to recover the value order of a filter. The [sparse range path](sparse.md)
shares the dictionary check. The default build uses Rust. The
`makoto-counts` feature selects the generated inline functions.

Across 22 resident query comparisons, switching one check at a time
measured 0.999–1.001× Rust in the full suite and 0.997–1.003×
in the [focused repeat](posting-replay.txt). Among the inline checks,
the field-kind test showed the largest difference. In the focused
repeat, mixed inputs took 0.413 CPU ns per operation in Rust and
0.423 in Makoto. Those timings include reading the prepared input and
consuming the result.

## Results

Each cell spans the median ratios for the inputs in that category.
A ratio divides Rust thread CPU time by Makoto thread CPU time. Above
one favors Makoto. The C column includes the call to a separately
compiled export and compares it with inline Rust.

**Full suite**

| Component | Inline | C | Posting walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Match bounds | 0.999–1.000 | 0.526–0.613 | 0.998–1.001 | 0.999–1.001 |
| Dictionary size | 0.999–1.000 | 0.430–0.651 | 0.999–1.001 | 0.999–1.001 |
| Scalar field kind | 0.971–1.002 | 0.444–0.519 | 0.987–1.000 | 1.000–1.001 |

**Focused repeat**

| Component | Inline | C | Posting walk | Resident query |
| --- | ---: | ---: | ---: | ---: |
| Match bounds | 0.998–1.001 | 0.527–0.543 | 0.997–1.002 | 0.997–1.003 |
| Dictionary size | 0.999–1.001 | 0.432–0.890 | 1.000–1.001 | 0.999–1.002 |
| Scalar field kind | 0.971–0.977 | 0.444–0.447 | 0.986–1.000 | 0.999–1.002 |

**Combined operations**

| Workload | Full suite | Focused repeat |
| --- | ---: | ---: |
| Walks with all grouped operations | 0.985–1.006 | 0.985–1.007 |
| Queries with all grouped operations | 0.997–1.002 | 0.998–1.002 |

**Selected full-suite times**

The dictionary check runs before a cursor is reserved in both paths.
The first two rows use the same four selected IDs in a collection of 64
distinct keys. The last two rows show the cost of whole array queries
with only the field-kind check switched. Times are per operation and
each column is summarized independently.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_repeated_walk_unique | 41.99 | 41.99 | 1.000 |
| posting_repeated_walk_sparse_unique | 74.06 | 74.06 | 1.001 |
| posting_scalar_query_string_array | 4,583.25 | 4,583.50 | 1.000 |
| posting_scalar_query_number_array | 4,541.75 | 4,567.75 | 1.000 |

The ratios for the two array filters when switching the field-kind
test alone were 0.987–0.991 in the walks and 1.000
in complete queries. The corresponding focused ratios were
0.986–0.987 and 1.000–1.002. On the shared host the mixed field-kind
ratio ranged from 0.644 to 1.021 across individual full runs. Small
differences between the medians can reflect scheduling and code layout.

See [all 118 cases with times](README.md#grouped-posting-eligibility),
the [seven full runs](before-coverage.txt) and the [previous suite](before-posting.txt).

## What ran

The [42 scalar comparisons](../../crates/kasumi-query/src/structured/posting/kernels.rs)
use batches of 4,096 inputs repeated 32 times. Each decision has six
fixed cases and one mix of eight inputs. The match check accepts two
through half of the collection inclusive, rounding down. The dictionary
check rejects equality only. The last check maps the Rust field kind to
a byte and excludes string and number arrays. Untimed comparisons cover
the largest unsigned counts and all 256 field tags.

The [45 walks](../../crates/kasumi-query/src/structured/posting/walks.rs)
start with prepared indexes and a fresh workspace. They measure the
planner through rejection or construction of the first page. The tests
drain any tail outside the timer and verify posting identity, order,
workspace peaks, denial and cancellation. A batch runs 256 walks, or
16 in the refill case.

| Walks | Matches | Collection size | Outcome |
| --- | ---: | ---: | --- |
| one, two | 1, 2 | 64 | Decline one row and accept two |
| half, odd, over | 32, 32, 33 | 64, 65, 65 | Include both halves and reject 33 |
| range, range_over | 8, 34 | 64 | Accept four postings and reject the larger range before walking it |
| unique | 4 | 64 | Decline a dictionary of 64 distinct values |
| thin | 5 | 64 | Pass all three checks, then decline three postings for five IDs |
| refill | 258 | 516 | Accept 129 postings with the last one beyond the first page |
| string_array, number_array | 2 | 64 | Decline both array types |
| sparse_unique, sparse_repeated | 4 | 64 | Decline unique keys and accept two postings with two rows each |

The [31 resident comparisons](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/posting.rs)
issue four requests per batch over 129 documents with distinct group
keys. The nine timed workloads switch only decisions they reach,
then all grouped operations. The test observes both entry points,
checks the final route, compares results with a forced document scan
and checks errors with a reduced candidate cap or cancellation.

* Equality selects one, two or 17 rows. Only the last two can use
  grouped postings.
* A range of 16 rows takes the sparse path. At 17 rows in four
  postings the sparse path declines and grouped postings succeed.
  A three-row range of singleton postings passes the field checks
  before failing the density test.
* A range of nine unique keys exercises the shared rejection twice.
  Both array containment queries select four rows with overlapping
  postings. Each fails the last field check.
* Two more ranges select 64 and 65 rows. An earlier count plan
  handles them before `group_postings`. These are untimed controls.
  The direct walks above cover the match boundary.

The [Lean proof](../../verification/lean/Kasumi/GroupPosting.lean)
assumes nonempty scalar postings whose combined size fits within the
collection when establishing that a unique dictionary contains only
singletons. See [source contracts and checks](../../crates/kasumi-query/makoto/posting/README.md).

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
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib posting
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_posting -- --ignored --nocapture --test-threads=1 \
        >"target/posting-$i.log" 2>&1
done
summary=benchmarks/makoto-port/summarize.py
python3 -B "$summary" --posting target/posting-[1-7].log
python3 -B "$summary" --posting
python3 -B "$summary" --posting-replay
python3 -B "$summary" --posting-replay --clock wall
python3 -B "$summary" --before-coverage
python3 -B "$summary" --before-posting
```

### Standalone code generation

The compiler merged the two implementations of match bounds into one
function and did the same for dictionary size. For field kind, the
inline Makoto wrapper emitted `tst` and `cset`. The Rust pattern emitted
`and`, `cmp` and `cset`. Instruction count alone does not predict the
throughput of the timed loops. This check compiles the production
bindings without the test selector.

```sh
set -eu
mkdir -p target/posting
cat >target/posting/compare.rs <<'RS'
#[path = "../../crates/kasumi-query/src/structured/posting.rs"]
mod posting;
use kasumi_types::ScalarType;
use posting::Policy;

#[unsafe(no_mangle)]
pub fn rust_bounds(n: usize, total: usize) -> bool { n >= 2 && n <= total / 2 }
#[unsafe(no_mangle)]
pub fn makoto_bounds(n: usize, total: usize) -> bool { Policy::current().bounded(n, total) }
#[unsafe(no_mangle)]
pub fn rust_repeated(d: usize, total: usize) -> bool { d != total }
#[unsafe(no_mangle)]
pub fn makoto_repeated(d: usize, total: usize) -> bool { Policy::current().repeated(d, total) }
#[unsafe(no_mangle)]
pub fn rust_scalar(kind: ScalarType) -> bool {
    !matches!(kind, ScalarType::StringArray | ScalarType::NumberArray)
}
#[unsafe(no_mangle)]
pub fn makoto_scalar(kind: ScalarType) -> bool { Policy::current().scalar(kind) }
RS
cargo build --release --offline --locked -p kasumi-types
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --crate-type lib --emit asm target/posting/compare.rs \
    --extern "kasumi_types=$out/libkasumi_types.rlib" -L "dependency=$out/deps" \
    --cfg 'feature="makoto-counts"' -o target/posting/compare.s
cat target/posting/compare.s
```
