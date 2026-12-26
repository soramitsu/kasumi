# Direct IN classification

When grouped counts use a small dictionary, [`classify_in`](../../src/group_counts.rs)
can classify each input posting separately. With `makoto-counts`, the
[binding](../../src/group_counts/intake.rs) calls two [Makoto decisions](src/intake.mkt)
before it reads the first operand.

| Decision | When it accepts |
| --- | --- |
| `operands` | The request contains two through eight raw operands |
| `dictionary` | There are one through eight group values, the filter is scalar and the collection is nonempty |

The [request check](../request/README.md) runs between the operand
bound and field lookup. The dictionary check follows lookup. Array
filters can overlap, so adding counts across their postings could count
one document twice. A failed check returns control to the planner.

The [generated predicate](inline.rs) takes the array flag as a Boolean.
The [compiler comparison](../../../../benchmarks/makoto-port/range.md)
times this entry and the original byte result on the same filters.

Rust validates each operand, skips missing postings and deduplicates by
posting identity. The [tally](../tally/README.md) advances only when
Rust fills a slot. The [later cutoff](../cutoff/README.md) checks the
number of distinct postings and the total match count. For example,
eight operands can name just one existing posting, which passes the
raw bound and fails the distinct count check.

## Reproduce

From the Kasumi root with the [Makoto tools](../README.md#reproduce)
on the path, run the following commands.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --intake
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib intake
python3 -B verification/lean/check.py
```

Regeneration checks 34 [obligations](src/intake.spec.mkt) and 15
examples, rejects six mutations and reproduces the [inline Rust](inline.rs)
and [C](intake.c) files. The [Lean proof](../../../../verification/lean/Kasumi/GroupIntake.lean)
uses supplied lookup results and match counts to check eligibility,
duplicate removal and the eight-slot capacity. The [source checks](../../../../verification/lean/scripts/group_intake.py)
cover the decisions and the host call order.

The [benchmarks](../../../../benchmarks/makoto-port/README.md#direct-in-classification)
compare the scalar decisions, direct classifier and complete requests
against Rust.
