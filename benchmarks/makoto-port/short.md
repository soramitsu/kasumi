# Equal prefixes, interval walks and short IDs

This report covers the 1,190-case milestone. Use
`python3 -B benchmarks/makoto-port/summarize.py --before-matched` for
its complete results. The [next experiment](matched.md) covers 33–48
byte scans and counts of matched IDs.

Empty scans moved from **0.800× to 5.241× Rust**, and matching
32-byte scans moved from **0.923× to 1.283×**. Across four postings,
the 12-byte prefix walk moved from 0.938× to 1.036×. The 256-byte
walk moved from 0.933× to 0.999×. Switching just the new width
check in [six queries](README.md#grouped-queries-with-short-keys) measured
0.999–1.016× Rust in the full suite.

These are median ratios of Rust thread CPU time to Makoto thread CPU
time. Above one favors Makoto. Each [fixture](../../crates/kasumi-query/src/paired_bench.rs)
checks the result, alternates the timing order, discards four warmup pairs
and measures 30 pairs. Each column takes the median of seven process
medians. Ratios and absolute timings are summarized independently.
The machine ran macOS 27.3 on an Apple M2 Ultra with rustc 1.97.1
and LLVM 22.1.6. Other builds were active. Small differences near
one can be noise. The seven ratios for the 256-byte walk ranged from
0.991 to 1.013. The logs also include wall time.

## Time per operation in the focused runs

The empty cases are sensitive to measurement conditions. The original
empty scan and the separate unaligned fixture both take the immediate
return path. The ratios for both fixtures fall into two clusters near
3.25× and 5.32×. Batches contain 16,384 scans or 8,192 interval walks.
The timing includes loop overhead.

| Operation | Rust CPU ns | Makoto CPU ns | Rust / Makoto | Range of seven ratios |
| --- | ---: | ---: | ---: | ---: |
| `offset_common_empty` | 2.509 | 0.472 | 5.241 | 3.225–5.324 |
| `offset_common_equal` | 1.854 | 1.442 | 1.283 | 1.245–1.284 |
| `offset_common_first` | 3.862 | 1.244 | 3.110 | 3.103–3.317 |
| `offset_interval_many` | 35.998 | 34.693 | 1.036 | 1.017–1.041 |
| `offset_interval_long` | 96.367 | 96.138 | 0.999 | 0.991–1.013 |
| `equal_len0` | 4.564 | 1.404 | 3.254 | 3.249–5.347 |
| `equal_len1` | 2.787 | 1.251 | 2.228 | 1.799–2.234 |
| `equal_len33` | 2.159 | 2.266 | 0.954 | 0.946–0.954 |
| `equal_len64` | 2.792 | 2.600 | 1.077 | 0.990–1.078 |
| `equal_len128` | 4.024 | 4.028 | 0.999 | 0.962–1.000 |
| `equal_len256` | 6.467 | 6.554 | 0.985 | 0.983–0.986 |

## Common prefixes

The [Makoto loop](../../crates/kasumi-query/makoto/offset/src/offset.mkt)
returns the index of the first differing byte or the shorter input length.
The release inline emitter in `makoto-cgen` recognizes the loop by
its unit increment, byte comparison, bounds and cursor exits. Its ordinary
inline entry returns immediately for an empty range and uses a single
comparison for one byte. At 2–3, 4–7, 8–16 and 17–32 bytes it compares
the first and last words of 2, 4, 8 and 16 bytes, respectively.
If the first word matches, any differing byte in the last
one lies beyond the overlap. A little-endian XOR gives the first differing
byte by counting trailing zero bits and dividing by eight. Longer inputs
start with the same 16-byte word. If that matches, a slice comparison
checks the remaining bytes. A separate word scan locates a mismatch
in that suffix and adds back the first 16 bytes.

The new [bounded entry](../../crates/kasumi-query/makoto/offset/inline.rs)
takes a limit as well as the two slices. The [classifier](../../crates/kasumi-query/src/group_counts/classify.rs)
can keep the current limit whenever the next endpoint shares that prefix.
The entry clips to both lengths, tests equality over just that range and
calls the ordinary scan out of line if the prefix shrinks. The Rust
reference still clips to the next endpoint and uses its original slice
equality and iterator scan. The C interface is unchanged.

The [previous binary](tiny.md) supplied the prior column. The control
includes the new fixtures and short-ID port with the old generated scan
and its original call site. Current uses the new emitter and bounded
call. The two matched builds alternate order between runs. Prior and
control can differ even when the scan source agrees. Use control and
current to assess this change.

| Rust / Makoto | Prior | Control | Current |
| --- | ---: | ---: | ---: |
| `offset_common_empty` | 0.585 | 0.800 | 5.241 |
| `offset_common_unequal` | 4.673 | 4.669 | 3.961 |
| `offset_common_first` | 3.958 | 3.958 | 3.110 |
| `offset_common_threshold` | 6.602 | 6.603 | 6.207 |
| `offset_common_equal` | 0.923 | 0.923 | 1.283 |
| `offset_common_long` | 4.384 | 5.329 | 4.483 |
| `offset_common_utf8` | 7.655 | 7.654 | 7.212 |
| `offset_common_mixed` | 3.517 | 3.725 | 4.170 |
| `offset_interval_short` | 0.962 | 0.959 | 0.959 |
| `offset_interval_eight` | 4.301 | 4.272 | 4.218 |
| `offset_interval_empty` | 0.797 | 1.070 | 1.000 |
| `offset_interval_single` | 1.743 | 1.739 | 0.999 |
| `offset_interval_many` | 0.932 | 0.938 | 1.036 |
| `offset_interval_threshold` | 1.088 | 1.088 | 1.111 |
| `offset_interval_below` | 1.252 | 1.259 | 1.154 |
| `offset_interval_utf8` | 2.499 | 2.424 | 1.383 |
| `offset_interval_long` | 0.935 | 0.933 | 0.999 |

There is a tradeoff. The singleton interval moved from
1.739× to 0.999×, and the split UTF-8 interval from
2.424× to 1.383×. The longer walks each check the high
candidate and both ends of four postings. The [full suite](README.md#complete-interval-walks)
measured 1.035× and 0.999× for those two walks.

### Equal and empty ranges

These [additional cases](README.md#equal-and-empty-ranges) use unaligned
ranges, including empty operands on either side. Partial alternates
which input ends first. The shorter range is always equal. The earlier
32-byte case above uses a separate pair of buffers.

| Rust / Makoto | Control | Current |
| --- | ---: | ---: |
| `equal_len0` | 0.606 | 3.254 |
| `equal_len1` | 0.817 | 2.228 |
| `equal_len3` | 1.070 | 2.980 |
| `equal_len4` | 2.048 | 1.730 |
| `equal_len7` | 4.087 | 3.465 |
| `equal_len8` | 2.217 | 2.005 |
| `equal_len12` | 2.213 | 2.002 |
| `equal_len15` | 4.104 | 3.674 |
| `equal_len16` | 1.587 | 1.432 |
| `equal_len17` | 0.923 | 1.349 |
| `equal_len31` | 0.923 | 1.335 |
| `equal_len32` | 0.922 | 1.333 |
| `equal_len33` | 0.878 | 0.954 |
| `equal_len64` | 0.900 | 1.077 |
| `equal_len128` | 0.929 | 0.999 |
| `equal_len256` | 0.953 | 0.985 |
| `equal_left` | 0.802 | 5.330 |
| `equal_right` | 0.802 | 5.324 |
| `equal_mixed` | 1.105 | 1.478 |
| `equal_partial` | 3.662 | 5.079 |

The mixed equality case moved from 1.105× to 1.478×.
A one-byte match measured 2.228×. Equal inputs from 33 through
256 bytes measured 0.954–1.077×.
The largest remaining gap on these equal inputs was at 33 bytes.
These are standalone scans. The classifier uses the bounded entry.

### First-byte mismatches

Rechecking [the earlier cases](README.md#first-byte-mismatches) measures
the cost of the extra length decisions. For example, an eight-byte
mismatch moved from 3.958× to 3.106×.
At 256 bytes the first mismatch moved from 5.384×
to 2.975×. The varied case includes late mismatches and equal pairs too.

| Rust / Makoto | Prior | Control | Current |
| --- | ---: | ---: | ---: |
| `first_one` | 1.569 | 1.591 | 3.548 |
| `first_four` | 3.232 | 3.235 | 3.227 |
| `first_seven` | 3.232 | 3.235 | 3.230 |
| `first_eight` | 3.961 | 3.958 | 3.106 |
| `first_nine` | 3.956 | 3.956 | 3.104 |
| `first_sixteen` | 3.919 | 3.907 | 3.064 |
| `first_long` | 5.385 | 5.384 | 2.975 |
| `first_unequal` | 3.743 | 3.743 | 2.066 |
| `first_mixed` | 2.575 | 2.577 | 2.584 |
| `first_varied` | 2.633 | 2.639 | 3.651 |

## Short ID comparisons

[ShortId::compare](../../crates/kasumi-query/src/group_counts/classify.rs)
now calls the existing [Makoto width predicate](../../crates/kasumi-query/makoto/eligibility/README.md#short-ids).
After admission, 8–16 byte candidates have a prepared first and last
word. Both words can tie on different lengths, for example eight and
nine zero bytes. Unequal widths select full string order before the
owner's words are loaded. Rust retains tree traversal and storage.

Each range below covers six [input shapes](README.md#short-id-comparisons).
For the isolated comparisons, membership and `short_only` runs, both sides
keep admission and word ordering fixed. The last two rows switch all
grouped-count operations. The full suite ran up to three processes in
parallel. The two matched builds took turns in the focused runs.

| Rust / Makoto | Focused | Full suite |
| --- | ---: | ---: |
| Inline width | 0.999–1.002 | 0.999–1.001 |
| C width | 0.473–0.869 | 0.437–0.895 |
| Prepared comparison | 0.998–1.001 | 0.997–1.000 |
| Posting membership | 0.996–1.017 | 0.995–1.020 |
| Classifier, width only | 0.987–1.027 | 0.995–1.030 |
| Query, width only | 0.998–1.018 | 0.999–1.016 |
| Classifier, all operations | 0.962–1.101 | 0.974–1.130 |
| Query, all operations | 1.000–1.064 | 0.998–1.060 |

The inline decision tracks Rust closely. The separate C call costs
more than this small predicate. Kasumi uses the inline version.
[Queries](../../crates/kasumi-query/src/group_counts/intake_queries/short.rs)
check the result against a document walk, including when interval
inspection fails after the first candidate. [Lean checks](../../verification/lean/Kasumi/ClassifierShort.lean)
cover the ordering and fallback with byte-load and ordered-set assumptions.
The [prefix proof](../../verification/lean/Kasumi/ClassifierOffset.lean)
checks the overlap and cap. These checks leave native code generation
and the platform ABI in the trusted toolchain.

## Reproduce

Read the archived samples from the Kasumi root. Append `--clock wall`
to a summary for elapsed time. The [complete report](README.md#reproduce)
also gives the full suite command.

```sh
summary=benchmarks/makoto-port/summarize.py
for version in prior control current
do
    python3 -B "$summary" --walk-compiler "$version"
    python3 -B "$summary" --early-compiler "$version"
done
for version in control current
do
    python3 -B "$summary" --equal-compiler "$version"
    python3 -B "$summary" --short-compiler "$version"
done
python3 -B "$summary" --before-short
python3 -B "$summary" --equal
python3 -B "$summary" --short
```

Use two disposable copies of the current source. Restore this milestone's
scan in both with `patch -p1 < benchmarks/makoto-port/matched-control.patch`.
In the control copy only, then run
`patch -p1 < benchmarks/makoto-port/short-control.patch`.
It restores the old binding and removes checks for the unavailable
bounded export. Keep the checked-in generated files for each build.
Run the following in both copies with separate Cargo target directories.
The prior binary predates the 68 new cases. Its archived comparisons
therefore cover only offset and first-byte cases.

```sh
set -eu
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
for part in offset first equal short
do
    for i in 1 2 3 4 5 6 7
    do
        cargo test --release --locked --offline -p kasumi-query \
            --features "$features" --lib "bench_makoto_$part" -- \
            --ignored --nocapture --test-threads=1 >"target/$part-$i.log" 2>&1
    done
    python3 -B benchmarks/makoto-port/summarize.py "--$part" target/"$part"-[1-7].log
done
```
