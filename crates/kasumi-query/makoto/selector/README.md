# Learning which numeric scan to execute

The native Makoto [routing module](src/routing.mkt) learns a latency model for each of eight exact plans. The [executable](bench/src/main.mkt) uses a frozen 512-byte coefficient table and query metadata to choose one executor. Training and the benchmark use the same feature calculation. See the [measurements](../../../../benchmarks/learned-scan/selector/README.md) and [reproduction instructions](../../../../benchmarks/learned-scan/selector/reproduce.md).

This package operates on numeric snapshots with the same constraints as [F141](../partition/README.md). It assumes all candidate structures already exist for the same 100,000 dense live IDs. It does not alter the Rust server. A production caller must first identify eligible access paths and ensure the summaries and indexes are current. The model estimates time. Existing executors remain responsible for exact answers.

## Using the learner

* For one eligible candidate at a time, pass a slice of calibration feature rows and a matching slice of observed durations in nanoseconds to `routing::fit(&x, &y)`. Each calibration row is eight u32 values. The first is the intercept, encoded as 100,000. Each other value must be in 0–400,000. Use 1–1,024 examples and durations in 1–1,000,000,000. Reject an all-zero model, the failure result on invalid training data.
* Save the eight u64 coefficients per executor. `routing::cost(weights, row)` returns the dot product divided by 100,000, rounded to the nearest nanosecond. It returns 32,000,000,001 for invalid coefficients or features. The bounded dot product is at most 3.2 × 10¹⁵.
* Use `routing::pick(costs)` to select a minimum among eight entries, breaking ties by earlier position. Unavailable plans can take the sentinel cost. If all costs are invalid, explicitly fall back to an eligible safe plan. The benchmark uses a full scan when feature planning fails.

The [specifications](src/routing.spec.mkt) establish that the returned index is in bounds and no other predicted cost is smaller. The [native checks](checks/src/main.mkt) cover 256 tie patterns, recovery of a known synthetic cost function with outliers, mixed inputs and invalid data. Neither the contracts nor these tests imply that the model always predicts the fastest plan.

### Training

For each executor, minimize the sum of absolute residuals with each example weighted by the integer quotient of 10¹⁰ and its measured duration. This approximates relative error so the slowest queries do not dominate. Starting at zero, perform eight sweeps over the coefficients. At each coordinate, hold the other seven fixed and find the first nonnegative discrete slope by bisection on [0, 10⁹]. The objective along that coordinate is convex. Ties go to the smaller coefficient. The fixed sweep budget gives a bounded fit and does not guarantee a global minimum.

### Features available before execution

The benchmark's `features` function takes only field summaries, partition tables, sorted index arrays, the query and active field count. Binary searches find the cardinality of each posting range. The learned summaries yield candidate windows including exceptional IDs. Each partition is classified by comparing bounds. A merge of the adaptive ID spans and joint windows counts the hybrid work. The code does not enumerate postings or sample document bodies to select an executor.

| Coordinate | Meaning |
|---|---|
| 0 | Constant 100,000 |
| 1 | Candidate row reads, or posting visits for the two index plans |
| 2 | Directly covered IDs for partitioned plans, residual row reads for shortest-posting execution, zero otherwise |
| 3 | 100,000 times the number of fields after the first |
| 4 | 5,000 times the planned window count for single, joint and hybrid execution |
| 5 | Smaller of primary work and first-field range cardinality |
| 6 | Primary work scaled by the share of rows in partial fixed blocks and twice the smaller of the first-field pass and fail fractions |
| 7 | Coordinate 5 times the number of additional fields |

Coordinates 5–7 approximate predicate evaluation and branch costs. They do not predict the exact number of matches. The work-only control counts each posting and each residual read as one unit, plus one unit per 64 directly covered IDs rounded up. Both selectors pay for metadata gathering at query time. The original executor then runs unchanged, so it may repeat planning work.
