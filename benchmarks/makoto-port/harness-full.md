# The whole kasumi-query suite in the corrected harness

Run by the coordinator on 24 December 2026, 08:01–09:21 JST, without an
agent. It repeats every `bench_makoto` test of kasumi-query (150 tests,
4,204 cases) with the harness that [harness-landed.patch](harness-landed.patch)
introduced, which had been run on 323 cases only.

- **Source.** A frozen copy of the live tree taken at 08:01, after milestones
  55 and 56 and the second source-check hardening had landed. Its hash, the
  hashes of the two executables, the times, exit states and load averages are
  in [harness-full-load.txt](harness-full-load.txt). The generated C and
  inline Rust are the checked-in files of compiler `v3`.
- **Features.** `makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts`,
  as in the 323-case run. `makoto-topk` is not included.
- **Method.** Release test executables, seven processes per profile, two at a
  time, each with four warm-up and thirty measured pairs in alternating order,
  paired thread CPU time, Rust time divided by Makoto time. Load averages were
  130–238. All fourteen processes ended with 150 tests passed.
- **Ratio of a case.** The median over processes of the ratio on P cores,
  taken from the processes with at least eight P-core pairs when at least
  three processes have that many, and otherwise the median of the ratio
  over all pairs (68 cases in the shipping profile, 56 in the other).
- **Raw files.** [harness-full-shipping.txt](harness-full-shipping.txt),
  [harness-full-established.txt](harness-full-established.txt), and
  [harness-full-families.txt](harness-full-families.txt), which names the test
  of each case. `python3 harness-full-analyze.py shipping` and `established`
  print everything below. `summarize.py`'s `harness(pattern, "harness-full")`
  reads the same files case by case.

A case with `c` as a part of its name times the C export of a function that
the same test also times through its inline Rust form under the name without
`c`. The tables keep the two apart.

## Shipping profile (thin LTO, one codegen unit)

| Cases | Count | Geometric mean | Median | Range | Below 0.95 | 0.95–0.98 | 0.98–1.02 | 1.02–1.05 | Above 1.05 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| All | 4204 | 0.919 | 1.000 | 0.258–13.948 | 760 | 53 | 2974 | 82 | 335 |
| Through the C export (`c` in the name) | 734 | 0.525 | 0.457 | 0.258–13.948 | 689 | 8 | 8 | 5 | 24 |
| All others | 3470 | 1.034 | 1.000 | 0.537–10.720 | 71 | 45 | 2966 | 77 | 311 |
| Others: single functions (kernels, decisions, steps) | 826 | 1.045 | 1.000 | 0.537–10.720 | 29 | 16 | 672 | 8 | 101 |
| Others: walks, plans, pages, queries and named families | 2644 | 1.030 | 1.000 | 0.621–8.211 | 42 | 29 | 2294 | 69 | 210 |

Controls (Rust against Rust) have a geometric mean of 0.997. In 339 cases the
control is outside 0.98–1.02, so a single case near 1 says little.

## Established profile (LTO off, 16 codegen units)

| Cases | Count | Geometric mean | Median | Range | Below 0.95 | 0.95–0.98 | 0.98–1.02 | 1.02–1.05 | Above 1.05 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| All | 4204 | 0.922 | 1.000 | 0.230–14.506 | 796 | 62 | 2934 | 80 | 332 |
| Through the C export (`c` in the name) | 734 | 0.520 | 0.457 | 0.230–14.221 | 695 | 7 | 10 | 5 | 17 |
| All others | 3470 | 1.041 | 1.000 | 0.402–14.506 | 101 | 55 | 2924 | 75 | 315 |
| Others: single functions (kernels, decisions, steps) | 826 | 1.064 | 1.000 | 0.639–14.506 | 48 | 33 | 601 | 14 | 130 |
| Others: walks, plans, pages, queries and named families | 2644 | 1.034 | 1.000 | 0.402–9.167 | 53 | 22 | 2323 | 61 | 185 |

Controls have a geometric mean of 0.999, with 303 cases outside 0.98–1.02.

## Larger units, outside the C export

Tests grouped by the end of their name. Geometric mean, range, and the
number of cases below 0.98 and above 1.02.

| Tests ending in | Cases | Shipping | Below, above | Established | Below, above |
| --- | ---: | ---: | ---: | ---: | ---: |
| `queries` | 954 | 1.006 (0.886–2.437) | 11, 42 | 1.008 (0.890–2.694) | 8, 50 |
| `walk`, `walks` | 1,032 | 1.004 (0.990–1.460) | 0, 69 | 1.002 (0.990–1.304) | 0, 37 |
| `plans` | 189 | 1.015 (0.896–1.149) | 12, 41 | 0.998 (0.743–1.199) | 29, 30 |
| `pages` | 69 | 0.993 (0.941–1.021) | 9, 1 | 0.999 (0.984–1.013) | 0, 0 |

## The two profiles disagree on single functions

P-core medians of ten of the lowest shipping cases that do not go through the
C export. Instructions are per operation, Makoto / Rust.

| Case | Shipping ratio | Instructions | Established ratio | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `request_keys_short` | 0.537 | 18.2 / 15.2 | 1.000 | 18.2 / 20.2 |
| `request_keys_value` | 0.569 | 24.2 / 19.2 | 2.196 | 24.2 / 50.2 |
| `first_unequal` | 0.621 | 30.4 / 18.4 | 2.216 | 30.4 / 63.4 |
| `winner_mixed` | 0.658 | 19.1 / 15.1 | 0.688 | 19.1 / 15.1 |
| `fresh_old_32_first` | 0.659 | 136.2 / 86.2 | 0.659 | 136.2 / 86.2 |
| `winner_hit` | 0.670 | 19.1 / 15.1 | 0.674 | 19.1 / 15.1 |
| `field_fixed` | 0.737 | 1,057.8 / 806.8 | 0.796 | 1,170.8 / 950.8 |
| `exact_group_mixed_sum` | 0.771 | 4,062.6 / 6,424.6 | 1.197 | 4,015.6 / 5,737.6 |
| `learned_windows_1` | 0.778 | 107.1 / 91.1 | 1.200 | 107.1 / 145.1 |
| `inclusive` | 0.838 | 12.0 / 11.0 | 0.837 | 12.0 / 11.0 |

In `request_keys_*`, `first_unequal` and `learned_windows_1` the Makoto side
executes the same instructions in both profiles and the Rust side executes
fewer with link-time optimization. `exact_group_mixed_sum` is different: the
port executes fewer instructions than the Rust in both profiles and takes
423 ns against 277 ns in the shipping profile. Its cause is not known.

## Shipping profile by test

| Test | Cases | Geometric mean | Lowest | Highest | Below 0.98 | Above 1.02 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `runpage_steps` | 24 | 0.619 | 0.322 | 1.000 | 12 | 0 |
| `remaining_kernels` | 16 | 0.646 | 0.402 | 1.002 | 9 | 0 |
| `boolean_decisions` | 84 | 0.662 | 0.323 | 1.002 | 42 | 0 |
| `probe_decisions` | 28 | 0.665 | 0.430 | 1.002 | 14 | 0 |
| `card_decisions` | 118 | 0.667 | 0.429 | 1.002 | 59 | 0 |
| `stored_decisions` | 38 | 0.670 | 0.429 | 1.001 | 19 | 0 |
| `lowest_kernels` | 14 | 0.674 | 0.429 | 1.000 | 7 | 0 |
| `range_decisions` | 56 | 0.675 | 0.429 | 1.072 | 30 | 5 |
| `sparse_decisions` | 48 | 0.683 | 0.430 | 1.001 | 24 | 0 |
| `sample_steps` | 24 | 0.687 | 0.456 | 1.002 | 12 | 0 |
| `intake_kernels` | 26 | 0.687 | 0.370 | 1.001 | 13 | 0 |
| `narrow_decisions` | 36 | 0.690 | 0.430 | 1.001 | 18 | 0 |
| `coverage_decisions` | 42 | 0.691 | 0.430 | 1.000 | 21 | 0 |
| `candidate_decisions` | 56 | 0.692 | 0.323 | 1.002 | 28 | 0 |
| `winner_kernels` | 12 | 0.693 | 0.489 | 1.003 | 8 | 0 |
| `conjunct_decisions` | 46 | 0.702 | 0.352 | 1.043 | 25 | 1 |
| `ordinal_kernels` | 30 | 0.704 | 0.429 | 1.001 | 13 | 0 |
| `schedule_steps` | 24 | 0.711 | 0.446 | 1.027 | 12 | 1 |
| `eligibility_kernels` | 18 | 0.717 | 0.429 | 1.003 | 9 | 0 |
| `arithmetic` | 14 | 0.722 | 0.258 | 1.389 | 7 | 2 |
| `row_decisions` | 102 | 0.722 | 0.322 | 1.510 | 44 | 13 |
| `estimate_decisions` | 72 | 0.731 | 0.429 | 1.021 | 35 | 1 |
| `refill_decisions` | 31 | 0.732 | 0.447 | 1.001 | 18 | 0 |
| `posting_decisions` | 42 | 0.735 | 0.444 | 1.007 | 27 | 0 |
| `request_kernels` | 36 | 0.749 | 0.430 | 1.521 | 20 | 1 |
| `matched_steps` | 12 | 0.764 | 0.446 | 1.000 | 4 | 0 |
| `short_kernels` | 18 | 0.767 | 0.435 | 1.003 | 6 | 0 |
| `tiny_kernels` | 28 | 0.767 | 0.429 | 1.082 | 14 | 2 |
| `packed_kernels` | 16 | 0.770 | 0.441 | 1.430 | 9 | 1 |
| `histogram_kernels` | 24 | 0.772 | 0.442 | 1.008 | 9 | 0 |
| `cursor_kernels` | 8 | 0.777 | 0.457 | 1.268 | 4 | 2 |
| `leaf_decisions` | 56 | 0.783 | 0.430 | 1.397 | 23 | 9 |
| `tally_kernels` | 28 | 0.787 | 0.430 | 1.543 | 10 | 4 |
| `cutoff_kernels` | 6 | 0.805 | 0.555 | 1.067 | 3 | 1 |
| `cost` | 30 | 0.827 | 0.381 | 1.370 | 15 | 4 |
| `ordered_counts` | 18 | 0.837 | 0.452 | 1.212 | 8 | 2 |
| `direction_kernels` | 24 | 0.853 | 0.286 | 1.798 | 9 | 6 |
| `rank` | 6 | 0.863 | 0.547 | 1.001 | 2 | 0 |
| `word_kernels` | 12 | 0.867 | 0.452 | 1.150 | 6 | 4 |
| `admission_kernels` | 18 | 0.877 | 0.615 | 1.441 | 8 | 5 |
| `fresh_slots` | 54 | 0.892 | 0.659 | 1.518 | 24 | 12 |
| `primary_decisions` | 71 | 0.893 | 0.261 | 1.358 | 32 | 4 |
| `residual_kernels` | 36 | 0.920 | 0.499 | 1.290 | 8 | 8 |
| `bounds_kernels` | 16 | 0.949 | 0.532 | 1.105 | 8 | 7 |
| `admission_pages` | 8 | 0.976 | 0.941 | 0.995 | 4 | 0 |
| `direction_pages` | 16 | 0.987 | 0.942 | 1.002 | 4 | 0 |
| `short_plans` | 18 | 0.990 | 0.896 | 1.100 | 3 | 2 |
| `eligibility_queries` | 12 | 0.991 | 0.974 | 1.023 | 3 | 1 |
| `eligibility_plans` | 18 | 0.993 | 0.968 | 1.015 | 3 | 0 |
| `remaining_pages` | 8 | 0.995 | 0.964 | 1.019 | 1 | 0 |
| `cutoff_runs` | 9 | 0.996 | 0.966 | 1.001 | 1 | 0 |
| `query_rank` | 2 | 0.996 | 0.996 | 0.997 | 0 | 0 |
| `lowest_queries` | 8 | 0.997 | 0.994 | 0.999 | 0 | 0 |
| `winner_queries` | 8 | 0.997 | 0.984 | 1.003 | 0 | 0 |
| `heap_pages` | 6 | 0.997 | 0.991 | 1.004 | 0 | 0 |
| `conjunct_walks` | 52 | 0.998 | 0.990 | 1.002 | 0 | 0 |
| `schedule_queries` | 18 | 0.999 | 0.972 | 1.002 | 1 | 0 |
| `refill_walk` | 20 | 0.999 | 0.995 | 1.002 | 0 | 0 |
| `candidate_walks` | 41 | 0.999 | 0.994 | 1.001 | 0 | 0 |
| `bounds_queries` | 14 | 0.999 | 0.995 | 1.006 | 0 | 0 |
| `bounds_pages` | 14 | 1.000 | 0.991 | 1.021 | 0 | 1 |
| `probe_queries` | 23 | 1.000 | 0.996 | 1.003 | 0 | 0 |
| `remaining_queries` | 8 | 1.000 | 0.999 | 1.000 | 0 | 0 |
| `lowest_pages` | 8 | 1.000 | 0.996 | 1.003 | 0 | 0 |
| `range_queries` | 32 | 1.000 | 0.998 | 1.001 | 0 | 0 |
| `ordinal_queries` | 18 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `matched_tail_scan` | 8 | 1.000 | 0.999 | 1.000 | 0 | 0 |
| `totals_queries` | 20 | 1.000 | 0.998 | 1.001 | 0 | 0 |
| `packed_queries` | 6 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `tiny_queries` | 12 | 1.000 | 0.961 | 1.034 | 1 | 1 |
| `primary_queries` | 41 | 1.000 | 0.998 | 1.001 | 0 | 0 |
| `admission_queries` | 8 | 1.000 | 0.999 | 1.000 | 0 | 0 |
| `totals_words` | 10 | 1.000 | 0.999 | 1.000 | 0 | 0 |
| `narrow_queries` | 22 | 1.000 | 0.998 | 1.002 | 0 | 0 |
| `leaf_queries` | 43 | 1.000 | 0.998 | 1.002 | 0 | 0 |
| `estimate_walks` | 43 | 1.000 | 0.999 | 1.000 | 0 | 0 |
| `runpage_build` | 22 | 1.000 | 1.000 | 1.001 | 0 | 0 |
| `ordinal_winners` | 24 | 1.000 | 1.000 | 1.001 | 0 | 0 |
| `totals_record` | 10 | 1.000 | 1.000 | 1.000 | 0 | 0 |
| `ordinal_collect` | 8 | 1.000 | 1.000 | 1.000 | 0 | 0 |
| `row_queries` | 57 | 1.000 | 1.000 | 1.004 | 0 | 0 |
| `candidate_queries` | 33 | 1.000 | 0.997 | 1.002 | 0 | 0 |
| `totals_aliases` | 8 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `runpage_quote` | 8 | 1.000 | 1.000 | 1.001 | 0 | 0 |
| `stored_queries` | 33 | 1.000 | 0.999 | 1.002 | 0 | 0 |
| `runpage_queries` | 18 | 1.000 | 0.999 | 1.004 | 0 | 0 |
| `sample_queries` | 12 | 1.000 | 0.999 | 1.004 | 0 | 0 |
| `direction_queries` | 16 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `narrow_walks` | 34 | 1.000 | 0.996 | 1.004 | 0 | 0 |
| `sparse_queries` | 37 | 1.000 | 0.995 | 1.013 | 0 | 0 |
| `ordered_pages` | 9 | 1.000 | 0.999 | 1.004 | 0 | 0 |
| `probe_walk` | 31 | 1.000 | 0.998 | 1.004 | 0 | 0 |
| `matched_tail_queries` | 12 | 1.000 | 0.999 | 1.002 | 0 | 0 |
| `primary_walks` | 303 | 1.000 | 0.995 | 1.010 | 0 | 0 |
| `refill_queries` | 21 | 1.001 | 0.999 | 1.002 | 0 | 0 |
| `matched_shared_scan` | 8 | 1.001 | 1.000 | 1.002 | 0 | 0 |
| `estimate_queries` | 47 | 1.001 | 0.999 | 1.002 | 0 | 0 |
| `packed_sets` | 10 | 1.001 | 0.999 | 1.004 | 0 | 0 |
| `conjunct_queries` | 46 | 1.001 | 0.999 | 1.002 | 0 | 0 |
| `boolean_queries` | 58 | 1.001 | 0.998 | 1.003 | 0 | 0 |
| `card_queries` | 36 | 1.001 | 0.999 | 1.002 | 0 | 0 |
| `coverage_queries` | 22 | 1.001 | 0.999 | 1.005 | 0 | 0 |
| `range_walks` | 36 | 1.001 | 0.999 | 1.007 | 0 | 0 |
| `posting_queries` | 31 | 1.001 | 0.998 | 1.006 | 0 | 0 |
| `stored_walks` | 38 | 1.001 | 0.999 | 1.027 | 0 | 1 |
| `row_walks` | 57 | 1.002 | 0.999 | 1.004 | 0 | 0 |
| `boolean_walks` | 58 | 1.002 | 0.994 | 1.026 | 0 | 2 |
| `tiny_plans` | 18 | 1.002 | 0.996 | 1.016 | 0 | 0 |
| `totals_walk` | 24 | 1.002 | 0.999 | 1.044 | 0 | 1 |
| `word_keys` | 11 | 1.003 | 0.985 | 1.059 | 0 | 1 |
| `leaf_walks` | 71 | 1.003 | 0.995 | 1.070 | 0 | 3 |
| `request_queries` | 16 | 1.003 | 0.998 | 1.057 | 0 | 1 |
| `card_walks` | 62 | 1.004 | 0.993 | 1.039 | 0 | 9 |
| `offset_plans` | 21 | 1.004 | 0.973 | 1.074 | 1 | 2 |
| `word_queries` | 24 | 1.004 | 0.886 | 1.237 | 5 | 6 |
| `bins_kernels` | 10 | 1.005 | 0.996 | 1.020 | 0 | 0 |
| `matched_shared_queries` | 12 | 1.006 | 1.000 | 1.019 | 0 | 0 |
| `bins_plans` | 18 | 1.006 | 0.998 | 1.066 | 0 | 2 |
| `query_counts` | 25 | 1.006 | 0.939 | 1.305 | 4 | 3 |
| `cutoff_queries` | 15 | 1.007 | 0.996 | 1.058 | 0 | 1 |
| `sparse_walk` | 41 | 1.007 | 0.999 | 1.015 | 0 | 0 |
| `query_exact` | 3 | 1.009 | 1.003 | 1.012 | 0 | 0 |
| `winner_runs` | 16 | 1.009 | 0.931 | 1.222 | 1 | 1 |
| `offset_queries` | 14 | 1.009 | 0.966 | 1.101 | 1 | 2 |
| `intake_plans` | 24 | 1.010 | 0.986 | 1.099 | 0 | 3 |
| `intake_queries` | 16 | 1.012 | 0.999 | 1.080 | 0 | 3 |
| `cursor_runs` | 14 | 1.017 | 0.995 | 1.066 | 0 | 3 |
| `coverage_walk` | 36 | 1.017 | 1.003 | 1.088 | 0 | 14 |
| `bins_queries` | 12 | 1.018 | 1.000 | 1.098 | 0 | 2 |
| `cursor_queries` | 9 | 1.020 | 1.001 | 1.069 | 0 | 2 |
| `tally_queries` | 12 | 1.022 | 1.000 | 1.084 | 0 | 3 |
| `sample_walk` | 16 | 1.022 | 1.000 | 1.063 | 0 | 8 |
| `short_queries` | 12 | 1.023 | 0.988 | 1.116 | 0 | 4 |
| `histogram_queries` | 12 | 1.023 | 0.999 | 1.085 | 0 | 4 |
| `residual_plans` | 20 | 1.029 | 1.000 | 1.105 | 0 | 7 |
| `schedule_walk` | 24 | 1.029 | 1.000 | 1.460 | 0 | 7 |
| `tally_plans` | 16 | 1.031 | 0.998 | 1.144 | 0 | 5 |
| `histogram_plans` | 16 | 1.033 | 0.998 | 1.146 | 0 | 5 |
| `posting_walk` | 45 | 1.034 | 1.000 | 1.123 | 0 | 24 |
| `residual_queries` | 14 | 1.035 | 0.998 | 1.209 | 0 | 5 |
| `tuples` | 34 | 1.040 | 0.468 | 2.067 | 15 | 13 |
| `request_plans` | 20 | 1.060 | 0.969 | 1.149 | 5 | 15 |
| `offset_kernels` | 57 | 1.075 | 0.430 | 13.948 | 20 | 18 |
| `learned_queries` | 14 | 1.254 | 0.997 | 2.437 | 0 | 7 |
| `decimal` | 15 | 1.405 | 1.033 | 4.055 | 0 | 15 |
| `exact` | 24 | 1.541 | 0.610 | 5.399 | 5 | 19 |
| `learned_steps` | 40 | 1.659 | 0.778 | 10.720 | 6 | 33 |
| `first_mismatches` | 10 | 1.695 | 0.621 | 2.735 | 1 | 9 |
| `equal_ranges` | 20 | 1.777 | 0.985 | 5.353 | 0 | 18 |
| `medium_ranges` | 36 | 2.888 | 1.078 | 8.211 | 0 | 36 |

## Lowest shipping cases outside the C export

Ratio, control in brackets, then the test.

-` `request_keys_short 0.537 (1.000) request_kernels
-` `request_keys_value 0.569 (1.001) request_kernels
-` `request_keys_group 0.571 (1.001) request_kernels
-` `request_keys_second 0.573 (1.000) request_kernels
-` `first_unequal 0.621 (1.000) first_mismatches
-` `winner_mixed 0.658 (1.015) winner_kernels
-` `fresh_old_32_first 0.659 (1.000) fresh_slots
-` `fresh_old_32_near 0.659 (1.000) fresh_slots
-` `fresh_old_32_last 0.659 (1.000) fresh_slots
-` `fresh_old_32_past 0.659 (1.000) fresh_slots
-` `fresh_old_32_one 0.659 (1.000) fresh_slots
-` `fresh_old_32_wide 0.659 (1.000) fresh_slots
-` `fresh_old_32_mixed 0.659 (1.000) fresh_slots
-` `winner_miss 0.661 (1.101) winner_kernels
-` `winner_hit 0.670 (1.013) winner_kernels
-` `winner_stop 0.672 (1.050) winner_kernels
-` `field_fixed 0.737 (0.997) tuples
-` `fresh_old_4_mixed 0.741 (1.000) fresh_slots
-` `fresh_old_64_mixed 0.747 (1.000) fresh_slots
-` `fresh_old_8_near 0.760 (1.000) fresh_slots
-` `fresh_old_8_last 0.760 (1.000) fresh_slots
-` `fresh_old_8_one 0.760 (1.000) fresh_slots
-` `fresh_old_8_wide 0.760 (1.000) fresh_slots
-` `fresh_old_8_first 0.761 (1.000) fresh_slots
-` `fresh_old_8_past 0.761 (1.000) fresh_slots
-` `fresh_old_8_mixed 0.762 (1.000) fresh_slots
-` `fresh_old_16_first 0.765 (1.000) fresh_slots
-` `fresh_old_16_near 0.765 (1.000) fresh_slots
-` `fresh_old_16_past 0.765 (1.000) fresh_slots
-` `fresh_old_16_one 0.765 (1.000) fresh_slots
-` `fresh_old_16_wide 0.765 (1.000) fresh_slots
-` `fresh_old_16_mixed 0.765 (1.000) fresh_slots
-` `fresh_old_16_last 0.766 (1.000) fresh_slots
-` `exact_group_mixed_sum 0.771 (1.000) exact
-` `request_keys_none 0.771 (1.000) request_kernels
-` `learned_windows_1 0.778 (1.000) learned_steps
-` `fresh_old_2_mixed 0.782 (1.000) fresh_slots
-` `primary_insert_utf8 0.834 (0.909) primary_decisions
-` `inclusive 0.838 (1.000) tuples
-` `primary_insert_next 0.846 (0.917) primary_decisions

## Established profile by test

| Test | Cases | Geometric mean | Lowest | Highest | Below 0.98 | Above 1.02 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `remaining_kernels` | 16 | 0.640 | 0.402 | 0.999 | 9 | 0 |
| `cutoff_kernels` | 6 | 0.646 | 0.328 | 1.001 | 3 | 0 |
| `probe_decisions` | 28 | 0.663 | 0.430 | 1.004 | 16 | 0 |
| `winner_kernels` | 12 | 0.664 | 0.424 | 1.002 | 8 | 0 |
| `card_decisions` | 118 | 0.665 | 0.430 | 1.112 | 65 | 4 |
| `schedule_steps` | 24 | 0.670 | 0.445 | 1.001 | 13 | 0 |
| `range_decisions` | 56 | 0.671 | 0.430 | 1.071 | 30 | 6 |
| `stored_decisions` | 38 | 0.672 | 0.430 | 1.058 | 21 | 1 |
| `coverage_decisions` | 42 | 0.672 | 0.430 | 1.023 | 25 | 1 |
| `sample_steps` | 24 | 0.674 | 0.457 | 1.001 | 15 | 0 |
| `boolean_decisions` | 84 | 0.676 | 0.429 | 1.133 | 47 | 3 |
| `runpage_steps` | 24 | 0.676 | 0.430 | 1.213 | 12 | 1 |
| `posting_decisions` | 42 | 0.680 | 0.430 | 1.003 | 28 | 0 |
| `sparse_decisions` | 48 | 0.681 | 0.431 | 1.020 | 26 | 0 |
| `narrow_decisions` | 36 | 0.689 | 0.430 | 1.010 | 19 | 0 |
| `intake_kernels` | 26 | 0.692 | 0.370 | 1.002 | 13 | 0 |
| `packed_kernels` | 16 | 0.692 | 0.257 | 1.430 | 9 | 1 |
| `lowest_kernels` | 14 | 0.694 | 0.430 | 1.000 | 7 | 0 |
| `conjunct_decisions` | 46 | 0.697 | 0.326 | 1.009 | 23 | 0 |
| `candidate_decisions` | 56 | 0.706 | 0.429 | 1.070 | 32 | 2 |
| `ordinal_kernels` | 30 | 0.708 | 0.430 | 1.005 | 14 | 0 |
| `row_decisions` | 102 | 0.723 | 0.429 | 3.007 | 51 | 12 |
| `admission_kernels` | 18 | 0.724 | 0.370 | 1.444 | 9 | 5 |
| `eligibility_kernels` | 18 | 0.726 | 0.430 | 1.016 | 10 | 0 |
| `estimate_decisions` | 72 | 0.730 | 0.429 | 1.144 | 43 | 4 |
| `refill_decisions` | 31 | 0.744 | 0.447 | 1.445 | 19 | 1 |
| `ordered_counts` | 18 | 0.745 | 0.327 | 1.280 | 8 | 3 |
| `histogram_kernels` | 24 | 0.762 | 0.441 | 1.002 | 8 | 0 |
| `matched_steps` | 12 | 0.764 | 0.445 | 1.001 | 4 | 0 |
| `short_kernels` | 18 | 0.769 | 0.435 | 1.002 | 9 | 0 |
| `tally_kernels` | 28 | 0.771 | 0.430 | 1.499 | 12 | 5 |
| `tiny_kernels` | 28 | 0.775 | 0.600 | 1.000 | 14 | 0 |
| `cursor_kernels` | 8 | 0.787 | 0.458 | 1.271 | 4 | 2 |
| `cost` | 30 | 0.802 | 0.355 | 1.796 | 13 | 8 |
| `leaf_decisions` | 56 | 0.808 | 0.429 | 1.484 | 28 | 10 |
| `bounds_kernels` | 16 | 0.829 | 0.356 | 1.105 | 8 | 7 |
| `rank` | 6 | 0.840 | 0.510 | 1.000 | 3 | 0 |
| `request_kernels` | 36 | 0.844 | 0.430 | 2.196 | 15 | 5 |
| `direction_kernels` | 24 | 0.851 | 0.285 | 1.794 | 9 | 6 |
| `word_kernels` | 12 | 0.867 | 0.452 | 1.149 | 6 | 4 |
| `arithmetic` | 14 | 0.878 | 0.402 | 3.677 | 5 | 4 |
| `fresh_slots` | 54 | 0.892 | 0.659 | 1.518 | 24 | 12 |
| `primary_decisions` | 71 | 0.898 | 0.230 | 1.358 | 32 | 4 |
| `request_plans` | 20 | 0.927 | 0.743 | 1.077 | 13 | 3 |
| `residual_kernels` | 36 | 0.940 | 0.499 | 1.234 | 8 | 10 |
| `intake_plans` | 24 | 0.957 | 0.844 | 1.142 | 9 | 3 |
| `direction_queries` | 16 | 0.994 | 0.984 | 1.001 | 0 | 0 |
| `bounds_pages` | 14 | 0.995 | 0.984 | 1.002 | 0 | 0 |
| `remaining_queries` | 8 | 0.996 | 0.989 | 1.012 | 0 | 0 |
| `runpage_quote` | 8 | 0.996 | 0.970 | 1.001 | 1 | 0 |
| `winner_queries` | 8 | 0.998 | 0.990 | 1.004 | 0 | 0 |
| `admission_pages` | 8 | 0.998 | 0.989 | 1.003 | 0 | 0 |
| `bounds_queries` | 14 | 0.998 | 0.989 | 1.003 | 0 | 0 |
| `cutoff_runs` | 9 | 0.998 | 0.975 | 1.026 | 1 | 1 |
| `direction_pages` | 16 | 0.999 | 0.989 | 1.001 | 0 | 0 |
| `packed_queries` | 6 | 0.999 | 0.996 | 1.001 | 0 | 0 |
| `primary_walks` | 303 | 0.999 | 0.990 | 1.017 | 0 | 0 |
| `probe_queries` | 23 | 0.999 | 0.994 | 1.001 | 0 | 0 |
| `lowest_queries` | 8 | 0.999 | 0.998 | 1.000 | 0 | 0 |
| `query_rank` | 2 | 0.999 | 0.999 | 1.000 | 0 | 0 |
| `remaining_pages` | 8 | 1.000 | 0.985 | 1.013 | 0 | 0 |
| `range_queries` | 32 | 1.000 | 0.995 | 1.002 | 0 | 0 |
| `refill_walk` | 20 | 1.000 | 0.995 | 1.001 | 0 | 0 |
| `schedule_queries` | 18 | 1.000 | 0.997 | 1.001 | 0 | 0 |
| `totals_aliases` | 8 | 1.000 | 0.997 | 1.001 | 0 | 0 |
| `conjunct_walks` | 52 | 1.000 | 0.998 | 1.002 | 0 | 0 |
| `refill_queries` | 21 | 1.000 | 0.998 | 1.001 | 0 | 0 |
| `matched_tail_queries` | 12 | 1.000 | 0.997 | 1.002 | 0 | 0 |
| `runpage_queries` | 18 | 1.000 | 0.998 | 1.004 | 0 | 0 |
| `ordinal_queries` | 18 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `matched_shared_scan` | 8 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `totals_record` | 10 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `sparse_queries` | 37 | 1.000 | 0.995 | 1.004 | 0 | 0 |
| `heap_pages` | 6 | 1.000 | 0.998 | 1.002 | 0 | 0 |
| `estimate_walks` | 43 | 1.000 | 0.997 | 1.001 | 0 | 0 |
| `ordinal_winners` | 24 | 1.000 | 1.000 | 1.000 | 0 | 0 |
| `totals_queries` | 20 | 1.000 | 0.999 | 1.002 | 0 | 0 |
| `runpage_build` | 22 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `primary_queries` | 41 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `totals_words` | 10 | 1.000 | 0.998 | 1.003 | 0 | 0 |
| `matched_tail_scan` | 8 | 1.000 | 1.000 | 1.001 | 0 | 0 |
| `sparse_walk` | 41 | 1.000 | 0.997 | 1.003 | 0 | 0 |
| `candidate_queries` | 33 | 1.000 | 0.998 | 1.002 | 0 | 0 |
| `leaf_queries` | 43 | 1.000 | 0.999 | 1.001 | 0 | 0 |
| `candidate_walks` | 41 | 1.000 | 0.999 | 1.002 | 0 | 0 |
| `row_walks` | 57 | 1.000 | 0.998 | 1.004 | 0 | 0 |
| `row_queries` | 57 | 1.000 | 0.996 | 1.012 | 0 | 0 |
| `lowest_pages` | 8 | 1.000 | 0.997 | 1.004 | 0 | 0 |
| `stored_queries` | 33 | 1.000 | 0.999 | 1.002 | 0 | 0 |
| `narrow_queries` | 22 | 1.000 | 0.998 | 1.002 | 0 | 0 |
| `coverage_queries` | 22 | 1.000 | 0.998 | 1.005 | 0 | 0 |
| `boolean_queries` | 58 | 1.001 | 0.998 | 1.004 | 0 | 0 |
| `posting_queries` | 31 | 1.001 | 0.996 | 1.004 | 0 | 0 |
| `sample_queries` | 12 | 1.001 | 0.998 | 1.003 | 0 | 0 |
| `estimate_queries` | 47 | 1.001 | 0.997 | 1.003 | 0 | 0 |
| `ordered_pages` | 9 | 1.001 | 0.999 | 1.007 | 0 | 0 |
| `conjunct_queries` | 46 | 1.001 | 0.999 | 1.004 | 0 | 0 |
| `narrow_walks` | 34 | 1.001 | 0.998 | 1.006 | 0 | 0 |
| `tuples` | 34 | 1.001 | 0.284 | 2.042 | 18 | 11 |
| `totals_walk` | 24 | 1.001 | 0.995 | 1.031 | 0 | 1 |
| `stored_walks` | 38 | 1.001 | 0.999 | 1.006 | 0 | 0 |
| `card_queries` | 36 | 1.001 | 0.999 | 1.005 | 0 | 0 |
| `card_walks` | 62 | 1.002 | 0.997 | 1.024 | 0 | 1 |
| `boolean_walks` | 58 | 1.002 | 0.998 | 1.012 | 0 | 0 |
| `packed_sets` | 10 | 1.002 | 0.998 | 1.010 | 0 | 0 |
| `bins_kernels` | 10 | 1.002 | 0.990 | 1.012 | 0 | 0 |
| `probe_walk` | 31 | 1.002 | 0.999 | 1.005 | 0 | 0 |
| `eligibility_plans` | 18 | 1.003 | 0.993 | 1.017 | 0 | 0 |
| `tiny_queries` | 12 | 1.003 | 0.953 | 1.028 | 2 | 3 |
| `winner_runs` | 16 | 1.003 | 0.997 | 1.020 | 0 | 0 |
| `word_keys` | 11 | 1.003 | 0.987 | 1.079 | 0 | 1 |
| `query_counts` | 25 | 1.004 | 0.980 | 1.132 | 0 | 1 |
| `bins_plans` | 18 | 1.004 | 0.995 | 1.032 | 0 | 2 |
| `eligibility_queries` | 12 | 1.004 | 0.966 | 1.043 | 1 | 1 |
| `range_walks` | 36 | 1.004 | 0.999 | 1.022 | 0 | 2 |
| `matched_shared_queries` | 12 | 1.005 | 0.998 | 1.013 | 0 | 0 |
| `coverage_walk` | 36 | 1.005 | 0.992 | 1.009 | 0 | 0 |
| `tiny_plans` | 18 | 1.005 | 0.992 | 1.022 | 0 | 1 |
| `leaf_walks` | 71 | 1.005 | 0.999 | 1.037 | 0 | 4 |
| `cutoff_queries` | 15 | 1.006 | 0.996 | 1.079 | 0 | 1 |
| `request_queries` | 16 | 1.006 | 0.998 | 1.080 | 0 | 1 |
| `cursor_runs` | 14 | 1.007 | 0.947 | 1.120 | 2 | 3 |
| `admission_queries` | 8 | 1.010 | 1.009 | 1.011 | 0 | 0 |
| `ordinal_collect` | 8 | 1.011 | 0.999 | 1.089 | 0 | 1 |
| `short_plans` | 18 | 1.013 | 0.982 | 1.147 | 0 | 2 |
| `query_exact` | 3 | 1.013 | 1.010 | 1.020 | 0 | 0 |
| `sample_walk` | 16 | 1.014 | 0.999 | 1.036 | 0 | 7 |
| `intake_queries` | 16 | 1.015 | 0.999 | 1.108 | 0 | 2 |
| `cursor_queries` | 9 | 1.016 | 1.000 | 1.062 | 0 | 2 |
| `posting_walk` | 45 | 1.016 | 0.999 | 1.072 | 0 | 15 |
| `tally_plans` | 16 | 1.016 | 0.956 | 1.145 | 4 | 4 |
| `bins_queries` | 12 | 1.017 | 0.995 | 1.100 | 0 | 2 |
| `offset_plans` | 21 | 1.018 | 0.988 | 1.139 | 0 | 4 |
| `schedule_walk` | 24 | 1.021 | 0.997 | 1.304 | 0 | 7 |
| `offset_queries` | 14 | 1.023 | 1.000 | 1.160 | 0 | 4 |
| `histogram_plans` | 16 | 1.024 | 0.976 | 1.137 | 2 | 5 |
| `tally_queries` | 12 | 1.025 | 0.999 | 1.093 | 0 | 3 |
| `short_queries` | 12 | 1.025 | 0.990 | 1.120 | 0 | 3 |
| `word_queries` | 24 | 1.028 | 0.890 | 1.239 | 5 | 11 |
| `histogram_queries` | 12 | 1.028 | 0.988 | 1.106 | 0 | 4 |
| `residual_queries` | 14 | 1.033 | 0.989 | 1.192 | 0 | 5 |
| `residual_plans` | 20 | 1.035 | 0.976 | 1.199 | 1 | 6 |
| `offset_kernels` | 57 | 1.117 | 0.401 | 14.221 | 18 | 21 |
| `decimal` | 15 | 1.324 | 0.957 | 4.090 | 1 | 12 |
| `learned_queries` | 14 | 1.398 | 1.001 | 2.694 | 0 | 8 |
| `exact` | 24 | 1.618 | 0.611 | 4.942 | 3 | 19 |
| `equal_ranges` | 20 | 2.006 | 0.983 | 5.373 | 0 | 18 |
| `learned_steps` | 40 | 2.210 | 1.059 | 14.506 | 0 | 40 |
| `medium_ranges` | 36 | 2.984 | 1.077 | 9.167 | 0 | 36 |
| `first_mismatches` | 10 | 3.127 | 2.216 | 3.993 | 0 | 10 |
