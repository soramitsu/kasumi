# Eight-byte keys and cursor lookahead

These runs compare two Makoto inline emitters on the same 78 word and
cursor fixtures. Both builds contain the grouped-count cutoff port and
the [earlier two-word optimization](pair.md). They use the same Makoto
sources and identical generated C. The [control patch](window-control.patch)
restores the two earlier inline files, the corresponding classifier
binding and the regeneration check for that interface.

## What changed

- For an integer pair comparison, the compiler emits a second entry
  returning native Rust order. It accepts the two first words and an
  optional pair of final words. Omitting those words represents two
  repeated windows. Comparing `(a, a)` and `(b, b)` gives the same order
  as comparing `a` and `b`. The [binding](../../crates/kasumi-query/src/group_counts/classify/words.rs)
  uses this entry after checking equal widths. At eight bytes, one
  big-endian load supplies the posting key. At 9–16 bytes the binding
  passes both final words. The [Lean proof](../../verification/lean/Kasumi/ClassifierWords.lean)
  checks both cases against byte order.
- The [lookahead function](../../crates/kasumi-query/makoto/cursor/src/cursor.mkt)
  returns twice the rounded-up spacing for an admitted posting. The
  compiler recognizes the complete zero guards, division, limit and
  multiplication. A checked lookup in a 16-entry table gives 2 through
  32 for indices 0 through 15 and zero outside that range. It keeps
  the checks for zero length and zero candidates. The Rust reference
  only runs on admitted inputs.

In a separate optimized ARM64 build the eight-byte entry used one load,
a byte reversal and one comparison. The wider path still used conditional
selects on first-word ties. Lookahead used an unsigned division, a bounds
check and a table load.

## Matched measurements

We ran seven pairs of processes, alternating which build ran first.
Within each process the [harness](README.md#method-and-limitations)
alternated the Rust and Makoto paths over 30 measured pairs after four
warm-ups. Times are thread CPU nanoseconds per operation on a shared
Apple M2 Ultra. The Rust time shown is from the new build. Each ratio
uses the Rust time from the same build and pair. Ratios above one favor
Makoto. The individual columns are independent medians.

| Operation | Old Makoto ns | New Makoto ns | Rust ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: | ---: |
| `word_key_short8` | 1.60 | 1.36 | 1.44 | 0.897 | 1.063 |
| `word_lookup_short8` | 32.78 | 29.94 | 33.54 | 1.094 | 1.101 |
| `word_classify_short8` | 4,385.50 | 6,432.38 | 5,447.88 | 1.034 | 1.128 |
| `word_query_short8` | 7,395.88 | 6,921.88 | 7,666.75 | 1.024 | 1.104 |
| `word_key_overlap` | 1.66 | 1.69 | 1.69 | 1.058 | 0.997 |
| `word_key_short16` | 1.60 | 1.69 | 1.68 | 1.050 | 0.996 |
| `word_key_mismatch` | 3.81 | 3.78 | 3.78 | 1.002 | 1.000 |
| `word_pair_mixed` | 0.80 | 0.81 | 0.93 | 1.151 | 1.150 |
| `word_pair_mixed32k` | 0.82 | 0.82 | 0.93 | 1.142 | 1.142 |
| `word_query_overlap9` | 14,781.38 | 23,921.88 | 21,494.88 | 1.060 | 1.004 |
| `word_query_overlap15` | 14,697.88 | 14,880.25 | 15,973.88 | 1.082 | 1.064 |
| `word_query_pair16` | 14,369.75 | 15,072.88 | 15,974.00 | 1.088 | 1.060 |
| `word_query_mixed15` | 16,229.25 | 16,427.00 | 17,463.62 | 1.031 | 1.009 |
| `cursor_lookahead` | 0.69 | 0.66 | 0.66 | 0.958 | 1.011 |
| `cursor_run_lookahead32` | 1,122.38 | 2,186.22 | 2,190.12 | 1.002 | 1.002 |
| `cursor_run_gap33` | 1,971.34 | 2,170.59 | 3,481.75 | 1.000 | 1.011 |
| `cursor_query_clustered` | 6,145.88 | 6,031.25 | 6,041.75 | 0.999 | 1.000 |
| `cursor_query_interleaved` | 10,744.88 | 10,864.50 | 10,916.75 | 1.000 | 1.005 |
| `cursor_query_pair` | 10,823.00 | 10,765.75 | 10,802.00 | 1.000 | 1.000 |

For the [prepared eight-byte keys](../../crates/kasumi-query/src/group_counts/classify/key_bench.rs),
the old ratios were 0.893–0.908 and the new ones 1.048–1.098.
The [lookahead ratios](../../crates/kasumi-query/src/group_counts/classify/cursor/kernels.rs)
were 0.958–0.996 and 1.005–1.017 respectively.
The [full suite](README.md) uses a separate set of seven processes.

Checking the width cost some of the earlier lead for prepared keys of
9–15 and 16 bytes. Both finished within 1% of Rust. Shuffled pairs
retained ratios above 1.14. For `word_classify_short8` and
`word_query_overlap9`, the independent median times and the paired
ratios even favor opposite implementations. Use the paired ratios
for within-run comparisons on this shared host.

The eight-byte query selects 62 of 4,096 orders to exercise the short-key
comparison. At 64 candidates the classifier can already select a single
suffix word at offset zero. Both classification and full queries switch
the entire grouped-count path. Timing differences include search, key
loads, iteration and any change in the surrounding code's layout.

## Reproduce

Read the [old](window-control.txt) and [new](window-current.txt) measurements
with `python3 -B benchmarks/makoto-port/summarize.py --window-compiler control`
or `--window-compiler current`. Add `--clock wall` for elapsed time.
Run from the Kasumi root to build both versions and repeat the comparison.

```sh
set -e
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
control=$(mktemp -d)
cp -R Cargo.toml Cargo.lock rust-toolchain.toml crates vendor tests "$control/"
(cd "$control" && patch -p1) < benchmarks/makoto-port/window-control.patch
for run in 1 2 3 4 5 6 7
do
    set -- control current
    if [ $((run % 2)) = 0 ]; then set -- current control; fi
    for version in "$@"
    do
        root=.
        if [ "$version" = control ]; then root="$control"; fi
        (cd "$root" && cargo test --release --locked --offline -p kasumi-query \
            --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts \
            --lib -- --ignored --nocapture --test-threads=1 bench_makoto_word bench_makoto_cursor) \
            >"target/window-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --window-compiler "$version" target/window-"$version"-[1-7].log
done
```
