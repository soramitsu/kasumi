# Self-organizing scans on unordered numeric data

The [latest comparison with prebuilt indexes](race/ready/README.md) times all organization from empty state. It measures a read-only index built by the first scan and repeats all 33 workloads on the original rows. The earlier studies measure [conversion to block masks](race/block-masks/README.md), [immediate construction of packed links](race/packed/README.md) and [conversion of tags to links on demand](race/retained/README.md).

**On the original unstructured workload the index learned enough in five queries to answer all 59 subsequent queries without reading a source row.** It visited 171,999 rows to evaluate predicates and 400,000 more to build the index. Including construction, that is 82.1% fewer visits than full scans over the first 32 queries, and 91.1% fewer over all 64. Every returned ID bitmap matched a full scan.

This experiment spends more memory to remove the dependence on primary ID locality. It reserves **500,800 bytes** for the directory and 40 planes at 100,000 IDs. [F141's boxes](../partition/README.md) take 5,120 bytes. Four sorted posting indexes take 3,200,000 bytes. A plane is one bit per row for one bit position of one field. The library learns the field ranges and allocates these planes during queries. It stores no query answers.

[Implementation and invariants](../../../crates/kasumi-query/makoto/slices/README.md) · [Research and alternatives](research.md) · [Reproduction](reproduce.md) · [Per-query audit](audit.csv) · [Summary](summary.csv)

## Learning cost

Each row covers 100,000 records and two groups of 32 range conjunctions. The first group starts empty. The second uses different bounds and keeps the learned state. Each group of full scans would visit 3,200,000 rows. Counts include repeated visits across requests. The construction column counts additional full-field passes separately, even though reading one field can be cheaper than fetching a complete row.

| Workload | First 32 matches | Predicate visits | Construction visits | Next 32 matches | Next 32 visits, including builds |
|---|---:|---:|---:|---:|---:|
| 6 · Shuffled events | 112,292 | 131,411 | 200,000 | 137,381 | 0 |
| 11 · Unstructured | 26,090 | 171,999 | 400,000 | 26,067 | 0 |
| 12 · Full-width integers | 26,103 | 172,416 | 400,000 | 25,832 | 707 |
| 13 · Extreme outliers | 25,799 | 172,809 | 400,000 | 25,436 | 748 |

On workload 11 the first six predicate counts were **100,000 → 30,104 → 29,998 → 9,189 → 2,708 → 0**. The first query learns exact extrema. The next four add ten bits apiece. At that resolution the index distinguishes all values in 0–999. The wider domains still need boundary checks. A covering posting index also needs zero body reads on this task, and visits 3,844,152 postings for the first 32 queries. Reading plane words and producing the output bitmap cost time even when no bodies are touched.

### What changed during development

An initial four-bit increment required twelve construction passes on workload 11. A single distant tail also wasted most of the bit budget on workload 13. The final version packs up to 16 planes together, shares the budget across currently restrictive fields and compresses distant tails into bins that must be checked on a partial overlap. The rule was developed with these synthetic fixtures in view. Subsequent bounds test reuse. The independent public-data check below provides a separate test of generalization.

### Workload changes under a fixed budget

In scenario 14, each of two independent sequences starts cold with a **16-plane pool**. Queries constrain one axis for 16 requests and then switch to another. The first sequence uses fields 0 and 1, the second uses 2 and 3. The static control gets four bits per field before timing. Its idle counters are reset to retain that allocation.

| Sequence | Online predicate visits | Online build visits | Static predicate visits | Planes transferred |
|---|---:|---:|---:|---:|
| Fields 0 → 1 | 109,538 | 300,000 | 404,153 | 4 |
| Fields 2 → 3 | 109,599 | 300,000 | 394,805 | 4 |

On the first switch, six free planes go to the new field. Three queries into the switch, the old field yields four more. The new field then answers the remaining 13 requests without source reads. **Predicate visits fell 72.6% across the two sequences.** Including construction, the online path visited 819,137 rows versus 798,958 for the already-built static control, 2.5% more. Short phases can end before the transfers pay off. The active-field protection can also pin a poor allocation if every field stays constrained.

## Public data

The [Covertype audit](cover.csv) uses 100,000 observations from Jock Blackard's [Covertype dataset, UCI Machine Learning Repository, 1998](https://doi.org/10.24432/C50K5N), available under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The [native reader](../../../crates/kasumi-query/makoto/slices/cover/src/main.mkt) takes every fifth record starting at row zero from the first 500,000 rows. It also tests the same records after assigning ID `(66959 × i + 726) mod 100000`. No class labels are used.

The **records are real and the queries are synthetic**. Each query centers on sample row `(7919 × k + 431) mod 100000`. Its inclusive radii are 100 meters of elevation, 45 degrees of aspect, 5 degrees of slope and 100 meters of horizontal distance to hydrology. Aspect uses ordinary linear bounds. Query generation is separate from selection. Each order starts with an empty directory.

| Record order | F141 partial-block visits | Predicate visits | Build visits | Matches across 64 queries |
|---|---:|---:|---:|---:|
| Source | 5,681,059 | 154,610 | 600,000 | 45,297 |
| Shuffled | 6,399,137 | 154,610 | 600,000 | 45,297 |

Both orders required **754,610 total visits**, 88.2% fewer than 6.4 million for full scans. The final 32 queries in each order required zero additional row visits. The learned allocation reached 38 planes. The F141 column sums the sizes of partially overlapping boxes and excludes its construction cost. The public-data run checks every output bit against raw predicates and records work counts only.

## Timing and verification

Median microseconds per query across seven rotated batch averages, rounded to whole microseconds. A cold batch includes all online construction, beginning with a zeroed directory for each pass. In the next batch the online state is already populated. Both field-switch sequences start empty. All conventional controls and F141 boxes are prebuilt. The conventional column gives the smaller median of the two posting strategies.

| Workload | Phase | Full scan | F141 boxes | Best conventional | Online |
|---|---|---:|---:|---:|---:|
| Shuffled | Cold | 1,203 | 1,104 | 281 | 521 |
| Shuffled | Next | 958 | 990 | 302 | 477 |
| Unstructured | Cold | 1,898 | 3,938 | 1,206 | **930** |
| Unstructured | Next | 1,607 | 3,773 | 1,133 | **635** |
| Full-width | Cold | 1,419 | 3,516 | 669 | 1,680 |
| Full-width | Next | 1,896 | 3,398 | 1,081 | 1,117 |
| Outliers | Cold | 1,727 | 2,995 | 1,047 | 1,286 |
| Outliers | Next | 1,701 | 3,359 | 1,039 | 1,260 |
| Fields 0 → 1 | Cold | 2,549 | 3,328 | 924 | 419 |
| Fields 2 → 3 | Cold | 3,451 | 4,417 | 943 | 987 |

**On workload 11 the online plan had the lowest median in both phases.** Prebuilt postings had lower medians on shuffled events, full-width values and outliers. Even the full scan had a lower cold median on full-width data. The static equal allocation on the field-switch test measured 935 and 1,174 µs. The [shared host](load.txt) was heavily loaded. For example, the middle half of the subsequent unstructured batches ranged from 91 to 1,013 µs per online query and 797 to 1,159 µs for bitmap postings. Timing differences are descriptive. Work counts reproduced exactly.

* The [driver](../../../crates/kasumi-query/makoto/slices/bench/driver.mkt) reuses the F141 full scan (0), sorted postings combined into bitmaps (3), shortest posting with residual checks (4), and adaptive boxes (6). Arm 8 is online and arm 9 is the fixed-budget static control for workload 14. All perform the same in-memory selection and consume all result words. The Rust planner, storage, JSON parsing, document retrieval and network are outside the measurement. The benchmark reserves arrays for all competing plans.
* Workloads 6 and 11 start with the original F141 rows and 32 queries. The next 32 use a separate deterministic generator. Workload 12 uses four mixed unsigned 32-bit coordinates and a range spanning about 30% of each domain. Workload 13 uses the same mixed values modulo 1,000, replacing values divisible by 1,024 before reduction with the maximum unsigned integer. Bounds cover 300 values per field. Workload 14 uses the rows from 11 and one restrictive range at a time.
* All 1,664 plan outputs across 320 synthetic queries were compared word for word with full scans. The [reporter](../../../crates/kasumi-query/makoto/slices/report/src/main.mkt) checked the [364 timing batches](results.csv) against audit totals and full-scan digests. The two complete synthetic audits and two public-data audits were byte-identical on replay. The [small differential checks](checks.txt) cover another 82,308 requests and input validation. The [build log](build.txt) records 495 library proof obligations and six interpreter/native examples. They cover the specified contracts and safety conditions. The bitmap comparisons provide separate empirical evidence of exactness.
