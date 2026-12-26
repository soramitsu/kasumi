# Full scans, learned scans and numeric indexes

For 100,000 events stored roughly in day order, the [learned scan](../../docs/learned-scan.md)
reduced median single-day latency from 25.23 ms to 1.31 ms. Kasumi's numeric
index took 0.46 ms. One backdated event left the speedup intact. Shuffling
days across IDs eliminated the savings for queries with matches.

All **858 three-way comparisons** across three runs of each benchmark
returned identical ordered responses, including the warm-ups. The
[benchmark](../../crates/kasumi-query/src/learned_bench.rs)
calls `QueryIndexes::execute` on resident documents. The timer covers query
planning, filtering, ordering and producing the entire result. It excludes
setup, response comparison, server admission, disk access and network I/O.

## Latency and body accesses

Each time cell shows **p50 / p95 in microseconds**. Each column reports the
median of the three runs for that statistic. The speedup divides scan p50
by learned p50. The final column counts mean document body accesses through
the learned path, including the second access to produce each result row.

| Data | Filter | Full scan | Learned scan | Numeric index | Speedup | Body accesses |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Ordered | Day | 25,230.0 / 29,490.4 | 1,307.8 / 2,263.7 | 457.1 / 708.1 | 19.3× | 4,716.9 |
| Ordered | 3 days | 28,297.0 / 35,975.0 | 3,203.5 / 6,882.5 | 1,910.1 / 2,503.0 | 8.8× | 8,671.6 |
| Ordered | Miss | 27,993.9 / 36,458.0 | 3.7 / 11.1 | 3.7 / 12.0 | — | 0.0 |
| Late | Day | 30,379.0 / 48,245.2 | 1,602.4 / 3,876.6 | 568.4 / 834.1 | 19.0× | 4,717.1 |
| Late | 3 days | 30,898.0 / 40,057.9 | 3,385.9 / 6,988.0 | 1,908.5 / 4,574.9 | 9.1× | 8,671.8 |
| Late | Miss | 30,967.2 / 47,997.4 | 3.1 / 16.7 | 3.5 / 19.1 | — | 0.0 |
| Shuffled | Day | 31,126.9 / 50,852.1 | 29,463.5 / 37,309.2 | 881.5 / 3,060.9 | 1.1× | 101,049.2 |
| Shuffled | 3 days | 36,431.1 / 79,647.2 | 38,362.8 / 78,467.9 | 2,751.8 / 14,596.2 | 0.9× | 103,173.2 |
| Shuffled | Miss | 26,815.8 / 40,653.5 | 3.2 / 17.2 | 3.7 / 12.1 | — | 0.0 |
| Distinct | 1 key | 37,501.4 / 67,374.9 | 434.4 / 1,136.7 | 12.3 / 22.2 | 86.3× | 1,616.6 |
| Distinct | 128 keys | 37,924.5 / 62,937.5 | 499.5 / 1,714.2 | 71.6 / 176.3 | 75.9× | 1,743.6 |

For an ordered single-day query, the full scan averaged 101,049.2 body
accesses, the learned scan 4,716.9 and the numeric index 1,049.2. On shuffled
data the learned planner fell back to a full scan for every hit query.
Small timing differences there reflect run variability and planning overhead.
Every miss requests a day above the observed maximum. Both optimized methods
can exclude these queries without reading a body. Missing values inside
the observed range can require reads.

The distinct-key run shows why a conventional index remains useful even
when keys follow ID order perfectly. Each of 64 intervals covers many
values. A point lookup still checked about 1,616 candidate bodies on average.
The numeric index went directly to the single result in 12.3 µs, compared
with 434.4 µs for the learned scan.

## Preparation and memory

Median setup times include constructing the common query generation.

| Operation | Full scan | Learned scan | Numeric index |
| --- | ---: | ---: | ---: |
| Ordered build | 37.10 ms | 41.02 ms | 89.87 ms |
| Shuffled build | 39.40 ms | 47.23 ms | 125.43 ms |
| Distinct build | 42.87 ms | 60.08 ms | 226.99 ms |
| One backdated replacement | 117.54 µs | 36.13 µs | 58.00 µs |

Each process measured each setup once in a fixed order. The shared host
produced large outliers, including a 9.18 ms scan replacement. These three
samples cannot establish a write throughput advantage.

The fresh one-field model occupies an estimated **1,268 bytes**, counting
the model struct and string and vector capacities. The copy after the
backdated replacement occupies 1,264 bytes. Each field has a flat state of
1,160 bytes with room for 64 leaves and 16 exceptions, so its size does not
depend on the data. The saved runs predate this state. They reported 2,420
and 1,208 bytes for leaves in a growing vector, and the times above are
from those runs. The conventional index stored 100,000 posting IDs, or
**1,600,000 bytes** of ID handles alone on this machine. These figures
exclude allocator overhead, shared primary storage, reference counts and
index tree structure. They measure different components of persistent
in-memory state. Per-query workspace is separate. It peaked at about
14.8 MB for all three ordered single-day plans. See the
[individual run summaries](results.txt) for all timings and counts.

## Reproduce

Run from Kasumi's root. Measurements used an Apple M2 Ultra running macOS
27.3, Rust 1.97.1 and the release profile with LTO disabled and 16 codegen
units. The working tree included this feature on top of `157bed2a1274`.

```sh
export CARGO_PROFILE_RELEASE_LTO=off
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
for benchmark in bench_learned_search bench_distinct_keys
do
    for run in 1 2 3
    do
        cargo test --release --locked -p kasumi-query --features learned-scan \
            --lib "learned_bench::$benchmark" -- \
            --ignored --exact --nocapture --test-threads=1 || exit 1
    done
done
```

- **Ordered** uses `evt-00000` through `evt-99999` over 100 days. Daily volume
  varies by up to 130 around 600 for the first half and 1,400 for the second.
  Events have a 20% chance of a one-day delay and 5% of two days.
- **Late** updates the last document to day 1 through each existing
  generation's delta path. **Shuffled** builds new generations after a
  deterministic permutation preserving day frequencies.
- The event filters are equality, a half-open three-day range and an
  out-of-domain equality. Eight starting days span both arrival rates and
  the transition.
- **Distinct** assigns consecutive keys from 0 to 99,999 to the same
  numeric field. It multiplies the eight query starts by 1,000 and looks
  up one key or 128 consecutive keys. This separate benchmark was run
  later on the same shared host. Compare strategies within each row.
- The baseline disables model construction. The conventional plan declares
  a single nonunique numeric index on `/day`. Every query permits scans.
- Each data and filter combination uses two warm-ups and 24 measured
  trials per strategy per process. The trial order cycles through all six
  permutations of the three plans. Percentiles use the nearest rank. The
  harness compares results and checks body access counts outside the timer.

## Related experiment

The [native Makoto intersection benchmark](intersection/README.md) compares
the single-prediction rule with joint numeric windows, full scans and two
sorted posting strategies. Its unit of work is producing an exact ID bitmap.
The engine timings above cover complete responses.

The [adaptive geometric partitioning benchmark](partition/README.md) repeats
those five controls and adds fixed blocks, learned blocks and learned blocks
clipped to the predicted windows. It reports construction cost and query
timings for twelve workloads, including shuffled and noisy controls.

The [learned plan selector](selector/README.md) trains on those twelve
layouts and tests on eight new ones. It compares each decision with the
measured fastest executor, a simple work-count rule and every fixed plan.

The [scattered-access experiment](scatter/README.md) repeats those eight
layouts with a model trained on 192 queries. It compares the model with
an equally trained version that ignores addresses, the original selector
and the work-count rule. Only one layout beat the rule in all three runs.

The [sampling gate](gate/README.md) trains on 256 separate queries and
compares the cost of gathering more information with the value of a
better plan. The follow-up checks when bounds on unseen observations
allow sampling to stop early while preserving the decision.

The [direct executor selector](executor/README.md) learns from the timings
of all eight executors on 448 calibration queries. It avoided costly mistakes
on four scattered fields. It beat work counts in every repeat on just one
of the original eight layouts. The report includes two more panels and
checks how often separate timing runs agree on a fastest plan.

The [selective override benchmark](savings/README.md) learns expected
savings over the work winner and charges for extra planning. Four panels
compare fastest picks and timed query streams against work counts, a
faster implementation of the same rule and the direct selector.

The [physical-order benchmark](ordering/README.md) asks when to distrust
those savings. It compares two learned vetoes, controls without explicit
order samples and a full count of adjacent posting transitions. Four
new pairs hold the records and predicates fixed across permutations.

The [self-organizing scan](slices/README.md) builds bitmaps during queries
on unordered data. It measures cold and subsequent queries separately,
checks how memory moves between fields, and compares work on the same
public dataset before and after shuffling.

The [online selector comparison](slices/race/groups/README.md) starts each pass
with an empty directory. It measures the same queries against two sorted
posting plans, both ready to use and with construction included.
