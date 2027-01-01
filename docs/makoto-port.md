# Porting Kasumi to Makoto

Kasumi can move deterministic query and storage functions to Makoto now.
Replacing the whole server would require new runtime and library work. Keep
Rust responsible for the running database while checking each port against
the same inputs and failures.

## Implemented components

1. **Learned search.** The optional [learned scan](learned-scan.md) uses
   [Makoto](../crates/kasumi-query/makoto/README.md) for interval arithmetic,
   merge costs and exception decisions. Rust fits the bounds to each
   generation, decodes fields, manages resource limits and checks the final
   predicate. The [benchmark](../benchmarks/learned-scan/README.md) compares
   results, latency and metadata with full scans and a numeric index.
2. **Ordered tuple bounds.** The [Makoto tuple library](../crates/kasumi-query/makoto/tuples/README.md)
   implements field encoding, bound adjustment, byte comparison and
   ordered seek-row checks. Enable `makoto-tuples` for encoding and bounds
   on `kasumi-query`, `kasumi-engine` or `kasumi-server`. The experimental
   `makoto-seek` option additionally selects Makoto byte comparison and
   row checks. Both paths validate strict order for each adjacent pair
   and check the range only at its extrema. Rust still owns
   field projection, row iteration and errors. The original Rust codec
   remains the default and is compiled alongside Makoto for differential
   tests and [component benchmarks](../benchmarks/makoto-port/README.md).
3. **Decimal parsing.** The [Makoto decimal library](../crates/kasumi-query/makoto/decimal/README.md)
   implements the coefficient and scale fast path through 18 digits and the
   input limits for general decimals. Enable `makoto-decimal` on the same
   three crates. Rust retains `BigDecimal`, normalization of general inputs,
   and the original errors. The benchmark separates recognition, limit
   checks and complete parsing, including a workload with 10% fallback.
4. **Exact aggregation.** Enable `makoto-exact` independently on any of the
   three crates. [Makoto 0.2](../crates/kasumi-query/makoto/exact/README.md)
   aligns and adds signed 128-bit coefficients, compares values for extrema
   and computes half-even averages. [Rust](../crates/kasumi-query/src/exact.rs)
   manages aggregate state, nulls, memory charges, arbitrary precision and
   output. The benchmarks cover individual operations, 64-row groups
   and full queries with a common scale, mixed scales and promotion to
   `BigDecimal`. Makoto lowers the two signed overflow guards to a single
   checked addition while preserving the first failed alignment or sum.
5. **Search result ordering.** Enable `makoto-rank` for
   [descending score order and ascending ID ties](../crates/kasumi-query/makoto/rank/README.md).
   Makoto compares the 32-bit representations of scores, including signed
   zeros and NaNs. Rust still applies explicit field sorts. Tantivy computes
   the scores. The benchmarks separate score comparison, ID ties, sorting
   batches of 128 hits and full searches returning 512 hits.
6. **Grouped-count costs.** Enable `makoto-counts` for
   [six cost and eligibility functions](../crates/kasumi-query/makoto/cost/README.md)
   covering bit width, posting intersection strategy, document reads,
   hash probes, packed-set eligibility and ordered work. Rust still walks
   the postings, admits allocations and handles cancellation.
7. **Choosing a grouped-count plan.** The same feature now uses four
   more [Makoto functions](../crates/kasumi-query/makoto/cost/src/cost.mkt)
   to choose an initial plan, consider classification or hashing, bound
   the ordered cost from below and decide when to read documents. When
   estimates overlap, Rust walks posting lengths up to the cutoff and
   sends the observed cost back to Makoto. The
   [six query fixtures](../crates/kasumi-query/src/group_counts/makoto/query_bench.rs)
   compare the plans to a document walk. They cover packed and ordered
   membership, classification, hashing, direct reads and fallback after
   an allocation refusal. Both `makoto-counts` and `makoto-rank` are
   independent and available on the same three crates.
8. **Candidate classification.** Under `makoto-counts`, Makoto estimates
   classification work for one to eight dictionary values, checks whether
   a discount could change the decision and chooses how to search the
   postings. It uses the lengths of the first key and both endpoints,
   plus a separate eligibility check for each short key. The
   [host](../crates/kasumi-query/src/group_counts/classify.rs) checks
   actual shared bytes across every relevant posting, falls back to full
   comparisons for incompatible keys and keeps ownership of IDs, memory
   and cancellation. [Fixtures](../crates/kasumi-query/src/group_counts/makoto/query_bench.rs)
   exercise six ID shapes in lookups, classification and complete queries,
   including disjoint postings and repeated `IN` arguments.
9. **Ordered grouped counts.** Under `makoto-counts`, the
   [run collector](../crates/kasumi-query/src/group_counts/runs.rs) asks
   Makoto when to use string bins, which occurrences to admit immediately,
   how many hits to merge and how to rank tied strings. Missing and null
   retain separate bins. Rust borrows names and reads documents. Unknown
   strings take the ordinary admission path. The [nine queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages.rs)
   check both order directions, partial pages, ties, fallback and budgets.
10. **Ranked posting pages.** The [posting collector](../crates/kasumi-query/src/group_counts.rs)
    now uses Makoto for pruning eligibility, count ordering, whole-collection
    prefix selection and the choice to count, skip or stop when the heap
    is full. Rust owns the posting iterators and heap and verifies actual
    counts. The [six queries](../crates/kasumi-query/src/group_counts/makoto/heap_pages.rs)
    check equal counts, selective filters, probe hits and misses and the
    fallback when a page limit might hide a group-budget error.
11. **Packed membership.** Under `makoto-counts`, the
    [packed library](../crates/kasumi-query/makoto/packed/README.md)
    compacts eight suffix bytes, checks their high bits, sizes the table
    and computes each offset, bit mask, insertion and lookup. The
    [host](../crates/kasumi-query/src/group_counts/packed.rs) checks the
    prefix, width and word bounds and manages storage and cancellation.
    The [Lean proof](../verification/lean/Kasumi/PackedMembership.lean)
    establishes exact membership after successful construction for
    equal-width IDs with a common prefix. The [six queries](../crates/kasumi-query/src/group_counts/makoto/packed_queries.rs)
    compare accepted tables and fallbacks against a document walk.
12. **Classifier ID comparisons.** Under `makoto-counts`, the
    [word library](../crates/kasumi-query/makoto/words/README.md)
    joins overlapping 32-bit chunks and compares either one unsigned
    word or a pair in lexicographic order. The [classifier](../crates/kasumi-query/src/group_counts/classify.rs)
    still checks lengths, validates shared prefixes, loads big-endian
    words and resolves ambiguous comparisons using full string order.
    The [Lean proof](../verification/lean/Kasumi/ClassifierWords.lean)
    connects the word operations to byte order. Tests cover every width
    through 16 bytes, mixed widths, ties and multibyte characters.
    The [eight query fixtures](../crates/kasumi-query/src/group_counts/classify/word_queries.rs)
    compare complete responses with a document walk. Eight-byte probes
    omit the final words because both windows cover the entire ID.
13. **Classifier forward cursors.** Under `makoto-counts`, the
    [cursor library](../crates/kasumi-query/makoto/cursor/README.md)
    decides whether to try an ordered scan, whether the posting is small
    enough, how far to advance per candidate and whether two disjoint
    inputs are large enough to merge. The [Lean proof](../verification/lean/Kasumi/ClassifierCursor.lean)
    covers the 64-candidate threshold, saturated posting limit and exact
    lookahead of 2–32 entries on eligible nonempty postings. Rust checks
    ID ownership and leaves the first unverified candidate for ordinary
    lookup. It manages iterators, memory and cancellation. The
    [classifier runs](../crates/kasumi-query/src/group_counts/classify/cursor_runs.rs)
    check the remaining IDs and the [nine query fixtures](../crates/kasumi-query/src/group_counts/classify/cursor_queries.rs)
    compare complete results with document walks.
14. **Grouped-count cost cutoffs.** Under `makoto-counts`, the
    [cutoff library](../crates/kasumi-query/makoto/cutoff/README.md)
    checks eligibility after `IN` deduplication, computes the remaining
    budget for classification and adds each posting's cost with saturation.
    Rust still converts operands, checks posting identity, applies the
    candidate cap and manages iteration, memory and cancellation. The
    [Lean proof](../verification/lean/Kasumi/GroupCutoff.lean)
    shows that setup fits in 56 steps and that early exit preserves the
    decision of the full walk. The [15 query fixtures](../crates/kasumi-query/src/group_counts/cutoff_queries.rs)
    cover repeated and missing operands, joint counts and skewed posting
    costs on both sides of a tie with document reads or hashing.
15. **Whole-collection count bounds.** Under `makoto-counts`, the
    [bounds library](../crates/kasumi-query/makoto/bounds/README.md)
    counts unordered pairs and recovers the range of posting lengths
    from scalar index metadata. Rust still maintains that metadata and
    owns the index. The [Lean proof](../verification/lean/Kasumi/GroupBounds.lean)
    establishes agreement with Rust, conservative bounds and exact
    floor and ceiling sizes on balanced partitions. The
    [collector](../crates/kasumi-query/src/group_counts/bounds_pages.rs)
    and [query fixtures](../crates/kasumi-query/src/group_counts/bounds_queries.rs)
    share 14 cases, including stale peaks after deletions and groups
    one pair away from a balanced partition.
16. **Winner counting and early stopping.** Under `makoto-counts`,
    [`CountRank::whole_prefix`](../crates/kasumi-query/src/group_counts.rs)
    calls the [winner library](../crates/kasumi-query/makoto/winner/README.md)
    to count each posting that attains the best possible length and
    stop at the last requested winner. Rust owns the iterator, enforces
    the probe cap, chooses tie order and checks cancellation. The
    [Lean proof](../verification/lean/Kasumi/GroupWinner.lean) covers the
    earliest sufficient prefix and later ties. The [probe tests](../crates/kasumi-query/src/group_counts/winner_runs.rs)
    check both sides of the 64-key cap. The [eight requests](../crates/kasumi-query/src/group_counts/winner_queries.rs)
    check winning keys, page sizes, cancellation and budget errors.
17. **Lowest-count heap decisions.** When the prefix cannot settle
    an ascending-count page, [`Fill::whole_lowest`](../crates/kasumi-query/src/group_counts.rs)
    uses [Makoto](../crates/kasumi-query/makoto/lowest/README.md) to stop
    at a cutoff of one and admit only counts strictly below the cutoff.
    Rust maintains the max-heap, borrows keys and checks cancellation
    between the two decisions. The [Lean proof](../verification/lean/Kasumi/GroupLowest.lean)
    covers ties, replacement and stopping for positive posting lengths.
    [Collector tests](../crates/kasumi-query/src/group_counts/lowest_pages.rs)
    verify workspace and cancellation boundaries. The same eight
    [requests](../crates/kasumi-query/src/group_counts/lowest_queries.rs)
    check the planner, response and budget errors in both tie directions.
18. **Heap admission and capacity growth.** After counting a posting,
    [`Fill::top_counts`](../crates/kasumi-query/src/group_counts.rs) uses
    [Makoto](../crates/kasumi-query/makoto/admission/README.md) to ignore
    empty groups, admit new winners, compare full-heap priorities and
    grow capacity up to the page limit. The [Lean proof](../verification/lean/Kasumi/GroupAdmission.lean)
    covers bounded growth and ranking for positive counts reaching
    admission. Rust retains the heap, keys, workspace reservations and
    cancellation checks. The [page tests](../crates/kasumi-query/src/group_counts/admission_pages.rs)
    check sparse results, ties, repeated replacement and allocation
    failure at each growth step. The [query tests](../crates/kasumi-query/src/group_counts/admission_queries.rs)
    compare both count directions against a document walk.
19. **Remaining matches and exhaustion.** In
    [`Fill::top_counts`](../crates/kasumi-query/src/group_counts.rs),
    [Makoto](../crates/kasumi-query/makoto/remaining/README.md) tests
    for exhaustion after cancellation and subtracts each measured
    intersection before heap admission. Skipped postings preserve the
    bound. Both paths reject counts that exceed it. The
    [Lean proof](../verification/lean/Kasumi/GroupRemaining.lean)
    derives the bound for exact intersections on distinct keys with
    one scalar key per candidate. The [page tests](../crates/kasumi-query/src/group_counts/remaining_pages.rs)
    check the exact postings counted, cancellation and failures. The
    [query tests](../crates/kasumi-query/src/group_counts/remaining_queries.rs)
    exercise a late winner after a skip in both tie orders.
20. **Count sort eligibility and tie direction.**
    [`CountRank::from_order`](../crates/kasumi-query/src/group_counts.rs)
    combines the existing size and budget guard with two
    [Makoto decisions](../crates/kasumi-query/makoto/direction/README.md).
    The leading key must be a count. Equal counts follow the first
    explicit group sort or ascending group order by default. Rust
    resolves the pointers and iterates over the keys.
    The [Lean proof](../verification/lean/Kasumi/GroupDirection.lean)
    relates the selected directions to the full sort for one scalar
    group field and any number of aliases of the same count. The
    [page tests](../crates/kasumi-query/src/group_counts/direction_pages.rs)
    cover the heap, group-only scan and budget fallback. The
    [query tests](../crates/kasumi-query/src/group_counts/direction_queries.rs)
    check ordering across tied page boundaries and compare both
    directions against a document walk.
21. **Count request and posting eligibility.**
    [`ranks_counts` and `posting_only_counts`](../crates/kasumi-query/src/group_counts.rs)
    now call the [request package](../crates/kasumi-query/makoto/request/README.md).
    The prefix callback only runs for limited requests. It checks the first
    eight bytes of the first field. Missing or short fields fail. Joint counts
    can qualify immediately on cardinality, ordered cost or a selective
    classifier estimate. Rust retains the dictionaries, candidate IDs
    and the decision to inspect ID shape after deferral.
    The [Lean proof](../verification/lean/Kasumi/GroupRequest.lean)
    checks the prefix and decision logic with costs supplied as inputs.
    [Plan tests](../crates/kasumi-query/src/group_counts/request_plans.rs)
    cover equality, one step over budget, unsupported dictionaries and
    saturated costs. [Query tests](../crates/kasumi-query/src/group_counts/request_queries.rs)
    compare joint, deferred, packed and ordered paths with document reads.
22. **Direct IN classification.**
    The [classifier](../crates/kasumi-query/src/group_counts.rs)
    uses [Makoto](../crates/kasumi-query/makoto/intake/README.md) to
    check the raw operand count before rank eligibility and to check
    dictionary size, filter kind and collection size after field lookup.
    Rust retains validation, lookup, deduplication and workspace ownership.
    The [Lean proof](../verification/lean/Kasumi/GroupIntake.lean)
    uses supplied posting identities and counts to check both decisions,
    deduplication, capacity and budget preconditions. [Direct tests](../crates/kasumi-query/src/group_counts/intake_plans.rs)
    cover both array kinds, empty ID roots, repeated operands and
    cancellation order. [Query tests](../crates/kasumi-query/src/group_counts/intake_queries.rs)
    compare direct, post-union and document plans with a document walk.
23. **Distinct postings and match totals.**
    After each successful new posting lookup in
    [`classify_in`](../crates/kasumi-query/src/group_counts.rs),
    the [binding](../crates/kasumi-query/src/group_counts/tally.rs)
    calls [Makoto](../crates/kasumi-query/makoto/tally/README.md)
    to advance the distinct count and add the posting length with saturation.
    Rust retains cancellation, scalar validation, reference identity,
    array writes and budget checks. The [proof](../verification/lean/Kasumi/GroupIntake.lean)
    relates the eight-slot bound and saturated sum to distinct posting
    identities, assuming consistent lookups and 64-bit lengths.
    [Direct tests](../crates/kasumi-query/src/group_counts/intake_plans.rs)
    check repeated operands, full capacity and late errors.
    [Query tests](../crates/kasumi-query/src/group_counts/intake_queries.rs)
    reverse posting order and compare results with a document walk.
24. **Partial histograms and singleton bins.**
    In [`classify_in`](../crates/kasumi-query/src/group_counts.rs)
    the [binding](../crates/kasumi-query/src/group_counts/histogram.rs)
    calls [Makoto](../crates/kasumi-query/makoto/histogram/README.md)
    to add each partial count or increment a matching singleton bin.
    Rust keeps array traversal, group lookup, the two-cursor shortcut,
    workspace and cancellation. The [proof](../verification/lean/Kasumi/GroupHistogram.lean)
    uses the admitted match bound and partial counts bounded by their
    posting lengths to establish exact sums and zero padding. It takes
    group lookup, shortcut and cancellation results as inputs.
    [Classifier fixtures](../crates/kasumi-query/src/group_counts/intake_plans.rs)
    check missing membership and a successful shortcut. [Whole requests](../crates/kasumi-query/src/group_counts/intake_queries.rs)
    exercise reversed operands, skew, singletons and eight groups.
25. **Prefix and remaining candidate bins.**
    The [classifier](../crates/kasumi-query/src/group_counts/classify.rs)
    uses the [histogram operations](../crates/kasumi-query/makoto/histogram/README.md)
    to add a verified prefix and increment the original dictionary
    ordinal of a remaining hit. Rust keeps cursor ownership, lookup,
    move-to-front ordering, cancellation and workspace accounting.
    The [proof](../verification/lean/Kasumi/ClassifierBins.lean) bounds
    contributions by the candidate set or accepted pair length, assuming
    valid ordinals and one observation per unconsumed candidate.
    [Classifier tests](../crates/kasumi-query/src/group_counts/classify/bin_plans.rs)
    cover refused cursors, partial runs and incomplete dictionaries.
    [Query tests](../crates/kasumi-query/src/group_counts/intake_queries/bins.rs)
    check explicit and residual hits, single and paired streams and a
    document walk.
26. **Residual lookup.**
    After a prefix, the [classifier binding](../crates/kasumi-query/src/group_counts/classify/residual.rs)
    uses the [Makoto selector](../crates/kasumi-query/makoto/residual/README.md)
    and the checked histogram sum to decide whether a miss implies a
    hit on the final posting. An absent resident bound, an overflow,
    zero size or an incomplete partition leaves every posting eligible
    for explicit probes. Explicit hits take priority. Rust owns the
    membership tests and move-to-front swaps.
    The [proof](../verification/lean/Kasumi/ClassifierResidual.lean)
    derives the last-slot result after reordering from unique resident
    IDs, disjoint resident postings and accurate membership observations.
    [Classifier tests](../crates/kasumi-query/src/group_counts/classify/bin_plans/residual.rs)
    compare every bin with exhaustive probes. [Whole requests](../crates/kasumi-query/src/group_counts/intake_queries/residual.rs)
    exercise single and paired streams, a changing last posting, a
    one-group partition and a nonresident source.

27. **Shared interval offsets.**
    The [classifier](../crates/kasumi-query/src/group_counts/classify.rs)
    now uses [five Makoto functions](../crates/kasumi-query/makoto/offset/README.md)
    to reserve one word, set a fixed prefix requirement, limit each
    comparison, find the common byte prefix and reject a short match.
    Rust selects the candidate and posting extrema. When the minimum ID
    occupies exactly one word, the required prefix is empty and the
    Makoto path skips the walk. The [proof](../verification/lean/Kasumi/ClassifierOffset.lean)
    extends endpoint agreement to intermediate keys in byte order.
    Width checks still apply to each key. [Classifier tests](../crates/kasumi-query/src/group_counts/classify/bin_plans/offset.rs)
    and [whole requests](../crates/kasumi-query/src/group_counts/intake_queries/offset.rs)
    cover mixed lengths, mid-character offsets and fallback after an
    endpoint mismatch.

28. **Per-key word eligibility.**
    After the cursor stops, [the first remaining ID](../crates/kasumi-query/src/group_counts/classify.rs)
    selects the suffix or prefix search. [Two Makoto functions](../crates/kasumi-query/makoto/eligibility/README.md)
    check exact suffix width and space for a prefix word. The binding
    checks the candidate and each tree key separately. Rust loads the
    words and preserves full comparisons for short keys and prefix ties.
    [The proof](../verification/lean/Kasumi/ClassifierEligibility.lean)
    connects these decisions to the available bytes. [Posting tests](../crates/kasumi-query/src/group_counts/classify/bin_plans/eligibility.rs)
    include embedded zeros and a short interior key. [Complete queries](../crates/kasumi-query/src/group_counts/intake_queries/eligibility.rs)
    include a change of lookup mode after the cursor consumes one key.

29. **Tiny ID comparisons.**
    [TinyId and FixedTiny](../crates/kasumi-query/src/group_counts/classify.rs)
    use [Makoto](../crates/kasumi-query/makoto/tiny/README.md) to admit
    candidates up to seven bytes, check equal widths and choose the
    fixed-width path for pairs of four through seven bytes. A key
    of a different width can still take the general tiny path.
    Rust loads the bytes and preserves full string order when required.
    [The proof](../verification/lean/Kasumi/ClassifierTiny.lean)
    covers dispatch, comparisons and fallback. [Posting tests](../crates/kasumi-query/src/group_counts/classify/bin_plans/tiny.rs)
    include empty and zero-containing keys. [Complete queries](../crates/kasumi-query/src/group_counts/intake_queries/tiny.rs)
    exercise all four fixed widths and a mix of six to eight bytes.

30. **Short ID comparisons.**
    [ShortId::compare](../crates/kasumi-query/src/group_counts/classify.rs)
    reuses [Makoto's exact-width check](../crates/kasumi-query/makoto/eligibility/README.md#short-ids)
    for 8–16 byte candidates. Equal lengths permit comparison of two
    eight-byte words. Different lengths still require full string order.
    [The proof](../verification/lean/Kasumi/ClassifierShort.lean)
    covers membership and fallback. [Posting tests](../crates/kasumi-query/src/group_counts/classify/bin_plans/short.rs)
    and [complete queries](../crates/kasumi-query/src/group_counts/intake_queries/short.rs)
    exercise direct short-key lookup and fallback after interval inspection.

31. **Matched ID counts.**
    [The shared owner scan](../crates/kasumi-query/src/group_counts/classify.rs)
    and [the ordered posting tail](../crates/kasumi-query/src/group_counts/runs.rs)
    reuse the [Makoto increment](../crates/kasumi-query/makoto/histogram/README.md#matched-ids)
    after each confirmed ID. The first counts shared owners within a
    bounded lookahead. The second counts consecutive members by value,
    excluding the seed. Rust retains the cursor, membership and
    cancellation checks. The [prefix](../verification/lean/Kasumi/ClassifierBins.lean)
    and [tail](../verification/lean/Kasumi/ClassifierShort.lean) proofs
    preserve the count and remaining candidates under those observations.

32. **Posting run scheduling and seed accounting.**
    [The schedule](../crates/kasumi-query/src/group_counts/runs/schedule.rs)
    calls [Makoto](../crates/kasumi-query/makoto/schedule/README.md) to
    choose power-of-two probe opportunities, advance after singletons,
    reset after hits and include the seed in the run count. A final seed
    leaves the pending opportunity unchanged across postings. Rust keeps
    the dictionary, iterators, cancellation and group admission.
    [The proof](../verification/lean/Kasumi/GroupSchedule.lean) covers
    one successful step and the schedule after any number of misses.
    [Posting walks](../crates/kasumi-query/src/group_counts/runs/probes.rs)
    and [complete queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/schedule.rs)
    check exact seed choices, including the fallback after eight singletons.

33. **Eight-seed sampling.**
    [Makoto](../crates/kasumi-query/makoto/sample/README.md) decides
    whether to start sampling, record a singleton or switch to global ID
    order. A verified hit at any point, including on the eighth seed,
    prevents fallback. The [Lean proof](../verification/lean/Kasumi/GroupSample.lean)
    establishes which IDs are saved given a stream of positive runs.
    [Queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/sample.rs)
    check read order and budget failures around the cutoff. Rust still
    stores, sorts and merges the borrowed IDs.

34. **String bins and checked counts.**
    The [posting collector](../crates/kasumi-query/src/group_counts/runs.rs)
    reuses the [histogram operations](../crates/kasumi-query/makoto/histogram/README.md#grouped-run-totals).
    `StringBins::record` increments one slot before deciding admission.
    `add_count` checks each alias in order for both `collect_runs` and
    `collect_mixed`. The [Lean proof](../verification/lean/Kasumi/GroupTotals.lean)
    covers the remaining candidate bound, direct and pending counts,
    run consumption and the state at the first overflow. Rust owns
    dictionary lookup, group admission and error propagation. The
    [query checks](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/totals.rs)
    compare every alias and both tie directions with a document scan.

35. **Deferred string ordinals.**
    After updating the sampled groups, [`collect_mixed`](../crates/kasumi-query/src/group_counts/runs.rs)
    uses [Makoto](../crates/kasumi-query/makoto/ordinal/README.md) to
    identify nonempty strings, advance the output length and decide
    whether to partition. At equality all eligible strings stay in
    dictionary order. Rust holds the scratch array and partitions by
    count and tie priority. The [Lean proof](../verification/lean/Kasumi/GroupOrdinal.lean)
    checks the ordered prefix, excludes cleared and special slots and
    establishes the rank cutoff. It assumes the host partitions correctly.
    [Query tests](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/ordinal.rs)
    check the actual partition decision and compare results with a scan.

36. **Ordered ID pages.**
    [Makoto](../crates/kasumi-query/makoto/request/README.md#ordered-id-pages)
    compares the checked allocation charge with the prepaid workspace
    in [`OrderedRunIds::from_page`](../crates/kasumi-query/src/group_counts/runs.rs).
    An exact fit succeeds. A short allowance returns control to the
    candidate set path. Makoto also selects the small sort through
    1,024 gathered IDs. Rust computes the charge, borrows the IDs,
    sorts and polls for cancellation. The [Lean proof](../verification/lean/Kasumi/GroupRunPage.lean)
    checks admission, overflow, ordering and cancellation under its
    host assumptions. [Query tests](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/runpage.rs)
    check the sort path and verify that reads resume in global ID
    order without reading the eight sampled IDs again.

37. **Sparse range eligibility.**
    [Makoto](../crates/kasumi-query/makoto/sparse/README.md) computes
    the rounded one-eighth cutoff in [`Structured::sparse_run_postings`](../crates/kasumi-query/src/structured.rs).
    A single posting needs at least two rows. For multiple postings
    each prefix must stay below the cutoff and the average posting
    length must reach two. Rust walks the range, checks cancellation
    and enforces the candidate cap before fallback. The [Lean proof](../verification/lean/Kasumi/GroupSparse.lean)
    checks rounding, admission, prefix bounds and error precedence for
    disjoint scalar postings. [Query tests](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/sparse.rs)
    observe acceptance and early fallback and compare with a document scan.

38. **Grouped posting eligibility.**
    [Makoto](../crates/kasumi-query/makoto/posting/README.md) checks
    whether [`Structured::group_postings`](../crates/kasumi-query/src/structured.rs)
    can try a posting lookup. It requires at least two matches and
    at most half the collection, rounded down. A dictionary with as many
    entries as collection IDs is rejected here and in `sparse_run_postings`.
    String and number arrays are excluded. Rust owns traversal. The [Lean proof](../verification/lean/Kasumi/GroupPosting.lean)
    checks the decisions and shows why a unique scalar dictionary
    cannot yield a repeated posting. [Resident tests](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/posting.rs)
    check both routes and compare responses with a document scan.

39. **Grouped posting coverage.**
    [Makoto](../crates/kasumi-query/makoto/posting/README.md#coverage)
    compares both the equality posting length and the final range total
    with the candidate count in [`Structured::group_postings`](../crates/kasumi-query/src/structured.rs).
    A range stops at the first posting beyond half the candidates.
    [Walk tests](../crates/kasumi-query/src/structured/posting/coverage_walks.rs)
    vary the supplied count independently of the actual lengths.
    [Query tests](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/coverage.rs)
    check early fallback, late fallback and the first page refill.
    The [Lean proof](../verification/lean/Kasumi/GroupPosting.lean)
    shows why equal counts suffice when selected IDs are distinct
    and belong to the candidate set. Rust retains page construction,
    iteration, workspace and cancellation.

40. **Posting page refills.**
    [Makoto](../crates/kasumi-query/makoto/posting/README.md#page-refills)
    detects the last slot in [`PostingPage::refill`](../crates/kasumi-query/src/structured.rs).
    Only then does Rust compare the current key with the inclusive
    upper bound. Makoto retains a continuation only for a strictly
    smaller key. [Walk tests](../crates/kasumi-query/src/structured/posting/refill_walks.rs)
    check borrowed postings through four pages and repeated exhaustion.
    [Resident tests](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/refill.rs)
    reach posting 257 on both the sparse and ordinary paths.
    The [Lean proof](../verification/lean/Kasumi/GroupRefill.lean)
    checks iteration given a consistent dictionary order, first page
    and bounds. Rust retains the cursor and borrowed keys.

41. **Range and posting intersections.**
    After charging the first range,
    [`Structured::intersect_range_posting`](../crates/kasumi-query/src/structured.rs)
    uses [Makoto](../crates/kasumi-query/makoto/posting/README.md#range-intersections)
    to skip the second lookup on an empty range and defer to an equal
    or smaller second posting. A larger posting reaches the existing
    cost comparison. [Walk tests](../crates/kasumi-query/src/structured/posting/probe_walks.rs)
    check ID ownership, the merge threshold and failure order.
    [Resident tests](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/probe.rs)
    compare the response with a scan. The [Lean proof](../verification/lean/Kasumi/GroupProbe.lean)
    checks the charge, both guards and membership assuming consistent
    lookups, stable postings and the merge decision.

42. **Scalar range accounting.**
    [`ScalarRange::visit` and `ScalarRange::cardinality`](../crates/kasumi-query/src/structured.rs)
    use [Makoto](../crates/kasumi-query/makoto/posting/README.md#scalar-range-accounting)
    to check the optional visit limit, add rows, count values and
    test the row cap. Rust polls cancellation before the visit and
    keeps the iterator and callback. [Prepared walks](../crates/kasumi-query/src/structured/posting/range_walks.rs)
    distinguish the two failure points. [Resident tests](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/range.rs)
    compare each switch with a scan and exercise uncapped subset
    visits. The [Lean proof](../verification/lean/Kasumi/GroupRange.lean)
    covers the two charges, failure order and exact counters given
    disjoint, nonempty postings.

43. **Batched row counts.**
    [`ScalarRange::row_count` and `excluded_tail`](../crates/kasumi-query/src/structured.rs)
    use [Makoto](../crates/kasumi-query/makoto/posting/README.md#batched-row-counts)
    for both loop limits, the two posting sums, the row budget,
    direction, key eligibility and the complementary count. Rust
    keeps the dictionary, cancellation checks and strict resume key.
    [Prepared walks](../crates/kasumi-query/src/structured/posting/row_walks.rs)
    test poll order and the eighth probe. [Resident queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/row.rs)
    compare both directions with a scan. The [Lean proof](../verification/lean/Kasumi/GroupRow.lean)
    covers both loops under the ordered scalar posting assumptions.

44. **Field candidates.**
    [`FieldIndex::candidates`](../crates/kasumi-query/src/structured.rs)
    uses [Makoto](../crates/kasumi-query/makoto/posting/README.md#field-candidates)
    for the capped size estimate, strict replacement, shorter-side
    selection and budget checks. Rust keeps the index, ID ownership,
    cancellation and workspace fallback. [Prepared walks](../crates/kasumi-query/src/structured/posting/candidate_walks.rs)
    test both tie directions, overlapping sets and denial of a second
    cursor. [Resident queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/candidate.rs)
    compare counts and pages with scans. The [Lean proof](../verification/lean/Kasumi/GroupCandidate.lean)
    checks admission, union bounds and subset selection.

45. **Boolean candidates.**
    [`Structured::candidates`](../crates/kasumi-query/src/structured.rs)
    uses [Makoto](../crates/kasumi-query/makoto/posting/README.md#boolean-candidates)
    for root replacement, empty-side detection, post-union and complement
    budgets, complement size and traversal choice, and early conjunction
    stopping. Rust retains recursive calls, set ownership, shared-root
    checks and cancellation. [Prepared walks](../crates/kasumi-query/src/structured/posting/boolean_walks.rs)
    check ID ownership and poll order. [Resident queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/boolean.rs)
    compare pages and counts with scans. The [Lean proof](../verification/lean/Kasumi/GroupBoolean.lean)
    covers the decisions and folds under the child-result assumptions.

46. **Narrow subsets.**
    [`Structured::candidates`](../crates/kasumi-query/src/structured.rs)
    uses [Makoto](../crates/kasumi-query/makoto/sparse/README.md#narrow-subsets)
    to decide whether fewer than one eighth of the IDs remain and
    whether their number is smaller than the estimated posting count.
    Rust requests the estimate only after the first test passes.
    [Prepared walks](../crates/kasumi-query/src/structured/sparse/narrow_walks.rs)
    check live and archived reads, cancellation and corruption.
    [Resident queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/narrow.rs)
    compare counts and pages with full scans. The [Lean proof](../verification/lean/Kasumi/GroupNarrow.lean)
    covers both strict inequalities, overflow and the sequence of
    reads under the source and predicate assumptions.

47. **Range estimates.**
    [`Structured::estimate`](../crates/kasumi-query/src/structured.rs)
    uses [Makoto](../crates/kasumi-query/makoto/sparse/README.md#range-estimates)
    to cap the budget, add posting lengths with saturation, stop
    after the first excess and compute the resulting upper bound.
    Rust owns the ordered iterator and validates the bounds.
    [Prepared walks](../crates/kasumi-query/src/structured/sparse/estimate_walks.rs)
    check the first excess prefix. [Resident counts and pages](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/estimate.rs)
    match full scans. The [Lean proof](../verification/lean/Kasumi/GroupEstimate.lean)
    connects the walk to direct record selection.

48. **Cardinality estimates.**
    [`Structured::estimate`](../crates/kasumi-query/src/structured.rs)
    uses [Makoto](../crates/kasumi-query/makoto/sparse/README.md#cardinality-estimates)
    for the minimum of known AND estimates, OR addition and final cap,
    IN addition, existence routing, the resident missing cap and
    subtraction for nonresident universes. Rust keeps recursion,
    fallible lookups, unknown estimates and the order of evaluation.
    [Prepared walks](../crates/kasumi-query/src/structured/sparse/card_walks.rs)
    check error order and [resident queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/card.rs)
    check pages, counts, exact reads and candidate limits. The
    [Lean proof](../verification/lean/Kasumi/GroupCard.lean) covers
    results and consumed prefixes for all seven selections.

49. **Conjunct ordering.**
    [`Structured::conjunct_order`](../crates/kasumi-query/src/structured.rs)
    calls [Makoto](../crates/kasumi-query/makoto/sparse/README.md#conjunct-ordering)
    to schedule both passes, lower the budget and compare the three
    parts of each rank. Known estimates precede unknowns. Source
    positions break ties even across passes. Rust retains the vector,
    child estimates and sorting algorithm.
    [Prepared plans](../crates/kasumi-query/src/structured/sparse/conjunct_walks.rs)
    check late errors and [resident queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/conjunct.rs)
    check candidate charges and reads. The [Lean proof](../verification/lean/Kasumi/GroupConjunct.lean)
    covers visited positions, budgets, first errors and the unique
    order given a sorted permutation.

50. **Stored candidates.**
    [`Structured::stored_candidates`](../crates/kasumi-query/src/structured.rs)
    calls [Makoto](../crates/kasumi-query/makoto/posting/README.md#stored-candidates)
    to stop after an empty intersection, adopt the next posting while
    a union is empty and check the cap before reserving a distinct ID.
    Rust retains recursion, cancellation, membership checks and workspace
    release. [Prepared walks](../crates/kasumi-query/src/structured/posting/stored_walks.rs)
    check the exact peak allocation and cancellation point.
    [Complete queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/stored.rs)
    compare pages and counts with a scan, including resident fallback.
    The [Lean proof](../verification/lean/Kasumi/GroupStored.lean)
    covers the decisions given child results and valid workspace releases.

51. **Stored leaf validation.**
    [`Structured::stored_leaf`](../crates/kasumi-query/src/structured.rs)
    checks the [candidate limit](../crates/kasumi-query/makoto/posting/README.md#stored-leaf-validation)
    after restriction and selects ID or value order. ID order uses the
    [Makoto comparator](../crates/kasumi-query/makoto/rank/src/rank.mkt).
    In value order Rust checks for duplicates across postings. Makoto
    rejects an unavailable source that has lent any ID, including a
    filtered one. The [prepared walks](../crates/kasumi-query/src/structured/posting/leaf_walks.rs)
    check the first failure and workspace usage. [Complete queries](../crates/kasumi-query/src/group_counts/makoto/ordered_pages/leaf.rs)
    compare pages and counts with scans. The [Lean proof](../verification/lean/Kasumi/GroupLeaf.lean)
    relates the result to the stored candidate model under the source
    and allocation assumptions.

52. **Primary directory.**
    A selected source can lend its document IDs in ascending order.
    [`CollectionIndexes::fallback_candidates`](../crates/kasumi-query/src/structured.rs)
    collects them into a persistent set and
    [`QueryIndexes::indexed_candidate_ids_in`](../crates/kasumi-query/src/lib.rs)
    copies them into a vector. For each ID one
    [Makoto step](../crates/kasumi-query/makoto/primary/README.md) checks the
    strict byte order, then the candidate limit, then whether the
    vector is full. A repeated or reversed ID is therefore corruption
    even at the limit. A second function doubles the vector from 32
    slots up to the limit. The [posting](../crates/kasumi-query/makoto/posting/README.md)
    exports reject a source that declines after lending an ID and
    choose between a restriction, the directory and the resident IDs.
    Rust polls for cancellation, reserves workspace and owns the
    vector and set. [Prepared walks](../crates/kasumi-query/src/structured/posting/primary_walks.rs)
    stop at every poll and refuse every new workspace peak.
    [Complete queries](../crates/kasumi-query/src/structured/posting/primary_queries.rs)
    compare pages, counts and ID lists with scans.

    The [Lean proof](../verification/lean/Kasumi/GroupPrimary.lean) covers
    the IDs lent to an unfiltered request and to a collection without
    field postings. Its [source check](../verification/lean/scripts/group_primary.py)
    matches the Makoto step and contracts, the generated Rust, the
    policy binding, both callbacks, the completion paths and the
    workspace ledger. Lean proves that `rank::id` is lexicographic byte
    order, that `admit` and `grow` equal the Rust expressions for all
    64-bit inputs and that all 64 selector combinations give the same
    IDs, errors and retained bytes. Each callback reports the first of
    cancellation, unordered ID, candidate limit, buffer reservation and
    string reservation. A stored leaf checks the limit before the order.
    A successful walk retains exactly the lent IDs,
    strictly increasing and within the limit. During growth the peak
    covers both buffers. A source that declines before lending an ID
    falls back. The check rejects 124 changes to these sources and 7 to
    the ID contract.

    The proof assumes 64-bit lengths, UTF-8 byte order for `str`, an
    ordered set whose `get_max` is the largest member and whose `len`
    is exact, and a source that returns the first callback error. It
    does not cover the generated C, allocation or the paging in
    `LogicalIds::visit`. The step equations `list_order` and `set_order`
    cover one ID at a time. No single theorem states that every
    ascending directory within the limit succeeds when nothing is
    refused. Precedence starts inside the callback. The
    [`BoundSource`](../crates/kasumi-query/src/document_source.rs) wrapper
    checks the source identity before each callback, so a changed source
    can be reported before cancellation. See the
    [proof boundary](../verification/lean/README.md#proof-boundary).

53. **Ordered page decoder.**
    With `makoto-pages`, [`Page::decode`](../crates/kasumi-store/src/ordered_pages.rs)
    checks the structure of every ordered store page in
    [Makoto](../crates/kasumi-store/makoto/README.md). This is the first
    complete parser in the port and the first port outside the query
    crate. In the release profile that ships, the complete decode with
    its hash measures 0.988–1.009× Rust and store reads
    0.992–1.016×. The parser alone measures 0.924–1.127× and is still
    a few percent slower than Rust on most page shapes. The first
    version, which compared words in the source, measured
    0.581–1.040×. An independent repeat measured 0.992–1.016×,
    1.000–1.012× and 0.887–1.127× in the same order. The feature stays
    off by default.

    Two C functions read the page. `header` checks the magic, tree ID,
    level and entry count. `entries` checks every length and tag, the
    strict order of the keys, the end of the page and the totals, and
    writes where each entry starts. The [binding](../crates/kasumi-store/src/ordered_pages/makoto.rs)
    reserves the offsets between the two calls, where the Rust decoder
    reserves them. Rust also keeps the size bound, the SHA-256 check, the
    owned copy of the page and the error messages. It maps each status to
    the message of its own decoder. About 90 lines of Rust are compiled
    out. Search, bounds against the parent, encoding, packing and
    balancing are not ported.

    The [contracts](../crates/kasumi-store/makoto/pages/src/page.spec.mkt)
    fix the status for every page, in the order in which Rust finds the
    failures. For an accepted page they also state that the offsets start
    at 23, that each entry ends where the next one starts and the last one
    at the end of the page, that keys strictly increase in byte order and
    that the reference holds the sums. `entries` requires a page of 23 to
    32,768 bytes and 1 to 128 offsets. An accepted header establishes both.

    The source compares two keys with a plain byte loop, for which the
    release compiler calls `memcmp`. The first version did this with word
    loads, four more functions and 13 more lemmas. The contracts did not
    change. The C comes from the port's
    [frozen compiler](makoto-port-compiler-patches/frozen-compiler-v3.txt).
    All 1,002 obligations and 21 examples pass, and regeneration
    rejects 19 changes. The loop version agreed with the Rust decoder on
    2,000,000 pages with faults and on every single-byte change and
    truncation of ten pages (997,941 inputs), and its C ran clean under
    the sanitizers on 500,000 pages. The store's 1,015 library tests and
    the deployed-format tests of the store and server pass with it. These
    are the implementer's runs.

    An independent review of the loop version reproduced `page.c` byte for
    byte with the same counts. `Page::decode` gave the same result with
    the feature on and off on 3,823,929 inputs
    ([driver](makoto-port-source-checks/page_differential_independent.rs)).
    They cover every status, every truncation and single-byte change of
    sample pages, and the format limits. The C alone matched Rust on
    3,823,672 of them under the address and undefined behavior sanitizers.
    The store's library tests pass with the feature on (1,015) and off
    (1,007), as do its deployed-format tests. The server's six pass both
    ways in debug builds. Clippy passes on the store both ways, and so
    does the complete Lean check.

    An independent review of the first version rejected eight more changes
    to the source with the prover. It compared both decoders on 1,500,000 pages
    with faults placed on field boundaries, in a small crate built from
    the same decoder text, binding and C. Results, messages and offsets
    never differed. The generated C ran without a finding under the
    address and undefined behavior sanitizers on 150,000 further pages,
    with the page and the offsets in allocations of the exact size. The
    store's 1,015 library tests pass with the feature on, including its
    crash-recovery tests. So do the
    [deployed-format tests](COMPATIBILITY.md#deployed-persisted-formats),
    four in the store and six in the server, which open stores written by
    deployed builds. The reviewer ran all of these checks. The tree reads,
    the database workload and the `lto=off` runs were not repeated. Their
    figures were recomputed from the implementer's logs.

    The [Lean proof](../verification/lean/Kasumi/PageDecode.lean) shows
    that models of both decoders accept the same pages with the same
    offsets and otherwise report the same first failure. Its
    [source check](../verification/lean/scripts/page_decode.py) compares
    the function bodies on both sides, the binding and the build step
    token by token. The first review found that it missed a weaker
    contract, exchanged parameters of `mark`, a changed constant, an
    edited C file and a removed `#[repr(C)]`. It now also compares the
    specification with the Lean declaration for each item, and holds
    digests of the sources, the generated C, the regeneration script, the
    tests and the Lean statements. Its self-test rejects 22 changed
    operations and 81 other edits. Of 89 separate trial edits the old
    check rejected 20 and the new one all 89. A digest shows only that a
    file is the reviewed one.

    The second review tried [130 edits](makoto-port-source-checks/page_decode_mutants_independent.py)
    and the check accepts 34, a few of them harmless. Every weakened
    contract, exchanged parameter and edit of the C code itself was
    rejected. Accepted were a local `ensure!` macro that shadows the
    imported one, pinned Rust text kept under a disabled `cfg` beside
    changed text, a replaced `cc` crate or build script path, and a
    decorator on `regenerate`, which makes the script report success
    without a compiler. A new definition in the Lean module that shadows
    `makoto` lets `decoders_agree` hold by `rfl` with its text unchanged.
    It passes the source check, the build, the axiom audit and the kernel
    replay. The check therefore catches accidental drift and does not
    replace reading a change.

    The Lean theorems do not depend on the contracts. The proof assumes
    that every Makoto read is in bounds and that no sum wraps, which the
    package proves. It does not cover the hash, allocation failure, the C
    compiler or the calling convention.
    The reviewer replayed both modules, their axioms and the source check,
    but not the whole Lean check. Clippy passes on the store with the
    feature on and off.

54. **Learned field model.**
    With `learned-scan`, the model of the learned scan runs in the Makoto
    package [`field`](../crates/kasumi-query/makoto/field/README.md). It
    covers fitting a value and ID pair (widening a leaf, inserting one,
    merging at capacity and recording an exception), the predicted ID
    interval for a range, the windows, the range ends and the planner's
    allowance and preference gates. The state is one flat record of 290
    words (1,160 bytes) with at most 64 leaves and 16 exceptions. Rust
    calls fit, predict and windows through C. The range ends and
    the two planner gates are inlined Rust. The earlier Rust code is kept
    as [`learned/reference.rs`](../crates/kasumi-query/src/learned/reference.rs).
    The feature stays off by default.

    An independent check repeated the implementer's results on a frozen
    copy and got the same counts. The package release discharges 3,049
    obligations with 33 examples. `regenerate.py --field` rejects 38 of 38
    mutation controls and reproduces the generated files byte for byte.
    The library tests pass in the default (218), `learned-scan` (237),
    `makoto-counts` (411) and combined (450) builds. Clippy, formatting
    and the server check exit 0. The tests detect 27 of 27 host mutants.
    In the implementer's first run one had survived, deleted rows that
    were still counted, and a test then gained an assertion for it.
    Another 90 million random fits, 17 million predictions and 2 million
    plans found no difference from the Rust reference.

    The [Lean proof](../verification/lean/Kasumi/LearnedField.lean) covers
    fitting, prediction, windows, range ends and the planner. Its
    [source check](../verification/lean/scripts/learned_field.py) matches
    the Makoto functions, the inlined Rust, the binding, the planner and
    the retained Rust reference. After any sequence of fits both
    implementations hold the same leaves and exceptions, and a leaf or an
    exception holds every fitted pair. A merge joins the first of the
    neighbors with the narrowest common ID interval among 65 leaves, of
    which only 64 are ever stored. The windows are ascending and disjoint
    and contain every fitted ID whose value lies in the range. Both
    planners make the same choice for every filter, row count, budget and
    extent. A plan comes from one leaf that the filter requires, and its
    windows contain every fitted ID whose value passes that leaf. The
    independent check ran the complete `check.py` with exit 0 (120 source
    checks, 305 jobs, 14,067 theorems) and built the four modules again
    from their sources.

    The first source check did not read the contracts, the generated C,
    the tests, the feature gates or the Lean statements. It rejected 18 of
    73 changes to the package, its host code, the tests and the proof. No
    other tool reports a weaker contract that still verifies. The check now
    compares or pins all of these. It rejects all 73 and 30 more written
    against the new version, and applies 168 changes in its self-test
    (161 before the `windows` binding began to lend the caller's buffer).

    The proof assumes the C layout and calling convention of the state, a
    state that starts from `State::new` and that only this package
    changes, an index that offers every live document, and correct field
    discovery and parsing of numbers and IDs. It assumes that a document
    selected by the filter passes every leaf that the filter requires. It
    takes from the Makoto release that no operation wraps, every array
    access is in bounds and every loop ends. For the three inlined
    functions Lean proves the absence of wrapping itself. It does not cover
    the generated C, the row count, the extent of all IDs, the
    construction of keys, document reads or the final filter. The Lean
    models are a hand translation that the source check pins to the
    source text. See the
    [learned field model](../verification/lean/README.md#learned-field-model).

    The [benchmark report](../benchmarks/makoto-port/learned.md) has 68
    cases in two build profiles, seven processes each. Complete queries
    measured 0.999–1.109× Rust in the established profile and
    1.001–1.137× in the shipping profile. In the shipping profile
    `learned_windows_0` (0.732), `learned_windows_1` (0.765),
    `learned_predict_1_miss` (0.860), `learned_predict_1_range` (0.868),
    `learned_predict_2_point` (0.927) and `merge_cost` (0.970) are slower
    than Rust. The milestone is not at parity for those kernels.
    `summarize.py --learned` prints every table of the report from the raw
    results. No one has repeated the measurements.

    Open: the cause of those six results. Compiler limits met during the
    work are in the [compiler notes](makoto-port-compiler-notes.md).

55. **KV directory pages.**
    With `makoto-directory`, every page of the key-value
    [directory](../crates/kasumi-kv/src/directory.rs) is validated and
    searched in [Makoto](../crates/kasumi-kv/makoto/README.md). This is
    the first package in kasumi-kv. In the release profile that ships,
    validation without the hash measures 1.559–2.896× Rust on pages at
    least half full and more on emptier ones. The searches measure
    1.471–2.450× and reads of a directory in memory 1.023–2.432×. Of 103
    cases 102 are above 1 and the other is at 0.999×. Much of the gain comes
    from work that the Rust code repeats and could drop. Against a Rust
    version without that work the same groups measure 1.388–2.056×,
    1.099–1.489× and 1.037–1.365×. The feature stays off by default.

    Six C functions read a page, with one call per page and operation.
    `validate` checks everything after the hash: the header, the generation,
    level, count and used size, the zero tail, every key and value, the strict
    order of the keys and the totals. It returns the offsets of four entries
    that later searches start from. `floor` finds the last entry at or before a
    key and so also selects a child. `nth`, `pick` and `preceding` find an
    entry by number, the child with a rank and the sum of the counts before a
    child. `within` compares the first and last key with those of the parent.
    The [binding](../crates/kasumi-kv/src/directory_makoto.rs) maps each status
    to the message of the Rust validator. Rust keeps the length and SHA-256
    check, page loads, leases, the cache, `CoreError` and the loops that load
    child pages. The 73 lines of the Rust validator are compiled out. The Rust
    searches stay as a fallback, which names the error if a search meets a
    damaged page. Validated pages do not lead there. Batched leaf merges,
    packing and the cursors are not ported.

    The [contracts](../crates/kasumi-kv/makoto/directory/src/directory.spec.mkt)
    fix the result of every function for every page. All 955 obligations and
    20 examples pass, and regeneration rejects 33 changes. The C comes from
    the port's [frozen compiler](makoto-port-compiler-patches/frozen-compiler-v3.txt).

    With the feature on, each call in the crate's tests also runs the Rust code and
    compares the results. The 708 library tests pass with it and 702
    without, as do the 39 integration tests with either (one more is ignored),
    among them the [deployed formats](COMPATIBILITY.md#deployed-persisted-formats).
    kasumi-store passes its 1,007 library tests with the feature in three of
    four runs and without it in one of two. The other two runs had one and six
    failures, all in tests of the disk registry and file locks that found a
    lock busy. The feature is not the cause: run alone, the `node_disk` tests
    failed in 64 of 125 runs with it and in 61 of 125 without. They open the
    disk registry from parallel threads, and it refuses a second caller
    instead of waiting. On one thread eight of eight runs passed.
    A longer run under the address and undefined behavior sanitizers compared
    100,000 random pages with 8.8 million searches, 1.6 million changed pages
    and 100,000 pages of other lengths. It also searched 100,000 damaged pages
    without the validator. It found no difference and no fault. A read one byte
    past the page, added as a control, is reported. These are the implementer's
    runs.

    The [Lean proof](../verification/lean/README.md#directory-pages) shows that
    models of both validators accept the same pages with the same offsets and
    otherwise stop at the same first failure. Accepted pages have strictly
    increasing keys. On them the search returns what a scan of all entries
    returns, and descending by rank returns the entry with that rank. The
    [source check](../verification/lean/scripts/directory_page.py) compares the
    Rust functions and the whole contract file with the reviewed text. It holds
    digests of 18 Rust functions that load, validate or search pages, the
    binding, the tests, the generated C, the regeneration script and the Lean
    statements. Its self-test rejects 33
    changed tokens and 91 other edits. Three lists of outside edits, 216 in all,
    are rejected too. The third adapts the edits that the check of
    milestone 53 accepted. An independent list of 105 edits had 38 accepted,
    among them edits of the batch, update, walk and cache code and of
    `Bounds::child`. A compiled `subprocess` module beside `regenerate.py` is
    accepted too, and with it the script passed an edited C file.

    The Lean theorems do not depend on the contracts, and only reading connects
    the models with the two sources. The proof takes from the Makoto release
    that every read is in bounds and no sum wraps. It does not cover the hash,
    the page loads, the Rust callers, the C compiler or the calling convention.
    The [benchmark report](../benchmarks/makoto-port/kv-directory.md) has 103
    cases in two build profiles. The embedded database driver was not run with
    the feature. An [independent check](makoto-port-source-checks/directory-independent-OWN-RESULTS.md)
    repeated the regeneration, the tests, the Lean check and the benchmarks,
    whose ratios came out within 6%. Its own benchmark compares with a build
    without the feature and reads other keys each time. Point reads in the
    cache measured 1.40–1.64× there, and 1.01–1.18× against the faster Rust.

56. **Best counts and ranked groups.**
    With `makoto-topk`, grouped counts sorted by the number of documents select
    and order their groups in
    [Makoto](../crates/kasumi-query/makoto/topk/README.md). In the release
    profile the first groups of a whole collection measure 1.13–1.19× Rust, the
    order of counted groups 2.78× and complete queries 1.11×, geometric means
    of 268 cases in all. Two cases are below 1, at 0.921× and 0.994×. The gain
    comes from comparing one word instead of a tuple or a list of sort keys,
    and Rust can do that too. Against such Rust code the same groups measure
    1.01×, 0.90× and 1.02×, and against the sort of its standard library the
    orders measure 0.41×. The feature stays off by default.

    `offer` keeps the best counts of a whole collection. Rust walks the
    dictionary in tie order, leaves out counts that a full page already refuses
    and calls the kernel once for up to 32 others. This replaces `whole_lowest`
    and `top_counts` for queries without a filter. `drain` is a heapsort that
    stops after about 1,024 comparisons and continues with the next call. It
    replaces `smallest` and `sort` in `rank_groups` when the first sort key is
    a count and the others follow the order of the group keys. Both compare
    64-bit words that hold the count and the position of a group, so no key is
    read. Filtered counts, other sort keys and counts or pages too large for a
    word stay in Rust.

    The Rust code checks for cancellation before every entry and every
    comparison. Between two memory reservations it changes only private values,
    which a cancelled query drops, and the flag is never cleared. The port
    therefore owes as many checks as the Rust code has made whenever it is
    about to reserve memory, report an error or insert a group. It makes them
    at that point, and outside tests one load stands for all of them. So a
    cancelled query ends with the same error, the same reservations and the
    same groups inserted, at most 128 entries or 1,024 comparisons and one sift
    later.

    Correction from the independent check of 2026-12-24 (added by the
    coordinator; source
    [topk-independent-OWN-RESULTS.md](makoto-port-source-checks/topk-independent-OWN-RESULTS.md)).
    That bound omits the loop in `topk::rank` that packs the words. It reads
    the flag only after all *n* words are built: 6 µs at 10,000 groups and
    0.63 ms at 2^20. The scan reads after the first 32 entries and then after
    up to 128 entries or 32 offers, and the sort goes up to 1,047 steps
    between reads. So the outcome of a cancelled query is preserved, and the
    number of flag reads and the delay are not. "Cancelled at each of its
    checks" below describes the test build. No crate test cancels a library
    build, so a flag read missing only outside `cfg(test)` passes the tests.
    The same check planted 83 defects, of which the crate's tests pass 9 that
    matter, and applied 130 hostile edits to `group_topk.py`, which accepts 35,
    9 of them real gaps (six in `makoto/regenerate.py`, two in the selector of
    `src/paired_bench.rs`, one in the byte limit of `GroupAdmission`), against
    the 2 of 58 reported below.

    Since then the crate's tests catch those 9 defects. Four new unit tests reach
    the limits of a packed word and bound the entries and the steps after a
    cancellation, and a [library
    test](../crates/kasumi-query/tests/topk_cancellation.rs) cancels a query at each
    reservation without `cfg(test)`. The library tests pass with the
    feature alone (235), without any (218) and with all eight (483), and so do the
    crate's 9 integration tests each time. The gaps of the source check named
    above are open.

    The package release discharges 767 obligations with 20 examples, and
    `regenerate.py --topk` rejects 34 changes. The tests compare results,
    errors and every reservation with the Rust code, with the query cancelled
    at each of its checks and refused each of its reservations: 1,536 pages
    with 67,001 checks, 3,360 orders of groups with 250,817 and 160 complete
    queries with 86,947. The crate's library tests pass with the feature alone
    (231), without any feature (218), with the six older features (450) and
    with all seven (463), and so do its 4 integration tests each time. `cargo
    check` accepts kasumi-server with the feature. Thirteen tests also pass
    with the C code under the address and undefined behavior sanitizers. Of 24
    wrong edits of the Rust host, tried one at a time, 23 fail the tests. The
    other ends a batch one offer early, which nobody can observe. These are the
    implementer's runs.

    The [Lean proof](../verification/lean/README.md#counted-pages) shows that
    models of both sides make the same checks before each reservation and error
    and return the same groups in the same order, ties included, for up to
    1,048,576 groups. `drain` gives the same result for any budgets. The
    [source check](../verification/lean/scripts/group_topk.py) compares 25 Rust
    items and the whole contract file with the reviewed text and holds digests
    of 37 functions through which counts and results pass, the binding, the
    tests, the generated C, the regeneration script and 39 Lean statements. Its
    self-test rejects 55 changed tokens and 134 other edits, 40 of them common
    to all four Makoto checks. Of 58 further edits it accepts two: a trait that
    nothing uses, and a default feature of another package. A list that the
    authors of the shared checks wrote for the other three packages finds
    nothing in this one.

    The proof takes from the Makoto release that every access is in bounds and
    no sum wraps. That the standard `BinaryHeap` works as its model is tested
    and not proved. The C compiler, the calling convention and the dictionary
    walk are outside.

    Sorting documents by encoded keys, the second step of the milestone, is not
    ported. The sort takes 10–25% of a sorted query, and a
    [prototype](../benchmarks/makoto-port/topk.md#sorting-documents-by-encoded-keys)
    was slower than Rust for 100 rows and for keys with a common prefix. The
    end of a page stays in Rust as well. It needs the encoded length of each
    row, which exists only after the row has been read and copied, and what
    remains are three additions and a comparison.

57. **Flat programs for filters.**
    With `makoto-predicate`, a query that has to read documents tests them with a
    flat program in [Makoto](../crates/kasumi-query/makoto/predicate/README.md). In the
    release profile one document measures 1.25× Rust, a scan of 10,000 prepared documents
    1.21× and complete queries over 10,000 documents 1.04×, geometric means of 54 cases.
    Six are below 1. The lowest, at 0.878×, compares a number
    with a field that no document has. A query over few documents is slower than without the
    feature, at 0.67× for one, 0.74× for four, 0.87× for 32 and 1.00× for 256.
    The gain comes from comparing without copies. The Rust code clones each text and builds
    a `BigDecimal` for each number first, and Rust can avoid both. Against such Rust
    code the same groups measure 0.99×, 0.98× and 0.99×. The feature stays off by
    default.

    The [binding](../crates/kasumi-query/src/structured/predicate.rs) turns a prepared
    filter into one instruction for each test, and `and`, `or` and `not` into jumps. It
    reads the field of each test and calls the kernel once. `step` compares null, booleans
    and numbers as words, texts as bytes, and finds a value of an `in` list by binary search. It
    returns the next instruction and the number of nodes on the way. A program needs no
    stack, since jumps only lead forward. Planning, reading fields, membership in an
    array, numbers of more than 17 digits and filters that only test presence or booleans
    stay in Rust, as does the scan over a learned field.

    Every flag read, every reservation and every error comes at the same point as in the Rust
    code: one read for each node before the next field is read, and one for each test
    after it. A form that runs all tests of one field in one call was measured as well. It
    makes these reads later and is not faster over all cases (1.17× against 1.19×). One
    difference in time remains. The program is built before the first document and
    without a read. That takes 27 µs for 255 single tests and, for 255 lists of 256 numbers, 6 ms
    with integers and up to 12.7 ms with 17 digits. Its memory is not charged to the
    query, while that of the prepared operands is. It keeps up to 0.91 MB and raises the
    peak by 1.37 MB.

    The package discharges 372 obligations with 49 examples, and `regenerate.py
    --predicate` rejects 41 changes. The tests compare the port with the Rust code at every
    check: 3,730 random filters of up to 163 tests on 22,380 documents with 100,795
    checks, 162,120 values against 13,510 single tests, and 360 complete queries with
    57,598 checks and 3,457 refused reservations. Filters at the limits, 256 nodes and
    16 levels, 256 listed values and 65,536 bytes of texts are among them. Reference and
    port are called by name there, not through the selector of the benchmarks. A
    [second test](../crates/kasumi-query/tests/predicate_cancellation.rs) runs in the library
    as other crates build it. It pins the sequence of reads and reservations with and without
    the feature, stops a query at each of them and cancels while a document is tested. The
    crate's library tests pass with the feature alone (234), without any (218) and
    with all eight (479), and so do its 8 integration tests each time. Of 30 wrong edits
    of the host, 29 fail a test. The other drops the check of a test in builds that are not
    for unit tests. Only a cancellation from another thread during a field lookup could show
    it, and the source check rejects the edit. The generated C ran 54 million calls on
    random programs under the address and undefined behavior sanitizers without a fault, and
    a read past the end, added as a control, is reported. These are the implementer's runs.

    The [Lean proof](../verification/lean/README.md#filter-programs) shows for models of
    both sides that a program gives the result of the recursive evaluation, for every
    filter and document and with the query cancelled after any number of checks, and that a
    run executes each instruction at most once. Words order as the numbers
    do. The [source check](../verification/lean/scripts/predicate_program.py) holds digests of
    the 39 Rust functions involved, the binding, the tests, the package, the generated C, all of
    the regeneration that runs for it and 18 Lean statements. Its self-test rejects 54
    changed tokens and 146 other edits, 62 of them common to the Makoto checks. They include
    the gaps that the independent check found in the source check of milestone 56.

    The proof takes from the Makoto release that every access is in bounds and
    no sum wraps. That `BigDecimal` compares by value is tested and not proved. The C
    compiler, the calling convention, the planner and the reading of fields are outside. The
    [benchmark report](../benchmarks/makoto-port/predicate-program.md) has all cases, the faster Rust
    code and the list of flag reads.

    **Independent check, 2026-12-24.** [The check](makoto-port-source-checks/predicate-independent-OWN-RESULTS.md)
    found results, errors, flag reads and charges equal to those of Rust in 3,415,484
    instrumented runs, and three errors in the first version of this entry:

    - *Short scans.* The entry gave 1.16× for 1 to 32 documents. Both sides of that benchmark
      built the program, which a build without the feature does not do. Against Rust without a program, and with
      the preparation of the filter timed, scans measure 0.37× (1 document), 0.56× (4),
      0.86× (32), 1.02× (128) and 1.21× (1,000).
    - *Time without a read.* The longest time between two reads of the flag is 8.2–8.3 ms against
      2.0–2.1 ms in Rust for 255 lists of 256 integers, and 44–64 ms against 15–42 ms with 16
      decimal places.
    - *Memory.* The operands of Rust are charged, and the program is larger than stated.

    The contract of `step` bounds the jump and does not say which way a test decides. The Lean
    models and the tests carry that. The theorem has no field reads, so only the tests show
    on which side of a field a check is made. Of 55 defects that the check planted, 9 pass the
    tests, and two of them change what a caller can observe. The [report](../benchmarks/makoto-port/predicate-program.md#independent-check-2026-12-24)
    has the table.

    **After the check.** A program is now built only where the documents repay it, by a rule
    from the prepared filter and the number of documents. No flag read and no charge moves.
    Scans of one document went from 0.46× to 0.99× and queries over one from 0.77× to 1.00×, geometric
    means of [nine filters](../benchmarks/makoto-port/predicate-program.md#few-documents), and lists of
    256 numbers now stay in Rust below 10,253 documents. New tests catch the two
    observable defects and three that sent every such test back to Rust. Of the check's 110 edits
    of sources, the source check accepted 33 in a rerun and accepts 17 now. Two others
    no longer apply. The five gaps in code that both sides share are closed.

Since 2026-12-24 the port's compiler of record is
[v6](makoto-port-compiler-patches/frozen-compiler-v6.txt). The entries above name
the compiler that their C came from, which was v3. v6 emits the same C for every package.
Two inline Rust files changed, with [these results](makoto-port-compiler-notes.md#compiler-v6).

The Makoto compiler now emits [inline Rust and C](../crates/kasumi-query/makoto/README.md)
from one checked source. The inline emitter recognizes integer minima and
simplifies selections between adjacent byte tags after a zero return.
It normalizes nonzero bytes before subtracting from the larger tag.
For Boolean inputs it exposes both conditional selection and
native tuple ordering for lexicographic keys with a leading flag.
Both emitters turn bounded signed scaling loops
into a table of powers and exact coefficient bounds. The inline emitter
also removes redundant zero-count branches when the newly reachable
operations are safe, uses native integer ordering for scalar ranks and
preserves the earliest minimum on ties. For a two-word comparison it
selects the decisive operands before ranking them, allowing conditional
moves for unpredictable first-word ties. It also emits a native ordering
with optional final words and uses a table for small, bounded multiples
of a ceiling quotient. For a strict unsigned comparison against a
rounded-up quotient by a constant power of two, the compiler can
replace the division and remainder with a saturating product on
the other operand. It combines guard checks on a bounded product
with a clamped subtraction and recognizes unsigned saturating subtraction.
For widened products of a count and its predecessor, it omits the
zero check when the other factor guarantees a zero result.
For conditional increments it can generate an active counter that
checks the bound once. The [winner probe](../crates/kasumi-query/makoto/winner/README.md)
uses that counter and stops when the final match leaves no successor.
For a unit increment below a constant limit, the compiler can also
generate a checked slot. The posting tally uses that slot after
indexing the array. The ordinary exports still accept all inputs.
For unsigned saturating addition and literal-addend wrappers, the
compiler also emits a [sum with carry](../benchmarks/makoto-port/carry.md).
The classifier checks that the carry is clear in debug builds. Its
candidate bound makes the low word exact in release builds. The earlier
posting tally still needs saturation until the match bound is known.
For comparisons exported as byte tags it can also return a native
Boolean. The [lowest-count binding](../crates/kasumi-query/src/group_counts/lowest.rs)
uses this interface for the cutoff and strict replacement decisions.
The [remaining-match binding](../crates/kasumi-query/src/group_counts/remaining.rs)
uses it for the zero test.
The release inline emitter also combines a literal first-byte return
and a second two-byte test into one match. The [matched experiment](../benchmarks/makoto-port/tie.md)
uses otherwise identical Kasumi builds.
The [guarded predicate exports](../benchmarks/makoto-port/guarded.md)
support a lazy prefix comparison and an unsigned quotient comparison
with a Boolean flag. The [guarded range entry](../benchmarks/makoto-port/range.md)
tests a Boolean exclusion flag before an inclusive interval and a
nonzero length. The byte interfaces remain available.
Direct scalar comparators can also return Rust ordering before adding
a rank bias. An integer selector controlled by a byte presence flag
can select between two optional values without reserving a sentinel.
For unsigned decrements, the compiler can expose an optional result
for underflow or an unchanged count. The residual binding skips the
iterator length query for an unknown or empty collection. For unsigned
saturating additions the compiler also exports the checked sum. This
allows the coverage fold to stop and reject the shortcut on overflow.
For common-prefix loops the inline emitter handles empty ranges
immediately and compares a single byte directly. It uses two words for
lengths 2–32 and three sixteen-byte words for 33–48. Longer comparisons
check the first sixteen bytes before testing the remaining slices for
equality. The [bounded entry](../crates/kasumi-query/makoto/offset/README.md)
tests equality up to the current limit. The interval walk uses this
entry on each successive endpoint.
The [Lean ranking check](../verification/lean/Kasumi/TextRank.lean) connects
the compiled Rust and Makoto score comparisons. Kasumi uses generated C
for field encoding and decimal limit checks. All features remain opt-in.

61. **Joint count table.**
    With `makoto-joint`, the counts that an index keeps for pairs of values of two fields are changed and
    added up in [Makoto](../crates/kasumi-query/makoto/joint/README.md). Grouped counts with a
    filter on one of the two fields read this table of at most 64 rows and 8 classes and no document. In the release
    profile sums over rows measure 1.088× Rust and sums over classes 1.086×, geometric means of 52 and 44 cases. A
    change costs time, at 0.884× in a batch. Complete writes measure 0.987× and complete queries 1.002×.
    The gain comes from the layout and not from Makoto. Safe Rust with the same layout has the
    same sums over rows (1.020×) and is faster on classes (0.960×) and changes (0.946×).
    The feature stays off by default.

    *Second independent check, 2026-12-25: not yet checked.* It found no wrong result and no difference
    in cancellation or accounting. Three items are open: the harness figure for changes of a published table
    mixes allocator paths; the rank that the binding passes, a whole change and the totals of a new table are
    tested and not proved, although the text below presents the invariant after each change as proved; and all
    tests pass when Rust is compared with Rust. See the
    [results](makoto-port-source-checks/joint-independent-2-OWN-RESULTS.md).

    The [binding](../crates/kasumi-query/src/joint_counts/makoto.rs) keeps the keys, searches them,
    makes the mask of a filter and reads the cancellation flag. Makoto owns the eight counts of each row and
    their total, the totals and places of the classes, the order of the classes in use, the
    decision to build a table, the complement and the sums. The join by ID that builds the
    counts stays in Rust until milestone 58. The port visits the highest row or class of a mask
    first and Rust the lowest, because Makoto has no operation for trailing zeros. It reads the flag
    as often as Rust and at the same points, once for each operand and once for each selected
    row or class, and reserves nothing, like Rust.

    The package discharges 954 obligations with 77 examples, and `regenerate.py --joint` rejects
    62 changes. The contracts state every word that a function writes and that it leaves the others alone, for all
    inputs. v3 and v6 give the same C and inline Rust. The tests compare the port with the Rust table and with a new
    table after each of 3,600 random changes at the limits of 64 rows and 8 classes, with every number of
    flag reads before a cancellation, and with a count of the documents. [Two
    tests](../crates/kasumi-query/tests/joint_table.rs) run in the library as other crates build it. They pin
    the reservations of the Rust code, and stop or refuse a query at each of them. [Two
    more](../crates/kasumi-query/tests/joint_calls.rs) define the C functions themselves and fail if a build
    calls the Rust table instead. A [harness](../benchmarks/makoto-port/joint-sequences.sh) logs every
    flag read, document read and reservation of a library build and cancels at each: 186,018 lines, equal
    with and without the feature. The crate's library tests pass with the feature alone (223), without
    any (218) and with all features (488), in parallel and on one thread.

    The [Lean proof](../verification/lean/README.md#joint-count-tables) starts from the contracts. After each
    change the table holds the counts of the Rust table, every total is the sum of its cells and
    the ranks list the classes in use in the order of their keys. For any mask, and with the query cancelled after any number
    of checks, the port gives the bins and the sum of the Rust loop. The [source
    check](../verification/lean/scripts/joint_table.py) holds digests of 23 other Rust functions, the
    table, the binding, all tests, the package, the generated files, the regeneration and 23 Lean statements. Its
    self-test rejects 67 changed tokens and 240 other edits, 62 of them common to the Makoto checks. Of
    65 further edits it rejects 52. Eleven of the others change a comment, a proof step, an unaudited lemma or
    code that both sides share, one adds a trait that no call reaches and one names the feature in a crate that does not have it.

    The proof takes from the Makoto release that its code meets the contracts and that every access is in
    bounds. The search for a key, the join, the mask of a filter and the limits on candidates are tested and not proved. The C
    compiler and the calling convention are outside. The [benchmark
    report](../benchmarks/makoto-port/joint-table.md) has all cases. All results are the implementer's.

    **Correction from the independent check of 2026-12-24.** Only the comparison with the Rust table
    runs after each of the 3,600 changes. The comparison with a new table, the cancellations and the count
    of the documents run at 60 checkpoints (every sixtieth change). The check's own three-process rerun
    agrees with the group ratios within 0.006, except changes of a published table (1.013, processes
    0.993 to 1.112, not resolved). Batch `new_class` and `class_to_new` time a class that is used again;
    with a fresh key they give 0.785 to 0.859 instead of 0.762 to 0.779, still slower than Rust. The
    batch cases leave out `bind_order` on the Rust side. Three hostile edits pass `joint_table.py`, one
    of them a change to the measuring code in `paired_bench.rs` that no test or script notices.
    [Results](makoto-port-source-checks/joint-independent-OWN-RESULTS.md).

63. **Row blocks of frozen runs.**
    With `makoto-blocks`, the row blocks of
    [kasumi-frozen-run](../crates/kasumi-frozen-run) are encoded, decoded, checked and
    searched in [Makoto](../crates/kasumi-frozen-run/makoto/README.md). In the release
    profile encoding measures 0.851–2.256× Rust, decoding 0.938–2.494× and building
    key heads 0.842–5.697×, geometric means 1.397, 1.422 and 1.293. Searches measure
    0.878–1.299×. Checking a plain block costs time, at 0.952× in the mean. Of
    83 cases 27 are below 1. Complete imports, loads, commits and reads through the
    store show no gain.
    The gain in coding comes from moving short runs 16 bytes at a time, which Rust
    can do too. Against such code with `unsafe` pointers encoding measures 0.911×
    and decoding 0.900×, against safe Rust 0.983× and 0.926×. The searches gain
    because the Rust code uses the standard
    library's binary search, which selects each half without a branch. Against a plain
    loop in safe Rust they measure 0.947× and 0.987×. The feature stays off by default.

    Five C functions work on one block per call. `encode` leaves out the bytes that
    a key shares with the key before it, and `decode` puts them back and returns the
    row offsets. `index` checks a plain block. Both reject damaged headers, lengths
    past the end, unordered keys, wrong boundaries and rows past 32 KiB. `heads` builds
    the four-byte heads of every eighth key and `find` searches with or without them. The
    [binding](../crates/kasumi-frozen-run/src/blocks_makoto.rs) maps each status to the
    Rust message. Rust keeps the files, SHA-256, LZ4 and Zstandard, the directory and
    the buffers. After a failed decode the buffers are empty instead of holding the
    rows before the failure, and no caller reads them.

    The [contracts](../crates/kasumi-frozen-run/makoto/blocks/src/blocks.spec.mkt) fix
    the result of every function for every input. All 2,144 obligations and 17 examples
    pass, and regeneration rejects 42 changes. The C comes from the port's [frozen
    compiler](makoto-port-compiler-patches/frozen-compiler-v3.txt). The inventory
    expected that copying from an earlier part of the output slice would need compiler
    work. It did not. The [findings](makoto-port-compiler-notes.md#findings-of-milestone-63)
    are about speed and proof limits.

    With the feature on, each call in the crate's tests also runs the Rust code and
    compares the results. The crate's 119 library tests pass with it and 110
    without, as do its six other tests. Of five complete runs with the feature one had a
    failure, in a test of an interrupted creation that found a lock busy. The two tests of
    `kasumi-live-node`, the crate's only user, pass with either. The random tests also
    require that Makoto itself answers instead of leaving a block to the Rust code. Of 82
    random defects planted in the generated C the block tests find 57. The others change
    a branch that no block reaches, or no result.

    A longer run under the address and undefined behavior sanitizers encoded, decoded and
    indexed 100,000 random blocks with 3.2 million searches, compared 4.9 million calls on
    damaged blocks and searched damaged blocks 8.0 million times. It found no difference
    and no fault. A read one byte past a block, added as a control, is reported. The
    benchmarks and the sanitizer runs were built with older Zstandard crates than the
    locked ones, which were not on the machine then. The C library in both is 1.5.7.

    The [Lean proof](../verification/lean/README.md#row-blocks-of-frozen-runs) shows for
    models of both sides that encoding, decoding and the index agree on every input, errors
    included, and the heads on every accepted block. Decoding an encoded block gives its
    rows and offsets back.
    The keys of an accepted block increase strictly between its boundaries, and a search
    returns what a scan of all rows finds. The
    [source check](../verification/lean/scripts/frozen_block.py) compares the Rust
    functions and the contract file with the reviewed text and holds digests of the
    code around them. Its self-test rejects 36 changed tokens and 167 other edits. Of
    180 outside edits in four lists it rejects 169. The other 11 change comments,
    whitespace, documentation, unrelated code or a lint table, add a further theorem
    or a trait without an implementation, or edit a version in
    `Cargo.lock` that `--locked` refuses.

    **Independent check, 2026-12-24.** A [second implementer](makoto-port-source-checks/blocks-independent-OWN-RESULTS.md)
    found no wrong result, error or access, and the group means of the release profile
    within 0.02. The [report](../benchmarks/makoto-port/frozen-blocks.md#independent-check-2026-12-24)
    has the checker's table. The check also showed:

    - Safe Rust alone removes the coding gain. `unsafe` is not needed.
    - The worst encoding case is about 0.66×, for rows that copy just over 64 bytes.
      The 13 shapes of the benchmark have no such rows.
    - The CPU time of imports does not differ from its control. They do execute 2.6%
      more instructions, for an unknown reason.
    - The crate's tests pass when production does not call the port. Only the source check
      notices it. The check had missed one such place, the parallel writer, and accepted
      a renamed `std`, other directory limits and tests that were turned off. It now
      rejects these. Of the checker's 150 edits it rejects 126 instead of 107.

    Only reading connects the models with the two sources. The proof takes from the
    Makoto release that its code meets the contract, that every access is in bounds and
    that no sum wraps. It does not cover the hash, the compressors, the callers, the C
    compiler or the calling convention. The
    [benchmark report](../benchmarks/makoto-port/frozen-blocks.md) has the cases in two
    build profiles, the complete stores and the comparison with faster Rust. All
    results are the implementer's. No independent check has been run.

## Measurements and next steps

The [4,150 cases](../benchmarks/makoto-port/README.md) include 415
[primary directory comparisons](../benchmarks/makoto-port/primary.md).
Switching one directory decision at a time measured 0.999–1.002×
Rust across 32 complete queries and 0.998–1.003× in the
[focused repeat](../benchmarks/makoto-port/primary-replay.txt).
Switching all grouped operations together measured 1.000–1.001×
across nine queries. Ratios divide Rust thread CPU time by Makoto
thread CPU time. Above one favors Makoto. Every run shared the host
with other builds. Its 24 cores had load averages of 222–294 when each
process started or ended. The report lists the cases to repeat on a
quiet machine.

Adding IDs to the persistent set has a small reproducible cost. The inline
step measured 0.955–0.968× on IDs that share a 1,024-byte prefix, and
the prepared walks that build a set were about 0.5% slower. The complete
queries do not resolve this difference. The [cause](../benchmarks/makoto-port/primary.md#cause-on-arm64)
is an empty slice that stands in for a missing previous ID.

Measure milestone 52 and check its saved records with these commands.

```sh
export KAMOTSU_EVIDENCE_CACHE=off
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
python3 -B crates/kasumi-query/makoto/regenerate.py --primary
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
    bench_makoto_primary -- --ignored --nocapture --test-threads=1
python3 -B benchmarks/makoto-port/summarize.py --primary
python3 -B verification/lean/check.py
```

The [ordered page decoder](../benchmarks/makoto-port/pages.md) is measured
separately because it is in another crate. In the workspace release
profile (thin LTO, one codegen unit) the parser is slower than Rust in 19
of 23 cases, and the complete decode in 17 of 23. Keys that share 200
bytes give the largest losses, 0.581× and 0.954×. Point reads and scans
through an encrypted store measured 0.995–1.023×. These are medians of
seven processes in thread CPU time, at one-minute load averages of
129–160. An independent repeat of the parser and decode cases at loads of
172–223 gave ratios within 0.02 of these.

The large losses come from the key comparison. Rust calls `memcmp`. The
Makoto source compares words, because the compiler used here emits
`memcmp` only for a function that compares two whole slices, and both keys
lie in one page. [Hand edits](../benchmarks/makoto-port/pages.md#where-the-parser-loses)
of the C that call `memcmp` measured 0.946–1.064× Rust. A page with one
entry compares no keys and still measures 0.860×, a difference of about
5 ns. The cause of that was not traced.

The profile in the commands above favors Makoto for this parser. With
`lto=off` and 16 codegen units the Makoto times do not change and the Rust
times about double, so the same parser measures 0.811–3.007×. Compare a
kernel in the shipping profile before drawing a conclusion from a ratio
measured only in the other one. That applies to the earlier milestones,
whose tables use `lto=off`. Repeating them is open.

In a [database workload](../benchmarks/makoto-port/pages.md#database-workload)
two of eight runs with the Makoto decoder missed the 10-second deadline of
a durable write, and none of eight with Rust. Both executables then
missed it in one of five simultaneous rounds. The counts do not
distinguish the two (one-sided Fisher test, 0.23). The workload decodes
about 35,000 pages, by the count of a scratch build, and the decoders
differ by less than 1 µs a page. That cannot use up the deadline. The
implementer attributes the misses to a stalled host. This is plausible
but not established, so repeat the workload with a log of each write and
synchronization before enabling the feature.

Measure the decoder and check its saved records with these commands.

```sh
cargo test --release --locked --offline -p kasumi-store --features makoto-pages --lib -- \
    --ignored --nocapture --test-threads 1 makoto_bench
python3 -B benchmarks/makoto-port/summarize.py --pages release
```

Milestone 54, the [learned model](learned-scan.md), is entry 54 below
with its [measurements](../benchmarks/makoto-port/learned.md). The
rest of the ordered page module and [other candidates](makoto-port-inventory.md#3-roadmap-after-milestone-52)
are in the inventory. A candidate for a later milestone is the
paging in [`LogicalIds::visit`](../crates/kasumi-query/src/logical_ids.rs),
which reads 32 rows at a time and rejects an oversized or unordered page.

For each kernel, replay the Makoto source contracts and test the compiled
function from the Rust caller. The [native export interface][export] leaves
the caller responsible for input validity and loan lifetimes. Stage S0
trusts the compiler and native toolchain. Proof replay alone establishes
neither the foreign calling convention nor a complete query result.

## Language limits and compiler opportunities

- **Optional borrowed slices.** A Makoto function cannot take
  `Option<&[u8]>`. The 0.2 checker rejects it with `E0214` as a stored
  reference. The directory step takes a slice and a count
  instead, and the Rust binding substitutes an empty slice when no
  previous ID exists. On ARM64 this adds a compare and two selects to
  code that otherwise tests the pointer once. An optional entry for
  borrowed slices, like the existing `optional_` entries for integers,
  [compiled to the same instructions](../benchmarks/makoto-port/primary.md#set-admission)
  as Rust in a standalone reproduction.
- **Recursive specification functions.** The proof profile admitted the
  recursive ID order only with an interval measure, `decreases end - i`,
  and a first branch on `end <= i`. Passing the end as a parameter
  satisfies both.
- **Dependency names.** A path dependency must use the name in its
  manifest. Every package here is named `kasumi`, so
  [regeneration](../crates/kasumi-query/makoto/regenerate.py) copies `rank`
  and `posting` under their library names before checking `primary`.
- **Whole parsers.** The page decoder compiled as ordinary Makoto in one
  C call per page. The native prover closed a recursive byte order, the
  words that implement it, the first failure over 128 entries and the
  offsets. It needed 46 lemmas and no Lean proof script.
- **Big-endian loads.** Clang folds shifts and ORs of adjacent bytes into
  one load and a byte swap when the terms nest as in
  [`four`](../crates/kasumi-store/makoto/pages/src/page.mkt). This refutes
  the expectation in the gap analysis.
- **Guards and bounds.** The emitter keeps a defined fallback for a read
  that only a contract bounds. Repeating the bound as a test before the
  read let clang remove every division from the page decoder.
- **Order of ranges in one buffer.** The compiler used here has no
  `memcmp` form for them. A candidate compiler recognizes the plain byte
  loop and brings the long prefixes to 0.917–0.965×, but lowers three
  shapes with 20-byte keys by 6–14%. The plain source has 425 fewer lines.
  It was not adopted.
- **Contracts are not compared with a reference.** Nothing detects a
  contract that says less than before. A check that lists the exported
  contracts beside the generated C would.

## What remains before a server rewrite

| Component | Work needed |
| --- | --- |
| [Query engine](../crates/kasumi-query/Cargo.toml) | Preserve the [exact decimal fallback](../crates/kasumi-query/src/exact.rs) and Tantivy/Lindera analyzers. [Score calculation](../crates/kasumi-query/src/search.rs) uses `f32`, outside the [0.2 language profile][services]. Makoto can already order those scores using integers. |
| [Server](../crates/kasumi-server/Cargo.toml) and [replication](../crates/kasumi-raft/Cargo.toml) | Replace Tokio's async execution, Tonic gRPC and OpenRaft or keep a Rust service boundary. Makoto tasks have different scheduling semantics and the language excludes `async`/`await` and user-defined `extern fn`. Check wire compatibility, cancellation, quorum reads and retries after ambiguous writes. |
| [Durable store](../crates/kasumi-store/Cargo.toml) | Makoto's [in-memory key-value example][store] covers lookup, mutation and undo. A durable port must also preserve deployed bytes, encrypted storage, crash recovery, compaction and snapshot publication. Exercise [deployed-format fixtures](COMPATIBILITY.md#deployed-persisted-formats) and fault-injected restarts before switching writers. |

Retain the existing [Lean checks](../verification/lean/README.md). Where
they extract decisions from Rust, reconnect them to the replacement code.
Repeat [release qualification](production-release.md) on Linux before
claiming production parity.

[export]: https://github.com/soramitsu/makoto/blob/5fbe2f91b2c91642776bc55b347a7254eb9a72b44c7c6b9532d33a2089fe2c5b/kotowari/05-toolchain.md#119-c-and-rust-export
[services]: https://github.com/soramitsu/makoto/blob/5fbe2f91b2c91642776bc55b347a7254eb9a72b44c7c6b9532d33a2089fe2c5b/kotowari/09-services.md#1-language-profile
[store]: https://github.com/soramitsu/makoto/blob/5fbe2f91b2c91642776bc55b347a7254eb9a72b44c7c6b9532d33a2089fe2c5b/examples/0.2/kvstore/README.md
