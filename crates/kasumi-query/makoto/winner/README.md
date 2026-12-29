# Winner counting and early stopping

With `makoto-counts` enabled, [`CountRank::whole_prefix`](../../src/group_counts.rs)
uses the [whole-collection bounds](../bounds/README.md) to find the best
possible posting length. If the bounds coincide, the first page in tie
order suffices. Otherwise Kasumi inspects at most one posting per 32
groups, capped at 64. It skips the probe when the requested page cannot
fit in that allowance.

The [Makoto function](src/winner.mkt) takes the number of winners so far,
the current posting length, the best possible length and the page limit.
It writes the updated count and returns one exactly when a matching
posting fills the page. A mismatch, empty page or already full page leaves
the count unchanged and returns zero. The [Rust reference](../../src/group_counts/winner.rs)
assumes a live probe with fewer winners than the limit.

For a sequence of postings, Makoto also generates an
[active counter](inline.rs). Its constructor checks the count against the
limit once. Private fields prevent callers from constructing a full counter.
Each step returns the updated count and either the next active state or
`None` when the page fills. Starting from zero, an increment is safe even
at the maximum limit. The [matched comparison](../../../../benchmarks/makoto-port/counter.md)
uses the same states and calls the original all-input function in the
control build.

Rust visits keys in the requested tie order and checks cancellation
before each step. On success it returns the number of keys visited,
including any intervening misses. Later ties cannot displace a winner.
If the bound is unattainable or too few winners appear, the collector
falls back to ranking the postings.

## Verification and reproduction

Use the [Makoto toolchain](../README.md#reproduce) from the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --winner
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib winner
python3 -B verification/lean/check.py
```

Regeneration checks 33 [native obligations](src/winner.spec.mkt) and
12 examples, rejects six altered implementations, verifies the release
and locked rebuild, and compares [inline Rust](inline.rs) and [C](winner.c)
byte for byte. The [Lean proof](../../../../verification/lean/Kasumi/GroupWinner.lean)
and [source checks](../../../../verification/lean/scripts/group_winner.py)
cover the step, earliest successful prefix, misses at the cap and the
order of winners. The ranking result assumes valid metadata, a positive
limit and successful iteration in tie order.

The [differential tests](../../src/group_counts/winner/kernels.rs) cover
all 2,080 live count and limit pairs through 64, completed pages and
word extremes. The [benchmarks](../../../../benchmarks/makoto-port/README.md#winner-counting-and-early-stopping)
also compare bounded probes and complete queries with Rust.
