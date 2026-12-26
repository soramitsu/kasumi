# Classifier selection and native Makoto results

This report covers the 914 cases available before shared offsets.
Use `python3 -B benchmarks/makoto-port/summarize.py --before-offset`
to reproduce that suite. The [next comparison](offset.md) measures
the guarded fold and the classifier with a denied cursor reservation.

The previous [suffix experiment](bins-suffix.md) left a large difference
on explicit hits. **Most of that difference came from the test harness.**
On the previous 844-case build, moving the selector outside the loop
changed explicit hits from 0.907
to 0.991 and paired tails from
0.914 to 1.008.
Production builds omit this selector.

The compiler now provides direct `Ordering` and `Option` results.
The single-word comparison already ran near parity. The optional entry
improved the median for mixed explicit hits, misses and residual hits from
0.668 to 1.062.
The short operations varied widely across processes. The full-query
measurements below are a better guide to the effect on Kasumi.

All numbers are median paired Rust / Makoto thread CPU ratios.
Above one favors Makoto. Each comparison alternated build order over
seven pairs of processes with 30 measured pairs per case per process.
The [latest suite](README.md#residual-lookup) is a separate seven-run sample.

## Moving the test selector

Both previous ARM64 paths called the same tree search routine. After
a hit each added one to the bin, but the test implementation selected
the increment with `Counts.use_rust() || CountRemaining.use_rust()`.
The all-Rust run short-circuited after one thread-local read. The Makoto
run performed two. Selecting the increment before the walk removes
that asymmetry per hit. A fully consumed prefix provides a control
with no tail hits. Each source build can also change code layout.

| Operation | Per hit | Per walk |
| --- | ---: | ---: |
| `bins_plan_prefix_empty` | 0.876 | 1.080 |
| `bins_plan_prefix_partial` | 0.918 | 0.985 |
| `bins_plan_prefix_full` | 1.000 | 1.000 |
| `bins_plan_prefix_pair` | 0.999 | 1.001 |
| `bins_plan_remaining_explicit` | 0.907 | 0.991 |
| `bins_plan_remaining_residual` | 0.919 | 1.000 |
| `bins_plan_remaining_missing` | 0.951 | 1.008 |
| `bins_plan_remaining_incomplete` | 0.971 | 0.998 |
| `bins_plan_remaining_pair` | 0.914 | 1.008 |
| `bins_query_prefix_full` | 0.994 | 0.997 |
| `bins_query_prefix_partial` | 0.983 | 1.001 |
| `bins_query_prefix_pair` | 0.996 | 1.000 |
| `bins_query_remaining_explicit` | 1.046 | 1.094 |
| `bins_query_remaining_residual` | 1.067 | 1.085 |
| `bins_query_remaining_pair` | 0.988 | 0.997 |

Saved runs for [per hit](selector-prior.txt) and [per walk](selector-hoist.txt)
use the code from before residual selection. The [diagnostic patch](selector-prior.patch)
reintroduces the old per-hit selector on today's code to repeat the
experiment. It does not roll back the subsequent compiler and port changes.

## Scalar and native entries

Both builds here select once per walk and include the residual port.
The [control patch](residual-control.patch) uses the ordinary numeric
exports. It decodes the comparison tag, encodes presence as a byte and
supplies ignored integer payloads in absent positions. It handles two
absent inputs before calling the selector. The current build uses the
native entries from the same checked definitions. Both changes are
enabled together. The scalar word and optional microbenchmarks isolate
each change. Classifier calls and queries can exercise both.

| Operation | Scalar | Native |
| --- | ---: | ---: |
| `word_single` | 0.998 | 1.000 |
| `word_key_tiny` | 0.904 | 1.005 |
| `word_key_fixed7` | 0.995 | 0.994 |
| `word_key_suffix` | 1.000 | 0.998 |
| `word_key_prefix` | 1.004 | 1.002 |
| `word_lookup_tiny3` | 1.040 | 1.037 |
| `word_lookup_fixed7` | 1.050 | 1.079 |
| `word_classify_tiny3` | 1.005 | 1.023 |
| `word_classify_fixed7` | 1.007 | 0.979 |
| `word_query_tiny3` | 1.003 | 0.998 |
| `word_query_fixed7` | 1.031 | 0.985 |

The mixed probe-count and hit-selection cases have especially large
process-to-process variation. Every range below spans seven per-process
paired medians. Independent absolute time medians can move in different
directions on a shared machine. The coverage fold uses the same checked
sum and total-returning `limit` in both builds. Its mixed case remains
about 3% behind Rust.

| Operation | Scalar | Native | Scalar range | Native range |
| --- | ---: | ---: | ---: | ---: |
| `residual_probes_all` | 1.000 | 1.135 | 0.390–2.705 | 0.992–2.521 |
| `residual_probes_last` | 1.019 | 1.007 | 0.998–2.699 | 1.000–2.862 |
| `residual_probes_mixed` | 0.448 | 0.997 | 0.383–1.707 | 0.402–1.001 |
| `residual_resolve_explicit` | 1.180 | 1.040 | 0.823–1.809 | 0.720–2.113 |
| `residual_resolve_residual` | 0.717 | 1.067 | 0.713–1.198 | 0.493–1.077 |
| `residual_resolve_missing` | 0.898 | 1.065 | 0.896–0.920 | 0.469–1.076 |
| `residual_resolve_mixed` | 0.668 | 1.062 | 0.649–1.146 | 0.457–1.080 |
| `residual_fold_unknown` | 1.000 | 1.001 | 0.999–1.003 | 0.996–1.003 |
| `residual_fold_zero` | 1.000 | 1.000 | 0.999–1.001 | 0.999–1.004 |
| `residual_fold_complete` | 1.000 | 0.999 | 0.998–1.001 | 0.995–1.000 |
| `residual_fold_incomplete` | 0.999 | 0.998 | 0.993–1.002 | 0.995–1.000 |
| `residual_fold_overflow` | 1.037 | 1.039 | 1.023–1.043 | 1.037–1.040 |
| `residual_fold_mixed` | 0.971 | 0.972 | 0.968–0.979 | 0.966–0.974 |

### Repeating the shortest operations

The full suite gave a ratio of 0.845 for an inferred hit alone, while
the matched build gave 1.067. To check that difference, a separate
repeat alternated **21 pairs of processes** on the 36 scalar and fold
cases, running the native build first on odd runs. Each process ran
only `bench_makoto_residual_kernels`, with the same 30 measured pairs.
The table keeps these observations separate from the seven-run results.

| Operation | Full suite | Scalar repeat | Native repeat | Native repeat range |
| --- | ---: | ---: | ---: | ---: |
| `residual_probes_mixed` | 1.004 | 1.001 | 1.000 | 0.432–2.481 |
| `residual_resolve_explicit` | 1.048 | 0.823 | 1.052 | 0.430–1.096 |
| `residual_resolve_residual` | 0.845 | 0.769 | 1.062 | 0.440–1.080 |
| `residual_resolve_missing` | 1.061 | 0.901 | 0.942 | 0.439–1.087 |
| `residual_resolve_mixed` | 1.064 | 0.655 | 1.064 | 0.434–1.088 |
| `residual_fold_mixed` | 0.971 | 0.971 | 0.970 | 0.954–0.977 |

The inferred-hit gap did not persist. The native no-hit median was
below one in the repeat and above one in the full suite. For both,
the wide ranges preclude a reliable claim of a speedup. The mixed
selection improvement and the smaller mixed fold deficit persisted.
The [scalar](optional-repeat-control.txt) and [native](optional-repeat-current.txt)
repeats can be read with `--optional-repeat control` and
`--optional-repeat current`.

### Classifiers and complete requests

The first table switches the entire grouped-count path on the earlier
bin fixtures. The second switches just the new residual decisions.
The exhausted case reaches no residual work. The single-group case
needs a fallback and no explicit probes.

| Operation | Scalar | Native |
| --- | ---: | ---: |
| `bins_plan_prefix_empty` | 1.018 | 0.969 |
| `bins_plan_prefix_partial` | 0.991 | 1.007 |
| `bins_plan_prefix_full` | 1.000 | 0.999 |
| `bins_plan_prefix_pair` | 1.000 | 0.999 |
| `bins_plan_remaining_explicit` | 0.994 | 0.998 |
| `bins_plan_remaining_residual` | 0.992 | 1.009 |
| `bins_plan_remaining_missing` | 0.996 | 1.004 |
| `bins_plan_remaining_incomplete` | 0.996 | 0.999 |
| `bins_plan_remaining_pair` | 1.014 | 1.042 |
| `bins_query_prefix_full` | 0.996 | 0.995 |
| `bins_query_prefix_partial` | 0.986 | 1.023 |
| `bins_query_prefix_pair` | 1.004 | 0.998 |
| `bins_query_remaining_explicit` | 1.067 | 1.090 |
| `bins_query_remaining_residual` | 1.082 | 1.080 |
| `bins_query_remaining_pair` | 1.001 | 0.998 |

| Operation | Scalar | Native |
| --- | ---: | ---: |
| `residual_only_plan_complete` | 0.997 | 0.999 |
| `residual_only_plan_unknown` | 1.001 | 1.000 |
| `residual_only_plan_zero` | 0.997 | 1.000 |
| `residual_only_plan_incomplete` | 1.000 | 1.000 |
| `residual_only_plan_external` | 1.000 | 0.999 |
| `residual_only_plan_swaps` | 1.000 | 1.000 |
| `residual_only_plan_single` | 0.976 | 0.999 |
| `residual_only_plan_pair` | 1.013 | 1.001 |
| `residual_only_plan_pair_incomplete` | 1.001 | 1.000 |
| `residual_only_plan_exhausted` | 1.002 | 1.001 |
| `residual_only_query_explicit` | 1.001 | 0.999 |
| `residual_only_query_last` | 0.999 | 1.003 |
| `residual_only_query_swaps` | 0.996 | 0.999 |
| `residual_only_query_one_group` | 0.993 | 1.000 |
| `residual_only_query_singleton` | 1.001 | 1.001 |
| `residual_only_query_pair` | 0.997 | 1.001 |
| `residual_only_query_stored` | 1.000 | 1.001 |

## Assembly check

On the [benchmark host](README.md#method-and-limitations), the direct
word order and probe count emitted identical instructions to Rust.
Hit selection differed only in the order of two independent selects.
The generic slice fold used the same checked addition loop. At its end,
the Makoto binding used six instructions before returning where Rust
used three. It checks the dictionary length and converts a probe count
back to an optional slot. This probe inspects production bindings.
Optimization inside the query binary can differ.

```sh
set -eu
mkdir -p target
probe=$(mktemp -d "$PWD/target/residual-asm.XXXXXX")
cat > "$probe/lookup.rs" <<'RS'
#![allow(dead_code)]
mod classify { pub(super) const MAX_VALUES: usize = 8; }
#[path = "../../crates/kasumi-query/src/group_counts/histogram.rs"]
mod histogram;
#[path = "../../crates/kasumi-query/src/group_counts/classify/residual.rs"]
mod residual;
#[path = "../../crates/kasumi-query/src/group_counts/classify/words.rs"]
mod words;

#[unsafe(no_mangle)]
pub fn compare(left: u64, right: u64) -> core::cmp::Ordering {
    words::word::<{ !cfg!(feature = "makoto-counts") }>(left, right)
}
#[unsafe(no_mangle)]
pub fn probe_count(last: Option<usize>, values: usize) -> usize {
    residual::Selection::new().probes(last, values)
}
#[unsafe(no_mangle)]
pub fn choose(explicit: Option<usize>, last: Option<usize>) -> Option<usize> {
    residual::Selection::new().resolve(explicit, last)
}
#[unsafe(no_mangle)]
pub fn eligible(n: Option<usize>, lengths: &[usize]) -> Option<usize> {
    residual::last(n, lengths.iter().copied())
}
RS
rustc --edition=2024 -O --crate-type=lib --emit=asm "$probe/lookup.rs" -o "$probe/rust.s"
rustc --edition=2024 -O --crate-type=lib --emit=asm "$probe/lookup.rs" -o "$probe/makoto.s" \
    --cfg 'feature="makoto-counts"'
diff -u "$probe/rust.s" "$probe/makoto.s" || test "$?" -eq 1
```

## Reproduce the matched comparison

The saved pairs contain [scalar](order-control.txt) and [native](order-current.txt)
word operations, [scalar](classifier-control.txt) and [native](classifier-current.txt)
bin fixtures, and [scalar](optional-control.txt) and [native](optional-current.txt)
residual operations, classifiers and requests. Add `--clock wall` to
any summary to report elapsed time.

```sh
set -eu
for choice in prior hoist
do
    python3 -B benchmarks/makoto-port/summarize.py --selector "$choice"
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --optional-repeat "$version"
done
for mode in order classifier optional
do
    for version in control current
    do
        python3 -B benchmarks/makoto-port/summarize.py "--$mode-compiler" "$version"
    done
done
```

From the Kasumi root, use a disposable copy for the control.

```sh
set -eu
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
work=$(mktemp -d "$PWD/target/residual-pairs.XXXXXX")
mkdir "$work/control"
cp -R Cargo.toml Cargo.lock rust-toolchain.toml crates vendor tests "$work/control/"
(cd "$work/control" && patch -p1) < benchmarks/makoto-port/residual-control.patch
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
for run in 1 2 3 4 5 6 7
do
    set -- control current
    if [ $((run % 2)) = 0 ]; then set -- current control; fi
    for version in "$@"
    do
        root="$PWD"
        if [ "$version" = control ]; then root="$work/control"; fi
        for part in word bins residual
        do
            (cd "$root" && cargo test --release --locked --offline -p kasumi-query \
                --features "$features" --lib "bench_makoto_$part" \
                -- --ignored --nocapture --test-threads=1) \
                >"$work/$part-$version-$run.log" 2>&1
        done
    done
done
for part in word bins residual
do
    case "$part" in
        word) mode=order ;;
        bins) mode=classifier ;;
        residual) mode=optional ;;
    esac
    for version in control current
    do
        python3 -B benchmarks/makoto-port/summarize.py "--$mode-compiler" "$version" \
            "$work/$part-$version-"[1-7].log
    done
done
```
