# How often does the online index beat sorted postings?

The [latest comparison](ready/README.md) measures a first scan that builds a read-only index and repeats the 33 workloads on the original rows. Earlier studies cover [conversion to block masks](block-masks/README.md) and [collecting the first bitmap while building packed links](packed/README.md).

This page archives the first packed-key comparison. The [tag experiment](retained/README.md) measures how much of a column scan can be reused for later keys and repeats the 33 workloads on the original rows. The [layout study](column/README.md) compares row scans with contiguous input. The [previous results](fused/README.md) measure two ways to collect the first result while building a reusable index. The [first-lookup study](opening/README.md) compared a scan without a workspace to building a directory for a stream of keys. The [grouped study](groups/README.md) covers grouped bounds, mixed points and ranges, and the cost of consuming random lookup results. The [one-pass study](one-pass/README.md) includes separate two-key measurements. The [previous run](deferred/README.md) tested deferred construction. The [cold comparison](cold/README.md) measured a paged directory and a faster single-field filter. The [earlier run](equality/README.md) introduced a bounded cache for clustered equality and a tagged directory for scattered keys.

**The [native Makoto selector](../../../../crates/kasumi-query/makoto/slices/online/README.md) won all 33 group medians when both sides paid to organize the data.** It won 570 of 594 paired trials (96.0%). A shorter horizon, different distribution or a ready-to-use conventional index can change the outcome.

| Comparison | Group wins | Losses | Ties | Trial wins | Losses | Ties |
|---|---:|---:|---:|---:|---:|---:|
| Both start empty, main suite | 25 | 0 | 0 | 430 | 19 | 1 |
| Both start empty, additional layouts | 8 | 0 | 0 | 140 | 4 | 0 |
| Online starts empty, postings ready, main suite | 22 | 2 | 1 | 345 | 94 | 11 |
| Online starts empty, postings ready, additional layouts | 8 | 0 | 0 | 127 | 14 | 3 |

With the conventional index already built, the online selector won **30 medians**, lost single-day equality and random points, and tied the first sequence on Covertype in file order. Random points remained the hardest case. The prebuilt plans won all 18 paired trials there. A ready-to-use posting index can jump to each hit immediately. The online path still has to read the field once to build its buckets.

[Reproduce the runs](reproduce.md) · [Main results](summary.csv) · [Additional results](holdout/summary.csv) · [Library and exactness](../../../../crates/kasumi-query/makoto/slices/online/README.md)

### Selected medians

Times are microseconds per query, including the online index's organizing work spread over each fresh sequence. The conventional columns use the faster of the two plans in each trial. Workloads 0–17 use 32 queries. Workloads 18–25 use 16.

| Group | Online | Postings ready | Postings with build |
|---|---:|---:|---:|
| Single day | 5.4 | 4.4 | 22.5 |
| Shuffled events, first sequence | 19.5 | 62.5 | 168.0 |
| Four dispersed fields, first sequence | 46.9 | 218.8 | 1,078.1 |
| Covertype, first sequence | 160.2 | 160.2 | 660.2 |
| Covertype shuffled, first sequence | 46.9 | 171.9 | 753.9 |
| Random point hits | 17.1 | 2.0 | 294.4 |
| Four dispersed fields, mixed widths | 199.2 | 851.6 | 2,185.5 |
| Three interleaved streams | 312.5 | 349.6 | 972.7 |

## What changed and how it held up

| Check | Earlier work | Final work |
|---|---:|---:|
| Shuffled events, first sequence, predicate and construction visits | 331,411 | 200,192 |
| Four dispersed fields, first sequence, predicate and construction visits | 571,999 | 428,860 |
| Full-width points, candidate checks for 32 hits | 25,172 | 814 |
| Four-field mixed widths, predicate visits for 16 queries | 386,015 | 67,823 |
| Three interleaved streams, predicate visits for 16 queries | 383,501 | 79,026 |

The first two rows compare with the original [bit-sliced experiment](../README.md) on the same first 32 queries. The new packed layout answers both shuffled sequences from the index after building the two fields. The point comparison uses the [12-trial pilot](pilot/summary.csv), which still used packed keys for scattered equality. Both versions pay 100,192 construction visits for points. The last two rows compare with the [first run on the eight extra layouts](before-density/holdout/summary.csv). The number of construction visits stayed at 400,192 and 300,192 respectively.

The pilot lost the first shuffled sequence on both timing comparisons. The [next run](before-density/tally.csv) and its [repeat](before-density/repeat/tally.csv) increased batches for short requests and added the point path. Both won all 25 group medians with build costs included. Against prebuilt indexes they won 22 and 23 medians respectively. Single-day and random point requests lost both times. Time differences across revisions include load and batching effects. The deterministic work counts give a cleaner comparison of the changes.

The [eight additional layouts](before-density/holdout/tally.csv) were first tested after fixing the point path, with 8 of 8 median wins in both comparisons. Two broad workloads still showed excessive rechecks. The final selector uses the population of the candidate bitmap to decide whether to compute the certain interior for three or four active fields. The final eight-layout run is a retest after tuning. The original 800-query audit was unchanged.

## Evidence

| Suite | Per-query audit | Raw timings | Per-group medians | Trial counts |
|---|---|---|---|---|
| Main | [800 queries](audit.csv) | [450 trials](results.csv) | [25 groups](summary.csv) | [Totals](tally.csv) |
| Additional layouts | [128 queries](holdout/audit.csv) | [144 trials](holdout/results.csv) | [8 groups](holdout/summary.csv) | [Totals](holdout/tally.csv) |
| Before density check | [Audit](before-density/audit.csv) | [Timings](before-density/results.csv) | [Medians](before-density/summary.csv) | [Totals](before-density/tally.csv) |
| Before density check, repeat | [Audit](before-density/repeat/audit.csv) | [Timings](before-density/repeat/results.csv) | [Medians](before-density/repeat/summary.csv) | [Totals](before-density/repeat/tally.csv) |
| First additional run | [Audit](before-density/holdout/audit.csv) | [Timings](before-density/holdout/results.csv) | [Medians](before-density/holdout/summary.csv) | [Totals](before-density/holdout/tally.csv) |
| Pilot | [Audit](pilot/audit.csv) | [Timings](pilot/results.csv) | [Medians](pilot/summary.csv) | [Totals](pilot/tally.csv) |

## What the index pays for

Each pass starts from resident source rows and an empty online directory. The first restrictive query samples 96 nearby pairs. It chooses exact min/max boxes for clustered rows, packed seven-bit keys for scattered ranges, or bucket chains for a scattered single-field point workload. The selector sees only the rows, capacity, current predicate and state from earlier calls. It receives no workload number, ordering hint, future bounds or posting metadata. It stores no answers.

The timer includes the directory reset, sample, building and replacing fields, all predicates, output bitmap production and consumption. Each field build counts a pass over the rows. A first four-field restriction can therefore cost **400,192 construction visits**. Backing arrays are allocated before timing for all three arms. Reused online data is inaccessible until rebuilt. This measures organization from empty state on resident data, with no charge for loading, allocating the backing arrays, decoding JSON, ordering documents or sending results.

The [driver](../../../../crates/kasumi-query/makoto/slices/race/driver.mkt) keeps the [F141 sorted posting executors](../../../../crates/kasumi-query/makoto/partition/bench/src/main.mkt). One bitmap plan unions the IDs in each field's sorted slice and intersects the results. The other plan takes the shortest slice and checks the remaining predicates on the source rows. Both binary-search packed value/ID pairs. A stable byte-wise radix build skips constant key bytes. Both arms share that construction cost as alternatives, charged once for either plan.

* **Both start empty.** Measure a batch of fresh radix builds on the declared fields in every trial, one build per query sequence. Add this batch's elapsed time to the faster conventional query batch in that trial. The model assumes an index on each declared field. A conventional index built only on selected fields can have a different cost.
* **Prebuilt.** Give the faster conventional plan its index for free. The online timer still starts from empty on every pass. The primary comparison takes the faster conventional arm in each trial, then its median (`paired_best_ns`). The summaries also show the faster of the two separate plan medians (`best_prebuilt_ns`). These quantities can differ.
* **Memory.** A 40-slot online pool and directory reserve 500,800 bytes. Scenario 14 uses 200,704 bytes. The two sorted plans use the same index, with 800,000 bytes of live postings per field and 800,000 bytes of reusable build scratch plus counters. The harness reserves enough backing space for four fields. Source rows and result buffers are common.

## Cases and controls

Every dataset has 100,000 dense immutable IDs. Each group starts independently, including phase 1. In the main suite, 18 datasets yield 25 groups of 32 queries. The extra suite keeps the original 16-query horizon of each of eight [F142 layouts](../../selector/layouts.md). The scenario numbers there are shifted by six to avoid overlap with cases in this experiment.

| Scenario | Data and workload |
|---|---|
| 0–5, 7 | [F140](../../intersection/README.md) single day, overlapping ranges, disjoint ranges, two keys meeting at a point, late events and broad ranges |
| 6 | Shuffled events with two different sequences of bounds |
| 8–10 | [F141](../../partition/README.md) uneven runs, bursts and paired quadratics |
| 11–14 | Four dispersed fields, full-width values, rare maximum outliers and a changing active field. Each has two phases |
| 15–16 | Covertype in file order and with IDs permuted, each with two phases |
| 17 | 32 point hits on distinct full-width values |
| 18–21 | Ordered squares, uneven three-field runs, interrupted clocks and parabolic motion |
| 22–25 | Scattered ticks, four independent fields, correlated clocks and three interleaved streams |

The [Covertype reader](../../../../crates/kasumi-query/makoto/slices/cover/src/main.mkt) takes every fifth record of the first 500,000 and reads elevation, aspect, slope and horizontal distance to hydrology. Each query uses a sampled center with respective inclusive radii 100, 45, 5 and 100. Both orders use the same centers. The measurements use Jock Blackard's [Covertype dataset, UCI Machine Learning Repository, 1998](https://doi.org/10.24432/C50K5N), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

## How to read the numbers

The three plans run in all six orders, repeated three times. Each of the 18 trials times multiple fresh passes to limit the effect of the millisecond clock. Scenarios 0, 5 and 17 use 32 passes per arm. Other scenarios below 11 and the eight additional layouts use 16. The remaining groups use four. The timer is `os_steady_ms()` on a shared Apple M2 Ultra. Each trial reports elapsed milliseconds, including scheduler delays. The [reporter](../../../../crates/kasumi-query/makoto/slices/race/report/src/main.mkt) divides by passes and requests to get a batch mean. Medians of these means are shown in nanoseconds per request. They are not single-request latency measurements.

Group medians use strict comparisons of the reported values. A paired trial win requires a margin of at least 2 ms over the faster conventional arm for the entire batch. A loss requires the reverse margin. Smaller gaps count as ties. Paired trial counts and group medians answer different questions. No timing outliers are removed. The machine was heavily loaded, with some runs overlapping other work, including an earlier benchmark repeat. Use the raw data and repeat on an idle host before relying on a specific speedup.

Before timing, every plan must overwrite a poisoned result with all 1,563 words of the independent full-scan answer, including padding. Every timed pass consumes all words and checks its cumulative digest and work counts. The [native oracle checks](checks.txt) cover another 173,960 queries, including point-to-range transitions. The [build record](build.txt) lists the proof obligations. The [contract](../../../../crates/kasumi-query/makoto/slices/online/src/online.spec.mkt) covers call shapes. Full-scan equivalence is tested empirically.

These are two conventional sorted-posting controls on finite workloads. The comparison does not cover all conventional indexes, updates, sparse visibility, short single requests in isolation or the Rust server.
