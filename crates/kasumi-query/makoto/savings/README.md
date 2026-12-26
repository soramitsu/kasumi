# Selective overrides for Kasumi numeric ranges

[Results](../../../../benchmarks/learned-scan/savings/README.md) · [How to run](../../../../benchmarks/learned-scan/savings/reproduce.md) · [Work-count equivalence](quick.md) · [Original direct selector](../executor/README.md)

This native Makoto experiment keeps the executor selected by work counts unless a learned alternative clears a measured planning charge. It works on resident, immutable 100,000-row snapshots with one to four inclusive predicates. It does not change the server.

## Online decision

See `select_plan`, `quick`, `challenge` and `proposal` in the [benchmark](bench/src/main.mkt).

1. Compute exact posting bounds. Use `quick` to select the original minimum-work executor. It shares the prediction pass across single and joint windows and stops accumulating partition costs once the partial score rules out winning. Ties favor the lower executor ID.
2. Use the winning executor's estimated opportunity per work unit. If this forecast fails to exceed the fee for this number of predicates, use the work choice immediately.
3. Check the proposal from the learned tree. Keep work on abstention, a duplicate plan or an insufficient expected saving. [The decision contract](src/payoff.spec.mkt) requires strict improvement over the price, including a fallback for invalid alternatives. Timing accuracy and work-count equivalence are separate empirical checks.
4. Run exactly one ordinary executor and return the complete 1,563-word answer bitmap. This decision uses no document bodies, actual results, elapsed time, layout IDs or query numbers.

The [offline fit](bench/fit.mkt) considers all eight executor IDs and a stay action. Its sixteen candidate features include sampled locality. This fit retained only coordinates 2, 9 and 10, which are available from the work calculation. `compact_features` evaluates those three. `compatible` checks this assumption before the benchmark starts. The audit recomputes the full feature vector and compares proposals. A refit using other coordinates needs the full feature calculation or a matching specialization and new prices.

## Programs

* [Benchmark](bench/src/main.mkt) with flags `a`, `b`, `c`, `d` audits original, shifted, spatial and new layouts respectively. Without a flag or with `f`, `u`, `n`, it times the corresponding panel.
* [Price calibration](bench/lean.mkt) and [full feature control](bench/price.mkt) use separate training layouts. The [library](src/payoff.mkt) checks price comparisons and converts predicted rates to nanoseconds.
* The second fit [groups training examples](bench/stratify.mkt) by work winner. Its [selector](bench/price.mkt) uses the full feature cost. A [separate timing run](../../../../benchmarks/learned-scan/savings/retest/paired.csv) tests it on the original eight layouts.
* [Matched streams](bench/pair.mkt) compare four methods. Their IDs in [paired summaries](aggregate/src/main.mkt) are 0 accelerated work, 1 F145, 2 paid overrides and 3 original work. [Isolation](aggregate/isolate.mkt) separately measures accelerating the same choice.
* [Common timing reports](score/src/main.mkt) use different IDs in the order of the choice file. These are 0 paid overrides, 1 F145, 2 F143 sampled, 3 work and 4 zero charge. Only the eight fixed execution columns provide labels.

The [staging instructions](../../../../benchmarks/learned-scan/savings/reproduce.md) assemble the alternate entry points from native source so they all use the same code for planning and execution.
