# Joint field estimates for Kasumi

[F150 results](../../../../benchmarks/learned-scan/joint_cost/README.md) · [Estimation and timing](../../../../benchmarks/learned-scan/joint_cost/design.md) · [Full replay](../../../../benchmarks/learned-scan/joint_cost/reproduce.md)

This native Makoto library builds a compact snapshot summary and uses it to decide whether a covering bitmap should replace the executor selected by work count. The server's default planner remains unchanged.

## Run the standalone package

From the Kasumi root, using the local Makoto toolchain, run the [contract examples](src/joint.spec.mkt) and a [two-snapshot test](example/src/main.mkt).

~~~sh
export PATH="$PWD/../makoto/target/release:$PATH"
ulimit -s 32768
cd crates/kasumi-query/makoto/joint_cost
kamotsu --package . test --native
kamotsu --package example build --release --unreviewed
example/target/release/jointdemo
~~~

The demo exits successfully and silently if both assertions on plan choice and both rank checks pass. Reversing the second posting list keeps the global ordering counters identical. In the first snapshot all 25,000 candidates pass and the planner switches to bitmap. In the second all fail and it retains the driver. Both tables have a final prefix of 34,464, the low 16 bits of 100,000.

## Library interface

The [joint module](src/joint.mkt) exports two functions. Their contracts constrain valid dimensions and the returned executor. Cost predictions must never be used as query results.

* `joint::prepare(&a, &b, n, &mut grid, &mut meta)` takes the two sorted posting banks used by this benchmark. Each bank is four arrays of 50,000 packed 64-bit entries. The lower 32 bits hold record IDs. Concatenating the two banks for one active field must give a permutation of 0 through 99,999 in ascending key and ID order. Supply `[0u16; 6144]` and `[0u32; 8]` for the outputs. Use the outputs only on success. The builder checks sizes and rejects out-of-range IDs during multi-field grid construction. It relies on the existing indexes for ordering and uniqueness.
* `joint::plan(&grid, meta, n, cuts, info)` takes only the summary, field count, endpoints and work estimates. It can keep the work winner or choose bitmap (ID 3). An unsupported field count or missing grid keeps the work winner. An invalid work ID selects full scan. No record or posting slice enters the decision. Use the same snapshot and field order used at construction.

The `cuts` array contains four pairs of start and exclusive end ranks. The eight slots in `info` follow the F149 work planner. They store executor ID, rows in partial leaves for an ordinary partition winner, shortest posting count, total posting count, first field count, winning work units, first shortest field ID and size of the intersected row windows. Each count must be consistent with the supplied ranges. The final executor returns the exact bitmap using the original predicates.

## Benchmark files

[Dispatch](dispatch.mkt) selects the paid policies. The shared harness accepts record slices for the F148 sampled control. The joint and independent branches use those records only in subsequent execution. The [grid check](validate.mkt) reconstructs every strip directly in both orientations. The [query audit](audit.mkt) checks all eight result bitmaps, work counts and decisions. These validation passes run offline.

The [wider policy](wide.mkt) prices all eight plans. A separate [higher-order variant](halves/mixture.mkt) adds 2 KiB of counts. The [new data](fresh.mkt) and [independent enumeration](verify.mkt) test the limits of pairs. The [scorer](stats/README.md) compares choices on identical clocks. The [error checker](errors/README.md) compares estimated work with a driver census and reports changes in the faster executor.
