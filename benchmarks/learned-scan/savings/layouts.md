# F146 independent test layouts

Each layout has 100,000 row IDs. The active coordinates are integer ticks from 0 through 9,999, translated by 16,000,000 plus 100,000 times the layout number. The domains begin at 17.2M through 17.9M and are disjoint from earlier calibration and test panels. The generator uses the deterministic F142 draw function with new seeds. All layouts and predicates were specified before measuring any plans or counting results on this panel.

| Layout | Fields | Records in physical order |
|---|---:|---|
| 12 | 1 | Twenty-five sequential uploads of 4,000 timestamps. Each tick occurs ten times. Every other upload is reversed. |
| 13 | 3 | A hundred days of 1,000 orders from forty vendors. Volume averages the scaled vendor and day numbers with noise. Each lot size comes from a separate draw. |
| 14 | 2 | An increasing clock and a noisy linear trend. Every 250 ticks the noise range switches between 0–1,599 and 401–2,000. |
| 15 | 2 | One increasing run on even ticks and one decreasing run on odd ticks. They have five and fifteen records per tick respectively. A folded second field peaks in the middle. |
| 16 | 1 | Scattered values concentrated in the bottom and top 1,200 ticks, with a smaller component across the whole domain. |
| 17 | 4 | Five interleaved meter streams. Each has two records per tick. A stream-dependent phase shifts the tick by multiples of 1,700 modulo 10,000. One reading tracks that phase and another tracks its complement, each with independent noise. A ten-level state changes every 625 ticks. |
| 18 | 4 | The same logical meter records as 17 in shuffled order. |
| 19 | 3 | Two fields are constant during runs of 128 and 375 rows respectively. A third field averages the first, twice the second and a separate draw. |

For the paired comparison, write each row ID as a low digit modulo 250 and a high digit modulo 400. Four alternating steps shift one digit by a function of the other, wrapping at each digit's modulus. Subtracting the shifts in reverse order restores the ID. Therefore the shuffle preserves every tuple with its multiplicity after removing the domain offsets. Both layouts use the same local predicates.

Queries 0 and 1 test equality on the first field and on all fields respectively. Query 2 is outside the domain. Queries 3 and 7 constrain the final field, while 5 and 10 constrain the first field. Queries 4, 6, 8, 9 and 11 use asymmetric bounds when there are multiple fields. Queries 12 through 14 use the same interval on each field. Query 15 spans the full domain.

## Independent enumeration

The native F142 full-scan checker passed 191 proof obligations. It checked the endpoints and uniqueness of all 16 predicates per layout, tested the empty and full controls and counted matches by row. Each line gives the layout, counts for queries 0 through 15 and total matches across queries. The interleaved and shuffled copies agree for every query, including 4,585 matches for query 8 and 3,981 for query 9.

```text
12,10,10,0,170,1690,5920,7980,14790,25810,43410,51830,62780,76240,86290,99300,100000 total 576230
13,2571,0,0,154,41,5056,2825,14900,11201,14340,52760,2467,58532,73671,96893,100000 total 435411
14,10,1,0,97,1690,5920,7980,18368,25810,31661,51830,5002,75808,86124,99299,100000 total 509600
15,5,0,0,160,1685,5920,7980,14800,14715,11865,51825,2640,66560,81220,99015,100000 total 458390
16,0,2,0,675,237,912,1173,2183,3880,6542,28944,9400,37705,48429,97116,100000 total 337198
17,10,0,0,0,30,5920,832,10000,4585,3981,51830,3899,47089,64534,89396,100000 total 382106
18,10,0,0,0,30,5920,832,10000,4585,3981,51830,3899,47089,64534,89396,100000 total 382106
19,0,0,0,22,20,5888,4079,28018,4839,15750,51584,4759,56378,73326,98363,100000 total 443026
```
