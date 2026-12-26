# Learned field model

Complete learned-scan queries measured **1.000–1.148× Rust** in the
shipping profile and **1.000–1.105×** in the established benchmark
profile. In the shipping profile five prediction kernels and one window
kernel are slower than Rust, at 0.778–0.964×.

Ratios divide Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** These numbers come from the
[second campaign](#second-campaign), which times each kind of core apart
and Rust against itself. The [first campaign](#first-campaign) follows
it. It covers the same cases with the earlier binding of `windows`, the
earlier Rust side of `merge_cost` and no control.

## Second campaign

Seven processes per profile ran on 2026-12-23 from one frozen copy. The
load average was 163–196 on 24 cores in the shipping runs and 118–178 in
the established runs. Cells are ratios on performance cores: the median
of the process medians and their range. The control has Rust in both
halves of a pair.

| Case | Shipping | Control | Established | Control | First campaign, shipping |
| --- | ---: | ---: | ---: | ---: | ---: |
| `learned_query_equal` | 1.001 (1.000–1.002) | 1.000 | 1.000 (0.998–1.003) | 1.002 | 1.001 |
| `learned_query_late` | 1.000 (0.999–1.003) | 0.999 | 1.000 (0.998–1.007) | 1.002 | 1.001 |
| `learned_query_key` | 1.001 (1.000–1.005) | 1.000 | 1.000 (0.997–1.007) | 1.001 | 1.001 |
| `learned_query_miss` | 1.148 (1.127–1.157) | 1.000 | 1.105 (1.096–1.144) | 1.000 | 1.137 |
| `learned_query_conjunct` | 1.001 (0.999–1.001) | 1.001 | 1.000 (0.998–1.001) | 1.001 | 1.001 |
| `learned_query_scan` | 1.000 (0.997–1.007) | 0.997 | 1.000 (0.998–1.001) | 0.996 | 1.005 |
| `learned_windows_0` | 1.193 (1.192–1.198) | 1.000 | 2.315 (2.310–2.344) | 1.001 | 0.732 |
| `learned_windows_1` | **0.778** (0.775–0.779) | 1.000 | 1.201 (1.199–1.207) | 1.000 | 0.765 |
| `learned_windows_4` | 1.075 (1.068–1.081) | 1.003 | 1.190 (1.185–1.195) | 1.000 | 1.107 |
| `learned_windows_16` | 3.704 (3.701–3.709) | 1.000 | 3.757 (3.752–3.775) | 0.999 | 3.729 |
| `learned_predict_1_range` | **0.851** (0.845–0.856) | 0.988 | 1.442 (1.383–1.445) | 1.000 | 0.868 |
| `learned_predict_1_miss` | **0.858** (0.856–0.864) | 1.000 | 1.257 (1.257–1.271) | 1.000 | 0.860 |
| `learned_predict_2_point` | **0.918** (0.909–0.928) | 1.000 | 1.967 (1.948–2.029) | 1.005 | 0.927 |
| `learned_predict_2_miss` | **0.926** (0.917–0.946) | 1.000 | 1.199 (1.136–1.210) | 1.000 | 1.059 |
| `learned_predict_2_range` | 0.992 (0.944–1.007) | 1.000 | 1.366 (1.305–1.399) | 0.997 | 1.185 |
| `learned_predict_3_range` | **0.964** (0.870–0.982) | 1.011 | 1.409 (1.384–1.438) | 0.988 | 1.196 |
| `merge_cost` | 1.000 (0.996–1.000) | 1.000 | 1.415 (1.413–1.417) | 1.000 | 0.970 |

`summarize.py --harness 'learned|merge_cost'` prints every case, with the
efficiency cores.

- **`windows_0`** calls Makoto only if the field has an exception, and the
  caller lends the buffer for the IDs. Before, every call filled a buffer
  and moved it inside the iterator, also for an empty result.
- **`windows_1`** did not improve in this suite. Nine bindings and a
  hand-written inline form were timed in a separate crate. The chosen
  binding gave 0.800 and 0.858 in two builds, where the earlier one gave
  0.775 and 0.774. The inline form gave 0.924. Each executes 94 to 121
  instructions per call, against 85 for Rust.
- **`merge_cost`** is now compared with the code that it replaced. The Rust
  closure of the first campaign left out a saturation.
- **Predictions with up to three leaves.** Makoto's times are within
  2 percent of the first campaign. Rust is 11–36 percent faster than there
  for `2_miss`, `2_range`, `3_range` and `3_miss`. Its side is inlined into a timing
  loop that has changed. Expect the ratios of such small kernels to move by
  as much between builds.

## First campaign

Complete queries measured 0.999–1.109 in the established profile and
1.001–1.137 in the shipping profile. The host was heavily loaded throughout
(load average 201–283 in the established runs and 158–185 in the shipping
runs). The rows of the table above replace its shipping results for those
cases.

### What was measured

With `learned-scan`, the fit, prediction, windows, range ends and
planner gates of the learned scan run in the Makoto package
[`field`](../../crates/kasumi-query/makoto/field/README.md). The Rust
side of each pair is the retained reference in
[`learned/reference.rs`](../../crates/kasumi-query/src/learned/reference.rs).
The cases come from three benchmark entry points:
`bench_makoto_learned_steps`, `bench_makoto_learned_queries` and
`bench_makoto_arithmetic`. The last one times the scalar kernels of the
earlier `model` package, inline and through C. The forms through C
(names ending in `_c`) are comparison kernels that production does not
call.

### Method

Both profiles used one frozen copy of the sources, taken at 11:16 on
2026-12-23, and the frozen milestone 52 compiler. Each profile ran seven
processes with four warm-up pairs and thirty measured pairs in
alternating order. A cell is the median of the seven process medians.

- **Established profile:** `CARGO_PROFILE_RELEASE_LTO=off` and
  `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`.
- **Shipping profile:** the workspace release profile, with thin LTO
  and one codegen unit.

```sh
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
export KAMOTSU_EVIDENCE_CACHE=off
cargo test --release --locked --offline -p kasumi-query \
  --features "$features" --lib --no-run
# Then, seven times, with the built test binary:
kasumi_query-HASH bench_makoto_learned --ignored --nocapture --test-threads=1
kasumi_query-HASH bench_makoto_arithmetic --ignored --nocapture --test-threads=1
```

Raw lines are in [learned-established.txt](learned-established.txt) and
[learned-shipping.txt](learned-shipping.txt). Start and end times, load
averages and case counts of every process are in
[learned-load.txt](learned-load.txt). This command checks the files against
each other and prints the tables below.

```sh
python3 -B benchmarks/makoto-port/summarize.py --learned
```

### Below Rust in the shipping profile

| Case | Established | Shipping |
| --- | ---: | ---: |
| `learned_windows_0` | 1.284 (1.279–1.289) | 0.732 (0.731–0.980) |
| `learned_windows_1` | 1.181 (1.177–1.187) | 0.765 (0.764–0.766) |
| `learned_predict_1_miss` | 1.267 (1.257–1.420) | 0.860 (0.857–0.915) |
| `learned_predict_1_range` | 1.431 (1.394–1.440) | 0.868 (0.865–0.919) |
| `learned_predict_2_point` | 2.053 (2.017–2.075) | 0.927 (0.917–1.077) |
| `merge_cost` | 0.944 (0.928–0.947) | 0.970 (0.911–0.974) |

These kernels do little work per call. Makoto reaches the first five
through a C call. In the shipping profile Rust inlines its own side
into the benchmark loop, and the call is then a larger share of the
time. This explanation fits the profile difference but was not
confirmed in the generated code. The complete queries do not show the
cost.

In the established profile the inline `outlier` kernel measured 0.413
and `merge_cost` 0.944. All other cases outside the `_c` forms were at
or above 0.99.

### Summary by group

Each cell gives the lowest and highest case median.

| Group | Cases | Established | Shipping |
| --- | ---: | ---: | ---: |
| Complete queries | 6 | 0.999–1.109 | 1.001–1.137 |
| Index build | 3 | 0.990–2.167 | 1.011–1.486 |
| Fit, 100,000 pairs | 8 | 1.074–9.326 | 1.084–2.899 |
| Fit, short streams | 8 | 1.058–8.722 | 1.064–2.827 |
| Update | 2 | 1.051–1.286 | 1.021–1.307 |
| Planner | 3 | 2.067–2.829 | 1.826–1.934 |
| Prediction | 18 | 1.169–14.491 | 0.860–11.219 |
| Windows | 6 | 1.181–2.983 | 0.732–3.729 |
| Scalar kernels, inline | 7 | 0.413–1.114 | 0.970–1.210 |
| Scalar kernels through C (not called in production) | 7 | 0.286–0.710 | 0.302–0.674 |

### Every case

Median of seven process medians, with the range over the processes in
parentheses.

| Case | Established | Shipping |
| --- | ---: | ---: |
| `learned_query_conjunct` | 1.003 (0.998–1.067) | 1.001 (0.998–1.006) |
| `learned_query_equal` | 1.001 (0.997–1.002) | 1.001 (0.999–1.003) |
| `learned_query_key` | 1.000 (0.999–1.002) | 1.001 (0.994–1.004) |
| `learned_query_late` | 0.999 (0.997–1.437) | 1.001 (0.994–1.043) |
| `learned_query_miss` | 1.109 (1.088–1.119) | 1.137 (1.080–1.147) |
| `learned_query_scan` | 1.001 (0.996–1.007) | 1.005 (0.997–1.019) |
| `learned_build_days` | 0.990 (0.972–1.122) | 1.011 (0.985–1.092) |
| `learned_build_keys` | 2.080 (1.817–2.345) | 1.201 (1.179–1.221) |
| `learned_build_mixed` | 2.167 (2.140–2.348) | 1.486 (1.383–1.579) |
| `learned_fit_100000_clustered` | 1.704 (1.696–1.714) | 1.613 (1.601–1.616) |
| `learned_fit_100000_constant` | 1.177 (1.168–1.184) | 1.171 (1.171–1.174) |
| `learned_fit_100000_days` | 1.512 (1.505–1.527) | 1.506 (1.494–1.511) |
| `learned_fit_100000_duplicate` | 1.574 (1.560–1.580) | 1.543 (1.532–1.568) |
| `learned_fit_100000_flags` | 1.074 (1.072–1.079) | 1.084 (1.081–1.085) |
| `learned_fit_100000_outlier` | 1.377 (1.374–1.387) | 1.341 (1.333–1.356) |
| `learned_fit_100000_random` | 1.941 (1.927–1.947) | 1.765 (1.720–1.775) |
| `learned_fit_100000_sequential` | 9.326 (8.630–9.536) | 2.899 (2.740–3.167) |
| `learned_fit_clustered` | 3.123 (3.095–3.268) | 1.878 (1.872–1.890) |
| `learned_fit_constant` | 1.167 (1.164–1.169) | 1.136 (1.130–1.146) |
| `learned_fit_days` | 1.200 (1.189–1.208) | 1.210 (1.193–1.222) |
| `learned_fit_duplicate` | 1.580 (1.572–1.599) | 1.527 (1.517–1.563) |
| `learned_fit_flags` | 1.132 (1.110–1.136) | 1.135 (1.126–1.145) |
| `learned_fit_outlier` | 1.058 (1.057–1.072) | 1.064 (1.061–1.072) |
| `learned_fit_random` | 3.347 (3.294–3.372) | 1.920 (1.900–2.029) |
| `learned_fit_sequential` | 8.722 (7.924–9.452) | 2.827 (2.318–3.067) |
| `learned_update_constant` | 1.051 (1.044–1.053) | 1.021 (0.940–1.083) |
| `learned_update_mixed` | 1.286 (1.278–1.307) | 1.307 (1.277–1.366) |
| `learned_plan_equal` | 2.334 (2.304–2.358) | 1.826 (1.792–1.850) |
| `learned_plan_random` | 2.067 (1.854–2.099) | 1.833 (1.806–1.889) |
| `learned_plan_range` | 2.829 (2.809–2.994) | 1.934 (1.923–1.971) |
| `learned_predict_1_miss` | 1.267 (1.257–1.420) | 0.860 (0.857–0.915) |
| `learned_predict_1_point` | 2.127 (2.126–2.504) | 1.024 (1.022–1.030) |
| `learned_predict_1_range` | 1.431 (1.394–1.440) | 0.868 (0.865–0.919) |
| `learned_predict_20_miss` | 3.221 (3.208–3.231) | 3.607 (3.557–3.611) |
| `learned_predict_20_point` | 5.019 (4.972–5.117) | 3.060 (3.050–3.135) |
| `learned_predict_20_range` | 2.942 (2.922–3.037) | 1.928 (1.898–1.940) |
| `learned_predict_2_miss` | 1.169 (1.073–1.212) | 1.059 (1.007–1.062) |
| `learned_predict_2_point` | 2.053 (2.017–2.075) | 0.927 (0.917–1.077) |
| `learned_predict_2_range` | 1.354 (1.246–1.378) | 1.185 (1.171–1.199) |
| `learned_predict_3_miss` | 1.324 (1.313–1.327) | 1.746 (1.739–1.754) |
| `learned_predict_3_point` | 1.922 (1.884–2.127) | 1.144 (1.137–1.153) |
| `learned_predict_3_range` | 1.396 (1.353–1.425) | 1.196 (1.163–1.224) |
| `learned_predict_64_miss` | 9.983 (9.951–11.133) | 11.219 (11.208–11.241) |
| `learned_predict_64_point` | 14.491 (13.899–15.199) | 10.352 (10.255–10.688) |
| `learned_predict_64_range` | 8.569 (8.498–8.772) | 5.364 (4.921–5.673) |
| `learned_predict_8_miss` | 2.509 (2.501–2.515) | 3.113 (3.084–3.124) |
| `learned_predict_8_point` | 3.330 (3.298–3.392) | 2.115 (2.094–2.119) |
| `learned_predict_8_range` | 2.061 (1.851–2.088) | 1.604 (1.530–1.640) |
| `learned_windows_0` | 1.284 (1.279–1.289) | 0.732 (0.731–0.980) |
| `learned_windows_1` | 1.181 (1.177–1.187) | 0.765 (0.764–0.766) |
| `learned_windows_16` | 2.983 (2.949–3.148) | 3.729 (3.717–3.845) |
| `learned_windows_16_repeated` | 1.444 (1.427–1.460) | 1.820 (1.817–1.823) |
| `learned_windows_16_shuffled` | 1.957 (1.871–2.046) | 1.875 (1.824–1.916) |
| `learned_windows_4` | 1.235 (1.227–1.262) | 1.107 (1.105–1.114) |
| `distance` | 0.999 (0.998–1.001) | 1.000 (1.000–1.001) |
| `lower` | 1.000 (0.997–1.001) | 1.000 (0.999–1.003) |
| `merge_cost` | 0.944 (0.928–0.947) | 0.970 (0.911–0.974) |
| `outlier` | 0.413 (0.406–0.422) | 1.210 (1.207–1.222) |
| `overlap` | 1.114 (1.066–1.116) | 1.068 (0.819–1.076) |
| `span` | 1.000 (0.998–1.002) | 1.000 (0.999–1.002) |
| `upper` | 1.001 (0.998–1.014) | 1.000 (0.999–1.001) |
| `distance_c` | 0.286 (0.261–0.507) | 0.302 (0.284–0.321) |
| `lower_c` | 0.450 (0.449–0.453) | 0.435 (0.435–0.439) |
| `merge_cost_c` | 0.668 (0.666–0.719) | 0.669 (0.668–0.672) |
| `outlier_c` | 0.684 (0.676–0.705) | 0.653 (0.575–0.696) |
| `overlap_c` | 0.710 (0.707–0.743) | 0.674 (0.671–0.676) |
| `span_c` | 0.453 (0.432–0.910) | 0.422 (0.421–0.436) |
| `upper_c` | 0.453 (0.449–0.977) | 0.435 (0.435–0.439) |
