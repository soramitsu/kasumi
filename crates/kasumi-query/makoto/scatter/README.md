# F143 · Pricing scattered accesses in a numeric query planner

[Results and limitations](../../../../benchmarks/learned-scan/scatter/README.md) · [Reproduce the experiment](../../../../benchmarks/learned-scan/scatter/reproduce.md) · [Earlier selector](../selector/README.md)

This experimental Makoto package uses the existing eight numeric plans on a resident snapshot of 100,000 rows. The planner reads model summaries, partition bounds and posting indexes. It does not inspect documents, use result counts or try candidate plans to decide. The selected executor still performs all required tests. The Rust planner is unchanged.

## From posting IDs to time estimates

[locality](src/locality.mkt) and its [specification](src/locality.spec.mkt) define an event for a pair of IDs, a bounded extrapolation of an event count and the driver's feature vector. The [benchmark](bench/src/main.mkt) implements the following steps.

1. Locate each inclusive range by binary search on its packed sorted postings. In each nontrivial range, `sample_ids` selects up to 16 adjacent pairs spaced across the range. Short ranges supply every pair. This costs at most 128 additional posting reads for four fields.
2. Count adjacent IDs in the same bitmap word, transitions to another group of eight rows, transitions to another group of 1,024 rows and switches between the two 50,000-row source arrays. On this machine each 16-byte row gives logical groups of 128 bytes and 16 KiB. These groups start at row zero and approximate locality. They do not measure physical alignment, prefetching, hardware misses or actual branch outcomes.
3. For each event separately, multiply the sample frequency by the number of adjacent pairs in the range and round to the nearest integer. A first posting has no predecessor. It enters the different-word class for bitmap writes or the base class for body reads.
4. Construct candidate vectors with `features`. For the covering bitmap, split postings into changes and repeats of the output word. For the shortest list, use the same split on single-field queries. Multiple predicates trigger body reads. Split these into same line, another line on the same page and another page, adding a separate feature for switching arrays. Use the first shortest list in a tie. The other six plans keep the [F142 features](../selector/README.md).
5. Estimate elapsed nanoseconds using `routing::cost` with eight nonnegative coefficients per plan. Skip redundant single and joint predictions covering all rows and the equivalent unclipped hybrid. Apply this dominance check to both new models. Select a minimum with `routing::pick`, resolving ties by smaller plan ID.

Each row of the [frozen model](../../../../benchmarks/learned-scan/scatter/fitted.mkt) has an intercept in ns. Divide other coefficients by 100,000 to get ns per feature unit. The intercept feature is 100,000. For plan 3 the next three columns are new words, repeated words and 100,000 times the number of additional predicates. For plan 4 they are single-field new and repeated words, three body classes, bank transitions and estimated predicate mixing. The three body classes sum to the shortest list length for multi-field queries. Bank switches can overlap those classes.

## Native programs

* [bench](bench/src/main.mkt) runs the eight executors, both selectors with decisions included, and the locality decision alone. Mode `a` audits all four choices, work and bitmaps. Mode `d` exports features and costs including a sentinel of 32,000,000,001 for excluded candidates.
* [calibrate](bench/calibrate.mkt) collects times with selection disabled. [fit](bench/fit.mkt) checks input row order and batch statistics, regenerates training features and calls [routing::fit](../selector/src/routing.mkt) for both models. Policy 1 collapses address classes to a single count while keeping identical training queries, executor timings and exclusion rules. Policy 2 replays F142's weights and policy 3 is the original work rule.
* [checks](bench/checks.mkt) counts all neighboring transitions offline and checks whether replacing samples with exact counts changes the selected plan. [pair](bench/pair.mkt) alternates the locality model and work rule on entire streams of queries. These entry points share the benchmark source as described in the reproduction instructions.
* [compare](compare/src/main.mkt) scores all four policies on identical measured executor times. [probe](probe/src/main.mkt) varies the traversal order with a fixed accepted set.

Native examples and proof replay check the written contracts, including indicator definitions, estimate bounds and conservation of access counts for valid driver vectors. Timing accuracy and optimality are empirical questions. The full scan is the reference for all answer bitmaps.
