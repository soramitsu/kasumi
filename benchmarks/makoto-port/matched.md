# Three-word prefix scans and counting matched IDs

The [original 33-byte comparison](short.md) measured **0.954× Rust**
on the previous emitter and **1.201×** on the new one.
A separate fixture at the same length measured 0.953×
and 1.219×. Across seven lengths between 33 and 48,
the new scan measured 1.218–1.221× on equal inputs.

The [two counters](#matched-ids) reuse one Makoto increment. With each
counter switched independently, the [original full suite](before-schedule.txt)
measured 1.000–1.003× Rust on six classifier queries
and 0.999–1.001× on six ordered posting queries.

Ratios are Rust thread CPU time divided by Makoto thread CPU time.
Above one favors Makoto. A batch uses the same inputs on each path.
The [harness](../../crates/kasumi-query/src/paired_bench.rs) checks results,
alternates measurement order, discards four warmup pairs and takes the
median of 30 paired ratios. The tables give the median across seven
processes. CPU times are summarized independently. The Apple M2 Ultra
ran other builds during these measurements. Small differences near one
can be noise. The machine ran macOS 27.3, rustc 1.97.1 and LLVM 22.1.6.

## The 33-byte boundary

Both versions compile the same [Makoto loop](../../crates/kasumi-query/makoto/offset/src/offset.mkt).
The first and last 16-byte words leave byte 16 uncovered at length
33. After matching the first 16 bytes, the old emitter compared a
17-byte suffix using slice equality. The new [generated code](../../crates/kasumi-query/makoto/offset/inline.rs)
loads 16 bytes at offset 16 when the shorter length is 33 through 48.
This comparison covers the entire gap. The last word can then overlap
the middle one without hiding an earlier mismatch. Beyond 48 bytes
the emitter still uses suffix equality and a separate mismatch scan.

For the smaller final words of two, four or eight bytes, the compiler
uses the trailing zero count directly. On a zero XOR it equals the word
width in bits. Dividing by eight and adding the last word's starting
position therefore returns the full length, without another branch.
The 16-byte path retains the explicit equality return. The bounded
entry used by interval walks still tests the whole clipped range first.
The C code and Makoto source contracts are unchanged.

| Equal 33 bytes | Rust CPU ns | Makoto CPU ns | Rust / Makoto | Range of seven ratios |
| --- | ---: | ---: | ---: | ---: |
| Control | 2.157 | 2.263 | 0.954 | 0.953–0.963 |
| Current | 2.182 | 1.813 | 1.201 | 1.200–1.227 |
| Full suite | 2.159 | 1.801 | 1.201 | 1.199–1.229 |

The prior column reruns the [previous milestone](short.md) executable.
Control and current include the same counters and new fixtures. The
[control patch](matched-control.patch) restores the previous inline
prefix implementation. Use those last two columns to isolate the
compiler change. The two builds alternate first position each round.

| Rust / Makoto | Prior | Control | Current |
| --- | ---: | ---: | ---: |
| `equal_len0` | 5.291 | 5.324 | 5.266 |
| `equal_len1` | 1.801 | 2.228 | 1.849 |
| `equal_len3` | 2.979 | 2.979 | 2.973 |
| `equal_len4` | 1.739 | 1.739 | 1.682 |
| `equal_len7` | 3.466 | 3.465 | 3.355 |
| `equal_len8` | 2.004 | 2.005 | 1.908 |
| `equal_len12` | 2.000 | 2.002 | 1.906 |
| `equal_len15` | 3.675 | 3.673 | 3.541 |
| `equal_len16` | 1.433 | 1.434 | 1.367 |
| `equal_len17` | 1.350 | 1.350 | 1.263 |
| `equal_len31` | 1.336 | 1.336 | 1.245 |
| `equal_len32` | 1.335 | 1.336 | 1.251 |
| `equal_len33` | 0.954 | 0.954 | 1.201 |
| `equal_len64` | 1.077 | 1.078 | 1.078 |
| `equal_len128` | 0.999 | 0.999 | 0.999 |
| `equal_len256` | 0.986 | 0.986 | 0.984 |
| `equal_left` | 5.329 | 5.335 | 5.324 |
| `equal_right` | 5.367 | 5.959 | 5.330 |
| `equal_mixed` | 1.476 | 1.473 | 1.458 |
| `equal_partial` | 4.906 | 4.884 | 4.849 |

The change can cost time on shorter inputs. Equal 16-byte scans went
from 1.434× to 1.367× and equal 32-byte scans from
1.336× to 1.251×. Equal 256-byte scans measured
0.984×. The new [boundary fixtures](README.md#three-word-prefix-scans)
also measure single mismatches. For a 33-byte input, a mismatch at
offset 16 improved from 1.506× to 5.339× and a mismatch at the final
byte improved from 1.579× to 6.933×. In both cases the word comparison
can locate the mismatch without scanning the suffix again.

| Rust / Makoto | Control | Current |
| --- | ---: | ---: |
| `medium_equal_31` | 1.283 | 1.201 |
| `medium_middle_31` | 5.405 | 5.187 |
| `medium_last_31` | 7.955 | 7.608 |
| `medium_equal_32` | 1.349 | 1.263 |
| `medium_middle_32` | 5.422 | 5.188 |
| `medium_last_32` | 8.343 | 7.864 |
| `medium_equal_33` | 0.953 | 1.219 |
| `medium_middle_33` | 1.506 | 5.339 |
| `medium_last_33` | 1.579 | 6.933 |
| `medium_equal_34` | 0.954 | 1.219 |
| `medium_middle_34` | 1.503 | 5.330 |
| `medium_last_34` | 1.573 | 7.074 |
| `medium_equal_39` | 0.953 | 1.218 |
| `medium_middle_39` | 1.505 | 5.327 |
| `medium_last_39` | 1.462 | 7.889 |
| `medium_equal_40` | 0.955 | 1.220 |
| `medium_middle_40` | 1.505 | 5.328 |
| `medium_last_40` | 2.273 | 8.012 |
| `medium_equal_41` | 0.953 | 1.219 |
| `medium_middle_41` | 1.503 | 5.328 |
| `medium_last_41` | 1.810 | 8.171 |
| `medium_equal_47` | 0.954 | 1.221 |
| `medium_middle_47` | 1.499 | 5.301 |
| `medium_last_47` | 1.625 | 9.011 |
| `medium_equal_48` | 0.953 | 1.220 |
| `medium_middle_48` | 1.502 | 5.332 |
| `medium_last_48` | 2.491 | 9.137 |
| `medium_equal_49` | 1.078 | 1.075 |
| `medium_middle_49` | 1.507 | 1.505 |
| `medium_last_49` | 1.992 | 1.994 |
| `medium_equal_63` | 1.078 | 1.078 |
| `medium_middle_63` | 1.490 | 1.502 |
| `medium_last_63` | 2.007 | 1.972 |
| `medium_equal_64` | 1.078 | 1.067 |
| `medium_middle_64` | 1.503 | 1.500 |
| `medium_last_64` | 2.883 | 2.877 |

### Earlier prefix and interval cases

The complete comparison also covers the 92 offset fixtures. These
include membership, classification and complete queries. The table
shows the direct scans, the interval walks and the separate first-byte
cases. Each walk with four postings visits the high candidate followed
by up to eight posting endpoints.

| Rust / Makoto | Prior | Control | Current |
| --- | ---: | ---: | ---: |
| `offset_common_empty` | 5.329 | 5.304 | 5.324 |
| `offset_common_unequal` | 3.963 | 3.961 | 3.843 |
| `offset_common_first` | 3.114 | 3.803 | 3.803 |
| `offset_common_threshold` | 6.217 | 6.343 | 6.786 |
| `offset_common_equal` | 1.283 | 1.284 | 1.214 |
| `offset_common_long` | 4.483 | 4.477 | 4.491 |
| `offset_common_utf8` | 7.214 | 7.403 | 7.880 |
| `offset_common_mixed` | 4.167 | 4.178 | 4.170 |
| `offset_interval_short` | 0.960 | 0.959 | 0.962 |
| `offset_interval_eight` | 4.217 | 4.218 | 4.218 |
| `offset_interval_empty` | 1.000 | 1.022 | 1.000 |
| `offset_interval_single` | 1.001 | 1.000 | 0.999 |
| `offset_interval_many` | 1.035 | 1.035 | 1.035 |
| `offset_interval_threshold` | 1.114 | 1.112 | 1.119 |
| `offset_interval_below` | 1.151 | 1.164 | 1.164 |
| `offset_interval_utf8` | 1.389 | 1.385 | 1.385 |
| `offset_interval_long` | 1.001 | 0.994 | 0.989 |
| `first_one` | 3.867 | 3.871 | 3.866 |
| `first_four` | 3.230 | 3.226 | 3.231 |
| `first_seven` | 3.226 | 3.226 | 3.223 |
| `first_eight` | 3.111 | 3.802 | 3.799 |
| `first_nine` | 3.105 | 3.799 | 3.800 |
| `first_sixteen` | 3.062 | 3.747 | 3.754 |
| `first_long` | 2.976 | 2.976 | 2.978 |
| `first_unequal` | 2.066 | 2.064 | 2.074 |
| `first_mixed` | 2.588 | 2.754 | 2.755 |
| `first_varied` | 4.079 | 4.124 | 4.009 |

## Matched IDs

The [classifier](../../crates/kasumi-query/src/group_counts/classify.rs)
counts only IDs whose owners match within a limited lookahead. Equal
text with a different owner stays available for lookup. The [ordered
walk](../../crates/kasumi-query/src/group_counts/runs.rs) instead counts
consecutive posting members by value after a seed. The seed is already
accounted for by its caller.

Both scans check cancellation and membership before consuming the next
ID. One consumed candidate permits one [Makoto increment](../../crates/kasumi-query/makoto/histogram/README.md#matched-ids).
The candidate count bounds the result. The inline code returns the low
word and a carry flag checked in debug builds. Rust keeps cursor state,
tree searches, workspace accounting and cancellation. The default build
uses ordinary Rust increments. The Makoto path remains opt-in.

Each range below covers four scalar input distributions, eight scans
or six queries. The focused runs use the same release executable as
the full suite, which ran up to three single-threaded processes at
once. In both suites the reference for an individual counter keeps
the rest of the grouped-count implementation fixed. The final two
rows switch all grouped-count operations.

| Rust / Makoto | Focused | Full suite |
| --- | ---: | ---: |
| Shared prefix increment | 1.000 | 1.000–1.001 |
| Ordered tail increment | 0.999–1.000 | 1.000 |
| C increment | 0.446–0.559 | 0.446 |
| [Shared prefix scan](../../crates/kasumi-query/src/group_counts/classify/matched.rs) | 0.999–1.003 | 1.000 |
| [Ordered tail scan](../../crates/kasumi-query/src/group_counts/runs/matched.rs) | 0.999–1.000 | 0.999–1.001 |
| [Classifier query](../../crates/kasumi-query/src/group_counts/intake_queries/matched.rs), counter only | 1.000–1.003 | 1.000–1.003 |
| [Ordered query](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/matched.rs), counter only | 0.999–1.001 | 0.999–1.001 |
| Classifier query, all operations | 0.998–1.019 | 1.002–1.018 |
| Ordered query, all operations | 0.987–0.999 | 0.989–1.000 |

Each [complete query](README.md#complete-queries-with-matched-ids) checks
the response against a document walk, including the first miss and the
eight-seed fallback. The [shared count](../../verification/lean/Kasumi/ClassifierBins.lean)
and [tail count](../../verification/lean/Kasumi/ClassifierShort.lean)
proofs rely on host lookahead observations and ordered-set semantics.
The [prefix proof](../../verification/lean/Kasumi/ClassifierOffset.lean)
checks the middle word and overlap. The source checks and kernel replay
leave native code generation and machine execution in the trusted base.

### Generated counter instructions

With the test selectors compiled out, rustc produced identical ARM64
assembly for the Rust and Makoto versions below. Both exported functions
refer to the same instructions, `add x0, x0, #1` followed by `ret`.
This isolates the update in the production binding. The scan and query
tables also include cursor, lookup and cancellation work. The C timings
include a separate call that the inline path avoids.

```sh
set -eu
mkdir -p target/matched
cat > target/matched/steps.rs <<'RS'
#![allow(dead_code)]
mod classify { pub(super) const MAX_VALUES: usize = 8; }
#[path = "../../crates/kasumi-query/src/group_counts/histogram.rs"]
mod histogram;
#[unsafe(no_mangle)]
pub fn shared(n: usize) -> usize { histogram::shared_step()(n) }
#[unsafe(no_mangle)]
pub fn tail(n: u64) -> u64 { histogram::tail_step()(n) }
RS
rustc --edition 2024 -O --crate-type lib --emit asm target/matched/steps.rs -o target/matched/steps-rust.s
rustc --edition 2024 -O --crate-type lib --emit asm target/matched/steps.rs \
    --cfg 'feature="makoto-counts"' -o target/matched/steps-makoto.s
diff -u target/matched/steps-rust.s target/matched/steps-makoto.s
cat target/matched/steps-makoto.s
```

## Reproduce

Run these commands in the Kasumi root. Append `--clock wall` for elapsed
time. The [full report](README.md#reproduce) includes the complete
suite command and the counts-only filters.

```sh
summary=benchmarks/makoto-port/summarize.py
for version in prior control current
do
    for part in equal first offset
    do
        python3 -B "$summary" "--$part-scan" "$version"
    done
done
for version in control current
do
    python3 -B "$summary" --medium-compiler "$version"
    python3 -B "$summary" --matched-compiler "$version"
done
python3 -B "$summary" --before-matched
python3 -B "$summary" --before-schedule
python3 -B "$summary" --medium
python3 -B "$summary" --matched
```

Use two disposable copies with independent Cargo targets. In the
control copy only, run `patch -p1 < benchmarks/makoto-port/matched-control.patch`.
Keep those generated files in place when building. Run the following
in both trees. The prior executable predates the 88 new cases.

```sh
set -eu
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
for part in offset first equal medium matched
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
