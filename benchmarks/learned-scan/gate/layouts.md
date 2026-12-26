# F144 independent layouts

This second test panel reuses the eight scenario numbers and active field counts for file compatibility. Each case has 100,000 dense IDs. Its local integer coordinates run from 0 to 9,999, translated by 8,000,000 + 100,000 times the scenario number. All active domains are disjoint from the F142 and F143 training and test domains.

| Case | Fields | Distribution |
|---|---:|---|
| 12 | 1 | Ordered values at three rates of 25, 5 and 10 rows per tick. |
| 13 | 3 | A shuffled 10 × 10 × 10 grid with 100 rows per cell and different within-cell strides on each axis. |
| 14 | 2 | A forward clock and a delayed copy, with about one in eleven copies replaced by dispersed ticks. |
| 15 | 2 | A clock repeating for 250 sensors, with a separate small value band per sensor. |
| 16 | 1 | Dispersed ticks with a popular value at 5,200 on roughly 28% of rows. |
| 17 | 4 | A shuffled clock, a delayed copy, a dispersed field and a coarsely quantized dispersed field. |
| 18 | 4 | The same tuples as case 17 in primary clock order, after translating the domain. |
| 19 | 3 | Dispersed values with a central concentration, a uniform-looking field and 80 discrete levels. |

Cases 17 and 18 hold the logical multiset and local bounds fixed. Case 17 permutes the two mixed-radix ID digits by four modular translations, each determined only by the other digit. Undoing them in reverse order recovers the original ID. This changes the ordering of physical rows, including their learned summaries and partitions. The two workloads form one matched comparison.

Each case has 16 distinct inclusive queries. Query 0 asks for equality on all fields. Queries 1, 4 and 11 filter only the first field, while 3 filters only the last. Query 6 narrows the second field when present. Queries 8 and 10 use offset ranges, and the remaining in-domain queries span equal ranges on all fields. Query 2 is empty by construction and 15 covers all rows. The bounds depend only on query index, arity and domain translation. The independent F142 full-scan fixture checker verified distinct predicates, ordered endpoints, both controls and equal answer counts for cases 17 and 18.
