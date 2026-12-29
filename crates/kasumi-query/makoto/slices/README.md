# A self-organizing bit-sliced index for numeric scans

The newer [online selector](online/README.md) uses sampled locality, packed keys and adaptive equality buckets. Its [head-to-head benchmark](../../../../benchmarks/learned-scan/slices/race/groups/README.md) includes organization on every pass. This page documents the original bit-sliced implementation.

The [native Makoto library](src/planes.mkt) learns from successive range queries over an immutable snapshot. It keeps rows in primary ID order. Each plane holds one bit of a field for every ID. More planes distinguish finer ranges. A fixed pool limits memory, and the queries determine which fields receive it.

[Workloads and results](../../../../benchmarks/learned-scan/slices/README.md) · [Research](../../../../benchmarks/learned-scan/slices/research.md) · [Build and replay](../../../../benchmarks/learned-scan/slices/reproduce.md) · [Contracts](src/planes.spec.mkt)

## Calling the library

Add the `slices` package as a Kamotsu path dependency. Start each snapshot with a zeroed directory. Pass the same directory and pool on each subsequent call.

~~~makoto
let rows = [[8u32, 4, 0, 0], [2, 5, 0, 0], [7, 8, 0, 0]];
let mut state = [[0u32; 40]; 4];
let mut pool = [[0u64; 1563]; 8];
let mut mask = [0u64; 1];
let mut work = [0u64; 4];
let q = [7u32, 8, 4, 8, 0, 0, 0, 0];
let ok = planes::select(&rows, &rows[0..0], 2, q, &mut state, &mut pool, &mut mask, &mut work);
// On success mask[0] == 5. IDs 0 and 2 qualify.
~~~

* The two banks contain up to 50,000 rows each. Their concatenation contains 1–100,000 dense live IDs starting at 0. The first `n` fields are complete unsigned 32-bit integers, with `1 <= n <= 4`. Pass paired inclusive lower and upper bounds. Use `[0, 4294967295]` to leave an axis unrestricted. An inverted range is empty.
* Provide 0–128 planes. Each reserves 1,563 words, even for smaller snapshots. Provide exactly `ceil(rows / 64)` output words. Bit `id % 64` of word `id / 64` gives membership. Padding is zero. Work counters reset on each call and report predicate row visits, additional row visits for construction, resident planes after processing, and evicted planes.
* A false return requests a safe fallback. Discard output and reset state. The directory checks row count, field count and pool size on reuse. It cannot detect content changes of the same size. Reset it on any change to values, row order, visibility, field definitions or pool ownership. Backing words can be reused because construction overwrites every live word before publishing a slot.
* Access is exclusive. The caller owns snapshot binding and synchronization. Only the stated positive conjunction is covered. Other predicates and document visibility require their own checks. This standalone package is outside the Rust planner, the offline selector and the generated Cargo kernels.

## What changes with use

1. **First query.** Scan once to answer it and collect exact extrema. With at least 192 rows, take 192 evenly spaced observations during that pass. Use the median minimum and median maximum of three interleaved groups to estimate a central band. If its positive width is at most one eighth of the full span, add one eighth of its width plus one at each edge, clipped to the real domain. Otherwise use the full span. This heuristic limits the influence of a few distant points. The full extrema still govern whole-field decisions.
2. **First useful prefix.** For a query where no restrictive field has any bits, start with the first restrictive field and use its new planes immediately. Otherwise run the current index first. Fields fully covered by the query accumulate idle counts. Fields that restrict it reset their count.
3. **Refinement.** If any rows still require inspection, prefer the refinable field with the most uncertain IDs, counting that field's boundary bins before intersection. Ties favor the earlier field. At most one pass over one field can run per query. It requests the pool size divided by the current number of restrictive fields, rounded down and clamped to 1–16 bits, subject to remaining width and available slots. A byte transpose builds up to sixteen planes together.
4. **Replacement.** First use free slots. When full, take the lowest precision bit from the longest idle field if it has been unrestricted for at least three calls. Dropping a suffix leaves a valid shorter prefix. Continually active fields keep their allocations. This can leave a new field underrepresented when the old fields also stay active. The model has no future queries, training labels, stored answers or timing feedback.

## Exactness

Projection clamps a value into the central band and subtracts its lower bound. This map is monotone. A prefix of its binary representation therefore denotes a contiguous interval of possible original values. Its outermost bins may include an entire clipped tail. Exact global extrema handle disjoint and fully covered fields.

For each remaining field the code tests both `x >= lower` and `x > upper` in parallel over 64 IDs. It starts with optimistic and pessimistic assumptions about the missing suffix. A bound aligned to a bin edge can resolve both assumptions immediately. A bound crossing a clipped tail leaves that bin uncertain, even at full precision. Each more significant bit overrides a lower-bit comparison on disagreement and preserves it on a tie. The strict comparison at the upper edge avoids adding one to a maximum unsigned integer.

Intersect all possible masks and all certain masks separately. Every true hit is possible, and every certain hit satisfies the conjunction. Verify the difference using the original values. The argument assumes that the directory and plane words describe the same complete snapshot. Sampling accuracy affects work only.

## Costs and checks

The directory is 640 bytes and the reserved pool is `12,504 × capacity` bytes. A 40-plane pool plus directory costs 500,800 bytes. A 16-plane pool costs 200,704 bytes with its directory. The caller supplies the result and counters. The query uses a possible mask and four comparison masks as scratch. For N rows and B consulted planes, selection costs O((B + n) × ceil(N / 64) + ambiguous rows × n), plus at most one O(N) construction pass. Zero planes permit exact checking without acceleration.

The [native tests](checks/src/main.mkt) compare entire bitmaps against a separate evaluator. They cover every combination of four pairs of endpoints from 0–3, all 129 budgets, non-word-aligned banks, extreme values, partial prefixes, clipped edges, changes in field demand and invalid capacities. The [Covertype check](cover/src/main.mkt) exercises a separate real-data source. Makoto checks arithmetic, bounds, termination and the declared contracts. End-to-end membership and the policy's effectiveness are tested empirically.
