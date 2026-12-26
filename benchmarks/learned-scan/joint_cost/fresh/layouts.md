# F150 · Equal pair histograms with different residual work

[F149](../../independent/depend/layouts.md) held individual field distributions fixed. This [native panel](../../../../crates/kasumi-query/makoto/joint_cost/fresh.mkt) holds **every two-field value histogram** fixed within a pair. Four-field layouts even share every three-field histogram. The last field drives each targeted query. Its ordered record IDs agree across the two layouts.

| Layouts | Fields | Rows per tile | Copies of each key | Driver multiplier |
|---|---:|---:|---:|---:|
| 12 and 13 | 3 | 4 | 2 | 1 |
| 14 and 15 | 3 | 4 | 2 | 19,997 |
| 16 and 17 | 4 | 8 | 4 | 4,167 |
| 18 and 19 | 4 | 8 | 4 | 73 |

## Construction

Subtract the layout offset 71,000,000 + 100,000 × layout from each active field and query endpoint before comparing partners. Partition the 100,000 record IDs into consecutive tiles. Within a tile each field has two local keys, one in each half of the domain. If *c* is the copy count, the lower key is *c* × tile ID × multiplier modulo 50,000. The upper key adds 50,000. The residual multipliers are 41, 167 and, for four fields, 503. All multipliers are coprime to the tile count, so no two tiles share a key in any field.

Represent each key by the bit selecting its half. In even layouts each tile contains every even-parity bit vector exactly once. In odd layouts the penultimate field flips its bit, with one exception below. A deterministic rotation of the rows within each tile is common to both partners.

Dropping any one field leaves every possible assignment of the other bits exactly once, since the missing bit completes the required parity. This proves equality of all proper projections of the exact key tuples. Each posting stays in the same physical tile even when ties are broken by record ID. Consequently the sequences of posting IDs after integer division by 64 or 1,024 also agree.

## Rank bins and ties

The 32 equal rank bins have 3,125 positions each. A key's tied postings may straddle a bin boundary. Whenever any active field's tie group crosses such a boundary, both layouts retain the entire even tile. Every remaining key belongs to one rank bin, making the pair histograms identical for all 32-bin rank pairs and their coarsenings. This argument covers histograms of field values and rank bins. An index retaining finer within-tile order or complete row tuples can distinguish the partners.

## Queries

Queries 1 and 3–14 select one half of each residual field and a strictly shorter prefix of one driver half. The driver lengths range from 3,072 to 48,124, always divisible by *c*. Each targeted combination of halves has even parity. Each even layout therefore returns one hit per selected tile. Its partner returns hits only on the preserved boundary tiles. Queries 0, 2 and 15 check driver equality, an empty driver range and full coverage.

With *L* driver entries and *H* matching rows, the exact logical predicate counts are

| Active fields | Checks | Even hits |
|---|---|---|
| Three | *L* + *L*/2 + *H* | *L*/2 |
| Four | *L* + *L*/2 + *L*/4 + *H* | *L*/4 |

For query 8 the driver visits 21,876 rows in every layout. Layouts 12 and 13 return 10,938 and 10 hits. Layouts 16 and 17 return 5,469 and 21 hits despite identical three-field projections.

The driver predicate is checked last. Each earlier proper subset of predicates survives equally often on both sides. Only the number reaching that last check differs. Any predictor assigning the same hit estimate to both partners incurs a combined absolute error at least as large as their hit-count difference. The same bound applies to predicate counts. This says nothing conclusive about which executor runs fastest.

The [independent native checker](../../../../crates/kasumi-query/makoto/joint_cost/verify.mkt) validates the per-field tile permutations, exhaustive projected bit vectors, rank boundaries and unchanged driver IDs. It directly scans each query to check posting lengths, logical work and returned counts without using any executor code.
