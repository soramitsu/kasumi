# F147 · Four matched pairs of physical orders

F146 found that switching to a bitmap helped on one shuffled query. This control asks whether savings carry over to four new kinds of data when the same logical records move to new addresses. The layouts were fixed before timing. Each has 100,000 records, with local integer values from 0 through 9,999. To separate snapshots, add 22,000,000 plus 100,000 times the layout number to every active coordinate and query endpoint.

| Original | Shuffled | Fields | Records in original order |
|---|---|---:|---|
| 12 | 13 | 3 | A raster of 200 strips with 500 positions each. Traversal reverses on alternate strips. Intensity averages the two scaled coordinates and an independent draw. |
| 14 | 15 | 4 | Eight interleaved devices. The readings use a staggered cyclic counter, while age and time advance together. A fourth field varies independently. |
| 16 | 17 | 3 | Three streams of plateaus. The fields change at multiples of 221, 517 and 73 rows respectively. |
| 18 | 19 | 4 | A cycle of twenty lanes with 25 readings per packet. A tag identifies the lane, a counter wraps at a lane-dependent phase and a score follows the counter with noise. |

Each odd layout takes its records from the preceding even layout. Split the physical ID into digits of radix 100 and 1,000. Alternately shift one digit by a function of the other four times, reducing each digit modulo its radix. Each pair uses a different seed. Subtracting these shifts in reverse order gives the original address. This preserves all tuples and multiplicities after translating coordinates. Addresses, output bitmap positions, index windows and partition summaries can change together. The comparison measures the combined effect of reordering.

Each pair shares 16 predicates. Query 0 tests equality on the first field, query 1 uses narrow ranges, query 2 is outside the domain and query 15 covers all records. Queries 3–12 vary both the widths and the fields constrained, including first-only and last-only ranges. Queries 13–14 span most of each domain.

## Checks

The native pair verifier inverted all 400,000 shuffled addresses and compared every active field of each corresponding tuple. It also checked all 64 pairs of query bounds. The F142 full-scan checker independently checked endpoint order, predicate uniqueness and both empty and full controls. The local builds replayed 198 and 178 proof obligations respectively. The successful executions establish these checks for the supplied data.

These are the layout number, counts for queries 0–15 and their sum. Every paired count agrees.

~~~text
12,200,0,0,498,15000,5788,43062,7443,33200,12606,12955,8924,19812,45450,81177,100000 total 386115
13,200,0,0,498,15000,5788,43062,7443,33200,12606,12955,8924,19812,45450,81177,100000 total 386115
14,16,0,0,4234,14816,6177,26674,3721,33296,12964,8108,6241,14251,38889,80297,100000 total 349684
15,16,0,0,4234,14816,6177,26674,3721,33296,12964,8108,6241,14251,38889,80297,100000 total 349684
16,0,0,0,3869,15470,2613,26353,2940,33592,8097,5923,6996,10643,32271,76209,100000 total 324976
17,0,0,0,3869,15470,2613,26353,2940,33592,8097,5923,6996,10643,32271,76209,100000 total 324976
18,7,0,0,1834,14847,2029,37356,1294,33278,5793,3989,5213,8166,27953,73066,100000 total 314825
19,7,0,0,1834,14847,2029,37356,1294,33278,5793,3989,5213,8166,27953,73066,100000 total 314825
~~~
