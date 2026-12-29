# Ordering and intersection selection

This archived comparison uses the 124-case [ordering milestone](before-scaling.txt)
and its generated files. The control patch below applies to that snapshot.
See the [newer experiment](scaling.md) for scaling and document estimates.

The historical run also used older host bindings. For a separate check
we held the Kasumi source and build settings fixed, changing only the
three generated inline Rust files. Both builds used the current enum
decoders and the same inlined aggregate comparison wrapper. The Makoto
source, C exports and Rust references were identical. We alternated
which binary ran first across seven runs of the three component suites.
Each value is the median paired Rust / Makoto thread CPU ratio
from the [shared benchmark](README.md#method-and-limitations). Higher
values favor Makoto.

| Operation | Previous emitter | Current emitter |
| --- | ---: | ---: |
| Fixed-scale extrema, 64 values | 1.507 | 1.583 |
| Score comparison | 0.741 | 1.001 |
| Intersection selection | 0.855 | 1.047 |

The old emitter already beat Rust for extrema with the updated caller.
Changing the emitter increased the median ratio by another 5%. The two
builds had one low result each on this busy host. The control ranged
from 1.119 to 1.511 and the new emitter from 1.075 to 1.597. The other
six results for each build were at least 1.483 and 1.576 respectively.
All runs are included. Comparing scores and selecting intersections
showed a clearer separation. The control stayed below 0.75 and 0.86
respectively, and the current emitter reached at least 1.000 and 1.044
in every run.

Run from the Kasumi root on a 64-bit host with a C11 compiler. The
[control patch](old-emitter.patch) restores the previous compiler's
output for the same source. Apply it only in a disposable copy.
The saved runs include the [control](compiler-control.txt) and
[current emitter](compiler-current.txt).
Each file records all 50 cases from the three suites. To summarize
either file, run `python3 -B benchmarks/makoto-port/summarize.py
--compiler control` or substitute `current` for `control`.

```sh
set -e
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
control=$(mktemp -d)
cp -R Cargo.toml Cargo.lock rust-toolchain.toml crates vendor tests "$control/"
(cd "$control" && patch -p1) < benchmarks/makoto-port/old-emitter.patch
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
            --lib -- --ignored --nocapture --test-threads=1 --exact \
            exact::bench::bench_makoto_exact rank::bench::bench_makoto_rank \
            group_counts::makoto::tests::bench_makoto_cost) \
            >"target/matched-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --compiler "$version" target/matched-"$version"-[1-7].log
done
```
