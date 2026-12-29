# F148 · Swapping the order of residual predicates

The [native generator](../../../../crates/kasumi-query/makoto/residual_cost/probe.mkt) creates four pairs of 100,000-row layouts. Within a pair it swaps two fields whose query ranges are always identical. After translating the field domains, this preserves the answer at every row ID, the length of every posting range and the exact sequence of row IDs visited by the shortest-posting driver on the 13 test ranges. It changes how soon a failed candidate can be rejected.

| Late rejection | Early rejection | Active fields | Physical address order | Distinct driver keys | Rows per key |
|---|---|---:|---|---:|---:|
| 12 | 13 | 3 | Consecutive groups of 1,000 by bin | 10,000 | 10 |
| 14 | 15 | 3 | Circulate over 100 bins in packets of 25 | 100 | 1,000 |
| 16 | 17 | 4 | Permuted addresses, coarse driver | 20 | 5,000 |
| 18 | 19 | 4 | A second permutation, fine driver | 10,000 | 10 |

The last two pairs test the concern from [F147](../../ordering/README.md) that long runs of equal keys conceal residual work. They differ in their shuffle seeds and residual values as well as the number of distinct keys. The controlled comparison is **within each pair**.

## Why the lengths agree

Each row has a bin from 0 through 99 and a rank from 0 through 999. Each pair of digits occurs once. The two shuffled datasets alternately add a function of one digit to the other modulo its radix. Each shift is reversible by subtraction.

For a fixed rank, each residual field rotates all 100 bins by a constant amount. The near fields move at most two bins in either direction, and the far field advances 9 through 43 bins. The local key is 100 times the rotated bin plus the rank modulo 100. The driver uses the unrotated bin, with quantization as shown in the table. Add 41,000,000 plus 100,000 times the layout number to active keys and query endpoints.

Queries 1 and 3–14 keep a contiguous range of 5 through 80 bins on the final field. Range boundaries fall on multiples of five bins. This ensures even the coarsest driver returns exactly those bins. Every other predicate extends that range by the same three through eight bins on either side. For a width of *w* bins and padding of *p* bins on each side, the driver visits *L* = 1,000 × *w* rows and every residual range contains 1,000 × (*w* + 2*p*) postings. Each near predicate passes on all *L* candidates. Only the far field can reject any of them. The controls are equality on the driver (0), an out-of-domain range (2) and full coverage (15).

## Expected test counts

The [executor](../../../../crates/kasumi-query/makoto/savings/bench/src/main.mkt) checks fields from the first through the last, including the driver field, and returns at the first failed field. Let *n* count active fields and *H* count matches. Even layouts place the far field immediately before the driver. Odd layouts place it first.

| Order | Field tests in the shortest-posting driver |
|---|---:|
| Late rejection | (*n* − 1)*L* + *H* |
| Early rejection | *L* + (*n* − 1)*H* |
| Tests saved | (*n* − 2)(*L* − *H*) |

These counts describe logical field checks. Actual instruction counts, branch behavior and cache effects can vary. The records have the same addresses and a different field order. Window fitting, partition pruning and other executors may react differently to the swap. The four pairs test generalization on synthetic predicates and do not represent eight independent deployments.

## Independent audit

The [native row enumerator](../../../../crates/kasumi-query/makoto/residual_cost/verify.mkt) uses the generator and counts each field's in-range rows even after the first failed test. It checks all per-key frequencies, the field swap and domain translation at each address, paired driver membership and paired acceptance. On the 13 test ranges it also checks the posting lengths and both stage formulas per candidate and in aggregate. Its `stages` output includes the first check on every driver row. To compare with a counter for checks after the first field, subtract `driver_length`.
