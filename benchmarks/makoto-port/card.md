# Cardinality estimates in Kasumi

The [archived suite](before-conjunct.txt) measured **0.999–1.002× Rust**
across 25 resident count comparisons switching one decision at a time.
A [focused repeat](card-replay.txt) measured **0.999–1.001×**.
Switching all grouped operations together measured **0.998–1.001×**
in the suite and **0.999–1.001×** in the repeat.

This report records the earlier compiler. Use `summarize.py --before-conjunct`
to replay the archived suite. The [new measurements](conjunct.md#compiler-changes)
cover the optimized minimum and existence selector.

Each ratio divides Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Ranges show the smallest and largest
case medians. Small differences around one can reflect timing noise.
The [216 comparisons](README.md#cardinality-estimates) include 118
scalar cases, 62 prepared estimates and 36 resident counts.

## What changed

The opt-in `makoto-counts` path for
[`Structured::estimate`](../../crates/kasumi-query/src/structured.rs)
uses [two new Makoto helpers](../../crates/kasumi-query/makoto/sparse/src/sparse.mkt)
and [two existing posting helpers](../../crates/kasumi-query/makoto/posting/src/posting.mkt).
The [binding](../../crates/kasumi-query/src/structured/sparse/card.rs)
exposes seven independent controls. Rust retains the tree, fallible
lookups, distinction between unknown and known counts, and iteration
order. The default build keeps all seven Rust decisions.

- **AND** takes the minimum of known estimates. An unknown child is
  skipped. Even after a zero, later children can still return errors.
- **OR** adds each known estimate with saturation and caps the completed
  sum at the universe. An unknown child stops the walk immediately.
  Reaching the universe alone cannot end the walk.
- **IN** sums posting lengths with saturation, including repeats.
  Looking up a six-ID posting three times estimates 18 in the
  16-document fixture. Execution still deduplicates matching IDs.
- **Existence** selects one count source before reading any count.
  The present count passes through unchanged. The resident missing
  count is capped by the universe. A nonresident estimate subtracts
  the present count from the universe with a floor of zero.

## Seven decisions against Rust

The inline and C columns compare each export with its own Rust
expression. The other columns use the inline implementation in the
planner. Each row switches only the named call site, even where
multiple sites share the same arithmetic.

### Full suite

| Decision | Inline | C | Prepared estimate | Resident count |
| --- | ---: | ---: | ---: | ---: |
| Conjunction minimum | 0.999–1.000 | 0.432–0.542 | 0.998–1.005 | 0.999–1.000 |
| Disjunction sum | 1.000 | 0.430–0.500 | 0.999–1.001 | 0.999–1.001 |
| Disjunction cap | 1.000–1.001 | 0.431–0.792 | 0.977–0.999 | 0.999–1.002 |
| IN sum | 0.999–1.000 | 0.430–0.479 | 1.000–1.002 | 0.999–1.001 |
| Existence source | 0.768–0.937 | 0.463–0.464 | 0.988–1.015 | 0.999–1.001 |
| Resident missing cap | 0.999–1.001 | 0.430–0.674 | 1.001–1.012 | 1.000–1.001 |
| Nonresident subtraction | 1.000–1.001 | 0.432–0.839 | 1.000–1.003 | 0.999–1.000 |

### Focused repeat

| Decision | Inline | C | Prepared estimate | Resident count |
| --- | ---: | ---: | ---: | ---: |
| Conjunction minimum | 0.999–1.001 | 0.431–0.563 | 0.998–1.001 | 1.000–1.001 |
| Disjunction sum | 0.999–1.000 | 0.430–0.847 | 0.999–1.001 | 1.000–1.001 |
| Disjunction cap | 0.999–1.001 | 0.430–0.646 | 0.977–0.999 | 1.000–1.001 |
| IN sum | 0.999–1.000 | 0.430–0.556 | 1.000 | 1.000–1.001 |
| Existence source | 0.768–0.772 | 0.462–0.836 | 0.988–1.015 | 0.999–1.000 |
| Resident missing cap | 0.999–1.001 | 0.431–0.622 | 1.001–1.010 | 0.999–1.001 |
| Nonresident subtraction | 1.000 | 0.430–0.535 | 1.000 | 1.000–1.001 |

### Inline throughput on mixed inputs

Times are thread CPU nanoseconds per invocation in the full suite.
The two times and paired ratios have separate medians. Use the paired
ratios for comparisons, especially with subnanosecond operations and
work moving between different cores.

| Decision | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| Conjunction minimum | 0.400 | 0.399 | 1.000 | 1.000 |
| Disjunction sum | 0.399 | 0.399 | 1.000 | 1.000 |
| Disjunction cap | 0.399 | 0.400 | 1.000 | 1.001 |
| IN sum | 0.397 | 0.398 | 1.000 | 1.000 |
| Existence source | 0.429 | 0.557 | 0.769 | 0.768 |
| Resident missing cap | 0.400 | 0.401 | 0.999 | 1.000 |
| Nonresident subtraction | 0.397 | 0.397 | 1.000 | 1.000 |

The [scalar tests](../../crates/kasumi-query/src/structured/sparse/card/kernels.rs)
check every pairing of 264 lengths against wider arithmetic and
all 65,536 pairs of byte flags against the route table. Timed batches
perform 32 passes over 4,096 inputs. The C cases include the external
call. Production uses the inline version.

## Combined results

The combined control switches the full `Counts` group back to Rust,
including previously ported operations reached on the same path.
Test-only selectors and instrumentation run on both sides. Numeric
differences here can include planner work outside the seven decisions.

| Workload | Full ratio | Repeat ratio |
| --- | ---: | ---: |
| Prepared walks | 0.988–1.015 | 0.998–1.015 |
| Resident queries | 0.998–1.001 | 0.999–1.001 |

### Prepared estimates

The [prepared fixture](../../crates/kasumi-query/src/structured/sparse/card_walks.rs)
uses 16 IDs. Postings have lengths one, three and six, with two nulls
and four missing fields. For 14 candidates the resident missing
posting gives four and the nonresident estimate gives two. The
same nested AND therefore estimates seven or five. Invalid inputs
check whether the first error or an earlier unknown stops evaluation.
Each batch performs 512 estimates over prepared nodes.

An empty OR runs only the final cap. Switching just that site
measured 0.977× Rust in the suite
and 0.977× in the repeat. The
mixed scalar cap measured 1.000× in the
suite. Timing the walk includes dispatch and test instrumentation
even when the child list is empty.

| Shape | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| absent | 26.6 | 26.9 | 0.988 | 0.998 |
| complete | 32.5 | 32.6 | 0.999 | 0.999 |
| duplicates | 161.7 | 161.4 | 1.000 | 1.000 |
| empty_or | 14.3 | 14.3 | 1.000 | 1.000 |
| exact | 258.2 | 258.3 | 0.998 | 0.998 |
| miss | 116.3 | 116.2 | 1.002 | 1.000 |
| missing | 34.9 | 35.0 | 1.000 | 1.000 |
| missing_cap | 34.9 | 35.0 | 1.001 | 1.000 |
| nested | 290.5 | 289.8 | 0.998 | 1.000 |
| nulls | 126.4 | 126.5 | 1.000 | 1.002 |
| over | 189.0 | 189.4 | 0.998 | 0.999 |
| present | 22.3 | 22.1 | 1.015 | 1.015 |
| present_subset | 22.3 | 22.0 | 1.013 | 1.015 |
| replace | 113.7 | 113.7 | 1.001 | 1.000 |
| retain | 112.2 | 112.3 | 1.000 | 1.000 |
| saturate | 26.6 | 27.0 | 0.988 | 1.010 |
| skip | 168.0 | 168.2 | 0.999 | 1.001 |
| stored_nested | 288.9 | 289.5 | 0.998 | 0.998 |
| tie | 270.4 | 271.6 | 1.000 | 1.000 |
| under | 126.4 | 126.5 | 0.998 | 0.998 |
| unknown | 75.8 | 75.8 | 1.001 | 0.999 |
| zero | 120.4 | 120.2 | 1.000 | 1.005 |

### Resident counts

The [query fixture](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/card.rs)
has 64 documents with 16 missing tag arrays. Its unknown OR case
adds three postings of length 24, then encounters an unknown child.
Neither the subsequent IN lookup nor the final cap should run.
The mixed case runs all seven decisions. A stored planning attempt
precedes resident fallback, so both missing routes execute without
storage I/O.

Before timing, the test compares pages and counts with a full scan
over a copy with indexes and learning disabled. It checks exact read
order for pages, no document reads for counts, and failure with no
reads or retained workspace when the candidate budget drops by one.
Each timed batch executes 32 resident counts.

| Shape | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| capped | 4852.9 | 4839.8 | 1.000 | 1.001 |
| duplicate | 2150.4 | 2144.5 | 0.998 | 0.999 |
| miss | 2375.7 | 2373.0 | 1.001 | 1.000 |
| missing | 2208.3 | 2205.7 | 1.001 | 1.001 |
| mixed | 5466.1 | 5451.8 | 1.001 | 1.000 |
| nested | 3405.6 | 3417.3 | 1.001 | 1.001 |
| overlap | 3620.4 | 3617.2 | 1.000 | 1.000 |
| present | 3949.2 | 2593.8 | 1.000 | 1.001 |
| skip | 4675.1 | 4681.0 | 0.999 | 1.000 |
| unknown | 6472.0 | 6476.6 | 1.001 | 1.000 |
| wide | 22992.2 | 22970.0 | 1.000 | 1.000 |

## Verification

The [sparse package](../../crates/kasumi-query/makoto/sparse/README.md#verification)
replayed 182 obligations, passed 76 examples and rejected 25 source
mutations. The [Lean proof](../../verification/lean/Kasumi/GroupCard.lean)
checks results and consumed prefixes for every implementation mask.
The [source check](../../verification/lean/scripts/group_card.py) includes
70 mutation tests. The proof takes ordered child results, index
availability, scalar lookup outcomes, residency and 64-bit lengths
as inputs. Index correctness and full query execution remain outside
the [proof boundary](../../verification/lean/README.md#proof-boundary).

## Reproduce

The measurements used an Apple M2 Ultra, macOS 27.3 and Rust 1.97.1.
The [harness](../../crates/kasumi-query/src/paired_bench.rs) alternates
order, discards four warm-up pairs and times 30 pairs per case. Each
table takes the median of seven process medians. Up to four full
suites ran concurrently. Seven sequential focused runs used the
same release executable on the shared host. Index construction, disk
and network costs are excluded.

The [full recipe](README.md#reproduce) covers all 3,312 cases.
For the focused set, run from the Kasumi root with the
[Makoto tools](../../crates/kasumi-query/makoto/README.md#reproduce)
on the path.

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
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_card -- --ignored --nocapture --test-threads=1 >"target/card-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --card target/card-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --card
python3 -B benchmarks/makoto-port/summarize.py --card --clock wall
python3 -B benchmarks/makoto-port/summarize.py --card-replay
python3 -B benchmarks/makoto-port/summarize.py --before-card
python3 -B benchmarks/makoto-port/summarize.py --before-conjunct
```

## ARM64 comparison

These observations refer to the earlier generated code. Running the
commands below on the current tree shows the [updated instructions](conjunct.md#arm64-comparison).

The main gap was the existence selector. On mixed flags, the inline
operation measured **0.769× Rust** in the full suite and **0.768×**
in the repeat. When only this decision changed in complete counts,
the ratios were 0.999–1.001 and 0.999–1.000 respectively.

The measured loop loads both flags as Rust `bool` values. Rust computes
`2 - resident` with one `sub` and selects zero when the present
count is wanted. The inline Makoto export compares the resident byte
with zero and conditionally increments one with `cmp` and `cinc`.
Both paths select between that result and zero. The exported
function must handle every byte, including values above one. An
optimization using subtraction would need to preserve that behavior.

To inspect the timing loops in the release binary on this toolchain,
run the following after setting `features` and the Cargo profile above.
The third loop calls the generated C export.

```sh
set -eu
bin=$(cargo test --release --locked --offline -p kasumi-query --features "$features" --lib --no-run --message-format=json |
    python3 -c 'import json, sys
for line in sys.stdin:
    a = json.loads(line)
    if a.get("executable") and a.get("target", {}).get("name") == "kasumi_query":
        print(a["executable"])')
test -n "$bin"
nm -n "$bin" | awk '/paired_bench4timeTbbEh.*card7kernels.*bench_makoto_card_decisions/ {print "0x" $1}' |
while read -r start
do
    xcrun llvm-objdump -d --no-show-raw-insn --start-address="$start" \
        --stop-address="$((start + 256))" "$bin" |
        awk '/bench_makoto_card_decisions.*>:/ || /[[:space:]](ldrb|cmp|sub|cinc|csel|strb|bl)[[:space:]]/ {print}'
done
```

In isolated optimized wrappers the compiler emitted a single body
for each pair of addition, subtraction and route implementations.
Both minima use a compare and conditional select with the operands
swapped. The following check compiles the same inline exports used
by the query path. Inlining into a larger caller can change the
instruction sequence.

```sh
set -eu
mkdir -p target/card-code
cat >target/card-code/compare.rs <<'RS'
#[allow(dead_code)]
mod sparse {
    include!("../../crates/kasumi-query/makoto/sparse/inline.rs");
}

#[allow(dead_code)]
mod posting {
    include!("../../crates/kasumi-query/makoto/posting/inline.rs");
}

#[unsafe(no_mangle)]
pub fn rust_min(x: u64, y: u64) -> u64 { x.min(y) }
#[unsafe(no_mangle)]
pub fn makoto_min(x: u64, y: u64) -> u64 { sparse::makoto_6kasumi_6sparse_minimum(x, y) }
#[unsafe(no_mangle)]
pub fn rust_minus(x: u64, y: u64) -> u64 { x.saturating_sub(y) }
#[unsafe(no_mangle)]
pub fn makoto_minus(x: u64, y: u64) -> u64 { posting::makoto_6kasumi_7posting_minus(x, y) }
#[unsafe(no_mangle)]
pub fn rust_route(wanted: bool, resident: bool) -> u8 {
    if wanted { 0 } else if resident { 1 } else { 2 }
}
#[unsafe(no_mangle)]
pub fn makoto_route(wanted: bool, resident: bool) -> u8 {
    sparse::makoto_6kasumi_6sparse_existence(wanted.into(), resident.into())
}
#[unsafe(no_mangle)]
pub fn rust_add(x: u64, y: u64) -> u64 { x.saturating_add(y) }
#[unsafe(no_mangle)]
pub fn makoto_add(x: u64, y: u64) -> u64 { posting::makoto_6kasumi_7posting_rows(x, y) }
RS
rustc --edition 2024 -O --crate-type lib --emit asm target/card-code/compare.rs \
    -o target/card-code/compare.s
cat target/card-code/compare.s
```
