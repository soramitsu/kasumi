# Makoto interval kernel

Kasumi also has separate Makoto packages for [ordered tuples](tuples/README.md),
[decimal parsing](decimal/README.md), [exact aggregation](exact/README.md),
[search result ordering](rank/README.md), [grouped-count planning](cost/README.md),
[packed membership](packed/README.md), [classifier ID comparisons](words/README.md),
[forward cursor decisions](cursor/README.md), [cost cutoffs](cutoff/README.md),
[whole-collection count bounds](bounds/README.md), [winner counting](winner/README.md),
[lowest-count heap decisions](lowest/README.md), [heap admission](admission/README.md),
[remaining matches](remaining/README.md), [count sort directions](direction/README.md),
[request eligibility](request/README.md), [direct IN classification](intake/README.md),
[posting accounting](tally/README.md), [bin updates](histogram/README.md),
[residual lookup](residual/README.md), [shared byte offsets](offset/README.md),
[per-key word eligibility](eligibility/README.md), [tiny IDs](tiny/README.md),
[posting run scheduling](schedule/README.md), [eight-seed sampling](sample/README.md),
[deferred string ordinals](ordinal/README.md), [sparse ranges, narrow subsets and estimates](sparse/README.md),
[posting selection, refills, range counts, excluded tails and candidate sets](posting/README.md),
[primary directory admission and growth](primary/README.md),
the [fitted leaves of a learned field](field/README.md),
the [best counts of a whole collection](topk/README.md),
the [flat programs of filters](predicate/README.md)
and the [joint count table](joint/README.md).
The 25 from grouped-count planning to primary directory growth share the `makoto-counts` feature. [Short IDs](eligibility/README.md#short-ids)
reuse the exact-width predicate from word eligibility.
[Cardinality estimates](sparse/README.md#cardinality-estimates) reuse
posting arithmetic for disjunctions, IN lists and missing fields.
[Conjunct ordering](sparse/README.md#conjunct-ordering) uses the
same minimum to update the budget for subsequent range estimates.
[Stored candidates](posting/README.md#stored-candidates) reuse the
posting emptiness and slot predicates for intersections and unions.
[Stored leaf validation](posting/README.md#stored-leaf-validation) uses
the same slot predicate, the [ID comparator](rank/README.md) and two
posting rules. This does not change score ordering with `makoto-counts` alone.
[Grouped run totals](histogram/README.md#grouped-run-totals) use the histogram
increment and checked sum for mixed bins and count aliases.
[Ordered ID pages](request/README.md#ordered-id-pages) use the request
package for the workspace and sort decisions. The primary package
imports the ID comparator and posting predicates as libraries. All 34 packages use
`regenerate.py` to check the contracts and reproduce the generated Rust and C files.

The `learned-scan` Cargo feature uses [inline Rust](model.rs) generated from
the fitted package for the range of all IDs. The [field package](field/README.md)
fits and searches the leaves with its own arithmetic. Tests cover the other
functions below and call [model.c](model.c). Builds of
the feature need a 64-bit target and a C11 compiler supporting GNU attributes
(such as Clang or GCC). Makoto runs only during regeneration.

The [contract](src/model.spec.mkt) specifies the following total functions
over unsigned 32-bit values. Both ends of an interval are inclusive.

| Function | Result |
| --- | --- |
| `lower(a, b)`, `upper(a, b)` | Minimum and maximum, respectively |
| `span(lo, hi)` | Nonnegative difference between the upper and lower ends, zero for inverted endpoints |
| `overlap(lo, hi, query_lo, query_hi)` | 1 exactly when both intervals are valid and intersect, otherwise 0 |
| `distance(id, lo, hi)` | Distance to the interval, zero inside it or for inverted endpoints |
| `merge_cost(a, b, c, d)` | Width of the smallest interval enclosing two valid ID intervals |
| `outlier(id, lo, hi)` | 1 for a point more than 4,096 IDs and more than four interval widths away |

The [source](src/model.mkt) includes a reference implementation called
`gap`. During regeneration, `kamotsu learn` fits `span` to its results on 256
input pairs. The single ReLU simplifies to a conditional subtraction. The
distance calculation also uses this function. The relation between document
values and IDs is learned separately, by the field package.

## Reproduce

Regeneration uses a development checkout of Makoto stage S0 containing
`makoto-learn`, `kamotsu learn --selection static` and
`makotoc emit-c --release --library-json --inline-rust`. Exact aggregation,
grouped-count costs, packed membership, classifier word comparisons,
forward cursor decisions, cutoffs, count bounds, winner counting,
lowest-count heap decisions, admission, remaining matches, count
sort directions, request eligibility, direct IN classification, posting
accounting, histogram updates, residual lookup, shared byte offsets,
per-key word eligibility, tiny IDs, posting run scheduling, eight-seed
sampling, deferred string ordinals, sparse ranges, grouped posting
selection, page refills, range intersections, counts, excluded tails,
field candidates, Boolean candidate sets, narrow subsets, range estimates,
cardinality decisions, conjunct ordering, stored posting decisions,
primary directory admission, learned fields, ranked counts, filter
programs and the joint count table use the 0.2 language profile.
The others use 0.1.
Reproducing the generated libraries requires the optimizations in
`crates/makoto-cgen/src/{rust_inline,lexicographic,checked_add,checked_decrement,checked_scale,bit_width,scalar_order,scalar_select,bounded_ceil,bounded_product,bounded_counter,predicate,guarded_predicate,saturating,zero_product,byte_match}.rs`.
Check for these features before using a released toolchain. With Makoto and
Kasumi in sibling directories, start at the Kasumi root. Install Makoto's
build prerequisites and Clang first.

```sh
(
    cd ../makoto
    cargo build --release --locked -p kamotsu -p makotoc
)
export PATH="$PWD/../makoto/target/release:$PATH"
export KAMOTSU_EVIDENCE_CACHE=off
XDG_CACHE_HOME="$PWD/target/kamotsu-cache" \
    python3 -B crates/kasumi-query/makoto/regenerate.py
for package in tuples decimal exact rank counts packed words cursor cutoff bounds winner lowest admission remaining direction request intake tally histogram residual offset eligibility tiny schedule sample ordinal sparse posting primary field topk predicate joint
do
    XDG_CACHE_HOME="$PWD/target/kamotsu-cache" \
        python3 -B crates/kasumi-query/makoto/regenerate.py "--$package" || exit 1
done
```

A private `XDG_CACHE_HOME` keeps the witness cache apart from other sessions.
Set it only for these commands.

The script copies the two tools and the package into a disposable directory.
The first invocation checks the learned interval package.
It checks formatting, learns the replacement and replays the fitted package's
proofs. It also changes one comparison to exclude a shared endpoint and checks
that the overlap proof fails. It compares the interpreter with native execution,
builds an unreviewed local release, verifies its Ofuda and repeats the build
with the lock. Finally it checks seven pairs of signatures, adds C symbol aliases and
compares both generated files byte for byte.
Use `--write` to regenerate after a deliberate change and review the diff.

To inspect the learned body and the fit report, use the same tool path and run
the training command separately from this directory.

```sh
out="$(mktemp -d)"
kamotsu --package . learn --item model::gap --as model::span \
    --architecture relu --samples 256 --selection static --max-error 0 \
    --out "$out/fitted"
cat "$out/fitted/src/model.mkt" "$out/fitted/learn.json"
```

## Scope

The fitted package discharged 102 obligations under
`makoto-linear/3`, with zero assumptions. All 23 examples agreed between
the interpreter and native execution. The sample measures agreement on the
256 pairs only. Proof replay covers the declared arithmetic contracts for
all legal inputs. The Ofuda covers the Makoto library Core. The Rust and C
emitters, host compilers, language boundary and caller remain trusted. In particular,
the caller must ensure that every possible matching document lies within a
searched interval or is checked separately.
