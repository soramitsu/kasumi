# Stored leaf validation

This report covers the suite before the [primary directory](primary.md).
Use `summarize.py --before-primary` to reproduce its archived results.

On ten count queries with an in-memory source of stored postings, switching
all grouped operations together measured **0.999–1.003× Rust**
in the [full suite](before-primary.txt) and **1.000–1.002×** in the
[focused repeat](leaf-replay.txt). The 33 comparisons that isolated
a single leaf decision measured 0.999–1.003× and 0.997–1.004×.

Ratios divide Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Each range gives the lowest and highest
case medians. Small differences around one can reflect timing noise.

## What moved to Makoto

With `makoto-counts`, [`Structured::stored_leaf`](../../crates/kasumi-query/src/structured.rs)
uses [four decisions](../../crates/kasumi-query/src/structured/posting/leaf.rs).
Rust still looks up the field, visits the source, polls for cancellation,
reserves workspace and owns the candidate set. The default build keeps
the Rust decisions.

1. **Candidate limit.** After applying a restriction from an earlier
   conjunct, [`visit`](../../crates/kasumi-query/makoto/posting/src/posting.mkt)
   admits a candidate if the number retained is below the cap. This
   fills the final slot without computing a successor at the word limit.
2. **Ordering rule.** `by_value` chooses ID order for existence, equality
   and array containment. A range or `IN` can visit several postings in
   value order. Each posting can start with an ID smaller than the
   last one in the previous posting.
3. **Strict ID order.** For one ID-ordered posting,
   [`rank::id`](../../crates/kasumi-query/makoto/rank/src/rank.mkt)
   compares UTF-8 bytes. `posting::resume` accepts a strictly increasing
   pair. The comparison uses the previous retained ID, skipping excluded
   IDs. For value order the Rust set detects duplicates across postings.
4. **Partial visit.** `incomplete` rejects an unavailable source after
   any callback, including one where the restriction discarded every ID.
   A source declining before its first callback allows resident fallback.
   A source reporting success with zero matches yields an empty result.

For example, the `filtered` query reads 16 candidates with bucket 1,
then visits 32 even-numbered IDs. None survive. These visits use no
new slots, but a subsequent refusal still produces a corruption error.

## Results by component

The [170 comparisons](README.md#stored-leaf-validation) comprise
56 scalar measurements, 71 prepared walks and 43 complete counts.
The harness verifies that each isolated case reaches its decision.
The other grouped operations stay on Makoto for those comparisons.
Kasumi uses the inline functions. The separate C measurements include
external calls, two for the composed ID comparison.

### Full suite

| Decision | Inline | C | Prepared walk | Complete count |
| --- | ---: | ---: | ---: | ---: |
| Candidate limit | 0.999–1.001 | 0.431–0.846 | 0.992–1.000 | 0.999–1.001 |
| Ordering rule | 1.083–1.085 | 0.517–0.518 | 0.998–1.000 | 0.999–1.002 |
| Strict ID order | 0.999–1.000 | 0.643–0.998 | 0.998–1.000 | 0.999–1.000 |
| Partial visit | 1.000 | 0.451–0.455 | 0.999–1.003 | 1.000–1.003 |

### Focused repeat

| Decision | Inline | C | Prepared walk | Complete count |
| --- | ---: | ---: | ---: | ---: |
| Candidate limit | 0.999–1.001 | 0.430–0.787 | 0.991–1.000 | 0.997–1.001 |
| Ordering rule | 1.083–1.085 | 0.518 | 0.984–1.000 | 1.000–1.003 |
| Strict ID order | 1.000 | 0.643–0.998 | 0.997–1.000 | 0.999–1.000 |
| Partial visit | 1.000 | 0.450–0.458 | 1.000–1.002 | 0.999–1.004 |

### Mixed scalar inputs

The [scalar tests](../../crates/kasumi-query/src/structured/posting/kernels/leaf.rs)
run 32 passes over 4,096 inputs per batch. They include exact limits,
all predicate shapes, Unicode strings, equal IDs, a 1,024-byte common
prefix and all four availability and visit combinations. The tests also
check all 65,536 input byte pairs for `incomplete` outside the timer.

| Decision | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| Candidate limit | 0.399 | 0.399 | 1.000 | 1.000 |
| Ordering rule | 0.488 | 0.453 | 1.083 | 1.085 |
| Strict ID order | 8.845 | 8.847 | 1.000 | 1.000 |
| Partial visit | 0.415 | 0.417 | 1.000 | 1.000 |

Times are median thread CPU nanoseconds per operation from the full
suite. The ratio is calculated within each pair before taking medians,
so dividing these times can give a different result.

### Ordering rule on ARM64

In the benchmark executable, the inline Makoto loop tests the field
predicate with `sub`, `cmn` and `cset`. The Rust loop uses `sub`,
`cmp`, `ccmp` and `cset`. Both read the same enum tag and produce a
Boolean without branching. This difference is specific to the compiled
loop. A complete query chooses the ordering rule just once per resolved
leaf. Isolating this rule in queries measured 0.999–1.002×.

## All grouped operations switched together

These comparisons include earlier grouped-count components reached
by the same workload. Each batch runs 32 walks or 32 count queries.

| Workload | Full ratio | Repeat ratio |
| --- | ---: | ---: |
| Prepared walks | 0.989–1.017 | 0.984–1.016 |
| Complete queries | 0.999–1.003 | 1.000–1.002 |

### Prepared walks

The [walks](../../crates/kasumi-query/src/structured/posting/leaf_walks.rs)
check the returned IDs and ownership, exact poll count, peak workspace
and bytes retained on success or failure. A full set fails before
reservation. A refused reservation takes precedence over a duplicate
or reversed ID. Separate checks cover source errors and cancellation.

| Shape | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| contains | 580.1 | 578.8 | 1.000 | 1.000 |
| duplicate | 180.3 | 179.7 | 1.000 | 1.000 |
| empty | 37.8 | 37.8 | 1.000 | 1.000 |
| equal | 582.0 | 580.7 | 0.998 | 1.003 |
| exists | 572.9 | 572.9 | 0.999 | 1.000 |
| fallback | 39.1 | 37.8 | 1.017 | 1.016 |
| filtered | 66.4 | 66.4 | 1.000 | 1.000 |
| filtered_partial | 84.7 | 84.6 | 0.989 | 0.984 |
| first | 147.1 | 147.2 | 0.991 | 1.000 |
| full | 134.1 | 134.1 | 0.995 | 1.000 |
| in | 596.4 | 597.0 | 1.000 | 1.000 |
| partial | 162.8 | 162.1 | 1.000 | 1.000 |
| prefix | 517.6 | 518.2 | 1.000 | 1.001 |
| range | 601.6 | 601.6 | 0.999 | 0.999 |
| range_restricted | 346.4 | 346.4 | 0.999 | 1.000 |
| repeat | 250.0 | 250.0 | 1.000 | 1.000 |
| restricted | 332.0 | 334.0 | 1.000 | 1.000 |
| reverse | 184.9 | 184.9 | 1.000 | 1.000 |

### Longer walk samples

The filtered partial visit took about 80 ns in the focused run. With
only 32 calls in a batch, a small clock increment can visibly change
a paired ratio.
A [one-line change](leaf-long.patch) raised the batch size to 4,096
in a disposable copy. The [seven longer runs](leaf-long.txt) use the
same 71 comparisons. They are reported separately from the 170 cases.

| Decision | Full suite, 32 | Repeat, 32 | Longer, 4,096 |
| --- | ---: | ---: | ---: |
| Candidate limit | 0.992–1.000 | 0.991–1.000 | 0.993–1.000 |
| Ordering rule | 0.998–1.000 | 0.984–1.000 | 0.995–1.009 |
| Strict ID order | 0.998–1.000 | 0.997–1.000 | 0.996–1.001 |
| Partial visit | 0.999–1.003 | 1.000–1.002 | 0.992–1.009 |
| All grouped operations | 0.989–1.017 | 0.984–1.016 | 0.995–1.018 |

When every ID was filtered and the source then declined the posting,
the ordering rule alone measured 1.000×, 0.984× and 1.003×
across the three sets of runs. Switching all grouped operations on that
walk measured 0.989×, 0.984× and 1.005×. The small slowdown did not
persist in the longer samples. The separate executable also permits
differences in code layout.

The candidate limit in `first` consistently trailed Rust at 0.992×,
0.991× and 0.993×. This walk keeps only the middle of three IDs at
a cap of one. In the longer samples Rust took 142.18 ns per walk and
Makoto took 143.26 ns. The complete counts isolating this decision
measured 0.999–1.001× in the full suite.

### Complete counts

The [queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/leaf.rs)
use a 64-document collection with four interleaved buckets of 16 IDs.
The [test source](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/stored.rs)
serves copies of the exported field dictionaries. The oracle clears
the indexes, disables learning and scans the documents. Both the
page and count must match it before timing. Tests also verify posting
visits, document reads, failure one candidate below the required cap
and rejection when the source declines after lending.

- `range` visits buckets 1 and 2. `list` requests `[3, 1, 3, 99]`.
  Both produce 32 IDs. Repeated operands contribute only one posting.
- `restrict` retains six of the 24 IDs in the second posting.
  `subset` visits 48 IDs after a 24-ID restriction and retains 18.
- `absent` succeeds at cap zero. `fallback` declines the existence
  lookup before lending any IDs, then returns all 64 resident matches.

| Shape | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| absent | 965.5 | 966.8 | 1.001 | 1.002 |
| contains | 3727.9 | 3732.4 | 1.000 | 1.000 |
| equal | 2656.9 | 2656.9 | 1.001 | 1.000 |
| fallback | 941.4 | 940.1 | 1.003 | 1.002 |
| filtered | 4806.6 | 4804.0 | 1.001 | 1.000 |
| list | 5668.6 | 5667.3 | 1.000 | 1.000 |
| range | 10576.2 | 10533.2 | 1.000 | 1.001 |
| restrict | 4625.7 | 4604.8 | 1.000 | 1.000 |
| single | 1063.1 | 1063.8 | 0.999 | 1.001 |
| subset | 8694.7 | 8672.5 | 1.001 | 1.000 |

## Verification

Regeneration replays [posting contracts](../../crates/kasumi-query/makoto/posting/src/posting.spec.mkt)
and [ID contracts](../../crates/kasumi-query/makoto/rank/src/rank.spec.mkt),
checks mutated functions, verifies both releases and rebuilds with their locks.
The rank contract specifies equality and empty-input properties. The
[Lean proof](../../verification/lean/Kasumi/GroupLeaf.lean) also checks the
lexicographic byte comparison and the four decisions in all 16 policy
combinations. The [source checks](../../verification/lean/scripts/group_leaf.py)
cover the callback sequence and generated functions. The model assumes
resolved fields, order-preserving ID ranks, a source honoring callback
failures and the stated workspace behavior. See the
[proof boundary](../../verification/lean/README.md#proof-boundary).

## Reproduce

The host was an Apple M2 Ultra running macOS 27.3 and Rust 1.97.1.
The [paired harness](../../crates/kasumi-query/src/paired_bench.rs)
discards four warm-up pairs and alternates call order for 30 measured
pairs. The tables use the median of seven process medians. The seven
single-threaded full suites ran concurrently on a heavily loaded host.
The focused runs repeated sequentially alongside them. The seven
longer samples ran concurrently in a separate executable. Thread CPU
time excludes scheduler delays. The query timings exclude index
construction, dictionary export, disk I/O and network traffic.

From the Kasumi root with [the Makoto tools](../../crates/kasumi-query/makoto/README.md#reproduce)
on the path, use the following commands or the [full suite recipe](README.md#reproduce).

```sh
set -eu
export KAMOTSU_EVIDENCE_CACHE=off
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
python3 -B crates/kasumi-query/makoto/regenerate.py --posting
python3 -B crates/kasumi-query/makoto/regenerate.py --rank
python3 -B verification/lean/check.py
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_leaf -- --ignored --nocapture --test-threads=1 >"target/leaf-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --leaf target/leaf-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --leaf
python3 -B benchmarks/makoto-port/summarize.py --leaf --clock wall
python3 -B benchmarks/makoto-port/summarize.py --leaf-replay
python3 -B benchmarks/makoto-port/summarize.py --before-leaf
```

To regenerate the longer walk samples, run the following in a disposable
copy of the same source tree with the feature and profile settings above.

```sh
set -eu
git apply benchmarks/makoto-port/leaf-long.patch
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_leaf_walks -- --ignored --nocapture --test-threads=1 >"target/leaf-long-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --leaf-long target/leaf-long-[1-7].log
```
