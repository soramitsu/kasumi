# F144 · Learning when to sample index locality

[Measurements](../../../../benchmarks/learned-scan/gate/README.md) · [Build and replay](../../../../benchmarks/learned-scan/gate/reproduce.md) · [Locality model](../scatter/README.md)

The [native benchmark](bench/src/main.mkt) chooses among four ways of planning an inclusive numeric range query. A small decision tree chooses how much planning to do before executing one of the existing eight exact access paths. The prototype runs on an immutable 100,000-row snapshot with one to four active fields. It has no server or Rust changes.

## Planner

1. `bounds` binary-searches each sorted posting list once for its lower and upper cuts. All four policies reuse the same cuts throughout planning. Executing an index plan includes its own searches.
2. The gate calls `context` before sampling. It counts partial and fully covered blocks at positions 8, 24, …, 120 of the 128 equal-size partition summaries. It sees neither base rows nor adjacent posting IDs. Array positions 0–7 are the shortest list length, total length, first length, number of fields, partial blocks, covered blocks, balance and scaled length. Balance equals 1,000 times field count times shortest length divided by total length, or zero for an empty total. Scaled length divides the shortest length by the larger of one and the partial count. All divisions round down.
3. [decision::decide](src/decision.mkt) traverses up to three binary splits. The [contract](src/decision.spec.mkt) specifies the direction of each split and bounds the returned action. Each row contains a coordinate, an inclusive threshold and the best action at that node. Coordinate 8 marks a leaf. The left child of node i is at 2i + 1, the right child at 2i + 2. Invalid leaves or excessive depth select work counts. The 15 × 3 array of u32 values takes 180 logical bytes.
4. `routed` executes the chosen branch. Only action 0 calls `sample_ids`. All six policies use the same unmodified row filters and exact output masks.

| Action | Planning performed |
|---:|---|
| 0 | Read up to 16 adjacent posting pairs per field and price all eight plans with F143's locality model. |
| 1 | Use F143's matched model that ignores addresses. |
| 2 | Bypass further planning. Use the covering index for a single field or the shortest list with residual predicates for multiple fields. |
| 3 | Use the original work-count rule, counting reads, postings and one unit per 64 directly covered IDs rounded up. |

**Policy and action IDs serve different purposes.** Policy 2 in `routed` invokes the gate. Action 2 from the gate takes the direct shortcut. Policies 0, 1 and 3 select their corresponding action without the gate. Policies 4 and 5 run separately trained trees excluding action 2 and action 0 respectively. The [score report](score/src/main.mkt) uses its own method numbers, grouped by the columns of the choices file.

## Training

[Calibration](bench/train.mkt) measures the four forced routes including planning and execution. It generates separate data for gate training. The [trainer](fit/src/main.mkt) checks the reported batch statistics, order and feature agreement. It searches all observed thresholds for each feature using the sum of clipped relative latency losses. Only a cheaper split can replace a leaf. The [frozen fit](../../../../benchmarks/learned-scan/gate/trained.mkt) includes two controls trained on the same data. The two F143 cost models stay fixed.

## Tests and timing

The benchmark audits all eight masks and work counts and verifies that each gate chooses the executor associated with its action. The [matched runs](bench/pair.mkt) time selection, execution and consumption of every output word. They validate both the answer bitmap and the paired digests. Timing accuracy and optimality are empirical. Proof replay applies to the written contracts and program safety obligations.

## Optional stopping rule

The [interval check](bench/screen.mkt) computes conservative bounds on all still-possible completions of the locality sample. It reads the next four pairs per field only if more observations might change the winning plan. The method relies on the coefficient order of the frozen F143 models. The benchmark treats an unsupported ordering as a failed check. See the [derivation](../../../../benchmarks/learned-scan/gate/method.md) and [planner-only timing code](bench/decisiontime.mkt). These checks are independent of the primary paired measurements.

The [three-run analysis](aggregate/src/main.mkt) rechecks timing summaries against raw batch tuples. The [diagnostic](score/check.mkt) measures which winning executor choices can be reached through the four available routes on each panel.
