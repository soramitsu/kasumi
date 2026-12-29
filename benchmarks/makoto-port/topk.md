# Best counts and ranked groups

In the release profile, `makoto-topk` selects the first groups of a collection
**1.13–1.19×** as fast as the current Rust code and orders counted groups
**2.78×** as fast, geometric means over 100 and 120 cases. Complete queries
gain **1.11×**. Two of 268 cases are below one. The lowest has 0.92×.

**The gain comes from packing a count and its position into one word, not from
Makoto.** Rust that does the same matches the port on pages and queries and
orders groups 10% faster. With the sort of the standard library it orders them
2.5 times as fast as the port. [The comparison](#a-faster-rust-side) matters
for the decision to turn the feature on.

Ratios divide Rust thread CPU time by Makoto thread CPU time. **Above one
favors Makoto.** Each figure is the median of seven process runs.

## What moved to Makoto

`makoto-topk` changes grouped counts that are sorted by the number of
documents, such as the ten largest groups of a collection. Two [Makoto
functions](../../crates/kasumi-query/makoto/topk/README.md) take over whole
loops.

- **`offer`** selects the best groups when the query has no filter, so that
  every value counts by the length of its posting. Rust walks the dictionary
  and calls it once for up to 32 counts. It replaces `whole_lowest` and
  `top_counts` for such queries.
- **`drain`** sorts groups that are already counted, or selects the first ones.
  One call makes about 1,024 comparisons. It replaces `smallest` and `sort` in
  `rank_groups` when the first sort key is a count and the group keys follow in
  map order, up or down.

Both work on 64-bit words that hold a count and the position of the group. The
Rust code compares tuples with a pointer in the first case and calls a
comparator over all sort keys in the second. Filtered counts still intersect
postings in Rust and use only `drain`.

Results, their order, errors, cancellation and memory accounting are the same
as before. [The plan](../../docs/makoto-port.md) describes how that is proved
and tested.

## Release profile

| Work | Cases | Shipping, geometric mean (lowest–highest) | Library check | LTO off, 16 units | Packed Rust | Standard library |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Page of the greatest counts | 50 | 1.193 (1.021–1.537) | 1.174 (1.047–1.495) | 1.157 (1.028–1.484) | 1.011 (0.817–1.078) | 1.013 (0.811–1.084) |
| Page of the smallest counts | 50 | 1.127 (0.921–1.457) | 1.109 (0.950–1.449) | 1.110 (0.996–1.435) | 1.013 (0.819–1.158) | 1.012 (0.817–1.158) |
| Order of counted groups | 120 | 2.782 (1.421–4.754) | 2.615 (1.356–4.428) | 2.835 (1.583–4.827) | 0.903 (0.820–0.980) | 0.405 (0.216–0.721) |
| The same with its vectors | 24 | 1.259 (1.085–1.944) | 1.244 (1.079–1.856) | 1.220 (1.063–1.762) | 0.988 (0.975–0.995) | 0.906 (0.738–0.970) |
| Complete queries | 24 | 1.109 (0.994–1.336) | 1.093 (0.986–1.301) | 1.081 (0.997–1.197) | 1.015 (0.971–1.135) | 1.001 (0.947–1.135) |
| All | 268 | 1.722 (0.921–4.754) | 1.661 (0.950–4.428) | 1.712 (0.996–4.827) | 0.960 (0.817–1.158) | 0.665 (0.216–1.158) |

- **Shipping** is the workspace release profile, with thin LTO and one codegen
  unit.
- **Library check** is the same profile without a bias. In test builds, which
  the harness uses, `QueryCancellation::check` reads a second flag. The Rust
  code checks before every entry and comparison and the port once for a batch,
  so that read favors Makoto. The copy for this column has the check that
  ships.
- **Packed Rust** and **Standard library** are [faster Rust
  sides](#a-faster-rust-side).

The spread of the controls, which time Rust against itself, and the machine
load were:

- shipping: 2 of 268 cases below 1; control medians 0.988–1.027, single
  processes 0.695–1.570; pairs on P, E and both 64%, 3%, 33%; load 58–149
- plain: 3 of 268 cases below 1; control medians 0.955–1.028, single processes
  0.719–1.693; pairs on P, E and both 62%, 3%, 35%; load 56–148
- established: 3 of 268 cases below 1; control medians 0.954–1.029, single
  processes 0.633–1.447; pairs on P, E and both 63%, 4%, 33%; load 58–215
- packed: 204 of 268 cases below 1; control medians 0.974–1.038, single
  processes 0.728–1.389; pairs on P, E and both 64%, 6%, 30%; load 54–142
- std: 200 of 268 cases below 1; control medians 0.989–1.031, single processes
  0.788–1.346; pairs on P, E and both 67%, 6%, 27%; load 57–157

Three cases are below one in some profile of the first three columns.

- **`page_low_falling_1000_10`** has 0.92, 0.95 and 1.00, and its controls stay
  within 0.994–1.003 in the release profile. It selects the ten smallest counts
  while the counts fall in key order, so the page changes all the time. On P
  cores the port executes 2% more instructions than Rust. Its walk learns the
  new cutoff only after a batch. In a simulation of such an input it offers 622
  counts for 232 that enter the page. That this explains the loss is inferred
  from these two numbers. Batches of 32 are what makes the call cheap for all
  other shapes.
- **`query_filtered_high_1000` and `query_filtered_high_5000`** have 0.99–1.00,
  within the spread of their controls. Rust counts the filtered postings in
  both, and that takes nearly all of the time.

### Pages of a whole collection

A case has 100, 1,000 or 10,000 groups and returns the first 1 to 1,000 of
them. The shapes describe the counts that a walk in key order meets: no
pattern, a few large groups, only two different counts, or a trend up or down.
Each shape has several inputs from a fixed seed. The time includes the response
vectors and the memory accounting, but not the rest of the query. These and the
tables below use the library check.

| `topk_page_high_` | `100_1` | `100_10` | `100_50` | `1000_1` | `1000_10` | `1000_100` | `10000_1` | `10000_10` | `10000_100` | `10000_1000` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `random` | 1.193 | 1.174 | 1.073 | 1.270 | 1.226 | 1.159 | 1.111 | 1.258 | 1.219 | 1.156 |
| `skewed` | 1.178 | 1.201 | 1.070 | 1.299 | 1.242 | 1.149 | 1.336 | 1.320 | 1.248 | 1.152 |
| `ties` | 1.090 | 1.163 | 1.059 | 1.071 | 1.140 | 1.076 | 1.061 | 1.138 | 1.229 | 1.073 |
| `rising` | 1.305 | 1.297 | 1.088 | 1.262 | 1.047 | 1.465 | 1.303 | 1.140 | 1.343 | 1.495 |
| `falling` | 1.054 | 1.152 | 1.051 | 1.050 | 1.199 | 1.060 | 1.047 | 1.129 | 1.217 | 1.083 |

| `topk_page_low_` | `100_1` | `100_10` | `100_50` | `1000_1` | `1000_10` | `1000_100` | `10000_1` | `10000_10` | `10000_100` | `10000_1000` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `random` | 1.118 | 1.043 | 1.024 | 1.195 | 1.063 | 1.095 | 1.188 | 1.093 | 1.170 | 1.118 |
| `skewed` | 1.143 | 1.040 | 1.029 | 1.158 | 1.114 | 1.042 | 1.192 | 1.187 | 1.130 | 1.063 |
| `ties` | 1.141 | 1.040 | 1.023 | 1.103 | 1.156 | 1.036 | 1.065 | 1.150 | 1.128 | 1.049 |
| `rising` | 1.074 | 1.007 | 1.010 | 1.077 | 1.150 | 1.018 | 1.082 | 1.148 | 1.044 | 1.077 |
| `falling` | 1.201 | 1.124 | 1.035 | 1.115 | 0.950 | 1.412 | 1.182 | 1.063 | 1.289 | 1.449 |

Column names give the number of groups and the page size. The first ten of
1,000 random counts take 7.9 µs in Rust and 6.4 µs with the port. Large pages
gain less, since copying a key for each group of the page costs the same on
both sides.

### Order of counted groups

`topk_order` times the selection alone, `topk_groups` the whole of
`rank_groups` with a copy of the input map, whose cost is the same on both
sides.

| `topk_order_` | `10_all` | `10_3` | `100_all` | `100_1` | `100_10` | `1000_all` | `1000_1` | `1000_10` | `1000_100` | `10000_all` | `10000_10` | `10000_1000` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `high_random` | 1.507 | 1.593 | 2.779 | 2.359 | 2.377 | 3.020 | 3.020 | 3.077 | 3.106 | 3.292 | 3.151 | 3.289 |
| `low_random` | 1.855 | 1.814 | 2.792 | 2.509 | 2.507 | 2.858 | 2.660 | 2.655 | 2.813 | 3.683 | 2.858 | 3.339 |
| `high_skewed` | 1.531 | 1.599 | 2.394 | 2.273 | 2.374 | 2.657 | 3.161 | 3.068 | 3.337 | 2.814 | 3.189 | 3.574 |
| `low_skewed` | 1.621 | 1.797 | 2.287 | 2.568 | 2.423 | 2.349 | 2.790 | 2.719 | 2.555 | 2.910 | 2.828 | 2.736 |
| `high_ties` | 1.547 | 1.736 | 1.931 | 2.473 | 2.379 | 1.993 | 2.925 | 2.915 | 2.646 | 2.270 | 2.992 | 2.775 |
| `low_ties` | 1.590 | 1.735 | 1.938 | 2.563 | 2.461 | 1.954 | 2.781 | 2.740 | 2.517 | 2.138 | 2.912 | 2.697 |
| `high_rising` | 1.547 | 1.415 | 2.699 | 2.392 | 2.223 | 3.290 | 3.175 | 3.108 | 2.923 | 3.253 | 3.500 | 3.161 |
| `low_rising` | 1.712 | 2.029 | 2.606 | 2.940 | 2.791 | 3.145 | 3.786 | 3.707 | 3.536 | 3.320 | 4.127 | 4.193 |
| `high_falling` | 1.356 | 1.766 | 2.197 | 2.909 | 2.611 | 3.044 | 4.004 | 3.947 | 3.729 | 2.838 | 4.428 | 4.120 |
| `low_falling` | 1.810 | 1.751 | 2.945 | 2.476 | 2.507 | 3.475 | 2.856 | 2.858 | 2.901 | 3.664 | 3.182 | 3.233 |

| `topk_groups_` | `10_all` | `10_3` | `100_all` | `100_1` | `100_10` | `1000_all` | `1000_1` | `1000_10` | `1000_100` | `10000_all` | `10000_10` | `10000_1000` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `high_random` | 1.091 | 1.079 | 1.426 | 1.092 | 1.124 | 1.619 | 1.146 | 1.150 | 1.222 | 1.829 | 1.163 | 1.285 |
| `low_random` | 1.127 | 1.093 | 1.355 | 1.088 | 1.131 | 1.541 | 1.114 | 1.120 | 1.182 | 1.856 | 1.148 | 1.299 |

### Complete queries

The queries run over collections in memory with 40, 1,000 and 5,000 groups.
`filtered` queries select three tenths of the documents, count their groups in
Rust and use only `drain`.

| `topk_query_` | `40` | `1000` | `5000` |
| --- | ---: | ---: | ---: |
| `high` | 1.058 | 1.132 | 1.257 |
| `low` | 1.019 | 1.054 | 1.122 |
| `highest` | 1.038 | 1.205 | 1.301 |
| `lowest` | 1.032 | 1.115 | 1.161 |
| `page` | 1.042 | 1.200 | 1.189 |
| `all` | 1.042 | 1.116 | 1.123 |
| `filtered_high` | 1.007 | 0.999 | 0.986 |
| `filtered_all` | 1.032 | 1.055 | 1.033 |

## A faster Rust side

The Rust code of today compares tuples and sort keys. A careful Rust author
could pack them as the port does. [topk-trial.py](topk-trial.py) makes two such
versions in a copy of the tree. Both select a page with `BinaryHeap` over the
packed word and a pointer, keep the cutoff in a local variable and check for
cancellation once for 128 entries.

- **Packed Rust** orders groups with the heapsort of the port and its budget of
  1,024 comparisons. The port has 0.90× of its speed, 0.82–0.98, with as many
  instructions.
- **Standard library** uses `sort_unstable` and `select_nth_unstable_by` on the
  words. The port has 0.41×, 0.22–0.72. Ordering 1,000 groups takes 115 µs
  today, 39 µs with the port and 8 µs with this sort. It cannot be interrupted:
  a cancelled query waits for the end of the sort, 128 µs for 10,000 groups.

`rank_groups` as a whole narrows this to 0.99 and 0.91, and complete queries to
1.02 and 1.00. Pages and queries are thus equal within a few percent, and the
lowest page has 0.82. What the port adds over such Rust code is the proof, not
speed. Neither version is in the tree and neither has been tested beyond the
comparison of results before each timing.

## Without cross-unit inlining

With LTO off and 16 codegen units, the profile of the older reports, pages have
1.16 and 1.11, orders 2.83, `rank_groups` 1.22 and queries 1.08. In this
package the two profiles differ little, because one call does the work of a
whole batch. The column in the first table has the ranges.

## Sorting documents by encoded keys

The second step of the milestone was to sort documents by keys in one byte
buffer. It is not implemented, because two measurements speak against it.

- **Share.** `cancellation::sort` takes 10–25% of a complete sorted query over
  100 to 5,000 documents in memory, with string keys, number keys or both.
  Reading the keys and the rows takes the rest. Even a sort that took no time
  would give at most 1.33×.
- **Gain.** A prototype in C sorts a permutation over a byte buffer with
  `memcmp`. Against a copy of the Rust sort and with the time to encode the
  keys it measured the following.

| Documents | Random 8-byte keys | 30-byte keys with a shared prefix | Ten documents a key |
| --- | ---: | ---: | ---: |
| 100 | 0.98 | 0.37 | 0.87 |
| 1,000 | 1.02 | 0.77 | 1.03 |
| 5,000 | 1.34 | 0.96 | 1.34 |
| 50,000 | 3.09 | 0.94 | 1.59 |

With the first eight bytes of each key in a word of their own, the first column
becomes 1.49, 1.67, 2.21 and 7.29 and the second 0.38, 0.73, 0.88 and 1.87.
With a share of 25%, a complete query over 5,000 documents would thus measure
at most 1.07×, or 1.16× with the extra words, and queries whose keys share a
prefix would lose. The sort of Rust loses most with 50,000 rows, where it moves
rows of 48 bytes through the cache. Sorting positions instead of rows would
help there in either language.

[topk-document-sort.txt](topk-document-sort.txt) has both results. They are
single diagnostic runs and three runs of the
[prototype](topk-document-sort.rs), at loads of 140–260.

## Method

- **Pairs.** Release builds, four warm-up pairs and thirty measured pairs in
  alternating order, 15 control pairs of Rust against itself, seven processes
  for each column. A figure is the median of the seven medians of paired ratios
  of thread CPU time.
- **Order of the halves.** The benchmark of milestone 55 was biased because the
  second half of a pair found its inputs in the cache. This harness is not. The
  second half of the control pairs takes 0.996–1.000 of the time of the first,
  median of each group, also in the cache-limited `learned_query_miss`, and an
  untimed batch before each pair changes nothing. This was measured before the
  campaign, with an earlier build.
- **Inputs.** Each case cycles through several count vectors from a fixed seed.
  Before the timing both sides must give the same result for each.
- **Load.** Five processes ran at once, one of each column, together with
  unrelated work.
- **Source.** All executables come from one frozen copy. Afterwards only tests
  changed. An earlier campaign was stopped and is not used: its binding cleared
  the buffers on the stack for every page, which cost 12 ns of about 230 ns and
  put the pages with one group at 0.95–1.01.

## Reproduce

```sh
cargo test --release --locked --offline -p kasumi-query --features makoto-topk --lib \
  -- --ignored --nocapture --test-threads=1 bench_makoto_topk
python3 -B benchmarks/makoto-port/summarize.py --topk
python3 -B benchmarks/makoto-port/summarize.py --topk shipping
```

The first form of `summarize.py` prints the tables above, the second every case
of one profile with times, ranges and controls. For the other profile set
`CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`.
[topk-trial.py](topk-trial.py) turns a copy of the tree into the trials.
[topk-sort-share.py](topk-sort-share.py) adds the measurement of the document
sort to that copy. The raw files are the [release](topk-shipping.txt), [library
check](topk-plain.txt), [other profile](topk-established.txt),
[packed](topk-packed.txt) and [standard library](topk-std.txt) runs. The [load
log](topk-load.txt) has the times, exit codes and load averages of all
processes and the SHA-256 of the executables.

Measured on 24 December 2026 on an Apple M2 Ultra with 24 cores, Rust 1.97.1
and Apple clang 21.0.0.

## Independent check, 2026-12-24

Added by the coordinator from
[topk-independent-OWN-RESULTS.md](../../docs/makoto-port-source-checks/topk-independent-OWN-RESULTS.md),
whose author reran this harness and wrote another. Raw files are in
`docs/makoto-port-source-checks/topk-independent-raw/`.

| Shipping profile, geometric mean | This report | Rerun of this harness (load 75–94) |
| --- | ---: | ---: |
| Page of the greatest counts | 1.193 | 1.195 |
| Page of the smallest counts | 1.127 | 1.128 |
| Order of counted groups | 2.782 | 2.803 |
| The same with its vectors | 1.259 | 1.256 |
| Complete queries | 1.109 | 1.109 |
| Lowest case | 0.921 | 0.951 |

The checker's own harness has 519 cases (load 76–140, controls 0.930–1.029,
mean 0.995):

| Group | Cases | Below 1 | Range | Mean up to 200, to 1,000, above 1,000 groups |
| --- | ---: | ---: | ---: | ---: |
| Pages | 256 | 9 | 0.942–1.365 | 1.087, 1.114, 1.127 |
| Orders, one aggregate | 196 | 28 | 0.957–2.717 | 1.147, 1.500, 1.682 |
| Orders, two aggregates | 28 | 4 | 0.965–2.273 | 1.137, 1.513, 1.723 |
| Complete queries | 39 | 4 | 0.985–1.183 | 1.024, 1.084, 1.079 |

What this report does not show:

- Orders of two groups lose 1–10 ns on about 190 ns (32 cases at 0.90–0.99).
  This report has no order below 10 groups.
- Pages of limit 1 where every entry is a new best measure 0.942 and 0.948,
  with 27–31% more instructions.
- The 1.72 over all cases mostly reflects the 120 cases that time the sort
  alone. Inside `rank_groups` the same sort gives 1.09–1.87.
- "The same as before" for cancellation holds for the outcome. The number of
  flag reads and the delay differ, and the packing loop in `topk::rank` reads
  the flag only after all words are built (0.63 ms at 2^20 groups).
- Against Rust with packed integers that still checks at every comparison the
  port is at 0.994 over all cases, so packing alone takes the whole gain.
