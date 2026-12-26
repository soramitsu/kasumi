# First sort field in the earlier request binding

These [request fixtures](README.md#count-request-and-posting-eligibility)
ran before the [compiler changes](guarded.md). The Rust implementation
used `starts_with`. With the byte exports, Kasumi could either compute
the big-endian word on every request or supply zero without reading the
field when the request had no limit. The [previous suite](before-intake.txt)
uses the second option. Times below are thread CPU nanoseconds per decision.

The [earlier binding](request-eager.patch) always prepared the first
word. The unlimited case measured 0.419 in the [earlier runs](request-eager.txt)
and 1.015 with the early return. Those separate seven-run suites showed
substantial variation. In three of the seven new runs the ratio was
0.657–0.660. Use `--request-eager` to inspect the earlier suite.

A second experiment alternated the [eager](binding-eager.txt) and
[lazy](binding-lazy.txt) builds on just the 72 request cases, reversing
process order every run. The unlimited median ratio moved from
0.383 to 0.659. The direction of the improvement held across
both experiments. The size varied enough that these measurements
cannot establish parity on the unlimited path.

| Run | Eager Rust ns | Eager Makoto ns | Rust / eager | Lazy Rust ns | Lazy Makoto ns | Rust / lazy |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.445 | 1.155 | 0.383 | 0.463 | 0.703 | 0.659 |
| 2 | 0.425 | 1.113 | 0.383 | 1.181 | 1.146 | 1.031 |
| 3 | 1.173 | 3.344 | 0.352 | 0.427 | 0.650 | 0.656 |
| 4 | 1.166 | 8.612 | 0.136 | 0.427 | 0.651 | 0.657 |
| 5 | 1.174 | 3.754 | 0.318 | 0.788 | 0.943 | 0.755 |
| 6 | 0.427 | 1.025 | 0.416 | 1.170 | 1.147 | 1.017 |
| 7 | 1.169 | 3.062 | 0.383 | 0.425 | 0.647 | 0.656 |

Use `--request-binding eager` or `--request-binding lazy` to compare
the two earlier builds. To reproduce, follow the [matched run instructions](guarded.md#reproduce).
Apply [guarded-control.patch](guarded-control.patch) to both copies to
restore the two byte calls, then [request-eager.patch](request-eager.patch)
only to the eager copy. Pass each group of logs to `summarize.py --request`.
