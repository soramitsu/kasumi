# Eight-seed sampling

[Kasumi's grouped run collector](../../src/group_counts/runs.rs)
tries to save document reads by counting adjacent members of the same
group. With more than eight matches it keeps a sample of the first eight
seeds. A run of two or more IDs ends sampling immediately. If all eight
seeds stand alone, Kasumi visits the remaining documents in global ID
order and skips the saved IDs.

Under `makoto-counts`, [the binding](../../src/group_counts/runs/sample.rs)
uses these [Makoto functions](src/sample.mkt).

| Function | Decision |
| --- | --- |
| `start(matched)` | Enable sampling exactly when more than eight IDs matched. |
| `record(len, run)` | Return the new length for a singleton with space left. Return zero to stop. |
| `full(len)` | Return 1 exactly at eight saved IDs. |

The caller writes a borrowed ID to the previous length only on a
successful increment. A stop leaves the partial sample intact and
prevents any later write. Every real run includes a seed, so it is
positive. The [specification](src/sample.spec.mkt) also defines zero
and out-of-range lengths for the raw interface.

## Checks

The native `makoto-linear/4` checker replayed 49 obligations. All 18
examples passed. Regeneration rejects eight mutations, verifies the
release, repeats the locked build and compares [inline Rust](inline.rs)
and [C](sample.c) byte for byte.

The [Lean proof](../../../../verification/lean/Kasumi/GroupSample.lean)
checks the sample slots, written IDs and unread suffix for a stream of
seed IDs and positive run lengths. It establishes the fallback condition
and the safety of subtracting eight. The [source check](../../../../verification/lean/scripts/group_sample.py)
ties those decisions to the call sites. The proof takes the run stream as
input. Rust still sorts borrowed IDs, requests the ordered candidate
iterator and performs the merge.

[Scalar tests](../../src/group_counts/runs/sample/kernels.rs) compare
all 256 hit patterns for the first eight seeds against the original loop.
[Walk tests](../../src/group_counts/runs/probes.rs) inspect saved IDs and
posting boundaries. [Complete queries](../../src/group_counts/makoto/ordered_pages/sample.rs)
check the order of reads, candidate limits and results against a
document scan. See [the benchmark tables](../../../../benchmarks/makoto-port/README.md#eight-seed-sampling).

With the [Makoto tools](../README.md#reproduce) on the path, run from the
Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --sample
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib sample
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py --sample
python3 -B benchmarks/makoto-port/summarize.py --sample-replay
```
