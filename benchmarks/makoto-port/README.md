# Makoto and Rust in Kasumi

**[Primary directory](#primary-directory)** measured
0.999–1.002× Rust across 32 comparisons of complete queries switching
one decision at a time. Switching all grouped operations together
measured 1.000–1.001× across nine queries. Above one favors Makoto.

The [report](primary.md) covers admission of each ID, buffer growth,
partial directories and the choice of candidate universe. It includes a
[focused repeat](primary-replay.txt) and [longer samples](primary-long.txt)
of all 415 new comparisons.

The 4,150 cases include [3,735 earlier cases](before-primary.txt).
Of 957 query measurements, 569 repeat a workload with fewer operations
switched. All Makoto paths remain opt-in.

The [ordered page decoder](pages.md) of the store is reported separately.
In the release profile its parser measured 0.581–1.040× Rust and the
complete decode 0.954–1.007×. It is not among the 4,150 cases.

The [learned field model](#learned-field-model) is separate too. In the
release profile complete queries measured 1.001–1.137× Rust, and six
kernels are slower than Rust at 0.732–0.970×.

The [KV directory pages](#kv-directory-pages) are separate as well. In the
release profile one-page operations measured 0.999–18.495× Rust and reads
of a directory in memory 1.023–2.432×. Against a faster Rust version of the
same code they measured 0.956–3.088× and 1.037–1.365×.

The [counted pages](#counted-pages) are separate too. In the release profile
the first groups of a collection measured 0.921–1.537× Rust, the order of
counted groups 1.421–4.754× and complete queries 0.994–1.336×. The same groups
measured 0.817–1.158×, 0.820–0.980× and 0.971–1.135× against Rust that packs
its sort keys in the same way, and the orders 0.216–0.721× against the standard
library's sort.

The [row blocks of frozen runs](#row-blocks-of-frozen-runs) are separate too. In the
release profile encoding measured 0.851–2.256× Rust, decoding 0.938–2.494×, the
check of a plain block 0.779–1.070×, key heads 0.842–5.697× and searches
0.878–1.299×. Complete stores show no gain. Against Rust code
that also moves 16 bytes at a time, encoding measured 0.674–2.169× and decoding
0.785–1.027×. Against a branching search loop in Rust, searches measured 0.865–1.035×.

The [filter programs](#filter-programs) are separate as well. In the release profile one
document measured 0.883–1.848× Rust, scans 0.878–1.416× and complete queries
0.966–1.146×. Against Rust that compares without copies the same groups measured
0.837–1.330×, 0.871–1.148× and 0.961–1.011×. Queries over few documents cost the same with
and without the feature, since a program is built only where they repay it.

## Reading the tables

Each time is the median of seven process medians in **thread CPU
nanoseconds per operation**. A paired ratio above 1 favors Makoto.
Within each run the harness divides Rust time by Makoto time for each
pair, then takes the median. The three columns are summarized independently.
Dividing the time columns can give a different ratio, particularly when
the host moves work between cores. Use the paired ratios when comparing
implementations. Differences near one can reflect measurement noise.

Rows with a separate `c` in their name measure generated C against
the same Rust algorithm. Other rows use the selected Kasumi implementation.
The field encoder and decimal limit checks use generated C on the Makoto
side. The other Makoto operations use inline Rust from the same compiler.

## Exact aggregation

Makoto recognizes a complete checked signed addition in the library
emitter. The generated Rust uses `checked_add`. C uses an unsigned sum
and tests the sign bit against both inputs. This avoids branching on
the sign of a varying addend. Failed alignment or addition still promotes
the sum at the first failure. No later cancellation can undo promotion.

The [benchmark](../../crates/kasumi-query/src/exact/bench.rs) starts
with parsed coefficients. Both paths use the same Kasumi state handling,
allocation and arbitrary-precision fallback. Before timing, it checks
coefficients, scales, promotion and positions of the extrema.

- `scaled`, `add` and `compare` use 1,024 signed operand pairs with
  different scales, alignment failures and full-width carries. Rust uses
  a 39-entry table and checked multiplication. Makoto generates a table
  of all 39 factors with their valid signed input ranges. An exponent
  outside 0–38 or an input outside the selected range fails alignment.
  The first branch of `compare` still handles two zero exponents directly.
  Both the Rust and Makoto implementations can inline the test wrapper
  that measures a single alignment.
- `average` times long division and half-even rounding to four places.
  `average_fallback` forces promotion with a repeating quotient at 60
  places and includes the cost of returning the arbitrary-precision result.
- Each `group` operation processes 64 values, updating a sum and both
  extrema, then computing the mean. Fixed groups use scale 2. Mixed
  groups use scales −2 to 7. The fallback case inserts an
  arbitrary-precision input at row 32. All three include result conversion.
  These groups differ from the operand corpus in scale distribution and
  operation mix, so primitive timings alone do not predict their cost.

The `_sum`, `_min`, `_max` and `_extrema` suffixes isolate 64 updates
without converting the result to a decimal or computing the mean.
`_extrema` tracks both positions. Makoto recognizes the three-way
integer comparison and emits `i128::cmp` with the original rank offset.
Both implementations inline the shared Kasumi comparison wrapper.
Across seven runs, the paired ratios for fixed-scale extrema were
1.543–1.638. For mixed-scale extrema they were 2.401–2.574.
The ratios for scalar mixed-scale comparison were 2.035–2.223.
The [earlier control](compiler.md) separates
the effect of caller inlining on fixed-scale extrema.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| exact_group_fixed | 1,051.19 | 739.58 | 1.433 |
| exact_group_fixed_sum | 333.09 | 156.09 | 2.121 |
| exact_group_fixed_min | 328.59 | 126.06 | 2.616 |
| exact_group_fixed_max | 284.83 | 97.43 | 2.938 |
| exact_group_fixed_extrema | 295.80 | 182.64 | 1.622 |
| exact_group_mixed | 817.14 | 500.24 | 1.625 |
| exact_group_mixed_sum | 332.46 | 266.54 | 1.251 |
| exact_group_mixed_min | 628.87 | 134.69 | 4.626 |
| exact_group_mixed_max | 625.75 | 130.80 | 4.785 |
| exact_group_mixed_extrema | 711.43 | 279.97 | 2.530 |
| exact_group_fallback | 3,579.76 | 3,359.05 | 1.067 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| exact_scaled | 1.29 | 1.27 | 1.019 |
| exact_add | 4.80 | 1.50 | 3.188 |
| exact_compare | 3.74 | 1.69 | 2.211 |
| exact_average | 17.55 | 15.47 | 1.145 |
| exact_average_fallback | 543.72 | 532.29 | 1.027 |
| exact_c_scaled | 3.91 | 4.90 | 0.791 |
| exact_c_add | 4.88 | 2.54 | 1.930 |
| exact_c_compare | 3.94 | 3.10 | 1.635 |
| exact_c_average | 20.11 | 18.06 | 1.008 |
| exact_c_average_fallback | 533.20 | 558.53 | 0.955 |
| exact_c_group_fixed | 495.12 | 491.78 | 1.009 |
| exact_c_group_mixed | 818.60 | 676.68 | 1.206 |
| exact_c_group_fallback | 3,648.76 | 3,502.28 | 1.028 |

### Complete grouped queries

The [query benchmark](../../crates/kasumi-query/src/exact/query_bench.rs)
scans 2,048 resident invoices without a declared index. Each query
returns 32 groups of 64 with sum, minimum, maximum and mean rounded to
four places. Fixed inputs normalize to scale 2. Mixed inputs span scales
−2 through 7. The fallback case inserts a 37-digit coefficient at row 32
of every group. Before timing, the harness checks each group against
`BigDecimal` calculations and Kasumi's arbitrary-precision rounding, then
compares both complete responses. Parsing, grouping, resource checks and
result construction run on both sides. Only exact arithmetic changes.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| exact_query_fixed | 1,372,208.50 | 1,357,375.00 | 1.009 |
| exact_query_mixed | 1,444,375.00 | 1,396,667.00 | 1.034 |
| exact_query_fallback | 1,707,354.00 | 1,687,021.00 | 1.017 |

## Search result ordering

The [comparison benchmark](../../crates/kasumi-query/src/rank/bench.rs)
uses 1,024 pairs of hits with shared ID prefixes and 19 possible numeric
scores plus missing values. The equal-score workload forces the ID
tie-break. The sort orders indices into 64 batches of 128 hits. Both
implementations use the same Rust sorting algorithm. Separate parity
tests include signed zero, infinities and distinct NaN payloads.
Makoto lowers the reversal of the lower half of the unsigned bit range to
a sign mask and a descending signed comparison. The Rust binding decodes
the three tags directly. The [Lean check](../../verification/lean/Kasumi/TextRank.lean)
proves equality of the score predicates extracted from both builds for
every pair of 32-bit inputs. Score comparison ratios were
0.996–1.005 and the 128-hit sort ratios were 0.960–1.015.

The [search queries](../../crates/kasumi-query/src/rank/query_bench.rs)
run a three-term BM25 search over 1,024 indexed notes, each 24 tokens
long. They return 512 hits including scores and document bodies. The
number of adjacent equal scores is 8 for `few_ties` and 504 for
`many_ties`. Only the score and ID comparator changes. Both queries
check the complete ordering against Rust before timing.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| rank_score | 0.94 | 0.94 | 1.000 |
| rank_c_score | 0.93 | 1.81 | 0.511 |
| rank_id_tie | 3.52 | 3.52 | 1.000 |
| rank_c_id_tie | 3.41 | 4.64 | 0.735 |
| rank_sort_128 | 4,944.86 | 4,994.35 | 0.990 |
| rank_c_sort_128 | 4,926.72 | 6,070.27 | 0.817 |
| rank_query_few_ties | 602,500.00 | 606,875.00 | 0.999 |
| rank_query_many_ties | 612,708.50 | 618,958.50 | 0.999 |

## Grouped-count planning

The [component benchmark](../../crates/kasumi-query/src/group_counts/makoto/tests.rs)
times 15 functions on 2,048 inputs each. Every function also has a C
control. The [formulas](../../crates/kasumi-query/makoto/cost/README.md)
give the units and tie rules.

- `width` counts significant bits. `intersection` returns a strategy
  and its cost, preferring the first minimum. `documents`, `hash` and
  `ordered` estimate work. `packed` tests eligibility for a packed set.
  In `documents` the compiler removes an early return for zero after
  establishing that the other factor is at most 96 and the product is zero.
- `lower` bounds ordered work from below. `route` chooses an initial
  plan, `alternative` compares classification, hashing and document
  reads, and `decision` checks a cutoff. The host also uses that decision
  after a cancellable walk of posting lengths when the bounds overlap.
- `classification` estimates work for one to eight dictionary values.
  `allowance` decides whether a discount could change admission.
  `endpoint` checks widths before inspecting a long common prefix.
  `lookup` selects how to probe a surviving run. `short_key` checks
  each key for the 8–16 byte representation. The Rust and Makoto
  wrappers for these five decisions use the same inlining hint.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cost_width | 0.43 | 0.42 | 1.000 |
| cost_c_width | 0.42 | 0.93 | 0.453 |
| cost_intersection | 1.57 | 1.51 | 1.049 |
| cost_c_intersection | 1.58 | 2.31 | 0.682 |
| cost_documents | 0.55 | 0.55 | 0.999 |
| cost_c_documents | 0.55 | 0.93 | 0.586 |
| cost_hash | 0.82 | 0.82 | 1.000 |
| cost_c_hash | 0.82 | 1.03 | 0.792 |
| cost_packed | 1.11 | 0.98 | 1.143 |
| cost_c_packed | 1.11 | 2.78 | 0.409 |
| cost_ordered | 1.41 | 1.28 | 1.108 |
| cost_c_ordered | 1.41 | 1.37 | 1.028 |
| cost_lower | 1.16 | 1.06 | 1.088 |
| cost_c_lower | 1.16 | 1.16 | 0.995 |
| cost_route | 1.16 | 1.15 | 1.001 |
| cost_c_route | 1.15 | 2.92 | 0.397 |
| cost_alternative | 2.02 | 1.09 | 1.841 |
| cost_c_alternative | 2.01 | 2.55 | 0.785 |
| cost_decision | 0.64 | 0.58 | 1.000 |
| cost_c_decision | 0.57 | 1.54 | 0.372 |
| cost_classification | 1.40 | 1.06 | 1.316 |
| cost_c_classification | 1.40 | 2.11 | 0.664 |
| cost_allowance | 1.07 | 1.07 | 1.000 |
| cost_c_allowance | 1.07 | 1.55 | 0.692 |
| cost_lookup | 1.90 | 1.42 | 1.325 |
| cost_c_lookup | 0.86 | 1.54 | 0.555 |
| cost_endpoint | 0.55 | 0.55 | 0.999 |
| cost_c_endpoint | 0.58 | 1.55 | 0.363 |
| cost_short_key | 0.41 | 0.41 | 0.999 |
| cost_c_short_key | 0.42 | 0.93 | 0.450 |

### Dictionary lookups and classification

The [six fixtures](../../crates/kasumi-query/src/group_counts/makoto/query_bench.rs)
reuse a 4,096-document collection with four region values. The lookup
rows measure one membership test against a posting containing 1,024
documents. Each batch cycles through 1,024 independently owned probe
keys with 25% hits. A classification operation returns all four counts
for the entire candidate set, including the case where the planner would
prefer ordered intersections. These rows use the same thread-local
selector as complete queries. The median paired ratios across the six
key shapes were 0.995–1.067 for lookups and 0.976–1.005
for classification.

- `short` uses eight-byte IDs and `tiny` four-byte IDs.
- `suffix` has a shared UTF-8 prefix and an eight-byte suffix. `prefix`
  shares initial bytes but needs a longer comparison.
- `mixed_id` has ten-byte endpoints and interior keys of different
  widths. `unshared` uses long keys differing near the beginning.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cost_lookup_ids_short | 58.15 | 56.90 | 1.067 |
| cost_classify_ids_short | 28,125.00 | 24,838.50 | 1.002 |
| cost_lookup_ids_tiny | 92.36 | 92.67 | 0.996 |
| cost_classify_ids_tiny | 22,697.88 | 22,838.62 | 1.004 |
| cost_lookup_ids_suffix | 101.61 | 101.49 | 0.995 |
| cost_classify_ids_suffix | 19,932.38 | 19,578.12 | 0.998 |
| cost_lookup_ids_prefix | 89.41 | 88.60 | 1.007 |
| cost_classify_ids_prefix | 15,145.88 | 15,192.62 | 0.997 |
| cost_lookup_ids_mixed_id | 68.65 | 66.34 | 1.008 |
| cost_classify_ids_mixed_id | 30,364.62 | 30,619.88 | 0.976 |
| cost_lookup_ids_unshared | 99.70 | 99.72 | 0.996 |
| cost_classify_ids_unshared | 39,203.12 | 39,046.88 | 1.005 |

### Grouped-count plans in complete queries

The 13 indexed requests filter 4,096 orders. All must match a forced
document walk. The tests also check the selected plan, known counts,
stable ties across missing, null and string values, cancellation and
workspace release.

- `sparse` and `dense` select 160 and 1,536 candidates across 16 regions
  and use ordered intersections and packed membership respectively.
- `documents` reads 16 matches for 64 regions. `hash` builds a hash set
  for 512 matches and 64 regions. `denied` refuses that reservation and
  falls back to reading documents. Separate checks exercise the exact
  required capacity and one byte less.
- `classify` uses the short IDs. It and `prefix` each select 160 matches.
  The other four shapes select 256. At that size, admission depends on
  the endpoints. The `unshared` case uses ordered intersections.
- `in_suffix` and `in_unshared` repeat a filter operand in an `IN`
  request. The two distinct postings contribute 256 and 30 candidates.
  Only the shared-prefix case qualifies for the discount. The top three
  counts must be 94, 64 and 64 in both cases.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cost_query_sparse | 77,401.12 | 76,989.62 | 1.002 |
| cost_query_dense | 63,859.38 | 64,838.62 | 0.983 |
| cost_query_documents | 10,140.50 | 10,146.00 | 0.999 |
| cost_query_classify | 12,791.62 | 12,432.25 | 1.047 |
| cost_query_hash | 94,463.50 | 95,041.62 | 0.996 |
| cost_query_denied | 140,770.75 | 140,083.38 | 1.000 |
| cost_query_tiny | 26,578.12 | 27,161.50 | 0.982 |
| cost_query_in_suffix | 27,213.50 | 26,427.12 | 0.989 |
| cost_query_suffix | 24,052.12 | 24,218.75 | 1.009 |
| cost_query_prefix | 18,015.62 | 18,760.50 | 0.995 |
| cost_query_mixed_id | 33,510.38 | 33,333.38 | 0.991 |
| cost_query_in_unshared | 38,729.12 | 38,619.88 | 1.001 |
| cost_query_unshared | 16,744.75 | 14,317.75 | 1.002 |

## Ordered grouped counts

The [component tests](../../crates/kasumi-query/src/group_counts/makoto/ordering.rs)
exercise eight decisions on 2,048 inputs each. Four apply to borrowed
string dictionaries and four to ranked results from posting lengths
and intersections. The [contracts](../../crates/kasumi-query/makoto/cost/src/cost.spec.mkt)
specify the decisions on the supplied inputs.

- `bins` applies the 64-entry cap, the eight-row minimum and the
  discounted threshold for ranked pages. `record` decides whether a
  hit needs immediate admission. `pending` counts the remaining hits
  to add to a previously admitted group, including zero after sampling.
- `rankable` checks that pruning cannot hide a group-budget error.
  `count_key` transforms a count for the heap. `priority` also orders
  equal counts by dictionary ordinal. Both sort directions are tested.
- `frontier` chooses whether to count, skip a posting or stop the scan
  once the heap is full. `prefix` chooses whether to take a uniform
  page directly, look for extreme counts near the front or scan.
- `select_unique` and `select_ties` run the same Rust partial selection
  on 64 ordinals with either 64 distinct counts or three distinct
  counts. Both implementations build the priority for each comparison.
  There are 128 inputs with limits from 1 to 63. A separate full sort
  checks the selected set for each input.

The isolated `record` ratio of 1.241 is sensitive to the calling code.
When compiled together with the same signature outside the harness, the
inline Makoto and Rust versions of `record` shared one ARM64 function body.
The two versions of `pending` also shared a body. These timings measure
batched throughput including inlining and loop layout.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cost_bins | 1.07 | 0.85 | 1.259 |
| cost_c_bins | 1.06 | 1.57 | 0.682 |
| cost_record | 0.76 | 0.58 | 1.241 |
| cost_c_record | 0.74 | 1.55 | 0.476 |
| cost_pending | 0.80 | 0.80 | 1.000 |
| cost_c_pending | 0.80 | 1.24 | 0.647 |
| cost_count_key | 0.42 | 0.42 | 1.000 |
| cost_c_count_key | 0.43 | 1.26 | 0.349 |
| cost_priority | 0.74 | 0.75 | 1.000 |
| cost_c_priority | 0.75 | 1.55 | 0.484 |
| cost_frontier | 1.12 | 0.87 | 1.304 |
| cost_c_frontier | 1.12 | 1.76 | 0.644 |
| cost_rankable | 0.51 | 0.51 | 1.000 |
| cost_c_rankable | 0.50 | 1.54 | 0.327 |
| cost_prefix | 0.98 | 0.99 | 0.999 |
| cost_c_prefix | 0.97 | 3.42 | 0.285 |
| cost_select_unique | 206.42 | 209.63 | 0.998 |
| cost_select_ties | 194.54 | 193.48 | 0.994 |

### Ordered runs

The [run fixture](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages.rs)
filters 4,096 resident orders by a numeric range. The usual page has
256 matches from 32 postings. With mixed keys the first eight seeds
yield no run of consecutive matches, so the host resumes in ID order. The
harness checks the path taken, compares full responses and errors with
a forced document walk and times four requests per batch.

- `keys` and `reverse` return all 32 groups in opposite orders.
  Missing and null keys each occur eight times.
- `top` and `bottom` keep five of six tied winners. The top groups have
  nine matches and use ascending ties. The bottom groups have seven
  matches and use descending ties.
- `short` selects 16 documents, leaving too few after sampling to use
  string bins. In `clustered` each posting has just one group, so
  adjacent matches can be counted from the posting.
- `exact` and `exhausted` ask for the top five with group budgets of
  32 and 31. Both disable pruning. The latter times the expected error.
  Result-byte exhaustion and cancellation are separate untimed checks.
- `unknown` changes 12 unsampled document values to `東京` after
  indexing to exercise the fallback for a missing dictionary entry.
  The range filter is unchanged. This synthetic consistency check
  makes the new group the winner.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cost_query_runs_keys | 98,385.50 | 98,708.38 | 1.000 |
| cost_query_runs_reverse | 96,375.00 | 96,213.62 | 1.000 |
| cost_query_runs_top | 83,041.75 | 82,838.50 | 1.001 |
| cost_query_runs_bottom | 82,692.75 | 82,599.00 | 1.000 |
| cost_query_runs_short | 10,734.38 | 11,849.00 | 1.000 |
| cost_query_runs_clustered | 32,270.75 | 32,234.38 | 0.999 |
| cost_query_runs_exact | 91,286.50 | 91,208.25 | 0.999 |
| cost_query_runs_exhausted | 35,776.00 | 35,718.75 | 1.001 |
| cost_query_runs_unknown | 85,171.88 | 85,119.75 | 1.000 |

### Ranked posting pages

The [posting fixture](../../crates/kasumi-query/src/group_counts/makoto/heap_pages.rs)
also contains 4,096 orders. The test checks every full-heap decision
against an expected trace before timing. Each result must agree with
both a document walk and explicit expected winners.

- `high` and `low` select 512 orders from a dictionary of 64 regions.
  The descending page skips a posting tied at the cutoff, counts two
  more postings and stops when only 32 candidates remain unaccounted
  for. The ascending page stops at three counts of one in reverse tie
  order. `scan` caps groups at 37, exactly the number of nonempty
  groups. This forces the host to count every posting. A cap of 36
  is checked separately for failure.
- `uniform`, `hit` and `miss` request the first two ranked groups
  from all 128 numeric keys. Uniform counts require no probes. Moving
  two rows changes four counts. The descending query finds both
  maxima in three probes. The ascending query exhausts its four probes
  and scans for the smallest counts. A separate cancellation check
  enforces each probe bound.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cost_query_heap_high | 25,411.38 | 25,359.50 | 1.000 |
| cost_query_heap_low | 14,453.25 | 13,916.75 | 1.003 |
| cost_query_heap_scan | 100,302.12 | 99,234.25 | 1.004 |
| cost_query_heap_uniform | 2,479.25 | 2,489.50 | 0.998 |
| cost_query_heap_hit | 2,416.75 | 2,406.25 | 0.998 |
| cost_query_heap_miss | 3,281.25 | 3,281.25 | 1.000 |

## Packed membership

The [packed library](../../crates/kasumi-query/makoto/packed/README.md)
turns the last eight bytes of a resident ID into a bit address. Each
[scalar benchmark](../../crates/kasumi-query/src/group_counts/packed/makoto/kernels.rs)
uses 4,096 deterministic inputs, repeated 32 times per batch. Inline
and C measurements have their own paired Rust samples.

- `compact` combines the low four bits of each byte. `high` keeps the
  remaining bits for checking whether two suffixes have the same shape.
- `words` sizes an inclusive range. The inputs include reversed ranges,
  sparse candidates and the 1 MiB boundary. `layout` also checks the
  shape, compacts both endpoints and writes the addressing parameters
  on success. One in seven inputs changes the high bits of one endpoint.
- `offset` checks the shape and subtracts the first compact value modulo
  2³². One in five inputs has the wrong shape. `mask`, `mark` and
  `member` select, set and test a bit in one 64-bit word.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| packed_compact | 0.63 | 0.64 | 1.000 |
| packed_c_compact | 0.73 | 0.92 | 0.788 |
| packed_high | 0.41 | 0.41 | 1.000 |
| packed_c_high | 0.41 | 0.92 | 0.447 |
| packed_words | 0.97 | 0.60 | 1.619 |
| packed_c_words | 0.97 | 0.93 | 1.039 |
| packed_layout | 1.43 | 1.48 | 0.965 |
| packed_c_layout | 1.43 | 3.52 | 0.404 |
| packed_offset | 0.74 | 0.74 | 1.000 |
| packed_c_offset | 0.80 | 1.86 | 0.433 |
| packed_mask | 0.44 | 0.43 | 1.000 |
| packed_c_mask | 0.47 | 0.92 | 0.502 |
| packed_mark | 0.40 | 0.40 | 1.000 |
| packed_c_mark | 0.58 | 1.25 | 0.447 |
| packed_member | 0.40 | 0.40 | 1.000 |
| packed_c_member | 0.43 | 1.61 | 0.265 |

In seven runs the paired ratios for `words` were 1.155–1.623
and for `layout` they were 0.959–0.970. The builder computes the
layout once per set. Kasumi uses the inline exports on this path.

### Building and probing sets

The [set fixtures](../../crates/kasumi-query/src/group_counts/packed/bench.rs)
check the exact vector of words and every resident probe against the
original candidate set. Timed builds include workspace admission, iterator
setup, cancellation checks, filling, destruction and release. The lookup
rows use a prebuilt table and select each implementation at compile time.

- `dense` and `mixed` build 32 words for 1,024 candidates. Each lookup
  batch repeats 2,048 permuted, independently owned probes eight times,
  with half hits. The mixed prefix ends inside `é`. Some misses have
  the same low digits as a member or extend a member by one byte.
- `width` and `high` add an incompatible interior ID, forcing cleanup
  during construction. `denied` lacks one byte of workspace. `sparse`
  would need 1,026 words for 1,025 candidates.
- `mib` builds the largest allowed table with 131,073 IDs in 131,072
  words. `over_mib` moves the final ID one position higher. This exceeds
  the byte limit while still satisfying the density limit.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| packed_build_dense | 6,229.12 | 6,164.06 | 1.000 |
| packed_contains_dense | 1.62 | 1.62 | 1.001 |
| packed_build_denied | 57.15 | 56.54 | 1.010 |
| packed_build_sparse | 21.44 | 21.44 | 1.001 |
| packed_build_mixed | 6,231.81 | 6,239.56 | 1.001 |
| packed_contains_mixed | 1.39 | 1.39 | 0.998 |
| packed_build_width | 5,484.38 | 5,484.38 | 1.000 |
| packed_build_high | 6,088.50 | 6,112.00 | 0.999 |
| packed_build_mib | 831,604.00 | 863,667.00 | 0.997 |
| packed_build_over_mib | 28.42 | 27.98 | 1.002 |

For the three successful builds, the median paired ratios were
1.000 for dense IDs, 1.001 for mixed IDs and 0.997 at the size limit.
Individual process times varied with host load.

### Grouped queries using packed membership

The [six queries](../../crates/kasumi-query/src/group_counts/makoto/packed_queries.rs)
select 3,072 of 4,096 orders, grouped into 16 equal counts of 192.
Each batch runs four requests for the first three groups by descending
count. The fixture checks the page (missing, null and `g02`) against a
document walk and verifies the chosen plan and workspace accounting.

- `dense` builds a 194-word table. `aliases` adds two nonmembers
  with matching low digits or a matching suffix at a different width.
  Both queries use the packed table and test cancellation separately.
- `mixed_width` and `mixed_high` fail during construction. `sparse`
  declines the table before allocation and `denied` refuses the exact
  optional reservation. All four return to ordered intersections.

These rows switch the full `makoto-counts` implementation, including the
cost and ranking decisions. In the test binary each membership probe
also reads the selector. Use the standalone lookup rows above to isolate
membership from those costs.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| packed_query_dense | 63,968.75 | 64,411.38 | 0.994 |
| packed_query_denied | 415,864.50 | 431,541.62 | 0.998 |
| packed_query_aliases | 63,880.12 | 64,010.50 | 0.993 |
| packed_query_mixed_width | 431,177.12 | 425,656.25 | 1.000 |
| packed_query_mixed_high | 394,119.75 | 399,823.00 | 1.001 |
| packed_query_sparse | 383,286.50 | 388,177.25 | 1.000 |

The dense query's paired ratios were 0.987–0.999 across the seven
runs. The alias query's ratios were 0.990–0.995.

## Classifier ID comparisons

The [word library](../../crates/kasumi-query/makoto/words/README.md)
orders integers loaded from the ID in big-endian order. The
[checked source](../../crates/kasumi-query/makoto/words/src/words.mkt)
is the same for the inline and C rows. Tests check both against byte
order before timing. The [Lean check](../../verification/lean/Kasumi/ClassifierWords.lean)
proves why overlapping loads preserve ordering given the width and
shared-prefix conditions.

### Word operations

Each [scalar case](../../crates/kasumi-query/src/group_counts/classify/words/kernels.rs)
measures 131,072 comparisons or joins per batch.
`join` combines two 32-bit chunks.
`single` orders two unsigned 64-bit words with 25% ties. A two-word
comparison orders the first words, consulting the final words on a tie.
The first words always differ in `pair`, always match in `pair_tied`
and match in half the inputs of both shuffled cases. The usual batch
repeats 4,096 tuples 32 times. `pair_mixed32k` repeats 32,768 tuples
four times to reduce reuse of the same tie pattern. Both shuffles
are deterministic and run outside the timed region.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| word_join | 0.42 | 0.42 | 1.000 |
| word_c_join | 0.56 | 0.93 | 0.605 |
| word_single | 0.47 | 0.47 | 1.000 |
| word_c_single | 0.51 | 1.01 | 0.502 |
| word_pair | 0.93 | 0.81 | 1.148 |
| word_c_pair | 0.93 | 1.13 | 0.816 |
| word_pair_tied | 0.93 | 0.81 | 1.148 |
| word_c_pair_tied | 0.93 | 1.14 | 0.819 |
| word_pair_mixed | 0.93 | 0.81 | 1.149 |
| word_c_pair_mixed | 0.93 | 1.14 | 0.816 |
| word_pair_mixed32k | 0.94 | 0.83 | 1.137 |
| word_c_pair_mixed32k | 0.93 | 1.14 | 0.817 |

In a separate optimized ARM64 build of the [bindings](../../crates/kasumi-query/src/group_counts/classify/words.rs)
with scalar arguments, Rust emitted a shared function body for the two
versions of `join` and another for `single`. For `pair`, the inline Makoto
path selected the decisive words before comparing them. Rust compared
both pairs and selected the result. Neither used a conditional branch.
Inlining into the tree walk can change the instructions.

Across the seven full-suite runs, the shuffled ratios were
1.148–1.152 for the short pattern and 1.141–1.150 for the long pattern.
The [earlier compiler comparison](pair.md) measures the tradeoff
between predictable and shuffled ties.

### Prepared ID comparisons

The [key cases](../../crates/kasumi-query/src/group_counts/classify/key_bench.rs)
use 1,024 precomputed probes against independently owned posting keys,
repeated 64 times. Timings include the width check, loading the posting
key and any fallback to full string order. The probe's words are ready
before timing. The Rust reference retains its lazy final-word load.
The inline Makoto comparator receives the first words and an optional
pair of final words. When the key is exactly eight bytes, omitting
the final words saves a second load from the posting key.

- `tiny` covers widths 0–7. `fixed4` through `fixed7` specialize the
  overlapping four-byte reads for one width at a time.
- `short8` compares a single eight-byte window. `overlap` covers 9–15 bytes
  and `short16` uses two disjoint words. Cases include ties, multibyte
  characters, embedded zeros and single-byte differences at each position.
- `mismatch` adds one byte to the posting key, forcing a string comparison.
  The `suffix` and `prefix` cases start inside a UTF-8 character after
  a shared prefix. A tie on the `prefix` word still requires checking
  the rest of the ID.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| word_key_tiny | 1.51 | 1.50 | 1.008 |
| word_key_fixed4 | 1.18 | 1.19 | 0.994 |
| word_key_fixed5 | 1.28 | 1.29 | 0.994 |
| word_key_fixed6 | 1.38 | 1.39 | 0.995 |
| word_key_fixed7 | 1.30 | 1.31 | 0.996 |
| word_key_short8 | 1.65 | 1.55 | 1.068 |
| word_key_overlap | 1.78 | 1.78 | 0.994 |
| word_key_short16 | 1.71 | 1.72 | 0.997 |
| word_key_mismatch | 3.83 | 4.03 | 1.005 |
| word_key_suffix | 1.88 | 1.87 | 0.999 |
| word_key_prefix | 3.43 | 3.41 | 0.999 |

### Posting lookups, classification and complete queries

The [eight fixtures](../../crates/kasumi-query/src/group_counts/classify/word_queries.rs)
vary ID shape while keeping the same 4,096 orders. Each checks the
classifier route, matched counts, workspace release and the complete
response against a document walk.

- `lookup` searches a posting of 1,024 IDs using 1,024 prepared probes
  in permuted order with 25% hits. The chosen key type matches the
  classification path. Out-of-range widths use ordinary string lookup.
  The earlier [dictionary lookups](#dictionary-lookups-and-classification)
  measure the general posting helper, which includes key construction.
- `classify` constructs the probes and counts candidates across four
  postings. `query` includes filtering and returning all four groups.
  Most cases use 158 candidates (40 missing, 40 null, 39 `g02` and
  39 `g03`). The eight-byte case uses 62 (16, 16, 15 and 15).
  Each batch repeats the lookup sequence, classification or request four
  times. Classification and query timings switch the grouped-count
  implementation, including the applicable planning decisions. The
  comparison implementation is selected before the tree walk.

`tiny3` uses single three-byte characters. `fixed7` uses `東` and four
digits. `short8` adds one more digit. Keeping this case below 64 candidates
forces the short-key routine. With 64 or more candidates this exact width
already selects a single suffix word at offset zero.
`overlap9`, `overlap15` and `pair16` have 64 IDs per common
first word, so many probes must reach the final word. `mixed15` inserts
eight- and 17-byte IDs among 15-byte keys. `prefix_tie` skips eight
shared bytes and resolves equal next words by comparing the complete ID.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| word_lookup_tiny3 | 58.49 | 63.66 | 1.013 |
| word_lookup_fixed7 | 46.69 | 46.60 | 1.102 |
| word_lookup_short8 | 26.54 | 24.80 | 1.139 |
| word_lookup_overlap9 | 30.07 | 31.68 | 0.968 |
| word_lookup_overlap15 | 32.62 | 35.47 | 0.938 |
| word_lookup_pair16 | 30.82 | 31.85 | 0.984 |
| word_lookup_mixed15 | 46.57 | 49.06 | 0.973 |
| word_lookup_prefix_tie | 53.08 | 53.05 | 1.017 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| word_classify_tiny3 | 17,682.25 | 17,843.75 | 0.993 |
| word_classify_fixed7 | 10,536.50 | 10,609.38 | 1.009 |
| word_classify_short8 | 4,614.50 | 3,984.38 | 1.166 |
| word_classify_overlap9 | 12,963.50 | 12,489.50 | 1.017 |
| word_classify_overlap15 | 12,656.25 | 12,322.88 | 1.025 |
| word_classify_pair16 | 12,812.38 | 12,531.25 | 1.034 |
| word_classify_mixed15 | 16,416.62 | 16,672.00 | 0.938 |
| word_classify_prefix_tie | 21,156.25 | 21,151.00 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| word_query_tiny3 | 21,067.62 | 20,906.25 | 1.003 |
| word_query_fixed7 | 13,427.00 | 13,390.75 | 1.003 |
| word_query_short8 | 7,677.00 | 7,041.75 | 1.073 |
| word_query_overlap9 | 18,432.12 | 17,510.38 | 0.978 |
| word_query_overlap15 | 15,791.75 | 15,359.38 | 1.006 |
| word_query_pair16 | 36,953.12 | 39,755.25 | 0.947 |
| word_query_mixed15 | 23,078.12 | 21,364.62 | 0.995 |
| word_query_prefix_tie | 24,682.25 | 24,442.62 | 1.002 |

The eight-byte case had a ratio of 1.072 on individual prepared keys,
1.266 in tree searches, 1.103 in classification and 1.064 in complete queries.
The four queries exercising two-word keys had ratios of 1.041–1.058.
The [earlier comparison](window.md) isolates the optional final words
and the change to cursor lookahead.

## Classifier forward cursors

The [classifier](../../crates/kasumi-query/src/group_counts/classify.rs)
can count an initial run of IDs by walking a group posting in order.
The [Makoto package](../../crates/kasumi-query/makoto/cursor/README.md)
decides when to try a cursor, which posting lengths fit, how far to
advance for each candidate and when to merge two disjoint tails.
Rust verifies shared ID ownership, moves the iterators and handles
workspace and cancellation. The [Lean check](../../verification/lean/Kasumi/ClassifierCursor.lean)
covers the arithmetic, including saturation and the 32-step maximum.

### Cursor decisions

The [scalar cases](../../crates/kasumi-query/src/group_counts/classify/cursor/kernels.rs)
repeat 4,096 inputs 32 times per batch. The eligibility and pair tests
cross the threshold of 64 candidates per input. The posting test includes
the last admitted length, the next length and both sides of the 64-bit
multiplication limit. Lookahead uses admitted postings with average
spacing rounded up to 1–16. The new inline emitter uses the zero-based
quotient to look up twice the rounded spacing. The [matched comparison](window.md)
isolates the old and new implementations on the same inputs.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cursor_eligible | 1.12 | 1.12 | 1.001 |
| cursor_c_eligible | 0.42 | 0.93 | 0.458 |
| cursor_posting | 1.34 | 1.17 | 1.153 |
| cursor_c_posting | 0.57 | 0.93 | 0.620 |
| cursor_lookahead | 0.67 | 0.67 | 1.006 |
| cursor_c_lookahead | 0.67 | 1.24 | 0.540 |
| cursor_pair | 0.66 | 0.47 | 1.273 |
| cursor_c_pair | 0.62 | 0.93 | 0.658 |

### Individual and paired runs

The [run fixtures](../../crates/kasumi-query/src/group_counts/classify/cursor_runs.rs)
time complete classifier calls with eight-byte IDs. Even and odd IDs
occupy different postings. Before timing, both implementations must
agree on counts, consumed prefixes, untouched tails and workspace use.
Tests also cancel the active runs and check cleanup.

- With 512 IDs per posting, 63 candidates bypass the cursor and 64
  candidates from the same posting can all be consumed. For 128 candidates,
  the clustered case consumes all 128, the interleaved case consumes one
  and independently allocated equal IDs or a denied cursor consume none.
- With 64 candidates and 1,024 IDs per posting, the second candidate
  is 32 or 33 positions after the first. The cursor consumes all 64
  or just the first, respectively. `dense_limit` has 1,025 IDs per
  posting and bypasses the cursor.
- Active pairs use 128 IDs per side. The clustered and interleaved cases
  consume 64 and one per side before merging. `pair_limited` admits
  the second input iterator but refuses a forward cursor. `pair_short`
  uses 63 and 64 inputs, and `pair_denied` refuses the second iterator.
  These two early exits run 4,096 times per batch. Other cases run 16 times.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cursor_run_short63 | 2,101.56 | 1,846.38 | 1.113 |
| cursor_run_threshold64 | 1,817.72 | 1,838.53 | 0.990 |
| cursor_run_clustered | 3,162.75 | 3,186.22 | 0.996 |
| cursor_run_independent | 3,197.88 | 3,178.38 | 1.020 |
| cursor_run_interleaved | 3,401.06 | 3,403.62 | 1.008 |
| cursor_run_lookahead32 | 1,067.69 | 1,078.12 | 0.989 |
| cursor_run_gap33 | 1,955.75 | 1,933.59 | 1.007 |
| cursor_run_dense_limit | 1,627.59 | 1,619.78 | 1.000 |
| cursor_run_denied | 3,417.97 | 3,230.44 | 1.009 |
| cursor_run_pair_short | 12.69 | 12.47 | 1.001 |
| cursor_run_pair_clustered | 6,257.81 | 6,031.25 | 1.002 |
| cursor_run_pair_interleaved | 10,432.31 | 10,182.31 | 1.023 |
| cursor_run_pair_denied | 69.91 | 69.75 | 1.000 |
| cursor_run_pair_limited | 10,256.50 | 9,884.09 | 0.963 |

### Complete cursor queries

The [query fixtures](../../crates/kasumi-query/src/group_counts/classify/cursor_queries.rs)
execute four requests per batch on 4,096 indexed orders with four
groups. Each response must match a document walk. Tests check the
classification plan, cancellation, workspace peak and reservation failures.

- Of 128 selected IDs, the first 32 are in one group for `clustered`.
  In `interleaved` the second ID changes group. `short` and `threshold`
  select 63 and 64 IDs. `independent` replaces the ID allocations and
  `denied` refuses the optional cursor.
- The three `pair` queries use an `IN` filter with a repeated operand.
  Two disjoint sets of 64 IDs each have an initial run of 32. With 63
  each the sets are classified separately. Refusing the second input
  iterator also forces separate classification.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cursor_query_clustered | 6,119.75 | 6,078.12 | 1.009 |
| cursor_query_interleaved | 10,578.12 | 10,364.50 | 1.027 |
| cursor_query_short | 5,187.50 | 5,010.38 | 1.040 |
| cursor_query_threshold | 5,088.50 | 5,010.50 | 1.004 |
| cursor_query_independent | 6,598.88 | 6,520.75 | 1.007 |
| cursor_query_denied | 6,395.88 | 6,411.38 | 1.003 |
| cursor_query_pair | 10,849.00 | 10,843.75 | 1.000 |
| cursor_query_pair_short | 7,192.62 | 6,755.12 | 1.060 |
| cursor_query_pair_denied | 6,474.00 | 6,401.12 | 1.009 |

These measurements include the other grouped-count decisions. Both
implementations enable the same cursor policy.

## Grouped-count cost cutoffs

The [cutoff package](../../crates/kasumi-query/makoto/cutoff/README.md)
chooses which `IN` filters can use direct classification, charges setup
for additional distinct inputs and stops an ordered cost walk on the
first strict excess. The [Lean proof](../../verification/lean/Kasumi/GroupCutoff.lean)
checks the budget formula and shows that stopping early gives the same
decision as summing every charge with saturation.

### Cutoff decisions

The [scalar cases](../../crates/kasumi-query/src/group_counts/cutoff/kernels.rs)
repeat 4,096 inputs 32 times. `eligible` crosses the half-collection
boundary with zero to eight distinct postings. `budget` includes every
combination of one to eight postings and dictionary entries. It varies
document and ordered costs around ties and the setup charge. `step`
returns a saturated sum and a stop flag, including exact and overflowing
sums at the largest unsigned word.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cutoff_eligible | 0.70 | 0.85 | 1.001 |
| cutoff_c_eligible | 0.51 | 1.54 | 0.328 |
| cutoff_budget | 0.82 | 0.83 | 0.990 |
| cutoff_c_budget | 0.82 | 1.32 | 0.623 |
| cutoff_step | 0.60 | 0.60 | 1.000 |
| cutoff_c_step | 0.59 | 1.63 | 0.365 |

The inline budget calculation had a ratio of 0.990. The
[Makoto function](../../crates/kasumi-query/makoto/cutoff/src/cutoff.mkt)
checks that both counts are in `1..=8`. The [Rust reference](../../crates/kasumi-query/src/group_counts/cutoff.rs)
assumes the planner has checked them. The [matched comparison](budget.md)
isolates the budget optimization. The planner computes the budget once
per decision. Only the accumulation step runs once per visited posting.

### Ordered posting walks

The [walk fixtures](../../crates/kasumi-query/src/group_counts/cutoff_runs.rs)
use 4,096 IDs across 64 groups. Tests check the exact number of visits
by allowing that many cancellation checks and then cancelling. They
also exercise refusal one byte below the iterator's workspace cost.

- `lower` and `upper` decide from the bounds without reserving an
  iterator. Each runs 4,096 times per batch. The inspected walks run
  128 times per batch.
- With 64 IDs per posting, 64 candidates reach the document budget
  of 2,880 after 22 visits. With 512 candidates, the hash budget of
  18,496 is reached after 32. Both walks stop on the next posting.
- A posting of 4,033 IDs and 63 singletons cost 1,273 in total. At a
  cutoff of 768, placing the large posting first or last requires one
  or 64 visits. With the large posting last, `below`, `equal` and `above`
  use cutoffs of 1,272, 1,273 and 1,274. Only the first declines.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cutoff_run_lower | 12.03 | 11.73 | 1.026 |
| cutoff_run_upper | 11.76 | 12.09 | 0.975 |
| cutoff_run_documents | 337.89 | 340.01 | 0.998 |
| cutoff_run_hash | 473.47 | 476.40 | 0.998 |
| cutoff_run_first | 61.85 | 62.34 | 0.995 |
| cutoff_run_last | 865.23 | 847.49 | 1.003 |
| cutoff_run_below | 873.04 | 852.38 | 1.000 |
| cutoff_run_equal | 830.41 | 826.17 | 0.999 |
| cutoff_run_above | 871.25 | 895.67 | 0.999 |

### Complete cutoff queries

The [query fixtures](../../crates/kasumi-query/src/group_counts/cutoff_queries.rs)
run four requests per batch on 4,096 indexed orders. Both paths must
match a document walk and independently computed counts, including
missing and null groups. Tests check cancellation and a candidate cap
equal to the number of matches and one below.

- `in_equal` selects 141 long IDs across six groups. The two-input
  budget equals the classifier cost of 4,941. `in_discount` selects
  409 short IDs across five groups and reaches 6,140 after the probe
  discount. Repeated and absent operands add no cost. Splitting the
  same IDs across three inputs adds a dictionary pass in `in_over`
  and `in_reject`. The remaining three cases cover one distinct
  posting and 2,048 or 2,049 matches.
- The joint table has 17 segments and the request selects 32 orders.
  Seven groups cost 1,287 and can use the counts immediately. Eight
  cost 1,448 and defer to the posting plan at a budget of 1,440.
- The two ordered trios vary posting lengths while keeping selected
  rows fixed. The competing cost is 2,880 for document reads with
  64 candidates in 16 groups and 18,504 for hashing with 514 candidates
  in 64 groups. Each exact walk costs one below, exactly the same as,
  or one above its competitor. Ordered work wins ties.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| cutoff_query_in_equal | 32,130.12 | 32,062.50 | 1.000 |
| cutoff_query_in_over | 37,791.75 | 37,406.12 | 0.999 |
| cutoff_query_in_discount | 50,791.75 | 51,333.38 | 1.007 |
| cutoff_query_in_reject | 77,130.25 | 76,911.38 | 0.991 |
| cutoff_query_in_single | 49,645.75 | 50,010.50 | 0.993 |
| cutoff_query_in_half | 170,770.75 | 171,046.88 | 0.999 |
| cutoff_query_in_broad | 174,567.75 | 174,505.25 | 1.000 |
| cutoff_query_joint_ready | 3,958.50 | 3,974.00 | 1.000 |
| cutoff_query_joint_deferred | 8,447.88 | 8,130.25 | 1.042 |
| cutoff_query_docs_below | 22,145.88 | 22,093.75 | 1.000 |
| cutoff_query_docs_equal | 24,536.38 | 24,536.38 | 1.000 |
| cutoff_query_docs_above | 32,265.62 | 32,281.25 | 0.999 |
| cutoff_query_hash_below | 131,432.38 | 131,020.88 | 1.001 |
| cutoff_query_hash_equal | 131,812.62 | 131,822.88 | 1.000 |
| cutoff_query_hash_above | 133,802.12 | 133,661.38 | 1.002 |

## Whole-collection count bounds

The [bounds package](../../crates/kasumi-query/makoto/bounds/README.md)
computes unordered equal pairs and bounds on the sizes of scalar
postings. Deleting a row updates the pair total but can leave the
recorded maximum too high. When the total is the least possible for
the row and group counts, each group must have either the floor or
the ceiling of the average size. The [Lean proof](../../verification/lean/Kasumi/GroupBounds.lean)
covers this property, the conservative fallback and the arithmetic
widths. These bounds let the collector stop early on certain pages.

### Pair counts and bounds

The [scalar benchmarks](../../crates/kasumi-query/src/structured/bounds/kernels.rs)
run 4,096 inputs 32 times per batch. The tests enumerate all 65,535
ordered positive partitions with one through 16 rows. They also check
large counts, including cases that differ only in the high word.

- `pairs` includes zero, small counts, multiples of 2³² and counts near
  the maximum 64-bit word. Both result words are consumed.
- `uniform` has equal postings and an exact peak. `stale` increases the
  peak estimate by eight and requires checking the pair count.
  `balanced` includes a nonzero remainder.
- `almost` moves a single row between two otherwise equal groups,
  adding exactly one pair. `skew` leaves one large posting and all
  other postings of size one.
- `wide` uses the greatest multiple of the group count that fits in
  64 bits, with the peak estimate set to the maximum word. `mixed`
  interleaves all six shapes in a deterministic order.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| bounds_pairs | 0.70 | 0.64 | 1.105 |
| bounds_c_pairs | 0.69 | 1.94 | 0.357 |
| bounds_uniform | 1.39 | 1.39 | 1.004 |
| bounds_c_uniform | 1.38 | 2.19 | 0.625 |
| bounds_stale | 2.26 | 2.14 | 1.059 |
| bounds_c_stale | 2.26 | 3.06 | 0.739 |
| bounds_balanced | 2.28 | 2.15 | 1.060 |
| bounds_c_balanced | 2.27 | 3.07 | 0.740 |
| bounds_almost | 2.27 | 2.12 | 1.073 |
| bounds_c_almost | 2.28 | 3.01 | 0.756 |
| bounds_skew | 2.28 | 2.12 | 1.074 |
| bounds_c_skew | 2.28 | 3.01 | 0.755 |
| bounds_wide | 2.31 | 2.18 | 1.057 |
| bounds_c_wide | 2.31 | 3.07 | 0.753 |
| bounds_mixed | 2.27 | 2.05 | 1.072 |
| bounds_c_mixed | 2.19 | 3.43 | 0.640 |

### Ranked page selection

The [collector benchmarks](../../crates/kasumi-query/src/group_counts/bounds_pages.rs)
run 64 times per batch. Each has 128 numeric groups. Before timing,
both paths must match a stable sort of every posting, perform the
expected number of probes and respect cancellation, workspace and
group limits. Timings include admission and construction of the
winner map. The full response is assembled in the next benchmark.

- `uniform` assigns 32 rows to each group. `stale_uniform` starts
  with eight more rows in the first group, deletes them and retains
  the old peak of 40. The collector takes four keys without probing.
- `balanced` gives one extra row to each of the first four groups.
  `stale_high` and `stale_low` leave a peak of 41 after deletion.
  Four winners can fit in the probe. `balanced_miss` sees the wrong
  end of the dictionary and `balanced_scan` needs five winners.
- `almost` moves one row from the last group to the first. Neither
  side can establish two winners from the first four keys.
- `skew` has four postings of 993 rows and 124 singletons. High and
  low requests find two winners after three and four probes. Three
  high winners require scanning beyond the probe.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| bounds_page_uniform_high | 710.94 | 708.01 | 0.999 |
| bounds_page_uniform_low | 775.39 | 766.92 | 0.999 |
| bounds_page_stale_uniform | 719.41 | 720.38 | 0.998 |
| bounds_page_balanced_high | 782.88 | 790.36 | 0.994 |
| bounds_page_balanced_low | 856.12 | 851.23 | 0.994 |
| bounds_page_balanced_miss | 1,499.02 | 1,545.24 | 0.971 |
| bounds_page_balanced_scan | 2,681.31 | 2,694.01 | 0.990 |
| bounds_page_stale_high | 776.37 | 783.20 | 0.994 |
| bounds_page_stale_low | 815.11 | 825.84 | 0.990 |
| bounds_page_almost_high | 2,223.31 | 2,269.86 | 0.980 |
| bounds_page_almost_low | 2,329.42 | 2,330.08 | 0.987 |
| bounds_page_skew_high | 488.28 | 499.02 | 0.982 |
| bounds_page_skew_low | 522.46 | 530.60 | 0.988 |
| bounds_page_skew_miss | 2,408.85 | 2,453.78 | 0.984 |

### Complete whole-collection queries

The [request benchmarks](../../crates/kasumi-query/src/group_counts/bounds_queries.rs)
use the same fixtures and run four times per batch. Tests verify one
call to the bounds calculation and check the exact interval. Both
paths must match a document walk and the expected winning keys and
counts. Reducing the group cap to 127 must reject a request before
pruning. Deletions and index maintenance happen outside the timed
region. Both pages and requests switch the full grouped-count path.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| bounds_query_uniform_high | 3,661.38 | 3,656.25 | 1.000 |
| bounds_query_uniform_low | 3,984.38 | 3,989.50 | 1.000 |
| bounds_query_stale_uniform | 3,692.75 | 3,687.50 | 1.000 |
| bounds_query_balanced_high | 3,974.00 | 3,948.00 | 1.000 |
| bounds_query_balanced_low | 4,010.50 | 4,041.75 | 1.000 |
| bounds_query_balanced_miss | 4,750.00 | 4,750.00 | 0.998 |
| bounds_query_balanced_scan | 6,239.50 | 6,270.75 | 0.997 |
| bounds_query_stale_high | 3,781.25 | 3,791.62 | 1.003 |
| bounds_query_stale_low | 4,354.25 | 4,380.12 | 1.001 |
| bounds_query_almost_high | 4,088.62 | 4,119.75 | 0.991 |
| bounds_query_almost_low | 3,177.12 | 3,182.38 | 1.000 |
| bounds_query_skew_high | 2,385.38 | 2,390.62 | 0.998 |
| bounds_query_skew_low | 2,473.88 | 2,463.62 | 1.000 |
| bounds_query_skew_miss | 4,932.38 | 4,958.38 | 0.990 |

## Winner counting and early stopping

The [winner package](../../crates/kasumi-query/makoto/winner/README.md)
counts postings that attain the best possible length. Once enough
have appeared, the collector can restrict ranking to the prefix
through the final winner. A later equal count loses on tie order.
The [Lean proof](../../verification/lean/Kasumi/GroupWinner.lean)
establishes the earliest such prefix and the exact failure condition
under valid metadata and successful iteration in tie order.

### One posting

The [step benchmarks](../../crates/kasumi-query/src/group_counts/winner/kernels.rs)
repeat 4,096 inputs 32 times per batch. Both the count and stop flag
are consumed. `miss` leaves the count unchanged, `hit` increments it
without stopping, and `stop` fills the page. The deterministic `mixed`
sequence has roughly half misses and a quarter of each kind of hit.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| winner_miss | 0.80 | 1.12 | 0.711 |
| winner_c_miss | 0.71 | 1.71 | 0.425 |
| winner_hit | 0.73 | 1.04 | 0.689 |
| winner_c_hit | 0.72 | 1.72 | 0.429 |
| winner_stop | 0.83 | 1.04 | 0.796 |
| winner_c_stop | 0.72 | 1.74 | 0.425 |
| winner_mixed | 0.73 | 1.04 | 0.682 |
| winner_c_mixed | 0.72 | 1.73 | 0.420 |

The original inline and C functions accept any count and limit.
They had ratios of 0.682–0.796 and 0.420–0.429, respectively. The
[active counter](counter.md) checks the limit once at construction.
The `winner_active_*` measurements use the same live counter on both
sides. The Rust reference reads its count and limit. The Makoto step
returns the count and an optional successor. Both paths expose the
updated count and the stop flag to the harness.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| winner_active_miss | 0.83 | 0.83 | 1.004 |
| winner_active_hit | 0.79 | 0.80 | 1.000 |
| winner_active_stop | 0.78 | 0.76 | 1.001 |
| winner_active_mixed | 0.73 | 0.73 | 1.001 |

The mixed active step had a median ratio of 1.001. Single-process
ratios varied from 0.998–1.010 in these seven runs. The tests compare all
2,080 live count and limit combinations through 64, including the
successor state, and check word extremes. Complete probes below
include counter construction on the Makoto path.

### Whole-prefix probes

The [probe benchmarks](../../crates/kasumi-query/src/group_counts/winner_runs.rs)
time [`CountRank::whole_prefix`](../../crates/kasumi-query/src/group_counts.rs)
including bounds, probe selection, dictionary iteration and cancellation
checks. They stop before building the page. A stable sort of the complete
dictionary supplies the reference prefix. Cancellation budgets check
the exact number of visits in each direction.

- With 128 groups, at most four keys are inspected. `uniform` takes the
  page directly and `scan` needs five winners. `first` and `repeat` stop
  at keys one and two. `last` finds the third winner at key four.
  The fourth is just outside the probe in `beyond`. The reverse cases
  seek the smallest counts from the opposite end.
- `none` finds no winner in four keys. In `stale` the recorded maximum
  of four is unattainable even though the probe sees actual maxima of
  three.
- With 2,080 groups, the raw allowance of 65 is capped at 64. The second
  and third winners are at positions 64 and 65 in either direction.
  `cap_gate` asks for 65 winners and skips the probe. `cap_all` fills
  the page with 64 consecutive winners.
- Each batch repeats a case 4,096 times for zero visits, 256 times
  for up to four visits and 128 times for the longest probes.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| winner_run_uniform | 39.15 | 38.82 | 1.009 |
| winner_run_scan | 15.80 | 15.49 | 1.019 |
| winner_run_first | 55.99 | 58.51 | 0.987 |
| winner_run_repeat | 62.01 | 62.42 | 0.972 |
| winner_run_last | 72.51 | 73.81 | 0.981 |
| winner_run_beyond | 72.75 | 74.79 | 0.980 |
| winner_run_reverse_last | 74.06 | 76.42 | 0.981 |
| winner_run_reverse_beyond | 74.22 | 75.68 | 0.989 |
| winner_run_none | 72.43 | 73.98 | 0.973 |
| winner_run_stale | 74.14 | 76.01 | 0.974 |
| winner_run_cap_last | 479.33 | 480.96 | 0.994 |
| winner_run_cap_beyond | 481.94 | 486.00 | 0.997 |
| winner_run_cap_reverse | 468.10 | 468.75 | 0.994 |
| winner_run_cap_reverse_miss | 469.73 | 595.54 | 0.994 |
| winner_run_cap_gate | 15.76 | 15.50 | 1.020 |
| winner_run_cap_all | 475.09 | 477.54 | 0.996 |

### Complete winner queries

The [eight queries](../../crates/kasumi-query/src/group_counts/winner_queries.rs)
rank 256 numeric groups over 4,096 indexed orders. Eight groups have 31
orders each and eight have one each. The rest have 16. For both high
and low counts the requested winner falls at position two, eight or
nine. Position eight is the last key in the probe. Reversing the tie
direction in `none` places every winner outside it.

Before timing, both paths must agree with exact expected keys, counts
and a document walk. They must also reject candidate and group budgets
one below the required sizes. Each batch executes four requests. As
with the probes, the selector switches the full grouped-count path.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| winner_query_high_early | 2,375.00 | 2,385.50 | 0.998 |
| winner_query_high_last | 3,885.50 | 3,885.50 | 1.000 |
| winner_query_high_beyond | 8,375.00 | 8,442.62 | 0.996 |
| winner_query_high_none | 6,270.75 | 6,333.38 | 0.991 |
| winner_query_low_early | 2,500.00 | 2,505.12 | 1.002 |
| winner_query_low_last | 4,171.88 | 4,182.38 | 0.998 |
| winner_query_low_beyond | 4,677.12 | 4,677.00 | 1.000 |
| winner_query_low_none | 3,802.00 | 3,786.38 | 1.000 |

## Lowest-count heap decisions

If the prefix is insufficient for a whole-collection page ordered by
ascending count, [`Fill::whole_lowest`](../../crates/kasumi-query/src/group_counts.rs)
seeds a max-heap with the first page in tie order. The root holds
the worst retained count. [Makoto](../../crates/kasumi-query/makoto/lowest/README.md)
checks the cutoff before Rust checks cancellation and reads the
next posting length. Only a strict improvement replaces the root.
The [Lean proof](../../verification/lean/Kasumi/GroupLowest.lean)
connects these decisions to page ranking under the heap and posting
invariants.

### Singleton cutoff and strict replacement

The [scalar benchmarks](../../crates/kasumi-query/src/group_counts/lowest/kernels.rs)
repeat 4,096 inputs 32 times per batch. The first three shapes exercise
a cutoff of one, larger values and a shuffled mix. Replacement cases
use counts one below, equal to or one above the cutoff. The mixed
case includes roughly a quarter smaller, a quarter tied and half
larger counts. Tests compare every combination of 261 values including
zero, all counts through 256 and four word boundaries.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| lowest_stop_one | 0.42 | 0.42 | 1.001 |
| lowest_c_stop_one | 0.42 | 0.93 | 0.458 |
| lowest_stop_continue | 0.42 | 0.42 | 1.000 |
| lowest_c_stop_continue | 0.54 | 0.92 | 0.582 |
| lowest_stop_mixed | 0.43 | 0.43 | 1.000 |
| lowest_c_stop_mixed | 0.55 | 0.93 | 0.599 |
| lowest_replace_smaller | 0.40 | 0.40 | 0.999 |
| lowest_c_replace_smaller | 0.45 | 0.94 | 0.485 |
| lowest_replace_tie | 0.40 | 0.40 | 1.001 |
| lowest_c_replace_tie | 0.49 | 0.93 | 0.504 |
| lowest_replace_larger | 0.40 | 0.40 | 1.000 |
| lowest_c_replace_larger | 0.66 | 0.93 | 0.663 |
| lowest_replace_mixed | 0.40 | 0.40 | 1.000 |
| lowest_c_replace_mixed | 0.42 | 0.93 | 0.435 |

### Lowest-count pages

The [collector benchmarks](../../crates/kasumi-query/src/group_counts/lowest_pages.rs)
time the entire heap walk, workspace checks and winner map construction
64 times per batch. Each page is checked against a stable full sort.
Tests also verify exact cancellation budgets, peak and retained memory
and rejection one byte below peak. The four shapes run in both tie
directions over 128 groups of 4,096 indexed orders.

- `ties` starts with four minima of 31. Later ties never replace them.
- `replace` decreases in pairs towards the middle. The four winners
  have count 16. The walk visits all 128 keys and replaces the root
  62 times.
- `early` asks for five groups. The first five postings are singletons,
  so the cutoff is already one after seeding.
- `late` asks for four singletons. Two are near the start and two
  near the end. The fourth appears at position 126.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| lowest_page_ties | 1,342.45 | 1,344.08 | 1.001 |
| lowest_page_ties_reverse | 1,377.28 | 1,380.53 | 1.000 |
| lowest_page_replace | 1,696.94 | 1,692.38 | 1.001 |
| lowest_page_replace_reverse | 1,712.23 | 1,701.18 | 1.005 |
| lowest_page_early | 682.62 | 685.88 | 0.999 |
| lowest_page_early_reverse | 735.35 | 730.15 | 1.002 |
| lowest_page_late | 1,367.84 | 1,364.58 | 1.002 |
| lowest_page_late_reverse | 1,377.27 | 1,373.05 | 1.002 |

The [matched predicate comparison](predicate.md) revisits the reverse
replacement case. In this full suite the seven paired ratios were
0.996–1.012 for the page and 0.996–1.004 for the complete
request. The page measurement includes the iterator, heap and group
admission.

### Complete lowest-count queries

The [request benchmarks](../../crates/kasumi-query/src/group_counts/lowest_queries.rs)
execute each page four times per batch, including planning, prefix
selection and final ranking. The five-winner page exceeds the four-key
probe allowance. The other cases miss after exactly four inspections.
Each test checks the whole-collection plan, tie direction and prefix
result. Both implementations must match a document walk and explicit
winning keys and counts. Both reject a group or candidate budget one
below the required amount.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| lowest_query_ties | 4,427.12 | 4,421.88 | 1.002 |
| lowest_query_ties_reverse | 4,677.25 | 4,687.50 | 1.000 |
| lowest_query_replace | 4,854.25 | 4,838.50 | 1.002 |
| lowest_query_replace_reverse | 4,994.88 | 5,000.00 | 0.998 |
| lowest_query_early | 4,255.25 | 4,270.75 | 1.000 |
| lowest_query_early_reverse | 10,822.88 | 10,828.12 | 0.999 |
| lowest_query_late | 4,520.75 | 4,520.75 | 1.000 |
| lowest_query_late_reverse | 4,604.25 | 4,598.88 | 1.000 |

## Heap admission and capacity growth

After the frontier permits a count, [`Fill::top_counts`](../../crates/kasumi-query/src/group_counts.rs)
asks [Makoto](../../crates/kasumi-query/makoto/admission/README.md)
whether to ignore the result, insert it or compare priorities.
A full heap replaces its root only for a strictly smaller priority.
The [Lean proof](../../verification/lean/Kasumi/GroupAdmission.lean)
covers growth and ranking for the counts reaching this point in tie
order. Rust owns the heap, iterator, workspace and cancellation checks.
Makoto also tracks remaining matches on this path.

### Admission and growth decisions

The [scalar benchmarks](../../crates/kasumi-query/src/group_counts/admission/kernels.rs)
repeat 4,096 inputs 32 times per batch. `zero` skips an empty group,
`insert` has space and `compare` is full. The mixed case is about half
full heaps and a quarter each of the other two cases.

The growth cases start at zero, double an existing capacity, clip to a
limit below twice the current capacity or exceed the 64-bit doubling
range. The last case checks arithmetic only. No large allocation takes
place. The mixed case interleaves the four shapes. Rust doubles with
saturation then clamps. Makoto checks against half the limit before
multiplying. Growth runs only when a new entry needs more space.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| admission_zero | 0.74 | 0.84 | 1.001 |
| admission_c_zero | 0.58 | 1.56 | 0.370 |
| admission_insert | 0.63 | 0.86 | 0.999 |
| admission_c_insert | 0.57 | 1.55 | 0.371 |
| admission_compare | 1.34 | 1.47 | 1.001 |
| admission_c_compare | 0.57 | 1.55 | 0.371 |
| admission_mixed | 0.57 | 0.57 | 1.000 |
| admission_c_mixed | 0.57 | 1.54 | 0.370 |
| admission_grow_first | 0.68 | 0.47 | 1.455 |
| admission_c_grow_first | 0.69 | 1.24 | 0.555 |
| admission_grow_double | 0.69 | 0.63 | 1.093 |
| admission_c_grow_double | 0.69 | 1.25 | 0.553 |
| admission_grow_clip | 0.69 | 0.65 | 1.072 |
| admission_c_grow_clip | 0.69 | 1.24 | 0.555 |
| admission_grow_wide | 0.95 | 0.65 | 1.478 |
| admission_c_grow_wide | 0.93 | 1.24 | 0.751 |
| admission_grow_mixed | 0.71 | 0.62 | 1.142 |
| admission_c_grow_mixed | 0.71 | 1.24 | 0.576 |

### Admission pages

The [direct collector](../../crates/kasumi-query/src/group_counts/admission_pages.rs)
uses precomputed counts for 128 numeric groups and repeats each page
64 times. The high-count cases visit keys in ascending order and the
low-count cases in reverse. A stable full sort supplies the expected
page. Tests check cancellation and deny workspace one byte below
the amount needed at each change of capacity, including the overlap
between old and new allocations.

- `sparse` admits only three groups for a limit of 13.
- `ties` retains the first five of 128 equal counts.
- `replace` presents successively better counts to a five-entry heap.
  Each direction makes 123 replacements.
- `growth` admits a page of 19 from 33 positive groups. Capacity grows
  through 1, 2, 4, 8, 16 and 19 slots.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| admission_page_high_sparse | 1,447.59 | 1,443.03 | 0.998 |
| admission_page_low_sparse | 1,438.16 | 1,443.36 | 0.997 |
| admission_page_high_ties | 3,310.22 | 3,323.57 | 1.000 |
| admission_page_low_ties | 3,344.73 | 3,390.30 | 0.988 |
| admission_page_high_replace | 4,335.60 | 4,348.63 | 0.997 |
| admission_page_low_replace | 4,238.28 | 4,276.37 | 0.989 |
| admission_page_high_growth | 4,900.07 | 4,900.39 | 1.001 |
| admission_page_low_growth | 5,769.53 | 5,804.69 | 0.994 |

### Complete admission queries

The [requests](../../crates/kasumi-query/src/group_counts/admission_queries.rs)
select 1,024 of 4,096 indexed orders across 64 groups. Each batch
executes four queries. Tests check the posting plan, growth sequence,
winning keys and counts against a stable sort and a document walk,
and the group and candidate budgets. Timing disables growth tracing.

- `ties` has 16 matches in every group. A page of 13 grows through 1,
  2, 4, 8 and 13 slots.
- `ramp` has two groups per count from 1 to 31, with two more at 16.
  Both count directions run with both tie orders. Starting at the
  weaker end produces 51 replacements. The other end produces none.
- `sparse` has five positive counts and grows to eight slots. Tests
  also check fallback when only five groups fit the group budget.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| admission_query_ties_high | 62,291.62 | 61,911.50 | 1.008 |
| admission_query_ties_low_reverse | 64,140.50 | 63,447.88 | 1.008 |
| admission_query_ramp_high | 63,843.75 | 63,302.12 | 1.007 |
| admission_query_ramp_low_reverse | 63,974.00 | 63,505.12 | 1.007 |
| admission_query_ramp_high_reverse | 57,718.75 | 57,234.38 | 1.007 |
| admission_query_ramp_low | 62,734.38 | 62,244.88 | 1.009 |
| admission_query_sparse_high | 56,432.38 | 55,979.25 | 1.009 |
| admission_query_sparse_low_reverse | 56,307.12 | 55,869.75 | 1.008 |

## Remaining matches and exhaustion

[`Fill::top_counts`](../../crates/kasumi-query/src/group_counts.rs)
starts with the number of candidates and subtracts only measured
intersections. The [Makoto implementation](../../crates/kasumi-query/makoto/remaining/README.md)
checks the bound after cancellation and before the heap frontier. A
skipped posting leaves it unchanged. A group that consumes the last
match still competes for a place on the page.

The [Lean proof](../../verification/lean/Kasumi/GroupRemaining.lean)
uses distinct visited keys, exact intersections and one scalar key per
candidate. Under these conditions the sum of all unseen counts cannot
exceed the bound. Both implementations reject a larger count as corruption.
The [control comparison](remaining.md) uses the former Rust subtraction
only on valid inputs.

### Exhaustion and subtraction

The [scalar tests](../../crates/kasumi-query/src/group_counts/remaining/kernels.rs)
check all pairs through 256 and selected 64-bit boundaries. Both generated
versions of subtraction must return the original bound on failure.
The benchmark repeats 4,096 inputs 32 times per batch. The Rust reference tests equality with
zero or calls `checked_sub`. The zero test uses zero, positive and mixed
inputs. Subtraction consumes zero, half, all or one more than the bound.
The mixed subtraction case interleaves the first three in proportions
of one quarter, one half and one quarter.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| remaining_empty_zero | 0.42 | 0.42 | 1.000 |
| remaining_c_empty_zero | 0.42 | 0.93 | 0.459 |
| remaining_empty_nonzero | 1.12 | 1.12 | 1.000 |
| remaining_c_empty_nonzero | 0.42 | 0.92 | 0.457 |
| remaining_empty_mixed | 1.12 | 1.12 | 1.000 |
| remaining_c_empty_mixed | 0.43 | 0.92 | 0.464 |
| remaining_consume_zero | 0.46 | 0.40 | 0.999 |
| remaining_c_consume_zero | 0.40 | 1.02 | 0.403 |
| remaining_consume_partial | 0.52 | 0.50 | 0.999 |
| remaining_c_consume_partial | 0.40 | 1.00 | 0.402 |
| remaining_consume_last | 0.50 | 0.53 | 0.999 |
| remaining_c_consume_last | 0.40 | 1.04 | 0.402 |
| remaining_consume_invalid | 0.40 | 0.40 | 1.001 |
| remaining_c_consume_invalid | 0.40 | 0.99 | 0.403 |
| remaining_consume_mixed | 0.40 | 0.40 | 0.999 |
| remaining_c_consume_mixed | 0.49 | 1.02 | 0.402 |

### Pages with remaining matches

The [collector](../../crates/kasumi-query/src/group_counts/remaining_pages.rs)
takes precomputed intersections over 128 groups. Each batch collects
64 pages. Tests compare against a full stable sort and check the exact
positions counted, including cancellation just before exhaustion and
before an invalid count. They also check cleanup after errors. Tracing
is disabled for timing.

- `dense` counts every posting. The last group consumes the final matches
  and replaces the root of the five-entry heap in both directions.
- `sparse` finds three nonempty groups in the first 32 postings. The
  33rd visit checks cancellation and exits without counting.
- `stop` exits with matches left on visit six. High counts stop at
  equality with the cutoff. Low counts already have five singletons.
- `skip` visits 122 singleton postings after filling a two-entry
  heap. One contains a match. In either tie direction a later count
  of 33 displaces a count of 32.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| remaining_page_high_dense | 3,467.45 | 3,458.66 | 1.002 |
| remaining_page_high_sparse | 906.91 | 908.86 | 1.001 |
| remaining_page_high_stop | 1,101.24 | 1,096.36 | 1.005 |
| remaining_page_low_dense | 3,480.15 | 3,524.73 | 0.988 |
| remaining_page_low_sparse | 920.25 | 916.02 | 1.005 |
| remaining_page_low_stop | 1,083.34 | 1,080.08 | 1.000 |
| remaining_page_high_skip | 2,258.14 | 2,281.91 | 0.987 |
| remaining_page_high_skip_reverse | 2,301.11 | 2,328.45 | 0.982 |

Across the seven runs the paired ratios for skipped postings were
0.985–0.989 in forward order and 0.981–0.988
in reverse order. Both pages count just four postings. These measurements
include the iterator, cancellation, heap and frontier checks. The
[earlier comparison](remaining.md) measured both pages with the
original Rust subtraction.

### Complete requests with remaining matches

The [request benchmarks](../../crates/kasumi-query/src/group_counts/remaining_queries.rs)
select 1,024 of 4,096 orders in a 64-group dictionary. They request
three groups and repeat each query four times per batch. Tests verify
packed membership, the exact sequence of frontier decisions, results
against a document walk and stable sort, and candidate and group budget
errors. Timing runs without frontier tracing.

- `early` exhausts all matches in five postings, including one with
  zero matches. Both count orders run in both tie directions.
- `dense` has 16 matches per group. High counts stop at the last
  posting on equality. The ascending scan processes it.
- `skip` has 272 remaining matches at a cutoff of 240. A posting of
  length 49 contains just one match. Subtracting its length would leave
  223 and hide the next winner with 271 matches. Both tie orders retain it.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| remaining_query_early_low | 22,453.12 | 22,635.50 | 0.991 |
| remaining_query_early_high | 22,375.00 | 22,609.38 | 0.992 |
| remaining_query_skip_high | 21,786.38 | 22,026.00 | 0.991 |
| remaining_query_early_low_reverse | 22,307.38 | 22,536.38 | 0.990 |
| remaining_query_early_high_reverse | 22,505.12 | 22,697.88 | 0.991 |
| remaining_query_skip_high_reverse | 21,911.50 | 22,109.38 | 0.988 |
| remaining_query_dense_high | 56,286.38 | 55,890.62 | 1.008 |
| remaining_query_dense_low_reverse | 57,104.12 | 56,651.00 | 1.008 |

## Count sort eligibility and tie direction

[`CountRank::from_order`](../../crates/kasumi-query/src/group_counts.rs)
keeps the existing [rankable](../../crates/kasumi-query/makoto/cost/README.md)
guard. With a limit below the number of possible groups and enough
budget for the overall group bound, the [new decisions](../../crates/kasumi-query/makoto/direction/README.md)
inspect the sort keys. A count must come first. Because every alias
counts the same rows, the first group key decides ties. If there is no
group key, ties follow ascending group order. The [Lean proof](../../verification/lean/Kasumi/GroupDirection.lean)
relates this choice to the complete lexicographic order.

### Individual sort keys

The [scalar benchmarks](../../crates/kasumi-query/src/group_counts/direction/kernels.rs)
use 4,096 pairs of kind and direction bytes repeated 32 times.
`lead` rejects an absent or group key and returns the direction of a
count. `tie` skips a count alias, accepts a group direction and defaults
to ascending at the end. The mixed inputs are about half count aliases,
one quarter group keys and one quarter end markers. Rust matches the
two bytes directly. Tests compare both generated forms on all 65,536
byte pairs for each decision.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| direction_lead_end | 0.56 | 0.56 | 1.001 |
| direction_c_lead_end | 0.65 | 0.95 | 0.633 |
| direction_tie_end | 0.62 | 0.62 | 1.000 |
| direction_c_tie_end | 0.62 | 1.25 | 0.502 |
| direction_lead_group | 0.56 | 0.56 | 1.000 |
| direction_c_lead_group | 0.56 | 0.92 | 0.605 |
| direction_tie_group | 0.47 | 0.47 | 1.001 |
| direction_c_tie_group | 0.47 | 1.66 | 0.286 |
| direction_lead_alias | 0.56 | 0.56 | 1.000 |
| direction_c_lead_alias | 0.58 | 0.95 | 0.613 |
| direction_tie_alias | 0.62 | 0.62 | 1.000 |
| direction_c_tie_alias | 0.61 | 1.23 | 0.500 |
| direction_lead_mixed | 0.55 | 0.55 | 1.001 |
| direction_c_lead_mixed | 0.56 | 0.95 | 0.609 |
| direction_tie_mixed | 0.81 | 0.81 | 1.000 |
| direction_c_tie_mixed | 0.81 | 1.85 | 0.441 |

Inline ratios were 1.000–1.001 for leading keys and 1.000–1.001 for tie
decisions. These measurements include the short loop around each
operation. A complete sort list uses the inline results inside an
iterator and can take a different amount of time per key.

### Resolved sort lists

The [Rust and Makoto paths](../../crates/kasumi-query/src/group_counts/direction.rs)
receive the same borrowed lists. Each batch walks 1,024 lists 32 times.
This comparison excludes JSON pointer resolution and the existing size
guard. Rust uses its original first-key match and searches the list for
the first group. Makoto consumes the first key once and starts the tie
search at the next key.

- `empty` and `group_first` decline count ranking.
- `default` has a descending count alone. `reverse` has an ascending
  count then a descending group.
- `aliases` alternates three counts and takes the ascending fallback.
- `conflict` has two counts and two opposing group directions. The
  ascending group key comes first.
- `long` uses 32 count keys and a final descending group key.
  `mixed` interleaves the seven lists, with the empty list twice as
  frequent as each of the other lists.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| direction_keys_empty | 0.49 | 0.51 | 0.968 |
| direction_keys_group_first | 0.58 | 0.58 | 1.000 |
| direction_keys_default | 1.24 | 0.93 | 1.328 |
| direction_keys_reverse | 1.37 | 1.01 | 1.340 |
| direction_keys_aliases | 2.46 | 2.16 | 1.143 |
| direction_keys_conflict | 2.16 | 1.20 | 1.797 |
| direction_keys_long | 14.25 | 11.06 | 1.289 |
| direction_keys_mixed | 3.31 | 2.87 | 1.165 |

The mixed list ratio was 1.165 with a range of
1.151–1.348 across the seven runs. For comparison,
the individual group-key tie decision measured 1.001
and the mixed tie decision 1.000. These scalar cases
return byte tags. The full walk consumes the tags immediately, and
the Makoto path skips retesting the leading key. The [matched
experiment](tie.md) isolates the inline emitter change.

### Page selection

For pages and requests the [test selector](../../crates/kasumi-query/src/paired_bench.rs)
provides two comparisons on the same fixtures. Ordinary rows switch
all grouped-count decisions to their Rust implementations. Rows marked
`direction_only` switch just the walk over resolved keys, keeping the
size guard, posting selection and heap decisions on the Makoto path.

The [page benchmarks](../../crates/kasumi-query/src/group_counts/direction_pages.rs)
repeat 64 collections per batch. Each collection starts with a resolved
order and 128 known counts repeating 0, 4, 8 and 12. Tests check the
retained group map and both aliases against a stable sort. The timed
region ends before final response ranking.

Five count-first orders keep five winners. A descending group alone
keeps the first five positive groups in reverse key order. A leading
group followed by a count leaves all 96 positive groups for final
sorting. A group budget of 96 also forces a scan because the overall
bound is 128. A budget of 95 must fail.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| direction_page_high_default | 3,296.22 | 3,298.83 | 1.001 |
| direction_page_low_alias | 3,327.48 | 3,353.84 | 0.991 |
| direction_page_high_alias_reverse | 3,444.01 | 3,426.44 | 1.006 |
| direction_page_high_conflict | 3,303.39 | 3,318.68 | 1.002 |
| direction_page_low_conflict_reverse | 3,567.05 | 3,586.27 | 0.994 |
| direction_page_group_first | 29,490.56 | 29,510.73 | 1.000 |
| direction_page_group_only | 729.17 | 730.79 | 0.998 |
| direction_page_budget | 29,520.51 | 29,517.25 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| direction_only_page_high_default | 3,293.62 | 3,288.09 | 1.001 |
| direction_only_page_low_alias | 3,339.84 | 3,332.68 | 1.001 |
| direction_only_page_high_alias_reverse | 3,453.77 | 3,453.78 | 1.000 |
| direction_only_page_high_conflict | 3,285.15 | 3,291.02 | 1.001 |
| direction_only_page_low_conflict_reverse | 3,524.75 | 3,525.72 | 0.999 |
| direction_only_page_group_first | 29,532.55 | 29,495.76 | 1.000 |
| direction_only_page_group_only | 728.52 | 732.42 | 1.000 |
| direction_only_page_budget | 29,689.78 | 29,677.73 | 1.000 |

### Complete sort requests

The [requests](../../crates/kasumi-query/src/group_counts/direction_queries.rs)
select 1,536 of 4,096 orders in 16 groups. Counts of 90, 94, 98 and
102 occur four times each. A limit of three cuts through a tie.
`default` omits a group sort, `aliases` reverses ties after a second
count, and `conflict` supplies both group directions. Each runs in
both count directions. A leading group and a limit covering all
16 groups exercise the scan paths.

The untimed checks compare explicit winning keys, counts and full
document-walk results. They verify the posting plan, every full-heap
decision and failure one below each budget. Each timed batch runs
four complete requests with tracing disabled.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| direction_query_default_high | 54,015.62 | 55,078.12 | 0.981 |
| direction_query_default_low | 56,619.75 | 57,609.25 | 0.982 |
| direction_query_aliases_high | 54,463.50 | 55,614.62 | 0.982 |
| direction_query_aliases_low | 57,161.38 | 58,177.12 | 0.982 |
| direction_query_conflict_high | 54,390.75 | 55,526.00 | 0.981 |
| direction_query_conflict_low | 57,229.12 | 58,177.12 | 0.982 |
| direction_query_group_first | 290,869.75 | 289,916.62 | 1.000 |
| direction_query_full_limit | 66,526.12 | 67,948.00 | 0.984 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| direction_only_query_default_high | 55,041.62 | 55,109.50 | 1.000 |
| direction_only_query_default_low | 58,364.50 | 58,260.38 | 1.000 |
| direction_only_query_aliases_high | 55,333.38 | 55,328.12 | 1.001 |
| direction_only_query_aliases_low | 57,932.38 | 58,114.50 | 1.000 |
| direction_only_query_conflict_high | 55,552.12 | 55,630.38 | 1.000 |
| direction_only_query_conflict_low | 58,156.38 | 58,067.75 | 1.000 |
| direction_only_query_group_first | 290,843.75 | 290,473.88 | 1.000 |
| direction_only_query_full_limit | 68,140.62 | 68,171.88 | 1.000 |

## Count request and posting eligibility

The [request decisions](../../crates/kasumi-query/makoto/request/README.md)
run before page collection. An unlimited request allows count planning
with any sort. A limited request needs a first field beginning with
`/values/`. The planner can accept empty or whole joint counts without
computing costs. For partial selections it compares ordered work with
the document budget. It considers classification only for count plans
covering at most half the collection. Deferral lets the ordinary planner
inspect actual posting IDs and workspace requirements.

### Scalar decisions and raw sort fields

The [scalar benchmarks](../../crates/kasumi-query/src/group_counts/request/kernels.rs)
use 4,096 inputs repeated 32 times. `ranks` takes a limit flag and a
prepared eight-byte word. `complete` checks for empty or whole selections.
`within` is the inclusive comparison used for both estimates. `selective`
checks the ranking flag and the half-collection cutoff, including odd sizes.
The inline `within` and `selective` entries return Booleans. The C
benchmarks include the external call and tag comparison.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| request_ranks_unlimited | 1.11 | 0.69 | 1.000 |
| request_ranks_group | 0.47 | 0.47 | 0.999 |
| request_ranks_value | 0.48 | 0.48 | 0.999 |
| request_ranks_mixed | 0.47 | 0.47 | 0.999 |
| request_complete_zero | 0.54 | 0.50 | 1.002 |
| request_complete_whole | 0.47 | 0.47 | 0.999 |
| request_complete_partial | 0.62 | 0.63 | 1.000 |
| request_complete_mixed | 1.16 | 1.02 | 0.999 |
| request_within_equal | 0.40 | 0.40 | 1.000 |
| request_within_over | 0.40 | 0.40 | 1.000 |
| request_within_mixed | 0.40 | 0.40 | 1.000 |
| request_selective_half | 0.92 | 0.82 | 0.999 |
| request_selective_over | 0.73 | 0.72 | 1.000 |
| request_selective_unranked | 0.47 | 0.47 | 0.999 |
| request_selective_mixed | 0.47 | 0.47 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| request_c_ranks_unlimited | 0.47 | 0.93 | 0.507 |
| request_c_ranks_group | 1.30 | 1.57 | 0.675 |
| request_c_ranks_value | 0.47 | 0.95 | 0.507 |
| request_c_ranks_mixed | 0.47 | 0.93 | 0.507 |
| request_c_complete_zero | 0.47 | 1.25 | 0.381 |
| request_c_complete_whole | 0.47 | 1.23 | 0.380 |
| request_c_complete_partial | 0.47 | 1.23 | 0.379 |
| request_c_complete_mixed | 0.47 | 1.23 | 0.379 |
| request_c_within_equal | 0.49 | 0.92 | 0.533 |
| request_c_within_over | 0.52 | 0.92 | 0.520 |
| request_c_within_mixed | 0.51 | 1.13 | 0.503 |
| request_c_selective_half | 1.00 | 0.93 | 0.953 |
| request_c_selective_over | 1.03 | 0.95 | 0.960 |
| request_c_selective_unranked | 0.82 | 0.93 | 0.887 |
| request_c_selective_mixed | 0.84 | 0.98 | 0.801 |

For the raw request [binding](../../crates/kasumi-query/src/group_counts/request.rs)
the batch traverses 256 requests 128 times. The Rust implementation
uses `starts_with`. The generated prefix helper compares the first eight
bytes with the big-endian constant. Missing or short fields fail.
`second` puts the count after a group key. An unlimited request skips
the callback that reads the field.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| request_keys_unlimited | 0.42 | 0.42 | 1.000 |
| request_keys_none | 0.65 | 0.65 | 1.000 |
| request_keys_short | 1.23 | 1.24 | 1.000 |
| request_keys_group | 3.07 | 1.56 | 1.973 |
| request_keys_value | 3.38 | 1.56 | 2.165 |
| request_keys_second | 3.08 | 1.56 | 1.970 |

The [guarded predicate comparison](guarded.md) measured the request
emitter against the previous byte exports. The [earlier comparison](binding.md)
tested an unconditional read and a manual return before the field read.

### Joint-count decisions

The [plan benchmarks](../../crates/kasumi-query/src/group_counts/request_plans.rs)
repeat `posting_only_counts` 65,536 times with real dictionaries and
synthetic match and collection sizes. Dictionary setup and collection
are outside the timed region. Rows marked `request_only` switch only
the four new decisions and the field projection. The other comparison
switches all grouped-count logic, including cost estimates and cutoffs.
Both paths enter a thread-local test selector on every decision. Its
cost matters here, especially for empty and whole selections that
return before either estimate. The scalar rows above omit that selector.

With eight values and 111 matches out of 4,099 documents, the ordered
estimate equals the 4,995-step budget. One more document defers the plan.
With 32 matches out of 4,096, the document budget is 1,440. Classification
costs 1,287 for seven values and 1,448 for eight. The nine-value case
has no classifier estimate. The saturated case drives both ordered and
document costs to the largest representable word.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| request_plan_empty | 8.03 | 10.86 | 0.743 |
| request_plan_whole | 8.03 | 10.85 | 0.743 |
| request_plan_ordered_equal | 13.92 | 16.99 | 0.832 |
| request_plan_ordered_over | 14.46 | 16.96 | 0.855 |
| request_plan_classify_ready | 21.33 | 23.43 | 0.909 |
| request_plan_classify_deferred | 21.41 | 23.48 | 0.908 |
| request_plan_count_first | 23.80 | 24.51 | 0.976 |
| request_plan_group_first | 16.82 | 17.97 | 0.932 |
| request_plan_unsupported | 20.88 | 22.08 | 0.941 |
| request_plan_saturated | 13.86 | 17.82 | 0.803 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| request_only_plan_empty | 10.23 | 10.83 | 0.943 |
| request_only_plan_whole | 10.26 | 10.88 | 0.944 |
| request_only_plan_ordered_equal | 16.17 | 16.81 | 0.964 |
| request_only_plan_ordered_over | 16.67 | 17.00 | 0.983 |
| request_only_plan_classify_ready | 23.49 | 23.82 | 0.998 |
| request_only_plan_classify_deferred | 23.67 | 23.62 | 1.001 |
| request_only_plan_count_first | 26.29 | 24.56 | 1.063 |
| request_only_plan_group_first | 18.87 | 17.94 | 1.053 |
| request_only_plan_unsupported | 23.30 | 22.11 | 1.057 |
| request_only_plan_saturated | 16.03 | 18.46 | 0.919 |

### Complete request queries

The [queries](../../crates/kasumi-query/src/group_counts/request_queries.rs)
each filter 4,096 orders. The first three select 32 rows across seven
values with no limit, a count-first limit or a group-first limit.
`joint_deferred` adds an eighth value, requiring the planner to inspect
the short IDs. `joint_ordered` selects 256 rows and qualifies directly.
The final three queries select 1,536 rows across 16 values without a
joint table. Unlimited and count-first queries use packed membership.
The group-first page uses ordered postings. All pages use a limit of three.

Each timed batch executes four complete requests. Untimed checks remove
the joint table and force a document walk for the reference. They check
the result, plan, group and candidate limits, cancellation and workspace
release. The [Lean proof](../../verification/lean/Kasumi/GroupRequest.lean)
takes cost estimates as inputs and assumes an available classification
estimate has one to eight values.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| request_query_joint_ready | 4,015.62 | 4,000.00 | 1.001 |
| request_query_joint_count | 2,630.12 | 2,645.75 | 0.999 |
| request_query_joint_group | 13,031.38 | 13,052.12 | 1.001 |
| request_query_joint_deferred | 9,328.12 | 8,666.75 | 1.036 |
| request_query_joint_ordered | 2,239.50 | 2,229.25 | 1.000 |
| request_query_selective_unlimited | 66,989.62 | 64,557.38 | 1.005 |
| request_query_selective_count | 54,380.25 | 53,604.25 | 1.005 |
| request_query_selective_group | 49,968.75 | 41,458.25 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| request_only_query_joint_ready | 4,062.50 | 4,130.25 | 1.001 |
| request_only_query_joint_count | 2,635.50 | 2,635.50 | 1.004 |
| request_only_query_joint_group | 14,406.38 | 14,203.12 | 1.001 |
| request_only_query_joint_deferred | 8,203.00 | 8,197.88 | 1.001 |
| request_only_query_joint_ordered | 2,270.75 | 2,270.75 | 1.000 |
| request_only_query_selective_unlimited | 62,901.12 | 62,656.38 | 1.000 |
| request_only_query_selective_count | 53,755.12 | 53,843.75 | 0.999 |
| request_only_query_selective_group | 41,942.62 | 41,458.38 | 1.000 |

Switching all grouped-count operations for the deferred joint query
gave a ratio of 1.036. Switching just the request code gave
1.001 for the same query. The full-path result also reflects
the classifier and downstream posting work.

## Direct IN classification

[`classify_in`](../../crates/kasumi-query/src/group_counts.rs) can add
counts from separate postings without materializing their union.
It checks the raw operand count, then the request rank, fields and
dictionary. Only then does it look up operands and deduplicate their
postings. The [two new checks](../../crates/kasumi-query/makoto/intake/README.md)
run before the existing [distinct-posting cutoff](../../crates/kasumi-query/makoto/cutoff/README.md).
Rejecting a direct plan leaves the ordinary planner free to use a
different posting strategy or read documents.

### Raw operands and dictionary eligibility

The [scalar tests](../../crates/kasumi-query/src/group_counts/intake/kernels.rs)
cover the limits of the two fixed arrays. They check every array flag
with both generated forms, plus all six scalar and array kinds in the
binding. Each benchmark traverses 4,096 inputs 32 times. The operand
count must be two through eight. The dictionary must have one through
eight entries, the filter must be scalar and there must be collection
IDs. Array postings can overlap. The C rows include the external call.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| intake_operands_one | 1.15 | 1.15 | 1.000 |
| intake_operands_two | 0.41 | 0.41 | 1.000 |
| intake_operands_eight | 0.41 | 0.41 | 0.999 |
| intake_operands_nine | 0.41 | 0.41 | 1.000 |
| intake_operands_mixed | 0.41 | 0.41 | 0.999 |
| intake_dictionary_zero | 0.62 | 0.62 | 1.000 |
| intake_dictionary_one | 0.62 | 0.62 | 1.000 |
| intake_dictionary_eight | 0.62 | 0.62 | 1.000 |
| intake_dictionary_nine | 0.62 | 0.62 | 0.999 |
| intake_dictionary_string_array | 0.43 | 0.43 | 1.000 |
| intake_dictionary_number_array | 0.43 | 0.43 | 1.000 |
| intake_dictionary_no_ids | 0.62 | 0.62 | 1.000 |
| intake_dictionary_mixed | 0.61 | 0.61 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| intake_c_operands_one | 0.41 | 0.95 | 0.444 |
| intake_c_operands_two | 0.41 | 0.92 | 0.444 |
| intake_c_operands_eight | 0.41 | 0.92 | 0.444 |
| intake_c_operands_nine | 0.41 | 0.92 | 0.444 |
| intake_c_operands_mixed | 0.41 | 0.92 | 0.444 |
| intake_c_dictionary_zero | 0.62 | 1.15 | 0.541 |
| intake_c_dictionary_one | 0.62 | 1.15 | 0.542 |
| intake_c_dictionary_eight | 0.68 | 1.21 | 0.543 |
| intake_c_dictionary_nine | 0.62 | 1.17 | 0.540 |
| intake_c_dictionary_string_array | 0.43 | 1.15 | 0.372 |
| intake_c_dictionary_number_array | 0.42 | 1.16 | 0.372 |
| intake_c_dictionary_no_ids | 0.62 | 1.17 | 0.543 |
| intake_c_dictionary_mixed | 0.71 | 1.16 | 0.609 |

The [guarded range comparison](range.md) measures the change from a
byte result to a Boolean check that tests the array flag first.
In this full suite the string and number array checks had ratios of
1.000 and 1.000. Mixed inputs measured
1.000. Switching only the eligibility gates for the same
array rejections in the direct classifier gave 1.000 and 1.000.

### Direct classifier calls

The [direct fixtures](../../crates/kasumi-query/src/group_counts/intake_plans.rs)
use 4,096 orders. The first 64 form eight consecutive segments of eight,
with one row per group per segment in the eight-value dictionary.
The accepted pair, eight-posting and repeated-operand cases return
16, 64 and 16 matches and repeat 16 times per batch. `single_posting`
looks up operands but finds only one distinct posting. It repeats
256 times. Early returns repeat 4,096 times. They include both array
kinds and a projected index with fields but no ID root.

The benchmark calls the direct classifier, including workspace setup.
Untimed checks distinguish rejection before lookup from cancellation
during classification and verify the candidate budget and live bytes.
Rows marked `intake_only` change only the two eligibility checks. Other rows
switch every grouped-count operation. Both include the scoped test
selector. As with the request checks, this matters most on early returns.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| intake_plan_no_operands | 12.31 | 14.47 | 0.851 |
| intake_plan_one | 12.87 | 14.83 | 0.853 |
| intake_plan_pair | 2,175.78 | 2,061.22 | 1.063 |
| intake_plan_eight | 8,539.06 | 8,045.59 | 1.059 |
| intake_plan_nine | 12.37 | 14.56 | 0.852 |
| intake_plan_repeated | 2,278.69 | 2,184.88 | 1.042 |
| intake_plan_single_posting | 248.21 | 257.49 | 0.963 |
| intake_plan_group_first | 35.74 | 45.55 | 0.839 |
| intake_plan_nine_values | 43.65 | 50.47 | 0.865 |
| intake_plan_string_array | 43.97 | 50.66 | 0.866 |
| intake_plan_number_array | 37.64 | 44.45 | 0.847 |
| intake_plan_no_ids | 43.73 | 50.76 | 0.865 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| intake_only_plan_no_operands | 14.48 | 14.48 | 1.000 |
| intake_only_plan_one | 14.56 | 14.53 | 1.000 |
| intake_only_plan_pair | 2,045.59 | 2,052.09 | 1.000 |
| intake_only_plan_eight | 8,029.94 | 8,061.19 | 1.000 |
| intake_only_plan_nine | 14.49 | 14.49 | 1.000 |
| intake_only_plan_repeated | 2,209.66 | 2,190.12 | 1.001 |
| intake_only_plan_single_posting | 257.16 | 258.30 | 1.000 |
| intake_only_plan_group_first | 21.03 | 21.04 | 1.000 |
| intake_only_plan_nine_values | 50.28 | 50.25 | 1.000 |
| intake_only_plan_string_array | 51.01 | 50.98 | 1.000 |
| intake_only_plan_number_array | 44.68 | 44.65 | 1.000 |
| intake_only_plan_no_ids | 50.29 | 50.24 | 1.000 |

### Complete IN queries

The [query fixtures](../../crates/kasumi-query/src/group_counts/intake_queries.rs)
keep the same 64 matches among 4,096 documents without a joint table.
Two and eight operands qualify directly. Eight operands with duplicates
and misses can yield two distinct postings and still qualify. One
operand, nine operands or eight operands reaching only one posting
leave classification until after union. A ninth group value and a
group-first page of three use document reads.

The tests compare all responses with a forced document walk and
independently computed counts, including missing and null keys.
They check candidate and group limits, cancellation and workspace
release. Public queries reject IN on array fields during validation.
Each timed batch executes four complete queries.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| intake_query_one | 11,333.25 | 11,146.00 | 1.014 |
| intake_query_two | 13,171.88 | 12,421.88 | 1.056 |
| intake_query_eight | 8,901.00 | 8,843.75 | 1.004 |
| intake_query_nine | 15,515.50 | 15,427.00 | 1.007 |
| intake_query_duplicate_missing | 13,573.00 | 12,807.25 | 1.060 |
| intake_query_single_hit | 12,536.38 | 12,427.12 | 1.013 |
| intake_query_dictionary_nine | 29,781.25 | 29,791.62 | 1.001 |
| intake_query_group_first | 25,307.38 | 25,359.38 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| intake_only_query_one | 11,276.00 | 11,270.88 | 1.000 |
| intake_only_query_two | 12,302.12 | 12,312.50 | 1.000 |
| intake_only_query_eight | 8,781.25 | 8,781.25 | 0.999 |
| intake_only_query_nine | 15,531.25 | 15,458.38 | 1.000 |
| intake_only_query_duplicate_missing | 12,973.88 | 12,968.88 | 0.999 |
| intake_only_query_single_hit | 12,302.12 | 12,473.88 | 1.000 |
| intake_only_query_dictionary_nine | 29,937.50 | 29,807.25 | 1.000 |
| intake_only_query_group_first | 25,421.88 | 25,489.50 | 0.999 |

## Distinct posting and match counters

The [posting tally](../../crates/kasumi-query/makoto/tally/README.md)
runs once per new posting. The host checks cancellation and validates
each operand, skips misses, and checks posting identity before storing
a reference. It checks the candidate budget after the distinct count and
half-collection cutoff. Each benchmark checks results before timing.

### Individual counters and combined updates

The [scalar tests](../../crates/kasumi-query/src/group_counts/tally/kernels.rs)
use 4,096 inputs repeated 32 times. `advance` is total and leaves inputs
of eight or more unchanged. `accumulate` saturates the 64-bit match count.
The `limit` case reaches the maximum exactly and `overflow` exceeds it by
one. C measurements include the external call. `step` returns both
counters on valid slots only. Its Rust reference increments the distinct
count unconditionally, as the original loop did. The mixed step cycles
through all eight slot indices and includes overflowing sums.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tally_advance_first | 0.45 | 0.44 | 1.000 |
| tally_advance_last | 0.43 | 0.42 | 1.001 |
| tally_advance_full | 0.42 | 0.43 | 0.999 |
| tally_advance_mixed | 0.42 | 0.42 | 0.999 |
| tally_accumulate_empty | 0.40 | 0.40 | 1.001 |
| tally_accumulate_ordinary | 0.40 | 0.40 | 1.000 |
| tally_accumulate_limit | 0.42 | 0.40 | 1.000 |
| tally_accumulate_overflow | 0.40 | 0.40 | 0.999 |
| tally_accumulate_saturated | 0.40 | 0.40 | 1.000 |
| tally_accumulate_mixed | 0.40 | 0.40 | 1.000 |

The original `step` includes construction of a checked slot in the
timed Makoto call. In `prepared` both sides receive the same checked
inputs, built outside timing. The [slot comparison](slot.md) includes
a replay of the prior binary and alternating builds. In this full suite
the paired ratios were 0.996–1.244 with validation and 1.000–1.001
for the prepared update.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tally_step_first | 1.20 | 1.13 | 1.026 |
| tally_step_last | 0.94 | 0.56 | 1.027 |
| tally_step_overflow | 1.07 | 0.55 | 0.996 |
| tally_step_mixed | 0.92 | 0.55 | 1.244 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tally_prepared_first | 0.48 | 0.48 | 1.000 |
| tally_prepared_last | 0.72 | 0.67 | 1.000 |
| tally_prepared_overflow | 0.64 | 0.66 | 1.000 |
| tally_prepared_mixed | 0.54 | 0.47 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tally_c_advance_first | 0.68 | 1.12 | 0.556 |
| tally_c_advance_last | 0.42 | 0.92 | 0.457 |
| tally_c_advance_full | 0.43 | 0.93 | 0.458 |
| tally_c_advance_mixed | 0.42 | 0.92 | 0.457 |
| tally_c_accumulate_empty | 0.40 | 0.92 | 0.434 |
| tally_c_accumulate_ordinary | 0.65 | 0.93 | 0.650 |
| tally_c_accumulate_limit | 0.56 | 0.92 | 0.586 |
| tally_c_accumulate_overflow | 0.40 | 0.92 | 0.430 |
| tally_c_accumulate_saturated | 0.60 | 0.93 | 0.595 |
| tally_c_accumulate_mixed | 0.56 | 0.93 | 0.611 |

### Counting distinct postings in the classifier

The [classifier fixtures](../../crates/kasumi-query/src/group_counts/intake_plans.rs)
use six groups and eight postings of lengths 1, 2, 3, 4, 5, 7, 13 and
29 among 4,096 orders. `uneven`, `singleton`, `interleaved`, `capacity`
and `late_new` return 31, 3, 10, 64 and 36 matches. Each repeats 16
times per batch. `missing` and `repeated` defer, and `late_error`
gets a type error on operand eight before budget rejection. These
three repeat 256 times. The tests also cancel at every operand and
check that workspace usage returns to zero.

Rows with `tally_only` switch just the two counter updates. Other
rows switch the entire grouped-count path, including request and
dictionary decisions. Each timing includes the scoped test selector.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tally_plan_missing | 178.71 | 185.38 | 0.962 |
| tally_plan_repeated | 334.63 | 343.18 | 0.974 |
| tally_plan_uneven | 3,477.88 | 3,348.97 | 1.075 |
| tally_plan_singleton | 548.16 | 562.50 | 0.972 |
| tally_plan_interleaved | 2,049.47 | 2,028.66 | 1.013 |
| tally_plan_capacity | 8,069.00 | 7,467.44 | 1.068 |
| tally_plan_late_new | 4,454.41 | 4,152.34 | 1.069 |
| tally_plan_late_error | 595.87 | 622.23 | 0.959 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tally_only_plan_missing | 253.91 | 277.51 | 0.999 |
| tally_only_plan_repeated | 350.75 | 348.39 | 1.000 |
| tally_only_plan_uneven | 3,188.78 | 3,196.59 | 1.000 |
| tally_only_plan_singleton | 569.03 | 566.41 | 1.000 |
| tally_only_plan_interleaved | 2,010.41 | 2,014.34 | 1.000 |
| tally_only_plan_capacity | 7,398.44 | 7,393.22 | 1.001 |
| tally_only_plan_late_new | 4,121.09 | 4,113.28 | 1.000 |
| tally_only_plan_late_error | 618.73 | 620.28 | 1.000 |

### Complete posting tally queries

The [queries](../../crates/kasumi-query/src/group_counts/intake_queries.rs)
run four times per batch over 4,096 orders with no joint table.
The first two visit postings of lengths 7 and 89 in opposite orders.
Repeated and missing operands yield three hits of lengths 1, 6 and 57.
The two full-capacity cases visit eight postings of lengths 1 through 7
and 45 in opposite orders. Each qualifies for direct classification.
With a singleton, 63 more matches and eight groups, the planner defers
classification until after the union. Tests compare whole responses with
a document walk and check independently computed counts and budgets.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tally_query_pair_small_first | 14,729.25 | 14,489.75 | 1.014 |
| tally_query_pair_large_first | 14,838.50 | 14,619.88 | 1.010 |
| tally_query_duplicate_missing | 11,817.62 | 11,281.25 | 1.051 |
| tally_query_eight_skewed | 13,067.75 | 12,557.38 | 1.044 |
| tally_query_eight_reverse | 13,198.00 | 12,536.50 | 1.054 |
| tally_query_singleton_deferred | 12,088.50 | 11,828.12 | 1.011 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tally_only_query_pair_small_first | 14,687.50 | 14,593.75 | 1.000 |
| tally_only_query_pair_large_first | 14,442.62 | 14,447.88 | 1.000 |
| tally_only_query_duplicate_missing | 10,968.75 | 10,958.25 | 1.000 |
| tally_only_query_eight_skewed | 12,583.38 | 12,578.25 | 1.000 |
| tally_only_query_eight_reverse | 12,463.62 | 12,479.25 | 0.999 |
| tally_only_query_singleton_deferred | 11,875.00 | 11,916.62 | 1.000 |

## Partial histogram merges and singleton increments

The [histogram binding](../../crates/kasumi-query/makoto/histogram/README.md)
combines partial counts for distinct postings. A singleton contributes
to the first group containing its ID. Every bin is bounded by the
admitted total, at most half the collection. The binding uses the low
word of the [generated sum and carry](carry.md). The separate total
Rust and C exports retain saturation for arbitrary inputs. In these runs
the individual additions measured 0.999–1.001 and increments
0.999–1.001. The eight-bin merges gave 0.996–1.001 and indexed
increments 0.984–0.999.

### Individual additions and arrays

The [kernel tests](../../crates/kasumi-query/src/group_counts/histogram/kernels.rs)
use 4,096 scalar inputs repeated 32 times. `limit` reaches the half-collection
bound for a universe of size `usize::MAX`. The mixed inputs include
zeros, small counts and a count equal to 2³². The C tests time the external
call as well. Separate correctness tests compare the total and carry
results to a widened sum, including overflow.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| histogram_add_zero | 0.42 | 0.41 | 1.000 |
| histogram_add_ordinary | 0.43 | 0.42 | 1.001 |
| histogram_add_limit | 0.42 | 0.48 | 1.001 |
| histogram_add_mixed | 0.41 | 0.41 | 0.999 |
| histogram_increment_zero | 0.41 | 0.41 | 1.000 |
| histogram_increment_ordinary | 0.41 | 0.41 | 0.999 |
| histogram_increment_limit | 0.42 | 0.42 | 1.000 |
| histogram_increment_mixed | 0.41 | 0.41 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| histogram_c_add_zero | 0.42 | 0.94 | 0.447 |
| histogram_c_increment_zero | 0.52 | 0.92 | 0.566 |
| histogram_c_add_ordinary | 0.41 | 0.92 | 0.443 |
| histogram_c_increment_ordinary | 0.75 | 0.97 | 0.711 |
| histogram_c_add_limit | 0.70 | 0.93 | 0.755 |
| histogram_c_increment_limit | 0.41 | 0.92 | 0.449 |
| histogram_c_add_mixed | 0.54 | 0.92 | 0.588 |
| histogram_c_increment_mixed | 0.82 | 1.17 | 0.729 |

The array cases run 256 inputs 128 times and return all eight bins.
`sparse` starts with one occupied bin and adds to a different bin.
`skewed` adds to the same bin. `limit` reaches the bound exactly.
The singleton cases select a fixed or varying index. Both sides include
the same array copies and output handling.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| histogram_merge_empty | 2.64 | 2.62 | 1.001 |
| histogram_merge_sparse | 2.67 | 2.62 | 1.000 |
| histogram_merge_dense | 2.67 | 2.63 | 0.996 |
| histogram_merge_skewed | 2.67 | 2.64 | 1.001 |
| histogram_merge_limit | 2.62 | 2.63 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| histogram_singleton_first | 2.79 | 2.81 | 0.984 |
| histogram_singleton_last | 3.63 | 5.03 | 0.999 |
| histogram_singleton_mixed | 3.15 | 3.09 | 0.999 |

### Classifier calls with partial counts

The [classifier tests](../../crates/kasumi-query/src/group_counts/intake_plans.rs)
run 16 times per batch over 4,096 orders. They check every bin against a
row walk and exercise cancellation, candidate limits and workspace release.
Rows with `histogram_only` switch just the bin updates to Rust. The
other rows switch all grouped-count components together.

* `many` merges postings of lengths 5, 11 and 17. `singles` visits
  eight singleton postings. `mixed` interleaves three of each.
* `missing` removes one singleton ID from its group in a synthetic
  partial dictionary. Four candidates produce three contributions.
* `full` merges eight postings across eight groups. `skewed` sends
  2, 9 and 17 rows to the last group.
* `repeated` adds a duplicate and a miss to `mixed`. The `pair`
  control uses two 64-row postings and a second iterator. The
  two-cursor shortcut bypasses both histogram updates.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| histogram_plan_many | 3,614.59 | 3,403.66 | 1.062 |
| histogram_plan_singles | 1,751.28 | 1,805.97 | 0.978 |
| histogram_plan_mixed | 4,179.72 | 3,990.88 | 1.053 |
| histogram_plan_missing | 1,079.41 | 1,106.78 | 0.982 |
| histogram_plan_full | 8,494.78 | 8,069.03 | 1.053 |
| histogram_plan_skewed | 1,709.66 | 1,662.75 | 1.021 |
| histogram_plan_repeated | 4,367.22 | 4,195.34 | 1.047 |
| histogram_plan_pair | 10,848.94 | 10,757.81 | 1.008 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| histogram_only_plan_many | 3,404.94 | 3,402.34 | 1.000 |
| histogram_only_plan_singles | 1,782.56 | 1,789.03 | 1.000 |
| histogram_only_plan_mixed | 3,947.94 | 3,946.59 | 1.000 |
| histogram_only_plan_missing | 1,127.62 | 1,127.59 | 1.000 |
| histogram_only_plan_full | 8,121.09 | 8,114.56 | 1.000 |
| histogram_only_plan_skewed | 3,411.47 | 3,406.25 | 1.000 |
| histogram_only_plan_repeated | 4,123.69 | 4,136.72 | 1.000 |
| histogram_only_plan_pair | 10,794.28 | 10,799.47 | 1.000 |

### Complete queries with partial counts

The [query tests](../../crates/kasumi-query/src/group_counts/intake_queries.rs)
run four requests per batch over 4,096 orders. All use direct
classification with more than two distinct postings. Each response is
checked against a document walk and an independent count.

The first two requests use lengths 13, 23 and 35 or eight postings
of eight rows. The next two use lengths 1, 1, 13, 1, 24 and 1 in
opposite orders across seven groups. Eight singleton hits span four
groups. The skewed case returns 72 missing values, 19 nulls and
one row in each of six other groups.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| histogram_query_three_many | 14,906.25 | 14,083.38 | 1.048 |
| histogram_query_eight_many | 13,177.00 | 12,734.38 | 1.039 |
| histogram_query_mixed | 9,192.75 | 8,890.62 | 1.036 |
| histogram_query_mixed_reverse | 9,323.00 | 9,036.50 | 1.033 |
| histogram_query_singletons | 4,531.38 | 4,583.38 | 0.986 |
| histogram_query_skewed | 7,906.25 | 7,854.00 | 1.007 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| histogram_only_query_three_many | 12,697.88 | 12,682.38 | 1.001 |
| histogram_only_query_eight_many | 12,781.25 | 12,807.25 | 1.000 |
| histogram_only_query_mixed | 9,005.25 | 8,974.12 | 1.000 |
| histogram_only_query_mixed_reverse | 9,046.88 | 9,046.88 | 1.000 |
| histogram_only_query_singletons | 4,562.50 | 4,557.38 | 1.002 |
| histogram_only_query_skewed | 7,854.25 | 7,869.88 | 0.999 |

## Prefix and remaining candidate bins

In the [classifier](../../crates/kasumi-query/src/group_counts/classify.rs),
`count_prefix` adds a verified run to its posting's dictionary ordinal.
`count_remaining` increments a hit before swapping that posting to the
front. If the postings cover the resident collection, a candidate missing
from all earlier postings belongs to the last posting in the current
order. Without complete coverage an unsuccessful lookup leaves the bins
alone. The [proof](../../verification/lean/Kasumi/ClassifierBins.lean)
bounds each update using the number of candidates consumed.

### Isolated bin updates

The [update tests](../../crates/kasumi-query/src/group_counts/histogram/bins.rs)
use 256 inputs repeated 128 times. Both sides copy and return all eight
bins, including unchanged positions. Prefix cases add 0, 32 or 128
matches, reach the maximum word exactly or mix counts and ordinals.
Remaining-hit cases select the first, an interior or the last bin,
reach the maximum word or vary the index. An additional boundary test
combines two runs and a hit for every pair of ordinals.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| bins_prefix_empty | 2.90 | 2.86 | 0.996 |
| bins_prefix_partial | 2.81 | 2.80 | 1.000 |
| bins_prefix_full | 3.01 | 2.92 | 1.001 |
| bins_prefix_limit | 2.94 | 3.10 | 1.000 |
| bins_prefix_mixed | 2.90 | 2.85 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| bins_remaining_first | 6.37 | 6.38 | 0.998 |
| bins_remaining_ordinary | 2.39 | 2.40 | 1.001 |
| bins_remaining_last | 2.45 | 2.41 | 1.004 |
| bins_remaining_limit | 2.42 | 2.40 | 1.002 |
| bins_remaining_mixed | 3.12 | 3.12 | 1.003 |

### Direct classification

The [classifier fixtures](../../crates/kasumi-query/src/group_counts/classify/bin_plans.rs)
use 1,024 eight-byte IDs split into four alternating groups. Each batch
makes 16 calls on 128 candidates. `bins_only` switches just the prefix
addition or the remaining-hit increment. The other rows switch all
grouped-count components. Tests check the consumed prefix, untouched tail,
ordinal order, cancellation and workspace release.

* Refusing the extra cursor makes the prefix empty. The partial and full
  runs consume 32 and 128 candidates. A pair adds two 64-ID runs to the
  same bin.
* Separate allocations with matching bytes force ordinary lookup.
  Cases cover explicit probes, elimination using complete coverage,
  32 foreign misses, 64 missing candidates in a partition covering
  896 rows, and a merged pair of even and odd IDs.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| bins_plan_prefix_empty | 8,330.72 | 8,201.81 | 0.955 |
| bins_plan_prefix_partial | 5,358.09 | 5,300.75 | 1.009 |
| bins_plan_prefix_full | 1,816.41 | 1,820.31 | 0.996 |
| bins_plan_prefix_pair | 2,682.31 | 2,700.56 | 0.997 |
| bins_plan_remaining_explicit | 7,091.12 | 7,199.22 | 0.994 |
| bins_plan_remaining_residual | 6,591.19 | 6,587.25 | 1.004 |
| bins_plan_remaining_missing | 7,893.25 | 7,815.09 | 1.009 |
| bins_plan_remaining_incomplete | 8,372.41 | 8,355.47 | 1.004 |
| bins_plan_remaining_pair | 7,496.09 | 7,492.22 | 1.008 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| bins_only_plan_prefix_empty | 3,229.19 | 3,139.34 | 1.000 |
| bins_only_plan_prefix_partial | 5,286.47 | 5,291.69 | 1.000 |
| bins_only_plan_prefix_full | 1,752.56 | 1,747.41 | 1.000 |
| bins_only_plan_prefix_pair | 2,703.16 | 2,691.41 | 1.001 |
| bins_only_plan_remaining_explicit | 7,015.62 | 7,032.56 | 0.999 |
| bins_only_plan_remaining_residual | 6,376.28 | 6,377.59 | 1.000 |
| bins_only_plan_remaining_missing | 7,723.97 | 7,766.94 | 0.999 |
| bins_only_plan_remaining_incomplete | 8,445.31 | 8,428.41 | 1.000 |
| bins_only_plan_remaining_pair | 7,444.00 | 7,453.12 | 1.000 |

### Complete queries with cursor runs and tail hits

The [query fixtures](../../crates/kasumi-query/src/group_counts/intake_queries/bins.rs)
use 4,096 orders and six region values. Four requests per batch exercise
direct IN classification. Setup checks shared IDs, run lengths, cursor
workspace, the changing last ordinal, expected bins and whole responses
against a document walk.

The prefix queries use a 96-row posting and a singleton. Their cursors
consume 96 and 48 rows. The paired case consumes 32 rows from each
64-row posting. The two single-stream tail queries exercise 62 explicit
or residual hits plus a singleton. The last pair consumes two rows per
cursor and merges the other 124 IDs, each hitting the current last bin.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| bins_query_prefix_full | 3,604.25 | 3,645.75 | 0.997 |
| bins_query_prefix_partial | 6,822.88 | 6,833.38 | 1.024 |
| bins_query_prefix_pair | 12,520.75 | 12,447.88 | 1.008 |
| bins_query_remaining_explicit | 7,760.38 | 7,307.25 | 1.065 |
| bins_query_remaining_residual | 11,635.38 | 10,838.62 | 1.074 |
| bins_query_remaining_pair | 20,588.50 | 20,807.25 | 1.008 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| bins_only_query_prefix_full | 3,630.12 | 3,635.25 | 1.000 |
| bins_only_query_prefix_partial | 6,697.88 | 6,687.50 | 0.999 |
| bins_only_query_prefix_pair | 12,354.25 | 12,375.00 | 1.000 |
| bins_only_query_remaining_explicit | 7,270.75 | 7,270.75 | 1.000 |
| bins_only_query_remaining_residual | 10,786.38 | 10,796.88 | 1.000 |
| bins_only_query_remaining_pair | 20,854.12 | 20,744.75 | 0.999 |

## Residual lookup

The [binding](../../crates/kasumi-query/src/group_counts/classify/residual.rs)
checks the total length of disjoint scalar postings after the cursor
has left at least one candidate. If they cover a known, nonempty resident
collection exactly, it can infer the last posting from a miss in all
earlier postings. The [source contracts](../../crates/kasumi-query/makoto/residual/README.md)
also specify that an explicit hit takes priority. An overflow, incomplete
partition or absent resident bound requires all postings to be searched.

### Coverage and hit selection

The [operation fixtures](../../crates/kasumi-query/src/group_counts/classify/residual/kernels.rs)
use 4,096 samples repeated 32 times. The mixed inputs select from eight
cases in a deterministic order. Both sides return the complete result,
including absence on carry or a miss. Each fold receives eight lengths.
The complete partition has 87 IDs and the incomplete one lacks one ID.
An overflow on the second term would wrap to a plausible total of seven.
Unknown and empty collections skip iteration. The Makoto binding also
skips the length query for both. A [checked sum](eligibility.md) rejects
overflow before the probe limit calculation.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_add_empty | 0.43 | 0.43 | 1.000 |
| residual_add_ordinary | 0.43 | 0.43 | 1.000 |
| residual_add_limit | 0.46 | 0.43 | 1.000 |
| residual_add_overflow | 0.62 | 0.51 | 1.000 |
| residual_add_mixed | 0.43 | 0.43 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_limit_zero | 0.58 | 0.62 | 0.999 |
| residual_limit_equal | 0.58 | 0.58 | 0.999 |
| residual_limit_under | 0.58 | 0.58 | 1.001 |
| residual_limit_over | 0.58 | 0.58 | 1.001 |
| residual_limit_single | 0.98 | 1.28 | 1.001 |
| residual_limit_mixed | 0.62 | 0.57 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_fold_unknown | 0.93 | 0.87 | 1.071 |
| residual_fold_zero | 0.93 | 0.87 | 1.095 |
| residual_fold_complete | 4.93 | 4.94 | 1.000 |
| residual_fold_incomplete | 4.95 | 4.94 | 1.000 |
| residual_fold_overflow | 2.05 | 1.97 | 1.039 |
| residual_fold_mixed | 4.23 | 4.20 | 1.006 |

The scalar selector treats every nonzero flag as present. The native
entry works on optional positions. It returns a probe count when given
the number of groups as a fallback. After a miss it selects the current
final slot only if coverage was established.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_prefer_present | 1.35 | 1.52 | 1.000 |
| residual_prefer_missing | 1.20 | 1.25 | 0.999 |
| residual_prefer_mixed | 0.46 | 0.46 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_probes_all | 0.62 | 1.15 | 0.696 |
| residual_probes_last | 0.62 | 0.47 | 1.330 |
| residual_probes_mixed | 0.62 | 1.14 | 0.773 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_resolve_explicit | 0.92 | 1.12 | 1.051 |
| residual_resolve_residual | 0.57 | 1.19 | 1.038 |
| residual_resolve_missing | 0.55 | 1.16 | 0.569 |
| residual_resolve_mixed | 0.55 | 1.04 | 1.054 |

Separate C calls use the same inputs as the scalar inline operations.
The classifier uses the inline path. The [matched experiment](residual.md)
compares the native entries with the scalar host conversions.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_c_limit_zero | 0.70 | 0.93 | 0.724 |
| residual_c_limit_equal | 0.67 | 0.94 | 0.727 |
| residual_c_limit_under | 0.59 | 0.93 | 0.630 |
| residual_c_limit_over | 0.59 | 0.94 | 0.626 |
| residual_c_limit_single | 0.58 | 0.93 | 0.622 |
| residual_c_limit_mixed | 1.25 | 1.01 | 0.968 |
| residual_c_prefer_present | 1.11 | 0.92 | 0.900 |
| residual_c_prefer_missing | 1.18 | 0.93 | 0.909 |
| residual_c_prefer_mixed | 1.05 | 0.93 | 0.911 |

### Direct residual classification

The [plan fixtures](../../crates/kasumi-query/src/group_counts/classify/bin_plans/residual.rs)
compare all eight counters with explicit membership in every posting,
including the final one. They also check cancellation and workspace
release. Rows with `residual_only` switch just the residual decisions.
The other rows switch all grouped-count components.

* The first seven cases each make 64 calls on 33 candidates among
  1,024 eight-byte IDs. Four groups cover the collection except in
  the incomplete and single-group cases. Zero and external cases include
  17 foreign IDs. The incomplete case leaves 17 candidates unassigned.
  Swaps change the posting in the final slot. A complete single group
  needs no probes.
* The final three cases make 16 calls per batch. Pairs merge two sets
  of 64 candidates, including 32 misses in the incomplete partition.
  The exhausted cursor consumes all 128 candidates before the fold.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_plan_complete | 2,130.86 | 1,916.99 | 1.112 |
| residual_plan_unknown | 2,313.48 | 2,090.81 | 1.110 |
| residual_plan_zero | 2,538.41 | 2,336.27 | 1.074 |
| residual_plan_incomplete | 2,544.27 | 2,342.45 | 1.085 |
| residual_plan_external | 2,552.08 | 2,355.79 | 1.079 |
| residual_plan_swaps | 2,524.74 | 2,374.02 | 1.061 |
| residual_plan_single | 430.01 | 442.06 | 0.972 |
| residual_plan_pair | 7,980.47 | 7,704.44 | 1.012 |
| residual_plan_pair_incomplete | 9,351.59 | 9,348.94 | 1.008 |
| residual_plan_exhausted | 1,785.16 | 1,789.06 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_only_plan_complete | 1,906.90 | 1,904.94 | 1.000 |
| residual_only_plan_unknown | 2,073.24 | 2,072.26 | 1.001 |
| residual_only_plan_zero | 2,345.70 | 2,340.16 | 1.001 |
| residual_only_plan_incomplete | 2,404.30 | 2,374.02 | 1.000 |
| residual_only_plan_external | 2,437.83 | 2,446.61 | 1.001 |
| residual_only_plan_swaps | 2,282.55 | 2,300.13 | 0.999 |
| residual_only_plan_single | 443.03 | 441.41 | 1.000 |
| residual_only_plan_pair | 7,799.47 | 7,802.06 | 1.001 |
| residual_only_plan_pair_incomplete | 9,320.31 | 9,307.31 | 1.000 |
| residual_only_plan_exhausted | 1,782.56 | 1,783.88 | 1.000 |

### Complete queries with residual lookup

The [request fixtures](../../crates/kasumi-query/src/group_counts/intake_queries/residual.rs)
issue four queries per batch on 4,096 rows. The single streams have
48 matches. The paired request consumes two candidates per cursor
and leaves 124 changing last-slot hits. The stored case uses an
in-memory source adapter to force nonresident postings. These tests
compare full responses with a document walk and check the selected
plan. They exclude storage I/O.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_query_explicit | 7,656.25 | 6,817.62 | 1.125 |
| residual_query_last | 3,229.25 | 3,020.75 | 1.058 |
| residual_query_swaps | 8,979.25 | 8,333.25 | 1.075 |
| residual_query_one_group | 1,937.50 | 1,947.75 | 0.990 |
| residual_query_singleton | 3,781.25 | 3,546.88 | 1.057 |
| residual_query_pair | 20,645.88 | 20,453.12 | 0.999 |
| residual_query_stored | 16,145.75 | 15,317.75 | 1.049 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| residual_only_query_explicit | 6,812.50 | 6,807.25 | 1.000 |
| residual_only_query_last | 7,036.50 | 7,036.38 | 0.999 |
| residual_only_query_swaps | 14,994.75 | 17,255.25 | 1.000 |
| residual_only_query_one_group | 1,942.62 | 1,932.38 | 1.000 |
| residual_only_query_singleton | 3,572.75 | 3,547.00 | 1.001 |
| residual_only_query_pair | 20,828.12 | 20,817.75 | 0.999 |
| residual_only_query_stored | 15,474.00 | 15,416.75 | 1.000 |

## Shared byte offsets

The [classifier](../../crates/kasumi-query/src/group_counts/classify.rs)
can skip a common byte prefix when searching the candidate and posting
intervals. [Makoto](../../crates/kasumi-query/makoto/offset/README.md)
reserves an eight-byte word, caps the required prefix at eight bytes,
bounds each endpoint comparison, computes its common prefix and detects
a prefix that is too short. The [proof](../../verification/lean/Kasumi/ClassifierOffset.lean)
checks maximality and extends endpoint agreement to the IDs between
those extrema. A byte offset can fall inside a UTF-8 character.

### Widths and byte comparisons

The [operation tests](../../crates/kasumi-query/src/group_counts/classify/offset/kernels.rs)
use 4,096 scalar inputs repeated 32 times. Widths 7, 8 and 256 exercise
reservation and the minimum requirement. The bound and admission cases
compare 7, 8 and 9 with 8. Mixed cases include full-width unsigned values.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_reserve_short | 0.40 | 0.40 | 1.000 |
| offset_reserve_threshold | 0.40 | 0.40 | 1.000 |
| offset_reserve_long | 0.40 | 0.40 | 1.000 |
| offset_reserve_mixed | 0.63 | 0.75 | 1.000 |
| offset_required_short | 0.42 | 0.42 | 1.001 |
| offset_required_threshold | 0.42 | 0.42 | 1.000 |
| offset_required_long | 0.42 | 0.42 | 1.000 |
| offset_required_mixed | 0.42 | 0.42 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_bound_below | 0.40 | 0.40 | 1.000 |
| offset_bound_equal | 0.40 | 0.40 | 1.000 |
| offset_bound_above | 0.40 | 0.40 | 1.000 |
| offset_bound_mixed | 0.44 | 0.48 | 1.000 |
| offset_enough_below | 0.40 | 0.40 | 1.000 |
| offset_enough_equal | 0.41 | 0.40 | 1.000 |
| offset_enough_above | 0.46 | 0.41 | 1.000 |
| offset_enough_mixed | 0.40 | 0.40 | 1.000 |

Each prefix scan batch repeats 1,024 slice pairs 16 times. Inputs include
empty and unequal slices, first mismatches at bytes 0 and 8, equal
32-byte slices, a mismatch at byte 255 and a prefix ending inside a
multibyte character. The mixture adds zero and 0xff bytes. The C controls
call the ordinary exported functions through the C ABI.
The [inline scan](matched.md) returns zero immediately for empty inputs.
One byte needs one comparison. At lengths 2–32 it compares two words
that cover the input. Lengths 33–48 need a third word to cover the gap.
For longer ranges the scan checks the first 16 bytes
then tests suffix equality. A separate helper scans a differing suffix
by words and checks any tail.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_common_empty | 2.47 | 0.47 | 5.315 |
| offset_common_unequal | 4.96 | 1.29 | 3.843 |
| offset_common_first | 3.87 | 1.24 | 3.106 |
| offset_common_threshold | 7.71 | 1.14 | 6.771 |
| offset_common_equal | 1.86 | 1.53 | 1.213 |
| offset_common_long | 112.57 | 20.48 | 5.463 |
| offset_common_utf8 | 8.95 | 1.14 | 7.875 |
| offset_common_mixed | 18.93 | 4.29 | 4.415 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_c_reserve_short | 0.41 | 0.93 | 0.437 |
| offset_c_required_short | 0.42 | 0.93 | 0.459 |
| offset_c_reserve_threshold | 0.43 | 0.93 | 0.465 |
| offset_c_required_threshold | 0.42 | 0.94 | 0.459 |
| offset_c_reserve_long | 0.40 | 0.92 | 0.434 |
| offset_c_required_long | 0.42 | 0.92 | 0.458 |
| offset_c_reserve_mixed | 0.40 | 0.92 | 0.437 |
| offset_c_required_mixed | 0.42 | 0.92 | 0.457 |
| offset_c_bound_below | 0.40 | 0.92 | 0.432 |
| offset_c_enough_below | 0.42 | 0.93 | 0.451 |
| offset_c_bound_equal | 1.13 | 1.25 | 0.905 |
| offset_c_enough_equal | 0.56 | 0.93 | 0.571 |
| offset_c_bound_above | 0.46 | 0.92 | 0.495 |
| offset_c_enough_above | 0.44 | 0.92 | 0.479 |
| offset_c_bound_mixed | 0.48 | 0.93 | 0.517 |
| offset_c_enough_mixed | 0.51 | 0.93 | 0.553 |
| offset_c_common_empty | 2.49 | 1.88 | 1.331 |
| offset_c_common_unequal | 4.94 | 4.64 | 1.065 |
| offset_c_common_first | 4.00 | 1.88 | 2.085 |
| offset_c_common_threshold | 7.71 | 4.96 | 1.559 |
| offset_c_common_equal | 1.86 | 12.06 | 0.154 |
| offset_c_common_long | 112.52 | 103.95 | 1.096 |
| offset_c_common_utf8 | 8.97 | 5.26 | 1.703 |
| offset_c_common_mixed | 19.08 | 17.98 | 1.061 |

### Complete interval walks

The bounded prefix entry checks whether the current shared range still
matches. It searches for the first difference only when that test fails.
Each batch performs 8,192 operations. A seven-byte minimum cannot
reserve a word. At eight bytes the required prefix is empty. The Makoto
path immediately returns zero. The Rust reference walks the endpoints.
Empty postings contribute no extrema. The other cases include a singleton
that shortens the prefix, four 256-ID postings, a final endpoint that
retains or rejects the required length, a split character and a shared
256-byte prefix.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_interval_short | 1.78 | 2.17 | 0.825 |
| offset_interval_eight | 8.02 | 2.17 | 3.688 |
| offset_interval_empty | 4.64 | 4.94 | 0.940 |
| offset_interval_single | 11.10 | 11.30 | 0.980 |
| offset_interval_many | 35.95 | 34.87 | 1.034 |
| offset_interval_threshold | 44.70 | 38.89 | 1.148 |
| offset_interval_below | 53.62 | 44.99 | 1.192 |
| offset_interval_utf8 | 15.80 | 11.74 | 1.346 |
| offset_interval_long | 95.09 | 96.05 | 0.992 |

### Lookups and classifier calls

The [fixtures](../../crates/kasumi-query/src/group_counts/classify/bin_plans/offset.rs)
use four postings of 256 IDs. The 128 candidates include 96 hits spread
evenly across the four groups and 32 external misses. The lookup rows
repeat 64 passes per batch. Each pass recomputes the offset and probes
the first posting for all candidates, returning all 128 membership bits.
Each classifier batch makes 16 calls and checks all eight bins. Rows
with `offset_only` switch just the shared prefix decision. The other
rows also switch the comparison and grouped-count operations.

* Eight-byte IDs have no prefix to skip. The fixed suffix starts at
  byte 12. The longer prefix cases tie on the next word within blocks
  of 64 and need a full comparison.
* Either the candidate maximum or the last posting maximum can rule out
  a prefix. The mixed case includes widths 12, 16 and 17. The UTF-8 case
  shares nine bytes, ending within a two-byte character.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_lookup_eight | 2,768.88 | 2,708.34 | 1.017 |
| offset_lookup_suffix | 2,758.80 | 2,797.20 | 0.994 |
| offset_lookup_prefix | 6,066.08 | 6,063.81 | 0.998 |
| offset_lookup_reject_candidate | 3,728.84 | 3,767.58 | 0.993 |
| offset_lookup_reject_posting | 3,950.52 | 3,807.94 | 1.027 |
| offset_lookup_mixed | 3,214.84 | 3,211.27 | 1.000 |
| offset_lookup_utf8 | 3,798.83 | 3,784.51 | 1.005 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_plan_eight | 7,730.44 | 7,652.34 | 1.005 |
| offset_plan_suffix | 7,734.41 | 7,777.31 | 0.995 |
| offset_plan_prefix | 16,703.12 | 16,787.75 | 0.995 |
| offset_plan_reject_candidate | 10,341.16 | 9,825.50 | 1.037 |
| offset_plan_reject_posting | 10,541.66 | 9,648.44 | 1.090 |
| offset_plan_mixed | 9,983.06 | 9,973.97 | 1.005 |
| offset_plan_utf8 | 11,295.56 | 11,302.09 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_only_plan_eight | 7,675.78 | 7,617.19 | 1.005 |
| offset_only_plan_suffix | 7,721.34 | 7,710.94 | 0.999 |
| offset_only_plan_prefix | 16,890.62 | 16,929.69 | 1.000 |
| offset_only_plan_reject_candidate | 9,604.19 | 9,561.19 | 1.000 |
| offset_only_plan_reject_posting | 9,553.38 | 9,535.12 | 1.001 |
| offset_only_plan_mixed | 9,873.72 | 9,854.12 | 1.001 |
| offset_only_plan_utf8 | 11,023.44 | 11,036.47 | 1.001 |

### Complete queries with shared offsets

The [query fixtures](../../crates/kasumi-query/src/group_counts/intake_queries/offset.rs)
execute four requests per batch over 4,096 rows with four interleaved
groups. A cursor consumes one of the 128 selected IDs. The remaining
127 use the inspected lookup path. Tests verify offsets, plan selection,
all group counts, full responses against a document walk, cancellation
and resource limits.

The cases include offsets 0, 14 and 8, mixed widths, and an offset
of 10 inside a three-byte character. In two cases an endpoint differs
after seven bytes and prevents the optimization.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_query_zero | 10,390.62 | 10,234.38 | 1.008 |
| offset_query_suffix | 10,390.62 | 10,208.50 | 1.009 |
| offset_query_prefix | 15,125.00 | 15,343.75 | 0.991 |
| offset_query_mixed | 23,052.00 | 25,093.75 | 1.002 |
| offset_query_utf8 | 14,093.75 | 14,198.00 | 0.993 |
| offset_query_reject_hi | 14,031.25 | 13,338.50 | 1.032 |
| offset_query_reject_group | 14,770.88 | 13,583.38 | 1.059 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| offset_only_query_zero | 10,260.25 | 10,218.75 | 1.006 |
| offset_only_query_suffix | 12,739.62 | 20,109.38 | 1.001 |
| offset_only_query_prefix | 15,197.88 | 15,161.50 | 1.001 |
| offset_only_query_mixed | 14,302.00 | 14,286.50 | 1.001 |
| offset_only_query_utf8 | 14,052.00 | 14,026.12 | 1.001 |
| offset_only_query_reject_hi | 13,390.75 | 13,645.75 | 1.001 |
| offset_only_query_reject_group | 12,823.00 | 12,896.00 | 1.000 |

## Per-key word eligibility

The [Makoto checks](../../crates/kasumi-query/makoto/eligibility/README.md)
choose whether a candidate or tree key has the right byte width for
a comparison. In [the classifier](../../crates/kasumi-query/src/group_counts/classify.rs)
the first remaining candidate selects a suffix or prefix lookup.
A suffix must have exactly the certified prefix length plus eight
bytes. A prefix word can have more bytes after it. A short key or a
prefix word tie may still need a full comparison.
The [proof](../../verification/lean/Kasumi/ClassifierEligibility.lean)
relates each width decision to the bytes available for the load.

### Exact width and space for a word

Each [scalar batch](../../crates/kasumi-query/src/group_counts/classify/eligibility/kernels.rs)
repeats 4,096 pairs 32 times. Exact widths compare 15, 16 and 17 bytes
with 16. The prefix cases ask for eight bytes at offset eight in
inputs of length 7, 15, 16 and 17. Mixed cases include values at the
unsigned limit. Kasumi uses the inline entries, which measured
0.995–1.004. The C rows call the exported ABI with the same inputs
and measured 0.437–0.898. At this scale the cost of a function call
can exceed the cost of the comparison.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| eligibility_exact_below | 0.40 | 0.40 | 0.999 |
| eligibility_exact_equal | 0.40 | 0.40 | 1.000 |
| eligibility_exact_above | 0.40 | 0.40 | 1.001 |
| eligibility_exact_mixed | 1.13 | 1.13 | 0.999 |
| eligibility_fits_past | 0.58 | 0.58 | 1.003 |
| eligibility_fits_short | 0.60 | 0.58 | 1.001 |
| eligibility_fits_exact | 0.59 | 0.58 | 1.004 |
| eligibility_fits_long | 0.57 | 0.56 | 0.995 |
| eligibility_fits_mixed | 0.58 | 0.65 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| eligibility_c_exact_below | 0.40 | 0.93 | 0.437 |
| eligibility_c_exact_equal | 0.49 | 0.93 | 0.529 |
| eligibility_c_exact_above | 1.13 | 1.25 | 0.898 |
| eligibility_c_exact_mixed | 0.56 | 0.93 | 0.550 |
| eligibility_c_fits_past | 0.65 | 0.94 | 0.666 |
| eligibility_c_fits_short | 0.59 | 0.93 | 0.633 |
| eligibility_c_fits_exact | 1.17 | 1.36 | 0.815 |
| eligibility_c_fits_long | 0.58 | 0.93 | 0.614 |
| eligibility_c_fits_mixed | 0.57 | 0.92 | 0.615 |

### Membership and classification

The [fixtures](../../crates/kasumi-query/src/group_counts/classify/bin_plans/eligibility.rs)
use 128 independently owned candidates and four interleaved postings
of 256 keys each. The dictionary covers 96 candidates. The other 32
are absent. All cases share an eight-byte prefix.

| Shape | Input |
| --- | --- |
| Suffix | All IDs occupy 16 bytes. |
| Mixed | Widths vary between 15, 16 and 17 bytes. |
| Prefix | All IDs occupy 20 bytes. |
| Short | The endpoints occupy 20 bytes. Some interior IDs occupy only 15. |
| Ties | Blocks of 64 IDs agree on the comparison word and differ after it. |
| Switch | Only the minimum occupies 16 bytes. Later keys occupy 20. |

A lookup batch makes 64 passes through the candidates against the first
posting, checking all membership bits. Only the width decision changes.
A classifier batch computes all bins 16 times. The suffix and mixed cases
include a zero inside a word. The `eligibility_only` rows keep every
other grouped-count operation on its Makoto path.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| eligibility_lookup_suffix | 2,800.45 | 2,760.73 | 1.005 |
| eligibility_lookup_mixed | 4,004.23 | 4,005.86 | 1.000 |
| eligibility_lookup_prefix | 4,226.56 | 4,247.07 | 0.997 |
| eligibility_lookup_short | 4,430.66 | 4,458.66 | 0.992 |
| eligibility_lookup_ties | 6,087.57 | 6,075.19 | 1.003 |
| eligibility_lookup_switch | 5,983.73 | 5,993.81 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| eligibility_plan_suffix | 7,687.50 | 7,701.81 | 0.997 |
| eligibility_plan_mixed | 12,973.94 | 12,947.94 | 1.012 |
| eligibility_plan_prefix | 11,966.16 | 12,079.44 | 1.007 |
| eligibility_plan_short | 10,867.19 | 10,832.03 | 0.996 |
| eligibility_plan_ties | 16,923.19 | 16,842.44 | 0.996 |
| eligibility_plan_switch | 17,834.62 | 17,916.66 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| eligibility_only_plan_suffix | 7,686.19 | 7,822.91 | 0.997 |
| eligibility_only_plan_mixed | 13,035.16 | 12,971.38 | 0.994 |
| eligibility_only_plan_prefix | 11,910.12 | 11,917.94 | 1.000 |
| eligibility_only_plan_short | 10,623.69 | 10,583.34 | 0.998 |
| eligibility_only_plan_ties | 17,115.91 | 17,121.09 | 0.996 |
| eligibility_only_plan_switch | 17,463.53 | 17,477.88 | 0.996 |

### Complete queries with per-key checks

The [query fixtures](../../crates/kasumi-query/src/group_counts/intake_queries/eligibility.rs)
use printable IDs of the same widths. Public document IDs cannot contain
control characters. Each batch runs four requests on 4,096 rows with
128 selected and 32 hits in each group. A cursor consumes the first
candidate. In the switch case the 127 remaining IDs therefore use the
prefix path. The direct classifier uses the suffix path on that input.
Tests compare the full response with a document walk and check the plan,
workspace peak and release, and cancellation.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| eligibility_query_suffix | 10,375.00 | 10,536.38 | 0.986 |
| eligibility_query_mixed | 16,005.25 | 16,375.12 | 1.018 |
| eligibility_query_prefix | 14,968.75 | 15,020.88 | 0.998 |
| eligibility_query_short | 13,588.62 | 13,802.00 | 0.981 |
| eligibility_query_ties | 20,463.62 | 20,760.50 | 1.000 |
| eligibility_query_switch | 15,052.12 | 15,109.38 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| eligibility_only_query_suffix | 10,489.75 | 10,229.12 | 1.005 |
| eligibility_only_query_mixed | 16,416.75 | 15,666.62 | 1.039 |
| eligibility_only_query_prefix | 15,140.62 | 15,083.50 | 1.007 |
| eligibility_only_query_short | 13,765.50 | 13,385.38 | 1.027 |
| eligibility_only_query_ties | 20,744.75 | 20,531.25 | 1.001 |
| eligibility_only_query_switch | 31,578.00 | 31,958.38 | 1.001 |

## First-byte mismatches

The [common-prefix tests](../../crates/kasumi-query/src/group_counts/classify/offset/kernels.rs)
use eight pairs of byte slices. One begins with zero and the other with
0xff. All subsequent bytes match up to the shorter length. The pairs
have equal lengths of 1, 4, 7, 8, 9, 16 or 256 bytes, or lengths of 17
and 255. The mixed batch varies those lengths. The varied batch
uses a deterministic random sequence to choose the lengths and, in
roughly half the cases, substitutes a second slice with its only change
at byte 15 if that byte exists. Batches repeat 1,024 pairs 16 times.
The [previous experiment](tiny.md) introduced the first-byte check.
The [bounded scan](short.md) and [three-word comparison](matched.md)
repeat these cases with both builds.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| first_one | 4.94 | 1.25 | 3.946 |
| first_four | 4.05 | 1.25 | 3.234 |
| first_seven | 4.02 | 1.24 | 3.231 |
| first_eight | 3.85 | 1.24 | 3.108 |
| first_nine | 3.87 | 1.25 | 3.105 |
| first_sixteen | 3.81 | 1.24 | 3.065 |
| first_long | 4.02 | 1.35 | 2.975 |
| first_unequal | 2.82 | 1.36 | 2.071 |
| first_mixed | 4.58 | 1.77 | 2.593 |
| first_varied | 5.69 | 1.59 | 3.554 |

## Tiny ID comparisons

The [checked source](../../crates/kasumi-query/makoto/tiny/README.md)
admits candidates of up to seven bytes. [The classifier](../../crates/kasumi-query/src/group_counts/classify.rs)
reuses the exact-width predicate for a packed comparison. For a fixed
width from four through seven the candidate and tree key must both
match that width to use the constant offsets. If either fails the
check, a general tiny comparison can still use equal-width words.
Different widths require full string order. For example, a zero byte
and an empty key both pack to zero. [The proof](../../verification/lean/Kasumi/ClassifierTiny.lean)
checks the fallbacks as well as the optimized comparisons.

### Admission, equal lengths and fixed offsets

Each [scalar batch](../../crates/kasumi-query/src/group_counts/classify/tiny/kernels.rs)
repeats 4,096 inputs 32 times. The fixed-width samples test a match
and rejection of the candidate, owner or both against seven bytes.
Mixed cases include other fixed widths and the largest unsigned value.
The inline entries measured 1.000–1.001. The second table shows the exported
C functions on the same inputs. Their ratios measured 0.600–0.601.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tiny_admit_empty | 1.24 | 1.24 | 1.001 |
| tiny_admit_seven | 0.92 | 0.92 | 1.000 |
| tiny_admit_eight | 0.92 | 0.92 | 1.000 |
| tiny_admit_mixed | 0.93 | 0.93 | 1.000 |
| tiny_exact_empty | 0.92 | 0.92 | 1.000 |
| tiny_exact_equal | 0.93 | 0.93 | 1.000 |
| tiny_exact_short | 0.96 | 0.96 | 1.000 |
| tiny_exact_long | 0.95 | 0.94 | 1.000 |
| tiny_exact_mixed | 0.93 | 0.94 | 1.000 |
| tiny_fixed_hit | 0.95 | 0.94 | 1.000 |
| tiny_fixed_candidate | 0.92 | 0.92 | 1.000 |
| tiny_fixed_owner | 0.93 | 0.93 | 1.000 |
| tiny_fixed_both | 0.93 | 0.93 | 1.000 |
| tiny_fixed_mixed | 0.92 | 0.92 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tiny_c_admit_empty | 0.92 | 1.54 | 0.600 |
| tiny_c_admit_seven | 0.92 | 1.54 | 0.600 |
| tiny_c_admit_eight | 0.92 | 1.54 | 0.600 |
| tiny_c_admit_mixed | 0.94 | 1.60 | 0.600 |
| tiny_c_exact_empty | 0.94 | 1.56 | 0.600 |
| tiny_c_exact_equal | 0.94 | 1.56 | 0.600 |
| tiny_c_exact_short | 0.92 | 1.54 | 0.600 |
| tiny_c_exact_long | 0.94 | 1.64 | 0.600 |
| tiny_c_exact_mixed | 0.92 | 1.54 | 0.600 |
| tiny_c_fixed_hit | 0.93 | 1.54 | 0.601 |
| tiny_c_fixed_candidate | 0.92 | 1.54 | 0.601 |
| tiny_c_fixed_owner | 0.93 | 1.54 | 0.601 |
| tiny_c_fixed_both | 0.93 | 1.54 | 0.601 |
| tiny_c_fixed_mixed | 0.92 | 1.54 | 0.601 |

### Membership and classifier calls with tiny keys

The [fixtures](../../crates/kasumi-query/src/group_counts/classify/bin_plans/tiny.rs)
use three-byte keys, each fixed width from four through seven and a
mixture. The mixed endpoints and first remaining candidate are seven
bytes long. Interior keys of six and eight bytes exercise both levels
of fallback. Each membership batch makes 64 passes over 128 candidates
against one posting of 256 keys, checking every result. Each classifier
batch counts all four bins 16 times. Each bin gets 24 hits and 32
candidates miss all bins. Cases marked `tiny_only` switch just the
three decisions. The other classifier cases switch all count operations.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tiny_lookup_three | 4,674.48 | 4,696.61 | 0.996 |
| tiny_lookup_fixed4 | 3,192.71 | 3,186.20 | 1.001 |
| tiny_lookup_fixed5 | 3,197.27 | 3,241.87 | 0.999 |
| tiny_lookup_fixed6 | 3,169.59 | 3,184.90 | 0.998 |
| tiny_lookup_fixed7 | 3,187.83 | 3,206.70 | 0.998 |
| tiny_lookup_mixed | 4,246.42 | 4,223.63 | 1.004 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tiny_plan_three | 14,130.22 | 14,035.16 | 1.006 |
| tiny_plan_fixed4 | 8,423.19 | 8,455.72 | 0.997 |
| tiny_plan_fixed5 | 8,666.69 | 8,477.91 | 1.006 |
| tiny_plan_fixed6 | 8,666.66 | 8,638.00 | 1.006 |
| tiny_plan_fixed7 | 8,415.38 | 8,494.81 | 0.988 |
| tiny_plan_mixed | 11,114.56 | 11,035.16 | 1.003 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tiny_only_plan_three | 13,735.69 | 13,949.22 | 0.989 |
| tiny_only_plan_fixed4 | 8,653.62 | 8,671.88 | 0.993 |
| tiny_only_plan_fixed5 | 8,527.34 | 8,388.00 | 1.010 |
| tiny_only_plan_fixed6 | 8,553.38 | 8,526.03 | 0.997 |
| tiny_only_plan_fixed7 | 8,697.94 | 8,648.44 | 1.007 |
| tiny_only_plan_mixed | 11,221.34 | 11,175.78 | 1.007 |

### Grouped queries with tiny keys

Each [query batch](../../crates/kasumi-query/src/group_counts/intake_queries/tiny.rs)
makes four requests over 4,096 rows. A cursor consumes one of the 128
selected IDs before classification and each group gets 32 hits overall.
Tests compare the full response with a document walk, check the plan
and memory accounting, and exercise cancellation. The second table
switches only the three decisions.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tiny_query_three | 17,224.00 | 17,323.00 | 0.992 |
| tiny_query_fixed4 | 11,750.00 | 11,921.88 | 1.000 |
| tiny_query_fixed5 | 11,422.00 | 11,380.25 | 1.005 |
| tiny_query_fixed6 | 11,447.75 | 11,447.88 | 1.011 |
| tiny_query_fixed7 | 11,489.50 | 11,328.12 | 1.017 |
| tiny_query_mixed | 14,901.12 | 15,223.88 | 0.963 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| tiny_only_query_three | 17,718.62 | 17,510.38 | 1.006 |
| tiny_only_query_fixed4 | 12,671.88 | 11,984.38 | 1.027 |
| tiny_only_query_fixed5 | 11,375.00 | 11,546.88 | 1.008 |
| tiny_only_query_fixed6 | 11,161.50 | 11,369.75 | 0.980 |
| tiny_only_query_fixed7 | 30,338.38 | 30,682.38 | 1.018 |
| tiny_only_query_mixed | 15,239.62 | 14,494.75 | 1.024 |

## Equal and empty ranges

The [fixtures](../../crates/kasumi-query/src/group_counts/classify/offset/kernels.rs)
use independently backed, unaligned slices filled with 0x81. The first
16 rows use equal lengths. The next two pair an empty input with 256
bytes in either order. The mixed run varies the common length. The
partial run also alternates which input has 256 bytes. Each batch
repeats 1,024 pairs 16 times. See the [matched comparison](short.md)
for the previous emitter and the [interval walks](#complete-interval-walks)
for the bounded entry.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| equal_len0 | 2.47 | 0.47 | 5.303 |
| equal_len1 | 2.79 | 1.25 | 2.229 |
| equal_len3 | 4.71 | 1.57 | 2.971 |
| equal_len4 | 2.16 | 1.28 | 1.685 |
| equal_len7 | 4.98 | 1.31 | 3.310 |
| equal_len8 | 2.17 | 1.14 | 1.903 |
| equal_len12 | 2.17 | 1.14 | 1.892 |
| equal_len15 | 4.01 | 1.13 | 3.534 |
| equal_len16 | 1.56 | 1.15 | 1.361 |
| equal_len17 | 1.86 | 1.47 | 1.259 |
| equal_len31 | 2.79 | 2.61 | 1.239 |
| equal_len32 | 1.88 | 1.51 | 1.242 |
| equal_len33 | 2.17 | 1.81 | 1.202 |
| equal_len64 | 6.13 | 2.85 | 1.072 |
| equal_len128 | 4.03 | 4.05 | 1.000 |
| equal_len256 | 6.51 | 6.61 | 0.984 |
| equal_left | 2.50 | 0.46 | 5.330 |
| equal_right | 2.51 | 0.47 | 5.365 |
| equal_mixed | 3.61 | 2.47 | 1.459 |
| equal_partial | 12.37 | 2.51 | 4.847 |

## Short ID comparisons

The [short-key path](../../crates/kasumi-query/src/group_counts/classify.rs)
admits candidates of 8 through 16 bytes. The first and last eight-byte
words then cover every byte. [Makoto](../../crates/kasumi-query/makoto/eligibility/README.md)
checks the tree key's width before comparing words. A different width
requires full string ordering. [The proof](../../verification/lean/Kasumi/ClassifierShort.lean)
covers the two entry routes, membership and the fallback.

### Equal-width check and prepared comparisons

The [operation tests](../../crates/kasumi-query/src/group_counts/classify/short.rs)
prepare 1,024 pairs and repeat them 64 times. Equal widths include
8 bytes, every length from 9 through 15 and 16 bytes. The next two
cases pair admitted candidates with owners of 7 and 17 bytes. The
mixed run includes both equal and differing widths. The strings include
equal prefixes, first-word differences, last-byte differences and zero
bytes. The comparison rows use the same word operations on both sides.
Only the width check changes. Every result is checked against string order.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| short_exact_eight | 0.47 | 0.47 | 1.000 |
| short_exact_overlap | 0.44 | 0.44 | 0.999 |
| short_exact_sixteen | 0.41 | 0.41 | 0.999 |
| short_exact_short | 0.44 | 0.44 | 1.000 |
| short_exact_long | 0.41 | 0.40 | 1.000 |
| short_exact_mixed | 0.41 | 0.41 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| short_c_exact_eight | 0.40 | 0.93 | 0.436 |
| short_c_exact_overlap | 0.41 | 0.93 | 0.439 |
| short_c_exact_sixteen | 0.41 | 0.94 | 0.438 |
| short_c_exact_short | 0.41 | 0.93 | 0.436 |
| short_c_exact_long | 0.47 | 0.94 | 0.479 |
| short_c_exact_mixed | 1.12 | 1.25 | 0.787 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| short_compare_eight | 1.51 | 1.51 | 1.003 |
| short_compare_overlap | 1.81 | 1.82 | 0.999 |
| short_compare_sixteen | 1.96 | 1.96 | 0.997 |
| short_compare_short | 4.36 | 4.35 | 1.001 |
| short_compare_long | 3.82 | 3.79 | 1.001 |
| short_compare_mixed | 2.57 | 2.58 | 0.999 |

### Tree membership and classification

Each [membership batch](../../crates/kasumi-query/src/group_counts/classify/bin_plans/short.rs)
makes 64 passes through a candidate set against a 256-key posting,
checking every hit and miss. Each classifier batch computes all four
bins 16 times. Independently owned candidates prevent a cursor match.

| Shape | Lookup path |
| --- | --- |
| Eight | First and last word coincide. |
| Nine | The two words overlap by seven bytes. |
| Sixteen | The two words are adjacent. |
| Mixed | Widths of 7, 9, 12 and 17 bytes test admission and fallback. |
| Ties | All 16-byte keys share the first word. |
| Inspect | The first word changes between blocks and prevents the interval shortcut. |

The first five shapes use 48 candidates, nine hits per bin and 12
misses. Inspect uses 128 candidates, 24 hits per bin and 32 misses.
Rows marked `short_only` switch only the width check. Other plan rows
switch all grouped-count operations.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| short_lookup_eight | 1,264.00 | 1,272.13 | 0.998 |
| short_lookup_nine | 1,431.31 | 1,428.06 | 0.999 |
| short_lookup_sixteen | 1,424.48 | 1,424.48 | 1.003 |
| short_lookup_mixed | 1,784.83 | 1,796.87 | 1.000 |
| short_lookup_ties | 1,411.78 | 1,418.30 | 1.004 |
| short_lookup_inspect | 3,751.62 | 3,799.48 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| short_plan_eight | 3,460.94 | 3,121.09 | 1.110 |
| short_plan_nine | 3,506.53 | 3,757.81 | 0.950 |
| short_plan_sixteen | 3,510.44 | 3,752.62 | 0.942 |
| short_plan_mixed | 4,661.50 | 4,713.56 | 0.967 |
| short_plan_ties | 3,906.25 | 3,654.94 | 1.057 |
| short_plan_inspect | 9,826.81 | 9,904.94 | 0.984 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| short_only_plan_eight | 7,412.78 | 7,345.06 | 1.002 |
| short_only_plan_nine | 8,661.47 | 8,708.34 | 1.006 |
| short_only_plan_sixteen | 3,641.97 | 3,621.09 | 1.005 |
| short_only_plan_mixed | 4,588.53 | 4,604.16 | 1.010 |
| short_only_plan_ties | 3,691.41 | 3,683.62 | 1.008 |
| short_only_plan_inspect | 10,114.59 | 9,731.75 | 1.010 |

### Grouped queries with short keys

Each [batch](../../crates/kasumi-query/src/group_counts/intake_queries/short.rs)
runs four requests against 4,096 rows. The first five requests select
48 IDs and return 12 hits per group. Inspect selects 128 IDs and
returns 32 hits per group. A cursor consumes the first ID in that
case, then the interval test falls back to short-key membership.
The tests compare results with a document walk and check cancellation,
workspace accounting and release. The second table switches only the
width decision.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| short_query_eight | 6,583.25 | 6,229.25 | 1.057 |
| short_query_nine | 6,489.62 | 6,656.25 | 0.975 |
| short_query_sixteen | 6,619.88 | 6,734.38 | 0.978 |
| short_query_mixed | 7,572.88 | 7,531.25 | 1.001 |
| short_query_ties | 6,937.50 | 6,697.88 | 1.033 |
| short_query_inspect | 13,083.38 | 12,921.88 | 1.007 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| short_only_query_eight | 6,177.00 | 6,145.88 | 1.003 |
| short_only_query_nine | 6,546.88 | 6,552.00 | 1.002 |
| short_only_query_sixteen | 6,734.38 | 6,583.25 | 1.014 |
| short_only_query_mixed | 7,703.25 | 7,500.00 | 1.011 |
| short_only_query_ties | 6,531.25 | 6,635.50 | 0.999 |
| short_only_query_inspect | 13,343.75 | 14,468.75 | 0.998 |

## Three-word prefix scans

The [scan fixtures](../../crates/kasumi-query/src/group_counts/classify/offset/kernels.rs)
compare unaligned inputs of 31 to 64 bytes from two separate buffers.
Each batch repeats 1,024 pairs 16 times. The first table uses matching
bytes. The second changes just byte 16, the start of the middle word.
The third changes just the final byte. The [matched builds](matched.md)
check each case with the earlier and current inline emitter.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| medium_equal_31 | 1.85 | 1.47 | 1.266 |
| medium_equal_32 | 1.86 | 1.47 | 1.267 |
| medium_equal_33 | 2.23 | 1.78 | 1.227 |
| medium_equal_34 | 2.22 | 1.83 | 1.221 |
| medium_equal_39 | 5.06 | 4.30 | 1.227 |
| medium_equal_40 | 2.17 | 1.78 | 1.218 |
| medium_equal_41 | 2.17 | 1.78 | 1.220 |
| medium_equal_47 | 2.17 | 1.78 | 1.220 |
| medium_equal_48 | 2.16 | 1.78 | 1.219 |
| medium_equal_49 | 2.78 | 2.58 | 1.077 |
| medium_equal_63 | 2.81 | 2.61 | 1.072 |
| medium_equal_64 | 2.89 | 2.67 | 1.060 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| medium_middle_31 | 9.37 | 1.80 | 5.184 |
| medium_middle_32 | 9.25 | 1.78 | 5.192 |
| medium_middle_33 | 20.45 | 4.81 | 4.396 |
| medium_middle_34 | 9.43 | 1.77 | 5.329 |
| medium_middle_39 | 9.33 | 1.75 | 5.333 |
| medium_middle_40 | 9.36 | 1.74 | 5.340 |
| medium_middle_41 | 9.32 | 1.74 | 5.334 |
| medium_middle_47 | 9.39 | 1.75 | 5.330 |
| medium_middle_48 | 9.35 | 1.75 | 5.339 |
| medium_middle_49 | 9.40 | 4.97 | 1.876 |
| medium_middle_63 | 9.33 | 4.94 | 1.881 |
| medium_middle_64 | 9.37 | 4.95 | 1.882 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| medium_last_31 | 13.57 | 1.78 | 7.609 |
| medium_last_32 | 14.13 | 1.79 | 7.850 |
| medium_last_33 | 14.71 | 2.07 | 6.926 |
| medium_last_34 | 14.68 | 2.06 | 7.075 |
| medium_last_39 | 16.68 | 2.07 | 7.854 |
| medium_last_40 | 16.52 | 2.05 | 8.046 |
| medium_last_41 | 17.00 | 2.05 | 8.181 |
| medium_last_47 | 18.54 | 2.05 | 9.022 |
| medium_last_48 | 18.84 | 2.06 | 9.152 |
| medium_last_49 | 20.03 | 8.06 | 2.490 |
| medium_last_63 | 24.45 | 10.83 | 2.256 |
| medium_last_64 | 24.66 | 7.41 | 3.322 |

## Matched ID counts

Two scans reuse the [histogram increment](../../crates/kasumi-query/makoto/histogram/README.md#matched-ids)
to count the IDs they consume. Each scan checks for cancellation before
testing a candidate and leaves the first miss in the iterator. Rust
owns the cursors and posting tables. The [binding](../../crates/kasumi-query/src/group_counts/histogram.rs)
selects the increment once per scan. The test selector allows each
counter to change independently of the other grouped-count operations.

### Scalar increments

The [counter fixtures](../../crates/kasumi-query/src/group_counts/histogram/matched.rs)
measure 4,096 inputs repeated 32 times per batch. The scalar inputs are
zero, 63, the maximum unsigned 64-bit count minus one, or a deterministic
mix with values on both sides of the signed range. The first table uses
the classifier's native size, the second the ordered run's 64-bit count.
Both use the same Makoto arithmetic on this host. The C export saturates
at the maximum. All measured increments are exact.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| matched_shared_increment_zero | 0.43 | 0.41 | 0.999 |
| matched_shared_increment_ordinary | 0.41 | 0.41 | 1.000 |
| matched_shared_increment_limit | 0.41 | 0.41 | 1.000 |
| matched_shared_increment_mixed | 0.41 | 0.41 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| matched_tail_increment_zero | 0.42 | 0.42 | 1.000 |
| matched_tail_increment_ordinary | 0.42 | 0.41 | 1.000 |
| matched_tail_increment_limit | 0.41 | 0.41 | 1.000 |
| matched_tail_increment_mixed | 0.45 | 0.46 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| matched_c_increment_zero | 0.41 | 0.92 | 0.447 |
| matched_c_increment_ordinary | 0.55 | 0.93 | 0.590 |
| matched_c_increment_limit | 0.90 | 0.94 | 0.849 |
| matched_c_increment_mixed | 0.60 | 0.92 | 0.638 |

### Shared owners and posting tails

[The classifier](../../crates/kasumi-query/src/group_counts/classify/matched.rs)
starts inside a posting with 1,024 IDs. The full case matches 64 IDs
and the long case 256. One and partial leave the first miss after one
and 32 matches. Copied stops after 19 hits because the next candidate
has equal text but an independent owner. Lookahead 32 finds the next
candidate at the end of its allowed window. Gap 33 stops after the
first hit. Denied cannot reserve the second cursor. The batch repeats
the scan 64 times, or 512 times for zero or one hit.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| matched_shared_scan_full | 832.03 | 831.71 | 1.001 |
| matched_shared_scan_long | 2,938.48 | 2,942.71 | 1.000 |
| matched_shared_scan_one | 271.36 | 271.81 | 1.001 |
| matched_shared_scan_partial | 628.26 | 626.95 | 1.001 |
| matched_shared_scan_copied | 486.33 | 486.32 | 1.000 |
| matched_shared_scan_lookahead32 | 970.71 | 971.35 | 1.000 |
| matched_shared_scan_gap33 | 268.15 | 267.01 | 1.001 |
| matched_shared_scan_denied | 43.86 | 43.95 | 1.000 |

[The ordered walk](../../crates/kasumi-query/src/group_counts/runs/matched.rs)
consumes the seed before counting consecutive members of the same group.
The empty, single and long cases leave zero, one and 256 IDs to inspect.
The remaining cases have 64 candidates. Miss stops immediately. Partial
leaves the first miss after 32 hits, even though the remaining IDs belong
to the group. Full, copied and mixed match all 64 by value. Mixed cycles
through 7, 8, 9, 16 and 17 bytes. The batch repeats 16 times, or 512 times
for zero or one hit. Both scans check the complete remaining iterator.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| matched_tail_scan_empty | 12.21 | 12.21 | 1.000 |
| matched_tail_scan_miss | 53.83 | 53.87 | 1.000 |
| matched_tail_scan_single | 56.56 | 56.56 | 0.999 |
| matched_tail_scan_partial | 1,046.88 | 1,046.88 | 1.000 |
| matched_tail_scan_full | 2,053.41 | 2,046.88 | 1.001 |
| matched_tail_scan_copied | 2,052.09 | 2,042.97 | 0.999 |
| matched_tail_scan_mixed | 3,648.44 | 3,658.84 | 1.000 |
| matched_tail_scan_long | 9,635.44 | 9,837.25 | 1.000 |

### Complete queries with matched IDs

Each batch executes four requests over 4,096 rows. The tests compare
responses with an independent document walk and check cancellation,
workspace use and budget rejection. Each pair of tables switches all
grouped-count operations first and then just the specified counter.

[Shared prefix queries](../../crates/kasumi-query/src/group_counts/intake_queries/matched.rs)
use a four-value dictionary. Threshold selects 64 candidates with
16 initial shared IDs. The other cases select 128 with initial runs
of 1, 64, 64, 127 and 128. In the independent case ID 65 breaks the
owner comparison and the rest still match the group by value.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| matched_shared_query_threshold | 6,927.00 | 6,791.62 | 1.009 |
| matched_shared_query_first | 12,276.12 | 12,093.75 | 1.009 |
| matched_shared_query_partial | 8,333.50 | 8,447.75 | 0.989 |
| matched_shared_query_independent | 4,218.75 | 4,177.00 | 1.005 |
| matched_shared_query_last | 3,906.25 | 3,864.50 | 1.009 |
| matched_shared_query_full | 3,197.88 | 3,203.12 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| matched_shared_only_query_threshold | 6,770.88 | 6,739.75 | 1.000 |
| matched_shared_only_query_first | 11,796.75 | 11,802.00 | 1.001 |
| matched_shared_only_query_partial | 8,348.88 | 8,354.12 | 1.001 |
| matched_shared_only_query_independent | 4,135.38 | 4,125.00 | 0.999 |
| matched_shared_only_query_last | 3,843.75 | 3,864.50 | 0.997 |
| matched_shared_only_query_full | 6,911.38 | 6,916.50 | 0.997 |

[Ordered posting queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/matched.rs)
select 32 postings of eight IDs. Including each seed, the initial
runs are 1, 2, 4, 7 or 8, or cycle through 2, 4, 7 and 8. The miss
case counts eight seeds before switching to dictionary bins. The
other cases keep the ordered run path.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| matched_tail_query_miss | 98,510.25 | 98,197.88 | 1.000 |
| matched_tail_query_pair | 54,229.12 | 54,260.25 | 1.001 |
| matched_tail_query_partial | 55,510.50 | 55,286.38 | 0.999 |
| matched_tail_query_last | 52,458.50 | 52,994.75 | 1.000 |
| matched_tail_query_full | 38,890.75 | 38,942.75 | 1.000 |
| matched_tail_query_mixed | 51,567.75 | 51,317.75 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| matched_tail_only_query_miss | 98,260.38 | 98,489.62 | 1.000 |
| matched_tail_only_query_pair | 53,937.62 | 53,890.62 | 1.001 |
| matched_tail_only_query_partial | 55,166.62 | 55,036.50 | 1.000 |
| matched_tail_only_query_last | 52,599.00 | 52,630.12 | 1.000 |
| matched_tail_only_query_full | 38,552.25 | 38,583.38 | 1.000 |
| matched_tail_only_query_mixed | 51,682.25 | 51,713.50 | 0.998 |

## Posting run scheduling

After reading a seed document, [the posting walk](../../crates/kasumi-query/src/group_counts/runs.rs)
may be able to count adjacent IDs from the same group without reading
their documents. [Makoto](../../crates/kasumi-query/makoto/schedule/README.md)
decides whether to look up that group, adds the seed to a verified tail
and sets the next opportunity. The first opportunity is one. Misses and
skipped probes advance the counter with saturation. Hits reset it to one.
An absent or empty tail leaves it alone, including at posting boundaries.

### Individual operations

[The scalar fixture](../../crates/kasumi-query/src/group_counts/runs/schedule/kernels.rs)
repeats 4,096 inputs 32 times per batch. The miss case skips opportunity
three and records a singleton. The hit case probes at four with a run of
257. Limit measures a saturated opportunity on a singleton and separately
adds a seed to a tail of 2⁶⁴ − 2. Mixed selects from eight combinations
of opportunities, run lengths and tail lengths. The inline ratios were
1.000 for probing, 0.999–1.007 for advancing and 0.998–1.001 for adding the seed.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| schedule_probe_miss | 0.44 | 0.44 | 1.000 |
| schedule_probe_hit | 0.42 | 0.42 | 1.000 |
| schedule_probe_limit | 0.43 | 0.43 | 1.000 |
| schedule_probe_mixed | 0.42 | 0.42 | 1.000 |
| schedule_advance_miss | 0.57 | 0.56 | 1.007 |
| schedule_advance_hit | 0.57 | 0.56 | 1.000 |
| schedule_advance_limit | 0.56 | 0.57 | 1.002 |
| schedule_advance_mixed | 0.58 | 0.57 | 0.999 |
| schedule_seed_miss | 0.41 | 0.41 | 1.000 |
| schedule_seed_hit | 0.41 | 0.40 | 1.000 |
| schedule_seed_limit | 0.42 | 0.42 | 1.001 |
| schedule_seed_mixed | 0.41 | 0.41 | 0.998 |

[Generated C](../../crates/kasumi-query/makoto/schedule/schedule.c)
uses the same operations and pays for a function call per input.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| schedule_c_probe_miss | 0.43 | 0.94 | 0.462 |
| schedule_c_probe_hit | 0.42 | 0.92 | 0.461 |
| schedule_c_probe_limit | 0.43 | 0.93 | 0.461 |
| schedule_c_probe_mixed | 0.43 | 0.93 | 0.460 |
| schedule_c_advance_miss | 0.80 | 1.12 | 0.653 |
| schedule_c_advance_hit | 0.56 | 0.92 | 0.592 |
| schedule_c_advance_limit | 0.59 | 0.94 | 0.620 |
| schedule_c_advance_mixed | 0.57 | 0.93 | 0.614 |
| schedule_c_seed_miss | 0.41 | 0.93 | 0.447 |
| schedule_c_seed_hit | 0.54 | 0.93 | 0.583 |
| schedule_c_seed_limit | 0.53 | 0.93 | 0.568 |
| schedule_c_seed_mixed | 0.83 | 0.93 | 0.789 |

### Posting walks

[The walk fixture](../../crates/kasumi-query/src/group_counts/runs/probes.rs)
uses ordered postings and supplies group labels in place of document
reads. It checks each seed, run length, pending opportunity, first
untouched ID and the sample saved for the fallback. The single-ID case has no opportunity. Eight alternating
IDs exhaust the miss case. Skipped leaves a matching neighbour at
opportunity three. Reset checks consecutive hits. Postings carries a
pending opportunity across two empty tails. Long consumes 257 IDs.
Eighth finds a hit just before fallback. Fallback stops after eight
singletons, before switching to global ID order.

Each batch walks a singleton 4,096 times, the long posting 16 times
or another fixture 512 times. The first table switches the schedule
alone, the second the seed increment alone and the third all grouped
operations, including membership and matching-tail counts.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| schedule_only_walk_single | 25.55 | 25.54 | 1.000 |
| schedule_only_walk_long | 9,080.72 | 8,875.00 | 1.000 |
| schedule_only_walk_skipped | 168.42 | 170.09 | 0.999 |
| schedule_only_walk_reset | 312.46 | 312.38 | 1.000 |
| schedule_only_walk_miss | 178.26 | 177.86 | 1.000 |
| schedule_only_walk_postings | 302.94 | 302.61 | 1.000 |
| schedule_only_walk_eighth | 268.56 | 268.56 | 1.000 |
| schedule_only_walk_fallback | 209.31 | 214.93 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| schedule_seed_walk_single | 50.40 | 50.56 | 0.997 |
| schedule_seed_walk_long | 9,458.34 | 9,496.09 | 1.000 |
| schedule_seed_walk_skipped | 168.50 | 168.21 | 1.001 |
| schedule_seed_walk_reset | 314.70 | 312.34 | 1.000 |
| schedule_seed_walk_miss | 179.24 | 183.72 | 1.000 |
| schedule_seed_walk_postings | 302.53 | 302.94 | 1.000 |
| schedule_seed_walk_eighth | 266.64 | 266.19 | 1.000 |
| schedule_seed_walk_fallback | 206.01 | 211.22 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| schedule_walk_single | 25.27 | 25.29 | 1.000 |
| schedule_walk_long | 11,427.09 | 9,134.12 | 1.220 |
| schedule_walk_skipped | 168.17 | 165.44 | 1.017 |
| schedule_walk_reset | 317.06 | 310.26 | 1.026 |
| schedule_walk_miss | 180.13 | 183.63 | 1.015 |
| schedule_walk_postings | 306.97 | 303.91 | 1.011 |
| schedule_walk_eighth | 270.10 | 266.93 | 1.012 |
| schedule_walk_fallback | 208.33 | 205.16 | 1.015 |

### Complete queries with scheduled probes

[The query fixture](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/schedule.rs)
selects 256 of 4,096 rows and runs four requests per batch. It checks the
precise order of document reads before timing and compares the response
with a document walk. It also checks group limits, cancellation and
workspace cleanup. Each posting has 16 IDs, or 64 in the long case.

| Case | Documents read | Reason |
| --- | ---: | --- |
| Gap | 64 | The first probe that saves a read is at four |
| Eighth | 128 | A hit on the eighth seed prevents fallback |
| Reset | 128 | Each pair resets the probe schedule |
| Boundary | 79 | The last seed of each posting has no tail |
| Long | 4 | One read covers a whole posting |
| Fallback | 256 | The global merge skips eight already counted seeds |

The tables use the same three switches as the posting walks. The
fallback query includes the global merge and dictionary counts.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| schedule_only_query_gap | 53,354.25 | 53,270.88 | 1.001 |
| schedule_only_query_eighth | 78,697.88 | 78,536.62 | 1.000 |
| schedule_only_query_reset | 86,072.88 | 86,109.38 | 1.000 |
| schedule_only_query_boundary | 59,885.50 | 59,713.62 | 1.000 |
| schedule_only_query_long | 18,239.75 | 18,229.12 | 1.001 |
| schedule_only_query_fallback | 98,453.12 | 98,109.38 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| schedule_seed_query_gap | 54,078.00 | 54,213.62 | 0.998 |
| schedule_seed_query_eighth | 78,859.50 | 78,854.12 | 0.999 |
| schedule_seed_query_reset | 86,557.25 | 86,848.88 | 0.997 |
| schedule_seed_query_boundary | 59,895.75 | 59,864.50 | 0.999 |
| schedule_seed_query_long | 18,052.12 | 18,099.00 | 1.000 |
| schedule_seed_query_fallback | 97,687.38 | 97,828.12 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| schedule_query_gap | 53,906.25 | 54,338.38 | 1.002 |
| schedule_query_eighth | 79,218.75 | 79,619.75 | 1.001 |
| schedule_query_reset | 86,328.12 | 86,390.50 | 1.001 |
| schedule_query_boundary | 59,927.00 | 59,937.50 | 0.999 |
| schedule_query_long | 18,890.62 | 18,906.12 | 0.991 |
| schedule_query_fallback | 97,645.88 | 98,161.38 | 1.000 |

## Eight-seed sampling

[Makoto](../../crates/kasumi-query/makoto/sample/README.md) enables
sampling only above eight matches. A run with more than one ID saves
at least one read, permanently ending the sample. After eight singleton
seeds the collector switches to global ID order and skips the saved IDs.
The [proof](../../verification/lean/Kasumi/GroupSample.lean) checks the
fallback condition and the sequence of saved IDs for positive run lengths.

### Sampling decisions

[The microbenchmarks](../../crates/kasumi-query/src/group_counts/runs/sample/kernels.rs)
use 4,096 inputs repeated 32 times. Start and full test 7, 8 and 9.
The corresponding record cases save a first singleton, save an eighth
singleton and stop at the eighth seed after a hit. Mixed draws eight
combinations including the unsigned limit. C includes a separate call.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sample_start_seven | 0.43 | 0.45 | 1.001 |
| sample_start_eight | 0.45 | 0.43 | 0.999 |
| sample_start_nine | 0.43 | 0.42 | 1.001 |
| sample_start_mixed | 0.42 | 0.42 | 1.000 |
| sample_record_seven | 0.47 | 0.47 | 1.000 |
| sample_record_eight | 0.50 | 0.47 | 1.000 |
| sample_record_nine | 0.47 | 0.47 | 0.999 |
| sample_record_mixed | 0.47 | 0.47 | 1.000 |
| sample_full_seven | 0.42 | 0.42 | 0.999 |
| sample_full_eight | 0.42 | 0.42 | 1.000 |
| sample_full_nine | 0.42 | 0.43 | 0.999 |
| sample_full_mixed | 0.42 | 0.42 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sample_c_start_seven | 0.42 | 0.92 | 0.457 |
| sample_c_start_eight | 0.42 | 0.94 | 0.458 |
| sample_c_start_nine | 0.42 | 0.92 | 0.457 |
| sample_c_start_mixed | 0.42 | 0.92 | 0.457 |
| sample_c_record_seven | 0.47 | 0.92 | 0.505 |
| sample_c_record_eight | 0.69 | 0.99 | 0.718 |
| sample_c_record_nine | 0.47 | 0.93 | 0.507 |
| sample_c_record_mixed | 0.47 | 0.93 | 0.506 |
| sample_c_full_seven | 0.46 | 0.93 | 0.490 |
| sample_c_full_eight | 1.13 | 1.24 | 0.885 |
| sample_c_full_nine | 0.42 | 0.92 | 0.457 |
| sample_c_full_mixed | 0.42 | 0.93 | 0.457 |

### Saving seeds during posting walks

[The walks](../../crates/kasumi-query/src/group_counts/runs/probes.rs)
return the saved IDs as well as run counts, the pending opportunity
and the fallback decision. Seven and eight leave sampling off. Nine
fills the sample with one candidate left. Early finds a pair and then
ten singletons. Eighth saves seven IDs before a hit. Postings preserves
five seeds across boundaries. Split fills the last slot at a posting
boundary. Fallback leaves four IDs in its posting. Each batch repeats
512 walks. The first table switches only sampling and the second
switches all grouped-count operations.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sample_only_walk_seven | 169.84 | 171.26 | 0.999 |
| sample_only_walk_nine | 204.39 | 203.37 | 1.001 |
| sample_only_walk_early | 290.00 | 290.16 | 1.000 |
| sample_only_walk_split | 204.75 | 204.75 | 1.002 |
| sample_only_walk_eight | 179.24 | 179.12 | 1.001 |
| sample_only_walk_postings | 302.77 | 302.77 | 1.000 |
| sample_only_walk_eighth | 268.96 | 269.45 | 1.000 |
| sample_only_walk_fallback | 449.22 | 448.98 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sample_walk_seven | 171.22 | 169.80 | 1.011 |
| sample_walk_nine | 205.81 | 202.47 | 1.011 |
| sample_walk_early | 292.89 | 288.33 | 1.014 |
| sample_walk_split | 206.18 | 204.39 | 1.007 |
| sample_walk_eight | 180.66 | 177.65 | 1.011 |
| sample_walk_postings | 307.90 | 303.79 | 1.013 |
| sample_walk_eighth | 269.12 | 267.01 | 1.008 |
| sample_walk_fallback | 208.41 | 205.97 | 1.014 |

### Complete queries with sampling

[The resident queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/sample.rs)
use 4,096 rows and four requests per batch. Seven, eight and nine
matches span two interleaved filter postings. The larger queries select
256 IDs across eight postings. A single pair on seed one or eight
reduces reads to 255 and prevents fallback. With no pair, the collector
reads 256 documents, including eight before the global merge. The
fixtures check read order, candidate limits and grouped results against
a document scan. The first table switches sampling alone.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sample_only_query_seven | 6,635.50 | 6,619.88 | 1.002 |
| sample_only_query_eight | 7,406.25 | 14,098.88 | 1.000 |
| sample_only_query_nine | 8,270.75 | 8,291.75 | 0.999 |
| sample_only_query_first | 120,239.50 | 120,375.12 | 0.999 |
| sample_only_query_eighth | 119,546.88 | 119,869.88 | 1.000 |
| sample_only_query_fallback | 95,958.25 | 96,119.75 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sample_query_seven | 6,671.88 | 6,656.25 | 1.001 |
| sample_query_eight | 7,218.75 | 7,250.00 | 1.000 |
| sample_query_nine | 8,468.75 | 8,515.50 | 0.996 |
| sample_query_first | 119,885.38 | 120,296.88 | 1.000 |
| sample_query_eighth | 120,270.75 | 120,234.38 | 1.000 |
| sample_query_fallback | 97,286.38 | 97,312.50 | 1.000 |

Across the six sampling-only queries the ratios were 0.999–1.002 in
the full suite and 0.999–1.002 in [seven focused repeats](sample-replay.txt).
The [component report](sample.md) compares the original sampling runs
and shows how to inspect the inline code.

## String bins and checked counts

The [posting collector](../../crates/kasumi-query/src/group_counts/runs.rs)
uses the existing [histogram arithmetic](../../crates/kasumi-query/makoto/histogram/README.md#grouped-run-totals).
Each remaining ID can increment at most one of 66 slots. Each count
accumulator uses checked addition. An exact sum of
`u64::MAX` succeeds. Overflow returns the same error as Rust and stops
before changing the failing alias. [The focused comparison](totals.md)
includes a second set of seven runs and an assembly check.

### Increment and checked sum

[The scalar cases](../../crates/kasumi-query/src/group_counts/runs/accumulation.rs)
repeat 4,096 inputs 32 times per batch. The last valid increment starts
one below the maximum. Checked sums include a wide input, the maximum
result, the first unrepresentable result and a mix of eight pairs.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_increment_zero | 0.41 | 0.41 | 1.001 |
| totals_increment_ordinary | 1.09 | 1.09 | 1.000 |
| totals_increment_limit | 0.41 | 0.41 | 1.000 |
| totals_increment_mixed | 0.41 | 0.41 | 1.000 |
| totals_checked_zero | 0.43 | 0.42 | 1.000 |
| totals_checked_ordinary | 0.44 | 0.44 | 1.000 |
| totals_checked_wide | 0.43 | 0.43 | 1.000 |
| totals_checked_limit | 0.43 | 0.43 | 1.000 |
| totals_checked_overflow | 0.43 | 0.43 | 1.000 |
| totals_checked_mixed | 0.42 | 0.42 | 1.000 |

### Count aliases and string records

Each alias operation initializes one, four or eight accumulators, calls
`add_count` and reports every count and the error flag. The error cases
overflow on alias one, five or eight. Each batch contains 4,096 calls.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_alias_single | 24.85 | 24.61 | 1.006 |
| totals_alias_four | 32.34 | 32.32 | 0.999 |
| totals_alias_eight | 62.55 | 62.96 | 1.002 |
| totals_alias_zero | 62.26 | 62.54 | 0.999 |
| totals_alias_limit | 62.80 | 62.63 | 1.001 |
| totals_alias_first | 83.25 | 83.21 | 1.001 |
| totals_alias_middle | 85.78 | 86.19 | 0.999 |
| totals_alias_last | 86.68 | 86.94 | 0.999 |

Each record operation visits 64 values against four borrowed names and
returns all counts and the deferred admission mask. Unknown strings
exercise the miss path. The mixed input also includes a Boolean, the
empty string and a Japanese name. Each batch contains 256 operations.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_record_plain_string | 812.34 | 813.48 | 1.000 |
| totals_record_ranked_string | 814.86 | 814.05 | 1.000 |
| totals_record_plain_missing | 575.85 | 575.85 | 1.000 |
| totals_record_ranked_missing | 302.08 | 302.09 | 1.001 |
| totals_record_plain_null | 281.09 | 281.17 | 1.000 |
| totals_record_ranked_null | 281.49 | 282.15 | 1.000 |
| totals_record_plain_unknown | 692.95 | 692.06 | 1.000 |
| totals_record_ranked_unknown | 689.86 | 690.10 | 1.000 |
| totals_record_plain_mixed | 686.28 | 686.85 | 1.000 |
| totals_record_ranked_mixed | 685.06 | 684.16 | 1.000 |

### Grouped count walks

[These walks](../../crates/kasumi-query/src/group_counts/runs/totals.rs)
call `collect_runs` four times per batch. The first two tables switch
the increment in `StringBins::record` and the additions in `collect_mixed`
separately. Both operations require mixed postings with a dictionary.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_bin_walk_plain | 29,020.75 | 29,078.12 | 1.000 |
| totals_bin_walk_aliases | 29,156.12 | 29,203.12 | 1.000 |
| totals_bin_walk_sparse | 24,130.25 | 24,078.12 | 0.999 |
| totals_bin_walk_high | 26,823.00 | 26,817.62 | 1.001 |
| totals_bin_walk_low | 26,265.62 | 26,260.50 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_mixed_walk_plain | 29,088.62 | 29,098.88 | 1.001 |
| totals_mixed_walk_aliases | 29,156.25 | 29,104.12 | 1.001 |
| totals_mixed_walk_sparse | 23,770.75 | 23,703.12 | 1.000 |
| totals_mixed_walk_high | 26,343.75 | 26,354.25 | 1.001 |
| totals_mixed_walk_low | 26,437.50 | 26,510.50 | 1.000 |

Switching just the run additions also covers clustered seeds and
fallback without a dictionary. The last table switches all grouped
operations. The clustered walk measured 1.035× with all operations
switched and 1.001× with just the run addition switched.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_run_walk_clustered | 6,989.50 | 7,000.12 | 1.001 |
| totals_run_walk_short | 2,260.50 | 2,255.12 | 0.999 |
| totals_run_walk_plain | 29,151.00 | 29,093.88 | 1.000 |
| totals_run_walk_aliases | 29,046.75 | 29,098.88 | 0.999 |
| totals_run_walk_sparse | 24,052.00 | 24,125.00 | 1.000 |
| totals_run_walk_high | 26,536.50 | 26,453.25 | 0.998 |
| totals_run_walk_low | 26,265.50 | 26,281.25 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_walk_clustered | 8,385.50 | 7,750.12 | 1.035 |
| totals_walk_short | 4,994.88 | 4,968.75 | 1.003 |
| totals_walk_plain | 28,953.12 | 28,989.62 | 1.001 |
| totals_walk_aliases | 34,817.75 | 39,802.12 | 1.000 |
| totals_walk_sparse | 24,140.62 | 24,125.00 | 1.001 |
| totals_walk_high | 26,276.00 | 26,239.62 | 1.000 |
| totals_walk_low | 26,411.38 | 26,375.00 | 0.999 |

### Complete queries with checked counts

[Each batch](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/totals.rs)
runs four grouped queries on 4,096 resident documents. The fixtures
check the read sequence and compare results with a document scan.
The tables switch the bin increment, mixed additions, run additions
and all grouped operations respectively.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_bin_query_plain | 98,624.88 | 98,218.75 | 1.000 |
| totals_bin_query_aliases | 110,500.00 | 110,609.38 | 1.001 |
| totals_bin_query_top | 83,781.25 | 83,645.75 | 0.999 |
| totals_bin_query_bottom | 83,796.88 | 84,531.12 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_mixed_query_plain | 97,635.38 | 97,604.25 | 0.999 |
| totals_mixed_query_aliases | 109,817.75 | 110,458.25 | 1.000 |
| totals_mixed_query_top | 83,390.50 | 83,239.50 | 1.001 |
| totals_mixed_query_bottom | 83,119.88 | 83,109.38 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_run_query_plain | 98,687.50 | 99,385.38 | 0.998 |
| totals_run_query_aliases | 109,244.75 | 109,849.00 | 1.001 |
| totals_run_query_top | 84,150.88 | 83,781.25 | 0.999 |
| totals_run_query_bottom | 83,088.62 | 83,395.88 | 1.000 |
| totals_run_query_clustered | 51,005.12 | 50,697.88 | 1.001 |
| totals_run_query_short | 11,781.25 | 11,791.75 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| totals_query_plain | 98,442.75 | 98,442.75 | 1.000 |
| totals_query_aliases | 109,781.25 | 110,026.00 | 1.000 |
| totals_query_top | 84,031.38 | 83,906.25 | 1.001 |
| totals_query_bottom | 83,447.88 | 83,427.00 | 1.000 |
| totals_query_clustered | 50,843.75 | 50,875.12 | 0.999 |
| totals_query_short | 11,692.75 | 11,671.88 | 1.002 |

Across the 14 isolated comparisons the ratios were 0.998–1.001
in the full suite and 0.998–1.001 in [seven repeats](totals-replay.txt).
The six queries switching all grouped operations measured 0.999–1.002
and 0.999–1.003.

## Deferred string ordinals

After charging groups already in the map, the [posting collector](../../crates/kasumi-query/src/group_counts/runs.rs)
ranks the strings that still have positive counts. Under `makoto-counts`,
[Makoto](../../crates/kasumi-query/makoto/ordinal/README.md) tests the
count, advances the output position and decides whether to partition.
The [component report](ordinal.md) compares these results with seven
focused repeats and examines the benchmark executable.

### Nonempty counts, output positions and rank cutoffs

[Scalar fixtures](../../crates/kasumi-query/src/group_counts/runs/ordinal/kernels.rs)
repeat 4,096 inputs 32 times. The total increment leaves positions
of 64 or more unchanged. The slot increment uses a valid position,
as it does after a successful store. Four cutoff fixtures hold the
page limit at five and vary the number of nonempty strings around it.
The mixed fixture also tests zero and maximum limits.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| ordinal_nonempty_zero | 0.42 | 0.42 | 1.000 |
| ordinal_nonempty_one | 0.43 | 0.42 | 1.000 |
| ordinal_nonempty_max | 0.42 | 0.42 | 1.000 |
| ordinal_nonempty_mixed | 1.12 | 1.12 | 1.000 |
| ordinal_advance_first | 0.42 | 0.42 | 1.000 |
| ordinal_advance_last | 0.42 | 0.42 | 1.001 |
| ordinal_advance_full | 0.42 | 0.42 | 1.000 |
| ordinal_advance_mixed | 0.43 | 0.44 | 1.000 |
| ordinal_slot_first | 0.41 | 0.41 | 1.000 |
| ordinal_slot_middle | 0.42 | 0.42 | 1.000 |
| ordinal_slot_last | 0.41 | 0.46 | 1.000 |
| ordinal_slot_mixed | 0.42 | 0.42 | 1.000 |
| ordinal_partition_empty | 0.42 | 0.42 | 1.000 |
| ordinal_partition_below | 0.84 | 0.84 | 1.000 |
| ordinal_partition_equal | 0.40 | 0.40 | 1.000 |
| ordinal_partition_above | 0.40 | 0.40 | 1.000 |
| ordinal_partition_mixed | 0.40 | 0.40 | 1.001 |

The C cases measure the total exports, including the external call.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| ordinal_c_nonempty_zero | 0.42 | 0.93 | 0.457 |
| ordinal_c_nonempty_one | 0.42 | 0.92 | 0.457 |
| ordinal_c_nonempty_max | 1.12 | 1.24 | 0.830 |
| ordinal_c_nonempty_mixed | 0.42 | 0.93 | 0.457 |
| ordinal_c_advance_first | 0.71 | 1.22 | 0.626 |
| ordinal_c_advance_last | 0.42 | 0.92 | 0.457 |
| ordinal_c_advance_full | 0.43 | 0.93 | 0.460 |
| ordinal_c_advance_mixed | 0.42 | 0.93 | 0.458 |
| ordinal_c_partition_empty | 1.13 | 1.25 | 0.899 |
| ordinal_c_partition_below | 0.41 | 0.92 | 0.435 |
| ordinal_c_partition_equal | 0.41 | 0.93 | 0.435 |
| ordinal_c_partition_above | 0.43 | 0.93 | 0.451 |
| ordinal_c_partition_mixed | 0.43 | 0.92 | 0.469 |

### Collecting string ordinals

[Collection and selection](../../crates/kasumi-query/src/group_counts/runs/ordinal/selection.rs)
return the stack buffer and its live length. Each collection batch
scans 256 dictionaries 16 times. Absent has zero entries. All other
dictionaries have 64 entries, including the all-zero case. The sparse
case keeps four strings and the sampled case has eight cleared slots.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| ordinal_collect_absent | 7.40 | 7.40 | 1.000 |
| ordinal_collect_empty | 22.63 | 22.65 | 0.999 |
| ordinal_collect_sparse | 24.26 | 24.22 | 1.001 |
| ordinal_collect_sampled | 38.20 | 38.41 | 1.000 |
| ordinal_collect_alternating | 42.26 | 42.22 | 1.000 |
| ordinal_collect_ties | 40.86 | 40.83 | 1.000 |
| ordinal_collect_full | 41.37 | 41.01 | 1.000 |
| ordinal_collect_mixed | 144.35 | 145.12 | 1.001 |

For the mixed inputs the paired ratio was 1.001 in the full
suite and 1.064 in the repeat. The [previous build](ordinal.md) used the
same loop in both arms. Treat differences here with caution.

### Selecting deferred winners

Selection runs the 256 dictionaries four times per batch. The first
table switches collection alone, the second switches the cutoff alone
and the third switches all grouped operations, including tie priorities.
The below, equal and above cases use limits 31, 32 and 33 with 32
eligible ordinals. Only the first requires a pivot.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| ordinal_only_winners_empty | 32.88 | 32.84 | 1.001 |
| ordinal_only_winners_sparse | 68.60 | 68.62 | 0.999 |
| ordinal_only_winners_sampled | 878.93 | 880.43 | 0.999 |
| ordinal_only_winners_ties | 1,071.15 | 1,067.08 | 1.000 |
| ordinal_only_winners_reverse | 1,391.05 | 1,393.53 | 1.000 |
| ordinal_only_winners_below | 245.14 | 245.77 | 1.000 |
| ordinal_only_winners_equal | 54.85 | 54.85 | 1.000 |
| ordinal_only_winners_above | 58.65 | 76.86 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| ordinal_partition_winners_empty | 32.72 | 32.76 | 1.002 |
| ordinal_partition_winners_sparse | 68.56 | 68.87 | 1.000 |
| ordinal_partition_winners_sampled | 877.62 | 876.83 | 1.000 |
| ordinal_partition_winners_ties | 1,070.58 | 1,062.42 | 1.000 |
| ordinal_partition_winners_reverse | 1,393.35 | 1,393.35 | 1.000 |
| ordinal_partition_winners_below | 246.13 | 246.05 | 1.000 |
| ordinal_partition_winners_equal | 56.60 | 57.19 | 1.000 |
| ordinal_partition_winners_above | 56.03 | 55.99 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| ordinal_winners_empty | 32.92 | 32.94 | 1.000 |
| ordinal_winners_sparse | 68.32 | 68.32 | 1.001 |
| ordinal_winners_sampled | 879.07 | 877.44 | 1.000 |
| ordinal_winners_ties | 1,058.45 | 1,056.95 | 1.000 |
| ordinal_winners_reverse | 1,394.73 | 1,403.63 | 1.000 |
| ordinal_winners_below | 250.79 | 253.70 | 1.000 |
| ordinal_winners_equal | 54.97 | 54.93 | 1.000 |
| ordinal_winners_above | 54.83 | 54.87 | 1.000 |

### Complete queries with deferred strings

[The resident queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/ordinal.rs)
run four requests per batch, selecting 256 of 4,096 documents.
With the limit fixed at five, the first four requests leave zero,
four, five and six eligible strings after draining retained groups.
The final two leave 60 and use opposite tie orders. Untimed assertions
check the observed length and cutoff, the response against a document
scan, group budget failures and cancellation.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| ordinal_only_query_empty | 75,890.62 | 75,916.62 | 1.000 |
| ordinal_only_query_below | 78,380.25 | 78,442.75 | 1.001 |
| ordinal_only_query_equal | 79,078.12 | 78,968.75 | 0.999 |
| ordinal_only_query_above | 79,005.25 | 79,270.88 | 0.999 |
| ordinal_only_query_forward | 84,005.12 | 84,062.50 | 1.000 |
| ordinal_only_query_reverse | 84,437.50 | 84,036.38 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| ordinal_partition_query_empty | 75,791.62 | 75,776.00 | 1.000 |
| ordinal_partition_query_below | 78,213.62 | 78,520.88 | 1.000 |
| ordinal_partition_query_equal | 79,291.75 | 79,229.25 | 1.000 |
| ordinal_partition_query_above | 79,484.25 | 79,593.75 | 0.999 |
| ordinal_partition_query_forward | 85,260.38 | 86,348.88 | 0.999 |
| ordinal_partition_query_reverse | 97,140.62 | 86,286.50 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| ordinal_query_empty | 76,161.50 | 76,588.62 | 0.999 |
| ordinal_query_below | 78,411.62 | 78,385.50 | 0.999 |
| ordinal_query_equal | 79,375.00 | 79,265.62 | 1.001 |
| ordinal_query_above | 79,531.25 | 79,562.50 | 1.001 |
| ordinal_query_forward | 84,562.50 | 84,677.00 | 1.000 |
| ordinal_query_reverse | 84,739.62 | 84,760.38 | 1.001 |

The ratios across the twelve isolated comparisons were 0.999–1.001
in the full suite and 0.999–1.001 in [seven focused runs](ordinal-replay.txt).
Switching all grouped operations gave 0.999–1.001 and 0.999–1.001.

## Ordered ID pages

[OrderedRunIds::from_page](../../crates/kasumi-query/src/group_counts/runs.rs)
can gather borrowed IDs into a vector if the prepaid workspace covers
the allocation. The [Makoto predicates](../../crates/kasumi-query/makoto/request/README.md#ordered-id-pages)
admit an exact fit and choose the small sort through 1,024 IDs.
The [focused report](runpage.md) includes both sets of seven runs.

### Allowance and sort decisions

Each batch processes 4,096 inputs 32 times. The allowance tests include
an 8,256-byte charge against zero, 8,255 and 8,256 bytes. The sort tests
include 1,023, 1,024 and 1,025 IDs. Both include empty, full-width and
mixed inputs. First compare the inline bindings, then the separately
compiled C functions against inline Rust.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_prepaid_empty | 0.41 | 0.40 | 1.000 |
| runpage_prepaid_zero | 0.40 | 0.40 | 1.000 |
| runpage_prepaid_short | 0.53 | 0.42 | 1.001 |
| runpage_prepaid_exact | 0.40 | 0.40 | 1.000 |
| runpage_prepaid_wide | 0.40 | 0.40 | 1.000 |
| runpage_prepaid_mixed | 0.40 | 0.40 | 1.000 |
| runpage_sort_empty | 0.42 | 0.42 | 1.000 |
| runpage_sort_below | 0.58 | 0.42 | 1.000 |
| runpage_sort_equal | 0.42 | 0.43 | 0.999 |
| runpage_sort_above | 1.12 | 1.12 | 1.000 |
| runpage_sort_wide | 0.42 | 0.46 | 1.000 |
| runpage_sort_mixed | 1.05 | 0.77 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_c_prepaid_empty | 0.40 | 0.92 | 0.434 |
| runpage_c_prepaid_zero | 0.66 | 0.94 | 0.626 |
| runpage_c_prepaid_short | 0.46 | 0.96 | 0.468 |
| runpage_c_prepaid_exact | 1.16 | 1.25 | 0.887 |
| runpage_c_prepaid_wide | 0.40 | 0.92 | 0.432 |
| runpage_c_prepaid_mixed | 0.40 | 0.92 | 0.430 |
| runpage_c_sort_empty | 0.44 | 0.93 | 0.471 |
| runpage_c_sort_below | 0.63 | 0.93 | 0.649 |
| runpage_c_sort_equal | 0.42 | 0.93 | 0.458 |
| runpage_c_sort_above | 0.42 | 0.92 | 0.458 |
| runpage_c_sort_wide | 0.43 | 0.92 | 0.459 |
| runpage_c_sort_mixed | 0.42 | 0.93 | 0.459 |

### Workspace charge and admission

[These batches](../../crates/kasumi-query/src/group_counts/request/runpage.rs)
include 4,096 checked size calculations and return the admission result
or the allocation error. Increasing the count from 1,024 to 1,025 raises
the charge from 8,256 to 16,448 bytes. The last three fixed sizes test
the largest representable charge, overflow when rounding up and overflow
in the initial multiplication. No vector is allocated.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_quote_empty | 2.19 | 2.20 | 1.000 |
| runpage_quote_short | 2.53 | 2.55 | 1.000 |
| runpage_quote_exact | 2.48 | 2.48 | 1.000 |
| runpage_quote_rounded | 2.49 | 2.49 | 1.000 |
| runpage_quote_last | 5.42 | 5.41 | 1.000 |
| runpage_quote_power | 27.86 | 27.78 | 1.000 |
| runpage_quote_multiply | 27.80 | 27.74 | 1.000 |
| runpage_quote_mixed | 9.01 | 9.04 | 1.002 |

### Constructing the page

[Construction](../../crates/kasumi-query/src/group_counts/runs/runpage.rs)
starts from prepared postings. Each operation includes the iterator
clone, admission and, on success, allocation, gathering, cancellation
checks and sorting. The tables switch the allowance alone, the sort
cutoff alone and both together. Zero and short allowances decline
before sorting. The refill case covers 2,048 IDs over 129 postings.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_prepaid_build_empty | 40.49 | 40.74 | 1.001 |
| runpage_prepaid_build_zero | 11.72 | 11.74 | 1.000 |
| runpage_prepaid_build_short | 11.74 | 11.70 | 1.000 |
| runpage_prepaid_build_single | 750.25 | 759.44 | 0.999 |
| runpage_prepaid_build_below | 43,630.19 | 43,606.81 | 1.000 |
| runpage_prepaid_build_equal | 43,138.00 | 43,223.94 | 0.999 |
| runpage_prepaid_build_above | 93,270.75 | 93,322.75 | 1.000 |
| runpage_prepaid_build_refill | 215,583.00 | 215,239.75 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_sort_build_empty | 40.39 | 40.53 | 0.999 |
| runpage_sort_build_single | 732.26 | 733.64 | 0.999 |
| runpage_sort_build_below | 43,947.94 | 43,992.19 | 1.000 |
| runpage_sort_build_equal | 43,770.81 | 43,716.12 | 1.000 |
| runpage_sort_build_above | 92,927.00 | 92,656.25 | 1.001 |
| runpage_sort_build_refill | 218,646.00 | 221,708.50 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_build_empty | 40.38 | 40.23 | 0.999 |
| runpage_build_zero | 11.72 | 11.71 | 1.000 |
| runpage_build_short | 11.74 | 11.71 | 1.000 |
| runpage_build_single | 745.28 | 744.79 | 1.001 |
| runpage_build_below | 44,593.75 | 43,289.06 | 1.001 |
| runpage_build_equal | 43,315.12 | 43,273.44 | 1.000 |
| runpage_build_above | 93,052.00 | 93,552.25 | 1.000 |
| runpage_build_refill | 218,552.00 | 218,541.50 | 1.000 |

### Complete queries using the page

[Two requests per batch](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/runpage.rs)
select 9, 256, 1,023, 1,024, 1,025 or 1,280 of 16,384 documents.
Untimed checks verify the sort path, the order of reads after the first
eight samples, results against a scan, candidate limits and cancellation.
The tables switch the allowance alone, the cutoff alone and all grouped
operations.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_prepaid_query_nine | 6,896.00 | 6,885.25 | 0.999 |
| runpage_prepaid_query_mixed | 106,646.00 | 106,552.00 | 1.002 |
| runpage_prepaid_query_below | 371,843.50 | 371,770.75 | 1.000 |
| runpage_prepaid_query_edge | 367,687.75 | 368,416.75 | 1.000 |
| runpage_prepaid_query_above | 421,291.50 | 426,239.50 | 1.000 |
| runpage_prepaid_query_paged | 517,395.75 | 519,072.75 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_sort_query_nine | 6,917.00 | 6,927.25 | 1.003 |
| runpage_sort_query_mixed | 107,250.00 | 107,219.00 | 0.997 |
| runpage_sort_query_below | 369,968.75 | 373,760.50 | 1.000 |
| runpage_sort_query_edge | 370,510.50 | 373,781.00 | 0.998 |
| runpage_sort_query_above | 423,895.75 | 419,760.50 | 1.001 |
| runpage_sort_query_paged | 530,468.75 | 533,052.00 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| runpage_query_nine | 6,979.25 | 6,968.75 | 0.997 |
| runpage_query_mixed | 107,791.75 | 107,270.75 | 1.000 |
| runpage_query_below | 371,885.25 | 370,031.25 | 1.002 |
| runpage_query_edge | 370,958.50 | 371,000.00 | 0.999 |
| runpage_query_above | 419,364.25 | 429,583.50 | 0.995 |
| runpage_query_paged | 519,583.50 | 518,458.25 | 1.002 |

Across the twelve isolated query comparisons the ratios were
0.997–1.003 in the full suite and 0.999–1.001 in the
[focused repeat](runpage-replay.txt). Switching all grouped operations
gave 0.995–1.002 and 0.999–1.001.

## Sparse range eligibility

[`Structured::sparse_run_postings`](../../crates/kasumi-query/src/structured.rs)
can use a small range of disjoint scalar postings directly. The
[Makoto functions](../../crates/kasumi-query/makoto/sparse/README.md)
compute the cutoff once, decide whether a single posting qualifies,
check cumulative row counts and test the final average posting size.
The [focused report](sparse.md) compares the two sets of seven runs.

### Four sparse range decisions

Each [batch](../../crates/kasumi-query/src/structured/sparse/kernels.rs)
visits 4,096 inputs 32 times. The first table measures the inline
functions. The second compares separately compiled C exports with inline
Rust. The cutoff rounds up after division by eight, including at the
maximum word. One row fails the single test. Cumulative equality stops
a walk. For three values, a total of five rows fails the final test
and six or seven pass.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_cutoff_above | 0.40 | 0.40 | 1.000 |
| sparse_cutoff_below | 0.41 | 0.41 | 1.001 |
| sparse_cutoff_exact | 0.40 | 0.40 | 1.000 |
| sparse_cutoff_mixed | 0.40 | 0.40 | 1.000 |
| sparse_cutoff_wide | 0.41 | 0.41 | 0.999 |
| sparse_cutoff_zero | 0.42 | 0.42 | 1.000 |
| sparse_single_below | 0.47 | 0.47 | 0.999 |
| sparse_single_equal | 0.47 | 0.48 | 1.000 |
| sparse_single_mixed | 0.50 | 0.53 | 1.000 |
| sparse_single_one | 0.47 | 0.47 | 1.001 |
| sparse_single_two | 0.47 | 0.47 | 1.000 |
| sparse_single_wide | 0.47 | 0.47 | 0.999 |
| sparse_below_above | 0.40 | 0.40 | 1.000 |
| sparse_below_equal | 0.43 | 0.42 | 1.002 |
| sparse_below_less | 0.40 | 0.40 | 1.000 |
| sparse_below_mixed | 0.40 | 0.40 | 1.000 |
| sparse_below_wide | 0.40 | 0.40 | 1.000 |
| sparse_below_zero | 0.40 | 0.40 | 1.000 |
| sparse_multiple_empty | 0.45 | 0.45 | 1.000 |
| sparse_multiple_even | 0.49 | 0.49 | 1.000 |
| sparse_multiple_mixed | 0.48 | 0.48 | 1.000 |
| sparse_multiple_odd | 0.46 | 0.45 | 1.001 |
| sparse_multiple_thin | 0.45 | 0.45 | 0.999 |
| sparse_multiple_wide | 0.54 | 0.49 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_c_cutoff_above | 0.40 | 0.92 | 0.435 |
| sparse_c_cutoff_below | 0.40 | 0.93 | 0.436 |
| sparse_c_cutoff_exact | 0.40 | 0.92 | 0.435 |
| sparse_c_cutoff_mixed | 0.41 | 0.92 | 0.437 |
| sparse_c_cutoff_wide | 0.40 | 0.93 | 0.435 |
| sparse_c_cutoff_zero | 0.40 | 0.92 | 0.435 |
| sparse_c_single_below | 0.49 | 0.93 | 0.508 |
| sparse_c_single_equal | 0.47 | 0.93 | 0.505 |
| sparse_c_single_mixed | 0.47 | 0.93 | 0.505 |
| sparse_c_single_one | 0.47 | 0.92 | 0.505 |
| sparse_c_single_two | 0.47 | 0.92 | 0.505 |
| sparse_c_single_wide | 0.47 | 0.92 | 0.506 |
| sparse_c_below_above | 0.63 | 0.94 | 0.629 |
| sparse_c_below_equal | 0.42 | 0.94 | 0.445 |
| sparse_c_below_less | 0.56 | 0.92 | 0.575 |
| sparse_c_below_mixed | 0.41 | 0.93 | 0.438 |
| sparse_c_below_wide | 0.43 | 0.92 | 0.464 |
| sparse_c_below_zero | 0.40 | 0.92 | 0.431 |
| sparse_c_multiple_empty | 0.48 | 0.93 | 0.523 |
| sparse_c_multiple_even | 0.47 | 0.93 | 0.505 |
| sparse_c_multiple_mixed | 0.45 | 0.92 | 0.488 |
| sparse_c_multiple_odd | 0.46 | 0.94 | 0.494 |
| sparse_c_multiple_thin | 0.80 | 0.96 | 0.769 |
| sparse_c_multiple_wide | 0.46 | 0.93 | 0.490 |

### Sparse posting walks

[Walks](../../crates/kasumi-query/src/structured/sparse/walks.rs)
include the seek, iterator reservation, cancellation checks and
construction of the first page when admitted. The first four tables
switch one decision at a time. The last switches all four. Each
comparison reaches its named decision. A batch has 256 walks for
small ranges or 16 walks across 129 postings.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_cutoff_walk_early | 170.82 | 171.06 | 1.000 |
| sparse_cutoff_walk_edge | 162.44 | 162.68 | 1.000 |
| sparse_cutoff_walk_even | 163.09 | 163.65 | 1.001 |
| sparse_cutoff_walk_late | 2,545.56 | 2,546.88 | 0.999 |
| sparse_cutoff_walk_odd | 167.15 | 166.02 | 1.000 |
| sparse_cutoff_walk_one | 100.59 | 100.91 | 1.001 |
| sparse_cutoff_walk_pair | 100.59 | 100.75 | 0.999 |
| sparse_cutoff_walk_refill | 1,330.72 | 1,333.38 | 1.000 |
| sparse_cutoff_walk_round | 193.20 | 192.95 | 1.003 |
| sparse_cutoff_walk_single_edge | 102.54 | 101.73 | 1.002 |
| sparse_cutoff_walk_single_round | 101.24 | 101.24 | 1.001 |
| sparse_cutoff_walk_thin | 152.59 | 151.77 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_single_walk_one | 100.42 | 100.75 | 0.996 |
| sparse_single_walk_pair | 100.83 | 100.59 | 1.002 |
| sparse_single_walk_single_edge | 100.59 | 101.07 | 0.997 |
| sparse_single_walk_single_round | 101.23 | 101.15 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_below_walk_early | 167.64 | 168.13 | 1.000 |
| sparse_below_walk_edge | 386.64 | 392.74 | 0.999 |
| sparse_below_walk_even | 162.27 | 162.19 | 0.999 |
| sparse_below_walk_late | 1,601.59 | 1,403.66 | 1.000 |
| sparse_below_walk_odd | 163.82 | 164.47 | 1.001 |
| sparse_below_walk_refill | 2,618.47 | 2,622.38 | 0.999 |
| sparse_below_walk_round | 197.59 | 199.87 | 1.001 |
| sparse_below_walk_thin | 149.58 | 150.80 | 0.997 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_multiple_walk_even | 174.72 | 210.69 | 1.001 |
| sparse_multiple_walk_odd | 163.49 | 163.17 | 1.001 |
| sparse_multiple_walk_refill | 1,342.47 | 1,338.53 | 0.999 |
| sparse_multiple_walk_round | 195.80 | 202.96 | 1.000 |
| sparse_multiple_walk_thin | 151.69 | 151.37 | 1.003 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_walk_early | 170.00 | 170.73 | 0.997 |
| sparse_walk_edge | 163.82 | 164.39 | 0.999 |
| sparse_walk_even | 164.06 | 163.98 | 1.002 |
| sparse_walk_late | 1,309.91 | 1,315.09 | 0.999 |
| sparse_walk_odd | 162.92 | 162.68 | 1.003 |
| sparse_walk_one | 100.67 | 101.24 | 0.997 |
| sparse_walk_pair | 100.99 | 100.99 | 1.001 |
| sparse_walk_refill | 1,332.03 | 1,330.75 | 1.000 |
| sparse_walk_round | 193.60 | 194.09 | 0.998 |
| sparse_walk_single_edge | 100.83 | 100.91 | 0.995 |
| sparse_walk_single_round | 102.70 | 101.97 | 1.005 |
| sparse_walk_thin | 362.14 | 359.62 | 1.001 |

The same eight IDs reach the limit at a collection size of 64 and
qualify at 65. At 258 IDs the corresponding sizes are 2,064 and
2,065. The 129th posting forces a refill on consumption of the
accepted page. The harness checks the borrowed IDs' posting addresses
outside the timing loop.

### Complete sparse range queries

[Resident fixtures](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/sparse.rs)
issue two grouped requests per batch over 4,097 indexed documents.
The cutoff is 513. The early fallback case stops the sparse walk
at 528 matches in 33 postings and the ordinary path still enforces
the candidate cap over all 640 matches. The tables switch the cutoff,
single test, cumulative test, final density test and all grouped
operations, respectively.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_cutoff_query_above | 178,875.00 | 180,250.00 | 1.000 |
| sparse_cutoff_query_below | 199,822.75 | 200,583.25 | 1.002 |
| sparse_cutoff_query_early | 207,041.75 | 207,896.00 | 0.998 |
| sparse_cutoff_query_edge | 185,208.25 | 180,677.25 | 0.999 |
| sparse_cutoff_query_exact | 136,052.00 | 135,572.75 | 0.999 |
| sparse_cutoff_query_one | 2,125.00 | 2,125.00 | 0.995 |
| sparse_cutoff_query_paged | 126,416.75 | 126,093.50 | 0.999 |
| sparse_cutoff_query_pair | 56,177.00 | 56,343.50 | 1.001 |
| sparse_cutoff_query_rounded | 132,958.25 | 132,823.00 | 0.998 |
| sparse_cutoff_query_thin | 62,833.25 | 62,812.50 | 1.001 |
| sparse_cutoff_query_two | 2,500.00 | 2,500.00 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_single_query_exact | 134,187.50 | 134,000.00 | 0.999 |
| sparse_single_query_one | 5,104.00 | 5,083.50 | 1.004 |
| sparse_single_query_rounded | 132,875.00 | 132,583.25 | 1.002 |
| sparse_single_query_two | 2,521.00 | 2,521.00 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_below_query_above | 179,229.25 | 178,385.50 | 1.004 |
| sparse_below_query_below | 177,208.25 | 177,479.25 | 1.001 |
| sparse_below_query_early | 215,145.75 | 209,052.25 | 1.002 |
| sparse_below_query_edge | 180,458.50 | 181,010.50 | 0.995 |
| sparse_below_query_paged | 131,104.25 | 130,864.50 | 1.002 |
| sparse_below_query_pair | 56,395.75 | 56,552.00 | 1.000 |
| sparse_below_query_thin | 61,531.25 | 61,531.25 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_multiple_query_below | 177,635.25 | 177,416.50 | 1.004 |
| sparse_multiple_query_paged | 127,114.75 | 127,072.75 | 1.000 |
| sparse_multiple_query_pair | 56,062.50 | 56,041.50 | 0.999 |
| sparse_multiple_query_thin | 61,583.25 | 61,562.50 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| sparse_query_above | 180,187.50 | 182,729.25 | 1.005 |
| sparse_query_below | 178,489.75 | 178,145.75 | 1.000 |
| sparse_query_early | 206,885.25 | 205,989.75 | 1.001 |
| sparse_query_edge | 178,677.25 | 178,843.75 | 1.002 |
| sparse_query_exact | 133,958.25 | 133,896.00 | 1.002 |
| sparse_query_one | 2,167.00 | 2,208.25 | 0.994 |
| sparse_query_paged | 126,760.50 | 127,000.25 | 1.000 |
| sparse_query_pair | 56,468.75 | 56,552.00 | 1.001 |
| sparse_query_rounded | 132,791.50 | 132,823.00 | 1.002 |
| sparse_query_thin | 61,729.00 | 61,802.25 | 0.998 |
| sparse_query_two | 2,500.00 | 2,500.00 | 1.000 |

Across 26 isolated query comparisons the paired ratios were
0.995–1.004 in the full suite and 0.997–1.003 in the
[focused repeat](sparse-replay.txt). Switching all grouped operations
gave 0.994–1.005 and 0.997–1.002.

## Grouped posting eligibility

[`Structured::group_postings`](../../crates/kasumi-query/src/structured.rs)
checks the match count, dictionary size and field kind before decoding
a key or opening a range cursor. The [Makoto functions](../../crates/kasumi-query/makoto/posting/README.md)
can reject the lookup at any of these steps. Sparse ranges use the same
dictionary check before reserving workspace. See the [focused report](posting.md)
for the case definitions and both sets of seven runs.

### Match bounds and field checks

The [scalar batches](../../crates/kasumi-query/src/structured/posting/kernels.rs)
repeat 4,096 inputs 32 times. A selection of 32 passes in collections
of 64 and 65. A selection of 33 fails in both. Dictionary size must
differ from the collection size. The field check includes conversion
from the Rust enum. The first table measures the inline bindings, the
second the separately compiled C exports against inline Rust.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_bounds_half | 1.17 | 1.17 | 1.000 |
| posting_bounds_mixed | 0.49 | 0.48 | 1.001 |
| posting_bounds_odd | 0.48 | 0.48 | 0.999 |
| posting_bounds_one | 0.50 | 0.51 | 0.999 |
| posting_bounds_over | 0.48 | 0.48 | 0.999 |
| posting_bounds_two | 0.49 | 0.52 | 0.999 |
| posting_bounds_wide | 0.48 | 0.48 | 0.999 |
| posting_repeated_above | 0.40 | 0.40 | 1.000 |
| posting_repeated_below | 0.40 | 0.40 | 1.001 |
| posting_repeated_empty | 0.40 | 0.40 | 1.000 |
| posting_repeated_equal | 0.40 | 0.40 | 1.000 |
| posting_repeated_mixed | 0.40 | 0.40 | 1.000 |
| posting_repeated_wide | 0.40 | 0.40 | 1.001 |
| posting_repeated_zero | 0.40 | 0.40 | 1.000 |
| posting_scalar_boolean | 0.41 | 0.42 | 0.970 |
| posting_scalar_decimal | 0.41 | 0.42 | 0.972 |
| posting_scalar_mixed | 0.46 | 0.46 | 1.014 |
| posting_scalar_number | 0.41 | 0.42 | 0.976 |
| posting_scalar_number_array | 0.43 | 0.42 | 0.983 |
| posting_scalar_string | 0.42 | 0.42 | 0.976 |
| posting_scalar_string_array | 0.41 | 0.42 | 0.971 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_c_bounds_half | 0.49 | 0.92 | 0.530 |
| posting_c_bounds_mixed | 0.52 | 0.92 | 0.542 |
| posting_c_bounds_odd | 0.49 | 0.92 | 0.530 |
| posting_c_bounds_one | 0.49 | 0.93 | 0.527 |
| posting_c_bounds_over | 0.49 | 0.92 | 0.527 |
| posting_c_bounds_two | 0.53 | 0.95 | 0.555 |
| posting_c_bounds_wide | 0.54 | 0.94 | 0.582 |
| posting_c_repeated_above | 0.54 | 0.93 | 0.584 |
| posting_c_repeated_below | 0.51 | 0.92 | 0.555 |
| posting_c_repeated_empty | 0.40 | 0.93 | 0.432 |
| posting_c_repeated_equal | 0.40 | 0.92 | 0.431 |
| posting_c_repeated_mixed | 0.40 | 0.93 | 0.433 |
| posting_c_repeated_wide | 0.40 | 0.94 | 0.432 |
| posting_c_repeated_zero | 0.40 | 0.92 | 0.431 |
| posting_c_scalar_boolean | 1.18 | 1.24 | 0.892 |
| posting_c_scalar_decimal | 0.42 | 0.93 | 0.449 |
| posting_c_scalar_mixed | 0.42 | 0.93 | 0.455 |
| posting_c_scalar_number | 0.41 | 0.93 | 0.445 |
| posting_c_scalar_number_array | 0.41 | 0.92 | 0.445 |
| posting_c_scalar_string | 0.41 | 0.93 | 0.445 |
| posting_c_scalar_string_array | 0.48 | 1.24 | 0.502 |

### Equality and range posting walks

[Walks](../../crates/kasumi-query/src/structured/posting/walks.rs)
start with a prepared index. They include a fresh workspace and the
planner call. The first three tables switch match bounds, dictionary
size and field kind respectively. The last switches all grouped
operations. Each batch runs 256 calls or 16 for the 129-posting
refill case. Tests drain the page and verify posting identity outside
the timing loop.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_bounds_walk_half | 116.86 | 117.43 | 1.005 |
| posting_bounds_walk_number_array | 44.11 | 42.32 | 1.044 |
| posting_bounds_walk_odd | 116.21 | 115.56 | 1.007 |
| posting_bounds_walk_one | 43.78 | 41.50 | 1.061 |
| posting_bounds_walk_over | 43.95 | 41.50 | 1.063 |
| posting_bounds_walk_range | 190.10 | 187.34 | 1.015 |
| posting_bounds_walk_range_over | 43.95 | 41.50 | 1.059 |
| posting_bounds_walk_refill | 1,031.25 | 1,028.66 | 1.004 |
| posting_bounds_walk_string_array | 105.79 | 99.04 | 1.064 |
| posting_bounds_walk_thin | 156.01 | 154.62 | 1.008 |
| posting_bounds_walk_two | 117.19 | 116.70 | 1.006 |
| posting_bounds_walk_unique | 43.87 | 41.34 | 1.059 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_repeated_walk_half | 117.43 | 116.70 | 1.006 |
| posting_repeated_walk_number_array | 44.19 | 42.32 | 1.046 |
| posting_repeated_walk_odd | 116.21 | 116.78 | 1.003 |
| posting_repeated_walk_range | 192.63 | 190.59 | 1.015 |
| posting_repeated_walk_refill | 2,256.53 | 2,252.62 | 1.003 |
| posting_repeated_walk_sparse_repeated | 217.53 | 224.44 | 1.003 |
| posting_repeated_walk_sparse_unique | 72.02 | 72.10 | 1.000 |
| posting_repeated_walk_string_array | 44.02 | 42.24 | 1.037 |
| posting_repeated_walk_thin | 158.20 | 156.41 | 1.008 |
| posting_repeated_walk_two | 119.39 | 118.16 | 1.010 |
| posting_repeated_walk_unique | 43.95 | 41.42 | 1.063 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_scalar_walk_half | 118.65 | 117.84 | 1.007 |
| posting_scalar_walk_number_array | 44.27 | 42.32 | 1.042 |
| posting_scalar_walk_odd | 118.57 | 136.40 | 1.010 |
| posting_scalar_walk_range | 189.78 | 187.42 | 1.017 |
| posting_scalar_walk_refill | 1,032.53 | 1,031.25 | 1.004 |
| posting_scalar_walk_string_array | 44.11 | 42.32 | 1.040 |
| posting_scalar_walk_thin | 159.83 | 158.53 | 1.007 |
| posting_scalar_walk_two | 257.81 | 246.83 | 1.011 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_walk_half | 118.73 | 117.68 | 1.009 |
| posting_walk_number_array | 43.95 | 42.16 | 1.042 |
| posting_walk_odd | 116.86 | 117.03 | 1.003 |
| posting_walk_one | 43.78 | 41.34 | 1.059 |
| posting_walk_over | 44.10 | 41.50 | 1.065 |
| posting_walk_range | 190.51 | 187.83 | 1.015 |
| posting_walk_range_over | 44.10 | 41.34 | 1.067 |
| posting_walk_refill | 1,041.69 | 1,039.06 | 1.004 |
| posting_walk_sparse_repeated | 208.90 | 206.22 | 1.000 |
| posting_walk_sparse_unique | 71.86 | 71.78 | 1.000 |
| posting_walk_string_array | 43.95 | 42.32 | 1.036 |
| posting_walk_thin | 156.57 | 155.27 | 1.006 |
| posting_walk_two | 118.90 | 118.00 | 1.005 |
| posting_walk_unique | 44.10 | 41.34 | 1.063 |

### Complete queries for grouped posting eligibility

[Resident fixtures](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/posting.rs)
run four requests per batch over 129 documents with distinct group
keys. The 16-match range takes the sparse path. The 17-match range
reaches the ordinary grouped posting checks. A unique field is rejected
at both entry points. Both array containment queries have four matches.
Untimed cases at 64 and 65 matches confirm that an earlier plan handles
those ranges. Their match bounds are measured in the walks above.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_bounds_query_equal | 17,656.25 | 17,635.38 | 1.001 |
| posting_bounds_query_number_array | 4,588.62 | 4,557.25 | 1.001 |
| posting_bounds_query_one | 1,791.62 | 1,770.75 | 1.001 |
| posting_bounds_query_range | 18,687.50 | 18,703.12 | 0.999 |
| posting_bounds_query_string_array | 4,744.75 | 4,744.75 | 0.999 |
| posting_bounds_query_thin | 4,302.12 | 4,328.25 | 1.000 |
| posting_bounds_query_two | 2,823.00 | 2,817.62 | 1.002 |
| posting_bounds_query_unique | 9,948.00 | 9,984.38 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_repeated_query_equal | 17,661.50 | 17,671.88 | 1.000 |
| posting_repeated_query_number_array | 4,672.00 | 4,666.75 | 1.000 |
| posting_repeated_query_range | 19,322.88 | 19,156.25 | 1.003 |
| posting_repeated_query_sparse | 16,562.50 | 16,588.50 | 1.001 |
| posting_repeated_query_string_array | 5,177.12 | 4,671.88 | 1.000 |
| posting_repeated_query_thin | 4,385.38 | 4,359.38 | 1.000 |
| posting_repeated_query_two | 2,833.38 | 2,833.50 | 1.000 |
| posting_repeated_query_unique | 9,921.88 | 9,880.12 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_scalar_query_equal | 17,276.00 | 17,302.00 | 1.002 |
| posting_scalar_query_number_array | 4,630.12 | 4,598.88 | 0.998 |
| posting_scalar_query_range | 18,656.25 | 18,651.00 | 0.999 |
| posting_scalar_query_string_array | 4,604.12 | 4,593.62 | 1.002 |
| posting_scalar_query_thin | 4,406.25 | 4,406.25 | 1.000 |
| posting_scalar_query_two | 2,864.62 | 2,864.50 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| posting_query_equal | 17,416.75 | 17,395.88 | 1.000 |
| posting_query_number_array | 10,593.75 | 10,546.88 | 1.000 |
| posting_query_one | 1,791.62 | 1,807.25 | 0.998 |
| posting_query_range | 18,786.50 | 18,807.25 | 0.999 |
| posting_query_sparse | 16,671.75 | 16,625.00 | 0.997 |
| posting_query_string_array | 4,671.88 | 4,666.62 | 1.000 |
| posting_query_thin | 4,333.38 | 4,333.50 | 1.000 |
| posting_query_two | 2,854.25 | 2,848.88 | 1.002 |
| posting_query_unique | 9,781.25 | 9,807.38 | 0.999 |

Across the 22 isolated query comparisons, ratios were 0.998–1.003
in the full suite and 0.997–1.003 in the [focused repeat](posting-replay.txt).
Switching all grouped operations gave 0.997–1.002 and 0.998–1.002.

## Grouped posting coverage

After [checking eligibility](#grouped-posting-eligibility),
[`Structured::group_postings`](../../crates/kasumi-query/src/structured.rs)
can use a scalar equality posting or a range of postings. One
[Makoto function](../../crates/kasumi-query/makoto/posting/README.md#coverage)
compares the posting length or range total with the candidate count.
A second stops the range when the number of postings exceeds half
that count. The [focused report](coverage.md) gives the inputs and
both sets of seven runs.

### Equality length, range cutoff and final count

These [scalar cases](../../crates/kasumi-query/src/structured/posting/kernels.rs)
use six fixed inputs and one mixed sequence per decision. Each batch
repeats 4,096 inputs 32 times. The first table uses the inline functions
selected by `makoto-counts`. The second calls generated C.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_equal_empty | 0.47 | 0.43 | 1.000 |
| coverage_equal_exact | 0.40 | 0.40 | 1.000 |
| coverage_equal_long | 0.41 | 0.40 | 1.000 |
| coverage_equal_mixed | 0.69 | 0.81 | 0.999 |
| coverage_equal_short | 0.40 | 0.40 | 1.000 |
| coverage_equal_two | 0.40 | 0.40 | 1.000 |
| coverage_equal_wide | 0.40 | 0.40 | 1.001 |
| coverage_cutoff_even | 0.46 | 0.46 | 1.002 |
| coverage_cutoff_excess | 0.49 | 0.46 | 1.000 |
| coverage_cutoff_limit | 0.46 | 0.47 | 0.999 |
| coverage_cutoff_mixed | 0.46 | 0.45 | 1.000 |
| coverage_cutoff_odd | 0.46 | 0.45 | 1.001 |
| coverage_cutoff_refill | 0.46 | 0.46 | 0.999 |
| coverage_cutoff_wide | 0.48 | 0.46 | 1.001 |
| coverage_final_empty | 1.13 | 1.13 | 1.000 |
| coverage_final_exact | 0.40 | 0.40 | 0.999 |
| coverage_final_full | 0.41 | 0.41 | 0.998 |
| coverage_final_long | 0.45 | 0.52 | 0.999 |
| coverage_final_mixed | 0.47 | 0.49 | 1.001 |
| coverage_final_short | 0.40 | 0.40 | 1.001 |
| coverage_final_wide | 0.40 | 0.40 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_c_equal_empty | 0.40 | 0.92 | 0.433 |
| coverage_c_equal_exact | 0.51 | 0.94 | 0.546 |
| coverage_c_equal_long | 0.44 | 0.93 | 0.478 |
| coverage_c_equal_mixed | 0.45 | 0.92 | 0.482 |
| coverage_c_equal_short | 0.59 | 0.93 | 0.641 |
| coverage_c_equal_two | 0.40 | 0.93 | 0.432 |
| coverage_c_equal_wide | 1.13 | 1.25 | 0.808 |
| coverage_c_cutoff_even | 0.45 | 0.92 | 0.488 |
| coverage_c_cutoff_excess | 0.46 | 0.92 | 0.500 |
| coverage_c_cutoff_limit | 1.17 | 1.25 | 0.921 |
| coverage_c_cutoff_mixed | 0.60 | 0.95 | 0.643 |
| coverage_c_cutoff_odd | 0.47 | 0.94 | 0.496 |
| coverage_c_cutoff_refill | 0.45 | 0.93 | 0.488 |
| coverage_c_cutoff_wide | 0.54 | 0.93 | 0.528 |
| coverage_c_final_empty | 0.54 | 0.94 | 0.584 |
| coverage_c_final_exact | 0.41 | 0.93 | 0.432 |
| coverage_c_final_full | 0.47 | 0.94 | 0.506 |
| coverage_c_final_long | 0.60 | 0.93 | 0.636 |
| coverage_c_final_mixed | 0.40 | 0.93 | 0.432 |
| coverage_c_final_short | 0.40 | 0.92 | 0.433 |
| coverage_c_final_wide | 0.60 | 0.94 | 0.644 |

### Posting lookup and page construction

The [walks](../../crates/kasumi-query/src/structured/posting/coverage_walks.rs)
supply the candidate count separately from the posting lengths.
A mismatch of even one row rejects the entire selection. With 257
candidates, the 129th posting stops the walk before the last length
check. With 258 it can pass. Timing ends when the lookup returns.
Tests drain accepted pages and check posting identity and order.

The first three tables switch just the identified decision. The last
switches all grouped operations. Only reached checks are timed.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_equal_walk_eq_exact | 89.03 | 89.52 | 1.011 |
| coverage_equal_walk_eq_long | 86.43 | 86.10 | 1.005 |
| coverage_equal_walk_eq_short | 114.18 | 155.27 | 1.015 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_cutoff_walk_early | 166.67 | 165.85 | 1.006 |
| coverage_cutoff_walk_even | 167.64 | 166.02 | 1.009 |
| coverage_cutoff_walk_full | 2,188.78 | 2,182.31 | 1.002 |
| coverage_cutoff_walk_late_long | 984.38 | 981.78 | 1.003 |
| coverage_cutoff_walk_late_short | 989.59 | 981.81 | 1.003 |
| coverage_cutoff_walk_limit | 971.38 | 968.75 | 1.003 |
| coverage_cutoff_walk_long | 148.60 | 146.48 | 1.017 |
| coverage_cutoff_walk_odd | 169.92 | 167.97 | 1.012 |
| coverage_cutoff_walk_refill | 1,007.81 | 1,009.09 | 1.003 |
| coverage_cutoff_walk_short | 145.35 | 143.47 | 1.013 |
| coverage_cutoff_walk_thin | 165.45 | 163.82 | 1.010 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_final_walk_even | 170.98 | 169.03 | 1.009 |
| coverage_final_walk_full | 1,005.19 | 1,002.59 | 1.003 |
| coverage_final_walk_late_long | 974.00 | 974.00 | 1.003 |
| coverage_final_walk_late_short | 992.19 | 990.91 | 1.004 |
| coverage_final_walk_long | 147.71 | 144.61 | 1.020 |
| coverage_final_walk_odd | 385.33 | 375.00 | 1.023 |
| coverage_final_walk_refill | 1,003.91 | 1,001.28 | 1.001 |
| coverage_final_walk_short | 148.19 | 147.06 | 1.014 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_walk_early | 170.17 | 167.97 | 1.009 |
| coverage_walk_eq_exact | 88.38 | 88.05 | 1.004 |
| coverage_walk_eq_long | 88.78 | 88.46 | 1.014 |
| coverage_walk_eq_short | 85.69 | 85.94 | 1.007 |
| coverage_walk_even | 172.04 | 170.17 | 1.011 |
| coverage_walk_full | 992.19 | 989.62 | 1.003 |
| coverage_walk_late_long | 2,119.75 | 2,109.38 | 1.003 |
| coverage_walk_late_short | 984.38 | 987.00 | 1.002 |
| coverage_walk_limit | 980.47 | 980.47 | 1.004 |
| coverage_walk_long | 145.35 | 143.23 | 1.013 |
| coverage_walk_odd | 170.09 | 168.46 | 1.011 |
| coverage_walk_refill | 992.19 | 989.59 | 1.003 |
| coverage_walk_short | 146.24 | 146.32 | 1.012 |
| coverage_walk_thin | 164.39 | 163.25 | 1.008 |

### Resident queries with posting coverage

The [queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/coverage.rs)
use 2,047 indexed documents. A forced document scan supplies the expected
response. The tests also check fallback on the second and 129th postings
and verify that an accepted refill reads the 129th group in order.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_equal_query_large | 218,979.25 | 218,791.75 | 1.002 |
| coverage_equal_query_odd | 13,739.75 | 13,791.50 | 0.999 |
| coverage_equal_query_two | 2,489.75 | 2,479.50 | 1.008 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_cutoff_query_full | 243,885.50 | 242,260.50 | 1.001 |
| coverage_cutoff_query_late | 254,791.75 | 257,614.50 | 1.000 |
| coverage_cutoff_query_refill | 149,687.50 | 149,854.25 | 1.000 |
| coverage_cutoff_query_single | 217,770.75 | 221,948.00 | 0.999 |
| coverage_cutoff_query_thin | 4,021.00 | 4,031.25 | 1.003 |
| coverage_cutoff_query_uneven | 243,041.75 | 241,729.25 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_final_query_full | 241,812.50 | 242,427.25 | 0.998 |
| coverage_final_query_refill | 147,916.75 | 147,791.75 | 1.000 |
| coverage_final_query_single | 217,812.50 | 218,385.50 | 0.999 |
| coverage_final_query_uneven | 236,750.00 | 237,708.25 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| coverage_query_full | 240,187.50 | 239,322.75 | 1.000 |
| coverage_query_large | 215,271.00 | 215,364.25 | 1.001 |
| coverage_query_late | 257,322.75 | 257,010.25 | 0.999 |
| coverage_query_odd | 13,625.00 | 13,656.25 | 1.000 |
| coverage_query_refill | 152,552.00 | 152,093.75 | 0.999 |
| coverage_query_single | 219,073.00 | 218,354.25 | 1.001 |
| coverage_query_thin | 4,083.25 | 4,052.25 | 1.003 |
| coverage_query_two | 2,562.50 | 2,562.50 | 1.004 |
| coverage_query_uneven | 239,521.00 | 237,739.50 | 1.001 |

Across the 13 isolated query comparisons, ratios were 0.998–1.008
in the full suite and 0.998–1.003 in the [focused repeat](coverage-replay.txt).
Switching all grouped operations gave 0.999–1.004 and 0.992–1.001.

## Posting page refills

[`PostingPage::refill`](../../crates/kasumi-query/src/structured.rs)
reads the ordered dictionary after the last key on the prior page.
[Makoto](../../crates/kasumi-query/makoto/posting/README.md#page-refills)
checks each slot for a full page. Only then does Rust compare keys.
Makoto decides whether the comparison warrants another page. See the
[focused report](refill.md) for the bounds, inputs and ARM64 comparison.

### Capacity and resume decisions

The [scalar cases](../../crates/kasumi-query/src/structured/posting/kernels.rs)
measure the inline and separate C functions against Rust. The cycle
uses the production capacity of 128 and visits every slot in sequence.
The other capacity cases pass both operands at runtime. The resume
cases take an ordering, so the key comparison itself is outside the timer.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_full_cycle | 0.79 | 0.79 | 1.000 |
| refill_full_first | 1.18 | 1.17 | 0.991 |
| refill_full_last | 1.18 | 1.17 | 1.000 |
| refill_full_mixed | 1.17 | 0.99 | 1.017 |
| refill_full_near | 0.60 | 0.59 | 0.968 |
| refill_full_one | 0.43 | 0.49 | 0.876 |
| refill_full_past | 0.46 | 0.50 | 0.927 |
| refill_full_wide | 0.43 | 0.52 | 0.870 |
| refill_resume_after | 0.50 | 0.56 | 1.000 |
| refill_resume_at | 0.42 | 0.42 | 1.001 |
| refill_resume_before | 0.86 | 0.54 | 1.000 |
| refill_resume_mixed | 0.41 | 0.41 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_c_full_cycle | 0.89 | 0.95 | 0.848 |
| refill_c_full_first | 0.43 | 0.93 | 0.461 |
| refill_c_full_last | 0.43 | 0.93 | 0.460 |
| refill_c_full_mixed | 0.43 | 0.93 | 0.461 |
| refill_c_full_near | 0.45 | 0.93 | 0.482 |
| refill_c_full_one | 0.43 | 0.93 | 0.460 |
| refill_c_full_past | 0.43 | 0.93 | 0.462 |
| refill_c_full_wide | 0.42 | 0.92 | 0.460 |
| refill_c_resume_after | 0.59 | 0.94 | 0.634 |
| refill_c_resume_at | 0.61 | 0.97 | 0.653 |
| refill_c_resume_before | 0.46 | 0.93 | 0.492 |
| refill_c_resume_mixed | 0.64 | 0.97 | 0.604 |

### Reusing checked slots

The following cases reuse a validated zero-based index. Both timed
paths receive the same original slot and a variable capacity. The
`refill_full` cases above include validation. See the [matched compiler
runs](probe.md#compiler-comparison) for the cost of each approach.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_slot_first | 0.42 | 0.43 | 1.000 |
| refill_slot_last | 0.44 | 0.44 | 0.999 |
| refill_slot_mixed | 0.44 | 0.44 | 1.000 |
| refill_slot_near | 0.44 | 0.44 | 1.000 |
| refill_slot_one | 0.43 | 0.43 | 1.001 |
| refill_slot_past | 0.44 | 0.45 | 1.000 |
| refill_slot_wide | 0.44 | 0.44 | 1.000 |

### Iterating across posting pages

The [walks](../../crates/kasumi-query/src/structured/posting/refill_walks.rs)
clone the prepared first page and drain the iterator. Widths count
postings, each with two owners. At 128 there is no refill. With 256
postings the second page ends on the last selected key. With 257 the
second page saves the boundary and a third page supplies one posting.

The first two tables switch one reached decision. The last switches
all grouped operations, including a control that requires no refill.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_full_walk_129 | 782.56 | 786.44 | 1.000 |
| refill_full_walk_255 | 2,507.81 | 2,315.09 | 1.000 |
| refill_full_walk_256 | 1,687.50 | 1,673.16 | 1.000 |
| refill_full_walk_257 | 1,882.81 | 1,885.41 | 1.000 |
| refill_full_walk_383 | 2,721.34 | 2,721.34 | 1.000 |
| refill_full_walk_384 | 5,183.56 | 5,183.56 | 1.000 |
| refill_full_walk_385 | 3,006.50 | 3,013.03 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_resume_walk_256 | 1,661.44 | 1,664.06 | 0.999 |
| refill_resume_walk_257 | 3,388.00 | 3,033.88 | 0.999 |
| refill_resume_walk_383 | 3,990.88 | 4,212.25 | 1.000 |
| refill_resume_walk_384 | 2,846.38 | 2,760.41 | 1.001 |
| refill_resume_walk_385 | 3,014.31 | 3,020.81 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_walk_128 | 561.22 | 559.91 | 0.995 |
| refill_walk_129 | 791.66 | 791.69 | 1.000 |
| refill_walk_255 | 1,647.12 | 1,653.66 | 1.000 |
| refill_walk_256 | 1,670.59 | 1,670.56 | 1.002 |
| refill_walk_257 | 1,923.19 | 1,914.06 | 1.001 |
| refill_walk_383 | 2,994.78 | 2,927.09 | 1.000 |
| refill_walk_384 | 2,750.00 | 2,746.06 | 1.000 |
| refill_walk_385 | 3,067.69 | 3,013.00 | 1.000 |

### Resident queries across page boundaries

The [query tests](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/refill.rs)
compare responses with a forced document scan and verify the seed ID
sequence, number of filled slots, key comparisons and saved resume keys.
Both the ordinary and sparse paths reach the third posting page. The
sparse queries also reach a fourth page and check exhaustion there.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_full_query_grouped_129 | 167,656.25 | 168,010.50 | 0.999 |
| refill_full_query_grouped_257 | 351,656.00 | 353,114.50 | 1.000 |
| refill_full_query_sparse_129 | 126,906.25 | 126,906.25 | 1.000 |
| refill_full_query_sparse_255 | 260,843.75 | 260,687.25 | 0.998 |
| refill_full_query_sparse_256 | 264,417.00 | 262,395.75 | 1.003 |
| refill_full_query_sparse_257 | 262,927.00 | 263,125.00 | 1.001 |
| refill_full_query_sparse_384 | 403,156.50 | 401,989.25 | 1.001 |
| refill_full_query_sparse_385 | 404,322.75 | 408,041.50 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_resume_query_grouped_257 | 356,729.25 | 357,437.25 | 0.999 |
| refill_resume_query_sparse_256 | 261,072.75 | 259,864.75 | 1.000 |
| refill_resume_query_sparse_257 | 262,156.25 | 262,687.75 | 0.998 |
| refill_resume_query_sparse_384 | 398,052.25 | 400,458.50 | 1.001 |
| refill_resume_query_sparse_385 | 407,594.00 | 404,427.00 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| refill_query_grouped_129 | 167,375.25 | 167,604.00 | 1.000 |
| refill_query_grouped_257 | 363,666.75 | 354,541.75 | 0.999 |
| refill_query_sparse_129 | 129,260.50 | 129,656.25 | 0.999 |
| refill_query_sparse_255 | 259,156.25 | 259,031.25 | 1.000 |
| refill_query_sparse_256 | 262,822.75 | 260,927.00 | 0.999 |
| refill_query_sparse_257 | 263,802.00 | 262,802.25 | 1.000 |
| refill_query_sparse_384 | 406,500.00 | 406,833.25 | 1.003 |
| refill_query_sparse_385 | 403,385.50 | 403,833.50 | 1.000 |

Across the 13 isolated query comparisons, ratios were 0.998–1.003
in the full suite and 0.999–1.001 in the [focused repeat](refill-replay.txt).
Switching all grouped operations gave 0.999–1.003 and 0.998–1.002.

## Range and posting intersections

[`Structured::intersect_range_posting`](../../crates/kasumi-query/src/structured.rs)
charges the first range before looking up an equality, array membership
or missing-field posting. [Makoto](../../crates/kasumi-query/makoto/posting/README.md#range-intersections)
checks whether the range is nonempty and whether the second posting
is smaller or the same size. Only a larger posting needs a cost
comparison. See [the cases and both sets of runs](probe.md#range-intersections).

### Nonempty range and second posting size

The [scalar cases](../../crates/kasumi-query/src/structured/posting/kernels.rs)
compare inline Makoto and the C exports against Rust. Each check has
six fixed inputs and a mixed case.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| probe_nonempty_eight | 1.12 | 1.12 | 1.000 |
| probe_nonempty_empty | 0.47 | 0.46 | 0.999 |
| probe_nonempty_mixed | 0.42 | 0.42 | 1.002 |
| probe_nonempty_one | 0.42 | 0.42 | 1.000 |
| probe_nonempty_pair | 0.44 | 0.44 | 1.001 |
| probe_nonempty_sixteen | 0.43 | 0.43 | 1.000 |
| probe_nonempty_wide | 0.43 | 0.42 | 1.001 |
| probe_size_boundary | 0.40 | 0.40 | 1.000 |
| probe_size_larger | 0.40 | 0.40 | 1.000 |
| probe_size_merge | 0.40 | 0.40 | 1.000 |
| probe_size_mixed | 0.40 | 0.40 | 1.000 |
| probe_size_shorter | 0.43 | 0.42 | 1.001 |
| probe_size_tie | 0.45 | 0.51 | 0.998 |
| probe_size_wide | 0.40 | 0.40 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| probe_c_nonempty_eight | 0.45 | 0.94 | 0.477 |
| probe_c_nonempty_empty | 0.50 | 0.94 | 0.538 |
| probe_c_nonempty_mixed | 0.62 | 0.96 | 0.664 |
| probe_c_nonempty_one | 0.49 | 0.95 | 0.526 |
| probe_c_nonempty_pair | 0.42 | 0.93 | 0.457 |
| probe_c_nonempty_sixteen | 0.42 | 0.92 | 0.459 |
| probe_c_nonempty_wide | 0.55 | 0.99 | 0.534 |
| probe_c_size_boundary | 0.40 | 0.92 | 0.439 |
| probe_c_size_larger | 0.40 | 0.92 | 0.433 |
| probe_c_size_merge | 0.40 | 0.93 | 0.432 |
| probe_c_size_mixed | 0.65 | 0.93 | 0.700 |
| probe_c_size_shorter | 0.71 | 0.93 | 0.762 |
| probe_c_size_tie | 0.51 | 0.94 | 0.535 |
| probe_c_size_wide | 0.48 | 0.93 | 0.469 |

### Intersections on a prepared index

The [walks](../../crates/kasumi-query/src/structured/posting/probe_walks.rs)
include the range charge, second lookup when reached and construction
of the surviving ID set on direct probes. A smaller or equal posting
falls back immediately. With eight range rows, a second posting of 39
favors a merge and one of 40 ties the probe cost, favoring probes.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| probe_nonempty_walk_absent | 183.11 | 183.43 | 1.000 |
| probe_nonempty_walk_boundary | 615.39 | 614.26 | 1.002 |
| probe_nonempty_walk_contains | 614.09 | 621.26 | 1.002 |
| probe_nonempty_walk_empty | 127.28 | 126.14 | 1.005 |
| probe_nonempty_walk_hit | 712.24 | 711.91 | 1.000 |
| probe_nonempty_walk_larger | 189.94 | 189.46 | 1.003 |
| probe_nonempty_walk_merge | 186.52 | 186.20 | 1.003 |
| probe_nonempty_walk_miss | 513.67 | 513.35 | 1.001 |
| probe_nonempty_walk_missing | 1,211.10 | 1,206.38 | 1.001 |
| probe_nonempty_walk_shorter | 182.62 | 182.30 | 1.005 |
| probe_nonempty_walk_tie | 182.62 | 182.30 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| probe_size_walk_boundary | 603.68 | 600.75 | 1.002 |
| probe_size_walk_contains | 612.30 | 611.33 | 1.002 |
| probe_size_walk_hit | 717.77 | 730.14 | 1.001 |
| probe_size_walk_larger | 187.50 | 187.83 | 1.002 |
| probe_size_walk_merge | 402.67 | 393.88 | 1.003 |
| probe_size_walk_miss | 526.37 | 525.71 | 1.002 |
| probe_size_walk_missing | 587.57 | 585.77 | 1.002 |
| probe_size_walk_shorter | 182.62 | 182.62 | 1.006 |
| probe_size_walk_tie | 396.32 | 390.14 | 1.011 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| probe_walk_absent | 181.32 | 181.32 | 1.001 |
| probe_walk_boundary | 610.35 | 605.47 | 1.002 |
| probe_walk_contains | 613.28 | 610.51 | 1.002 |
| probe_walk_empty | 127.27 | 126.30 | 1.005 |
| probe_walk_hit | 1,263.34 | 764.65 | 1.000 |
| probe_walk_larger | 186.20 | 185.71 | 1.002 |
| probe_walk_merge | 402.50 | 395.02 | 1.009 |
| probe_walk_miss | 518.07 | 517.41 | 1.001 |
| probe_walk_missing | 625.49 | 600.26 | 1.001 |
| probe_walk_shorter | 184.24 | 184.08 | 1.004 |
| probe_walk_tie | 395.67 | 390.13 | 1.005 |

### Resident queries with two filter conditions

The [query tests](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/probe.rs)
compare each response with an independent scan. The planner orders an
absent or strictly shorter posting first, so the tests check those routes
without timing an unreachable decision.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| probe_nonempty_query_all | 20,572.75 | 20,500.00 | 1.000 |
| probe_nonempty_query_contains | 22,010.50 | 22,000.00 | 0.999 |
| probe_nonempty_query_empty | 1,667.00 | 1,666.75 | 1.000 |
| probe_nonempty_query_merge | 12,343.75 | 12,333.25 | 1.002 |
| probe_nonempty_query_miss | 3,239.75 | 3,229.00 | 1.000 |
| probe_nonempty_query_missing | 48,750.00 | 29,135.75 | 0.999 |
| probe_nonempty_query_probe | 11,771.00 | 11,812.50 | 0.999 |
| probe_nonempty_query_tie | 12,375.00 | 12,437.50 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| probe_size_query_all | 45,885.50 | 46,042.00 | 1.002 |
| probe_size_query_contains | 22,229.25 | 22,354.25 | 1.001 |
| probe_size_query_merge | 12,281.25 | 12,260.25 | 0.999 |
| probe_size_query_miss | 3,291.50 | 3,291.50 | 1.000 |
| probe_size_query_missing | 22,104.00 | 22,250.00 | 1.002 |
| probe_size_query_probe | 11,666.50 | 11,656.25 | 0.998 |
| probe_size_query_tie | 12,292.00 | 12,270.75 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| probe_query_all | 20,885.25 | 20,979.25 | 1.001 |
| probe_query_contains | 22,021.00 | 22,073.00 | 0.999 |
| probe_query_empty | 1,708.50 | 1,708.25 | 1.000 |
| probe_query_merge | 12,198.00 | 12,270.75 | 0.998 |
| probe_query_miss | 3,291.50 | 3,291.50 | 1.001 |
| probe_query_missing | 48,552.00 | 48,489.50 | 0.999 |
| probe_query_probe | 11,677.00 | 11,697.75 | 1.001 |
| probe_query_tie | 12,312.50 | 12,344.00 | 1.000 |

Across 15 isolated query comparisons the ratios were 0.998–1.002
in the full suite and 0.999–1.003 in the [focused repeat](probe-replay.txt).
Switching all grouped operations gave 0.998–1.001 and 0.998–1.002.

## Fresh slot validation

The [compiler comparison](boolean.md#fresh-slot-validation) times
arrays of independent raw pairs. Each time is **per array** and the
number in the name gives its length. `old` applies the scalar check
to each pair. `new` uses the generated array helper. On the measured
ARM64 host it uses NEON for two and four pairs.
Both use Rust's original increment and comparison as the reference,
except for the overflow controls which use checked addition.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| fresh_old_2_mixed | 0.63 | 0.80 | 0.782 |
| fresh_old_4_mixed | 1.08 | 1.46 | 0.741 |
| fresh_old_8_first | 2.18 | 2.85 | 0.761 |
| fresh_old_8_near | 2.16 | 2.85 | 0.760 |
| fresh_old_8_last | 2.17 | 2.85 | 0.760 |
| fresh_old_8_past | 2.17 | 2.84 | 0.760 |
| fresh_old_8_one | 2.16 | 2.85 | 0.760 |
| fresh_old_8_wide | 2.16 | 2.84 | 0.761 |
| fresh_old_8_mixed | 2.16 | 2.84 | 0.760 |
| fresh_old_8_overflow | 2.83 | 2.83 | 1.000 |
| fresh_old_16_first | 4.02 | 5.25 | 0.765 |
| fresh_old_16_near | 4.04 | 5.29 | 0.765 |
| fresh_old_16_last | 4.01 | 5.24 | 0.765 |
| fresh_old_16_past | 4.02 | 5.25 | 0.765 |
| fresh_old_16_one | 4.04 | 5.27 | 0.764 |
| fresh_old_16_wide | 4.02 | 5.25 | 0.765 |
| fresh_old_16_mixed | 4.02 | 5.27 | 0.765 |
| fresh_old_16_overflow | 5.28 | 5.27 | 1.000 |
| fresh_old_32_first | 7.74 | 11.75 | 0.658 |
| fresh_old_32_near | 7.72 | 11.71 | 0.659 |
| fresh_old_32_last | 7.76 | 11.76 | 0.659 |
| fresh_old_32_past | 7.73 | 11.74 | 0.659 |
| fresh_old_32_one | 7.72 | 11.77 | 0.658 |
| fresh_old_32_wide | 7.75 | 11.76 | 0.658 |
| fresh_old_32_mixed | 7.74 | 11.77 | 0.659 |
| fresh_old_32_overflow | 11.76 | 11.72 | 1.000 |
| fresh_old_64_mixed | 15.47 | 20.72 | 0.747 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| fresh_new_2_mixed | 0.62 | 0.62 | 1.000 |
| fresh_new_4_mixed | 1.08 | 0.93 | 1.163 |
| fresh_new_8_first | 2.17 | 2.12 | 1.022 |
| fresh_new_8_near | 2.16 | 2.10 | 1.028 |
| fresh_new_8_last | 2.19 | 2.12 | 1.029 |
| fresh_new_8_past | 2.16 | 2.11 | 1.026 |
| fresh_new_8_one | 2.17 | 2.11 | 1.028 |
| fresh_new_8_wide | 2.17 | 2.11 | 1.032 |
| fresh_new_8_mixed | 2.17 | 2.11 | 1.031 |
| fresh_new_8_overflow | 2.84 | 2.12 | 1.343 |
| fresh_new_16_first | 4.02 | 4.01 | 1.000 |
| fresh_new_16_near | 4.01 | 4.01 | 1.000 |
| fresh_new_16_last | 4.03 | 4.04 | 1.000 |
| fresh_new_16_past | 4.04 | 4.02 | 1.000 |
| fresh_new_16_one | 4.06 | 4.07 | 1.000 |
| fresh_new_16_wide | 4.05 | 4.04 | 1.000 |
| fresh_new_16_mixed | 4.05 | 4.05 | 1.000 |
| fresh_new_16_overflow | 5.31 | 4.08 | 1.308 |
| fresh_new_32_first | 7.79 | 7.75 | 1.000 |
| fresh_new_32_near | 7.72 | 7.72 | 1.000 |
| fresh_new_32_last | 8.57 | 10.14 | 1.000 |
| fresh_new_32_past | 7.75 | 7.72 | 1.000 |
| fresh_new_32_one | 7.73 | 7.73 | 1.000 |
| fresh_new_32_wide | 7.73 | 7.76 | 1.000 |
| fresh_new_32_mixed | 7.74 | 8.05 | 1.000 |
| fresh_new_32_overflow | 11.74 | 7.75 | 1.518 |
| fresh_new_64_mixed | 15.53 | 14.92 | 1.040 |

## Scalar range accounting

[`ScalarRange::visit` and `ScalarRange::cardinality`](../../crates/kasumi-query/src/structured.rs)
apply two budgets. The former limits visited values on a whole-collection
walk. The latter charges IDs after adding each posting. See the
[inputs and measurements](scalar-range.md#range-visits-and-counts)
and the [Makoto contracts](../../crates/kasumi-query/makoto/posting/src/posting.spec.mkt).

### Visit admission, counters and row cap

The [scalar harness](../../crates/kasumi-query/src/structured/posting/kernels.rs)
times each operation inline and through a separate C function call.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_visit_above | 0.43 | 0.40 | 1.070 |
| range_visit_below | 0.51 | 0.45 | 1.070 |
| range_visit_equal | 0.67 | 0.40 | 1.070 |
| range_visit_first | 0.43 | 0.41 | 1.065 |
| range_visit_mixed | 0.42 | 0.40 | 1.069 |
| range_visit_wide | 0.43 | 0.40 | 1.071 |
| range_visit_zero | 0.43 | 0.40 | 1.068 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_c_visit_above | 0.43 | 0.92 | 0.467 |
| range_c_visit_below | 0.43 | 0.93 | 0.463 |
| range_c_visit_equal | 0.43 | 0.93 | 0.461 |
| range_c_visit_first | 0.43 | 0.93 | 0.461 |
| range_c_visit_mixed | 0.43 | 0.93 | 0.461 |
| range_c_visit_wide | 0.43 | 0.93 | 0.463 |
| range_c_visit_zero | 0.43 | 0.93 | 0.466 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_rows_dense | 0.43 | 0.50 | 1.000 |
| range_rows_first | 1.10 | 1.10 | 1.000 |
| range_rows_high | 0.91 | 1.09 | 1.001 |
| range_rows_mixed | 0.41 | 0.41 | 0.998 |
| range_rows_mixed_width | 0.43 | 0.44 | 1.000 |
| range_rows_single | 0.58 | 0.58 | 0.999 |
| range_rows_wide | 0.42 | 0.42 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_c_rows_dense | 0.57 | 0.93 | 0.617 |
| range_c_rows_first | 0.49 | 0.94 | 0.536 |
| range_c_rows_high | 0.48 | 0.93 | 0.520 |
| range_c_rows_mixed | 1.10 | 1.25 | 0.841 |
| range_c_rows_mixed_width | 1.10 | 1.25 | 0.879 |
| range_c_rows_single | 0.41 | 0.93 | 0.445 |
| range_c_rows_wide | 0.42 | 0.93 | 0.444 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_values_first | 0.41 | 0.41 | 1.000 |
| range_values_high | 0.41 | 0.42 | 1.000 |
| range_values_mixed | 0.41 | 0.41 | 1.000 |
| range_values_page | 0.46 | 0.63 | 1.000 |
| range_values_second | 0.56 | 0.47 | 1.000 |
| range_values_small | 0.41 | 0.41 | 1.000 |
| range_values_wide | 0.42 | 0.42 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_c_values_first | 1.09 | 1.24 | 0.874 |
| range_c_values_high | 0.47 | 0.93 | 0.493 |
| range_c_values_mixed | 0.64 | 0.94 | 0.689 |
| range_c_values_page | 0.81 | 0.95 | 0.847 |
| range_c_values_second | 0.41 | 0.92 | 0.447 |
| range_c_values_small | 0.56 | 0.93 | 0.604 |
| range_c_values_wide | 0.84 | 0.96 | 0.773 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_limit_above | 1.13 | 1.13 | 0.999 |
| range_limit_below | 0.41 | 0.41 | 1.000 |
| range_limit_equal | 0.40 | 0.40 | 0.999 |
| range_limit_first | 0.40 | 0.40 | 1.000 |
| range_limit_mixed | 0.41 | 0.41 | 1.000 |
| range_limit_wide | 0.41 | 0.41 | 1.000 |
| range_limit_zero | 0.40 | 0.40 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_c_limit_above | 1.13 | 1.25 | 0.901 |
| range_c_limit_below | 0.44 | 0.93 | 0.475 |
| range_c_limit_equal | 0.40 | 0.92 | 0.433 |
| range_c_limit_first | 0.40 | 0.93 | 0.430 |
| range_c_limit_mixed | 0.40 | 0.93 | 0.431 |
| range_c_limit_wide | 0.41 | 0.92 | 0.443 |
| range_c_limit_zero | 0.45 | 0.96 | 0.491 |

### Prepared scalar ranges

[Prepared walks](../../crates/kasumi-query/src/structured/posting/range_walks.rs)
time the selected operation in the loop. The final table switches all
grouped operations. Only the visit check runs on the zero-budget case.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_visit_walk_capped | 80.89 | 80.40 | 1.002 |
| range_visit_walk_capped_over | 101.72 | 101.56 | 1.002 |
| range_visit_walk_exact | 72.43 | 71.29 | 1.007 |
| range_visit_walk_long | 996.09 | 994.78 | 1.000 |
| range_visit_walk_mixed | 108.56 | 107.91 | 1.002 |
| range_visit_walk_one | 56.32 | 56.56 | 0.999 |
| range_visit_walk_row_over | 96.03 | 95.13 | 1.000 |
| range_visit_walk_visit_over | 269.61 | 269.45 | 1.001 |
| range_visit_walk_zero | 72.59 | 72.43 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_rows_walk_exact | 72.51 | 71.13 | 1.006 |
| range_rows_walk_long | 1,023.44 | 1,011.08 | 0.999 |
| range_rows_walk_mixed | 108.32 | 107.75 | 1.001 |
| range_rows_walk_one | 56.32 | 56.31 | 1.000 |
| range_rows_walk_row_over | 99.69 | 99.53 | 1.000 |
| range_rows_walk_visit_over | 273.11 | 275.31 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_values_walk_exact | 71.78 | 71.29 | 1.005 |
| range_values_walk_long | 1,014.34 | 1,098.31 | 0.999 |
| range_values_walk_mixed | 108.07 | 109.05 | 1.001 |
| range_values_walk_one | 57.21 | 57.13 | 1.003 |
| range_values_walk_row_over | 218.59 | 216.96 | 1.002 |
| range_values_walk_visit_over | 269.94 | 270.83 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_limit_walk_exact | 71.53 | 71.29 | 1.005 |
| range_limit_walk_long | 992.19 | 996.09 | 0.998 |
| range_limit_walk_mixed | 214.52 | 213.13 | 1.002 |
| range_limit_walk_one | 113.04 | 112.14 | 1.010 |
| range_limit_walk_row_over | 96.84 | 96.68 | 1.002 |
| range_limit_walk_visit_over | 272.30 | 270.91 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_walk_capped | 79.43 | 79.27 | 1.000 |
| range_walk_capped_over | 101.15 | 101.24 | 1.001 |
| range_walk_exact | 72.43 | 71.45 | 1.005 |
| range_walk_long | 999.98 | 1,002.59 | 1.001 |
| range_walk_mixed | 108.72 | 109.62 | 1.000 |
| range_walk_one | 56.31 | 56.32 | 1.001 |
| range_walk_row_over | 96.35 | 96.84 | 1.003 |
| range_walk_visit_over | 266.11 | 267.09 | 1.000 |
| range_walk_zero | 74.22 | 74.14 | 1.001 |

### Resident scalar range queries

[Resident queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/range.rs)
include grouping over six distributions and an ungrouped row request.
The latter visits singleton postings and does no cardinality work.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_visit_query_candidates | 15,343.75 | 15,343.50 | 1.000 |
| range_visit_query_dense | 13,208.25 | 13,156.25 | 0.998 |
| range_visit_query_head | 12,781.25 | 12,750.25 | 1.001 |
| range_visit_query_mixed | 16,375.00 | 16,448.00 | 0.999 |
| range_visit_query_one | 1,917.00 | 1,916.75 | 1.000 |
| range_visit_query_tail | 3,104.00 | 3,083.00 | 1.000 |
| range_visit_query_unique | 113,781.50 | 113,770.75 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_rows_query_dense | 13,302.25 | 13,343.75 | 1.000 |
| range_rows_query_head | 27,625.00 | 28,343.75 | 1.000 |
| range_rows_query_mixed | 16,614.75 | 16,635.50 | 1.001 |
| range_rows_query_one | 1,999.75 | 1,989.50 | 1.002 |
| range_rows_query_tail | 3,093.75 | 3,125.00 | 0.993 |
| range_rows_query_unique | 113,271.00 | 113,260.25 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_values_query_dense | 13,229.00 | 13,250.00 | 1.000 |
| range_values_query_head | 12,864.75 | 12,895.50 | 1.000 |
| range_values_query_mixed | 16,468.75 | 16,583.25 | 0.998 |
| range_values_query_one | 1,896.00 | 1,875.00 | 1.000 |
| range_values_query_tail | 3,083.50 | 3,083.25 | 1.000 |
| range_values_query_unique | 115,364.50 | 114,489.75 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_limit_query_dense | 13,229.00 | 13,198.00 | 1.000 |
| range_limit_query_head | 12,770.50 | 12,781.25 | 1.000 |
| range_limit_query_mixed | 16,489.75 | 16,541.50 | 0.999 |
| range_limit_query_one | 1,916.50 | 1,895.75 | 1.000 |
| range_limit_query_tail | 3,104.00 | 3,104.50 | 1.000 |
| range_limit_query_unique | 113,281.25 | 113,500.00 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| range_query_candidates | 15,406.50 | 15,375.00 | 0.999 |
| range_query_dense | 13,416.50 | 13,427.00 | 1.000 |
| range_query_head | 12,906.25 | 12,916.50 | 1.001 |
| range_query_mixed | 16,937.50 | 16,781.25 | 1.001 |
| range_query_one | 1,958.50 | 1,937.50 | 1.000 |
| range_query_tail | 3,177.00 | 3,177.25 | 0.997 |
| range_query_unique | 112,604.25 | 113,427.25 | 1.000 |

Across 25 isolated query comparisons the ratios were 0.993–1.002
in the full suite and 0.997–1.005 in the [focused repeat](scalar-range-replay.txt).
Switching all grouped operations gave 0.997–1.001 and 1.000–1.002.

## Batched row counts

[`ScalarRange::row_count` and `excluded_tail`](../../crates/kasumi-query/src/structured.rs)
check the candidate budget after 32 selected keys and on exhaustion.
On one-sided ranges a probe of up to eight keys can supply the
complementary count. See the [row count report](row-count.md) for
the thresholds, both directions, cancellation and resume tests.

### Row count decisions

The [scalar harness](../../crates/kasumi-query/src/structured/posting/kernels/row.rs)
compares each operation inline and through the C interface.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_batch_first | 0.42 | 0.42 | 1.000 |
| row_batch_full | 1.12 | 1.12 | 1.000 |
| row_batch_last | 0.41 | 0.39 | 1.000 |
| row_batch_mixed | 0.42 | 0.42 | 1.001 |
| row_batch_past | 0.42 | 0.42 | 1.000 |
| row_batch_wide | 0.42 | 0.42 | 1.000 |
| row_batch_zero | 0.42 | 0.42 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_c_batch_first | 0.42 | 0.92 | 0.456 |
| row_c_batch_full | 0.42 | 0.92 | 0.458 |
| row_c_batch_last | 0.42 | 0.92 | 0.456 |
| row_c_batch_mixed | 0.42 | 0.92 | 0.458 |
| row_c_batch_past | 0.42 | 0.92 | 0.456 |
| row_c_batch_wide | 0.42 | 0.92 | 0.457 |
| row_c_batch_zero | 0.42 | 0.92 | 0.458 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_sum_dense | 0.45 | 0.43 | 1.000 |
| row_sum_first | 0.41 | 0.41 | 1.000 |
| row_sum_high | 0.41 | 0.41 | 1.001 |
| row_sum_mixed | 0.41 | 0.41 | 1.000 |
| row_sum_mixed_width | 0.41 | 0.41 | 1.000 |
| row_sum_single | 0.41 | 0.41 | 0.999 |
| row_sum_wide | 0.41 | 0.41 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_c_sum_dense | 1.10 | 1.25 | 0.877 |
| row_c_sum_first | 1.10 | 1.25 | 0.878 |
| row_c_sum_high | 0.42 | 0.95 | 0.445 |
| row_c_sum_mixed | 0.41 | 0.92 | 0.441 |
| row_c_sum_mixed_width | 0.41 | 0.92 | 0.443 |
| row_c_sum_single | 0.42 | 0.92 | 0.445 |
| row_c_sum_wide | 0.41 | 0.92 | 0.442 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_limit_above | 0.40 | 0.40 | 1.000 |
| row_limit_below | 0.40 | 0.40 | 1.000 |
| row_limit_equal | 0.49 | 0.57 | 1.000 |
| row_limit_first | 0.41 | 0.41 | 1.000 |
| row_limit_mixed | 0.41 | 0.41 | 1.000 |
| row_limit_wide | 0.47 | 0.46 | 0.999 |
| row_limit_zero | 0.40 | 0.40 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_c_limit_above | 0.50 | 0.92 | 0.547 |
| row_c_limit_below | 1.12 | 1.25 | 0.673 |
| row_c_limit_equal | 0.44 | 0.92 | 0.474 |
| row_c_limit_first | 0.46 | 0.92 | 0.497 |
| row_c_limit_mixed | 0.52 | 0.93 | 0.558 |
| row_c_limit_wide | 0.54 | 0.93 | 0.585 |
| row_c_limit_zero | 0.41 | 0.92 | 0.443 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_route_both | 1.40 | 1.39 | 1.000 |
| row_route_bounded | 0.43 | 0.43 | 1.000 |
| row_route_forward | 0.43 | 0.43 | 1.000 |
| row_route_mixed | 0.43 | 0.43 | 1.000 |
| row_route_reverse | 0.89 | 0.69 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_c_route_both | 0.43 | 0.93 | 0.462 |
| row_c_route_bounded | 0.43 | 0.93 | 0.465 |
| row_c_route_forward | 1.39 | 1.48 | 0.921 |
| row_c_route_mixed | 0.43 | 0.93 | 0.463 |
| row_c_route_reverse | 1.39 | 1.48 | 0.910 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_edge_first | 0.42 | 0.42 | 1.000 |
| row_edge_full | 0.42 | 0.42 | 1.001 |
| row_edge_last | 0.42 | 0.42 | 1.001 |
| row_edge_mixed | 0.42 | 0.42 | 1.001 |
| row_edge_past | 0.42 | 0.42 | 1.000 |
| row_edge_wide | 0.42 | 0.42 | 1.000 |
| row_edge_zero | 0.42 | 0.42 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_c_edge_first | 0.42 | 0.92 | 0.458 |
| row_c_edge_full | 0.42 | 0.92 | 0.455 |
| row_c_edge_last | 0.42 | 0.92 | 0.457 |
| row_c_edge_mixed | 0.50 | 0.92 | 0.477 |
| row_c_edge_past | 0.42 | 0.92 | 0.457 |
| row_c_edge_wide | 0.42 | 0.92 | 0.457 |
| row_c_edge_zero | 0.42 | 0.93 | 0.458 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_present_missing | 1.12 | 1.12 | 1.000 |
| row_present_mixed | 1.12 | 1.12 | 1.000 |
| row_present_null | 0.42 | 0.42 | 1.000 |
| row_present_value | 1.12 | 1.12 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_c_present_missing | 0.44 | 0.92 | 0.460 |
| row_c_present_mixed | 1.00 | 0.92 | 0.733 |
| row_c_present_null | 1.12 | 0.95 | 0.742 |
| row_c_present_value | 0.43 | 0.93 | 0.459 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_outside_dense | 0.49 | 0.51 | 1.000 |
| row_outside_first | 0.41 | 0.41 | 1.000 |
| row_outside_high | 0.41 | 0.41 | 1.000 |
| row_outside_mixed | 0.41 | 0.41 | 0.999 |
| row_outside_mixed_width | 0.42 | 0.42 | 1.000 |
| row_outside_single | 0.41 | 0.41 | 1.000 |
| row_outside_wide | 0.41 | 0.41 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_c_outside_dense | 0.43 | 0.93 | 0.447 |
| row_c_outside_first | 0.41 | 0.92 | 0.442 |
| row_c_outside_high | 0.47 | 0.93 | 0.505 |
| row_c_outside_mixed | 0.41 | 0.92 | 0.444 |
| row_c_outside_mixed_width | 0.41 | 0.92 | 0.443 |
| row_c_outside_single | 0.43 | 0.92 | 0.465 |
| row_c_outside_wide | 0.41 | 0.93 | 0.444 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_net_all | 1.22 | 0.68 | 0.963 |
| row_net_high | 0.96 | 0.67 | 1.200 |
| row_net_mixed | 0.97 | 0.67 | 1.399 |
| row_net_nulls | 1.12 | 0.68 | 1.394 |
| row_net_tail | 1.03 | 0.67 | 1.357 |
| row_net_wide | 1.12 | 0.67 | 1.511 |
| row_net_zero | 1.14 | 0.68 | 1.188 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_c_net_all | 1.40 | 1.58 | 0.915 |
| row_c_net_high | 1.04 | 0.92 | 1.131 |
| row_c_net_mixed | 1.07 | 0.92 | 0.961 |
| row_c_net_nulls | 1.09 | 0.93 | 1.047 |
| row_c_net_tail | 1.06 | 0.92 | 1.020 |
| row_c_net_wide | 1.05 | 0.92 | 1.000 |
| row_c_net_zero | 1.04 | 0.93 | 0.910 |

### Prepared row counts

The [prepared walks](../../crates/kasumi-query/src/structured/posting/row_walks.rs)
start with a range and its dictionary. Each comparison switches one
operation. The last table switches all grouped operations.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_batch_walk_all | 263.02 | 261.56 | 1.002 |
| row_batch_walk_batch31 | 310.55 | 308.43 | 1.004 |
| row_batch_walk_batch32 | 308.76 | 308.10 | 1.007 |
| row_batch_walk_batch33 | 319.66 | 319.34 | 1.002 |
| row_batch_walk_forward | 365.88 | 364.26 | 1.004 |
| row_batch_walk_forward_resume | 693.69 | 691.73 | 1.002 |
| row_batch_walk_reverse | 432.29 | 430.50 | 1.003 |
| row_batch_walk_reverse_resume | 840.82 | 965.66 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_sum_walk_all | 262.54 | 260.91 | 1.004 |
| row_sum_walk_batch31 | 310.23 | 309.09 | 1.001 |
| row_sum_walk_batch32 | 306.64 | 305.66 | 1.003 |
| row_sum_walk_batch33 | 319.01 | 318.20 | 1.002 |
| row_sum_walk_forward | 367.19 | 365.88 | 1.002 |
| row_sum_walk_forward_resume | 693.20 | 695.31 | 1.003 |
| row_sum_walk_reverse | 447.10 | 432.94 | 1.004 |
| row_sum_walk_reverse_resume | 792.97 | 790.20 | 1.004 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_limit_walk_all | 267.74 | 269.53 | 1.004 |
| row_limit_walk_batch31 | 309.57 | 308.92 | 1.003 |
| row_limit_walk_batch32 | 311.53 | 311.19 | 1.006 |
| row_limit_walk_batch33 | 340.98 | 321.45 | 1.005 |
| row_limit_walk_forward | 372.88 | 368.66 | 1.004 |
| row_limit_walk_forward_resume | 700.20 | 699.22 | 1.002 |
| row_limit_walk_reverse | 432.78 | 431.97 | 1.003 |
| row_limit_walk_reverse_resume | 788.25 | 786.78 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_route_walk_all | 263.51 | 262.04 | 1.001 |
| row_route_walk_batch31 | 308.75 | 307.62 | 1.006 |
| row_route_walk_batch32 | 310.55 | 310.22 | 1.004 |
| row_route_walk_batch33 | 382.98 | 336.59 | 1.004 |
| row_route_walk_forward | 364.75 | 363.93 | 1.003 |
| row_route_walk_forward_resume | 698.73 | 697.92 | 1.001 |
| row_route_walk_reverse | 433.59 | 432.13 | 1.006 |
| row_route_walk_reverse_resume | 789.87 | 786.30 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_edge_walk_all | 264.49 | 261.23 | 1.002 |
| row_edge_walk_forward | 365.89 | 363.77 | 1.005 |
| row_edge_walk_forward_resume | 1,369.62 | 1,352.54 | 1.002 |
| row_edge_walk_reverse | 459.64 | 436.85 | 1.002 |
| row_edge_walk_reverse_resume | 1,130.05 | 1,386.72 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_present_walk_all | 262.21 | 262.04 | 1.003 |
| row_present_walk_forward | 368.98 | 367.84 | 1.004 |
| row_present_walk_forward_resume | 691.73 | 692.71 | 1.000 |
| row_present_walk_reverse | 891.11 | 892.09 | 1.002 |
| row_present_walk_reverse_resume | 786.62 | 784.50 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_outside_walk_forward | 363.28 | 362.63 | 1.004 |
| row_outside_walk_forward_resume | 705.24 | 723.30 | 1.002 |
| row_outside_walk_reverse | 440.92 | 441.57 | 1.003 |
| row_outside_walk_reverse_resume | 796.39 | 795.09 | 1.004 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_net_walk_all | 265.79 | 265.30 | 1.004 |
| row_net_walk_forward | 364.09 | 360.19 | 1.003 |
| row_net_walk_reverse | 435.38 | 431.32 | 1.003 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_walk_all | 261.07 | 260.42 | 1.004 |
| row_walk_batch31 | 309.57 | 308.92 | 1.002 |
| row_walk_batch32 | 308.75 | 307.29 | 1.004 |
| row_walk_batch33 | 317.22 | 315.75 | 1.004 |
| row_walk_forward | 367.02 | 364.59 | 1.004 |
| row_walk_forward_resume | 695.96 | 694.17 | 1.002 |
| row_walk_reverse | 435.22 | 434.41 | 0.999 |
| row_walk_reverse_resume | 1,575.19 | 1,200.36 | 1.000 |

### Resident count queries

The [resident queries](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/row.rs)
measure the ungrouped count over an indexed field. Only operations that
run for the given input have a separate comparison.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_batch_query_b31 | 3,000.00 | 2,989.75 | 1.000 |
| row_batch_query_b32 | 1,333.50 | 1,322.75 | 1.000 |
| row_batch_query_b33 | 1,375.00 | 1,364.75 | 1.000 |
| row_batch_query_forward | 3,104.50 | 3,104.50 | 1.006 |
| row_batch_query_forward_resume | 1,572.75 | 1,572.75 | 1.000 |
| row_batch_query_reverse | 1,458.50 | 1,468.75 | 1.000 |
| row_batch_query_reverse_resume | 1,739.75 | 1,708.50 | 1.000 |
| row_batch_query_whole | 1,354.50 | 1,312.50 | 1.007 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_sum_query_b31 | 1,354.00 | 1,375.00 | 1.000 |
| row_sum_query_b32 | 1,354.00 | 1,354.00 | 1.000 |
| row_sum_query_b33 | 1,333.50 | 1,333.50 | 1.000 |
| row_sum_query_forward | 1,395.50 | 1,395.50 | 1.000 |
| row_sum_query_forward_resume | 1,583.50 | 1,583.50 | 1.000 |
| row_sum_query_reverse | 1,479.25 | 1,479.00 | 1.000 |
| row_sum_query_reverse_resume | 1,802.25 | 1,781.25 | 1.000 |
| row_sum_query_whole | 1,395.50 | 1,375.00 | 1.007 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_limit_query_b31 | 1,333.50 | 1,333.50 | 1.000 |
| row_limit_query_b32 | 1,354.00 | 1,354.00 | 1.000 |
| row_limit_query_b33 | 1,333.50 | 1,333.50 | 1.000 |
| row_limit_query_forward | 1,416.50 | 1,417.00 | 1.000 |
| row_limit_query_forward_resume | 1,583.25 | 1,583.50 | 1.000 |
| row_limit_query_reverse | 1,541.50 | 1,541.50 | 1.006 |
| row_limit_query_reverse_resume | 1,708.50 | 1,708.50 | 1.000 |
| row_limit_query_whole | 1,270.75 | 1,271.00 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_route_query_b31 | 1,343.75 | 1,354.00 | 1.000 |
| row_route_query_b32 | 1,354.50 | 1,364.75 | 1.000 |
| row_route_query_b33 | 1,354.00 | 1,354.25 | 1.000 |
| row_route_query_forward | 1,437.50 | 1,447.75 | 1.000 |
| row_route_query_forward_resume | 1,604.50 | 1,604.00 | 1.000 |
| row_route_query_reverse | 1,479.25 | 1,500.00 | 1.000 |
| row_route_query_reverse_resume | 1,760.25 | 1,750.00 | 1.000 |
| row_route_query_whole | 1,281.25 | 1,291.50 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_edge_query_forward | 1,354.50 | 1,354.50 | 1.000 |
| row_edge_query_forward_resume | 1,583.50 | 1,593.75 | 1.000 |
| row_edge_query_reverse | 1,458.50 | 1,500.00 | 1.000 |
| row_edge_query_reverse_resume | 1,750.00 | 1,739.75 | 1.000 |
| row_edge_query_whole | 1,302.25 | 1,281.25 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_present_query_forward | 1,395.50 | 1,375.00 | 1.000 |
| row_present_query_forward_resume | 1,604.50 | 1,593.75 | 1.007 |
| row_present_query_reverse | 1,458.00 | 1,479.25 | 1.000 |
| row_present_query_reverse_resume | 1,739.50 | 1,739.50 | 1.000 |
| row_present_query_whole | 1,302.25 | 1,312.50 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_outside_query_forward | 1,427.25 | 1,416.50 | 1.000 |
| row_outside_query_forward_resume | 1,604.00 | 1,583.50 | 1.000 |
| row_outside_query_reverse | 1,521.00 | 1,520.50 | 1.000 |
| row_outside_query_reverse_resume | 1,729.00 | 1,708.50 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_net_query_forward | 1,437.50 | 1,437.50 | 1.000 |
| row_net_query_reverse | 1,479.25 | 1,468.75 | 1.000 |
| row_net_query_whole | 1,312.50 | 1,333.50 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| row_query_b31 | 1,375.00 | 1,375.00 | 1.000 |
| row_query_b32 | 1,354.50 | 1,354.00 | 1.000 |
| row_query_b33 | 1,364.75 | 1,354.50 | 1.000 |
| row_query_forward | 1,417.00 | 1,416.50 | 1.007 |
| row_query_forward_resume | 1,646.00 | 1,625.00 | 1.003 |
| row_query_reverse | 1,458.50 | 1,458.50 | 1.000 |
| row_query_reverse_resume | 1,729.00 | 1,750.00 | 1.000 |
| row_query_whole | 1,302.25 | 1,291.50 | 1.000 |

Across 49 isolated query comparisons the ratios were 1.000–1.007
in the full suite and 1.000 in the [focused repeat](row-count-replay.txt).
Switching all grouped operations gave 1.000–1.007 and 1.000.
At [256 queries per sample](row-count.md#longer-resident-samples)
the isolated comparisons measured 0.996–1.002× Rust.

## Field candidates

[`FieldIndex::candidates`](../../crates/kasumi-query/src/structured.rs)
unites postings over the whole collection or intersects them with
a subset. See the [report](candidate.md) for the exact size bounds,
tie rules, cursor fallback and comparison against a forced scan.

### Candidate arithmetic

The [scalar harness](../../crates/kasumi-query/src/structured/posting/kernels/candidate.rs)
measures each operation inline and via a separate C call.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_estimate_above | 0.58 | 0.58 | 1.000 |
| candidate_estimate_below | 0.58 | 0.58 | 0.999 |
| candidate_estimate_equal | 0.94 | 0.86 | 1.000 |
| candidate_estimate_mixed | 0.62 | 0.63 | 1.000 |
| candidate_estimate_overflow | 0.77 | 0.79 | 1.000 |
| candidate_estimate_wide | 0.60 | 0.60 | 1.000 |
| candidate_estimate_zero | 1.48 | 1.48 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_c_estimate_above | 0.83 | 0.93 | 0.895 |
| candidate_c_estimate_below | 1.02 | 1.22 | 0.857 |
| candidate_c_estimate_equal | 0.62 | 0.94 | 0.648 |
| candidate_c_estimate_mixed | 0.58 | 0.93 | 0.630 |
| candidate_c_estimate_overflow | 0.65 | 0.93 | 0.654 |
| candidate_c_estimate_wide | 0.90 | 0.92 | 0.911 |
| candidate_c_estimate_zero | 0.59 | 0.93 | 0.632 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_replace_above | 0.40 | 0.42 | 1.001 |
| candidate_replace_below | 0.51 | 0.57 | 1.000 |
| candidate_replace_equal | 1.13 | 1.13 | 0.999 |
| candidate_replace_first | 0.40 | 0.40 | 1.000 |
| candidate_replace_mixed | 1.13 | 1.13 | 1.000 |
| candidate_replace_wide | 0.40 | 0.40 | 1.001 |
| candidate_replace_zero | 0.40 | 0.40 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_c_replace_above | 0.40 | 0.92 | 0.430 |
| candidate_c_replace_below | 0.62 | 0.93 | 0.669 |
| candidate_c_replace_equal | 0.44 | 0.94 | 0.470 |
| candidate_c_replace_first | 0.40 | 0.93 | 0.430 |
| candidate_c_replace_mixed | 0.46 | 0.93 | 0.496 |
| candidate_c_replace_wide | 0.41 | 0.92 | 0.443 |
| candidate_c_replace_zero | 0.48 | 0.93 | 0.520 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_shorter_above | 0.40 | 0.40 | 1.000 |
| candidate_shorter_below | 0.41 | 0.41 | 0.999 |
| candidate_shorter_equal | 0.46 | 0.45 | 1.000 |
| candidate_shorter_first | 1.13 | 1.13 | 1.000 |
| candidate_shorter_mixed | 1.13 | 1.13 | 1.000 |
| candidate_shorter_wide | 0.54 | 0.85 | 0.999 |
| candidate_shorter_zero | 0.40 | 0.40 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_c_shorter_above | 0.43 | 0.93 | 0.462 |
| candidate_c_shorter_below | 0.41 | 0.95 | 0.433 |
| candidate_c_shorter_equal | 0.40 | 0.93 | 0.430 |
| candidate_c_shorter_first | 1.13 | 1.25 | 0.890 |
| candidate_c_shorter_mixed | 0.55 | 0.93 | 0.587 |
| candidate_c_shorter_wide | 1.13 | 1.25 | 0.886 |
| candidate_c_shorter_zero | 0.40 | 0.93 | 0.431 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_limit_above | 0.40 | 0.40 | 1.001 |
| candidate_limit_below | 0.41 | 0.41 | 1.001 |
| candidate_limit_equal | 0.40 | 0.40 | 1.001 |
| candidate_limit_first | 0.40 | 0.40 | 1.001 |
| candidate_limit_mixed | 0.41 | 0.40 | 1.000 |
| candidate_limit_wide | 0.40 | 0.40 | 1.000 |
| candidate_limit_zero | 0.41 | 0.41 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_c_limit_above | 0.40 | 0.92 | 0.431 |
| candidate_c_limit_below | 0.42 | 0.93 | 0.451 |
| candidate_c_limit_equal | 0.56 | 0.93 | 0.602 |
| candidate_c_limit_first | 0.53 | 0.93 | 0.477 |
| candidate_c_limit_mixed | 0.62 | 0.93 | 0.672 |
| candidate_c_limit_wide | 1.15 | 1.25 | 0.855 |
| candidate_c_limit_zero | 0.45 | 0.94 | 0.475 |

### Prepared candidate walks

The [prepared fixtures](../../crates/kasumi-query/src/structured/posting/candidate_walks.rs)
start with the index, universe and filter already built. Only decisions
reached by each fixture have individual timings.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_estimate_walk_equal | 1,523.44 | 1,520.88 | 1.003 |
| candidate_estimate_walk_first | 93.75 | 93.75 | 1.000 |
| candidate_estimate_walk_grow | 1,376.31 | 1,372.41 | 1.002 |
| candidate_estimate_walk_keep | 1,203.12 | 1,190.09 | 1.002 |
| candidate_estimate_walk_overlap | 1,888.03 | 1,898.47 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_replace_walk_equal | 1,535.16 | 1,557.28 | 0.999 |
| candidate_replace_walk_first | 93.75 | 93.75 | 1.000 |
| candidate_replace_walk_grow | 1,360.66 | 1,359.38 | 0.999 |
| candidate_replace_walk_keep | 2,653.62 | 2,656.28 | 1.000 |
| candidate_replace_walk_overlap | 3,730.47 | 3,536.44 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_shorter_walk_fallback | 3,569.00 | 3,566.41 | 1.000 |
| candidate_shorter_walk_posting | 2,082.06 | 2,087.25 | 0.999 |
| candidate_shorter_walk_probe | 567.75 | 567.75 | 1.000 |
| candidate_shorter_walk_tie | 2,085.94 | 2,080.75 | 0.998 |
| candidate_shorter_walk_universe | 2,117.19 | 2,138.03 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_limit_walk_absent | 2,098.97 | 2,044.28 | 1.000 |
| candidate_limit_walk_equal | 1,541.69 | 1,542.97 | 1.001 |
| candidate_limit_walk_fallback | 3,527.34 | 3,535.16 | 1.000 |
| candidate_limit_walk_first | 93.75 | 92.47 | 1.000 |
| candidate_limit_walk_grow | 1,382.81 | 1,390.62 | 0.999 |
| candidate_limit_walk_keep | 1,195.31 | 1,182.31 | 1.000 |
| candidate_limit_walk_miss | 88.56 | 88.53 | 1.000 |
| candidate_limit_walk_overlap | 4,184.88 | 4,183.59 | 1.000 |
| candidate_limit_walk_posting | 2,101.56 | 2,114.59 | 1.000 |
| candidate_limit_walk_probe | 572.94 | 575.50 | 1.000 |
| candidate_limit_walk_single | 132.81 | 132.81 | 1.000 |
| candidate_limit_walk_tie | 2,141.91 | 2,135.44 | 1.000 |
| candidate_limit_walk_universe | 2,125.00 | 2,119.81 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_walk_absent | 2,023.44 | 2,023.44 | 0.999 |
| candidate_walk_equal | 1,557.28 | 1,552.09 | 1.000 |
| candidate_walk_fallback | 3,502.62 | 3,496.09 | 1.000 |
| candidate_walk_first | 93.75 | 93.75 | 1.000 |
| candidate_walk_grow | 1,382.81 | 1,385.41 | 0.998 |
| candidate_walk_keep | 2,690.12 | 2,695.31 | 1.000 |
| candidate_walk_miss | 88.56 | 88.56 | 1.000 |
| candidate_walk_overlap | 4,391.94 | 4,368.47 | 1.001 |
| candidate_walk_posting | 2,123.69 | 2,118.47 | 1.002 |
| candidate_walk_probe | 567.75 | 572.94 | 0.995 |
| candidate_walk_single | 127.62 | 127.59 | 1.000 |
| candidate_walk_tie | 2,131.50 | 2,117.16 | 1.000 |
| candidate_walk_universe | 2,106.75 | 2,126.28 | 1.000 |

### Resident candidate queries

The [query fixtures](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/candidate.rs)
count matches over 64 indexed documents. Their correctness checks also
compare complete document pages to scans. Each sample executes 32 queries.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_estimate_query_all | 4,527.33 | 4,528.66 | 0.999 |
| candidate_estimate_query_equal | 2,114.59 | 2,114.58 | 0.999 |
| candidate_estimate_query_grow | 1,500.66 | 1,492.83 | 1.001 |
| candidate_estimate_query_keep | 3,082.05 | 3,070.31 | 0.998 |
| candidate_estimate_query_overlap | 2,605.47 | 2,581.38 | 0.999 |
| candidate_estimate_query_posting | 4,300.80 | 4,300.12 | 0.999 |
| candidate_estimate_query_tie | 2,666.02 | 2,669.91 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_replace_query_all | 4,510.42 | 4,531.25 | 0.999 |
| candidate_replace_query_equal | 2,139.31 | 2,146.47 | 1.001 |
| candidate_replace_query_grow | 1,492.84 | 1,495.44 | 1.000 |
| candidate_replace_query_keep | 3,088.53 | 3,075.52 | 1.000 |
| candidate_replace_query_overlap | 2,548.81 | 2,552.73 | 0.999 |
| candidate_replace_query_posting | 4,308.58 | 4,296.89 | 1.000 |
| candidate_replace_query_tie | 2,742.84 | 2,751.31 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_shorter_query_overlap | 2,595.05 | 2,670.56 | 0.997 |
| candidate_shorter_query_posting | 4,287.11 | 4,289.06 | 1.000 |
| candidate_shorter_query_tie | 2,722.66 | 2,714.83 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_limit_query_all | 4,538.41 | 4,544.27 | 1.001 |
| candidate_limit_query_equal | 2,120.45 | 2,137.36 | 1.001 |
| candidate_limit_query_grow | 1,491.53 | 1,487.64 | 1.003 |
| candidate_limit_query_keep | 3,077.47 | 3,083.98 | 1.000 |
| candidate_limit_query_overlap | 2,597.00 | 2,595.06 | 1.000 |
| candidate_limit_query_posting | 4,296.22 | 4,319.67 | 0.999 |
| candidate_limit_query_single | 2,388.67 | 2,376.31 | 1.000 |
| candidate_limit_query_tie | 2,709.64 | 2,714.19 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| candidate_query_all | 4,523.44 | 4,526.69 | 1.000 |
| candidate_query_equal | 2,106.12 | 2,099.62 | 1.002 |
| candidate_query_grow | 1,572.92 | 1,493.48 | 1.001 |
| candidate_query_keep | 3,093.09 | 3,087.23 | 1.001 |
| candidate_query_overlap | 2,563.14 | 2,553.39 | 1.001 |
| candidate_query_posting | 4,307.28 | 4,275.39 | 1.003 |
| candidate_query_single | 1,080.73 | 1,086.59 | 0.998 |
| candidate_query_tie | 2,728.52 | 2,724.61 | 1.001 |

Across 25 isolated query comparisons the ratios were 0.997–1.003
in the full suite and 0.998–1.003 in the [focused repeat](candidate-replay.txt).
Switching all grouped operations gave 0.998–1.003 and 0.998–1.001.

## Boolean candidates

[`Structured::candidates`](../../crates/kasumi-query/src/structured.rs)
combines child results for disjunctions, complements and conjunctions.
The [report](boolean.md) explains root sharing, tie decisions, exact
budget checks, cancellation and the comparison against scans.

### Boolean arithmetic

The [scalar harness](../../crates/kasumi-query/src/structured/posting/kernels/boolean.rs)
measures each operation inline and through a separate C call.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_swap_above | 0.40 | 0.40 | 0.999 |
| boolean_swap_below | 0.40 | 0.40 | 1.001 |
| boolean_swap_equal | 0.43 | 0.40 | 1.000 |
| boolean_swap_first | 0.40 | 0.40 | 1.000 |
| boolean_swap_mixed | 0.40 | 0.40 | 1.000 |
| boolean_swap_wide | 0.40 | 0.40 | 0.999 |
| boolean_swap_zero | 0.41 | 0.40 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_c_swap_above | 0.40 | 0.93 | 0.430 |
| boolean_c_swap_below | 0.45 | 0.92 | 0.475 |
| boolean_c_swap_equal | 0.55 | 0.92 | 0.596 |
| boolean_c_swap_first | 0.42 | 0.93 | 0.436 |
| boolean_c_swap_mixed | 0.57 | 0.95 | 0.551 |
| boolean_c_swap_wide | 0.48 | 0.94 | 0.499 |
| boolean_c_swap_zero | 0.47 | 0.93 | 0.513 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_nonempty_high | 0.42 | 0.42 | 0.999 |
| boolean_nonempty_many | 1.12 | 1.12 | 1.000 |
| boolean_nonempty_mixed | 0.42 | 0.42 | 1.000 |
| boolean_nonempty_one | 0.42 | 0.42 | 0.999 |
| boolean_nonempty_two | 0.42 | 0.42 | 1.000 |
| boolean_nonempty_wide | 0.42 | 0.42 | 1.000 |
| boolean_nonempty_zero | 0.46 | 0.48 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_c_nonempty_high | 0.43 | 0.93 | 0.459 |
| boolean_c_nonempty_many | 0.42 | 0.93 | 0.456 |
| boolean_c_nonempty_mixed | 0.44 | 0.93 | 0.474 |
| boolean_c_nonempty_one | 0.42 | 0.93 | 0.459 |
| boolean_c_nonempty_two | 0.42 | 0.93 | 0.457 |
| boolean_c_nonempty_wide | 0.42 | 0.92 | 0.457 |
| boolean_c_nonempty_zero | 0.42 | 0.93 | 0.458 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_limit_above | 0.40 | 0.40 | 0.999 |
| boolean_limit_below | 0.40 | 0.40 | 1.000 |
| boolean_limit_equal | 0.41 | 0.40 | 1.000 |
| boolean_limit_first | 0.40 | 0.40 | 0.999 |
| boolean_limit_mixed | 0.40 | 0.41 | 1.000 |
| boolean_limit_wide | 0.51 | 0.43 | 1.000 |
| boolean_limit_zero | 0.52 | 0.45 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_c_limit_above | 0.56 | 0.93 | 0.596 |
| boolean_c_limit_below | 0.41 | 0.93 | 0.438 |
| boolean_c_limit_equal | 0.74 | 1.03 | 0.663 |
| boolean_c_limit_first | 0.41 | 0.93 | 0.435 |
| boolean_c_limit_mixed | 0.46 | 0.93 | 0.500 |
| boolean_c_limit_wide | 0.43 | 0.93 | 0.442 |
| boolean_c_limit_zero | 0.60 | 0.93 | 0.655 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_minus_above | 0.41 | 0.42 | 1.000 |
| boolean_minus_below | 0.40 | 0.40 | 1.000 |
| boolean_minus_equal | 0.40 | 0.40 | 1.000 |
| boolean_minus_first | 0.40 | 0.40 | 1.000 |
| boolean_minus_mixed | 0.43 | 0.41 | 1.001 |
| boolean_minus_wide | 0.43 | 0.41 | 1.000 |
| boolean_minus_zero | 0.54 | 0.71 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_c_minus_above | 0.47 | 0.93 | 0.480 |
| boolean_c_minus_below | 0.40 | 0.92 | 0.431 |
| boolean_c_minus_equal | 0.40 | 0.93 | 0.435 |
| boolean_c_minus_first | 0.40 | 0.93 | 0.432 |
| boolean_c_minus_mixed | 0.40 | 0.93 | 0.431 |
| boolean_c_minus_wide | 0.58 | 0.95 | 0.609 |
| boolean_c_minus_zero | 0.43 | 0.93 | 0.437 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_half_above | 0.55 | 0.50 | 0.999 |
| boolean_half_below | 0.45 | 0.45 | 1.001 |
| boolean_half_equal | 0.48 | 0.50 | 1.000 |
| boolean_half_first | 0.58 | 0.63 | 1.001 |
| boolean_half_mixed | 0.45 | 0.45 | 0.999 |
| boolean_half_wide | 0.45 | 0.45 | 1.000 |
| boolean_half_zero | 0.46 | 0.47 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_c_half_above | 0.45 | 0.93 | 0.489 |
| boolean_c_half_below | 0.81 | 1.18 | 0.823 |
| boolean_c_half_equal | 0.50 | 0.95 | 0.502 |
| boolean_c_half_first | 0.64 | 0.95 | 0.697 |
| boolean_c_half_mixed | 0.49 | 0.93 | 0.509 |
| boolean_c_half_wide | 0.46 | 0.93 | 0.491 |
| boolean_c_half_zero | 0.52 | 0.93 | 0.560 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_stop_high | 0.43 | 0.42 | 1.000 |
| boolean_stop_many | 0.42 | 0.42 | 0.999 |
| boolean_stop_mixed | 0.42 | 0.43 | 1.000 |
| boolean_stop_one | 0.42 | 0.42 | 1.000 |
| boolean_stop_two | 0.42 | 0.42 | 1.000 |
| boolean_stop_wide | 0.43 | 0.43 | 1.000 |
| boolean_stop_zero | 0.43 | 0.43 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_c_stop_high | 0.42 | 0.93 | 0.458 |
| boolean_c_stop_many | 0.42 | 0.93 | 0.458 |
| boolean_c_stop_mixed | 0.44 | 0.93 | 0.470 |
| boolean_c_stop_one | 0.55 | 1.05 | 0.523 |
| boolean_c_stop_two | 0.43 | 0.92 | 0.459 |
| boolean_c_stop_wide | 0.42 | 0.93 | 0.459 |
| boolean_c_stop_zero | 0.60 | 0.94 | 0.644 |

### Prepared Boolean walks

The [prepared fixtures](../../crates/kasumi-query/src/structured/posting/boolean_walks.rs)
start with the index and filter built. The first six tables isolate
one operation. The last switches all grouped operations together.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_swap_walk_distinct | 766.94 | 763.03 | 1.003 |
| boolean_swap_walk_empty | 210.94 | 210.94 | 1.012 |
| boolean_swap_walk_equal | 3,384.09 | 3,385.44 | 1.002 |
| boolean_swap_walk_first | 216.12 | 213.56 | 1.003 |
| boolean_swap_walk_grow | 1,167.97 | 1,182.28 | 1.000 |
| boolean_swap_walk_keep | 1,040.34 | 1,039.06 | 1.004 |
| boolean_swap_walk_overlap | 1,354.16 | 1,351.56 | 1.001 |
| boolean_swap_walk_shared | 221.31 | 221.34 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_nonempty_walk_distinct | 772.16 | 770.81 | 1.003 |
| boolean_nonempty_walk_empty | 406.25 | 403.66 | 1.006 |
| boolean_nonempty_walk_equal | 1,497.38 | 1,500.00 | 1.000 |
| boolean_nonempty_walk_first | 213.56 | 213.56 | 1.006 |
| boolean_nonempty_walk_grow | 1,156.25 | 1,156.28 | 1.000 |
| boolean_nonempty_walk_keep | 1,031.25 | 1,026.03 | 1.000 |
| boolean_nonempty_walk_overlap | 1,351.56 | 1,341.16 | 1.000 |
| boolean_nonempty_walk_shared | 444.00 | 437.50 | 1.006 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_limit_walk_above | 2,078.12 | 2,057.25 | 1.001 |
| boolean_limit_walk_below | 1,567.72 | 1,567.69 | 1.000 |
| boolean_limit_walk_distinct | 786.47 | 787.78 | 1.000 |
| boolean_limit_walk_empty | 210.94 | 210.94 | 1.006 |
| boolean_limit_walk_equal | 1,496.06 | 1,497.41 | 0.996 |
| boolean_limit_walk_first | 216.12 | 216.12 | 1.006 |
| boolean_limit_walk_full | 1,678.38 | 1,673.19 | 1.000 |
| boolean_limit_walk_grow | 1,165.34 | 1,165.38 | 1.002 |
| boolean_limit_walk_keep | 1,048.19 | 1,050.81 | 1.002 |
| boolean_limit_walk_none | 127.62 | 127.62 | 1.000 |
| boolean_limit_walk_overlap | 1,359.38 | 1,355.50 | 1.002 |
| boolean_limit_walk_shared | 221.34 | 218.75 | 1.000 |
| boolean_limit_walk_tie | 1,615.88 | 1,615.88 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_minus_walk_above | 2,063.78 | 2,062.50 | 1.000 |
| boolean_minus_walk_below | 1,559.91 | 1,562.50 | 1.000 |
| boolean_minus_walk_full | 1,617.19 | 1,611.97 | 1.001 |
| boolean_minus_walk_none | 127.62 | 127.62 | 1.000 |
| boolean_minus_walk_tie | 1,598.94 | 1,596.31 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_half_walk_above | 2,095.06 | 2,071.59 | 1.001 |
| boolean_half_walk_below | 1,562.50 | 1,565.09 | 1.000 |
| boolean_half_walk_full | 1,579.47 | 1,582.03 | 1.000 |
| boolean_half_walk_none | 127.62 | 127.62 | 1.010 |
| boolean_half_walk_tie | 1,593.75 | 1,593.75 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_stop_walk_early | 114.56 | 114.56 | 1.000 |
| boolean_stop_walk_hits | 692.69 | 690.12 | 1.002 |
| boolean_stop_walk_late | 631.50 | 630.19 | 1.004 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_walk_above | 4,565.06 | 4,561.19 | 1.000 |
| boolean_walk_below | 1,575.53 | 1,567.69 | 1.002 |
| boolean_walk_distinct | 774.72 | 774.75 | 1.002 |
| boolean_walk_early | 113.28 | 114.56 | 1.000 |
| boolean_walk_empty | 399.72 | 398.44 | 1.006 |
| boolean_walk_equal | 3,393.25 | 2,454.44 | 1.002 |
| boolean_walk_first | 414.06 | 411.50 | 1.000 |
| boolean_walk_full | 1,669.28 | 1,668.00 | 1.000 |
| boolean_walk_grow | 1,203.12 | 1,188.78 | 1.000 |
| boolean_walk_hits | 697.91 | 696.59 | 1.000 |
| boolean_walk_keep | 1,026.03 | 1,027.34 | 1.001 |
| boolean_walk_late | 626.28 | 625.00 | 1.002 |
| boolean_walk_none | 127.62 | 127.56 | 1.000 |
| boolean_walk_overlap | 1,364.56 | 1,363.28 | 1.000 |
| boolean_walk_shared | 218.75 | 218.75 | 1.000 |
| boolean_walk_tie | 1,593.75 | 1,585.94 | 1.001 |

### Resident Boolean queries

The [query fixtures](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/boolean.rs)
execute 32 counts over 64 documents per sample. Checks outside the
timed loop compare pages and counts with forced scans.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_swap_query_empty | 1,174.48 | 1,172.52 | 1.003 |
| boolean_swap_query_grow | 1,629.58 | 1,630.19 | 1.000 |
| boolean_swap_query_keep | 1,641.92 | 1,633.47 | 1.000 |
| boolean_swap_query_mixed | 3,828.12 | 3,817.70 | 0.999 |
| boolean_swap_query_nested | 2,951.17 | 2,962.23 | 0.999 |
| boolean_swap_query_overlap | 2,837.89 | 2,896.47 | 0.998 |
| boolean_swap_query_shared | 1,486.33 | 1,492.84 | 1.001 |
| boolean_swap_query_tie | 2,324.22 | 2,322.91 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_nonempty_query_empty | 2,660.16 | 2,654.31 | 1.003 |
| boolean_nonempty_query_grow | 1,626.95 | 1,628.91 | 1.000 |
| boolean_nonempty_query_keep | 1,631.50 | 1,626.95 | 1.001 |
| boolean_nonempty_query_mixed | 3,925.78 | 3,893.88 | 1.000 |
| boolean_nonempty_query_nested | 6,225.27 | 6,238.28 | 1.000 |
| boolean_nonempty_query_overlap | 2,864.58 | 2,853.53 | 1.001 |
| boolean_nonempty_query_shared | 2,040.36 | 2,501.30 | 1.000 |
| boolean_nonempty_query_tie | 2,363.28 | 2,362.62 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_limit_query_empty | 2,652.34 | 2,557.95 | 1.001 |
| boolean_limit_query_grow | 1,629.56 | 1,633.45 | 0.999 |
| boolean_limit_query_half | 3,487.64 | 3,476.58 | 1.001 |
| boolean_limit_query_keep | 1,636.72 | 1,643.25 | 1.000 |
| boolean_limit_query_large | 6,505.20 | 6,546.88 | 0.999 |
| boolean_limit_query_mixed | 3,891.92 | 3,890.62 | 0.999 |
| boolean_limit_query_nested | 2,976.58 | 2,962.25 | 1.001 |
| boolean_limit_query_overlap | 2,864.58 | 2,862.00 | 1.002 |
| boolean_limit_query_shared | 1,489.58 | 1,483.72 | 1.000 |
| boolean_limit_query_small | 2,898.44 | 2,902.34 | 0.999 |
| boolean_limit_query_subset | 3,266.27 | 3,274.75 | 0.998 |
| boolean_limit_query_tie | 2,349.61 | 2,360.69 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_minus_query_half | 3,623.69 | 3,510.41 | 0.999 |
| boolean_minus_query_large | 6,413.42 | 6,406.25 | 0.999 |
| boolean_minus_query_mixed | 3,886.06 | 3,925.78 | 0.999 |
| boolean_minus_query_nested | 2,951.17 | 2,949.22 | 0.999 |
| boolean_minus_query_small | 2,951.17 | 3,574.88 | 0.999 |
| boolean_minus_query_subset | 3,322.27 | 3,337.89 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_half_query_half | 3,526.03 | 3,507.83 | 0.999 |
| boolean_half_query_large | 6,472.02 | 6,504.56 | 1.000 |
| boolean_half_query_mixed | 3,848.31 | 3,856.14 | 0.996 |
| boolean_half_query_nested | 2,934.89 | 2,940.77 | 0.999 |
| boolean_half_query_small | 2,913.41 | 2,912.12 | 0.999 |
| boolean_half_query_subset | 3,300.12 | 3,304.05 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_stop_query_halt | 1,873.70 | 1,875.64 | 1.001 |
| boolean_stop_query_mixed | 3,848.31 | 3,854.81 | 0.997 |
| boolean_stop_query_subset | 3,324.22 | 3,323.58 | 0.999 |
| boolean_stop_query_survive | 2,730.45 | 2,725.91 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| boolean_query_empty | 1,189.44 | 1,190.11 | 1.000 |
| boolean_query_grow | 1,634.77 | 1,637.38 | 1.002 |
| boolean_query_half | 3,488.94 | 3,486.33 | 1.000 |
| boolean_query_halt | 1,839.84 | 1,823.56 | 1.004 |
| boolean_query_keep | 1,649.09 | 1,643.88 | 1.001 |
| boolean_query_large | 6,502.59 | 6,485.03 | 1.000 |
| boolean_query_mixed | 3,855.47 | 3,869.78 | 0.998 |
| boolean_query_nested | 2,969.41 | 2,980.47 | 0.996 |
| boolean_query_overlap | 2,853.52 | 2,843.75 | 1.001 |
| boolean_query_shared | 1,520.19 | 1,526.05 | 1.002 |
| boolean_query_small | 2,970.70 | 2,948.58 | 0.999 |
| boolean_query_subset | 3,304.69 | 3,319.00 | 1.000 |
| boolean_query_survive | 2,788.41 | 2,811.86 | 1.002 |
| boolean_query_tie | 2,386.06 | 2,390.62 | 0.998 |

Across 44 isolated query comparisons the ratios were 0.996–1.003
in the full suite and 0.999–1.002 in the [focused repeat](boolean-replay.txt).
Switching all grouped operations gave 0.996–1.004 and 0.998–1.002.

## Narrow subsets

After a previous conjunct narrows the set of IDs,
[`Structured::candidates`](../../crates/kasumi-query/src/structured.rs)
can check a range directly against the surviving records. The
[report](narrow.md) covers equality, overflow, missing estimates
and the order of reads and cancellation.

### Narrow range arithmetic

The [scalar harness](../../crates/kasumi-query/src/structured/sparse/kernels.rs)
uses 4,096 inputs repeated 32 times. It calls the inline helper
or the separate C export against the original Rust operation.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_cutoff_above | 0.57 | 0.57 | 1.000 |
| narrow_cutoff_below | 0.57 | 0.57 | 1.000 |
| narrow_cutoff_empty | 0.58 | 0.58 | 1.000 |
| narrow_cutoff_equal | 0.57 | 0.57 | 1.000 |
| narrow_cutoff_mixed | 0.57 | 0.57 | 1.000 |
| narrow_cutoff_overflow | 0.57 | 0.57 | 1.000 |
| narrow_cutoff_round | 0.57 | 0.57 | 1.001 |
| narrow_cutoff_wide | 0.73 | 0.58 | 1.000 |
| narrow_cutoff_zero | 0.58 | 0.58 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_c_cutoff_above | 0.57 | 1.09 | 0.532 |
| narrow_c_cutoff_below | 0.57 | 1.09 | 0.529 |
| narrow_c_cutoff_empty | 0.57 | 1.09 | 0.533 |
| narrow_c_cutoff_equal | 0.57 | 1.08 | 0.528 |
| narrow_c_cutoff_mixed | 0.57 | 1.09 | 0.533 |
| narrow_c_cutoff_overflow | 0.57 | 1.08 | 0.528 |
| narrow_c_cutoff_round | 0.57 | 1.09 | 0.530 |
| narrow_c_cutoff_wide | 0.57 | 1.08 | 0.530 |
| narrow_c_cutoff_zero | 0.58 | 1.11 | 0.532 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_estimate_above | 0.40 | 0.40 | 1.000 |
| narrow_estimate_below | 0.40 | 0.40 | 1.000 |
| narrow_estimate_equal | 0.40 | 0.40 | 1.000 |
| narrow_estimate_first | 0.41 | 0.41 | 0.999 |
| narrow_estimate_high | 0.40 | 0.40 | 0.999 |
| narrow_estimate_last | 0.40 | 0.40 | 1.000 |
| narrow_estimate_mixed | 0.40 | 0.40 | 1.001 |
| narrow_estimate_wide | 0.40 | 0.40 | 1.000 |
| narrow_estimate_zero | 0.40 | 0.40 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_c_estimate_above | 0.61 | 0.95 | 0.610 |
| narrow_c_estimate_below | 0.42 | 0.93 | 0.460 |
| narrow_c_estimate_equal | 0.40 | 0.92 | 0.431 |
| narrow_c_estimate_first | 0.40 | 0.92 | 0.434 |
| narrow_c_estimate_high | 0.51 | 0.94 | 0.545 |
| narrow_c_estimate_last | 0.46 | 0.92 | 0.500 |
| narrow_c_estimate_mixed | 0.40 | 0.92 | 0.430 |
| narrow_c_estimate_wide | 0.40 | 0.93 | 0.437 |
| narrow_c_estimate_zero | 0.42 | 0.92 | 0.444 |

### Prepared narrow range walks

The [prepared cases](../../crates/kasumi-query/src/structured/sparse/narrow_walks.rs)
run 16 selections per sample. Only subsets strictly below the cutoff
reach the estimate comparison.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_cutoff_walk_above | 1,653.66 | 1,660.16 | 1.000 |
| narrow_cutoff_walk_archived | 1,744.78 | 1,734.38 | 1.001 |
| narrow_cutoff_walk_below | 1,713.53 | 1,709.66 | 1.000 |
| narrow_cutoff_walk_empty | 237.00 | 237.00 | 1.000 |
| narrow_cutoff_walk_equal | 820.31 | 822.94 | 1.000 |
| narrow_cutoff_walk_larger | 1,710.94 | 1,705.75 | 1.001 |
| narrow_cutoff_walk_live | 1,649.75 | 1,648.44 | 1.002 |
| narrow_cutoff_walk_miss | 315.12 | 320.31 | 1.004 |
| narrow_cutoff_walk_mixed | 1,381.53 | 1,385.38 | 1.001 |
| narrow_cutoff_walk_round | 1,940.12 | 1,941.41 | 1.001 |
| narrow_cutoff_walk_smaller | 739.56 | 737.00 | 1.000 |
| narrow_cutoff_walk_tie | 1,625.00 | 1,625.00 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_estimate_walk_archived | 872.41 | 875.00 | 0.999 |
| narrow_estimate_walk_below | 1,708.31 | 1,714.84 | 0.999 |
| narrow_estimate_walk_empty | 244.81 | 244.78 | 1.005 |
| narrow_estimate_walk_equal | 1,679.69 | 1,682.25 | 1.003 |
| narrow_estimate_walk_larger | 1,743.47 | 1,743.50 | 1.000 |
| narrow_estimate_walk_live | 1,661.47 | 1,664.03 | 1.000 |
| narrow_estimate_walk_miss | 320.31 | 317.69 | 1.008 |
| narrow_estimate_walk_mixed | 1,395.84 | 1,393.25 | 1.001 |
| narrow_estimate_walk_round | 1,925.78 | 1,929.69 | 1.001 |
| narrow_estimate_walk_smaller | 742.19 | 742.19 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_walk_above | 1,595.06 | 1,592.47 | 1.000 |
| narrow_walk_archived | 875.00 | 867.19 | 1.000 |
| narrow_walk_below | 1,710.94 | 1,710.94 | 1.000 |
| narrow_walk_empty | 239.62 | 239.62 | 1.000 |
| narrow_walk_equal | 1,691.44 | 1,700.53 | 1.002 |
| narrow_walk_larger | 1,756.53 | 1,755.22 | 1.000 |
| narrow_walk_live | 1,660.16 | 1,661.44 | 1.001 |
| narrow_walk_miss | 329.41 | 324.22 | 1.004 |
| narrow_walk_mixed | 1,389.34 | 1,391.94 | 0.998 |
| narrow_walk_round | 1,962.22 | 1,958.34 | 1.000 |
| narrow_walk_smaller | 740.91 | 744.78 | 1.000 |
| narrow_walk_tie | 1,531.25 | 1,535.12 | 1.001 |

### Resident narrow range queries

The [query cases](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/narrow.rs)
execute 32 counts per sample over 64 indexed documents. Outside the
timed loop, pages and counts are compared with a document scan.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_cutoff_query_above | 4,483.08 | 4,503.25 | 0.999 |
| narrow_cutoff_query_all | 3,184.23 | 3,305.34 | 1.000 |
| narrow_cutoff_query_below | 5,079.44 | 5,063.80 | 1.000 |
| narrow_cutoff_query_eighth | 4,056.64 | 4,067.70 | 1.000 |
| narrow_cutoff_query_equal | 2,441.41 | 2,440.11 | 1.002 |
| narrow_cutoff_query_larger | 3,250.00 | 3,238.92 | 1.002 |
| narrow_cutoff_query_miss | 3,094.39 | 3,092.44 | 1.002 |
| narrow_cutoff_query_smaller | 2,243.48 | 2,222.00 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_estimate_query_all | 3,121.11 | 3,113.27 | 1.000 |
| narrow_estimate_query_below | 5,010.42 | 5,003.25 | 1.000 |
| narrow_estimate_query_equal | 2,452.47 | 2,469.39 | 1.001 |
| narrow_estimate_query_larger | 3,258.47 | 3,261.72 | 1.000 |
| narrow_estimate_query_miss | 4,835.28 | 5,339.84 | 1.000 |
| narrow_estimate_query_smaller | 2,213.55 | 2,210.94 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| narrow_query_above | 4,477.22 | 4,475.27 | 1.003 |
| narrow_query_all | 3,171.22 | 3,151.70 | 1.000 |
| narrow_query_below | 5,062.50 | 5,038.41 | 1.001 |
| narrow_query_eighth | 4,102.22 | 4,082.02 | 1.002 |
| narrow_query_equal | 2,461.59 | 2,449.22 | 1.002 |
| narrow_query_larger | 3,238.28 | 3,241.53 | 1.000 |
| narrow_query_miss | 3,100.91 | 3,087.89 | 1.001 |
| narrow_query_smaller | 2,282.56 | 2,257.81 | 1.001 |

Across 14 isolated query comparisons the ratios were 0.999–1.002
in the full suite and 1.000–1.002 in the [focused repeat](narrow-estimate-replay.txt).
Switching all grouped operations gave 1.000–1.003 and 1.000–1.002.

## Range estimates

[`Structured::estimate`](../../crates/kasumi-query/src/structured.rs)
bounds the posting work used for conjunction ordering and the direct
read decision. The [report](estimate.md) covers both exact completion
and early exit. The [strict cutoff comparison](estimate.md#strict-one-eighth-cutoff)
covers the compiler change.

### Range estimate arithmetic

The [scalar cases](../../crates/kasumi-query/src/structured/sparse/estimate/kernels.rs)
use 4,096 inputs repeated 32 times for each operation. The C export
uses the same Rust baseline as the inline helper.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_limit_above | 0.42 | 0.43 | 1.000 |
| estimate_limit_below | 0.42 | 0.42 | 1.000 |
| estimate_limit_equal | 0.42 | 0.42 | 1.000 |
| estimate_limit_high | 0.42 | 0.42 | 1.001 |
| estimate_limit_last | 0.42 | 0.42 | 1.000 |
| estimate_limit_mixed | 0.42 | 0.42 | 1.000 |
| estimate_limit_one | 0.42 | 0.42 | 1.000 |
| estimate_limit_wide | 0.42 | 0.42 | 1.000 |
| estimate_limit_zero | 1.12 | 1.12 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_c_limit_above | 0.43 | 0.93 | 0.461 |
| estimate_c_limit_below | 0.45 | 0.93 | 0.488 |
| estimate_c_limit_equal | 0.54 | 0.95 | 0.572 |
| estimate_c_limit_high | 0.42 | 0.93 | 0.459 |
| estimate_c_limit_last | 0.42 | 0.92 | 0.457 |
| estimate_c_limit_mixed | 0.42 | 0.92 | 0.457 |
| estimate_c_limit_one | 0.42 | 0.93 | 0.457 |
| estimate_c_limit_wide | 0.43 | 0.94 | 0.460 |
| estimate_c_limit_zero | 0.42 | 0.92 | 0.457 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_add_above | 0.40 | 0.40 | 1.000 |
| estimate_add_below | 0.40 | 0.40 | 1.000 |
| estimate_add_equal | 0.40 | 0.40 | 1.000 |
| estimate_add_first | 0.40 | 0.40 | 1.000 |
| estimate_add_last | 0.40 | 0.42 | 0.999 |
| estimate_add_mixed | 0.40 | 0.40 | 1.000 |
| estimate_add_overflow | 0.40 | 0.40 | 1.000 |
| estimate_add_wide | 0.40 | 0.40 | 1.000 |
| estimate_add_zero | 0.40 | 0.40 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_c_add_above | 0.43 | 0.93 | 0.466 |
| estimate_c_add_below | 0.43 | 0.93 | 0.470 |
| estimate_c_add_equal | 0.67 | 0.93 | 0.720 |
| estimate_c_add_first | 0.44 | 0.92 | 0.481 |
| estimate_c_add_last | 1.06 | 1.25 | 0.846 |
| estimate_c_add_mixed | 0.42 | 0.92 | 0.459 |
| estimate_c_add_overflow | 0.40 | 0.93 | 0.431 |
| estimate_c_add_wide | 0.40 | 0.93 | 0.430 |
| estimate_c_add_zero | 0.86 | 1.10 | 0.679 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_stop_above | 0.72 | 0.70 | 0.999 |
| estimate_stop_below | 0.75 | 0.73 | 1.000 |
| estimate_stop_both | 0.50 | 0.66 | 0.999 |
| estimate_stop_equal | 0.50 | 0.51 | 0.998 |
| estimate_stop_high | 0.76 | 0.76 | 1.001 |
| estimate_stop_last | 0.49 | 0.49 | 1.001 |
| estimate_stop_mixed | 0.73 | 0.74 | 1.000 |
| estimate_stop_ordinal | 0.76 | 0.75 | 0.999 |
| estimate_stop_zero | 0.49 | 0.49 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_c_stop_above | 0.85 | 0.92 | 0.898 |
| estimate_c_stop_below | 0.92 | 0.92 | 0.949 |
| estimate_c_stop_both | 0.88 | 0.93 | 0.920 |
| estimate_c_stop_equal | 1.12 | 0.95 | 0.961 |
| estimate_c_stop_high | 0.88 | 0.92 | 0.923 |
| estimate_c_stop_last | 0.91 | 0.92 | 0.976 |
| estimate_c_stop_mixed | 0.91 | 0.93 | 0.907 |
| estimate_c_stop_ordinal | 0.87 | 0.93 | 0.947 |
| estimate_c_stop_zero | 1.09 | 1.05 | 0.970 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_broad_above | 0.40 | 0.40 | 1.000 |
| estimate_broad_below | 0.40 | 0.40 | 1.000 |
| estimate_broad_equal | 0.40 | 0.40 | 1.000 |
| estimate_broad_first | 0.40 | 0.40 | 1.000 |
| estimate_broad_high | 0.40 | 0.40 | 1.000 |
| estimate_broad_last | 0.40 | 0.40 | 1.000 |
| estimate_broad_mixed | 0.40 | 0.40 | 1.000 |
| estimate_broad_wide | 0.40 | 0.40 | 1.000 |
| estimate_broad_zero | 0.63 | 0.55 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_c_broad_above | 0.40 | 0.92 | 0.435 |
| estimate_c_broad_below | 0.48 | 0.93 | 0.488 |
| estimate_c_broad_equal | 0.42 | 0.92 | 0.461 |
| estimate_c_broad_first | 0.44 | 0.92 | 0.434 |
| estimate_c_broad_high | 0.51 | 0.92 | 0.550 |
| estimate_c_broad_last | 1.13 | 1.11 | 0.861 |
| estimate_c_broad_mixed | 0.51 | 0.93 | 0.551 |
| estimate_c_broad_wide | 0.49 | 0.92 | 0.532 |
| estimate_c_broad_zero | 0.40 | 0.92 | 0.430 |

### Prepared range estimates

The [prepared walks](../../crates/kasumi-query/src/structured/sparse/estimate_walks.rs)
run 16 estimates per sample. These include ranges of 4,096 and
4,097 distinct scalar keys.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_limit_walk_cap | 18,994.81 | 18,990.88 | 1.000 |
| estimate_limit_walk_cap_over | 18,765.62 | 18,829.41 | 1.000 |
| estimate_limit_walk_exact | 179.69 | 179.69 | 1.007 |
| estimate_limit_walk_first | 135.38 | 135.38 | 1.000 |
| estimate_limit_walk_floor | 312.50 | 309.88 | 1.000 |
| estimate_limit_walk_miss | 114.56 | 114.56 | 1.000 |
| estimate_limit_walk_one | 143.25 | 135.44 | 1.000 |
| estimate_limit_walk_over | 144.53 | 143.25 | 1.000 |
| estimate_limit_walk_uneven | 192.75 | 192.69 | 1.000 |
| estimate_limit_walk_zero | 140.62 | 138.06 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_add_walk_cap | 19,364.56 | 19,078.09 | 1.000 |
| estimate_add_walk_cap_over | 18,690.09 | 18,694.03 | 1.000 |
| estimate_add_walk_exact | 145.81 | 145.81 | 1.000 |
| estimate_add_walk_first | 135.41 | 135.38 | 1.000 |
| estimate_add_walk_floor | 145.81 | 145.81 | 1.000 |
| estimate_add_walk_one | 135.44 | 135.44 | 1.000 |
| estimate_add_walk_over | 143.25 | 143.25 | 1.000 |
| estimate_add_walk_uneven | 191.41 | 190.12 | 1.000 |
| estimate_add_walk_zero | 139.34 | 138.00 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_stop_walk_cap | 18,783.81 | 18,842.47 | 1.000 |
| estimate_stop_walk_cap_over | 18,819.00 | 18,708.34 | 1.001 |
| estimate_stop_walk_exact | 179.69 | 177.12 | 1.000 |
| estimate_stop_walk_first | 135.38 | 135.38 | 1.000 |
| estimate_stop_walk_floor | 179.69 | 179.69 | 1.004 |
| estimate_stop_walk_one | 171.88 | 170.59 | 1.000 |
| estimate_stop_walk_over | 148.44 | 148.44 | 1.000 |
| estimate_stop_walk_uneven | 171.88 | 164.06 | 1.000 |
| estimate_stop_walk_zero | 139.34 | 139.34 | 1.009 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_broad_walk_cap_over | 18,746.09 | 18,729.19 | 1.000 |
| estimate_broad_walk_first | 135.38 | 134.09 | 1.003 |
| estimate_broad_walk_floor | 143.25 | 143.25 | 1.000 |
| estimate_broad_walk_over | 145.81 | 145.81 | 1.000 |
| estimate_broad_walk_zero | 135.44 | 135.44 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_walk_cap | 18,783.88 | 18,785.16 | 1.000 |
| estimate_walk_cap_over | 18,694.00 | 18,701.84 | 1.000 |
| estimate_walk_exact | 152.34 | 151.06 | 1.000 |
| estimate_walk_first | 135.38 | 135.38 | 1.008 |
| estimate_walk_floor | 164.03 | 151.03 | 1.004 |
| estimate_walk_miss | 117.19 | 114.56 | 1.000 |
| estimate_walk_one | 143.25 | 143.19 | 1.009 |
| estimate_walk_over | 145.84 | 145.88 | 1.000 |
| estimate_walk_uneven | 192.72 | 192.72 | 1.000 |
| estimate_walk_zero | 302.06 | 299.44 | 1.000 |

### Resident queries with range estimates

The [query cases](../../crates/kasumi-query/src/group_counts/makoto/ordered_pages/estimate.rs)
execute 32 counts per sample over 64 or 4,098 indexed documents.
Outside the timed loop the tests check complete pages, counts,
budget errors and the order of document reads.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_limit_query_absent | 1,796.22 | 1,793.61 | 1.000 |
| estimate_limit_query_cap_above | 1,945.95 | 1,940.77 | 1.002 |
| estimate_limit_query_cap_below | 1,972.00 | 1,952.48 | 1.001 |
| estimate_limit_query_cap_equal | 1,929.05 | 1,921.20 | 1.001 |
| estimate_limit_query_cross | 3,170.56 | 3,169.91 | 1.001 |
| estimate_limit_query_deferred | 3,049.47 | 3,033.84 | 1.002 |
| estimate_limit_query_late | 6,123.06 | 6,124.34 | 1.002 |
| estimate_limit_query_multi | 6,491.53 | 6,488.94 | 1.000 |
| estimate_limit_query_short | 2,684.91 | 2,666.67 | 1.000 |
| estimate_limit_query_single | 3,149.09 | 3,132.16 | 1.003 |
| estimate_limit_query_tie | 2,413.42 | 2,404.30 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_add_query_cap_above | 1,971.34 | 1,957.70 | 1.000 |
| estimate_add_query_cap_below | 1,955.08 | 1,959.64 | 1.001 |
| estimate_add_query_cap_equal | 1,946.61 | 1,943.36 | 1.001 |
| estimate_add_query_cross | 3,234.38 | 3,223.95 | 1.000 |
| estimate_add_query_deferred | 3,036.45 | 3,045.58 | 1.002 |
| estimate_add_query_late | 6,144.52 | 6,122.41 | 1.002 |
| estimate_add_query_multi | 6,594.41 | 6,591.14 | 0.999 |
| estimate_add_query_short | 2,671.22 | 2,672.53 | 1.000 |
| estimate_add_query_single | 3,197.92 | 3,178.39 | 1.004 |
| estimate_add_query_tie | 2,396.48 | 2,394.53 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_stop_query_cap_above | 1,958.33 | 1,953.12 | 1.003 |
| estimate_stop_query_cap_below | 1,964.20 | 1,970.69 | 0.998 |
| estimate_stop_query_cap_equal | 1,932.95 | 1,928.39 | 1.001 |
| estimate_stop_query_cross | 3,182.30 | 3,196.62 | 1.001 |
| estimate_stop_query_deferred | 2,998.70 | 2,994.78 | 1.001 |
| estimate_stop_query_late | 6,168.61 | 6,159.50 | 1.001 |
| estimate_stop_query_multi | 6,522.12 | 6,522.14 | 1.000 |
| estimate_stop_query_short | 2,725.27 | 2,715.48 | 1.001 |
| estimate_stop_query_single | 3,182.94 | 3,174.48 | 1.005 |
| estimate_stop_query_tie | 2,404.30 | 2,402.36 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_broad_query_cap_above | 1,990.23 | 1,985.03 | 1.002 |
| estimate_broad_query_cross | 3,192.72 | 3,195.95 | 0.999 |
| estimate_broad_query_deferred | 3,087.89 | 3,058.61 | 0.999 |
| estimate_broad_query_late | 6,186.22 | 6,250.66 | 1.001 |
| estimate_broad_query_single | 3,168.62 | 3,169.27 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| estimate_query_absent | 1,826.16 | 1,822.92 | 1.000 |
| estimate_query_cap_above | 1,962.22 | 1,955.09 | 1.001 |
| estimate_query_cap_below | 1,957.67 | 1,945.31 | 1.002 |
| estimate_query_cap_equal | 1,950.53 | 1,950.52 | 1.001 |
| estimate_query_cross | 3,213.53 | 3,233.72 | 1.000 |
| estimate_query_deferred | 3,033.19 | 3,035.16 | 1.001 |
| estimate_query_late | 6,156.89 | 6,154.95 | 1.001 |
| estimate_query_multi | 6,512.38 | 6,513.67 | 1.001 |
| estimate_query_short | 2,689.45 | 2,677.73 | 1.003 |
| estimate_query_single | 3,194.67 | 3,161.47 | 1.004 |
| estimate_query_tie | 2,412.11 | 2,410.16 | 1.001 |

Across 36 isolated query comparisons the ratios were 0.998–1.005
in the full suite and 0.999–1.003 in the [focused repeat](estimate-replay.txt).
Switching all grouped operations gave 1.000–1.004 and 0.999–1.003.

## Cardinality estimates

[`Structured::estimate`](../../crates/kasumi-query/src/structured.rs)
combines known AND estimates, totals and caps OR estimates, adds IN
posting sizes and chooses a source for existence counts. See the
[earlier report](card.md) for examples and the [compiler comparison](conjunct.md#compiler-changes)
for results with the new inline expressions.

### Arithmetic and existence routing

Each group compares one call site with its Rust control, first using
the inline export and then using generated C. The conjunction, OR and
resident missing paths share the same minimum. OR and IN use the same
saturating addition. The four existence cases cover both values of
each flag.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_min_above | 0.41 | 0.41 | 1.000 |
| card_min_below | 0.40 | 0.42 | 1.000 |
| card_min_empty | 0.40 | 0.40 | 1.000 |
| card_min_equal | 0.40 | 0.40 | 1.000 |
| card_min_high | 1.03 | 1.13 | 1.000 |
| card_min_last | 0.67 | 0.96 | 1.000 |
| card_min_mixed | 0.43 | 0.41 | 1.000 |
| card_min_wide | 0.41 | 0.40 | 1.001 |
| card_min_zero | 0.40 | 0.40 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_c_min_above | 0.46 | 0.92 | 0.473 |
| card_c_min_below | 0.49 | 0.93 | 0.531 |
| card_c_min_empty | 0.51 | 0.92 | 0.548 |
| card_c_min_equal | 1.13 | 1.25 | 0.851 |
| card_c_min_high | 0.52 | 0.93 | 0.568 |
| card_c_min_last | 0.40 | 0.92 | 0.432 |
| card_c_min_mixed | 0.51 | 0.92 | 0.552 |
| card_c_min_wide | 0.41 | 0.93 | 0.438 |
| card_c_min_zero | 0.48 | 0.93 | 0.442 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_sum_both | 0.40 | 0.40 | 0.999 |
| card_sum_empty | 0.40 | 0.40 | 1.000 |
| card_sum_first | 0.40 | 0.41 | 1.000 |
| card_sum_last | 0.74 | 0.55 | 1.000 |
| card_sum_mixed | 0.40 | 0.40 | 1.001 |
| card_sum_overflow | 0.40 | 0.40 | 1.000 |
| card_sum_small | 0.40 | 0.40 | 1.000 |
| card_sum_wide | 0.41 | 0.41 | 0.999 |
| card_sum_zero | 0.40 | 0.40 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_c_sum_both | 0.40 | 0.93 | 0.434 |
| card_c_sum_empty | 0.40 | 0.92 | 0.431 |
| card_c_sum_first | 0.52 | 0.92 | 0.556 |
| card_c_sum_last | 0.46 | 0.95 | 0.502 |
| card_c_sum_mixed | 0.40 | 0.92 | 0.431 |
| card_c_sum_overflow | 0.40 | 0.92 | 0.436 |
| card_c_sum_small | 0.60 | 0.93 | 0.651 |
| card_c_sum_wide | 0.56 | 0.93 | 0.554 |
| card_c_sum_zero | 0.41 | 0.92 | 0.446 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_cap_above | 0.40 | 0.40 | 1.000 |
| card_cap_below | 0.40 | 0.40 | 0.999 |
| card_cap_empty | 0.40 | 0.40 | 1.000 |
| card_cap_equal | 0.40 | 0.40 | 1.000 |
| card_cap_high | 0.40 | 0.40 | 1.000 |
| card_cap_last | 0.40 | 0.40 | 1.000 |
| card_cap_mixed | 0.40 | 0.40 | 1.000 |
| card_cap_wide | 0.40 | 0.40 | 1.001 |
| card_cap_zero | 0.43 | 0.41 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_c_cap_above | 0.45 | 0.93 | 0.489 |
| card_c_cap_below | 0.56 | 0.98 | 0.603 |
| card_c_cap_empty | 0.65 | 0.97 | 0.699 |
| card_c_cap_equal | 0.40 | 0.92 | 0.432 |
| card_c_cap_high | 0.41 | 0.93 | 0.438 |
| card_c_cap_last | 0.69 | 0.93 | 0.581 |
| card_c_cap_mixed | 0.57 | 0.93 | 0.575 |
| card_c_cap_wide | 0.42 | 0.92 | 0.460 |
| card_c_cap_zero | 0.65 | 0.94 | 0.706 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_list_both | 0.40 | 0.40 | 1.000 |
| card_list_empty | 0.40 | 0.40 | 1.000 |
| card_list_first | 0.40 | 0.40 | 1.000 |
| card_list_last | 0.40 | 0.40 | 1.001 |
| card_list_mixed | 0.40 | 0.40 | 1.000 |
| card_list_overflow | 0.40 | 0.40 | 1.000 |
| card_list_small | 0.40 | 0.40 | 0.999 |
| card_list_wide | 0.40 | 0.41 | 0.999 |
| card_list_zero | 0.56 | 0.58 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_c_list_both | 0.41 | 0.93 | 0.450 |
| card_c_list_empty | 0.40 | 0.93 | 0.431 |
| card_c_list_first | 0.41 | 0.93 | 0.445 |
| card_c_list_last | 0.54 | 0.93 | 0.550 |
| card_c_list_mixed | 0.70 | 0.95 | 0.612 |
| card_c_list_overflow | 0.63 | 0.99 | 0.666 |
| card_c_list_small | 0.41 | 0.93 | 0.436 |
| card_c_list_wide | 0.40 | 0.93 | 0.430 |
| card_c_list_zero | 0.80 | 1.06 | 0.755 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_route_absent | 0.45 | 0.45 | 1.000 |
| card_route_missing | 0.43 | 0.43 | 1.000 |
| card_route_mixed | 0.43 | 0.43 | 1.000 |
| card_route_present | 0.45 | 0.45 | 1.000 |
| card_route_stored | 0.43 | 0.43 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_c_route_absent | 0.43 | 0.93 | 0.462 |
| card_c_route_missing | 1.40 | 1.51 | 0.917 |
| card_c_route_mixed | 0.43 | 0.92 | 0.462 |
| card_c_route_present | 0.43 | 0.92 | 0.462 |
| card_c_route_stored | 0.43 | 0.92 | 0.464 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_missing_above | 0.40 | 0.40 | 1.000 |
| card_missing_below | 0.40 | 0.40 | 1.000 |
| card_missing_empty | 0.40 | 0.40 | 1.001 |
| card_missing_equal | 0.40 | 0.40 | 1.000 |
| card_missing_high | 0.40 | 0.40 | 1.002 |
| card_missing_last | 0.76 | 0.54 | 1.000 |
| card_missing_mixed | 0.40 | 0.40 | 1.000 |
| card_missing_wide | 0.40 | 0.40 | 1.001 |
| card_missing_zero | 0.40 | 0.44 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_c_missing_above | 0.64 | 0.98 | 0.687 |
| card_c_missing_below | 0.40 | 0.92 | 0.432 |
| card_c_missing_empty | 0.53 | 0.93 | 0.557 |
| card_c_missing_equal | 0.51 | 0.93 | 0.555 |
| card_c_missing_high | 0.40 | 0.92 | 0.432 |
| card_c_missing_last | 0.44 | 0.92 | 0.475 |
| card_c_missing_mixed | 0.41 | 0.92 | 0.438 |
| card_c_missing_wide | 0.56 | 0.93 | 0.544 |
| card_c_missing_zero | 0.44 | 0.93 | 0.476 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_absent_above | 0.59 | 0.56 | 1.000 |
| card_absent_below | 0.40 | 0.40 | 1.001 |
| card_absent_empty | 0.40 | 0.46 | 0.998 |
| card_absent_equal | 0.40 | 0.40 | 0.999 |
| card_absent_high | 0.40 | 0.40 | 1.000 |
| card_absent_last | 0.40 | 0.40 | 1.000 |
| card_absent_mixed | 0.40 | 0.40 | 1.000 |
| card_absent_wide | 0.40 | 0.40 | 1.000 |
| card_absent_zero | 0.40 | 0.40 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_c_absent_above | 0.49 | 0.93 | 0.531 |
| card_c_absent_below | 0.45 | 0.93 | 0.483 |
| card_c_absent_empty | 0.40 | 0.92 | 0.431 |
| card_c_absent_equal | 0.40 | 0.93 | 0.435 |
| card_c_absent_high | 0.40 | 0.93 | 0.430 |
| card_c_absent_last | 0.48 | 0.92 | 0.520 |
| card_c_absent_mixed | 0.54 | 0.96 | 0.579 |
| card_c_absent_wide | 0.40 | 0.93 | 0.432 |
| card_c_absent_zero | 0.58 | 0.93 | 0.633 |

### Prepared estimates

Each batch calls the planner 512 times on a prepared tree and index.
A row with an operation before `walk` switches only that decision.
The final group switches all grouped operations together. Masks are
checked before timing so each isolated decision is reached.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_min_walk_nested | 316.65 | 288.17 | 1.001 |
| card_min_walk_replace | 124.02 | 124.31 | 1.000 |
| card_min_walk_retain | 117.55 | 117.39 | 0.999 |
| card_min_walk_skip | 176.60 | 177.82 | 1.001 |
| card_min_walk_stored_nested | 278.12 | 278.48 | 1.000 |
| card_min_walk_tie | 163.41 | 163.61 | 1.000 |
| card_min_walk_zero | 145.43 | 145.10 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_sum_walk_exact | 279.46 | 279.05 | 1.001 |
| card_sum_walk_nested | 289.59 | 288.25 | 1.000 |
| card_sum_walk_over | 195.48 | 196.37 | 1.000 |
| card_sum_walk_stored_nested | 279.13 | 279.62 | 1.000 |
| card_sum_walk_under | 137.69 | 137.57 | 1.000 |
| card_sum_walk_unknown | 79.63 | 80.16 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_cap_walk_empty_or | 13.18 | 13.10 | 1.000 |
| card_cap_walk_exact | 280.96 | 281.29 | 0.999 |
| card_cap_walk_nested | 287.68 | 287.44 | 1.000 |
| card_cap_walk_over | 207.72 | 206.71 | 0.998 |
| card_cap_walk_stored_nested | 278.48 | 288.62 | 1.000 |
| card_cap_walk_under | 138.10 | 137.82 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_list_walk_duplicates | 161.09 | 160.97 | 1.000 |
| card_list_walk_miss | 117.55 | 116.82 | 1.001 |
| card_list_walk_nested | 296.02 | 301.51 | 0.999 |
| card_list_walk_nulls | 125.73 | 126.59 | 0.999 |
| card_list_walk_stored_nested | 277.63 | 277.02 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_route_walk_absent | 23.72 | 23.68 | 1.000 |
| card_route_walk_complete | 31.33 | 31.37 | 1.000 |
| card_route_walk_missing | 31.57 | 31.49 | 1.000 |
| card_route_walk_missing_cap | 31.58 | 31.57 | 1.000 |
| card_route_walk_nested | 304.04 | 301.27 | 1.001 |
| card_route_walk_present | 18.96 | 18.96 | 1.000 |
| card_route_walk_present_subset | 18.96 | 18.96 | 1.000 |
| card_route_walk_saturate | 23.72 | 23.72 | 1.000 |
| card_route_walk_stored_nested | 279.54 | 282.84 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_missing_walk_complete | 30.84 | 31.29 | 1.000 |
| card_missing_walk_missing | 31.58 | 31.62 | 1.000 |
| card_missing_walk_missing_cap | 31.66 | 31.49 | 1.000 |
| card_missing_walk_nested | 289.47 | 289.47 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_absent_walk_absent | 23.76 | 23.76 | 1.000 |
| card_absent_walk_saturate | 45.61 | 45.37 | 1.000 |
| card_absent_walk_stored_nested | 279.87 | 279.58 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_walk_absent | 23.93 | 23.68 | 1.013 |
| card_walk_complete | 29.54 | 30.96 | 0.974 |
| card_walk_duplicates | 162.19 | 160.81 | 1.001 |
| card_walk_empty_or | 13.18 | 13.18 | 1.000 |
| card_walk_exact | 276.73 | 276.41 | 1.000 |
| card_walk_miss | 117.47 | 117.23 | 1.000 |
| card_walk_missing | 31.94 | 31.58 | 1.010 |
| card_walk_missing_cap | 31.82 | 31.49 | 1.010 |
| card_walk_nested | 291.83 | 290.00 | 1.001 |
| card_walk_nulls | 125.98 | 126.26 | 0.999 |
| card_walk_over | 206.18 | 205.08 | 1.000 |
| card_walk_present | 19.29 | 19.04 | 1.017 |
| card_walk_present_subset | 19.21 | 18.96 | 1.017 |
| card_walk_replace | 125.41 | 125.98 | 1.001 |
| card_walk_retain | 121.22 | 121.05 | 1.001 |
| card_walk_saturate | 23.85 | 23.60 | 1.014 |
| card_walk_skip | 176.96 | 177.04 | 1.000 |
| card_walk_stored_nested | 280.11 | 279.66 | 1.002 |
| card_walk_tie | 161.01 | 160.44 | 1.001 |
| card_walk_under | 137.41 | 137.25 | 0.999 |
| card_walk_unknown | 80.36 | 80.28 | 0.998 |
| card_walk_zero | 146.12 | 147.75 | 1.000 |

### Resident cardinality queries

Each batch executes 32 counts over 64 indexed documents. Page contents,
document reads and candidate limits are checked separately. The
`missing` and `mixed` queries attempt stored planning and fall back
to resident execution. Both missing-field decisions are reached.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_min_query_mixed | 5,434.23 | 5,449.22 | 1.000 |
| card_min_query_nested | 3,581.39 | 3,668.61 | 1.001 |
| card_min_query_skip | 4,756.50 | 4,761.08 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_sum_query_capped | 4,867.19 | 4,850.92 | 1.000 |
| card_sum_query_mixed | 5,471.36 | 5,479.83 | 0.999 |
| card_sum_query_nested | 3,511.72 | 3,533.86 | 0.998 |
| card_sum_query_overlap | 3,691.41 | 3,684.89 | 1.001 |
| card_sum_query_skip | 4,716.80 | 4,702.48 | 1.000 |
| card_sum_query_unknown | 6,449.86 | 6,430.98 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_cap_query_capped | 4,931.64 | 4,944.66 | 1.001 |
| card_cap_query_mixed | 5,423.17 | 5,410.81 | 1.002 |
| card_cap_query_nested | 3,542.33 | 3,530.61 | 1.001 |
| card_cap_query_overlap | 3,694.02 | 3,699.88 | 1.001 |
| card_cap_query_skip | 4,671.88 | 4,680.98 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_list_query_duplicate | 2,272.78 | 2,263.66 | 1.003 |
| card_list_query_miss | 2,501.30 | 2,468.75 | 0.998 |
| card_list_query_mixed | 5,428.39 | 5,417.33 | 1.002 |
| card_list_query_wide | 23,121.75 | 22,916.02 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_route_query_missing | 2,320.31 | 2,321.61 | 0.999 |
| card_route_query_mixed | 5,419.92 | 5,443.36 | 1.001 |
| card_route_query_present | 2,820.30 | 2,696.62 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_missing_query_missing | 2,339.84 | 2,335.30 | 1.001 |
| card_missing_query_mixed | 5,435.56 | 5,408.86 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_absent_query_missing | 2,347.66 | 2,358.72 | 0.999 |
| card_absent_query_mixed | 5,425.12 | 5,470.70 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| card_query_capped | 4,878.91 | 4,867.83 | 1.002 |
| card_query_duplicate | 2,288.41 | 2,287.11 | 1.001 |
| card_query_miss | 2,498.70 | 2,508.47 | 1.002 |
| card_query_missing | 2,323.58 | 2,321.62 | 1.002 |
| card_query_mixed | 5,445.97 | 5,433.59 | 1.002 |
| card_query_nested | 3,531.91 | 3,530.61 | 1.001 |
| card_query_overlap | 3,730.47 | 3,727.22 | 1.002 |
| card_query_present | 2,723.95 | 2,727.84 | 1.003 |
| card_query_skip | 4,739.58 | 4,722.66 | 1.002 |
| card_query_unknown | 6,472.66 | 6,445.95 | 1.002 |
| card_query_wide | 22,763.67 | 24,458.98 | 0.999 |

Across 25 isolated query comparisons the ratios were 0.998–1.003
in the full suite and 1.000–1.002 in the [focused repeat](flag-after.txt).
Switching all grouped operations measured 0.999–1.003 in the full suite.

## Conjunct ordering

[`Structured::conjunct_order`](../../crates/kasumi-query/src/structured.rs)
visits non-range children first, tightens the budget on known estimates
and orders children by known status, estimated size and source position.
The [earlier report](conjunct.md) covers the first implementation.
The [compiler comparison](stored.md#compiler-changes) covers the new Boolean inputs.

### Scheduling, budget and rank decisions

Each pair of tables compares the inline and C exports with the same Rust
control. The mixed inputs include maximum sizes and tied estimates.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_pass_defer | 0.42 | 0.42 | 1.000 |
| conjunct_pass_exact | 0.41 | 0.41 | 1.000 |
| conjunct_pass_mixed | 0.42 | 0.42 | 1.000 |
| conjunct_pass_range | 0.42 | 0.41 | 1.001 |
| conjunct_pass_skip | 0.65 | 0.97 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_c_pass_defer | 0.42 | 0.93 | 0.449 |
| conjunct_c_pass_exact | 0.42 | 0.92 | 0.457 |
| conjunct_c_pass_mixed | 0.42 | 0.92 | 0.451 |
| conjunct_c_pass_range | 0.42 | 0.92 | 0.451 |
| conjunct_c_pass_skip | 0.42 | 0.92 | 0.450 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_budget_empty | 0.40 | 0.40 | 0.999 |
| conjunct_budget_equal | 0.40 | 0.40 | 1.000 |
| conjunct_budget_higher | 0.40 | 0.40 | 1.000 |
| conjunct_budget_last | 0.41 | 0.40 | 1.000 |
| conjunct_budget_limit | 0.40 | 0.40 | 0.999 |
| conjunct_budget_lower | 0.40 | 0.40 | 0.998 |
| conjunct_budget_mixed | 0.40 | 0.41 | 1.000 |
| conjunct_budget_wide | 0.43 | 0.45 | 1.000 |
| conjunct_budget_zero | 0.60 | 0.51 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_c_budget_empty | 0.54 | 0.93 | 0.553 |
| conjunct_c_budget_equal | 0.40 | 0.92 | 0.433 |
| conjunct_c_budget_higher | 0.40 | 0.93 | 0.436 |
| conjunct_c_budget_last | 0.40 | 0.92 | 0.431 |
| conjunct_c_budget_limit | 0.59 | 0.92 | 0.636 |
| conjunct_c_budget_lower | 0.40 | 0.93 | 0.434 |
| conjunct_c_budget_mixed | 0.52 | 0.92 | 0.566 |
| conjunct_c_budget_wide | 1.13 | 1.25 | 0.898 |
| conjunct_c_budget_zero | 0.40 | 0.92 | 0.433 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_compare_both | 1.06 | 1.06 | 1.000 |
| conjunct_compare_equal | 1.07 | 1.07 | 0.999 |
| conjunct_compare_first | 1.06 | 1.06 | 0.999 |
| conjunct_compare_known | 0.58 | 0.59 | 1.001 |
| conjunct_compare_later | 1.07 | 1.07 | 1.000 |
| conjunct_compare_less | 1.06 | 1.06 | 1.000 |
| conjunct_compare_mixed | 1.12 | 1.12 | 1.000 |
| conjunct_compare_more | 1.07 | 1.06 | 1.000 |
| conjunct_compare_unknown | 0.93 | 0.57 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_c_compare_both | 1.06 | 1.73 | 0.611 |
| conjunct_c_compare_equal | 1.06 | 1.74 | 0.612 |
| conjunct_c_compare_first | 1.06 | 1.74 | 0.612 |
| conjunct_c_compare_known | 0.56 | 1.73 | 0.325 |
| conjunct_c_compare_later | 1.06 | 1.73 | 0.612 |
| conjunct_c_compare_less | 1.06 | 1.74 | 0.612 |
| conjunct_c_compare_mixed | 1.11 | 1.74 | 0.644 |
| conjunct_c_compare_more | 1.06 | 1.74 | 0.612 |
| conjunct_c_compare_unknown | 0.56 | 1.73 | 0.325 |

### Prepared conjunctions

Each batch orders 128 prepared conjunctions. A single child needs no
rank comparison. All-unknown plans skip the budget update. The first
three groups switch one reached decision each. The last group switches
all grouped operations.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_pass_walk_deferred | 335.12 | 332.03 | 1.002 |
| conjunct_pass_walk_interleaved | 798.82 | 800.29 | 0.999 |
| conjunct_pass_walk_maximum | 228.52 | 228.52 | 1.001 |
| conjunct_pass_walk_nested | 561.20 | 561.52 | 1.003 |
| conjunct_pass_walk_retain | 612.96 | 612.47 | 1.003 |
| conjunct_pass_walk_reverse | 510.58 | 511.07 | 1.000 |
| conjunct_pass_walk_single_range | 185.23 | 184.90 | 1.002 |
| conjunct_pass_walk_single_unknown | 43.95 | 43.30 | 1.000 |
| conjunct_pass_walk_sorted | 443.68 | 442.88 | 1.000 |
| conjunct_pass_walk_ties | 649.58 | 648.28 | 1.001 |
| conjunct_pass_walk_tighten | 615.39 | 614.26 | 1.001 |
| conjunct_pass_walk_unknowns | 128.75 | 128.59 | 0.999 |
| conjunct_pass_walk_wide | 6,738.28 | 6,734.70 | 0.999 |
| conjunct_pass_walk_zero | 490.07 | 488.77 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_budget_walk_deferred | 333.17 | 330.73 | 1.000 |
| conjunct_budget_walk_interleaved | 800.78 | 815.75 | 1.000 |
| conjunct_budget_walk_maximum | 231.93 | 232.10 | 0.999 |
| conjunct_budget_walk_nested | 551.92 | 548.50 | 1.001 |
| conjunct_budget_walk_retain | 615.40 | 617.02 | 1.001 |
| conjunct_budget_walk_reverse | 519.69 | 521.65 | 0.999 |
| conjunct_budget_walk_single_range | 185.55 | 184.90 | 1.004 |
| conjunct_budget_walk_sorted | 444.66 | 445.80 | 1.000 |
| conjunct_budget_walk_ties | 663.57 | 662.43 | 1.002 |
| conjunct_budget_walk_tighten | 607.42 | 607.10 | 1.001 |
| conjunct_budget_walk_wide | 6,655.27 | 6,672.69 | 0.999 |
| conjunct_budget_walk_zero | 1,044.60 | 1,047.53 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_compare_walk_deferred | 345.21 | 347.49 | 1.003 |
| conjunct_compare_walk_interleaved | 793.30 | 795.73 | 1.001 |
| conjunct_compare_walk_maximum | 228.52 | 227.54 | 1.001 |
| conjunct_compare_walk_nested | 555.50 | 558.76 | 1.000 |
| conjunct_compare_walk_retain | 628.09 | 627.12 | 1.001 |
| conjunct_compare_walk_reverse | 594.40 | 747.07 | 1.000 |
| conjunct_compare_walk_sorted | 450.52 | 446.12 | 1.001 |
| conjunct_compare_walk_ties | 649.25 | 651.53 | 1.001 |
| conjunct_compare_walk_tighten | 617.35 | 619.47 | 1.001 |
| conjunct_compare_walk_unknowns | 132.48 | 132.49 | 1.002 |
| conjunct_compare_walk_wide | 6,766.44 | 6,732.75 | 1.001 |
| conjunct_compare_walk_zero | 516.11 | 505.86 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_walk_deferred | 335.77 | 336.10 | 1.003 |
| conjunct_walk_interleaved | 798.67 | 802.73 | 0.999 |
| conjunct_walk_maximum | 233.89 | 234.70 | 1.000 |
| conjunct_walk_nested | 556.97 | 556.15 | 1.002 |
| conjunct_walk_retain | 617.84 | 616.05 | 1.003 |
| conjunct_walk_reverse | 1,035.48 | 1,035.97 | 1.000 |
| conjunct_walk_single_range | 185.39 | 184.24 | 1.011 |
| conjunct_walk_single_unknown | 44.92 | 44.10 | 1.004 |
| conjunct_walk_sorted | 449.54 | 450.19 | 1.000 |
| conjunct_walk_ties | 659.51 | 657.88 | 1.004 |
| conjunct_walk_tighten | 618.66 | 613.93 | 1.006 |
| conjunct_walk_unknowns | 130.21 | 129.88 | 1.001 |
| conjunct_walk_wide | 6,712.73 | 6,691.73 | 1.003 |
| conjunct_walk_zero | 492.84 | 493.00 | 1.002 |

### Resident conjunction queries

Each batch executes 32 counts on a 64-document collection. The tests
also compare pages and counts with full scans, verify the precise read
order and check failures one candidate below the required budget.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_pass_query_broad | 3,278.64 | 3,280.59 | 1.001 |
| conjunct_pass_query_list_tie | 3,759.11 | 3,751.97 | 1.001 |
| conjunct_pass_query_many | 31,210.30 | 30,839.84 | 1.002 |
| conjunct_pass_query_mixed | 6,580.72 | 6,553.38 | 1.001 |
| conjunct_pass_query_ordered | 1,960.94 | 1,950.52 | 1.000 |
| conjunct_pass_query_range_tie | 2,986.98 | 2,982.42 | 1.001 |
| conjunct_pass_query_ranges | 3,994.78 | 3,988.28 | 1.001 |
| conjunct_pass_query_reverse | 1,923.17 | 1,924.48 | 1.001 |
| conjunct_pass_query_short | 2,755.19 | 2,761.73 | 0.999 |
| conjunct_pass_query_swapped | 5,804.05 | 5,799.48 | 1.000 |
| conjunct_pass_query_unknown | 2,051.42 | 2,059.91 | 1.000 |
| conjunct_pass_query_unknowns | 6,603.52 | 6,597.00 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_budget_query_broad | 4,123.05 | 4,402.34 | 1.000 |
| conjunct_budget_query_list_tie | 3,700.52 | 3,697.27 | 1.001 |
| conjunct_budget_query_many | 31,145.19 | 31,174.47 | 1.000 |
| conjunct_budget_query_mixed | 6,570.95 | 6,575.52 | 1.002 |
| conjunct_budget_query_ordered | 1,873.70 | 1,870.44 | 1.001 |
| conjunct_budget_query_range_tie | 3,007.17 | 3,012.38 | 1.000 |
| conjunct_budget_query_ranges | 3,974.61 | 3,966.14 | 1.001 |
| conjunct_budget_query_reverse | 1,957.69 | 1,962.23 | 1.002 |
| conjunct_budget_query_short | 2,724.61 | 2,727.22 | 1.000 |
| conjunct_budget_query_unknown | 2,058.59 | 2,028.66 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_compare_query_broad | 3,283.86 | 3,276.03 | 1.000 |
| conjunct_compare_query_list_tie | 3,686.19 | 3,685.55 | 1.002 |
| conjunct_compare_query_many | 30,736.97 | 30,577.47 | 1.002 |
| conjunct_compare_query_mixed | 6,582.67 | 6,560.55 | 1.000 |
| conjunct_compare_query_ordered | 1,921.88 | 1,941.42 | 1.000 |
| conjunct_compare_query_range_tie | 3,050.12 | 3,065.75 | 1.002 |
| conjunct_compare_query_ranges | 4,002.61 | 4,005.22 | 1.001 |
| conjunct_compare_query_reverse | 1,962.89 | 1,966.14 | 0.998 |
| conjunct_compare_query_short | 2,714.84 | 2,713.55 | 0.998 |
| conjunct_compare_query_swapped | 5,833.98 | 5,825.52 | 1.000 |
| conjunct_compare_query_unknown | 2,102.88 | 2,098.95 | 1.000 |
| conjunct_compare_query_unknowns | 6,619.14 | 6,597.64 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| conjunct_query_broad | 3,210.28 | 3,221.34 | 1.000 |
| conjunct_query_list_tie | 3,707.03 | 3,707.69 | 1.002 |
| conjunct_query_many | 30,819.66 | 30,882.81 | 1.002 |
| conjunct_query_mixed | 6,550.11 | 6,526.70 | 1.004 |
| conjunct_query_ordered | 1,934.88 | 1,928.39 | 0.999 |
| conjunct_query_range_tie | 3,020.84 | 3,022.12 | 1.000 |
| conjunct_query_ranges | 4,009.11 | 4,004.56 | 1.001 |
| conjunct_query_reverse | 1,938.14 | 1,925.80 | 1.001 |
| conjunct_query_short | 2,759.77 | 2,761.72 | 1.005 |
| conjunct_query_swapped | 5,844.39 | 5,835.95 | 1.002 |
| conjunct_query_unknown | 2,046.23 | 2,047.52 | 1.002 |
| conjunct_query_unknowns | 6,652.34 | 6,617.19 | 1.001 |

Across 34 isolated query comparisons the ratios were 0.998–1.002
in the full suite and 0.999–1.002 in the [focused repeat](flag-after.txt).
Switching all grouped operations measured 0.999–1.005 in the full suite.

## Stored candidates

[`Structured::stored_candidates`](../../crates/kasumi-query/src/structured.rs)
intersects and merges ID sets supplied by a selected source. See the
[report](stored.md) for query shapes, [compiler changes](stored.md#compiler-changes)
and the [focused repeat](stored-replay.txt).

### Intersection stop, posting adoption and capacity

The two empty checks run at separate sites. The capacity check runs
only for a new ID after adoption. Each pair of tables compares inline
Rust and generated C with the Rust control.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_stop_empty | 0.42 | 0.42 | 1.001 |
| stored_stop_many | 0.43 | 0.43 | 1.001 |
| stored_stop_max | 0.43 | 0.43 | 0.999 |
| stored_stop_mixed | 0.42 | 0.42 | 0.999 |
| stored_stop_one | 0.42 | 0.42 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_c_stop_empty | 0.42 | 0.92 | 0.457 |
| stored_c_stop_many | 0.42 | 0.92 | 0.458 |
| stored_c_stop_max | 0.48 | 0.93 | 0.519 |
| stored_c_stop_mixed | 0.43 | 0.93 | 0.470 |
| stored_c_stop_one | 0.42 | 0.93 | 0.457 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_adopt_empty | 0.43 | 0.43 | 1.000 |
| stored_adopt_many | 1.12 | 1.12 | 1.000 |
| stored_adopt_max | 0.43 | 0.46 | 1.000 |
| stored_adopt_mixed | 0.42 | 0.42 | 1.001 |
| stored_adopt_one | 0.42 | 0.42 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_c_adopt_empty | 0.42 | 0.93 | 0.459 |
| stored_c_adopt_many | 0.48 | 0.93 | 0.513 |
| stored_c_adopt_max | 0.42 | 0.93 | 0.459 |
| stored_c_adopt_mixed | 0.69 | 0.93 | 0.665 |
| stored_c_adopt_one | 1.12 | 1.24 | 0.892 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_limit_above | 0.40 | 0.40 | 1.000 |
| stored_limit_end | 0.40 | 0.40 | 1.000 |
| stored_limit_first | 0.40 | 0.40 | 1.000 |
| stored_limit_full | 0.40 | 0.40 | 1.000 |
| stored_limit_last | 0.40 | 0.40 | 1.000 |
| stored_limit_max | 0.40 | 0.40 | 1.000 |
| stored_limit_mixed | 0.40 | 0.40 | 1.000 |
| stored_limit_wide | 1.13 | 1.13 | 1.001 |
| stored_limit_zero | 0.40 | 0.40 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_c_limit_above | 0.48 | 0.93 | 0.512 |
| stored_c_limit_end | 0.40 | 0.92 | 0.432 |
| stored_c_limit_first | 0.53 | 0.93 | 0.570 |
| stored_c_limit_full | 0.40 | 0.93 | 0.431 |
| stored_c_limit_last | 0.45 | 0.92 | 0.479 |
| stored_c_limit_max | 0.40 | 0.92 | 0.432 |
| stored_c_limit_mixed | 0.41 | 0.92 | 0.432 |
| stored_c_limit_wide | 0.66 | 0.96 | 0.583 |
| stored_c_limit_zero | 0.53 | 0.92 | 0.579 |

### Prepared posting walks

Each batch executes 32 walks. The selected source supplies postings
over 16 possible IDs. The checks include the exact cancellation point,
peak and retained bytes, and fallback after a partial result.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_stop_walk_and_fallback | 815.09 | 805.33 | 1.001 |
| stored_stop_walk_early | 402.98 | 401.70 | 0.998 |
| stored_stop_walk_hits | 1,763.67 | 1,762.38 | 1.000 |
| stored_stop_walk_late | 951.81 | 949.22 | 1.001 |
| stored_stop_walk_mixed | 2,652.34 | 2,645.83 | 1.000 |
| stored_stop_walk_nested | 3,814.45 | 3,574.86 | 1.000 |
| stored_stop_walk_restricted | 1,579.44 | 1,574.88 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_adopt_walk_disjoint | 1,598.95 | 1,602.86 | 1.000 |
| stored_adopt_walk_duplicate | 1,425.14 | 1,409.50 | 1.001 |
| stored_adopt_walk_empty | 113.28 | 111.98 | 1.000 |
| stored_adopt_walk_first | 694.03 | 693.34 | 1.002 |
| stored_adopt_walk_mixed | 2,645.83 | 2,644.53 | 1.000 |
| stored_adopt_walk_nested | 1,915.38 | 1,915.34 | 1.000 |
| stored_adopt_walk_or_fallback | 1,514.31 | 1,595.70 | 1.000 |
| stored_adopt_walk_overlap | 1,444.66 | 1,442.72 | 1.000 |
| stored_adopt_walk_reverse | 3,103.52 | 3,100.92 | 1.001 |
| stored_adopt_walk_subset | 1,945.30 | 1,947.92 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_limit_walk_disjoint | 3,240.91 | 3,239.59 | 1.001 |
| stored_limit_walk_mixed | 2,644.53 | 2,646.48 | 1.001 |
| stored_limit_walk_nested | 1,940.11 | 1,940.77 | 1.000 |
| stored_limit_walk_or_fallback | 1,503.91 | 1,507.80 | 1.000 |
| stored_limit_walk_overlap | 1,464.83 | 1,466.16 | 0.999 |
| stored_limit_walk_reverse | 1,607.42 | 1,603.50 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_walk_and_fallback | 777.34 | 779.95 | 1.003 |
| stored_walk_disjoint | 1,637.38 | 1,628.91 | 1.001 |
| stored_walk_duplicate | 1,425.78 | 1,426.42 | 1.003 |
| stored_walk_early | 222.66 | 220.72 | 1.000 |
| stored_walk_empty | 111.97 | 111.97 | 1.000 |
| stored_walk_first | 1,385.41 | 1,380.84 | 1.004 |
| stored_walk_hits | 1,783.20 | 1,775.39 | 1.003 |
| stored_walk_late | 970.06 | 964.84 | 1.003 |
| stored_walk_mixed | 2,649.73 | 2,643.22 | 1.001 |
| stored_walk_nested | 1,932.94 | 1,932.30 | 1.000 |
| stored_walk_or_fallback | 1,530.59 | 1,529.30 | 1.000 |
| stored_walk_overlap | 1,447.92 | 1,451.83 | 0.999 |
| stored_walk_restricted | 1,597.64 | 1,597.00 | 1.001 |
| stored_walk_reverse | 1,572.91 | 1,565.09 | 1.001 |
| stored_walk_subset | 2,442.05 | 2,020.20 | 1.000 |

### Complete counts with a stored source

Each batch executes 32 counts against the in-memory field dictionaries
exported from a 64-document collection. The tests also compare pages
and counts with full scans and check behavior one ID below the limit.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_stop_query_first | 6,329.44 | 6,283.20 | 1.001 |
| stored_stop_query_halt | 2,368.50 | 2,371.09 | 0.999 |
| stored_stop_query_nested | 7,899.08 | 7,919.92 | 0.999 |
| stored_stop_query_restrict | 4,444.67 | 4,417.97 | 1.000 |
| stored_stop_query_subset | 11,783.86 | 11,743.48 | 1.000 |
| stored_stop_query_survive | 7,134.11 | 7,132.16 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_adopt_query_all | 15,341.14 | 15,311.20 | 1.001 |
| stored_adopt_query_fallback | 2,347.00 | 2,332.69 | 1.001 |
| stored_adopt_query_first | 6,362.62 | 6,368.48 | 1.002 |
| stored_adopt_query_grow | 3,885.42 | 3,863.92 | 1.001 |
| stored_adopt_query_leading | 2,061.20 | 2,068.36 | 1.002 |
| stored_adopt_query_nested | 8,021.48 | 7,974.61 | 1.001 |
| stored_adopt_query_overlap | 12,523.44 | 12,514.33 | 1.000 |
| stored_adopt_query_shared | 4,257.80 | 4,260.41 | 1.000 |
| stored_adopt_query_subset | 10,439.45 | 10,440.77 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_limit_query_all | 15,399.73 | 15,428.38 | 1.000 |
| stored_limit_query_first | 6,354.80 | 6,424.48 | 1.001 |
| stored_limit_query_grow | 3,882.81 | 3,871.09 | 1.000 |
| stored_limit_query_nested | 7,850.91 | 7,844.41 | 1.000 |
| stored_limit_query_overlap | 12,529.30 | 12,496.75 | 1.000 |
| stored_limit_query_subset | 10,541.02 | 10,461.59 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| stored_query_all | 15,608.08 | 15,626.95 | 1.000 |
| stored_query_fallback | 2,332.67 | 2,336.58 | 1.003 |
| stored_query_first | 6,324.23 | 6,319.02 | 1.000 |
| stored_query_grow | 3,881.52 | 3,873.69 | 1.002 |
| stored_query_halt | 2,404.95 | 2,403.64 | 1.002 |
| stored_query_leading | 2,076.83 | 2,083.34 | 0.998 |
| stored_query_nested | 7,887.36 | 7,869.16 | 1.000 |
| stored_query_overlap | 12,456.38 | 12,481.77 | 1.000 |
| stored_query_restrict | 4,393.86 | 4,395.84 | 1.000 |
| stored_query_shared | 4,260.42 | 4,360.03 | 1.002 |
| stored_query_subset | 10,418.62 | 10,419.92 | 1.002 |
| stored_query_survive | 7,099.61 | 7,122.41 | 1.000 |

Across 21 isolated comparisons the ratios were 0.999–1.002
in the full suite and 0.999–1.002 in the [focused repeat](stored-replay.txt).
Switching all grouped operations measured 0.998–1.003 in the full suite.

## Stored leaf validation

[`Structured::stored_leaf`](../../crates/kasumi-query/src/structured.rs)
consumes one field predicate at a time. See the [report](leaf.md)
for results by component, failure checks and the [focused repeat](leaf-replay.txt).

### Capacity, ordering rule, ID comparison and partial visits

The inline and C tables use the same inputs as the Rust control.
Each batch makes 32 passes over 4,096 inputs. For strict ordering the
C path calls both the ID comparator and the predicate on its result.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_limit_above | 0.41 | 0.42 | 1.000 |
| leaf_limit_end | 0.88 | 1.01 | 1.000 |
| leaf_limit_first | 1.14 | 1.13 | 1.000 |
| leaf_limit_full | 0.40 | 0.40 | 1.000 |
| leaf_limit_last | 0.41 | 0.40 | 1.000 |
| leaf_limit_max | 0.41 | 0.42 | 1.000 |
| leaf_limit_mixed | 0.40 | 0.40 | 0.999 |
| leaf_limit_wide | 0.47 | 0.40 | 1.000 |
| leaf_limit_zero | 0.40 | 0.40 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_c_limit_above | 0.46 | 0.93 | 0.461 |
| leaf_c_limit_end | 0.40 | 0.92 | 0.431 |
| leaf_c_limit_first | 0.42 | 0.94 | 0.435 |
| leaf_c_limit_full | 0.42 | 0.92 | 0.441 |
| leaf_c_limit_last | 0.41 | 0.92 | 0.434 |
| leaf_c_limit_max | 0.45 | 0.93 | 0.438 |
| leaf_c_limit_mixed | 0.43 | 0.97 | 0.449 |
| leaf_c_limit_wide | 0.55 | 0.94 | 0.545 |
| leaf_c_limit_zero | 0.40 | 0.92 | 0.434 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_mode_equal | 0.49 | 0.45 | 1.082 |
| leaf_mode_exists | 0.49 | 0.45 | 1.081 |
| leaf_mode_list | 0.49 | 0.45 | 1.082 |
| leaf_mode_mixed | 0.48 | 0.45 | 1.085 |
| leaf_mode_range | 0.48 | 0.45 | 1.083 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_c_mode_equal | 0.48 | 0.94 | 0.519 |
| leaf_c_mode_exists | 0.49 | 0.94 | 0.518 |
| leaf_c_mode_list | 1.29 | 2.06 | 0.524 |
| leaf_c_mode_mixed | 0.50 | 0.94 | 0.519 |
| leaf_c_mode_range | 0.48 | 0.93 | 0.518 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_order_ascending | 2.78 | 2.79 | 0.999 |
| leaf_order_equal | 4.31 | 4.31 | 1.000 |
| leaf_order_late | 25.44 | 25.47 | 1.001 |
| leaf_order_long_equal | 24.45 | 24.97 | 0.999 |
| leaf_order_mixed | 8.96 | 8.90 | 1.002 |
| leaf_order_prefix | 2.77 | 2.78 | 1.000 |
| leaf_order_reverse | 3.14 | 3.12 | 1.000 |
| leaf_order_shorter | 4.30 | 4.31 | 1.000 |
| leaf_order_utf8 | 3.08 | 3.08 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_c_order_ascending | 2.77 | 4.00 | 0.692 |
| leaf_c_order_equal | 4.30 | 4.31 | 0.998 |
| leaf_c_order_late | 25.45 | 27.50 | 0.926 |
| leaf_c_order_long_equal | 24.27 | 27.65 | 0.883 |
| leaf_c_order_mixed | 8.89 | 10.64 | 0.838 |
| leaf_c_order_prefix | 2.80 | 4.48 | 0.644 |
| leaf_c_order_reverse | 3.08 | 4.03 | 0.769 |
| leaf_c_order_shorter | 4.31 | 4.33 | 0.998 |
| leaf_c_order_utf8 | 3.17 | 4.05 | 0.769 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_partial_complete | 0.42 | 0.42 | 0.998 |
| leaf_partial_empty | 0.42 | 0.42 | 1.000 |
| leaf_partial_fallback | 0.43 | 0.43 | 0.999 |
| leaf_partial_mixed | 0.65 | 0.94 | 1.000 |
| leaf_partial_rejected | 0.42 | 0.42 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_c_partial_complete | 0.45 | 0.96 | 0.472 |
| leaf_c_partial_empty | 0.42 | 0.93 | 0.452 |
| leaf_c_partial_fallback | 0.42 | 0.93 | 0.453 |
| leaf_c_partial_mixed | 0.42 | 0.93 | 0.452 |
| leaf_c_partial_rejected | 0.42 | 0.92 | 0.451 |

### Prepared leaf walks

Each batch runs 32 calls with a prepared leaf. Errors include a full
candidate set, decreasing or repeated IDs, and a source that reports
itself unavailable after lending at least one ID. The harness checks
which decisions ran before timing.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_limit_walk_contains | 586.59 | 585.28 | 1.000 |
| leaf_limit_walk_duplicate | 182.95 | 180.34 | 0.998 |
| leaf_limit_walk_equal | 1,203.12 | 898.42 | 1.000 |
| leaf_limit_walk_exists | 584.64 | 583.34 | 1.000 |
| leaf_limit_walk_first | 148.44 | 152.34 | 1.000 |
| leaf_limit_walk_full | 139.98 | 139.34 | 1.000 |
| leaf_limit_walk_in | 605.47 | 605.47 | 0.999 |
| leaf_limit_walk_partial | 162.77 | 160.16 | 1.004 |
| leaf_limit_walk_prefix | 532.55 | 532.55 | 1.000 |
| leaf_limit_walk_range | 595.70 | 594.41 | 1.000 |
| leaf_limit_walk_range_restricted | 348.97 | 347.66 | 1.002 |
| leaf_limit_walk_repeat | 250.00 | 250.00 | 1.005 |
| leaf_limit_walk_restricted | 341.16 | 338.56 | 1.000 |
| leaf_limit_walk_reverse | 184.25 | 183.59 | 1.007 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_mode_walk_contains | 589.84 | 585.94 | 1.001 |
| leaf_mode_walk_duplicate | 392.58 | 387.36 | 1.002 |
| leaf_mode_walk_empty | 36.47 | 36.44 | 1.035 |
| leaf_mode_walk_equal | 593.75 | 591.16 | 1.000 |
| leaf_mode_walk_exists | 587.88 | 584.64 | 1.002 |
| leaf_mode_walk_fallback | 37.75 | 36.47 | 1.035 |
| leaf_mode_walk_filtered | 67.72 | 66.41 | 1.019 |
| leaf_mode_walk_filtered_partial | 82.67 | 82.03 | 1.008 |
| leaf_mode_walk_first | 145.84 | 145.17 | 1.009 |
| leaf_mode_walk_full | 135.41 | 134.09 | 1.000 |
| leaf_mode_walk_in | 1,337.91 | 1,337.22 | 1.000 |
| leaf_mode_walk_partial | 360.67 | 363.28 | 1.000 |
| leaf_mode_walk_prefix | 518.22 | 516.94 | 1.000 |
| leaf_mode_walk_range | 604.83 | 605.47 | 1.001 |
| leaf_mode_walk_range_restricted | 351.56 | 350.25 | 1.004 |
| leaf_mode_walk_repeat | 546.86 | 544.94 | 1.000 |
| leaf_mode_walk_restricted | 331.38 | 328.78 | 1.004 |
| leaf_mode_walk_reverse | 182.30 | 181.64 | 1.004 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_order_walk_contains | 584.66 | 586.58 | 1.000 |
| leaf_order_walk_duplicate | 184.89 | 186.19 | 1.000 |
| leaf_order_walk_equal | 591.16 | 591.80 | 1.000 |
| leaf_order_walk_exists | 591.16 | 591.80 | 1.000 |
| leaf_order_walk_prefix | 514.97 | 515.62 | 1.000 |
| leaf_order_walk_restricted | 671.88 | 716.16 | 1.002 |
| leaf_order_walk_reverse | 185.55 | 184.91 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_partial_walk_contains | 589.20 | 593.75 | 1.000 |
| leaf_partial_walk_empty | 36.47 | 37.11 | 1.000 |
| leaf_partial_walk_equal | 594.39 | 595.70 | 1.001 |
| leaf_partial_walk_exists | 587.25 | 585.30 | 1.000 |
| leaf_partial_walk_fallback | 36.47 | 36.47 | 1.000 |
| leaf_partial_walk_filtered | 67.72 | 67.72 | 1.000 |
| leaf_partial_walk_filtered_partial | 82.03 | 80.75 | 1.000 |
| leaf_partial_walk_first | 147.80 | 147.80 | 1.004 |
| leaf_partial_walk_in | 1,324.22 | 970.06 | 1.001 |
| leaf_partial_walk_partial | 356.77 | 355.47 | 1.000 |
| leaf_partial_walk_prefix | 1,140.62 | 1,141.92 | 1.001 |
| leaf_partial_walk_range | 855.48 | 742.17 | 0.999 |
| leaf_partial_walk_range_restricted | 352.22 | 353.52 | 1.000 |
| leaf_partial_walk_restricted | 335.94 | 335.94 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_walk_contains | 595.05 | 591.80 | 1.001 |
| leaf_walk_duplicate | 180.97 | 180.34 | 1.002 |
| leaf_walk_empty | 36.47 | 36.44 | 1.019 |
| leaf_walk_equal | 594.41 | 593.11 | 0.999 |
| leaf_walk_exists | 601.56 | 595.06 | 1.003 |
| leaf_walk_fallback | 37.75 | 36.47 | 1.035 |
| leaf_walk_filtered | 67.72 | 67.72 | 1.009 |
| leaf_walk_filtered_partial | 83.31 | 82.03 | 1.016 |
| leaf_walk_first | 147.12 | 145.81 | 1.009 |
| leaf_walk_full | 134.77 | 134.77 | 1.000 |
| leaf_walk_in | 1,095.72 | 789.06 | 1.001 |
| leaf_walk_partial | 162.11 | 161.47 | 1.003 |
| leaf_walk_prefix | 562.52 | 562.50 | 1.002 |
| leaf_walk_range | 598.97 | 598.94 | 1.002 |
| leaf_walk_range_restricted | 352.84 | 350.25 | 1.002 |
| leaf_walk_repeat | 253.25 | 250.64 | 1.005 |
| leaf_walk_restricted | 332.67 | 331.39 | 1.001 |
| leaf_walk_reverse | 184.91 | 189.45 | 1.007 |

### Complete counts with a stored leaf

Each batch runs 32 counts against exported in-memory dictionaries.
The query tests compare pages and counts with a full scan, then
exercise a smaller budget and a source that declines after a visit.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_limit_query_contains | 3,769.53 | 3,765.62 | 1.001 |
| leaf_limit_query_equal | 2,657.56 | 2,661.47 | 1.000 |
| leaf_limit_query_filtered | 8,820.95 | 8,988.30 | 1.000 |
| leaf_limit_query_list | 5,673.84 | 5,667.33 | 1.000 |
| leaf_limit_query_range | 5,307.28 | 5,304.67 | 0.999 |
| leaf_limit_query_restrict | 4,599.61 | 4,602.86 | 0.999 |
| leaf_limit_query_single | 1,108.08 | 1,104.81 | 1.002 |
| leaf_limit_query_subset | 8,688.16 | 8,727.88 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_mode_query_absent | 975.25 | 983.72 | 1.000 |
| leaf_mode_query_contains | 3,789.06 | 3,789.06 | 1.000 |
| leaf_mode_query_equal | 2,636.08 | 2,632.16 | 1.000 |
| leaf_mode_query_fallback | 984.38 | 985.03 | 1.001 |
| leaf_mode_query_filtered | 4,876.94 | 4,867.19 | 1.000 |
| leaf_mode_query_list | 5,709.64 | 5,710.30 | 1.000 |
| leaf_mode_query_range | 5,309.23 | 5,335.28 | 1.000 |
| leaf_mode_query_restrict | 4,595.70 | 4,598.31 | 1.001 |
| leaf_mode_query_single | 1,112.61 | 1,089.83 | 1.002 |
| leaf_mode_query_subset | 8,729.16 | 8,691.41 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_order_query_contains | 3,764.33 | 3,766.28 | 1.000 |
| leaf_order_query_equal | 2,671.23 | 2,678.39 | 1.001 |
| leaf_order_query_filtered | 4,841.81 | 4,847.02 | 1.001 |
| leaf_order_query_restrict | 4,629.56 | 4,641.28 | 1.000 |
| leaf_order_query_subset | 8,647.78 | 8,664.06 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_partial_query_absent | 988.94 | 988.28 | 1.001 |
| leaf_partial_query_contains | 3,785.16 | 3,805.34 | 0.999 |
| leaf_partial_query_equal | 2,644.53 | 2,643.88 | 1.000 |
| leaf_partial_query_fallback | 958.98 | 960.94 | 0.998 |
| leaf_partial_query_filtered | 4,901.69 | 4,862.62 | 1.001 |
| leaf_partial_query_list | 5,750.00 | 5,727.20 | 0.999 |
| leaf_partial_query_range | 5,295.58 | 5,305.33 | 1.001 |
| leaf_partial_query_restrict | 4,645.19 | 4,656.27 | 0.999 |
| leaf_partial_query_single | 1,115.88 | 1,117.19 | 0.999 |
| leaf_partial_query_subset | 8,733.73 | 8,715.50 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| leaf_query_absent | 1,037.11 | 1,011.70 | 1.000 |
| leaf_query_contains | 3,741.55 | 3,740.89 | 1.000 |
| leaf_query_equal | 2,679.69 | 2,682.31 | 1.000 |
| leaf_query_fallback | 962.89 | 959.00 | 1.001 |
| leaf_query_filtered | 4,838.53 | 4,823.56 | 1.000 |
| leaf_query_list | 5,691.39 | 5,680.34 | 1.001 |
| leaf_query_range | 5,286.44 | 5,294.94 | 1.000 |
| leaf_query_restrict | 4,648.45 | 4,687.50 | 1.000 |
| leaf_query_single | 1,113.92 | 1,104.81 | 1.002 |
| leaf_query_subset | 8,706.39 | 8,663.41 | 1.002 |

Across 33 isolated comparisons the ratios were 0.998–1.002
in the full suite and 0.997–1.004 in the [focused repeat](leaf-replay.txt).
Switching all grouped operations measured 1.000–1.002 in the full suite.

## Primary directory

[`CollectionIndexes::fallback_candidates`](../../crates/kasumi-query/src/structured.rs)
and [`QueryIndexes::indexed_candidate_ids_in`](../../crates/kasumi-query/src/lib.rs)
collect the document IDs that a source lends in ascending order. See the
[report](primary.md) for results by component, failure checks, the
[focused repeat](primary-replay.txt) and the [longer samples](primary-long.txt).

### Admission, growth, completion and selection

The inline and C tables use the same inputs as the Rust control.
Each batch makes 32 passes over 4,096 inputs. Kasumi calls the inline
functions. The C tables compare an external call with inlined Rust.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_append_append | 4.03 | 4.03 | 0.999 |
| primary_append_equal | 4.02 | 4.02 | 0.999 |
| primary_append_full | 4.03 | 4.03 | 1.000 |
| primary_append_grow | 4.06 | 4.05 | 1.001 |
| primary_append_long | 30.31 | 32.29 | 0.990 |
| primary_append_long_equal | 25.55 | 25.52 | 0.998 |
| primary_append_mixed | 9.89 | 10.03 | 0.990 |
| primary_append_reverse | 3.70 | 3.70 | 1.000 |
| primary_append_utf8 | 3.75 | 3.74 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_c_append_append | 4.01 | 4.11 | 0.980 |
| primary_c_append_equal | 4.02 | 4.06 | 0.991 |
| primary_c_append_full | 4.00 | 4.07 | 0.984 |
| primary_c_append_grow | 4.01 | 4.10 | 0.982 |
| primary_c_append_long | 30.32 | 29.54 | 1.030 |
| primary_c_append_long_equal | 25.68 | 28.89 | 0.881 |
| primary_c_append_mixed | 9.84 | 11.45 | 0.863 |
| primary_c_append_reverse | 3.70 | 4.03 | 0.917 |
| primary_c_append_utf8 | 3.69 | 3.85 | 0.957 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_insert_equal | 3.71 | 3.70 | 1.000 |
| primary_insert_first | 0.57 | 0.50 | 1.145 |
| primary_insert_full | 3.69 | 3.69 | 1.000 |
| primary_insert_long | 25.80 | 26.87 | 0.959 |
| primary_insert_long_equal | 25.30 | 26.21 | 0.958 |
| primary_insert_mixed | 9.12 | 9.19 | 0.994 |
| primary_insert_next | 3.72 | 3.76 | 0.997 |
| primary_insert_reverse | 3.40 | 3.40 | 0.998 |
| primary_insert_utf8 | 3.39 | 3.39 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_c_insert_equal | 3.68 | 4.02 | 0.918 |
| primary_c_insert_first | 0.57 | 2.19 | 0.260 |
| primary_c_insert_full | 3.70 | 4.12 | 0.899 |
| primary_c_insert_long | 25.83 | 31.24 | 0.841 |
| primary_c_insert_long_equal | 25.13 | 31.27 | 0.819 |
| primary_c_insert_mixed | 9.07 | 11.13 | 0.815 |
| primary_c_insert_next | 3.70 | 4.10 | 0.901 |
| primary_c_insert_reverse | 3.39 | 4.05 | 0.841 |
| primary_c_insert_utf8 | 3.39 | 3.88 | 0.874 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_grow_clamp | 0.68 | 0.68 | 1.002 |
| primary_grow_double | 0.68 | 0.68 | 1.002 |
| primary_grow_first | 0.68 | 0.68 | 1.001 |
| primary_grow_half | 0.69 | 0.69 | 1.004 |
| primary_grow_max | 0.92 | 0.68 | 1.357 |
| primary_grow_mixed | 0.71 | 0.68 | 1.038 |
| primary_grow_none | 0.68 | 0.68 | 1.002 |
| primary_grow_small | 0.68 | 0.68 | 1.001 |
| primary_grow_wide | 0.93 | 0.68 | 1.356 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_c_grow_clamp | 0.68 | 1.23 | 0.554 |
| primary_c_grow_double | 0.68 | 1.23 | 0.554 |
| primary_c_grow_first | 0.68 | 1.23 | 0.555 |
| primary_c_grow_half | 0.68 | 1.23 | 0.555 |
| primary_c_grow_max | 0.92 | 1.23 | 0.751 |
| primary_c_grow_mixed | 0.71 | 1.23 | 0.574 |
| primary_c_grow_none | 0.68 | 1.23 | 0.554 |
| primary_c_grow_small | 0.68 | 1.23 | 0.554 |
| primary_c_grow_wide | 0.93 | 1.23 | 0.751 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_finish_complete | 0.43 | 0.43 | 1.000 |
| primary_finish_declined | 0.43 | 0.43 | 1.000 |
| primary_finish_empty | 0.43 | 0.43 | 1.000 |
| primary_finish_mixed | 0.43 | 0.43 | 1.000 |
| primary_finish_partial | 0.56 | 0.51 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_universe_both | 0.43 | 0.43 | 1.000 |
| primary_universe_directory | 0.44 | 0.44 | 1.000 |
| primary_universe_mixed | 0.43 | 0.43 | 1.000 |
| primary_universe_resident | 0.43 | 0.43 | 1.000 |
| primary_universe_restricted | 0.43 | 0.43 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_resident_copied | 0.43 | 0.43 | 0.999 |
| primary_resident_empty | 0.43 | 0.43 | 1.000 |
| primary_resident_many | 0.43 | 0.43 | 1.000 |
| primary_resident_max | 0.43 | 0.43 | 1.000 |
| primary_resident_mixed | 0.43 | 0.43 | 1.000 |
| primary_resident_one | 0.43 | 0.43 | 1.000 |
| primary_resident_other | 0.43 | 0.43 | 1.000 |

### Prepared directory walks

Each batch runs 32 calls with a prepared source. `direct` and `logical`
copy the IDs into a vector, and `collect` inserts them into a persistent
set. Several walks end in an error, including repeated and reversed IDs,
a full limit, cancellation and a source that declines after lending an
ID. The harness checks which decisions ran before timing.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_set_collect_walk_clamp | 6,157.56 | 6,196.62 | 0.994 |
| primary_set_collect_walk_double | 2,893.89 | 2,908.86 | 0.995 |
| primary_set_collect_walk_edge | 2,888.03 | 2,895.83 | 0.998 |
| primary_set_collect_walk_end | 5,666.02 | 5,642.58 | 0.994 |
| primary_set_collect_walk_equal | 2,804.67 | 2,835.28 | 0.996 |
| primary_set_collect_walk_exact | 2,746.73 | 2,761.72 | 0.992 |
| primary_set_collect_walk_exact_cancel | 1,193.36 | 1,203.78 | 0.996 |
| primary_set_collect_walk_fallback | 439.47 | 438.14 | 0.998 |
| primary_set_collect_walk_fallback_short | 402.34 | 404.30 | 0.995 |
| primary_set_collect_walk_fault | 669.28 | 669.92 | 0.996 |
| primary_set_collect_walk_full_equal | 2,769.53 | 2,796.88 | 0.995 |
| primary_set_collect_walk_full_reverse | 2,761.06 | 2,779.30 | 0.996 |
| primary_set_collect_walk_large | 584,078.77 | 577,435.55 | 0.998 |
| primary_set_collect_walk_large_over | 559,046.88 | 578,149.08 | 0.998 |
| primary_set_collect_walk_middle | 5,662.11 | 5,683.59 | 0.996 |
| primary_set_collect_walk_near | 8,290.36 | 8,308.59 | 1.000 |
| primary_set_collect_walk_none | 90.48 | 89.84 | 1.000 |
| primary_set_collect_walk_one | 147.14 | 147.16 | 1.000 |
| primary_set_collect_walk_over | 2,787.75 | 2,804.69 | 0.993 |
| primary_set_collect_walk_partial | 164.70 | 165.34 | 1.007 |
| primary_set_collect_walk_partial_equal | 539.06 | 541.69 | 0.995 |
| primary_set_collect_walk_partial_full | 1,311.19 | 1,308.59 | 0.995 |
| primary_set_collect_walk_partial_many | 3,503.25 | 3,529.95 | 0.997 |
| primary_set_collect_walk_prefix | 8,464.86 | 8,445.97 | 1.001 |
| primary_set_collect_walk_short | 1,662.78 | 1,673.83 | 0.995 |
| primary_set_collect_walk_small | 1,630.22 | 1,643.89 | 0.995 |
| primary_set_collect_walk_start | 173.19 | 175.78 | 1.000 |
| primary_set_collect_walk_utf8 | 455.72 | 458.33 | 0.994 |
| primary_set_collect_walk_wide | 19,468.09 | 19,563.81 | 0.994 |
| primary_set_collect_walk_wide_cancel | 9,063.16 | 9,096.38 | 0.993 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_list_direct_walk_clamp | 4,196.61 | 4,195.31 | 1.000 |
| primary_list_direct_walk_double | 2,033.88 | 2,035.81 | 1.000 |
| primary_list_direct_walk_edge | 3,201.83 | 2,361.33 | 1.000 |
| primary_list_direct_walk_end | 3,771.48 | 3,800.14 | 0.999 |
| primary_list_direct_walk_equal | 1,959.64 | 1,955.08 | 0.999 |
| primary_list_direct_walk_exact | 2,046.88 | 1,978.52 | 1.001 |
| primary_list_direct_walk_exact_cancel | 1,035.80 | 1,035.16 | 0.999 |
| primary_list_direct_walk_fault | 711.58 | 709.62 | 1.000 |
| primary_list_direct_walk_full_equal | 1,951.83 | 1,947.27 | 1.000 |
| primary_list_direct_walk_full_reverse | 1,939.45 | 1,937.50 | 1.000 |
| primary_list_direct_walk_large | 221,789.72 | 236,587.89 | 0.999 |
| primary_list_direct_walk_large_over | 233,847.00 | 218,686.84 | 1.001 |
| primary_list_direct_walk_middle | 1,934.91 | 1,942.06 | 0.999 |
| primary_list_direct_walk_near | 4,044.91 | 4,059.89 | 1.000 |
| primary_list_direct_walk_none | 188.81 | 188.81 | 1.000 |
| primary_list_direct_walk_one | 244.80 | 243.50 | 0.997 |
| primary_list_direct_walk_over | 1,938.14 | 1,943.36 | 1.000 |
| primary_list_direct_walk_partial | 669.28 | 669.28 | 0.999 |
| primary_list_direct_walk_partial_equal | 604.16 | 606.78 | 1.000 |
| primary_list_direct_walk_partial_full | 675.12 | 690.11 | 1.000 |
| primary_list_direct_walk_partial_many | 2,479.16 | 2,479.16 | 1.001 |
| primary_list_direct_walk_prefix | 4,143.88 | 4,146.48 | 1.000 |
| primary_list_direct_walk_short | 1,311.86 | 1,308.59 | 1.001 |
| primary_list_direct_walk_small | 1,270.83 | 1,266.92 | 1.002 |
| primary_list_direct_walk_start | 285.16 | 288.41 | 1.000 |
| primary_list_direct_walk_utf8 | 522.12 | 523.44 | 1.000 |
| primary_list_direct_walk_wide | 11,283.86 | 11,327.48 | 0.999 |
| primary_list_direct_walk_wide_cancel | 5,837.88 | 5,861.33 | 1.000 |
| primary_list_logical_walk_clamp | 4,311.84 | 4,315.75 | 1.000 |
| primary_list_logical_walk_double | 2,097.02 | 2,095.70 | 0.999 |
| primary_list_logical_walk_edge | 2,102.86 | 2,110.67 | 1.000 |
| primary_list_logical_walk_end | 3,860.03 | 3,856.11 | 1.000 |
| primary_list_logical_walk_equal | 2,035.80 | 2,039.72 | 1.000 |
| primary_list_logical_walk_exact | 4,165.36 | 4,166.66 | 1.000 |
| primary_list_logical_walk_exact_cancel | 1,076.17 | 1,077.47 | 1.000 |
| primary_list_logical_walk_fallback | 489.59 | 487.64 | 1.000 |
| primary_list_logical_walk_fallback_short | 492.83 | 491.55 | 0.999 |
| primary_list_logical_walk_fault | 726.56 | 725.28 | 1.000 |
| primary_list_logical_walk_full_equal | 2,032.55 | 2,031.25 | 1.000 |
| primary_list_logical_walk_full_reverse | 2,020.84 | 2,063.14 | 0.999 |
| primary_list_logical_walk_large | 254,630.20 | 257,564.47 | 1.001 |
| primary_list_logical_walk_large_over | 233,969.41 | 232,929.03 | 1.000 |
| primary_list_logical_walk_middle | 2,026.69 | 2,021.50 | 1.001 |
| primary_list_logical_walk_near | 4,217.44 | 4,184.25 | 1.001 |
| primary_list_logical_walk_none | 190.09 | 190.75 | 1.003 |
| primary_list_logical_walk_one | 248.70 | 250.00 | 0.997 |
| primary_list_logical_walk_over | 2,028.64 | 2,019.55 | 1.001 |
| primary_list_logical_walk_partial | 277.34 | 277.34 | 1.000 |
| primary_list_logical_walk_partial_equal | 1,362.62 | 1,363.92 | 1.001 |
| primary_list_logical_walk_partial_full | 670.59 | 672.52 | 0.999 |
| primary_list_logical_walk_partial_many | 2,575.53 | 2,611.98 | 1.000 |
| primary_list_logical_walk_prefix | 4,194.02 | 4,195.95 | 1.000 |
| primary_list_logical_walk_short | 1,384.11 | 1,381.52 | 1.001 |
| primary_list_logical_walk_small | 1,327.48 | 1,324.22 | 0.998 |
| primary_list_logical_walk_start | 309.25 | 307.94 | 0.998 |
| primary_list_logical_walk_utf8 | 544.28 | 545.56 | 1.000 |
| primary_list_logical_walk_wide | 11,744.14 | 11,697.92 | 0.999 |
| primary_list_logical_walk_wide_cancel | 6,041.03 | 6,031.23 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_grow_direct_walk_clamp | 8,498.05 | 7,441.42 | 1.000 |
| primary_grow_direct_walk_double | 3,157.56 | 2,733.08 | 1.000 |
| primary_grow_direct_walk_edge | 2,043.61 | 2,045.56 | 1.000 |
| primary_grow_direct_walk_end | 5,707.69 | 4,018.88 | 0.999 |
| primary_grow_direct_walk_equal | 1,947.27 | 1,949.22 | 0.999 |
| primary_grow_direct_walk_exact | 1,923.84 | 1,930.98 | 1.000 |
| primary_grow_direct_walk_exact_cancel | 1,041.02 | 1,035.80 | 1.001 |
| primary_grow_direct_walk_fault | 710.94 | 714.84 | 0.999 |
| primary_grow_direct_walk_full_equal | 1,977.22 | 1,975.92 | 1.002 |
| primary_grow_direct_walk_full_reverse | 1,947.27 | 1,948.56 | 1.001 |
| primary_grow_direct_walk_large | 227,677.73 | 229,146.48 | 1.000 |
| primary_grow_direct_walk_large_over | 227,170.58 | 219,058.59 | 1.001 |
| primary_grow_direct_walk_middle | 1,951.84 | 1,964.84 | 1.002 |
| primary_grow_direct_walk_near | 4,068.34 | 4,067.70 | 0.999 |
| primary_grow_direct_walk_one | 246.09 | 244.80 | 1.000 |
| primary_grow_direct_walk_over | 1,940.77 | 1,941.41 | 1.000 |
| primary_grow_direct_walk_partial | 274.75 | 272.80 | 1.002 |
| primary_grow_direct_walk_partial_equal | 609.38 | 610.03 | 1.000 |
| primary_grow_direct_walk_partial_full | 657.53 | 658.84 | 1.000 |
| primary_grow_direct_walk_partial_many | 2,557.94 | 2,560.53 | 1.002 |
| primary_grow_direct_walk_prefix | 4,333.34 | 4,337.23 | 1.000 |
| primary_grow_direct_walk_short | 1,326.81 | 1,329.42 | 1.000 |
| primary_grow_direct_walk_small | 1,296.86 | 1,292.97 | 1.000 |
| primary_grow_direct_walk_start | 290.34 | 291.02 | 1.000 |
| primary_grow_direct_walk_utf8 | 1,095.05 | 1,091.80 | 1.000 |
| primary_grow_direct_walk_wide | 11,320.97 | 11,312.50 | 1.000 |
| primary_grow_direct_walk_wide_cancel | 5,794.91 | 5,779.30 | 0.999 |
| primary_grow_logical_walk_clamp | 4,372.39 | 4,363.92 | 0.999 |
| primary_grow_logical_walk_double | 2,100.27 | 2,095.05 | 0.999 |
| primary_grow_logical_walk_edge | 2,119.80 | 2,178.39 | 0.999 |
| primary_grow_logical_walk_end | 3,906.25 | 3,905.59 | 1.001 |
| primary_grow_logical_walk_equal | 2,043.62 | 2,033.86 | 1.000 |
| primary_grow_logical_walk_exact | 1,988.28 | 1,988.92 | 1.003 |
| primary_grow_logical_walk_exact_cancel | 1,072.27 | 1,070.95 | 1.000 |
| primary_grow_logical_walk_fallback | 485.69 | 487.64 | 1.001 |
| primary_grow_logical_walk_fallback_short | 493.48 | 492.84 | 0.999 |
| primary_grow_logical_walk_fault | 733.08 | 739.58 | 0.998 |
| primary_grow_logical_walk_full_equal | 2,039.72 | 2,031.23 | 1.000 |
| primary_grow_logical_walk_full_reverse | 2,051.44 | 2,052.09 | 1.001 |
| primary_grow_logical_walk_large | 244,615.23 | 239,370.45 | 1.002 |
| primary_grow_logical_walk_large_over | 253,791.67 | 230,658.22 | 1.004 |
| primary_grow_logical_walk_middle | 2,057.95 | 2,050.14 | 0.998 |
| primary_grow_logical_walk_near | 4,206.39 | 4,205.08 | 1.001 |
| primary_grow_logical_walk_one | 250.00 | 250.64 | 0.998 |
| primary_grow_logical_walk_over | 2,031.25 | 2,020.83 | 0.998 |
| primary_grow_logical_walk_partial | 281.25 | 279.94 | 1.002 |
| primary_grow_logical_walk_partial_equal | 630.86 | 633.45 | 0.999 |
| primary_grow_logical_walk_partial_full | 672.52 | 673.19 | 1.000 |
| primary_grow_logical_walk_partial_many | 2,552.08 | 2,542.97 | 0.999 |
| primary_grow_logical_walk_prefix | 4,239.58 | 4,227.88 | 0.999 |
| primary_grow_logical_walk_short | 1,378.25 | 1,380.86 | 0.999 |
| primary_grow_logical_walk_small | 1,307.30 | 1,307.28 | 1.000 |
| primary_grow_logical_walk_start | 294.28 | 290.38 | 0.998 |
| primary_grow_logical_walk_utf8 | 564.47 | 561.84 | 1.000 |
| primary_grow_logical_walk_wide | 11,737.64 | 11,765.62 | 1.000 |
| primary_grow_logical_walk_wide_cancel | 6,063.78 | 6,044.28 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_finish_collect_walk_clamp | 6,169.92 | 6,167.33 | 1.000 |
| primary_finish_collect_walk_double | 2,931.00 | 2,927.08 | 1.001 |
| primary_finish_collect_walk_edge | 2,923.19 | 2,928.39 | 1.000 |
| primary_finish_collect_walk_empty | 65.09 | 67.05 | 0.981 |
| primary_finish_collect_walk_exact | 2,766.92 | 2,794.27 | 1.000 |
| primary_finish_collect_walk_exact_cancel | 1,207.03 | 1,205.08 | 0.999 |
| primary_finish_collect_walk_fallback | 424.48 | 425.14 | 0.997 |
| primary_finish_collect_walk_fallback_short | 408.86 | 407.55 | 1.001 |
| primary_finish_collect_walk_large | 567,083.98 | 571,819.00 | 0.999 |
| primary_finish_collect_walk_one | 150.39 | 151.06 | 1.000 |
| primary_finish_collect_walk_partial | 166.67 | 169.28 | 1.000 |
| primary_finish_collect_walk_partial_full | 598.30 | 597.00 | 1.000 |
| primary_finish_collect_walk_partial_many | 3,588.53 | 3,578.78 | 0.999 |
| primary_finish_collect_walk_prefix | 8,908.20 | 8,845.03 | 1.001 |
| primary_finish_collect_walk_small | 1,649.73 | 1,647.78 | 0.999 |
| primary_finish_collect_walk_utf8 | 455.73 | 456.38 | 1.000 |
| primary_finish_collect_walk_wide | 19,562.50 | 19,534.50 | 1.000 |
| primary_finish_collect_walk_wide_cancel | 9,137.38 | 9,102.22 | 1.000 |
| primary_finish_direct_walk_clamp | 4,204.44 | 4,219.41 | 0.999 |
| primary_finish_direct_walk_double | 2,044.28 | 2,039.05 | 1.000 |
| primary_finish_direct_walk_edge | 2,039.06 | 2,039.06 | 0.999 |
| primary_finish_direct_walk_empty | 153.66 | 153.64 | 1.000 |
| primary_finish_direct_walk_exact | 1,896.50 | 1,926.44 | 1.000 |
| primary_finish_direct_walk_exact_cancel | 1,039.70 | 1,038.41 | 0.998 |
| primary_finish_direct_walk_fallback | 350.25 | 350.28 | 0.998 |
| primary_finish_direct_walk_fallback_short | 201.81 | 203.12 | 1.000 |
| primary_finish_direct_walk_large | 232,077.47 | 234,576.19 | 1.000 |
| primary_finish_direct_walk_one | 243.47 | 242.83 | 0.995 |
| primary_finish_direct_walk_partial | 278.00 | 278.64 | 1.000 |
| primary_finish_direct_walk_partial_full | 657.56 | 659.52 | 1.000 |
| primary_finish_direct_walk_partial_many | 2,486.98 | 2,490.23 | 0.999 |
| primary_finish_direct_walk_prefix | 4,125.64 | 4,126.95 | 1.000 |
| primary_finish_direct_walk_small | 1,265.62 | 1,266.92 | 1.000 |
| primary_finish_direct_walk_utf8 | 526.05 | 531.25 | 0.999 |
| primary_finish_direct_walk_wide | 11,317.70 | 11,269.53 | 0.999 |
| primary_finish_direct_walk_wide_cancel | 5,835.30 | 5,809.23 | 1.000 |
| primary_finish_logical_walk_clamp | 4,412.09 | 4,414.72 | 0.999 |
| primary_finish_logical_walk_double | 2,102.88 | 2,099.62 | 1.001 |
| primary_finish_logical_walk_edge | 2,131.52 | 2,132.17 | 0.999 |
| primary_finish_logical_walk_empty | 160.81 | 160.16 | 1.000 |
| primary_finish_logical_walk_exact | 1,998.05 | 2,000.66 | 1.000 |
| primary_finish_logical_walk_exact_cancel | 1,083.98 | 1,080.75 | 1.001 |
| primary_finish_logical_walk_fallback | 492.84 | 492.19 | 0.998 |
| primary_finish_logical_walk_fallback_short | 487.62 | 501.95 | 0.994 |
| primary_finish_logical_walk_large | 236,894.53 | 233,366.53 | 1.000 |
| primary_finish_logical_walk_one | 250.64 | 250.66 | 0.997 |
| primary_finish_logical_walk_partial | 289.06 | 287.78 | 0.995 |
| primary_finish_logical_walk_partial_full | 674.47 | 675.14 | 0.998 |
| primary_finish_logical_walk_partial_many | 2,554.70 | 2,557.30 | 1.001 |
| primary_finish_logical_walk_prefix | 4,244.14 | 4,248.03 | 1.001 |
| primary_finish_logical_walk_small | 1,313.80 | 1,313.16 | 1.000 |
| primary_finish_logical_walk_utf8 | 550.78 | 548.83 | 1.000 |
| primary_finish_logical_walk_wide | 11,714.84 | 11,787.11 | 0.999 |
| primary_finish_logical_walk_wide_cancel | 6,014.33 | 6,006.50 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_universe_collect_walk_empty | 66.41 | 65.12 | 1.000 |
| primary_universe_collect_walk_exact | 3,050.77 | 2,878.91 | 1.001 |
| primary_universe_collect_walk_fallback | 433.59 | 432.95 | 1.000 |
| primary_universe_collect_walk_one | 149.75 | 149.08 | 1.000 |
| primary_universe_collect_walk_partial | 165.38 | 164.06 | 1.000 |
| primary_universe_direct_walk_fallback | 339.84 | 341.16 | 0.996 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_resident_collect_walk_empty | 66.41 | 65.12 | 1.000 |
| primary_resident_collect_walk_exact | 2,769.52 | 2,769.53 | 1.000 |
| primary_resident_collect_walk_fallback | 429.69 | 431.00 | 1.001 |
| primary_resident_collect_walk_one | 149.75 | 149.08 | 1.000 |
| primary_resident_direct_walk_fallback | 346.34 | 344.39 | 0.998 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_collect_walk_clamp | 6,291.67 | 6,649.08 | 0.994 |
| primary_collect_walk_double | 2,884.77 | 2,923.17 | 0.996 |
| primary_collect_walk_edge | 2,934.89 | 2,943.36 | 0.997 |
| primary_collect_walk_empty | 66.41 | 65.12 | 1.000 |
| primary_collect_walk_end | 5,611.97 | 5,619.14 | 0.995 |
| primary_collect_walk_equal | 2,811.84 | 2,820.31 | 0.995 |
| primary_collect_walk_exact | 2,770.19 | 2,794.28 | 0.993 |
| primary_collect_walk_exact_cancel | 1,200.52 | 1,203.78 | 0.993 |
| primary_collect_walk_fallback | 432.94 | 438.16 | 0.995 |
| primary_collect_walk_fallback_short | 398.44 | 399.08 | 0.999 |
| primary_collect_walk_fault | 665.38 | 669.27 | 0.998 |
| primary_collect_walk_fault_empty | 158.86 | 158.84 | 1.000 |
| primary_collect_walk_full_equal | 2,776.06 | 2,802.09 | 0.993 |
| primary_collect_walk_full_reverse | 2,772.80 | 2,808.58 | 0.995 |
| primary_collect_walk_large | 586,222.00 | 577,723.94 | 0.988 |
| primary_collect_walk_large_over | 609,395.17 | 592,426.42 | 0.999 |
| primary_collect_walk_middle | 2,802.73 | 2,825.52 | 0.993 |
| primary_collect_walk_near | 8,362.64 | 8,367.19 | 0.999 |
| primary_collect_walk_none | 89.84 | 88.56 | 1.000 |
| primary_collect_walk_one | 149.09 | 148.44 | 1.004 |
| primary_collect_walk_over | 2,794.27 | 2,807.30 | 0.994 |
| primary_collect_walk_partial | 168.62 | 167.97 | 1.000 |
| primary_collect_walk_partial_equal | 539.06 | 544.25 | 0.995 |
| primary_collect_walk_partial_full | 592.44 | 597.02 | 0.993 |
| primary_collect_walk_partial_many | 3,477.22 | 3,483.72 | 0.997 |
| primary_collect_walk_prefix | 8,550.78 | 8,620.45 | 1.000 |
| primary_collect_walk_short | 1,655.59 | 1,667.33 | 0.994 |
| primary_collect_walk_small | 1,647.14 | 1,644.53 | 0.997 |
| primary_collect_walk_start | 173.19 | 174.47 | 1.000 |
| primary_collect_walk_utf8 | 449.22 | 453.77 | 0.992 |
| primary_collect_walk_wide | 19,561.20 | 19,626.30 | 0.994 |
| primary_collect_walk_wide_cancel | 9,069.02 | 9,129.56 | 0.993 |
| primary_direct_walk_clamp | 4,208.34 | 4,212.23 | 1.000 |
| primary_direct_walk_double | 2,027.34 | 2,029.30 | 0.999 |
| primary_direct_walk_edge | 2,046.86 | 2,048.17 | 1.002 |
| primary_direct_walk_empty | 157.56 | 157.56 | 1.000 |
| primary_direct_walk_end | 3,747.38 | 3,741.55 | 0.999 |
| primary_direct_walk_equal | 1,968.73 | 1,976.56 | 1.000 |
| primary_direct_walk_exact | 3,320.31 | 3,910.16 | 1.000 |
| primary_direct_walk_exact_cancel | 1,039.70 | 1,039.06 | 0.999 |
| primary_direct_walk_fallback | 343.75 | 343.75 | 1.000 |
| primary_direct_walk_fallback_short | 212.25 | 212.25 | 1.000 |
| primary_direct_walk_fault | 714.20 | 712.25 | 1.000 |
| primary_direct_walk_full_equal | 1,948.58 | 1,944.03 | 0.999 |
| primary_direct_walk_full_reverse | 1,965.48 | 1,963.56 | 1.000 |
| primary_direct_walk_large | 226,822.27 | 245,990.88 | 1.000 |
| primary_direct_walk_large_over | 250,427.73 | 234,028.64 | 1.000 |
| primary_direct_walk_middle | 1,934.25 | 1,932.95 | 1.001 |
| primary_direct_walk_near | 4,056.66 | 4,054.69 | 1.000 |
| primary_direct_walk_none | 188.14 | 190.11 | 1.000 |
| primary_direct_walk_one | 238.28 | 238.28 | 1.000 |
| primary_direct_walk_over | 1,942.70 | 1,942.72 | 1.000 |
| primary_direct_walk_partial | 269.53 | 269.53 | 0.998 |
| primary_direct_walk_partial_equal | 615.23 | 617.19 | 0.999 |
| primary_direct_walk_partial_full | 653.66 | 654.94 | 1.002 |
| primary_direct_walk_partial_many | 2,476.55 | 2,475.27 | 0.999 |
| primary_direct_walk_prefix | 4,136.08 | 4,158.20 | 0.998 |
| primary_direct_walk_short | 1,317.08 | 1,318.38 | 0.999 |
| primary_direct_walk_small | 2,647.78 | 2,650.38 | 0.999 |
| primary_direct_walk_start | 285.16 | 287.75 | 1.000 |
| primary_direct_walk_utf8 | 528.66 | 529.28 | 0.999 |
| primary_direct_walk_wide | 11,535.80 | 11,485.03 | 1.001 |
| primary_direct_walk_wide_cancel | 6,048.83 | 5,937.52 | 1.000 |
| primary_logical_walk_clamp | 4,378.91 | 4,365.91 | 1.000 |
| primary_logical_walk_double | 2,121.75 | 2,114.59 | 1.002 |
| primary_logical_walk_edge | 2,140.62 | 2,146.48 | 0.999 |
| primary_logical_walk_empty | 165.38 | 164.06 | 1.000 |
| primary_logical_walk_end | 3,924.48 | 3,899.75 | 0.999 |
| primary_logical_walk_equal | 2,149.75 | 2,204.44 | 1.000 |
| primary_logical_walk_exact | 1,996.09 | 1,993.48 | 0.999 |
| primary_logical_walk_exact_cancel | 1,505.20 | 1,717.44 | 1.001 |
| primary_logical_walk_fallback | 486.98 | 492.84 | 0.997 |
| primary_logical_walk_fallback_short | 483.06 | 489.58 | 0.993 |
| primary_logical_walk_fault | 725.25 | 725.25 | 1.000 |
| primary_logical_walk_full_equal | 2,016.94 | 2,020.84 | 0.999 |
| primary_logical_walk_full_reverse | 2,038.41 | 2,026.67 | 1.002 |
| primary_logical_walk_large | 231,080.08 | 231,525.41 | 1.001 |
| primary_logical_walk_large_over | 235,855.47 | 227,557.30 | 1.001 |
| primary_logical_walk_middle | 4,253.92 | 4,258.47 | 1.002 |
| primary_logical_walk_near | 4,199.86 | 4,184.89 | 0.999 |
| primary_logical_walk_none | 197.94 | 196.62 | 1.004 |
| primary_logical_walk_one | 250.00 | 250.00 | 1.000 |
| primary_logical_walk_over | 2,030.59 | 2,037.11 | 1.000 |
| primary_logical_walk_partial | 281.25 | 280.61 | 0.995 |
| primary_logical_walk_partial_equal | 643.22 | 641.91 | 1.002 |
| primary_logical_walk_partial_full | 681.64 | 681.00 | 0.997 |
| primary_logical_walk_partial_many | 2,577.47 | 2,568.36 | 1.000 |
| primary_logical_walk_prefix | 4,240.89 | 4,268.23 | 1.000 |
| primary_logical_walk_short | 1,350.92 | 1,351.56 | 1.001 |
| primary_logical_walk_small | 1,314.45 | 1,317.72 | 1.001 |
| primary_logical_walk_start | 698.58 | 694.66 | 1.002 |
| primary_logical_walk_utf8 | 546.88 | 546.88 | 1.000 |
| primary_logical_walk_wide | 11,847.66 | 11,825.52 | 1.000 |
| primary_logical_walk_wide_cancel | 6,015.62 | 6,007.16 | 1.000 |

### Complete queries over a primary directory

A 512-document collection without indexed fields serves its IDs from
memory. The `ids` cases copy every ID in batches of 32. The other cases
run a page or a count over all documents in batches of eight. The tests
compare each response with a scan before timing.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_set_query_absent | 168,789.06 | 168,395.88 | 1.000 |
| primary_set_query_all | 62,322.94 | 62,372.38 | 1.000 |
| primary_set_query_declined | 72,974.00 | 72,992.12 | 1.000 |
| primary_set_query_equal | 171,229.19 | 171,351.50 | 0.999 |
| primary_set_query_page | 296,354.19 | 295,200.50 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_list_query_ids | 27,964.19 | 27,940.75 | 1.000 |
| primary_list_query_ids_logical | 28,406.27 | 28,399.73 | 0.999 |
| primary_list_query_ids_rows | 39,534.50 | 39,446.62 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_grow_query_ids | 27,955.08 | 27,994.78 | 1.000 |
| primary_grow_query_ids_logical | 28,362.64 | 28,339.86 | 1.000 |
| primary_grow_query_ids_rows | 39,600.27 | 39,623.05 | 1.000 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_finish_query_absent | 168,695.25 | 168,580.69 | 1.000 |
| primary_finish_query_all | 61,882.81 | 61,783.88 | 1.000 |
| primary_finish_query_declined | 72,742.19 | 72,713.56 | 1.000 |
| primary_finish_query_equal | 171,580.75 | 170,492.19 | 0.999 |
| primary_finish_query_ids | 27,878.23 | 27,811.84 | 1.001 |
| primary_finish_query_ids_declined | 16,652.34 | 16,650.39 | 1.001 |
| primary_finish_query_ids_logical | 28,095.70 | 28,126.95 | 0.999 |
| primary_finish_query_ids_rows | 40,039.72 | 39,890.64 | 1.001 |
| primary_finish_query_page | 296,033.88 | 294,622.38 | 1.002 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_universe_query_absent | 170,114.62 | 168,466.06 | 1.000 |
| primary_universe_query_all | 62,122.38 | 62,101.50 | 1.000 |
| primary_universe_query_declined | 72,718.69 | 72,695.31 | 1.000 |
| primary_universe_query_equal | 170,768.25 | 171,049.50 | 1.000 |
| primary_universe_query_ids_declined | 16,702.48 | 16,686.84 | 0.999 |
| primary_universe_query_page | 296,190.12 | 294,505.19 | 1.001 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_resident_query_absent | 168,781.25 | 168,226.56 | 0.999 |
| primary_resident_query_all | 62,101.62 | 62,088.50 | 1.000 |
| primary_resident_query_declined | 72,901.00 | 72,976.56 | 1.000 |
| primary_resident_query_equal | 170,484.38 | 170,416.62 | 0.999 |
| primary_resident_query_ids_declined | 16,698.58 | 16,669.92 | 1.000 |
| primary_resident_query_page | 297,010.44 | 296,218.75 | 0.999 |

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| primary_query_absent | 169,203.12 | 169,570.31 | 1.000 |
| primary_query_all | 62,091.19 | 62,075.50 | 1.000 |
| primary_query_declined | 73,106.75 | 73,270.88 | 1.001 |
| primary_query_equal | 171,750.00 | 171,059.81 | 1.000 |
| primary_query_ids | 28,027.36 | 27,785.81 | 1.001 |
| primary_query_ids_declined | 16,619.16 | 16,627.61 | 1.000 |
| primary_query_ids_logical | 28,304.70 | 28,233.72 | 1.000 |
| primary_query_ids_rows | 39,600.27 | 39,685.55 | 1.001 |
| primary_query_page | 296,869.81 | 295,325.56 | 1.000 |

Across 32 isolated comparisons the ratios were 0.999–1.002
in the full suite and 0.998–1.003 in the [focused repeat](primary-replay.txt).
Switching all grouped operations measured 1.000–1.001 in the full suite.

## Ordered page decoder

[`Page::decode`](../../crates/kasumi-store/src/ordered_pages.rs) checks one
page of an ordered store tree. The [report](pages.md) has the tables. These
are the first cases outside the query crate and the first measured in the
workspace release profile, with thin LTO and one codegen unit.

| Log | Contents | Runs |
| --- | --- | ---: |
| [pages-plain-shipping.txt](pages-plain-shipping.txt) | 52 cases in the release profile, present source | 7 |
| [pages-plain-established.txt](pages-plain-established.txt) | All 52 with `lto=off` and 16 codegen units, present source | 7 |
| [pages-plain-variants.txt](pages-plain-variants.txt) | Hand edits of the present C, from a separate harness | 7 |
| [pages-inline.txt](pages-inline.txt) | Trial of the parser as inline Rust, release profile | 7 |
| [pages-inline-probe.txt](pages-inline-probe.txt) | Causes of its cost, from the separate harness | 7 |
| [pages-results.txt](pages-results.txt) | 52 cases in the release profile, first version | 7 |
| [pages-rerun.txt](pages-rerun.txt) | An independent repeat of its parser and decode cases, release profile | 7 |
| [pages-no-lto.txt](pages-no-lto.txt) | All 52 of the first version with `lto=off` and 16 codegen units | 7 |
| [pages-inlined-reader.txt](pages-inlined-reader.txt) | The same, with the Rust reader marked `#[inline(always)]` | 3 |
| [pages-plain-candidate.txt](pages-plain-candidate.txt) | A plain byte loop compiled by a candidate compiler, release profile | 7 |
| [pages-variants.txt](pages-variants.txt) | Hand edits of the first version's C, from a separate harness | 7 |
| [pages-database.txt](pages-database.txt) | A database workload in two executables, first version | 8 each |

The 52 cases are 23 pages for the parser alone, the same 23 for the
complete decode and six tree reads. The harness fits the batch size to the
machine in each process, so batch sizes differ between runs. Ratios from
`lto=off` favor Makoto here because that profile slows the Rust decoder
and leaves the C unchanged.

## KV directory pages

With `makoto-directory`, kasumi-kv validates and searches the 16 KiB pages of its
[directory](../../crates/kasumi-kv/src/directory.rs) in Makoto. The
[report](kv-directory.md) has the tables. The harness records core types and
times Rust against itself.

| Log | Contents | Runs |
| --- | --- | ---: |
| [kv-directory-shipping.txt](kv-directory-shipping.txt) | 103 cases in the release profile | 7 |
| [kv-directory-established.txt](kv-directory-established.txt) | The same with `lto=off` and 16 codegen units | 7 |
| [kv-directory-trial.txt](kv-directory-trial.txt) | The same against a [faster Rust side](kv-directory-trial.py), release profile | 7 |
| [kv-directory-first.txt](kv-directory-first.txt) | A first campaign whose pairs favored their second half, release profile | 7 |
| [kv-directory-second.txt](kv-directory-second.txt) | A second campaign before a change to the rank functions, release profile | 7 |
| [kv-directory-second-established.txt](kv-directory-second-established.txt) | The same with `lto=off` and 16 codegen units | 7 |
| [kv-directory-second-trial.txt](kv-directory-second-trial.txt) | The same against the faster Rust side, stopped in the fourth run | 3 |
| [kv-directory-load.txt](kv-directory-load.txt) | Times, exit codes and load averages of every process | |

The 103 cases are 67 operations on one page and 36 reads. They are not among
the 4,150 cases above.

## Counted pages

With `makoto-topk`, kasumi-query selects the best counts of a whole collection
and orders counted groups in Makoto. The [report](topk.md) has the tables. The
harness records core types and times Rust against itself.

| Log | Contents | Runs |
| --- | --- | ---: |
| [topk-shipping.txt](topk-shipping.txt) | 268 cases in the release profile | 7 |
| [topk-plain.txt](topk-plain.txt) | The same with the cancellation check of the library instead of the one for tests | 7 |
| [topk-established.txt](topk-established.txt) | The first with `lto=off` and 16 codegen units | 7 |
| [topk-packed.txt](topk-packed.txt) | The second against [Rust with packed words](topk-trial.py), release profile | 7 |
| [topk-std.txt](topk-std.txt) | The second against the selection and sort of the standard library, release profile | 7 |
| [topk-load.txt](topk-load.txt) | Times, exit codes and load averages of every process | |
| [topk-document-sort.txt](topk-document-sort.txt) | Share of the document sort in a query and a prototype in C | 1 and 3 |

The 268 cases are 100 pages, 144 orders of groups and 24 complete queries. They
are not among the 4,150 cases above.

## Filter programs

With `makoto-predicate`, kasumi-query tests documents against a filter with a flat
program in Makoto. The [report](predicate-program.md) has the tables. The harness records core
types and times Rust against itself.

| Log | Contents | Runs |
| --- | --- | ---: |
| [predicate-shipping.txt](predicate-shipping.txt) | 69 cases in the release profile | 7 |
| [predicate-established.txt](predicate-established.txt) | The same with `lto=off` and 16 codegen units | 7 |
| [predicate-plain.txt](predicate-plain.txt) | The first with the cancellation check of the library instead of the one for tests | 7 |
| [predicate-improved.txt](predicate-improved.txt) | The third against [Rust without copies](predicate-improved.rs), release profile | 7 |
| [predicate-loop.txt](predicate-loop.txt) | The third with [one call for all tests of a field](predicate-loop.patch), release profile | 7 |
| [predicate-load.txt](predicate-load.txt) | Times, exit codes and load averages of every process | |
| [predicate-short-before.txt](predicate-short-before.txt) | 99 cases over few documents against a Rust side without a program, release profile, before the rule | 7 |
| [predicate-short-shipping.txt](predicate-short-shipping.txt) | The same with a program only where the documents repay it | 7 |
| [predicate-short-established.txt](predicate-short-established.txt) | The same with `lto=off` and 16 codegen units | 7 |
| [predicate-short-load.txt](predicate-short-load.txt) | Times, exit codes and load averages of these | |
| [predicate-rule-shipping.txt](predicate-rule-shipping.txt) | The 53 cases over one or 10,000 documents with the rule, release profile ([load](predicate-rule-load.txt)) | 7 |

## Joint count table

With `makoto-joint`, kasumi-query keeps the counts of two fields together and adds up what a
filter selects in Makoto. The [report](joint-table.md) has the tables. The harness records core
types and times Rust against itself.

| Log | Contents | Runs |
| --- | --- | ---: |
| [joint-shipping.txt](joint-shipping.txt) | 317 cases in the release profile, 152 of them against safe Rust with the layout of the port | 7 |
| [joint-established.txt](joint-established.txt) | The same with `lto=off` and 16 codegen units | 7 |
| [joint-load.txt](joint-load.txt) | Times, exit codes and load averages of every process | |
| [joint-earlier.txt](joint-earlier.txt) | Group tables and load averages of three campaigns before changes to the binding or the benchmark | 1, 7 and 7 |

The cases are not among the 4,150 above.

## Row blocks of frozen runs

With `makoto-blocks`, kasumi-frozen-run encodes, decodes, checks and searches its row
blocks in Makoto. The [report](frozen-blocks.md) has the tables. The harness records
core types, times Rust against itself and gives the halves of a pair different blocks.

| Log | Contents | Runs |
| --- | --- | ---: |
| [frozen-blocks-shipping.txt](frozen-blocks-shipping.txt) | 83 cases in the release profile | 7 |
| [frozen-blocks-repeat.txt](frozen-blocks-repeat.txt) | The same executable again on a quieter machine | 7 |
| [frozen-blocks-established.txt](frozen-blocks-established.txt) | The same with `lto=off` and 16 codegen units | 7 |
| [frozen-blocks-safe.txt](frozen-blocks-safe.txt) | The same against Rust with two [safe changes](frozen-blocks-trial.py), release profile | 7 |
| [frozen-blocks-search.txt](frozen-blocks-search.txt) | The same with a branching search loop as well, release profile | 7 |
| [frozen-blocks-moves.txt](frozen-blocks-moves.txt) | The same against Rust that also moves 16 bytes at a time, release profile | 7 |
| [frozen-blocks-shipping-off.txt](frozen-blocks-shipping-off.txt), [frozen-blocks-established-off.txt](frozen-blocks-established-off.txt) | Rust in builds without the feature | 3 each |
| [frozen-blocks-store-shipping.txt](frozen-blocks-store-shipping.txt), [frozen-blocks-store-established.txt](frozen-blocks-store-established.txt) | Complete stores through `live-bench` and `cold-lookup` | 7 each |
| [frozen-blocks-import-switched.txt](frozen-blocks-import-switched.txt) | Imports of a scratch build that switches the functions between Makoto and Rust | 9 |
| [frozen-blocks-first.txt](frozen-blocks-first.txt), [frozen-blocks-first-established.txt](frozen-blocks-first-established.txt) | A first campaign before a change to the check of plain blocks | 7 each |
| [frozen-blocks-load.txt](frozen-blocks-load.txt) | Times, exit codes and load averages of every process | |

The cases are not among the 4,150 above.

## Byte comparisons and ordered seeks

The Makoto release compiler checks the full loop and length tie-break
before lowering it. A Rust host can use the generated `Ordering` result
without converting it to an integer rank and back. The C export uses
fixed-size reads through 16 bytes and `memcmp` above that. Checked builds
and standalone executables retain the source loop.

The window inputs contain 16 rows, inclusive bounds and a shared prefix.
Half use descending order. Checking both bounds for every row plus 15
adjacent pairs takes up to 47 key comparisons. Strict ordering puts
all interior keys between the extrema. Checking just the minimum against
the lower bound and the maximum against the upper bound reduces the total
to 17. Every row still gets a length check and ID validation.

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| compare_tiny | 3.40 | 3.40 | 0.999 |
| compare_c_tiny | 3.40 | 3.11 | 1.093 |
| compare_short | 2.79 | 2.80 | 1.000 |
| compare_c_short | 2.79 | 3.04 | 0.922 |
| compare_medium | 2.67 | 2.67 | 1.000 |
| compare_c_medium | 2.67 | 4.67 | 0.572 |
| compare_long | 19.10 | 19.13 | 0.999 |
| compare_c_long | 19.24 | 20.91 | 0.920 |
| compare_mixed | 3.85 | 3.84 | 1.000 |
| compare_c_mixed | 3.91 | 4.88 | 0.792 |
| valid_row_short | 8.11 | 9.20 | 0.895 |
| valid_row_c_short | 8.02 | 8.81 | 0.907 |
| valid_step_short | 4.75 | 4.94 | 0.959 |
| valid_step_c_short | 4.74 | 5.16 | 0.934 |
| window_short | 216.19 | 228.51 | 0.927 |
| window_endpoints_short | 409.71 | 338.26 | 1.170 |
| window_control_short | 196.65 | 212.12 | 0.955 |
| valid_row_long | 59.78 | 64.91 | 0.923 |
| valid_row_c_long | 59.56 | 65.72 | 0.906 |
| valid_step_long | 24.46 | 25.09 | 0.970 |
| valid_step_c_long | 24.20 | 26.73 | 0.909 |
| window_long | 948.89 | 1,000.00 | 0.949 |
| window_endpoints_long | 948.97 | 467.24 | 2.036 |
| window_control_long | 483.56 | 469.56 | 1.033 |

- `compare_tiny`, `short`, `medium` and `long` use 4, 16, 64 and 720 bytes
  respectively. `compare_mixed` cycles through 20 lengths from 1 to 720.
  Each length includes first-byte and last-byte differences, a shorter
  prefix and a tie.
- `valid_row` checks both bounds and the predecessor for one row.
  `valid_step` checks one row with no bounds. Both alternate valid steps
  with duplicate keys.
- `window_short` and `window_long` run the original per-row algorithm on
  both sides. `window_endpoints_*` compares the new Makoto path with the
  original Rust algorithm. **`window_control_*` compares the current
  implementations with endpoint checks on both sides.** Each window
  measurement includes the shared Rust ID check.

## Decimal parsing

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| limits_short | 10.79 | 8.29 | 1.301 |
| limits_fallback | 15.72 | 13.05 | 1.203 |
| limits_reject | 26.40 | 20.59 | 1.280 |
| parts_short | 12.23 | 9.40 | 1.297 |
| parts_c_short | 12.26 | 10.84 | 1.127 |
| decimal_short | 12.37 | 9.99 | 1.241 |
| decimal_c_short | 12.44 | 13.55 | 0.936 |
| parts_mixed | 12.24 | 8.68 | 1.414 |
| parts_c_mixed | 12.28 | 10.28 | 1.197 |
| decimal_mixed | 42.05 | 38.73 | 1.082 |
| decimal_c_mixed | 42.37 | 42.20 | 1.004 |
| parts_fallback | 11.96 | 2.96 | 4.044 |
| parts_c_fallback | 11.97 | 4.73 | 2.547 |
| decimal_fallback | 302.06 | 292.69 | 1.028 |
| decimal_c_fallback | 301.93 | 298.65 | 1.017 |

Each workload has 1,000 strings. The short cases cover plain numbers with
at most 18 digits. Fallback cases use exponents or longer coefficients.
The mixed workload has 90% short inputs and 10% fallback.

- `parts_*` returns a normalized coefficient and scale or requests fallback.
- `limits_*` measures just the status of the length, digit and exponent
  checks, including a separate rejection workload split evenly between the
  four failure codes. The complete parser skips these checks on a short hit.
- `decimal_*` includes both paths through construction of a normalized
  `BigDecimal` and extraction of its coefficient and scale. The Rust
  reference uses its own recognition and limit checks. Both sides use
  the same general decimal library.

## Encoding and bounds

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| field | 93.35 | 62.92 | 1.490 |
| field_fixed | 50.51 | 63.18 | 0.799 |
| encode | 233.57 | 170.89 | 1.390 |
| record | 563.22 | 509.80 | 1.112 |
| inclusive | 0.44 | 0.53 | 0.839 |
| inclusive_c | 0.44 | 1.56 | 0.285 |
| range | 235.10 | 170.35 | 1.391 |
| range_cut | 858.66 | 525.82 | 1.631 |
| overflow | 871.24 | 536.10 | 1.617 |
| overflow_mixed | 868.13 | 536.37 | 1.598 |

- `field` encodes a short string with an embedded zero. Rust grows a
  vector. Makoto writes into a zero-initialized 720-byte stack buffer
  before copying the prefix. `field_fixed` gives Rust the same buffer
  and final copy. Buffer management contributes to the timing difference.
- `encode` constructs a compound key from a string, boolean and negative
  decimal. `record` projects a string, boolean and number from a live
  JSON document. Both codecs use the same field projection and selected
  numeric conversion, so this comparison isolates the tuple implementation.
- `inclusive` isolates all eight combinations of completeness, requested
  inclusivity and direction. `range` builds a complete compound bound.
  `range_cut` uses oversized strings, including cuts inside escape sequences.
- `overflow` compares a full 720-byte stored key with a longer typed
  tuple, including prefix encoding. Probes differ early, late or at the
  shorter string's terminator. `overflow_mixed` uses Makoto for encoding
  and Rust for comparison.

## Learned field model

With `learned-scan`, the Makoto package
[`field`](../../crates/kasumi-query/makoto/field/README.md) fits, predicts
and lists the windows of a learned scan. These results come first in the
profile that ships, the workspace release profile with thin LTO and one
codegen unit. Above one favors Makoto.

- Complete learned-scan queries measured 1.000–1.148× Rust in six cases.
- **Six kernels are slower than Rust.** This milestone is not at parity
  for them.

| Operation | Rust CPU ns | Makoto CPU ns | Shipping (range) | Control | LTO off, 16 units |
| --- | ---: | ---: | ---: | ---: | ---: |
| learned_windows_1 | 4.31 | 5.54 | 0.778 (0.775–0.779) | 1.000 | 1.201 |
| learned_predict_1_range | 1.35 | 1.59 | 0.851 (0.845–0.856) | 0.988 | 1.442 |
| learned_predict_1_miss | 1.32 | 1.54 | 0.858 (0.856–0.864) | 1.000 | 1.257 |
| learned_predict_2_point | 2.20 | 2.41 | 0.918 (0.909–0.928) | 1.000 | 1.967 |
| learned_predict_2_miss | 1.93 | 2.08 | 0.926 (0.917–0.946) | 1.000 | 1.199 |
| learned_predict_3_range | 2.81 | 2.92 | 0.964 (0.870–0.982) | 1.011 | 1.409 |

They are predictions over at most three leaves and windows with one
exception. The table is from the runs described
[below](#shipping-profile). An earlier campaign also had `windows_0` at
0.732 and `merge_cost` at 0.970. They now measure 1.193 and 1.000, because
the binding skips the call for a field without exceptions and the Rust side
of `merge_cost` is the code that was replaced.

The next table is from that earlier campaign.

| Group | Cases | Shipping | LTO off, 16 units |
| --- | ---: | ---: | ---: |
| Complete queries | 6 | 1.001–1.137 | 0.999–1.109 |
| Index build | 3 | 1.011–1.486 | 0.990–2.167 |
| Fit, 100,000 pairs | 8 | 1.084–2.899 | 1.074–9.326 |
| Fit, short streams | 8 | 1.064–2.827 | 1.058–8.722 |
| Update | 2 | 1.021–1.307 | 1.051–1.286 |
| Planner | 3 | 1.826–1.934 | 2.067–2.829 |
| Prediction | 18 | 0.860–11.219 | 1.169–14.491 |
| Windows | 6 | 0.732–3.729 | 1.181–2.983 |
| Scalar kernels, inline | 7 | 0.970–1.210 | 0.413–1.114 |
| Scalar kernels through C | 7 | 0.302–0.674 | 0.286–0.710 |

Each cell is the lowest and highest case median of seven processes. The
[report](learned.md) has all 68 cases. They are not among the 4,150 cases
above. In the earlier campaign the load average was 158–185 on 24 cores in
the shipping runs and 201–283 in the others, so differences near one can
reflect noise. Its raw
lines are in [learned-shipping.txt](learned-shipping.txt) and
[learned-established.txt](learned-established.txt), and the times, loads
and outcomes of the 28 processes are in [learned-load.txt](learned-load.txt).

## Learned-scan arithmetic

| Operation | Rust CPU ns | Makoto CPU ns | Paired Rust / Makoto |
| --- | ---: | ---: | ---: |
| lower | 0.42 | 0.42 | 1.000 |
| lower_c | 0.42 | 0.92 | 0.450 |
| upper | 0.41 | 0.41 | 1.000 |
| upper_c | 0.41 | 0.92 | 0.449 |
| span | 0.40 | 0.40 | 1.001 |
| span_c | 0.40 | 0.93 | 0.435 |
| overlap | 0.65 | 0.59 | 1.114 |
| overlap_c | 0.66 | 0.93 | 0.706 |
| distance | 0.60 | 0.60 | 0.999 |
| distance_c | 0.61 | 2.31 | 0.285 |
| outlier | 1.17 | 3.42 | 0.377 |
| outlier_c | 1.16 | 3.08 | 0.404 |
| merge_cost | 0.62 | 0.65 | 0.946 |
| merge_cost_c | 0.62 | 0.93 | 0.667 |

The seven functions use 4,096 deterministic inputs, including zero, the
largest unsigned 32-bit value, near and distant observations, disjoint
intervals and touching endpoints. The inline minimum, maximum, span
and distance have ratios of 0.999–1.001 on this corpus.
The outlier test has a ratio of 0.377.
The [learned scan benchmark](../learned-scan/README.md) records the earlier
end-to-end comparison against a full scan and a conventional index.

## Shipping profile

The tables above, except for the learned field model and the page decoder,
were measured without LTO and with 16 codegen units. The same 4,150 cases
were also run in the workspace release profile, which has thin LTO and one
codegen unit. Six complete queries were 0.917–0.966 there. The
[diagnosis](shipping-diagnosis.md) traced most of that to the
[harness](#method-and-limitations), which has since been corrected. The new
runs time those cases on performance cores, next to Rust against itself:

| Operation | Shipping (range) | Control | LTO off, 16 units | Control | Earlier shipping |
| --- | ---: | ---: | ---: | ---: | ---: |
| range_query_dense | 1.000 (0.997–1.002) | 0.998 | 1.000 (0.990–1.005) | 0.999 | 0.965 |
| range_rows_query_dense | 1.000 (0.998–1.002) | 0.999 | 0.998 (0.995–1.001) | 1.000 | 0.966 |
| range_limit_query_dense | 1.000 (1.000–1.003) | 1.000 | 0.998 (0.997–1.001) | 0.997 | 0.965 |
| range_values_query_mixed | 1.002 (0.998–1.002) | 0.998 | 0.999 (0.995–1.001) | 1.002 | 0.964 |
| eligibility_query_mixed | **0.964** (0.939–1.028) | 1.000 | 0.985 (0.922–1.028) | 1.000 | 0.963 |
| word_query_overlap15 | 1.037 (1.013–1.105) | 1.000 | 1.080 (1.068–1.098) | 1.000 | 0.917 |
| word_lookup_overlap9 | **0.889** (0.883–0.896) | 1.002 | 0.892 (0.886–0.895) | 1.003 | 0.908 |
| word_lookup_overlap15 | **0.889** (0.881–0.894) | 1.000 | 0.890 (0.883–0.896) | 1.002 | 0.890 |
| word_lookup_pair16 | **0.890** (0.886–0.893) | 1.002 | 0.888 (0.884–0.897) | 1.000 | 0.895 |
| word_lookup_mixed15 | **0.960** (0.955–0.965) | 1.002 | 0.968 (0.963–0.971) | 1.001 | 0.978 |

- **Range queries** are at parity. The earlier 3% came from two closures
  with the same text that were compiled differently.
- **`eligibility_query_mixed`** stays below Rust. In 40 more shipping
  processes it was 0.972 on performance cores (0.929–1.082 over the
  processes) with a control of 1.001. The five other
  `eligibility_query_*` cases were 0.961–0.999 there. Both sides execute the
  same number of instructions within 0.1%. The cause is open.
- **`word_query_overlap15`** was 1.018 on performance cores and 0.905 on
  efficiency cores in the same 40 processes. The earlier 0.917 mixed both.
- **Word lookups** are slower in both profiles. The earlier 0.938–0.984
  without LTO came from 1,024 probes that repeated until the branch
  predictor knew them. The generated comparison loads the second word of an
  ID before it is needed. Loading it only on a tie gave 1.00–1.02 in the
  diagnosis.

These rows replace the earlier results of the same cases here and in the
tables above. The other cases were not run again. Of the 4,150 cases, 678
are below 0.90 in the earlier shipping runs, against 715 without LTO. 625
of them are C exports that only tests call.

Of the [learned kernels](#learned-field-model) below Rust, the C call
explains `predict_1_miss`, `predict_1_range` and most of `predict_2_point`.
Emitting `predict` as inline Rust would repair one to eight leaves and drop
to 0.35–0.89 with 12 to 20, where C is 1.28–3.15. `predict_2_miss` and
`predict_3_range` were above Rust when that was found, and their cause is
open.

The seven processes per profile ran 323 cases at a load average of 163–196
on 24 cores (shipping) and 118–178 (LTO off). Both halves of a pair ran on
performance cores in 75–76% of the pairs, on efficiency cores in 13–14% and
on both types in the rest. `summarize.py --harness [REGEX]` prints both
types of core from [harness-shipping.txt](harness-shipping.txt) and
[harness-established.txt](harness-established.txt). The times and loads are
in [harness-load.txt](harness-load.txt). `--harness-queries` prints the extra
processes of the eligibility and word queries, 40 in the
[shipping profile](harness-queries-shipping.txt) and 20
[without LTO](harness-queries-established.txt), at loads of 159–251.
`summarize.py --shipping [REGEX]` prints the earlier runs from
[shipping-profile.txt](shipping-profile.txt) and [results.txt](results.txt),
with their loads in
[shipping-profile-load.txt](shipping-profile-load.txt).

The C export of the shared-byte scan was regenerated with a newer compiler
and now compares by words. The inline form that queries use has not
changed. `offset_c_common_long` went from 1.042 to 13.905, `_mixed` from
0.982 to 4.223 and `_equal` from 0.163 to 0.379 in the shipping profile.
Inputs without a common byte lost: `_first` went from 1.418 to 0.859 and
`_empty` from 1.990 to 1.329.

## Compiler v6

2026-12-24. The same sources and the same C, built from the inline Rust of
frozen compiler v3 and of v6. The features are `makoto-seek`, `learned-scan`,
`makoto-decimal`, `makoto-exact`, `makoto-rank` and `makoto-counts`. Seven
processes of each build alternate. Ratios are Rust time over Makoto time.

| Cases | Shipping, v3 | Shipping, v6 | Makoto time | Established, v3 | Established, v6 | Makoto time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Request keys, no limit | 1.52 | 1.00 | 1.53× | 1.00 | 0.66 | 1.52× |
| Request keys, other five | 0.54–0.77 | 1.00 | 0.56–0.78× | 1.00–2.20 | 1.30–3.83 | 0.54–0.77× |
| Request plan, empty or whole | 0.97 | 0.88 | 1.00–1.01× | 0.74–0.94 | 0.74–0.94 | 1.00× |
| Request plan, other | 0.98–1.15 | 1.03–1.19 | 0.88–0.98× | 0.80–1.08 | 0.76–1.12 | 0.96–1.03× |
| Queries of the request benchmark | 1.00–1.06 | 1.00–1.06 | 0.93–1.01× | 1.00–1.08 | 1.00–1.07 | 0.99–1.04× |
| Word lookup, 9–16 bytes | 0.89–0.96 | 1.00 | 0.88–0.95× | 0.89–0.97 | 1.00–1.01 | 0.89–0.97× |
| Word classify, 9–16 bytes | 1.01–1.07 | 0.93–0.95 | 1.01–1.11× | 1.04–1.12 | 0.97–1.02 | 1.11–1.18× |
| Word query, 9–16 bytes | 0.98–1.01 | 0.95–0.96 | 1.01–1.08× | 1.03–1.11 | 0.99–1.01 | 1.09–1.14× |
| Word query, other | 0.98–1.14 | 0.98–1.16 | 1.00× | 0.99–1.14 | 0.99–1.12 | 0.98–1.06× |

The [compiler notes](../../docs/makoto-port-compiler-notes.md#compiler-v6) explain
the slower cases. The raw rows are in `compiler-v6-shipping-before.txt`,
`compiler-v6-shipping-after.txt`, `compiler-v6-established-before.txt` and
`compiler-v6-established-after.txt`, and `compiler-v6-workloads-shipping.txt` has the
word queries over many selections. `compiler-v6-load.txt` lists the binaries, the
order and the load. `compiler-v6-table.py` prints the two tables from a before
and an after file. Undo everything
with `git apply -R benchmarks/makoto-port/compiler-v6-adoption-landed.patch`.

## Method and limitations

The [shared harness](../../crates/kasumi-query/src/paired_bench.rs) checks
each pair of outputs before timing. It alternates call order, discards
four warm-up pairs and measures 30 pairs of batches per case. Then it times
Rust against itself in 15 more pairs, after four for warm-up. For two different
operations that control uses a second copy of the timing loop, so it also
shows what the placement of equal code changes. Inputs are
prepared outside the timed region. Rust's `black_box` consumes inputs and
outputs. The measurements include iteration, allocation and destruction
where applicable. No empty-loop cost is subtracted. Subnanosecond results
reflect batched throughput and can be close to the loop cost.

On macOS the harness reads the thread's CPU time, cycles and instructions
on each type of core before and after a batch. A pair counts for a type if
both halves spent 99% of their time there. The `KERNEL` lines keep their
earlier fields and gain the control and the number of pairs on each type.
The `CORE` lines give the medians for each type. On other systems
the type is unknown.

A control near one rules out load, core type and the timing loop. It does
not show how a ratio changes from one process or build to the next. Read it
together with the range over the processes. Kernels under one nanosecond
can still have controls of 0.7–1.3. In the shipping runs 301 of 321 controls
were within 0.01 of one.

The query-library results in the other raw files come from the earlier
harness. It mixed the core types, had no control and gave the two sides of a
full query separately compiled closures.

For a full query, a scoped thread-local selector in the test binary
switches one component or a group of components to Rust. Both sides now run
the same loop and closure. The fixture executes
synchronously. Both paths pay for the selector, keep the other features
enabled and reuse the same prepared collection and indexes. Setup and
index construction are excluded. Production builds omit the selector.

Tables summarize seven process runs using the median of each run's
statistic. Each ratio is a median of paired ratios. Dividing the two
time columns can give a different result, especially under load.
[The per-run data](results.txt) includes batch sizes, CPU time
and elapsed time. The shared host was heavily loaded, so use thread CPU
time to compare execution work. Elapsed time includes scheduler delays.
These query-library benchmarks exclude storage I/O, network traffic,
replication and the effects of a deployment's key distribution.

## Reproduce

Use `python3 -B benchmarks/makoto-port/summarize.py --primary` for
415 primary directory comparisons, `--primary-replay` for the focused
repeat and `--primary-long` for the [longer samples](primary.md#longer-samples).
Use `--leaf` for
170 stored leaf comparisons and `--leaf-replay` for the focused repeat.
Use `--leaf-long` for the [longer samples](leaf.md#longer-walk-samples)
of the 71 prepared walks.
Use `--stored` for
109 stored posting cases and `--stored-replay` for the focused repeat.
Use `--flag-compiler before` and `--flag-compiler after` for both sets of
360 cardinality and ordering measurements. Use `--flag-control` to compare
both interfaces in one executable.
Use `--conjunct` for
144 conjunct ordering cases and `--conjunct-replay` for the focused repeat.
Use `--card-compiler` for the paired compiler controls and
`--card-conjunct-replay` for the repeat after the compiler changes.
Use `--card` for
216 cardinality cases and `--card-replay` for the focused repeat.
Use `--estimate` for
162 range estimate cases and `--estimate-replay` for the focused repeat.
Use `--narrow-compiler` for the compiler controls and `--narrow` for
92 narrow range cases. Use `--narrow-estimate-replay` for the repeat
after the compiler change or `--narrow-replay` for the earlier repeat.
Use `--boolean` for
200 Boolean candidate cases, `--boolean-replay` for the focused repeat,
`--fresh-masks` for the same-executable controls and
`--fresh-boolean-replay` for the slot repeat from the Boolean suite.
Use `--candidate` for
130 field candidate cases, `--candidate-replay` for the focused repeat,
`--fresh-short` for the same-executable controls and
`--fresh-candidate-replay` for the previous slot repeat.
Use `--row-count` for
216 row count cases. The corresponding focused repeats use
`--row-count-replay` and `--fresh-row-replay`. Use `--fresh-blocks`
for the standalone schedule controls and `--row-count-long` for the 57
longer resident samples. Use `--scalar-range` for
124 range cases and `--fresh` for 54 fresh slot measurements. Use
`--scalar-range-replay` and `--fresh-replay` for the previous focused repeats.
Use `--probe` for 82
range intersection cases and `--probe-replay` for the focused repeat.
Use `--refill` for 72 posting page cases. The `--refill-compiler control`
and `--refill-compiler current` options select matched runs. The earlier
`--refill-replay` archive includes the original 65 cases.
Use `--coverage` for 100
grouped posting coverage cases and `--coverage-replay` for the focused repeat.
Use `--posting` for 118
grouped posting cases and `--posting-replay` for the focused repeat.
Use `--sparse` for 126
sparse range cases and `--sparse-replay` for the focused repeat.
Use `--runpage` for the 72
ordered page cases and `--runpage-replay` for the focused repeat.
Use `--ordinal` for the 80 ordinal cases and `--ordinal-replay` for
the focused repeat. Use
`--totals` for 72 string bin and checked count cases and `--totals-replay`
for their repeat. Use `--sample` for 52 sampling cases, `--sample-replay`
for their rerun and `--schedule` for the 66 posting run cases.
The [probe comparison](schedule.md) includes commands
for the control build and focused rerun. Use `--matched` for the 52
matched-ID cases and `--medium` for the 36 three-word prefix cases.
Use `--short` for the 48 short ID cases, `--equal` for 20 equal-input
cases and `--tiny` for 58 tiny ID cases. Use `--first` for ten first-byte
cases and `--eligibility` for the 48 per-key word eligibility cases.
Use `--offset` for the 92 shared
byte offset cases and `--residual` for the 70 residual lookup cases. Use `--bins` for the 40 prefix and
remaining candidate cases. Use `--histogram` for the
52 histogram cases. Use `--tally` for 56 posting tally cases,
`--intake` for 66 direct IN cases,
`--request` for 72 count request cases,
`--direction` for 56 count sort cases,
`--remaining` for 32 remaining-match cases,
`--admission` for 34 admission cases,
`--lowest` for 30 lowest-count cases, `--winner` for 36 winner cases,
`--bounds` for 44 whole-collection cases,
`--cutoff` for 30 grouped-count cutoff cases, `--cursor` for 31 forward
cursor cases, `--words` for the 47 ID comparison cases,
`--packed` for the 32 packed membership cases or `--ordered-counts`
for the 33 ordered count and ranked page cases.
To rerun these subsets with only the grouped-count
feature enabled, use the following commands from the Kasumi root. The
published measurements use the complete feature set below.

```sh
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_primary -- --ignored --nocapture --test-threads=1 \
    >target/primary-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --primary target/primary-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_leaf -- --ignored --nocapture --test-threads=1 \
    >target/leaf-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --leaf target/leaf-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_stored -- --ignored --nocapture --test-threads=1 \
    >target/stored-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --stored target/stored-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_conjunct -- --ignored --nocapture --test-threads=1 \
    >target/conjunct-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --conjunct target/conjunct-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_card -- --ignored --nocapture --test-threads=1 \
    >target/card-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --card target/card-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_estimate -- --ignored --nocapture --test-threads=1 \
    >target/estimate-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --estimate target/estimate-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_narrow -- --ignored --nocapture --test-threads=1 \
    >target/narrow-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --narrow target/narrow-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_boolean -- --ignored --nocapture --test-threads=1 \
    >target/boolean-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --boolean target/boolean-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_candidate -- --ignored --nocapture --test-threads=1 \
    >target/candidate-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --candidate target/candidate-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_row -- --ignored --nocapture --test-threads=1 \
    >target/row-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --row-count target/row-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_range -- --ignored --nocapture --test-threads=1 \
    >target/range-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --scalar-range target/range-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_fresh -- --ignored --nocapture --test-threads=1 \
    >target/fresh-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --fresh target/fresh-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_probe -- --ignored --nocapture --test-threads=1 \
    >target/probe-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --probe target/probe-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_refill -- --ignored --nocapture --test-threads=1 \
    >target/refill-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --refill target/refill-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_coverage -- --ignored --nocapture --test-threads=1 \
    >target/coverage-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --coverage target/coverage-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_posting -- --ignored --nocapture --test-threads=1 \
    >target/posting-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --posting target/posting-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_sparse -- --ignored --nocapture --test-threads=1 \
    >target/sparse-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --sparse target/sparse-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_runpage -- --ignored --nocapture --test-threads=1 \
    >target/runpage-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --runpage target/runpage-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_ordinal -- --ignored --nocapture --test-threads=1 \
    >target/ordinal-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --ordinal target/ordinal-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_totals -- --ignored --nocapture --test-threads=1 \
    >target/totals-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --totals target/totals-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_sample -- --ignored --nocapture --test-threads=1 \
    >target/sample-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --sample target/sample-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_schedule -- --ignored --nocapture --test-threads=1 \
    >target/schedule-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --schedule target/schedule-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_matched -- --ignored --nocapture --test-threads=1 \
    >target/matched-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --matched target/matched-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_medium -- --ignored --nocapture --test-threads=1 \
    >target/medium-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --medium target/medium-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_short -- --ignored --nocapture --test-threads=1 \
    >target/short-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --short target/short-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_equal -- --ignored --nocapture --test-threads=1 \
    >target/equal-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --equal target/equal-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_tiny -- --ignored --nocapture --test-threads=1 \
    >target/tiny-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --tiny target/tiny-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_first -- --ignored --nocapture --test-threads=1 \
    >target/first-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --first target/first-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_eligibility -- --ignored --nocapture --test-threads=1 \
    >target/eligibility-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --eligibility target/eligibility-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_offset -- --ignored --nocapture --test-threads=1 \
    >target/offset-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --offset target/offset-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_residual -- --ignored --nocapture --test-threads=1 \
    >target/residual-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --residual target/residual-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_bins -- --ignored --nocapture --test-threads=1 \
    >target/bins-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --bins target/bins-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_histogram -- --ignored --nocapture --test-threads=1 \
    >target/histogram-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --histogram target/histogram-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_tally -- --ignored --nocapture --test-threads=1 \
    >target/tally-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --tally target/tally-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_intake -- --ignored --nocapture --test-threads=1 \
    >target/intake-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --intake target/intake-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_request -- --ignored --nocapture --test-threads=1 \
    >target/request-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --request target/request-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_direction -- --ignored --nocapture --test-threads=1 \
    >target/direction-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --direction target/direction-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_remaining -- --ignored --nocapture --test-threads=1 \
    >target/remaining-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --remaining target/remaining-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_admission -- --ignored --nocapture --test-threads=1 \
    >target/admission-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --admission target/admission-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_lowest -- --ignored --nocapture --test-threads=1 \
    >target/lowest-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --lowest target/lowest-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_winner -- --ignored --nocapture --test-threads=1 \
    >target/winner-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --winner target/winner-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_bounds -- --ignored --nocapture --test-threads=1 \
    >target/bounds-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --bounds target/bounds-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_cutoff -- --ignored --nocapture --test-threads=1 \
    >target/cutoff-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --cutoff target/cutoff-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_cursor -- --ignored --nocapture --test-threads=1 \
    >target/cursor-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --cursor target/cursor-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_word -- --ignored --nocapture --test-threads=1 \
    >target/words-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --words target/words-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    bench_makoto_packed -- --ignored --nocapture --test-threads=1 \
    >target/packed-only.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --packed target/packed-only.log
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib \
    -- --ignored --nocapture --test-threads=1 bench_makoto_ordered bench_makoto_heap_pages \
    >target/ordered-counts.log 2>&1 || exit 1
python3 -B benchmarks/makoto-port/summarize.py --ordered-counts target/ordered-counts.log
```

Run from the Kasumi root with a 64-bit C11 toolchain. These runs used
an Apple M2 Ultra, macOS 27.3, Rust 1.97.1 and Apple Clang 21.0.0. Both
implementations ran in the same release test binary built from the same
work tree on top of `157bed2a1274`.

```sh
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
mkdir -p target
for run in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts \
        --lib bench_makoto -- --ignored --nocapture --test-threads=1 \
        >"target/paired-$run.log" 2>&1 || exit 1
done
python3 -B benchmarks/makoto-port/summarize.py target/paired-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --clock wall target/paired-[1-7].log
```

The [ordered page decoder](#ordered-page-decoder) has its own commands. The
first prints the saved tables. `--pages` also accepts `plain-established`
and, for the first version, `release`, `no-lto`, `inlined-reader` and
`plain-candidate`. `--clock wall` works with each. The second measures one
process, and seven were saved for the release profile. The third builds the
hand edits and prints one run of [pages-plain-variants.txt](pages-plain-variants.txt).

```sh
python3 -B benchmarks/makoto-port/summarize.py --pages plain-shipping
cargo test --release --locked --offline -p kasumi-store --features makoto-pages --lib -- \
    --ignored --nocapture --test-threads 1 makoto_bench
python3 -B benchmarks/makoto-port/pages-variants.py "$(rustup which rustc)" /tmp/pages-variants
```

The [learned field model](#learned-field-model) is saved for both profiles.
`--learned` checks the 28 processes against the load log and prints the
tables of the [report](learned.md). `--learned shipping` and
`--learned established` add the times of one profile. The report has the
commands for new runs.

```sh
python3 -B benchmarks/makoto-port/summarize.py --learned
```

The [KV directory pages](#kv-directory-pages) have three saved profiles.
`--kv-directory` prints the tables of the [report](kv-directory.md), and
`--kv-directory shipping`, `established` or `trial` every case of one profile.
`first`, `second` and `second-established` show the earlier campaigns.

```sh
python3 -B benchmarks/makoto-port/summarize.py --kv-directory
```

The [counted pages](#counted-pages) have five saved profiles. `--topk` prints the
tables of the [report](topk.md), and `--topk shipping`, `plain`, `established`,
`packed` or `std` every case of one profile.

```sh
python3 -B benchmarks/makoto-port/summarize.py --topk
```

The [filter programs](#filter-programs) have five saved profiles. `--predicate` prints the
tables of the [report](predicate-program.md), and `--predicate shipping`, `established`, `plain`,
`improved` or `loop` every case of one profile.

```sh
python3 -B benchmarks/makoto-port/summarize.py --predicate
```

The [joint count table](#joint-count-table) has two saved profiles. `--joint` prints the
tables of the [report](joint-table.md), and `--joint shipping` or `established`
every case of one profile.

```sh
python3 -B benchmarks/makoto-port/summarize.py --joint
```

The [row blocks](#row-blocks-of-frozen-runs) have five saved profiles. `--frozen-blocks`
prints the tables of the [report](frozen-blocks.md), `--frozen-blocks shipping`,
`established`, `safe`, `search` or `moves` every case of one profile, `repeat` the
repeated release runs, `shipping-off` or `established-off` the Rust times without the
feature, and `store` the complete stores.

```sh
python3 -B benchmarks/makoto-port/summarize.py --frozen-blocks
```

The database table comes from the `time -l` output in
[pages-database.txt](pages-database.txt). No script produces it.

Omit log paths to summarize the saved runs. Use `--before-primary` for the
3,735 cases before the primary directory, `--before-leaf` for the
3,565 cases before stored leaf validation, `--before-stored` for the
3,456 cases before stored candidates, `--before-conjunct` for the
3,312 cases before conjunct ordering, `--before-card` for the
3,096 cases before cardinality decisions, `--before-estimate` for the
2,934 cases before range estimation, `--before-narrow` for the
2,842 cases before narrow subsets, `--before-boolean` for the
2,642 cases before Boolean candidates, `--before-candidate` for the
2,512 cases before field candidates, `--before-row` for the
2,296 cases before batched counts, `--before-scalar-range` for the
2,118 cases before scalar range accounting, `--before-probe` for the
2,029 cases before range intersections, `--before-refill` for the
1,964 cases before posting page refills, `--before-coverage` for the
1,864 cases before grouped posting coverage, `--before-posting` for the
1,746 cases before grouped posting eligibility, `--before-sparse` for the
1,620 cases before sparse range eligibility, `--before-runpage` for the
1,548 cases before ordered ID pages, `--before-ordinal` for the
1,468 cases before deferred string ordinals, `--before-totals` for the
1,396 cases before string bin and count updates, `--before-sample` for the
1,344 cases before sampling, `--before-schedule` for the
1,278 cases before posting run scheduling, `--before-matched` for the
1,190 cases before matched counts and three-word scans, `--before-short` for the
1,122 cases before short-key checks and matching ranges, `--before-tiny` for the
1,054 cases before tiny IDs and the first-byte checks, `--before-eligibility`
for the 1,006 cases before per-key word checks, `--before-offset` for
the 914 cases before shared byte offsets, `--before-residual` for the
844 cases before residual lookup, `--before-bins` for
the 804 cases before the classifier bin updates and carry results,
`--before-histogram` for
the 748 cases before histogram updates and checked posting slots,
`--before-tally` for
the 696 cases before posting accounting and array rejection changes,
`--before-intake` for
the 630 cases before direct IN classification,
`--before-request` for
the 558 cases before count request and posting eligibility,
`--before-direction` for
the 502 cases before sort eligibility and tie direction,
`--before-remaining` for
the 470 cases before checked subtraction and exhaustion,
`--before-admission` for
the 436 cases before heap admission and native predicates,
`--before-lowest` for
the 402 cases before active counters and lowest-count heap decisions,
`--before-winner` for
the 370 cases before winner counting, `--before-bounds` for
the 326 cases before whole-collection bounds, `--before-cutoff` for
the 293 cases before grouped-count cutoffs, `--before-cursor` for
the 260 cases before cursor decisions and pair selection, `--before-words` for the
218 cases before classifier word comparisons, `--before-packed` for
the 186 cases before packed membership, `--before-runs` for the 153
cases before ordered counts, `--before-scaling` for the 124 cases before
checked scaling, `--before-ordering` for the 112 cases before
the ordering changes, `--before-aggregation` for the first inline
aggregate implementation, `--before-inline` for
the earlier C-only library and `--baseline` for the original scalar
byte loop. See the [tuple](../../crates/kasumi-query/src/ordered_tuple/bench.rs),
[decimal](../../crates/kasumi-query/src/scalar/bench.rs) and
[arithmetic](../../crates/kasumi-query/src/learned/bench.rs) benchmarks and
the [porting plan](../../docs/makoto-port.md) for implementation details.
