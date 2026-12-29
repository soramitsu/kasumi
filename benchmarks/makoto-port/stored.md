# Stored posting candidates and Boolean compiler inputs

This report covers the stored candidate implementation before
[leaf validation](leaf.md). Use `summarize.py --before-leaf` to
reproduce its archived tables.

Kasumi ran 12 count queries with a source serving exported field
postings. Switching one decision at a time measured **1.000–1.001× Rust**
in the [suite](before-leaf.txt) and **0.999–1.002×** in the
[focused repeat](stored-replay.txt). Switching all grouped operations
together measured 0.999–1.001× and 0.999–1.002× respectively.

Ratios divide Rust thread CPU time by Makoto thread CPU time. **Above
one favors Makoto.** Ranges give the lowest and highest case medians.
Small differences near one can reflect timing noise.

## Compiler changes

The Makoto release compiler now offers two extra inline Rust functions
when the checked Core matches a complete pattern. The original byte
functions and C ABI remain available. The optimizations use the types,
comparisons, operands, branch results and return values in the body.

### Unknown ranks

The ordered inputs are two records, each with a leading byte flag
and one or more integer keys. The [planner](../../crates/kasumi-query/src/structured/sparse/conjunct.rs)
knows that its two flags are Booleans. It can use the generated
[`flag_order_` function](../../crates/kasumi-query/makoto/sparse/inline.rs)
to return a native `Ordering`. Rust tuple comparison resolves unequal
flags first and orders the remaining keys on ties. The compiler
recognizes two to twelve fields, including the flag. A known maximum still
sorts before an unknown estimate. Two unknowns compare their source
positions when their sizes tie.

The flag specialization represents only byte values zero and one.
The public byte function still orders 1 before 2. Tests cross all
65,536 flag byte pairs and compare 162 complete ranks pairwise.

| Comparison | Previous suite | Previous repeat | New suite | New repeat |
| --- | ---: | ---: | ---: | ---: |
| Known before unknown | 1.007 | 1.006 | 1.000 | 1.000 |
| Unknown after known | 1.018 | 0.905 | 0.999 | 1.000 |
| Smaller size | 1.360 | 1.361 | 1.000 | 1.000 |
| Larger size | 1.139 | 1.139 | 1.001 | 1.000 |
| Earlier position | 1.029 | 1.030 | 1.001 | 1.000 |
| Later position | 0.984 | 0.984 | 1.000 | 1.000 |
| Equal triples | 0.982 | 0.982 | 1.000 | 1.000 |
| Two unknowns, different positions | 0.982 | 0.984 | 1.001 | 0.999 |
| Mixed ranks | 1.102 | 1.101 | 1.000 | 1.000 |

The previous executable gave different results for an unknown on the
left depending on the run. It measured 1.018× in the full suite and
0.905× in the focused repeat. The new executable matched Rust in
both runs, giving up the earlier advantage on mixed ranks and unequal
sizes. The [single-executable control](#both-interfaces-in-one-executable)
also compares the two implementations with the same compiler build.

### Missing-field estimates

The [estimator](../../crates/kasumi-query/src/structured/sparse/card.rs)
branches on a three-way choice. A request for present fields uses
the present count. A request for missing fields uses a missing-key
posting in the resident index or subtracts the present count from the
stored universe, flooring at zero. A Boolean `flags_` function keeps
the two tests visible to a caller that immediately branches on the
tag. Here every nonzero input byte represents true. The byte function
retains its subtraction for callers that consume the numeric result.

| Case | Previous suite | Previous repeat | New suite | New repeat |
| --- | ---: | ---: | ---: | ---: |
| Mixed flags, scalar | 1.000 | 1.005 | 1.000 | 1.000 |
| Present count | 1.000 | 1.000 | 1.000 | 1.000 |
| Missing, resident | 0.982 | 0.983 | 1.000 | 1.000 |
| Missing, resident with cap | 0.983 | 0.983 | 1.001 | 1.000 |
| Missing, no entries | 1.016 | 1.026 | 1.000 | 1.000 |
| Missing, stored | 0.977 | 0.974 | 1.000 | 1.000 |
| Missing, stored with floor | 0.977 | 0.974 | 1.000 | 1.000 |
| Stored, all decisions | 0.989 | 0.987 | 1.013 | 1.013 |
| Resident, all decisions | 0.993 | 0.993 | 1.010 | 1.009 |
| Empty OR cap | 1.000 | 1.000 | 1.000 | 1.000 |

The previous and new focused runs use the same 360 cases and batch
sizes. See the [previous timings](flag-before.txt), [new timings](flag-after.txt)
and [previous full suite](before-stored.txt). The complete query
controls that isolate rank comparison measured
1.000–1.001× in the new focused runs.
The three controls that isolate existence selection measured
1.001–1.002×. The full builds include the
stored candidate changes as well. The scalar and prepared estimate
controls do not call the new stored posting policy.

### Both interfaces in one executable

The [control](flag-control.rs) compares the existing byte entries
and the new Boolean entries against identical Rust operations in the
same executable. It times 131,072 calls per batch. The two entry points
come from one generated library. Code layout and the inlining context
can affect an individual case. See the [raw results](flag-control.txt).

| Case | Byte ratio | Boolean ratio |
| --- | ---: | ---: |
| compare_known | 1.002 | 1.000 |
| compare_unknown | 0.752 | 1.000 |
| compare_less | 0.999 | 1.000 |
| compare_more | 0.999 | 1.000 |
| compare_first | 0.807 | 1.000 |
| compare_later | 0.806 | 0.999 |
| compare_equal | 0.808 | 1.000 |
| compare_both | 0.809 | 0.998 |
| compare_mixed | 1.169 | 1.000 |
| route_present | 1.000 | 1.000 |
| route_stored | 1.000 | 1.000 |
| route_missing | 1.000 | 1.000 |
| route_absent | 1.000 | 1.000 |
| route_mixed | 1.000 | 1.000 |

## Stored candidates

With `makoto-counts`, [`Structured::stored_candidates`](../../crates/kasumi-query/src/structured.rs)
uses the [stored posting policy](../../crates/kasumi-query/src/structured/posting/stored.rs).
The default build uses Rust. Two [checked Makoto functions](../../crates/kasumi-query/makoto/posting/src/posting.mkt)
implement three decisions.

1. **Intersection stop.** After the next child succeeds, release the
   previous survivors. Stop if the new survivor set is empty. A later
   unsupported field cannot force fallback after that stop.
2. **Posting adoption.** Take ownership of the next posting while
   the union is empty. Leading empty postings keep this path available.
   A later unavailable child discards the partial union.
3. **New ID capacity.** After cancellation and membership checks, a
   distinct ID fits exactly when the current size is below the cap.
   This admits the last available slot without incrementing a maximum
   word. A duplicate ID at the cap needs no new slot.

Rust still owns recursion, the ID sets, cancellation, memory accounting
and calls to the selected source. The [109 comparisons](README.md#stored-candidates)
include 38 scalar cases, 38 prepared walks and 33 complete queries.
Each isolated control runs only when the test observed that decision.
The C column includes the external call. Kasumi uses the inline functions.

### Full suite

| Decision | Inline | C | Prepared walk | Complete count |
| --- | ---: | ---: | ---: | ---: |
| Intersection stop | 0.999–1.001 | 0.457–0.458 | 0.997–1.000 | 1.000–1.001 |
| Posting adoption | 1.000 | 0.456–0.457 | 0.999–1.001 | 1.000–1.001 |
| New ID capacity | 0.999–1.000 | 0.430–0.678 | 0.999–1.000 | 1.000–1.001 |

### Focused repeat

| Decision | Inline | C | Prepared walk | Complete count |
| --- | ---: | ---: | ---: | ---: |
| Intersection stop | 0.999–1.000 | 0.456–0.461 | 0.998–1.000 | 0.999–1.001 |
| Posting adoption | 1.000 | 0.456–0.458 | 0.995–1.001 | 1.000–1.001 |
| New ID capacity | 0.999–1.000 | 0.431–0.535 | 0.999–1.001 | 1.000–1.002 |

### Mixed scalar inputs

The [scalar tests](../../crates/kasumi-query/src/structured/posting/kernels/stored.rs)
include empty sets, exact fits, excess and maximum lengths. Each
timed batch runs 32 passes over 4,096 values. Time columns throughout
give median thread CPU nanoseconds per operation in the suite. Times
and paired ratios are summarized independently, so dividing time
columns can give a different ratio.

| Decision | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| Intersection stop | 0.420 | 0.420 | 1.000 | 1.000 |
| Posting adoption | 0.422 | 0.421 | 1.000 | 1.000 |
| New ID capacity | 0.400 | 0.399 | 1.000 | 0.999 |

### Combined controls

These rows switch all grouped operations encountered by the fixture,
including previously ported components. The paired test selector
and reachability checks apply on both sides.

| Workload | Full ratio | Repeat ratio |
| --- | ---: | ---: |
| Prepared walks | 0.999–1.002 | 0.998–1.002 |
| Complete queries | 0.999–1.001 | 0.999–1.002 |

### Prepared walks

Each batch performs 32 [walks](../../crates/kasumi-query/src/structured/posting/stored_walks.rs)
over a source with 16 possible IDs. There are no resident IDs. The tests
check exact output sets, cancellation polls, retained and peak bytes,
limits one byte and one ID short, partial availability, unordered
postings and source failures.

| Shape | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| and_fallback | 696.6 | 695.3 | 1.001 | 1.000 |
| disjoint | 1449.2 | 1447.9 | 1.000 | 1.000 |
| duplicate | 1250.6 | 1251.3 | 1.000 | 1.000 |
| early | 420.6 | 420.6 | 1.000 | 1.000 |
| empty | 126.3 | 125.0 | 1.000 | 1.000 |
| first | 638.0 | 640.6 | 1.000 | 0.998 |
| hits | 1667.3 | 1652.3 | 1.000 | 1.000 |
| late | 861.3 | 859.4 | 1.002 | 1.002 |
| mixed | 2419.3 | 2414.1 | 1.001 | 1.001 |
| nested | 1770.2 | 1770.2 | 1.000 | 1.001 |
| or_fallback | 1369.8 | 1367.2 | 0.999 | 1.000 |
| overlap | 1308.6 | 1304.7 | 1.000 | 1.000 |
| restricted | 1475.3 | 1474.6 | 0.999 | 1.001 |
| reverse | 1419.3 | 1423.8 | 1.001 | 1.000 |
| subset | 1780.0 | 1784.5 | 1.000 | 0.999 |

### Complete queries

Each batch executes 32 [count queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/stored.rs)
on a 64-document fixture. The source uses in-memory dictionaries
exported before timing. The tests compare pages and counts with a
full scan after removing the indexes and disabling learning. They
check the exact posting visits and document reads, including failure
one ID below the candidate cap.

- In `halt`, the first two postings have no common IDs. The unsupported
  third field is never read.
- In `overlap`, three 24-ID postings produce 32 distinct IDs. The
  final posting contributes no new IDs at the exact cap.
- In `fallback`, the source declines a field after supplying four IDs.
  The planner releases that result and restarts on the resident indexes.

| Shape | Rust ns | Makoto ns | Full ratio | Repeat ratio |
| --- | ---: | ---: | ---: | ---: |
| all | 14634.1 | 14622.4 | 1.000 | 1.000 |
| fallback | 2227.9 | 2223.3 | 1.000 | 1.000 |
| first | 5961.6 | 5957.7 | 1.001 | 1.002 |
| grow | 3668.0 | 3660.2 | 1.001 | 1.001 |
| halt | 2220.1 | 2221.4 | 0.999 | 1.002 |
| leading | 1981.8 | 1987.0 | 1.001 | 0.999 |
| nested | 7500.0 | 7516.3 | 1.000 | 1.001 |
| overlap | 11729.2 | 11699.2 | 1.001 | 0.999 |
| restrict | 4168.0 | 4166.0 | 1.000 | 0.999 |
| shared | 3978.5 | 3985.0 | 1.000 | 1.000 |
| subset | 9808.6 | 9806.0 | 1.001 | 1.000 |
| survive | 6575.5 | 6574.2 | 1.000 | 1.000 |

## Verification

The [stored candidate proof](../../verification/lean/Kasumi/GroupStored.lean)
and [source checks](../../verification/lean/scripts/group_stored.py)
cover all eight policy choices, intersection stops, successful merges,
fallback and the order of cancellation, duplicate and capacity checks.
The [proof boundary](../../verification/lean/README.md#proof-boundary)
includes the assumptions on child results and valid workspace release.
The [rank proof](../../verification/lean/Kasumi/GroupConjunct.lean)
and [selector proof](../../verification/lean/Kasumi/GroupCard.lean)
connect the Boolean entries to the earlier byte results. Regeneration
checks the [sparse](../../crates/kasumi-query/makoto/sparse/README.md#verification)
and [posting](../../crates/kasumi-query/makoto/posting/README.md#verification)
exports against verified releases.

## Reproduce

The host ran macOS 27.3 and Rust 1.97.1 on an Apple M2 Ultra.
The [harness](../../crates/kasumi-query/src/paired_bench.rs)
discards four warm-up pairs and alternates execution order over
30 measured pairs. Tables use the median of seven process medians.
The shared host was heavily loaded. Seven single-threaded suites
ran concurrently. The focused runs repeated sequentially alongside
them. Query times exclude index export, disk and network I/O.

From the Kasumi root with the [Makoto tools](../../crates/kasumi-query/makoto/README.md#reproduce)
on the path, run the following or use the [full recipe](README.md#reproduce).

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
export KAMOTSU_EVIDENCE_CACHE=off
python3 -B crates/kasumi-query/makoto/regenerate.py --sparse
python3 -B crates/kasumi-query/makoto/regenerate.py --posting
python3 -B verification/lean/check.py
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_conjunct bench_makoto_card -- --ignored --nocapture --test-threads=1 >"target/flags-$i.log" 2>&1
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_stored -- --ignored --nocapture --test-threads=1 >"target/stored-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --flag-compiler after target/flags-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --stored target/stored-[1-7].log
out="${CARGO_TARGET_DIR:-target}/release"
rustc --edition 2024 -O --test -C lto=off -C codegen-units=16 \
    --extern libc="$(ls -t "$out"/deps/liblibc-*.rlib | head -1)" \
    benchmarks/makoto-port/flag-control.rs -o target/flag-control
for i in 1 2 3 4 5 6 7
do
    target/flag-control --nocapture --test-threads=1 >"target/flag-control-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --flag-control target/flag-control-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --stored
python3 -B benchmarks/makoto-port/summarize.py --stored --clock wall
python3 -B benchmarks/makoto-port/summarize.py --stored-replay
python3 -B benchmarks/makoto-port/summarize.py --flag-compiler before
python3 -B benchmarks/makoto-port/summarize.py --flag-compiler after
python3 -B benchmarks/makoto-port/summarize.py --before-stored
python3 -B benchmarks/makoto-port/summarize.py --before-leaf
```

## ARM64 comparison

The old rank loop compared the flags and had separate branches for
less and greater. An intermediate implementation checked the flags
for inequality first, but LLVM still loaded and compared every field
in the timed loop. It measured 0.528× Rust on the first unknown-left
run. We discarded that build and repeated every measurement with the
tuple implementation.

The two final inline loops load two flag bytes and use the same
`sub`, `tst`, `b.ne` sequence to skip the size and position loads
when the flags differ. The old byte implementation could outrun
Rust on some size comparisons and mixed ranks. Using native tuple
order gives up that advantage to remove the slower unknown and tie
paths. The separate C entry still pays for a function call.

In the old paired `estimate` code, the test selector sent the byte
implementation through an extra branch on a missing field. Both
implementations now share the same branch to the missing-field code.
The resident flag then selects a lookup or a subtraction. The measured
change includes removal of a test-only difference. It does not establish
a production latency reduction.

Inspect the paired executable with the same feature and profile settings.
Symbols and offsets can change across builds.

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
nm -n "$bin" | awk '/10Structured8estimate$|paired_bench4time.*(card|conjunct)7kernels.*bench_makoto_(card|conjunct)_decisions/{print "0x" $1, $3}' |
while read -r start symbol
do
    case "$symbol" in
        *10Structured8estimate) size=2400 ;;
        *conjunct*decisions*) size=384 ;;
        *timeTbbEh*card*decisions*) size=256 ;;
        *) continue ;;
    esac
    echo "$symbol"
    xcrun llvm-objdump -d --no-show-raw-insn --start-address="$start" \
        --stop-address="$((start + size))" "$bin" | sed 's/ <.*//'
done
```
