# Isolating scaling and document cost changes

These [paired measurements](README.md#method-and-limitations) keep the
Makoto source, Rust implementations, bindings and fixtures fixed at
the [153-case milestone](before-runs.txt) before ordered grouped counts.
The control comes from the previous compiler. The other build enables
checked scaling for C and inline Rust, and removes redundant zero guards
in inline Rust. Only three files differ between the builds. They are
`exact/inline.rs`, `exact/exact.c` and `cost/inline.rs` under
[the query packages](../../crates/kasumi-query/makoto/README.md).

Each cell is the median of seven process medians. A ratio above 1
favors Makoto. The CPU columns give Makoto thread time in nanoseconds
per operation. Each ratio uses paired measurements against the Rust
implementation in that same executable. The two executables alternate
which runs first. The timings include generated code and the host
compiler's inlining and layout decisions. Absolute CPU times can vary
across runs on the shared host. Use the paired ratios to compare the
implementations within each build.

| Operation | Control CPU ns | New CPU ns | Rust / control | Rust / new |
| --- | ---: | ---: | ---: | ---: |
| Estimate document reads | 0.61 | 0.62 | 0.881 | 1.000 |
| Compare mixed scales | 5.88 | 1.68 | 0.571 | 1.987 |
| Scale a coefficient | 3.80 | 1.24 | 0.322 | 1.003 |
| Add mixed scales | 5.80 | 1.56 | 0.564 | 2.073 |
| Aggregate 64 fixed-scale values | 346.35 | 334.56 | 1.355 | 1.400 |
| Aggregate 64 mixed-scale values | 1,009.52 | 485.19 | 0.784 | 1.646 |

In a standalone ARM64 build of both document-cost functions with the
same calling convention, Rust 1.97.1 emitted a single function body
and aliased the second symbol to it. The inline result preserves
saturation even when the input count is the maximum unsigned word.

Document-cost ratios ranged from 0.880 to 0.990 in the control and
from 0.999 to 1.001 in the new build. This establishes parity with
the paired Rust implementation on this fixture. Absolute times for
Makoto were about 0.62 ns in both builds. The corresponding mixed-scale
comparison ratios were 0.564–0.578 and 1.939–1.995.

## How the control differs from the previous release

The [historical run](before-scaling.txt) used a hand-written table of
20 powers for narrow values and a checked loop for wider inputs.
Both builds here start with a single checked multiplication loop.
The old compiler emits that loop directly. The new compiler derives
the 39 admissible ranges and factors during compilation. Compare with
the historical run to measure improvement over the old hand-optimized
source. The control isolates how the compilers treat the simpler source.

## Reproduce

Summarize the [control](scaling-control.txt) or the [new compiler](scaling-current.txt)
with `python3 -B benchmarks/makoto-port/summarize.py --scaling-compiler control`
or `--scaling-compiler current`. Each report covers 54 cases including the
separate C exports. The [patch](scaling-control.patch) restores the exact
three generated files from the previous emitter in a disposable copy.

```sh
set -e
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
control=$(mktemp -d)
cp -R Cargo.toml Cargo.lock rust-toolchain.toml crates vendor tests "$control/"
(cd "$control" && patch -p1) < benchmarks/makoto-port/scaling-control.patch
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
            exact::bench::bench_makoto_exact group_counts::makoto::tests::bench_makoto_cost) \
            >"target/scaling-$version-$run.log" 2>&1
    done
done
for version in control current
do
    python3 -B benchmarks/makoto-port/summarize.py --scaling-compiler "$version" target/scaling-"$version"-[1-7].log
done
```
