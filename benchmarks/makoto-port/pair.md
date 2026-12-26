# Two-word comparison code generation

Makoto recognizes an equality test that chooses between two calls
to the same three-way integer comparator. It checks the argument
order, the common result, the entire comparison body and the rank
tags. All inputs must already be values. The generated [inline Rust](../../crates/kasumi-query/makoto/words/inline.rs)
selects which two words decide the result and compares them once.

In an optimized ARM64 build of the [bindings](../../crates/kasumi-query/src/group_counts/classify/words.rs)
with scalar arguments, the old compiler branched on a first-word tie.
The new compiler emitted two conditional selects (`csel`) followed by
one comparison. Rust's reference implementation compared both pairs
and selected one result. Neither new path branched on the tie.

## Matched measurements

Both builds used the same Kasumi sources, including the cursor port.
The [control patch](pair-control.patch) restores only the previous inline
definition of `pair`. The [Makoto source](../../crates/kasumi-query/makoto/words/src/words.mkt)
and [generated C](../../crates/kasumi-query/makoto/words/words.c) are identical.
The baseline was Makoto `bbbd587035ab`. The other compiler adds pair
recognition in `makoto-cgen`.

We alternated execution order across seven pairs of processes on an Apple M2
Ultra. Each process used the [paired harness](README.md#method-and-limitations)
to compare each of 44 cases with its Rust reference. Times are median
thread CPU nanoseconds per operation. A ratio above one favors Makoto.
The [full suite](README.md#classifier-id-comparisons) ran separately.

| Operation | Old Makoto ns | New Makoto ns | Rust / old | Rust / new |
| --- | ---: | ---: | ---: | ---: |
| `word_pair` | 0.47 | 0.80 | 1.974 | 1.150 |
| `word_pair_tied` | 0.63 | 0.81 | 1.478 | 1.150 |
| `word_pair_mixed` | 2.03 | 0.81 | 0.473 | 1.150 |
| `word_pair_mixed32k` | 3.38 | 0.82 | 0.277 | 1.141 |
| `word_key_short8` | 1.42 | 1.77 | 1.080 | 0.903 |
| `word_key_overlap` | 1.69 | 1.75 | 1.095 | 1.046 |
| `word_key_short16` | 1.84 | 1.71 | 1.168 | 1.054 |
| `word_lookup_pair16` | 30.44 | 27.91 | 1.079 | 1.081 |
| `word_query_overlap9` | 14,401.12 | 14,364.62 | 1.087 | 1.103 |
| `word_query_overlap15` | 14,500.12 | 14,463.62 | 1.083 | 1.073 |
| `word_query_pair16` | 13,984.38 | 14,468.75 | 1.108 | 1.074 |
| `word_query_mixed15` | 15,713.62 | 16,156.25 | 1.104 | 1.077 |

The [scalar benchmark](../../crates/kasumi-query/src/group_counts/classify/words/kernels.rs)
uses 131,072 pairs per timed batch. Half the first words tie in both
shuffled cases. The short pattern repeats 4,096 pairs 32 times. The
long pattern repeats 32,768 pairs four times. The larger input also
increases the working set from 128 KiB to 1 MiB.

For the short shuffle the old ratios were 0.368–0.864
and the new ones were 1.058–1.152. For the long shuffle the ranges
were 0.271–0.280 and 1.132–1.147. The old branch was faster when
all first words differed or all tied. The individual scalar times
measure throughput, including the loop and input loads.

Makoto's median time fell from 3.38 to 0.82 ns on the longer shuffle.
The Rust reference took 0.93 ns in the new build. The short shuffle
took 2.03 ns with the old compiler and 0.81 ns with the new one.
Absolute timings varied on the shared host. The shorter pattern also
appears in the [earlier suite](before-cursor.txt), which used different
classifier code and gave a Rust / Makoto ratio of 0.528.

Prepared eight-byte keys became slower relative to Rust. Their first
and final words are identical. The four complete queries that exercise
two-word keys had ratios of 1.083–1.108 with the old compiler and
1.073–1.103 with the new one. The nine-byte query gained ground while
the other three lost some. Queries switch the whole grouped-count path,
so these ratios include tree navigation, loading keys and result assembly.

## Reproduce

See the [control measurements](pair-control.txt) and [new measurements](pair-current.txt).
Run the following from the Kasumi root. Omit the log paths in the final
command to summarize the saved data. Use `--clock wall` for elapsed time.
To rerun this earlier comparison with today's fixtures, first restore
the old window binding in both builds. The summary retains the original
44 cases, omitting the three new eight-byte workloads.

```sh
set -e
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
control=$(mktemp -d)
current=$(mktemp -d)
cp -R Cargo.toml Cargo.lock rust-toolchain.toml crates vendor tests "$control/"
cp -R Cargo.toml Cargo.lock rust-toolchain.toml crates vendor tests "$current/"
(cd "$control" && patch -p1) < benchmarks/makoto-port/window-control.patch
(cd "$current" && patch -p1) < benchmarks/makoto-port/window-control.patch
(cd "$control" && patch -p1) < benchmarks/makoto-port/pair-control.patch
for run in 1 2 3 4 5 6 7
do
    set -- control current
    if [ $((run % 2)) = 0 ]; then set -- current control; fi
    for version in "$@"
    do
        root="$current"
        if [ "$version" = control ]; then root="$control"; fi
        (cd "$root" && cargo test --release --locked --offline -p kasumi-query \
            --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts \
            --lib bench_makoto_word -- --ignored --nocapture --test-threads=1) \
            >"target/pair-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --pair-compiler "$version" target/pair-"$version"-[1-7].log
done
```
