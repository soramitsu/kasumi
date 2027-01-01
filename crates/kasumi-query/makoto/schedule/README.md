# Posting run scheduling

With `makoto-counts`, [the run collector](../../src/group_counts/runs.rs)
uses three [Makoto operations](src/schedule.mkt). The Rust
[binding](../../src/group_counts/runs/schedule.rs) owns the counter,
posting iterator and dictionary lookup.

| Operation | Contract |
| --- | --- |
| `probe(q)` | Return 1 exactly when `q` is a nonzero power of two. |
| `advance(q, run)` | If the seed stands alone, increment `q` with saturation. Otherwise return 1. |
| `seed(tail)` | Add one to the verified tail length, modulo 2⁶⁴. |

One schedule starts at 1 and spans the selected filter postings.
A seed with no next ID costs no opportunity. After two misses, the
third opportunity skips the lookup even when the next ID would match.
The fourth can probe again. A hit immediately resets the schedule.
The first nonmember stays in the iterator for the next document read.

The seed has already left the posting when `matching_tail` runs. Even
the largest posting leaves at most 2⁶⁴ − 2 IDs, so the addition is
exact. The [contract](src/schedule.spec.mkt) also defines the raw export
on an input of 2⁶⁴ − 1. Only the raw export tests exercise that case.
The accumulator still checks for overflow before adding a run.

## Checks

The native `makoto-linear/4` checker replayed 56 obligations. All 22
examples passed. Regeneration rejects nine mutations, verifies the
release, checks a locked rebuild and compares [inline Rust](inline.rs)
and [C](schedule.c) with the generated files.

The [Lean proof](../../../../verification/lean/Kasumi/GroupSchedule.lean)
covers an uninterrupted step on a bounded posting. It relates the bit
test to powers of two and proves that the count, pending opportunity,
lookup decision and remaining IDs agree with the Rust model. The
[source check](../../../../verification/lean/scripts/group_schedule.py)
binds the model to the caller. The proof takes the dictionary and
posting observations as inputs. It leaves execution, cancellation,
sampling and query admission to separate tests.

[Scalar tests](../../src/group_counts/runs/schedule/kernels.rs) check
zero through 65,535, every power of two and its neighbours and the top
two unsigned words. [Posting walks](../../src/group_counts/runs/probes.rs)
check the consumed and untouched IDs. [Complete queries](../../src/group_counts/makoto/ordered_pages/schedule.rs)
check exact document reads as well as output, cancellation, group limits
and workspace cleanup.

With the [Makoto tools](../README.md#reproduce) on the path, run from
the Kasumi root. The [benchmark report](../../../../benchmarks/makoto-port/schedule.md)
includes commands for the release timings and the original probe.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --schedule
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib -- schedule probes
python3 -B verification/lean/check.py
python3 -B benchmarks/makoto-port/summarize.py --schedule
```
