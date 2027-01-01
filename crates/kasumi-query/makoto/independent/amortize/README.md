# Amortizing the one-off ordering counters

Build this standalone native Makoto package with Kamotsu. Run it once per panel using the panel's setup file and three paired runs in order.

~~~sh
indamort setup.csv pair-1.csv pair-2.csv pair-3.csv
~~~

Each file must contain the same eight layouts in order, 12 through 19. Each run contributes 13 paired trials per layout. The program validates the setup digest, the setup cost and the paired files' timing summaries before reporting any result. The files carry layout IDs shared between panels. Keep all four files from one panel together.

## What is charged

One request executes the layout's 16 queries. The paired clocks include planning and execution. Only the independent policy pays for the extra ordering counters. The estimate assumes those counters are built once and reused unchanged. Both policies already have access to the same indexes.

Let `S` be the elapsed milliseconds over 128 counter builds. The displayed `setup_ns` is the truncated mean from the setup file. Comparisons use the unrounded `S / 128` milliseconds. In a paired trial the work rule takes `R` milliseconds and the independent policy takes `P` milliseconds over the same `C` requests. With `B` requests per build, independence wins strictly when

~~~text
B × (R − P) / C > S / 128
~~~

For `R > P`, the first winning request count is `floor(S × C / (128 × (R − P))) + 1`. Ties still require another request. For `R ≤ P` the threshold is unbounded.

## Reading the output

- `trial_wins_free` counts raw paired wins out of 39 without the extra build. The suffixes `_1`, `_10` and `_100` give strict wins after sharing a build across that many requests.
- `median_break_even_batches` is the 20th of the 39 sorted thresholds. Unbounded values sort last. If fewer than 20 trials can ever recover the cost, the result is `unbounded`.
- `median_wins_*` counts runs out of three using the separate rounded per-query medians in each paired file. A run wins when the median saving in ns times `16 × B` exceeds `S × 1,000,000 / 128`. This comparison can differ from the paired count because the two medians can come from different trials.

These are projections from recorded clocks. The same measured setup mean is reused for all 39 trials. Shared-host contention, scheduling delays and millisecond resolution can change both the sign and the size of small savings. The projected threshold assumes a stable workload and should be checked on a quiet host before choosing a refresh interval.
