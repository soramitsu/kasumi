# F145 independent test layouts

These eight synthetic layouts reuse the F144 field counts and IDs 0 through 99,999. Each active coordinate is a local integer tick from 0 through 9,999 plus 12,000,000 + 100,000 times the layout number. The eight numeric domains start at 13.2M through 13.9M and are disjoint from earlier panels. The generator uses the deterministic `other_draw` function from F142 with fresh seeds. No executor measurements, plan choices or returned row counts were used to set the distributions or bounds.

| Layout | Fields | Data generation |
|---|---:|---|
| 12 | 1 | Append log of 200 batches of 500 rows. The first 16 to 76 rows in each batch use timestamps from up to five batches earlier. |
| 13 | 3 | Two dispersed routes. Roughly 73% follow an increasing relation between the first two fields, the rest a decreasing one. The fee usually depends on the route and shared noise, with occasional overrides. |
| 14 | 2 | Fifty ordered price tiers with 2,000 rows each, scattered prices within a tier and a noisy quadratic score rounded down to a multiple of 100. |
| 15 | 2 | An advancing clock interleaves eight queues whose depths cycle at different rates and offsets. |
| 16 | 1 | A squared random draw rounded down to a multiple of 20. Every 2,500 rows, a reset forces 480 consecutive zeros. |
| 17 | 4 | A shuffled set of spatial measurements from 100 tiles of 1,000 records each. The reading averages the two coordinates and noise. A device category takes one of 20 levels. |
| 18 | 4 | The same set in tile order, with scattered positions within each tile. |
| 19 | 3 | A shared load per burst of 64 consecutive events, with two measurements each averaging the load with a separate draw. |

Layouts 17 and 18 are one matched comparison. The shuffle represents an ID as three digits in radices 50, 40 and 50. Each step adds a function of the other two digits to one digit modulo its radix. Subtracting in reverse order gives an inverse. Every logical tuple therefore occurs with the same multiplicity in the two orders after translating coordinates. The physical order can change window summaries, partitions and posting addresses.

Each layout has 16 distinct inclusive predicates. Queries 0 and 1 test equality on the first field and all fields respectively. Queries 4 and 11 constrain the first field, while 3 and 7 constrain the last. Queries 6, 8, 9 and 10 use asymmetric ranges when multiple fields are active. Queries 5 and 12 through 14 use common bounds on all active fields. Query 2 lies above the entire domain. Query 15 spans the full domain.

## Independent count check

The F142 native full-scan checker built with 208 accepted proof obligations. It verified endpoint order, predicate uniqueness within each layout, and the empty and full controls. The output below gives the layout number, counts for queries 0 through 15 and their sum. All 16 counts agree across the matched pair. This checks the fixtures independently of plan selection.

```text
12,10,10,0,247,1163,4096,12807,24167,34931,40174,49700,62044,76302,90852,98580,100000 total 595083
13,11,0,0,319,1049,551,6,42657,4276,2977,24704,61997,75211,89542,98471,100000 total 501771
14,12,0,0,0,1125,334,0,39437,20652,1579,17473,62018,70474,87431,98573,100000 total 499108
15,10,0,0,216,1100,113,1163,24499,9168,1300,26626,62010,58133,83171,97292,100000 total 464801
16,22793,105,0,109,509,2358,17900,14446,15693,26807,36000,32641,47923,56975,99432,100000 total 473691
17,15,0,0,0,1117,0,0,24855,2282,440,11382,61990,43711,74647,97141,100000 total 417580
18,15,0,0,0,1117,0,0,24855,2282,440,11382,61990,43711,74647,97141,100000 total 417580
19,0,0,0,306,704,26,0,42988,10617,1614,22674,64512,74844,90643,98584,100000 total 507512
```
