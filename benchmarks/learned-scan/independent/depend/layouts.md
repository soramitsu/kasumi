# F149 · Same field distributions, different residual costs

The [native generator](../../../../crates/kasumi-query/makoto/independent/depend.mkt) creates four pairs of 100,000-row layouts. A pair shares the complete per-field histograms, every posting transition measured at 64 and 1,024 rows and the last field's exact posting order. Reflecting the first field changes how often it accepts rows from the last field. This tests the independence assumption in F148's cheaper estimate.

| Aligned | Reflected | Active fields | Driver stride in tiles, modulo 3,125 |
|---|---|---:|---:|
| 12 | 13 | 3 | 1 |
| 14 | 15 | 3 | 3 |
| 16 | 17 | 4 | 1,103 |
| 18 | 19 | 4 | 2 |

## What stays fixed

Divide consecutive record IDs into 3,125 tiles of 32 rows. Each tile contains one copy of each driver bin from 0 through 31 in a rotated order. Each residual field shifts the driver bin by −1, 0 or 1 modulo 32 using its own draw per tile. Odd layouts also replace the first field's shifted bin *b* by 31 − *b*.

The local key is 3,125 times the bin plus a field-specific permutation of the tile number. Each permutation multiplies the tile number by a constant coprime to 3,125 and takes the remainder modulo 3,125. The table gives the inverse multipliers for the driver. Add 61,000,000 plus 100,000 times the scenario number to all active fields and query bounds.

Every field has every local key from 0 through 99,999 exactly once. Each key stays in the same physical tile across partners, so even the sequences of posting IDs divided by 64 or 1,024 agree after integer division. The first field's exact row IDs within a tile can differ. All other fields agree at every address after removing the domain offsets.

## What changes

Queries 1 and 3–14 take *w* consecutive bins of the last field. Each residual interval extends this range by *p* bins on both sides. The driver is uniquely shortest with *L* = 3,125 × *w* rows. A marginal estimate assigns each residual pass probability (*w* + 2*p*) / 32 on either layout.

For example, query 1 selects driver bin 4 and residual bins 2 through 6. The aligned first field takes values in bins 3 through 5 on those 3,125 rows. The reflected field takes values in bins 26 through 28. Identical marginal estimates give actual pass rates of 100% and 0%.

With *n* active fields, the shortest-posting executor checks all *n* predicates on every aligned candidate. On the reflected partner it rejects every miss on the first field. For *H* reflected hits the logical test totals are *nL* and *L* + (*n* − 1)*H*. Result writes also vary. Timings can reflect branch behavior, result size and other planner inputs. These pairs isolate a limitation of the marginal estimates alone.

Controls use equality on the driver (0), an out-of-domain driver range (2) and full coverage (15). The [native row audit](../../../../crates/kasumi-query/makoto/independent/verify.mkt) checks the bijections, matching physical tiles, domain translations, unchanged driver rows, equal per-field posting lengths and rejection behavior. It scans both partners directly to emit the 128 reference hit counts. The checker is separate from planning and uses no executor code.
