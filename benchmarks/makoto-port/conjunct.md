# Conjunct ordering and scalar compiler changes

This report records the first ordering implementation. Use
`summarize.py --before-stored` for its full suite. The
[Boolean flag comparison](stored.md#compiler-changes) covers the
later changes to rank comparisons and missing-field estimates.

Across 34 resident count comparisons, switching one ordering decision
at a time measured **0.999–1.002× Rust** in the
[archived suite](before-stored.txt) and **1.000–1.002×** in the
[focused repeat](conjunct-replay.txt). Switching the entire grouped
path measured 0.997–1.001× across 12 queries.

Each ratio divides Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Ranges give the smallest and largest
case medians. Small deviations around one can be timing noise.

## Compiler changes

The Makoto inline Rust emitter recognizes two more forms in checked
Core. Both require pure value arguments, exact operands, matching
branches and the expected return. They apply only in release emission.
The C exports and proof rules are unchanged.

- **Existence selection.** When an early nonzero flag returns zero
  and a second nonzero flag selects the lower of two consecutive byte
  tags, the emitter subtracts the normalized second flag from the larger
  tag. For the tags one and two, this gives `2 - u8::from(resident != 0)`.
  A Rust caller already passing a Boolean can use one subtraction. All
  nonzero bytes, including 255, still select one when the first flag is zero.
- **Minimum.** A scalar comparison choosing its smaller input emits
  `v0.min(v1)`. The planner uses this operation for an OR cap,
  an AND minimum, a resident missing cap and the conjunct budget.
  The empty OR case isolates the cap without visiting any child.

The same minimum pattern occurs in
[`offset::bound`](../../crates/kasumi-query/makoto/offset/src/offset.mkt),
which limits the byte-prefix scan by key width. We regenerated its
inline helper and checked the new expression against the existing
[Lean model](../../verification/lean/scripts/classifier_offset.py).
The four [scalar cases](../../crates/kasumi-query/src/group_counts/classify/offset/kernels.rs)
measured 0.999–1.000× Rust
in the new suite. The mixed case moved from 1.002×
to 0.999×.

### Measured changes

The table compares seven runs of the [previous suite](before-conjunct.txt)
and [previous focused set](card-replay.txt) with the [new suite](before-stored.txt)
and [new focused set](card-conjunct-replay.txt). The same 216 cardinality
cases and batch sizes appear in all four. The planner measurements also
include the new conjunction policy wherever that path is reached.

| Case | Previous suite | Previous repeat | New suite | New repeat |
| --- | ---: | ---: | ---: | ---: |
| Existence, mixed flags | 0.769 | 0.768 | 1.000 | 1.000 |
| Existence, present | 0.937 | 0.768 | 1.000 | 1.001 |
| Existence, missing | 0.768 | 0.768 | 1.000 | 1.001 |
| Minimum, zero | 1.000 | 1.000 | 1.000 | 0.999 |
| Minimum, mixed | 1.000 | 1.001 | 1.001 | 1.000 |
| Empty OR, cap only | 0.977 | 0.977 | 1.000 | 1.000 |
| Empty OR, combined | 1.000 | 1.000 | 1.000 | 1.000 |
| Completed OR, sum below universe | 0.998 | 0.997 | 1.000 | 1.001 |
| Completed OR, sum at universe | 0.999 | 0.998 | 1.000 | 1.000 |
| Completed OR, sum over universe | 0.999 | 0.999 | 1.000 | 1.000 |

Switching only the existence selector across nine prepared estimates
measured 0.977–1.016× in the new suite and 0.974–1.000×
in the repeat. The stored absence path measured 0.977×
and 0.974× respectively. Across the three
resident counts that isolate the selector, ratios were
0.999–1.000× and 1.000–1.001×.

The [standalone comparison](card-compiler.rs) keeps the two previous
function bodies and calls the new exports in one executable. Each
version runs against the same Rust expression. The cap here is a
scalar minimum. The prepared empty OR above runs the real estimator.

| Scalar input | Previous ratio | New ratio |
| --- | ---: | ---: |
| route_present | 0.773 | 1.000 |
| route_stored | 0.774 | 0.999 |
| route_missing | 0.771 | 1.002 |
| route_absent | 0.769 | 1.007 |
| route_mixed | 0.774 | 1.001 |
| cap_zero | 0.998 | 0.999 |
| cap_empty | 1.000 | 1.000 |
| cap_below | 1.001 | 1.000 |
| cap_equal | 1.000 | 1.000 |
| cap_above | 0.993 | 1.001 |
| cap_high | 1.002 | 1.000 |
| cap_wide | 0.999 | 1.000 |
| cap_last | 1.002 | 1.000 |
| cap_mixed | 1.006 | 1.000 |

The [raw compiler timings](card-compiler.txt) use 131,072 invocations per
batch. See the [ARM64 comparison](#arm64-comparison) for the effect of
inlining in the benchmark executable.

## Three ordering decisions against Rust

With `makoto-counts`, [`Structured::conjunct_order`](../../crates/kasumi-query/src/structured.rs)
uses a [binding](../../crates/kasumi-query/src/structured/sparse/conjunct.rs)
for the [Makoto functions](../../crates/kasumi-query/makoto/sparse/src/sparse.mkt).
The default build keeps the Rust decisions.

1. **Pass selection.** Direct range leaves run in the second pass.
   Every other child, including a nested expression with ranges,
   runs in the first pass. Both passes preserve source order.
2. **Budget minimum.** Start at the universe size. A known estimate
   tightens the remaining budget by taking the minimum. Unknown children
   leave it unchanged. Even a zero budget must allow later errors.
3. **Rank comparison.** Sort the triples by unknown flag, size and
   original position. Every known size precedes unknowns, including
   the largest machine word. Position breaks ties across passes.

Rust still owns the nodes, fallible estimates, allocation and unstable
sort. The [144 cases](README.md#conjunct-ordering) include 46 scalar
comparisons, 52 prepared plans and 46 complete resident counts.
Only the decision in the row switches to Rust. Inline and C columns
compare the exports directly with Rust. The caller uses inline code.
The C timings include the external call.

### Full suite

| Decision | Inline | C | Prepared plan | Resident count |
| --- | ---: | ---: | ---: | ---: |
| Pass selection | 0.999–1.000 | 0.450–0.458 | 0.999–1.004 | 0.999–1.002 |
| Budget minimum | 0.999–1.001 | 0.433–0.824 | 0.999–1.004 | 0.999–1.002 |
| Rank comparison | 0.982–1.360 | 0.325–0.644 | 0.997–1.012 | 1.000–1.002 |

### Focused repeat

| Decision | Inline | C | Prepared plan | Resident count |
| --- | ---: | ---: | ---: | ---: |
| Pass selection | 0.999–1.000 | 0.450–0.457 | 0.999–1.041 | 1.000–1.001 |
| Budget minimum | 0.999–1.001 | 0.431–0.584 | 1.000–1.004 | 1.001–1.002 |
| Rank comparison | 0.904–1.364 | 0.325–0.643 | 0.995–1.012 | 1.000–1.002 |

### Inline throughput on mixed inputs

Time columns give median thread CPU nanoseconds per operation in the
full suite. The two time columns and the paired ratio are summarized
independently. Dividing the time columns can give a different ratio
when the scheduler moves a process between cores.

| Decision | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| Pass selection | 0.416 | 0.417 | 0.999 | 1.000 |
| Budget minimum | 0.400 | 0.403 | 1.000 | 1.000 |
| Rank comparison | 1.114 | 1.017 | 1.102 | 1.104 |

### Rank comparison by input

The mixed stream combines all eight shapes. When the unknown flags
differ, the comparison can return immediately. Equal sizes require the
source position. Individual cases can therefore have different costs,
even when the full count timings are close.

| Left and right rank | Full ratio | Repeat ratio |
| --- | ---: | ---: |
| Known before unknown | 1.007 | 1.008 |
| Unknown after known | 1.018 | 0.904 |
| Smaller size | 1.360 | 1.364 |
| Larger size | 1.139 | 1.137 |
| Earlier tied position | 1.029 | 1.030 |
| Later tied position | 0.984 | 0.984 |
| Identical rank | 0.982 | 0.983 |
| Two unknowns, later position | 0.982 | 0.982 |

The [scalar tests](../../crates/kasumi-query/src/structured/sparse/conjunct/kernels.rs)
cover all 65,536 pairs of flag bytes. The comparison tests also cross
162 ranks containing both flags, word boundaries, the estimate cap
and equal positions. The timed loops run 32 passes over 4,096 inputs.

## Combined results

The combined `Counts` control switches all grouped operations reached
by each fixture, including earlier ports. The test build checks the
set of reached decisions before timing and includes the selector and
observation overhead on both sides.

| Workload | Full ratio | Repeat ratio |
| --- | ---: | ---: |
| Prepared walks | 0.998–1.012 | 0.996–1.032 |
| Resident queries | 0.997–1.001 | 0.999–1.002 |

### Prepared plans

Each batch orders 128 plans on a [prepared index](../../crates/kasumi-query/src/structured/sparse/conjunct_walks.rs)
with posting lengths 1, 3, 2, 10, 1 and 4. The wide case orders
64 children and checks the result against a stable sort using
independent expected ranks. A single child requires no comparison.
A list of only unknowns never updates the budget. Separate error
tests check the first failed lookup when the budget is zero.

| Shape | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| deferred | 298.5 | 298.2 | 1.004 | 1.003 |
| interleaved | 662.6 | 668.0 | 0.998 | 0.999 |
| maximum | 348.5 | 346.7 | 1.012 | 1.008 |
| nested | 484.5 | 481.6 | 1.002 | 1.000 |
| retain | 931.8 | 537.6 | 1.006 | 1.008 |
| reverse | 424.2 | 426.6 | 0.998 | 0.996 |
| single_range | 180.8 | 179.4 | 1.006 | 1.002 |
| single_unknown | 39.7 | 39.7 | 1.000 | 1.032 |
| sorted | 386.7 | 383.6 | 1.006 | 1.005 |
| ties | 604.2 | 603.2 | 1.004 | 1.007 |
| tighten | 550.1 | 546.2 | 1.005 | 1.002 |
| unknowns | 94.7 | 93.8 | 1.009 | 1.016 |
| wide | 5133.5 | 5119.6 | 1.002 | 1.001 |
| zero | 433.3 | 430.3 | 1.006 | 1.007 |

### Resident counts

The [64-document fixture](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/conjunct.rs)
compares pages and counts against a scan with indexes and learning
disabled. It checks precise read order, range walk limits and cleanup
after a candidate budget failure. Each timed batch executes 32 counts.

The range and IN list tie at four. The list repeats one ID, so putting
it first charges three candidates and the subsequent range reads those
three documents. Putting the range first charges four. Reversing two
unestimated complements changes the first charge from 40 to 32 while
preserving the same result.

| Shape | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| broad | 3407.5 | 3375.7 | 1.001 | 1.001 |
| list_tie | 3694.0 | 3720.7 | 0.999 | 1.001 |
| many | 30678.4 | 30676.4 | 1.001 | 1.000 |
| mixed | 6629.5 | 6584.0 | 1.001 | 1.000 |
| ordered | 1876.3 | 1875.6 | 1.001 | 1.001 |
| range_tie | 2972.0 | 2966.1 | 0.999 | 0.999 |
| ranges | 3944.0 | 3936.2 | 1.001 | 1.001 |
| reverse | 1905.0 | 1907.5 | 0.999 | 1.001 |
| short | 2725.9 | 2725.2 | 1.000 | 1.002 |
| swapped | 5825.5 | 5857.4 | 0.997 | 0.999 |
| unknown | 1999.3 | 1992.2 | 1.000 | 1.000 |
| unknowns | 6561.2 | 6618.5 | 1.000 | 1.001 |

## Verification

The [sparse contracts](../../crates/kasumi-query/makoto/sparse/README.md#verification)
have 256 obligations, 91 examples and 34 negative controls. The
[Lean proof](../../verification/lean/Kasumi/GroupConjunct.lean) and
[source checks](../../verification/lean/scripts/group_conjunct.py)
cover all implementation masks, the sequence of child positions and
budgets, the first error and the unique ordered permutation. They take
the direct range classification and child estimate functions as inputs.
The [proof boundary](../../verification/lean/README.md#proof-boundary)
includes the 64-bit host assumption and leaves the implementation of
the sort, allocation and index correctness to the caller.

## Reproduce

The host ran macOS 27.3 and Rust 1.97.1 on an Apple M2 Ultra. The
[paired harness](../../crates/kasumi-query/src/paired_bench.rs)
alternates order, discards four warm-up pairs and measures 30 pairs.
Tables take the median of seven process medians. Up to four full
suites ran concurrently, with each focused set repeated sequentially
using the same executable. Other work shared the host. The query
times exclude index construction, disk and network I/O.

The [full recipe](README.md#reproduce) includes the 3,456 cases in this report. For the
focused comparisons run from the Kasumi root with the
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
    for part in conjunct card
    do
        cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
            "bench_makoto_$part" -- --ignored --nocapture --test-threads=1 >"target/$part-$i.log" 2>&1
    done
done
python3 -B benchmarks/makoto-port/summarize.py --conjunct target/conjunct-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --card target/card-[1-7].log
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --test -C lto=off -C codegen-units=16 \
    --extern libc="$(ls "$out"/deps/liblibc-*.rlib | head -1)" \
    benchmarks/makoto-port/card-compiler.rs -o target/card-compiler
for i in 1 2 3 4 5 6 7
do
    target/card-compiler --nocapture --test-threads=1 >"target/control-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --card-compiler target/control-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --conjunct
python3 -B benchmarks/makoto-port/summarize.py --conjunct --clock wall
python3 -B benchmarks/makoto-port/summarize.py --conjunct-replay
python3 -B benchmarks/makoto-port/summarize.py --card-compiler
python3 -B benchmarks/makoto-port/summarize.py --card-conjunct-replay
python3 -B benchmarks/makoto-port/summarize.py --before-conjunct
python3 -B benchmarks/makoto-port/summarize.py --before-stored
```

## ARM64 comparison

The following observations refer to the archived build. Running
the commands on the current tree shows the [later code](stored.md#arm64-comparison).

In the previous paired executable, Rust computed `2 - resident` by
subtraction while the inline byte selector used a comparison and
conditional increment. Both timed implementations now subtract.

The previous OR arm kept two paths for the minimum, with reversed
operands and a test selector between them. The new executable uses
one compare and conditional select when the child list is nonempty.
An empty list returns zero directly and still records that it reached
the cap. The removed selector was specific to the benchmark. The
measured improvement on an empty OR does not imply the same reduction
in production latency.

With the same profile and feature settings, inspect the test executable
using the following commands. Rust can merge equivalent timing loops
and reorder blocks across builds.

```sh
bin=$(cargo test --release --locked --offline -p kasumi-query --features "$features" --lib --no-run --message-format=json |
    python3 -c 'import json, sys
for line in sys.stdin:
    a = json.loads(line)
    if a.get("executable") and a.get("target", {}).get("name") == "kasumi_query":
        print(a["executable"])')
test -n "$bin"
set -- "$bin"
set -eu
bin=$1
nm -n "$bin" | awk '/10Structured8estimate$|paired_bench4timeTbbEh.*card7kernels.*bench_makoto_card_decisions/ {print "0x" $1, $3}' |
while read -r start symbol
do
    case "$symbol" in
        *10Structured8estimate) size=2600 ;;
        *) size=256 ;;
    esac
    echo "$symbol"
    xcrun llvm-objdump -d --no-show-raw-insn --start-address="$start" \
        --stop-address="$((start + size))" "$bin" | sed 's/ <.*//'
done
```
