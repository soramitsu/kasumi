# Controlled posting traversal

This native Makoto probe isolates the indexed driver's inner loop from the scan planner. Every comparison uses the same resident 100,000 numeric rows, same ID subset, same accepted ID bitmap and same final predicate trace. The records contain three posting ranks, one for each order, and a fourth field equal to ID parity. In each rank column the first K entries of its sorted index select IDs 0 through K−1. All three rank predicates therefore accept each of these IDs.

Each panel has nine treatments. The `order` values are 0 for ascending ID, 1 for shuffled tiles of eight consecutive IDs and 2 for individually shuffled IDs. The point permutation independently shuffles the even and odd subsequences, preserving the exact alternating predicate trace. Tile order also preserves parity. With 16 logical bytes per body, an eight-ID tile spans 128 bytes. This describes logical locality and does not assume physical alignment.

`kind` 0 runs the single-field cover path with no body reads. Kind 1 reads every body and accepts all four predicates. Kind 2 reads every body but accepts exactly the even IDs. Marking output bits is retained throughout. Comparing kinds 0 and 1 reveals whether a traversal-order effect is present even without the scattered source reads.

The main panels set `cross_bank` to 0. Both permutation methods keep IDs within the same 50,000-row source bank, preserving the storage branch as well as predicate outcomes. A separate panel at K = 100,000 sets the flag to 1 and allows permutation across banks. This can also change branch predictability. Small K panels address just the initial K bodies and have smaller working sets than the full panel.

The timer includes clearing, the prelocated F142 posting traversal and consuming all 1,563 output words. It excludes construction, planning and seek costs. Each batch repeats the same traversal floor(4,000,000 / K) times. Nine rotated batches per treatment give the third and fifth order statistics of elapsed ns per pass. Ratios are scaled by 1,000 versus ascending order at the same K, kind and bank mode. The per-ID figure uses the lower quartile and includes fixed bitmap work. The program checks the entire final bitmap after every batch and compares cumulative digests across the three orders. `ms0` through `ms8` are raw elapsed milliseconds.

Run with Makoto 0.2.0 using `kamotsu --package . build --release --unreviewed` and `target/release/scatterprobe > results.csv`. These warm timings include scheduling delays. No hardware cache misses are measured.

## Recorded outcome

[Recorded timings](results.csv) showed scattered-to-sorted all-pass ratios of 0.800, 0.778, 0.875, 1.875 and 1.000 for the five ascending main panel sizes. Even when no source rows were read, the scattered traversal had lower observed lower-quartile time than the ascending traversal in all five cases. A possible contributor is the grouping of updates to the same 64-bit answer word. This mechanism was not measured independently.

Consequently, these measurements do not justify a universal positive per-posting scatter surcharge. Separating source reads from output-word locality and varying the number of distinct source regions is useful for a cost model. The [host load](host.txt) and extreme variability of some batches limit any numerical price inferred from these samples.
