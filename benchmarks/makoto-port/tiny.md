# First-byte mismatches and tiny ID comparisons

This report covers the 1,122-case milestone. Read its saved results
with `python3 -B benchmarks/makoto-port/summarize.py --before-short`.
The [following experiment](short.md) measures equal inputs, bounded
prefixes and short-key comparisons.

For two eight-byte IDs differing at byte zero, the median paired CPU
ratio changed from **0.961× to 3.958× Rust**. The [full suite](README.md#first-byte-mismatches)
measured 3.957×. These measurements time a common-prefix scan.
[Complete grouped queries](README.md#tiny-id-comparisons) include the
cost of the tree search, aggregation and response.

The ratio is Rust thread CPU time divided by Makoto thread CPU time.
Above one favors Makoto. Each binary checks every sample against its
Rust reference, alternates measurement order, discards four warmups
and measures 30 pairs. Each column is a median of seven process medians.
CPU times and paired ratios are summarized separately. This Apple M2
Ultra was running other builds during the experiment. Small deviations
near one can be noise. The logs include elapsed times too.

## Common-prefix scan

The [checked source](../../crates/kasumi-query/makoto/offset/src/offset.mkt)
still compares individual bytes. The release inline emitter recognizes
a zero-based common cursor, both length guards, an exact unit step and
both returns of that cursor. Only the generated inline implementation
changed. The ordinary C export is unchanged.

The [generated function](../../crates/kasumi-query/makoto/offset/inline.rs)
bounds the inputs by the shorter length. Below four bytes it scans
directly. For lengths 4–7 it compares the first and last four bytes.
For 8–16 it uses eight-byte words. The first differing bit in a
little-endian XOR gives the byte index after division by eight. A
second comparison is needed only when the first word matches, so any
overlap consists entirely of equal bytes. When the final word matches,
the scan returns the bounded length immediately. Longer inputs reject
an unequal first byte before testing equality or searching by words.

| Paired CPU ratio | Prior | Control | Trial | Current |
| --- | ---: | ---: | ---: | ---: |
| `offset_common_empty` | 1.000 | 1.000 | 0.828 | 0.799 |
| `offset_common_unequal` | 1.144 | 1.144 | 4.528 | 4.672 |
| `offset_common_first` | 0.961 | 0.961 | 3.103 | 3.958 |
| `offset_common_threshold` | 1.000 | 1.000 | 6.827 | 6.593 |
| `offset_common_equal` | 1.000 | 0.999 | 0.750 | 0.924 |
| `offset_common_long` | 5.383 | 4.428 | 4.339 | 4.380 |
| `offset_common_utf8` | 1.000 | 1.000 | 7.915 | 7.660 |
| `offset_common_mixed` | 2.328 | 2.281 | 3.566 | 3.538 |
| `offset_interval_short` | 0.980 | 0.980 | 0.961 | 0.962 |
| `offset_interval_eight` | 4.217 | 4.218 | 4.301 | 4.282 |
| `offset_interval_empty` | 1.000 | 0.999 | 0.999 | 1.070 |
| `offset_interval_single` | 1.001 | 0.999 | 1.649 | 1.730 |
| `offset_interval_many` | 1.000 | 0.997 | 0.815 | 0.936 |
| `offset_interval_threshold` | 0.998 | 0.998 | 0.921 | 1.092 |
| `offset_interval_below` | 1.001 | 1.000 | 1.053 | 1.254 |
| `offset_interval_utf8` | 1.000 | 0.999 | 2.409 | 2.491 |
| `offset_interval_long` | 1.001 | 1.003 | 0.909 | 0.938 |

The [trial](tiny-trial.patch) checked shorter lengths first and
calculated the position from the last XOR even when the words matched.
The next endpoint comparison depends on that length. The final emitter
tests for lengths above 16 first and returns the length directly when
both words match.

### Equal and empty inputs

The common-prefix speedup has a cost. Empty slices now pass through
the width checks, and long matching slices read the first byte before
testing bounded equality. Here are the current times for the original
mismatch, the mixed fixture and the affected matching cases.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| `offset_common_first` | 3.855 | 0.974 | 3.958 |
| `offset_common_mixed` | 26.474 | 5.773 | 3.538 |
| `offset_common_empty` | 2.477 | 3.105 | 0.799 |
| `offset_common_equal` | 1.857 | 2.012 | 0.924 |
| `offset_interval_many` | 34.101 | 36.186 | 0.936 |
| `offset_interval_long` | 96.400 | 102.804 | 0.938 |

The seven current first-byte ratios ranged from
3.955–4.256. The equal-input fixture compares 32 bytes.
Its ratio changed from 0.999 to 0.924. The four-posting interval walk
uses a 12-byte shared range and changed from 0.997 to 0.936.
The [Lean check](../../verification/lean/Kasumi/ClassifierOffset.lean)
connects the word calculation to byte order. Differential tests
include unaligned slices, invalid UTF-8, empty ranges and both length
orders.

### Additional mismatch distributions

The first eight [fixtures](../../crates/kasumi-query/src/group_counts/classify/offset/kernels.rs)
differ only at byte zero of the shared range. The mixed case varies
their lengths. The varied case also interleaves equal prefixes and
late differences. The eight-byte fixture uses 0x00 and 0xff, while
the original uses ASCII digits.

| Paired CPU ratio | Control | Trial | Current |
| --- | ---: | ---: | ---: |
| `first_one` | 0.998 | 1.036 | 1.021 |
| `first_four` | 1.000 | 4.285 | 3.228 |
| `first_seven` | 1.000 | 4.289 | 3.232 |
| `first_eight` | 0.962 | 3.107 | 3.958 |
| `first_nine` | 0.962 | 3.104 | 3.954 |
| `first_sixteen` | 0.685 | 3.072 | 3.902 |
| `first_long` | 0.704 | 2.590 | 5.383 |
| `first_unequal` | 0.489 | 1.806 | 3.747 |
| `first_mixed` | 0.821 | 2.545 | 2.576 |
| `first_varied` | 1.159 | 2.367 | 2.717 |

## Tiny keys

The [binding](../../crates/kasumi-query/src/group_counts/classify/tiny.rs)
selects admission and fixed offsets. The [exact-width predicate](../../crates/kasumi-query/src/group_counts/classify/eligibility.rs)
is shared with suffix comparisons. At seven bytes an ID can be packed
into a word. At eight it takes the ordinary string path here. On
differing widths the full string order distinguishes even zero-padded
prefixes. The [new proof](../../verification/lean/Kasumi/ClassifierTiny.lean)
covers both the width decisions and ordering after fallback. It assumes
that Rust supplies the specified bytes and that tree lookup uses the
comparison contract. Tests check the real tree and compare complete
responses with a document walk.

| Rust / Makoto CPU ratio across cases | Focused runs | Full suite |
| --- | ---: | ---: |
| Admit a candidate | 1.000–1.001 | 1.000 |
| Compare equal widths | 1.000 | 1.000 |
| Use fixed offsets | 1.000 | 1.000 |
| C exports, all three checks | 0.429–0.601 | 0.429–0.601 |
| Posting membership | 0.988–1.003 | 0.989–1.006 |
| Classifier, tiny decisions only | 1.000–1.017 | 0.995–1.008 |
| Classifier, all count operations | 0.997–1.013 | 0.996–1.010 |
| Query, tiny decisions only | 0.988–1.046 | 0.967–1.043 |
| Query, all count operations | 0.976–1.005 | 0.979–1.011 |

Each range gives the lowest and highest median across input shapes.
All 14 inline checks matched Rust to three decimal places in the full
suite. The exported C calls took longer. Kasumi uses the inline version
for these checks. The six complete queries varied on both sides of
parity, so these runs show no consistent query speedup.

The [58 individual rows](README.md#tiny-id-comparisons) include separate
C controls and both scopes for every classifier and query. The six
shapes include the general three-byte route, widths four through seven
and a mix with both shorter and longer interior keys.

## Reproduce

`prior` uses the previous milestone's executable. `control` and `current`
both include the new tiny-key code and tests. For the selected features
the only difference in executed code is the inline prefix scan. The
control and current builds alternated first position over seven rounds.
The trial ran in an earlier seven-round comparison with the control.
The full suite ran in up to three independent single-threaded processes
at a time.

Use the saved data from the Kasumi root. Add `--clock wall` for elapsed
time. Omit `--clock` for thread CPU time.

```sh
for version in prior control trial current; do
    python3 -B benchmarks/makoto-port/summarize.py --mismatch-compiler "$version"
done
for version in control trial current; do
    python3 -B benchmarks/makoto-port/summarize.py --first-compiler "$version"
done
for version in control current; do
    python3 -B benchmarks/makoto-port/summarize.py --tiny-compiler "$version"
done
python3 -B benchmarks/makoto-port/summarize.py --before-tiny
```

Use a fresh disposable tree for each build. Set `version` to `control`,
`trial` or `current`. Keep the patched generated file when using either
earlier emitter. Run each filter in its own process.

```sh
set -eu
version=control
patch -p1 < benchmarks/makoto-port/matched-control.patch
patch -p1 < benchmarks/makoto-port/short-control.patch
if [ "$version" != current ]; then
    patch -p1 < "benchmarks/makoto-port/tiny-$version.patch"
fi
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
for part in offset first tiny; do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        "bench_makoto_$part" -- --ignored --nocapture --test-threads=1
done
```
