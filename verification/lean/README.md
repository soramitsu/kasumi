# Kasumi command proofs

Run the complete check from the repository root.

```sh
python3 verification/lean/check.py
```

The check uses Python 3.11 or later, Cargo from the repository toolchain, and
Lean 4.30.0 with Lake. The proof library uses the bundled Lean libraries. The MIR checks use the pinned 64-bit Rust toolchain and cached Cargo dependencies for an offline build of kasumi-types. The dispatch check also builds kasumi-client and reads the generated Tonic Rust from Cargo’s active output directory.
Cargo enumerates the workspace binaries offline. The Python checks read Rust
and protobuf source, compare the extracted decisions with the checked-in Lean
modules, and reject unsupported changes to the fragments they recognize.
The [ranking extractor](scripts/text_rank.py) compiles the query comparator
twice with the pinned toolchain, once with `makoto-rank` and once without.
With present scores and equal IDs, it translates the two straight-line
LLVM predicates to bit-vector expressions. [TextRank](Kasumi/TextRank.lean)
proves their equality over all input words. The source check separately
requires the positive-zero default and ascending ID tie-break.

[Packed membership](Kasumi/PackedMembership.lean) proves that, for IDs of
equal width with a common prefix before the last eight bytes, a successfully
populated bitset answers suffix membership exactly. This includes repeated
inserts, arbitrary byte values, wrapping offsets and out-of-range lookups.
The [source check](scripts/packed_membership.py) matches the Rust and Makoto
operations, generated compact, high and mask helpers, the host's width
check and big-endian suffix load, and the bitset accesses.
The proof assumes the prefix invariant and successful construction. It does
not verify allocation, compiler correctness or the surrounding query plan.

[Classifier words](Kasumi/ClassifierWords.lean) proves that comparing
equal-width big-endian words gives lexicographic byte order. The proof
covers joining overlapping 32-bit loads for 4–7 bytes and comparing
overlapping 64-bit loads for 8–16 bytes. Given a common prefix, it also
covers an eight-byte suffix and a prefix probe that resolves ties by
comparing the entire ID. The generated single-word and two-word
`Ordering` values agree with the Makoto comparison tags. Reading the last
words only on a tie of the first ones gives the same order. The
[source check](scripts/classifier_words.py)
matches the Makoto operations, Rust key loads and comparators, the
arguments passed to the generated functions and the order tag decoder.
The proof assumes correct width and prefix selection, byte loads,
and host interpretation of ordering tags. It does not verify the
compiler, index traversal or the grouping algorithm.

The [classifier offset proof](Kasumi/ClassifierOffset.lean) shows how
the minimum candidate reserves eight bytes for comparison. The offset
shrinks to the longest allowed prefix shared with the maximum candidate
and each posting's extrema. An eight-byte minimum immediately gives
offset zero. For larger minima, the offset must retain at least eight
shared bytes or the entire available prefix when that is shorter.
The [source check](scripts/classifier_offset.py) covers the byte loop,
checked subtraction, threshold, slice bounds and endpoint visits.
The bounded entry clips the incoming limit to both lengths. Equal
slices return that length immediately. Otherwise it calls the ordinary
prefix scan. Lean proves that this computes the smaller of the limit
and the true common prefix for arbitrary limits. During an interval
walk the limit always fits the first ID, which also makes the Rust
reference's single length check safe.

The ordinary scan returns zero for empty inputs and checks byte
equality directly for a single byte. It compares the first and last
words for lengths 2–3, 4–7, 8–16 and 17–32, using words of two,
four, eight and sixteen bytes respectively. Lean proves that dividing
the trailing-zero count of two XORed little-endian words by eight
gives the number of matching bytes. This includes an all-zero XOR,
so for lengths 2–16 no separate final equality test is needed.

For lengths 33–48 the scan first compares bytes 0–15 and 16–31.
Only if those words agree does it load the last 16 bytes. For 33
bytes the last load overlaps 15 known bytes. For 48 there is no
overlap. The proof checks both cases and every length in between,
including a mismatch in the middle word before the last window.

Beyond 48 bytes the scan compares the first 16 bytes once. A match
allows a slice equality check on the remaining bytes. When they differ,
the mismatch helper scans that suffix in eight-byte chunks and ends
with a byte loop. The proof checks that the two suffixes have equal
length, that restoring the 16 skipped bytes stays within the input,
and that all loads fit.

Every byte string between two inspected endpoints shares the resulting
prefix, even when it ends inside a UTF-8 code point. This assumes the
host supplies correct bytewise extrema. An interior key can be shorter
than both endpoints. The proof connects the offset to the suffix and
prefix comparators under their individual width checks.

The [per-key eligibility proof](Kasumi/ClassifierEligibility.lean)
connects that interval to each word load. It checks the generated
predicate over all 64-bit widths and offsets. Testing the offset
first prevents unsigned subtraction from wrapping. The width of a
suffix is exact, while a prefix must have at least eight bytes left.
The first surviving ID selects a strategy. Later candidates and tree
keys are checked individually. With valid interval extrema, the selected
ordering and equality agree with full byte comparisons, including a
short interior key and a prefix tie. The proof assumes that equal
pointers to the same string denote equal bytes and that the slice
and tree APIs obey their contracts.

The [eligibility source check](scripts/classifier_eligibility.py)
matches Makoto, generated inline entries and the Rust bindings.
The [words](scripts/classifier_words.py) and [bins](scripts/classifier_bins.py)
checks connect them to constructors, comparators and caller dispatch.

The [tiny-key proof](Kasumi/ClassifierTiny.lean) checks the lookup
strategy, candidate admission and fixed-width comparison over all 64-bit
inputs. If the first key and both endpoints have the same length from
four through seven, that length selects the fixed width. A candidate
longer than seven bytes always uses string lookup. For shorter keys,
the fixed comparator checks both the candidate and tree owner against
the selected width. This ensures the array conversion succeeds and both
four-byte loads fit. A width mismatch falls back to ordinary tiny lookup,
which compares packed words at equal lengths and strings otherwise.
The result agrees with byte ordering and equality for arbitrary interior
keys, including empty keys and candidates too wide to pack. The proof
assumes the host loads and tree lookup obey their contracts.

The [tiny source check](scripts/classifier_tiny.py) covers Makoto,
the generated predicates and tags, Rust bindings, and lookup decoding.
The words and bins checks also bind the shared width predicate, both
comparators and the four fixed-width dispatches.

The [short-key proof](Kasumi/ClassifierShort.lean) checks the inclusive
8–16 byte range and the shared exact-width predicate. A candidate
outside this range uses ordinary lookup. A tree key of another width
uses string order before any word load from that key. At equal widths
the predicate justifies both loads. An eight-byte ID needs one word,
and for nine through sixteen bytes the final word settles a tie on the
first. The result agrees with byte order and equality for every owner.

The [source check](scripts/classifier_short.py) connects admission and
membership to singleton and multi-key postings. The words and bins
checks cover the constructor, comparator and direct or failed-inspection
dispatch. For a successful ordered scan, `matching_tail` counts the
initial matching run and leaves the first miss unconsumed. Restoring
the seed to that count in `collect_runs` fits the original posting.
The result assumes correct byte loads, an ordered set obeying its
comparison contract and a finite iterator with length fitting the
64-bit counter.

The [matched-ID proof](Kasumi/ClassifierBins.lean) models the forward
counter and the remaining iterator in both `shared_prefix` and
`matching_tail`. Each increment follows a successful probe and consumes
one candidate, so the counter cannot carry even if the last increment
reaches the maximum word. The generated low word agrees with Rust
addition at every step. A miss or cancellation leaves the current ID
unconsumed. The shared cursor uses host observations of bounded
lookahead and owner identity. The ordered tail uses membership, which
also accepts equal IDs with different owners.

The [histogram check](scripts/group_histogram.py) checks both counter
selectors and their bindings to the same unsigned Makoto increment.
The [prefix](scripts/classifier_bins.py) and [tail](scripts/classifier_short.py)
checks bind the zero initial counts, cancellation before lookup,
iterator advances and returned counts.

The [run schedule proof](Kasumi/GroupSchedule.lean) checks the three
generated functions against Makoto over all 64-bit inputs. The bit
test subtracts one before checking for zero. At zero the subtraction
wraps to the maximum word and the final check rejects the probe.
On nonempty tails, the group lookup runs at opportunities 1, 2, 4, 8
and successive powers of two. Each singleton advances the opportunity
with saturation. A longer run resets it to one. An absent or exhausted
tail preserves it.
For an uninterrupted scan, the lookup decision, count, remaining IDs
and next opportunity agree with Rust. The count plus the number of
remaining IDs equals the initial length including the seed. That length
must fit a 64-bit word, so the wrapping increment of the tail count is
exact even for the largest valid run.

The [schedule source check](scripts/group_schedule.py) binds the
Makoto operations, generated inline Rust, host selectors, seed removal,
tail scan, count update and ordered fallback call. The proof takes
the dictionary result and finite posting as inputs. Query admission,
sampling and cancellation are outside this step.

The [sample proof](Kasumi/GroupSample.lean) covers the next step in
`collect_runs`. For every 64-bit input, the generated start, record
and full decisions agree with Makoto. Each write uses the prior length
as an index below eight. A run that saves a read leaves the partial
sample intact and disables further sampling across postings.

The [sample source check](scripts/group_sample.py) binds those decisions
to the accumulator and the outer loop exit. Given positive run lengths,
as established for successful schedule steps, fallback occurs exactly
when more than eight IDs matched and the first eight runs each count one
ID. The saved IDs are those eight seeds in visit order, later runs
remain unread and subtracting eight from the match count is safe.
This result ends before sorting and merging the seeds into the ordered
candidate scan.

The [posting selection proof](Kasumi/GroupPosting.lean) checks the
guards before `Structured::group_postings` dispatches on a filter.
After a successful leaf and field lookup, at least two rows must match,
twice their count must fit within the collection, the dictionary size
must differ from the collection size and the field must be scalar.
The inclusive upper bound also holds for odd collection sizes.
The [source check](scripts/group_posting.py) binds all six field tags,
the Makoto functions, inline Rust, both filter paths and the candidate
count at the caller.

An equality lookup must find a posting of exactly the candidate length.
After successful range setup and iterator reservation, each cancellation
check precedes skipping a missing or null key. The first distinct value
that takes the count above half the candidate length stops the walk
before adding that posting's length or checking another key. Counts
carry across the 128-slot page boundary. Finishing the walk requires
the row sum to equal the candidate length for acceptance. If selected
postings are nonempty and their combined length fits the collection,
both running counters fit a 64-bit word.

For both paths, if the selected IDs are distinct and each is a candidate,
acceptance implies they are a permutation of the candidates. These are
assumptions about the index and the filter result. The refill proof
below carries this result through iteration over the saved page and tail.

The sparse path uses the same dictionary comparison before reserving
an iterator. If all scalar postings are nonempty and their combined
length fits in the collection, equality of dictionary and collection
sizes forces every posting to be a singleton. No selection of those
postings can meet the sparse walk's minimum average. This excludes
acceptance without assuming what errors a skipped walk would raise.

The [sparse range proof](Kasumi/GroupSparse.lean) starts after
`Structured::sparse_run_postings` has a scalar range and an iterator
reservation. The [source check](scripts/group_sparse.py) binds the
four Makoto decisions, generated inline functions, feature selection
and the single and multiple posting paths. Rounding the quotient up
when there is a remainder works through the maximum unsigned word.
A nonempty selection succeeds exactly when all cancellation checks
pass, the total fits the candidate cap, eight times that total is
strictly below the collection size and there are at least two rows
per distinct value on average.

Each posting checks cancellation first. A cap error takes precedence
over declining the range at the one-eighth cutoff. The same order
applies after the first 128 postings. The proof assumes the range
iterator supplies nonempty disjoint postings in order and takes
cancellation observations as inputs. Given a total bounded by the
collection size, both counters fit a 64-bit word at every prefix.
The reported count matches the number of IDs gathered from those
postings. Iterator implementation and workspace admission remain host
responsibilities.

The [candidate proof](Kasumi/GroupCandidate.lean) covers the four
decisions in `FieldIndex::candidates`. Its [source check](scripts/group_candidate.py)
matches the Makoto estimate and strict replacement test, the generated
inline code, the feature binding, the candidate collector and the
two-cursor visitor. The range and probe checks cover the reused
addition, cap comparison and shorter-side predicate. Each selector
can switch independently to Rust. For any sequence of selected postings
the two callback folds return the same IDs or the same first failure.

Whole-collection unions charge the smaller of the collection size
and the sum of the two lengths. That bound holds even if the sum
overflows a word or the sets overlap. A conservative charge can fail
before any cancellation poll even when the distinct union would fit.
The existing base wins a tie. On admission the loop polls once per ID
in the smaller set, then checks the actual size. A singleton bypasses
this estimate and tests membership only for a subset.

A subset tie selects the posting as the left cursor. A merge polls
on comparisons and an ordinary probe polls once per left ID. A failed
reservation for the second cursor due to workspace exhaustion adds a
poll before falling back to probes. Other workspace errors propagate.
Both successful paths collect the intersection, charging the growing
set after each hit. For a nonresident source the absence walk retains
exactly the supplied IDs missing from the presence set.

The model represents IDs by ranks in their strict order. It assumes
finite sets with distinct members, an ordered cursor for each merge
input, ordinary set membership and insertion, and a collection size
that fits in 64 bits. The host supplies posting lookup, traversal
order, cancellation outcomes, the cost choice and workspace results.
The proof checks cursor selection and membership. It does not model
pointer identity, the allocator or tree sharing.

The [Boolean candidate proof](Kasumi/GroupBoolean.lean) covers the
six size decisions in `Structured::candidates` and `complement`. Its
[source check](scripts/group_boolean.py) matches the posting arithmetic,
generated inline bindings, feature and benchmark selectors, the host
loop through the Boolean branches and both complement walks. The
candidate, probe and range checks cover the three reused predicates.
Every combination of the six test switches gives Rust's result or
first failure for the same child outcomes, root sharing and polls.

A disjunction keeps the larger root, retaining the accumulator on
ties. Shared roots and an empty smaller side need no insertion polls.
Otherwise each smaller-side ID incurs one poll before insertion. Only
then does the caller charge the distinct union size, so cancellation
during this walk takes precedence over an oversized result. The proof
shows that a successful fold contains exactly the IDs in the child
sets, without duplicates and within the limit.

A negation of `All` returns an empty set after the entry poll. Other
negations propagate a child error or charge the saturating difference
before the first complement poll. For distinct IDs with exclusions
drawn from the input set, the charged size is exact. Removing the
excluded IDs polls only those IDs, including at the half-size tie.
A larger exclusion scans and polls the entire input. Both paths keep
exactly the IDs outside the excluded set.

The conjunction proof starts with the host's selected child order.
Each child receives the preceding survivors. An empty result stops
the fold even if the next child would fail. If each successful child
restricts its input by the corresponding predicate, the final members
are exactly the input IDs satisfying all the predicates.

The model assumes ordinary finite set operations, equal membership for
shared roots and lengths representable in 64 bits. The host supplies
the recursive child outcomes, entry and loop polls, pointer equality
and any scan, planning or range-intersection shortcut. The proof does
not establish the allocator's sharing behavior or verify the child
evaluators recursively.

The [narrow range proof](Kasumi/GroupNarrow.lean) covers the indexed
range leaf in `Structured::candidates`. Its [source check](scripts/group_narrow.py)
matches the Makoto operation, its generated saturating multiplication,
the two benchmark selectors, the lazy estimate and the record callback.
The [sparse projection](scripts/group_sparse.py) checks
the reused cutoff and comparison. The [Boolean projection](scripts/group_boolean.py)
checks the entry poll and the prefix through the preceding match arms.

For every pair of unsigned 64-bit counts, comparing the remaining size
with the rounded-up eighth of the collection agrees with Rust's strict
test using saturating multiplication. Overflow and equality both fail
the test. After a successful entry poll and field lookup, the host
requests an estimate only when record reads are allowed, the test is
an indexed range, the surviving root differs from the collection root,
and the cutoff succeeds. A missing estimate selects the fallback. A
failed estimate propagates its error. Only a known estimate strictly
larger than the remaining set selects direct record reads.

The proof preserves the chosen route and direct read sequence for all
four combinations of the two switches. It covers preparation failure,
source failure, cancellation before validation inside the callback,
a missing record and a live identity mismatch. Live rows use the body
field and archived rows use the stored indexed field. Failure stops at
the first bad row, including that row's read. A successful walk reads
all survivors in order and returns exactly the matching IDs.

The model takes the field lookup, type and root guards, estimate,
preparation outcome and ordered record observations as inputs. It
assumes distinct survivor IDs and a source that validates each loan.
The host supplies cancellation outcomes and field evaluation results.
The proof ends at the exit to the posting or scan fallback and treats
source internals and field evaluation as opaque.

The [stored candidate proof](Kasumi/GroupStored.lean) covers
`Structured::stored_candidates`. The [source check](scripts/group_stored.py)
binds its two recursive loops and the three policy switches to the
`empty` and `visit` posting predicates checked by the Boolean and
range projections. Every selector mask preserves the returned IDs,
fallback, failure and retained byte count in the model.

A conjunction passes the previous survivors to the next child and
stops at the first empty result. Successful results have the same
membership as intersecting all child predicates. Each disjunct receives
the original restriction. An empty union takes ownership of the next
posting. Otherwise the loop polls for cancellation before testing for
duplicates. Only new IDs consume capacity, and the strict check before
reservation is equivalent to testing the mathematical successor against
the cap. The proof establishes distinctness, membership and the size
bound of successful unions.

The model assumes 64-bit lengths and represents a set by its members.
It takes the ordering result, child calls, cancellation polls and
reservation outcomes as inputs. The membership theorems require
successful children to implement their predicates, and union children
to respect the cap and return distinct IDs. The proof assumes a
consistent workspace ledger with successful releases and scope cleanup.
Fallback and failures retain zero additional bytes. The provider and
peak admission remain outside this proof.

The [stored leaf proof](Kasumi/GroupLeaf.lean) covers a resolved field in
`Structured::stored_leaf`. Its [source check](scripts/group_leaf.py)
matches the predicate mapping, the complete callback and the four
policy choices. The [range](Kasumi/GroupRange.lean) and
[refill](Kasumi/GroupRefill.lean) projections check the shared slot
and strict-order predicates. All 16 combinations preserve the result,
including errors, fallback and the additional bytes in a successful
batch.

Each callback checks cancellation before the restriction. Only retained
IDs need a slot. A full candidate set fails before reservation, and a
failed reservation takes precedence over an order error. Existence and
equality postings must advance beyond every retained ID. The proof
shows that the Makoto ID loop and the generated byte comparison agree
for arbitrary byte strings, including equal IDs and strict prefixes.
It also covers the published contract of `rank::id`. The recursive
`order` equals lexicographic byte order, and the loop invariant holds
at every index reached with equal earlier bytes.
Range and membership postings may move backwards between scalar values
but must still reject duplicate retained IDs. A source that declines
after any successful callback returns a corruption error, even if every
ID was filtered out. A declined visit permits fallback exactly when the
source made no callbacks.

Successful leaves satisfy the stored candidate bounds and membership
requirements for the supplied rows. The model represents IDs by
order-preserving ranks of their UTF-8 bytes and assumes 64-bit lengths,
correct set operations and a provider that propagates callback errors.
It takes the field lookup, source rows and final status, cancellation
polls and workspace charges as inputs. Whether the source implements
the requested predicate is a separate assumption.

The [primary directory proof](Kasumi/GroupPrimary.lean) covers the IDs
that a selected source lends to an unfiltered request and to a collection
without field postings. Its [source check](scripts/group_primary.py)
matches the Makoto step and its contracts, the complete generated Rust,
the six policy choices, both callbacks, the completion paths, the
universe selection and the workspace ledger.

For all byte strings and 64-bit counts, `admit` returns 0 exactly when an
ID is retained and it does not come strictly before the new one. Otherwise
it returns 1 at the limit, 2 when the count equals the slots and 3 in all
other cases. The predecessor is ignored at count zero. `grow` equals the
saturating Rust expression without overflowing, never exceeds the limit
and adds a slot whenever there is room. All 64 selector masks preserve the
IDs, errors and retained bytes of both callers.

Each callback polls for cancellation, then checks the order, the limit and
the workspace, and reports the first failure. A repeated ID at a full limit
is therefore corruption here but a budget error in a stored leaf. A full
result vector reserves the next buffer, requests exactly that capacity and
releases the old buffer. The peak covers both buffers and all retained
strings. The new string is reserved afterwards, and the push always has a
free slot. A candidate set makes one reservation before each insertion.
Within the accounted states the release cannot fail and no unreachable
match arm is entered.

A successful walk retains exactly the lent IDs, strictly increasing and
within the limit. A source that declines after lending an ID is a partial
directory. One that declines before the first ID continues with the logical
row roots, or with the stored postings if none are installed. A caller's
restriction takes precedence over the directory, which takes precedence
over the collection's own IDs.

The proof assumes a 64-bit `usize`, that Rust orders strings by their UTF-8
bytes and that `OrdSet` operations match a finite ordered set, with
`get_max` the largest member and `len` exact. The callbacks then supply no
predecessor exactly at count zero, which Rust checks only with
`debug_assert`. `reserve_exact` is taken to request the stated capacity.
The live baseline of a walk is at least the floor of its workspace scope.
Allocation, the provider's answers, the size estimates and the opaque
errors are inputs. The source must stop at the first callback error and
return it. The source's own polls, the paging of logical row roots, the
constant filter and the pointer comparison for the resident set are inputs
as well. The generated C is outside this check.

The [conjunct ordering proof](Kasumi/GroupConjunct.lean) covers
`Structured::conjunct_order`. Its [source check](scripts/group_conjunct.py)
connects the two loops, the adaptive budget and the sort comparator
to the Makoto and inline operations. All three independent switches
preserve the exact sequence of child positions and budgets consulted,
the first error and the final order.

The native comparator orders tuples of the Boolean unknown flag,
estimated size and source position. The proof equates lexicographic
tuple order with the decoded byte export for every pair of Boolean
flags and all 64-bit sizes and positions. The general byte export
preserves the order of arbitrary flag bytes, including pairs of
distinct nonzero bytes.

The first pass keeps children other than direct range leaves in source
order. The second pass visits the remaining children in source order,
starting with the smallest of the universe size and the known estimates
from the first pass. Every subsequent known estimate can lower the
budget again. Unknown estimates leave it unchanged. A zero budget still
allows a later error to propagate.

On success, every original position occurs exactly once. Known estimates
sort by size before unknowns, even at the largest machine word. Source
positions resolve ties across both passes. The comparator has a unique
ordered permutation, so even different unstable sorts give the same
result if each meets that contract. The model takes each child's range
classification and fallible estimate function as inputs. It assumes
64-bit lengths and positions. It leaves the Rust sorting algorithm,
allocation and the accuracy of estimates outside this proof.

The [non-range estimate proof](Kasumi/GroupCard.lean) covers every arm
of `Structured::estimate` except indexed ranges. Its [source check](scripts/group_card.py)
connects the seven selector bits, the Makoto and generated inline
operations, the child loops and the scalar lookups. Every selector mask
preserves the result and the length of the ordered prefix consumed.

A conjunction takes the minimum of all known estimates. It skips unknown
children and still propagates a later error after reaching zero. A
disjunction stops on the first unknown or error, even if its sum already
reached the universe size. On success it caps the sum at that size.
An IN list counts repeated values, assigns zero to absent postings and
stops on the first lookup error. Its sum saturates at the word limit.
Only resident absence reads the missing key, with the result capped at
the universe size. Nonresident absence uses saturating subtraction.
Presence returns the full present count. The proof checks the native
minimum and both existence interfaces. The byte export maps every
nonzero resident flag to one before subtracting from two. Passing the
two nonzero tests to the Boolean helper gives the same result for
every pair of bytes. The planner passes its Boolean flags directly.

The proof takes the ordered child results, index availability, scalar
lookup outcomes and 64-bit posting lengths as inputs. It distinguishes
error tags and preserves unknown estimates. The caller supplies the
resident flag. Index contents, scalar conversion and the accuracy of
each child estimate are outside this model.

The [range estimate proof](Kasumi/GroupEstimate.lean) covers the
indexed range arm of `Structured::estimate`. Its [source check](scripts/group_estimate.py)
connects the three sparse operations, the saturating export of
`posting::rows`, their generated inline Rust, the four independent
benchmark selectors and the range loop. The proof preserves the result,
visit count and early stop for all 16 combinations of implementations.

The cap is the smaller of the budget and 4,096. The estimator returns
the exact sum when both the row count and posting count fit, including
ties. Otherwise it reads through the first posting that exceeds either
cap and returns the larger of the universe size and the saturated sum
through that posting. Even if postings have zero rows, the loop inspects
at most one more posting than the cap. For a narrow range that passes
the earlier guards and strict one-eighth cutoff, the survivor count is
the budget. The proof shows that this caller chooses direct reads
exactly when the estimate stops early.

The proof assumes a successful index lookup and takes the range
conversion outcome, emptiness test and ordered posting lengths as
inputs. Conversion failure propagates as an error. Empty intervals
return zero without any visits. The model assumes unsigned 64-bit
counts and leaves index traversal, other estimate branches and
benchmark instrumentation outside the proof.

The [batched count proof](Kasumi/GroupRow.lean) checks
`ScalarRange::row_count` and `excluded_tail`. Its
[source check](scripts/group_row.py) covers the Makoto decisions, inline
Rust, eight component selectors and both loops. A short batch finishes
without a probe. After 32 keys, a one-sided range can probe the opposite
edge once. Missing and null keys consume slots but add no rows. The
eighth slot can find a match or observe exhaustion. Eight skipped keys
require resuming strictly after the last key in the batch. Each full
batch and the final count have separate cancellation checks, including
an empty final batch. Cancellation precedes the inclusive row limit.

The proof assumes a fixed ordered dictionary, disjoint postings with
64-bit presence and null counts, and an iterator yielding precisely the
matching non-null postings. In the chosen probe direction all non-null
rows from the first match onward must belong to the range. Under these
conditions both additions fit and a successful complement subtracts
without underflow. Makoto and Rust agree on the exact count or first
error for any sequence of poll results. The host supplies the dictionary,
strict range iterator and cancellation results.

The [scalar range proof](Kasumi/GroupRange.lean) checks
`ScalarRange::visit` and `ScalarRange::cardinality`. The
[source check](scripts/group_range.py) ties four Makoto operations and
their inline bindings to the host loop, callback and candidate collector.
For every successful prefix, cancellation is checked before the optional
visit limit. At the limit the next callback never runs. Within a subset
the collector omits the visit limit. With no cancellation this reduces
to a left fold that propagates the first callback error.

Cardinality always limits the number of values visited. It adds the
entire next posting and increments the value count before applying the
inclusive row cap. The proof assumes nonempty postings with distinct
IDs across the range, all drawn from a collection whose length fits an
unsigned 64-bit word. Both counters then fit at every prefix, including
a posting that would exceed the row cap. Neither inline addition can
carry. The Makoto and Rust paths produce the same error or the exact
row and value totals. The row count and failures agree with the charge
used by the range intersection proof. The ordered postings, cancellation
results and effects of callbacks outside cardinality remain inputs.

The [range intersection proof](Kasumi/GroupProbe.lean) checks
`Structured::intersect_range_posting` after the resident conjunction
planner selects a scalar range and a compatible second test. The
[source check](scripts/group_probe.py) binds both Makoto predicates,
the generated inline comparisons, the Rust callers and the two passes
over the range. The first pass polls cancellation before charging
a value and its rows. A budget failure propagates even if the other
posting would be absent. An empty range succeeds without using the
second key. After a successful lookup, a smaller or equally long posting
requests fallback before any merge estimate. A larger posting falls back
only if the existing cost helper selects a merge.

During a direct intersection, each range ID is polled and tested for
membership in the other posting. The selected owners are exactly the
intersection and their count fits the candidate limit. The proof assumes
a stable range of nonempty disjoint postings whose combined lengths fit
the collection, accurate lookup and membership results, and a set that
retains the inserted IDs. It takes the second key lookup, cost estimate
and cancellation observations as inputs. Planning the conjunction and
executing the fallback remain outside this proof.

The [posting refill proof](Kasumi/GroupRefill.lean) checks the two
decisions in `PostingPage::refill` and the page branch of
`GroupPostings::next`. The [source check](scripts/group_refill.py)
binds the Makoto functions, generated inline code, ordering tags, range
bounds, slot writes and cursor update. A bounded enumeration can reach
the comparison only at slot 127. The current key must be strictly less
than the inclusive last key to save another cursor. At 256 postings
the second page clears the cursor. At 257 it resumes after posting 256.

The native slot constructor excludes the largest word before the
increment. The proof checks that every successful construction permits
adding one without overflow and that testing the successor against
any capacity agrees with the guarded Makoto expression. A rejected slot
cannot satisfy the comparison, even at zero capacity. The native ordering
test agrees with the tagged predicate for all three ordering values.

For fewer than four fresh pairs, the portable `Slot::check` loop tests
the guarded increment directly. Otherwise it checks whether capacity
minus index, with unsigned saturation, equals one. Four or eight pairs
use two equal blocks. Lengths above 32 use blocks of 16 only when
divisible by 16. Other nonempty lengths use one block. The proof checks
that the chosen width divides the length and each backward step covers
a full block, preserving alignment. Each forward pass changes only the
positions in its block. Every output agrees with its own checked slot,
including when the input length is zero or either word is maximal.
On little-endian AArch64 with NEON enabled, two or four pairs use
a separate path. The [projection](scripts/group_refill.py) checks the
target guard, lengths, indexed operands, intrinsics, control words
and stores. The proof models unsigned saturating subtraction in
each lane and equality against one. The lookup indices select the high
byte of each all-ones or all-zeros mask, at offsets 7 and 15 in one
register or 7, 15, 23 and 31 in two. Shifting each selected byte
right by seven gives a zero or one in input order. All input indices
are in bounds. The combined result agrees with checked comparisons
at every width whether the guard is enabled or disabled. This relies
on the host intrinsics implementing their specified lane and byte
operations, including little-endian reinterpretation and extraction.
The proof covers the returned Booleans, excluding machine code and
processor status flags.

The proof represents keys by their ranks in an immutable dictionary.
It assumes comparison and range iteration agree on that order and that
the first page and its bounds describe the selected interval. Every
subsequent call returns the next posting in order or stays exhausted,
including after a partial page with unused slots. When the interval
contains the postings whose lengths passed the grouped selection check,
draining it preserves the candidate ID permutation under the same index
assumptions. Dictionary internals and Rust borrow lifetimes remain outside
the model.

The [run page proof](Kasumi/GroupRunPage.lean) covers the candidate
supplier called after fallback. The [source check](scripts/group_run_page.py)
binds the vector charge, Makoto comparisons, Rust gather loop, sort calls
and the caller's choice of page or union. On the 64-bit target, each
reference takes eight bytes. A nonempty page rounds that total up to a
power of two and adds 64 bytes. The quote fits through `2^60` references.
Overflow propagates before the allowance check. An exact allowance
admits the page, and a shortfall of even one byte requests the union.

The proof tracks cancellation before each push. Up to 1,024 gathered IDs
use the small sort and one final check, even for an empty page. Larger
pages use the cancellable sort. Given successful allocation and host
observations of checks and sort results, the proof follows the actual
gathered length. Debug builds also require the match count to agree
with that length. A successful page yields the same visit order as the
union when each is an ordered permutation of the disjoint postings.
The proof assumes the host provides these iterators and sort contracts.

The [grouped totals proof](Kasumi/GroupTotals.lean) reuses the checked
histogram addition and bounded increment. Given a valid dictionary and
at most `matched - 8` visits after fallback, each of the 66 slots counts
its hits exactly. Direct admissions plus pending additions account for
every hit, including missing and null values. Unknown values bypass the
bins. For retained aliases with at most eight sampled hits, both additions
fit and the result includes every subsequent hit once.

For a successful run with room for the seed and tail, each alias receives
exactly the number of IDs consumed. More generally, `add_count` accepts
sums up to and including the largest 64-bit unsigned value. At the first
overflow, the slice retains the updated prefix and the failing entry and
all later entries stay unchanged. The [source check](scripts/group_totals.py)
binds the selectors, slot assignments, post-increment decisions and alias
loop to the call sites. The proof assumes the host supplies the lookup
results, bounds the visit count and completes the grouped admissions.

The [ordinal proof](Kasumi/GroupOrdinal.lean) follows the ranked branch
after retained groups have taken their counts. The initial cost guard
limits the dictionary to 64 entries. Every byte write fits, and the
populated prefix is exactly the increasing sequence of string ordinals
with positive counts. This excludes missing, null and all cleared slots,
including retained sampled keys.

The [source check](scripts/group_ordinal.py) binds that guard, the
Makoto predicates and slot, and the scan and partition call in Rust.
Selection runs only when the limit is strictly below the prefix length.
At equality or above, all ordinals stay in dictionary order. At a valid
pivot, the proof assumes Rust selection permutes the ordinals and puts
every winner ahead of or tied with each excluded entry under the supplied
priority. Returning the left slice then agrees with the earlier
`take(limit)` loop and yields exactly `min(limit, used)` distinct winners.

The [mutation checks](check_classifier_mutations.py) change individual
tokens in memory and require rejection by the corresponding source
checker. Run them separately with
`python3 -B verification/lean/check_classifier_mutations.py`.

The [classifier cursor proof](Kasumi/ClassifierCursor.lean) shows that the Makoto
eligibility and pairing decisions agree with Rust, including saturation of
the 64-bit posting limit. For an admitted nonempty posting with at least
64 candidates the lookahead is twice the rounded-up average spacing,
between 2 and 32 inclusive. The [source check](scripts/classifier_cursor.py)
matches the arithmetic, bindings and selected caller sites. The proof
assumes the supplied lengths and leaves ownership, traversal, workspace
admission and compiler behavior outside its scope.

The [grouped-count cutoff proof](Kasumi/GroupCutoff.lean) checks the
eligibility test after deduplicating `IN` operands. With one to eight
distinct postings and dictionary entries the setup charge is at most
56 and cannot wrap. A positive classification cost plus setup may tie
the document budget but must beat the ordered upper bound. The ordered
walk stops only on a strict excess. For any sequence of 64-bit charges,
its decision equals comparing the full saturated sum to the cutoff.
The [source check](scripts/group_cutoff.py) matches the arithmetic,
bindings and caller sites. The proof assumes correct counts and
intersection costs. It excludes the initial estimate bounds, the
compiler, iteration, workspace and cancellation.

The [whole-collection count proof](Kasumi/GroupBounds.lean) shows that
Makoto and Rust agree on the pair count and the inclusive bounds. It
checks splitting and joining a 128-bit count, the 64-bit remainder
product and the 128-bit minimum. For a scalar partition the pair count
reaches its minimum exactly when each posting length is the floor or
ceiling of the mean. The returned range contains every posting length.
For balanced nonempty partitions the endpoints equal that floor and
ceiling even when the recorded peak is stale. The [source check](scripts/group_bounds.py)
matches the arithmetic, bindings, pair updates and ranked page caller.
The proof assumes positive lengths summing to the row count, their
correct total pair count and a peak at least as large as every length.
Index maintenance, compilation and page retrieval remain outside its scope.

The [winner proof](Kasumi/GroupWinner.lean) covers the inspected branch
of `CountRank::whole_prefix`. For a positive page limit, the Rust and
Makoto steps give the same count and stop decision at every reached
posting. The generated counter checks that the initial count is below
the page limit. Each step preserves this invariant or returns no
successor when the page fills. The proof connects this counter to the
public Makoto step and the Rust reference in the shared host loop.
The probe returns the shortest prefix with enough winners or
misses exactly when too few occur within the first
`min(values / 32, 64)` postings. Using the whole-collection bounds
above, the proof shows that every selected posting ranks ahead of
every unselected posting, including later ties. The [source check](scripts/group_winner.py)
matches the probe cap, direction, winner steps, generated counter,
bindings and prefix consumer. This assumes accurate metadata and
successful iteration in the requested tie order. It excludes compilation,
cancellation, heap execution and response assembly.

The [lowest-count proof](Kasumi/GroupLowest.lean) covers the fallback
to `Fill::whole_lowest`. Both generated Boolean predicates agree with
the Makoto byte tags and the Rust reference. A later posting can
replace the worst winner exactly when its count is smaller. Once
the cutoff is one, no remaining posting can enter the page. The proof
shows that the final heap contains the requested number of entries
and every winner ranks ahead of every discarded posting, including
ties resolved by visit order. The [source check](scripts/group_lowest.py)
matches the caller, bindings, decisions, initialization, scan and heap
updates. This assumes positive counts, distinct increasing scan ordinals,
a positive limit within the input length and successful operations.
The max-heap must preserve its entries and expose the worst at the root.
Compilation, heap internals, cancellation and response assembly are
outside the proof.

The [heap admission proof](Kasumi/GroupAdmission.lean) covers the
computed counts that reach admission in `Fill::top_counts`. Zero counts
never enter the heap. When a push needs more space, doubling with
saturation and clipping to the page limit always admits the next entry
within that limit. In either count direction, the page holds the best
positive counts, keeping earlier ties and returning fewer entries when
there are too few matches. The [source check](scripts/group_admission.py)
covers the decisions, bindings, priority conversion, allocation order
and heap updates. This assumes a positive 64-bit limit, valid counts
in increasing visit order and successful operations with the max-heap
properties above. It excludes the choice of postings to skip or stop
before counting, byte accounting, allocation failures and compilation.

The [remaining-match proof](Kasumi/GroupRemaining.lean) covers the
running bound in `Fill::top_counts`. Given one scalar key per candidate,
distinct keys in scan order and exact intersections, the sum of the
counts is at most the number of candidates. A skipped posting leaves a
conservative bound. A counted posting subtracts exactly its matches,
and a zero balance implies every unseen count is zero. The 64-bit
subtraction agrees with checked Rust arithmetic, including rejection
of an oversized count. The [source check](scripts/group_remaining.py)
matches the array exclusions, initialization of the bound, Makoto
decisions, generated inline code and Rust bindings. It reuses the
heap check for cancellation and error placement. The proof allows
arbitrary frontier decisions and assumes other operations succeed.
It leaves frontier optimality, index consistency, cancellation behavior
and compiler correctness outside its scope.

The [count sort proof](Kasumi/GroupDirection.lean) covers
`CountRank::from_order`. Eligibility requires a page limit below the
number of possible groups, a bound within the group budget and a
leading count. The first group sort decides ties, even after any
number of count aliases or before conflicting group directions.
When no group sort appears, ties use ascending group order. The
selected directions agree with the full lexicographic comparison.
The [source check](scripts/group_direction.py) covers the size guard,
Makoto decisions, generated inline functions, Rust reference, bindings
and result comparator. The proof assumes resolved keys for one scalar
group field, identical document counts for every value alias and
positions in ascending group order. It excludes pointer resolution,
posting counts, heap execution and compilation.

The [request proof](Kasumi/GroupRequest.lean) covers `ranks_counts` and
`posting_only_counts`. A request qualifies for ranking if it has no
limit or its first raw sort field starts with `/values/`. The generated
Boolean helper short-circuits the field read for unlimited requests.
For limited requests with a first field, a separate `matches` function
checks its first eight bytes against the big-endian constant. The
source check requires `#[inline(never)]` on this function. The Lean
proof connects the result of this test to the word export,
including missing and short fields, and checks the Boolean half-collection
test against its byte export. Joint counts qualify immediately for zero or all
matches, or when ordered intersections fit the document budget.
Otherwise the request must qualify for ranking, match at most half
the rows and have a classification estimate that fits the document
budget and beats the ordered bound. The
[source check](scripts/group_request.py) covers the Makoto decisions,
generated inline code, Rust bindings, reference and planner calls.
The proof takes cost estimates as inputs and assumes an available
classification estimate has one to eight dictionary values. It leaves
cost estimation, execution of deferred plans and compilation outside
its scope.

The [classifier intake proof](Kasumi/GroupIntake.lean) checks the two
gates in `classify_in` together with request eligibility. Two to eight
raw operands, a scalar filter, a nonempty collection and a group
dictionary of one to eight values are required before posting lookup.
The Boolean dictionary helper tests the array flag first. The proof
shows it agrees with the byte export for every array flag, dictionary
size and collection size.

Given the lookup results as optional posting identities and 64-bit
posting lengths, the proof shows that missing postings are skipped,
duplicates contribute once and each append fits the eight-slot array.
After each append the generated slot constructor accepts the old
distinct count. Advancing that slot agrees with the total `advance`
export and increments the count by one.
`accumulate` produces the sum of the selected lengths capped at the
largest 64-bit unsigned value. The half-collection cutoff therefore
agrees with testing the unbounded sum. The later eligibility check
supplies the lower bound on distinct postings needed for the
[budget proof](Kasumi/GroupCutoff.lean). The [source check](scripts/group_intake.py)
matches the Makoto decisions, generated Rust, bindings and host code
through posting selection. The proof assumes field and posting lookup
results and consistent posting identities. It excludes lookup execution,
cancellation, errors, subsequent counting and compilation.

The [histogram proof](Kasumi/GroupHistogram.lean) follows the selected
postings through the counting loop. The half-collection cutoff bounds
every intermediate bin. The generated addition and increment therefore
report no overflow and agree with both the saturating Makoto exports
and exact Rust addition. A singleton increments only its matching
slot and a missing group leaves all eight bins unchanged. The output
copies those bins and fills the other 56 slots with zeros.

The [source check](scripts/group_histogram.py) follows the caller from
posting selection through the final copy. For two many-ID postings the
proof checks that a successful pair result or error bypasses the loop.
Otherwise the loop checks cancellation before each posting and propagates
the first error. The model assumes successful admission and workspace
reservation. It takes the pair result, cancellation outcomes, singleton
lookups and partial counts as inputs. Each partial bin must be bounded
by its posting length. Interpreting the sums as document counts also
requires disjoint postings for distinct identities. The proof excludes
workspace management and compilation.

The [classifier proof](Kasumi/ClassifierBins.lean) establishes the partial
bin bound for a single candidate set and a merged pair. Each cursor
consumes a prefix, leaving the first failed lookahead in the tail. Even
if two prefixes increment the same slot, their sum and every later
increment fit the admitted pair length. A single stream fits its own
length even when the general planner supplies nonresident candidates.
The tail model checks cancellation before each probe and uses the last
position on a miss only when a residual is supplied. It updates the
original ordinal before swapping the hit to the front.

The [source check](scripts/classifier_bins.py) covers the selective
planner, single and paired iterators, residual test, key dispatch and
counter updates. The proof takes lookahead, membership and cancellation
observations as inputs and assumes valid dictionary indices and one
probe per remaining candidate. It proves equality to exact arithmetic
for every such trace. Tree search, byte comparison and completeness of
the resident dictionary are outside this argument.

The [residual proof](Kasumi/ClassifierResidual.lean) checks when the
classifier can skip its final posting probe. The posting lengths must
sum exactly to the known, nonzero resident collection size. The
generated optional limit returns a position exactly when the scalar
limit is smaller than the number of postings. The Makoto path reads
the iterator length only after checking for a positive resident size.
The [optional sum](Kasumi/GroupHistogram.lean) is absent exactly on
carry. A sum of the maximum word remains valid. Restoring the maximum
on failure gives the original saturating result. The coverage check
stops at the first failed addition and disables inference, even if
wrapping would give the expected size. Without resident candidates
the planner scans all positions and leaves a miss
unassigned. The generated option helper preserves explicit hits,
including index zero, and uses the fallback only on a miss.

Given disjoint postings of distinct resident IDs, the length test
implies every resident ID occurs in the dictionary. Each swap keeps
every dictionary ordinal in the active positions. A resident candidate
missing from every earlier position must therefore belong to the
current final posting. This uses valid membership observations and
assumes the supplied resident collection contains no duplicate IDs.
The [source check](scripts/classifier_residual.py) matches the Makoto
decisions, generated functions and Rust bindings. The classifier check
covers the caller, empty-tail shortcut and swap order.

The checks on the optional tuple, decimal, aggregate and learned paths
cover their source wiring. Their Makoto contracts and differential tests
are [separate checks](../../docs/makoto-port.md). The existing Lean models
of the Rust parser and full document scan still apply to the default path.

Lake builds the proofs. The audit checks that every proof module was imported,
the named contracts exist, and their transitive theorem dependencies use only
Lean's standard logical axioms. Finally, `leanchecker` replays the library's
compiled declarations in the kernel. A standalone `lake build` runs only the
build portion.

## Ordered page decoder

[PageDecode](Kasumi/PageDecode.lean) models the two decoders of an ordered
store page. For every byte string, tree, level and pair of totals they
accept the same pages with the same entry offsets. Otherwise both stop at
the same first failure, whose number selects the message of the Rust
decoder. The Rust model follows the reader and its checks. The Makoto
model has its positions, loads and loops, including the comparison of two
keys byte by byte. The proof reduces that loop to the order of Rust byte
slices. The generated C calls `memcmp` for it, which the model does not
describe.

An accepted page has at most 32,768 bytes and consists of the header for
this tree and level and 1 to 128 complete entries without a gap. The
offsets start at 23, increase strictly and name every entry. The keys
increase strictly, and the reference holds the sums over the entries.

The [source check](scripts/page_decode.py) matches the decoder, its reader
and bounds in Rust, all functions of the Makoto package without their
proofs, and the complete binding and build step. It also compares the
specification, item by item with the Lean declaration that models it, and
holds digests of the private contracts, the Makoto sources, the generated C,
the regeneration script, the differential tests and the Lean statements. The
feature may be forwarded by the engine and server crates only, and no default
may enable it. The self-test changes 22 operations and makes 83 edits of its
own in 13 groups, and the 44 edits that all [Makoto packages](#makoto-packages)
share. Each must be rejected.

A digest shows that a file is the reviewed one. It does not show that the
specification, the Lean model and the C agree. The first two were compared by
reading, and `regenerate.py` reproduces the last. The hash comparison,
allocation failures, the C compiler and the calling convention are outside the
proof. The Makoto release proves that every read is in bounds and that no sum
wraps, which the model takes as given.

## Directory pages

[DirectoryPage](Kasumi/DirectoryPage.lean) models the two validators of a
page in the key-value directory. For every page of 16,384 bytes, group and
generation they accept the same pages with the same four sampled offsets.
Otherwise both stop at the same first failure, whose number selects the
message of the Rust validator. The [models](Kasumi/DirectoryPageSource.lean)
follow the Rust functions and the Makoto contract. In the first, a table name
is valid if it is the encoding of a list of characters. The contract scans
bytes, which gives [the same answer](Kasumi/DirectoryPageBytes.lean).

An [accepted page](Kasumi/DirectoryPageAccepted.lean) belongs to the group and
to a generation that is not newer than the root. It holds at least one entry,
its entries are complete and follow each other without a gap, and only zeros
follow them. Its keys increase strictly in the order of the Rust type: by table
name, then the marker of the table before its rows, then by row bytes. Its
total is the sum over the entries.

On an accepted page:

- [`floor`](Kasumi/DirectoryPageSearch.lean) returns the last entry at or
  before a key, or strictly before it, and says whether the keys are equal. A
  scan of all entries gives the same result, so the quartile window loses
  nothing. The [Rust window search](Kasumi/DirectoryPageRank.lean) agrees.
- `nth` returns the start of each entry and refuses any other number.
- `pick` returns the child that holds a rank and the rank below it, as the Rust
  loop does. `preceding` is the sum over the children before one.
- [`within`](Kasumi/DirectoryPageRange.lean) and the Rust range check give the
  same answer for the bounds that a parent copies from its entries.

`ordinal_walk` is about whole trees. If every page is accepted, every total in
a parent is that of its child and leaves hold the entries, then descending with
`pick` and `nth` returns the entry with that rank in the order of the leaves.

The [source check](scripts/directory_page.py) compares the text of the modelled
Rust functions and of the whole contract file with the reviewed text beside
the Lean name that models it. It holds digests of the Rust callers that the rule
under [Makoto packages](#makoto-packages) selects, of the binding
and its comparison with Rust, the tests and benchmarks, the build step, every
function of the Makoto package, the generated C, the regeneration script, the Lean
statements and the program of the axiom audit. The attributes and enclosing blocks
of each compared Rust item are fixed too, and so are the imports. Reviewed text can
therefore not stay under a disabled `cfg` beside other code. No manifest may
<<<<<<< HEAD
enable the feature or replace the `cc` crate. The self-test changes 35 tokens,
makes 92 edits of its own in 14 groups and the 44 shared ones, one at a time. Each
must be rejected.
=======
enable the feature or replace the `cc` crate.

The check covers the macro that forwards page validation to each backend,
the three implementations that use it and the cache view that lends pages.
It follows point lookups and predecessor scans through their shared descent
and checks where the point cursor and batch editor reuse validated pages.
The self-test changes 49 tokens and tries 108 edits in 14 groups plus 77 shared
edits. The check must reject each change in isolation.
>>>>>>> origin/master

The texts were compared with the Lean models by reading. Nothing proves that
correspondence, so review it when either side changes. The hash, page loads,
the C compiler and the calling convention are outside the proof. The Makoto
release proves that its code meets the contract, that every read is in bounds
and that no sum wraps. The proof takes the Rust callers as given. It does not
say that they pass validated pages to the searches or use the results correctly.

## Row blocks of frozen runs

[FrozenBlock](Kasumi/FrozenBlock.lean) covers the row blocks of the
[frozen runs](../../crates/kasumi-frozen-run). The [models](Kasumi/FrozenBlockSource.lean)
follow the Rust functions and the Makoto contract. For every input
whose buffers have the sizes that the binding passes:

- The [encoder](Kasumi/FrozenBlockEncode.lean), the [decoder](Kasumi/FrozenBlockDecode.lean)
  and the [index](Kasumi/FrozenBlockIndex.lean) of a plain block return what the
  Rust code returns: the same bytes and row offsets, or the same first error.
- [Encoding a block and decoding the result](Kasumi/FrozenBlockRound.lean) gives
  its bytes and offsets back, if its keys and boundaries pass the index and it
  has at most 32,768 bytes.
- The rows of an accepted block fill it without a gap. Its keys increase strictly,
  from the lower boundary to the upper one. A larger block has one row, whose key
  is both boundaries.

On an accepted block of at most 32,768 bytes:

- `heads` returns the length and the heads that the Rust code computes.
- A [search](Kasumi/FrozenBlockSearch.lean) for a key between the boundaries,
  with these heads or without any, returns the row that a scan from the first row
  finds, or none. So does the Rust search. `binary_search_by` of the standard
  library is modelled by what its documentation promises, so the result does not
  depend on which rows it looks at.

The [source check](scripts/frozen_block.py) compares the text of the modelled Rust
functions and of the whole contract file with the reviewed text beside the Lean
<<<<<<< HEAD
name that models it. It holds digests of the 81 Rust functions through which
=======
name that models it. It holds digests of the 84 Rust functions through which
>>>>>>> origin/master
blocks, offsets and rows pass. They include every function of the writer, its parallel
workers and the readers, because no test notices a port that these do not call. It
also holds digests of the binding, its comparison with Rust, the block tests and
benchmarks, every import of the eight files involved, every function of the
Makoto package, the generated C, the regeneration script and the Lean statements with all
definitions beside them. The rest comes from the [shared part](#makoto-packages). No
manifest may turn the feature on, or the switch with which benchmarks select the Rust
<<<<<<< HEAD
code. The self-test changes 39 tokens and makes 123 edits of its own in 17 groups and
the 44 shared ones, one at a time. Each must be rejected.
=======
code. The self-test changes 37 tokens and makes 125 edits of its own in 17 groups and
the 77 shared ones, one at a time. Each must be rejected.
>>>>>>> origin/master

The tests that write and read blocks through this code are compared in full. In the
other 22 files with tests or test modules, for the log, the levels, their filters and
transfers, the check compares the names, attributes and places, but not the bodies.
These test the live store and change with it. No test outside the block tests may use
the reference or skip the comparison.

The texts were compared with the models by reading. The proof takes from the
Makoto release that its code meets the contract, that every access is in bounds
and that no sum wraps. Outside are the hash of a block, LZ4 and Zstandard, the
directory that routes a key to a block, the C compiler and the calling
convention.

## Counted pages

[TopKSelected](Kasumi/TopKSelected.lean) compares the selection of the best
counts of a whole partition in Makoto with the two Rust functions that it
replaces, `whole_lowest` and `top_counts`. The [models](Kasumi/TopKSource.lean)
keep the array of the heap and record in order every cancellation check, every
growth and the error for a posting that is larger than the matches left. For at most
1,048,576 values with counts below 268,435,456, at least one match and a page
of 1 to 65,536 groups, both make the same checks before each of these events and return the
same page in the same array order (`counted_eq` and `lowest_eq`). The order of
the array matters because the groups are inserted in it, and a limit can stop
the query between two of them.

The host does not offer every entry. It leaves out those that a full page
already refuses. A batch has at most 32 offers from at most 128 entries and
also ends when a page of the smallest counts must be complete. `port_refer`
shows that none of this changes the result. It uses that the greatest word of a
full page never grows. A packed word holds the key of the count, the place and the slot, and
words [compare as the pairs](Kasumi/TopKKernel.lean) of key and place do. Both
sides use the same heap [algorithm](Kasumi/TopKHeap.lean), a model of
`BinaryHeap` from the standard library.

[TopKDrain](Kasumi/TopKDrain.lean) is about the order of the groups that are
already counted. `drained_eq` says that calls with any positive budgets leave
the same words after the same number of steps as one uninterrupted heapsort.
`ranked_eq` says that the port then returns the same groups in the same order as
`rank_groups` in Rust, after as many checks. It covers up to 4,294,967,295
groups and counts and every list of sort keys that `by_count` accepts. The
Rust side is the model of the heapsort for which
[OrderedQueryApiDrain](Kasumi/OrderedQueryApiDrain.lean) proves that it sorts.

The port makes the checks of a batch together, before the next effect that
anyone can see. Both models have the same sequence of checks and effects. As the flag
is never cleared, `last_check` reduces a run of checks to its last one.

The [source check](scripts/group_topk.py) compares the text of 25 Rust items and of
the whole contract file with the reviewed text beside the Lean name that models
it. It holds digests of the 39 Rust functions through which counts and results
pass, of three of their types, both new modules and all their tests, every function of the
Makoto package, the generated C, the parts of the regeneration script for this
package and 39 Lean statements with all definitions beside them. The rest comes from the
[shared part](#makoto-packages). Only the rules for Lean text are its own, because these modules
have several namespaces. No manifest may turn the feature on. The self-test
changes 55 tokens and makes 166 other edits in 22 groups, one at a time. Each must be
rejected.

The texts were compared with the models by reading. The proof
takes from the Makoto release that every access is in bounds and no sum
wraps. That the standard `BinaryHeap` works as modelled is tested and not proved.
Outside are the C compiler, the calling convention, the dictionary walk, the
ledger behind each reservation and the encoding of the response.

## Filter programs

[PredicateFilter](Kasumi/PredicateFilter.lean) compares the program that
`makoto-predicate` makes of a filter with the recursive evaluation in Rust.
`filter_refer` says that for every tree of tests and every document both give the
same result after the same number of cancellation checks, or are both cancelled, for
every number of checks that a query still has. Fields are not in the model. That the checks
of the nodes come before the field of the next test is read and the check of the test
after it, on both sides, is tested and not proved.
`filter_steps` bounds a run by the number of tests in the filter. It covers trees of
any size, so also the 256 nodes and 16 levels that the planner admits.

The proof has three parts:

- [PredicateNumber](Kasumi/PredicateNumber.lean) follows the function `number`. If two
  plain decimal texts have words, the words are equal or ordered exactly as the
  numbers are. The word of a number lies between those of booleans and the largest one,
  so ranges without a bound on one side need no other test.
- [PredicateTest](Kasumi/PredicateTest.lean) shows for presence, equality, membership
  in a set and ranges that the operands decide as `PreparedTest::evaluate` does, also
  for missing values, null, and values of another type. The binary searches find a
  member exactly when there is one, since the list ascends.
- [PredicateProgram](Kasumi/PredicateProgram.lean) shows that the compiler places every
  test after those that lead to it, that jumps only go forward, and that following
  them visits the tests in the order of the recursion with the checks of the nodes in
  between.

Tests that stay in Rust are part of the model. Their result and their number of
checks are inputs, as is whether a number has a word.

The [source check](scripts/predicate_program.py) pins, by digest, the 39 Rust
functions through which filters, values and cancellation pass, the binding, both test
files, the benchmarks, every function of the Makoto package, the generated C, all that the
regeneration script does for the package and 18 Lean statements with all
definitions beside them. Among the functions are those that both sides share, since a comparison
of the two cannot see an edit there. A table pairs each Lean definition with the function that it
transcribes. In the binding, only the choice of a side for the tests and a
count of programs may depend on `cfg(test)`. The limits on nodes, levels, listed values and bytes of texts are
pinned too. The rest comes from the [shared part](#makoto-packages). The self-test
changes 54 tokens and makes 146 other edits in 20 groups, one at a time. Each must be
rejected.

The texts were compared with the models by reading. The proof takes from the
Makoto release that its code meets the contract, that every access is in bounds and
that no sum wraps. That `BigDecimal` compares by value and `BTreeSet` ascends is taken
from their documentation and tested. Outside are the C compiler, the calling
convention, reading a field and the planner.

## Joint count tables

[JointTable](Kasumi/JointTable.lean) and [JointFold](Kasumi/JointFold.lean) compare the
table that `makoto-joint` keeps with the Rust table. They start from the contracts of the
Makoto package.

- `Holds` relates the two tables: the words of a row are its counts and their sum.
  It holds for a loaded table and after each compiled change of a row, a class or a document. With
  it, `Holds.row_total` says that a row total is the sum of its cells and `Holds.class_total` the
  same for a class.
- `Ranked` says that the ranks list the classes with documents in the order of their keys.
  It holds after each change, for the rank that the binding looks up. `sorted_unique` makes the
  list equal to the published dictionary when both have the same members.
- `rows_rust` and `classes_rust` take any mask and any number of checks that a query still
  has. The port gives the bins and the sum of Rust, or is cancelled like Rust. It visits
  rows and classes in another order. [JointSum](Kasumi/JointSum.lean) has what this needs about sums.
- `others_spec` is the complement: a bit is set for each row or class that the mask leaves out.
- `rebuild_rust` and `place_first` are the decisions to build a table and to use a place again.

Proofs assume that a table counts fewer than 2^64 documents. The search for a key, the join by
ID, the mask of a filter and the limit on candidates are Rust on both sides and not in the model.

The [source check](scripts/joint_table.py) pins, by digest, the Rust table, the wiring, the
binding, all tests and benchmarks of the table, the 23 other Rust functions through which it is
built, changed and read, each place that names it, all 19 functions of the Makoto package, its
published contracts, the generated C and inline Rust, what the regeneration script does
for the package and 23 Lean statements with all definitions beside them. A table pairs each Lean
definition with the text that it transcribes. The limits and the names of 16 tests are checked
apart from the digests. The rest comes from the [shared part](#makoto-packages). One test file defines the
C functions itself, to fail if a build does not call them. The shared part accepts this file by its
digest. The self-test changes 67 tokens and makes 240 other edits in 20 groups, one at a time. Each
must be rejected.

The texts were compared with the models by reading. The proof takes from the Makoto
release that its code meets the contracts and that every access is in bounds. Outside are the C
compiler and the calling convention.

## Learned field model

[LearnedField](Kasumi/LearnedField.lean) covers the model behind a
[learned scan](../../docs/learned-scan.md). It compares the
[Makoto package](../../crates/kasumi-query/makoto/field/README.md) and its
planner with the Rust implementation that they replaced, kept as the
[test reference](../../crates/kasumi-query/src/learned/reference.rs). The
Makoto model has the arrays, loops and early returns of the source. The Rust
model uses lists.

[Fitting](Kasumi/LearnedFieldFit.lean) starts from the empty state and takes
any sequence of 32-bit values and IDs. The two states represent the same
leaves and exceptions after every step. Each step widens the leaf that holds
the value, records an exception, adds a leaf or merges two. An exception
needs a free slot and an ID more than 4,096 and more than four interval
widths away. A merge joins the first of the neighbors with the narrowest
common ID interval among 65 leaves, although the source
[never stores the last one](Kasumi/LearnedFieldMerge.lean). Leaves stay
disjoint and ascending, at most 64 of them, and there are at most 16
exceptions. Unused slots stay neutral. By induction over the sequence, a leaf
or an exception holds every fitted pair.

A prediction is the exact interval around the IDs of all leaves that meet the
range, or nothing if none does. The windows are ascending and disjoint. They
are the predicted interval and one window for each matching exception outside it.
Together they contain every fitted ID whose value lies in the range. The Rust
implementation returns the same prediction and windows. Its unstable sort has
only one possible result, because no two windows start at the same ID. The
caller lends the buffer for the exception IDs, and the result does not depend
on what it held before. A field without exceptions is not passed to Makoto
at all, which gives the result that the call would have given.

`domain` gives the interval of exactly the numbers that pass an equality or
range test, for absent, included and excluded ends. For every filter, row
count, budget and extent both planners choose the same prediction or none.
This includes nested conjunctions, the half-width limit and the first of
several equally narrow predictions. A plan always comes from one leaf that the
filter requires. Its windows contain every fitted ID whose value passes the
test of that leaf.

The [source check](scripts/learned_field.py) matches all functions of the Makoto
package, the three functions that Rust inlines, the binding, the planner and
the reference. It compares the whole contract file and names the Lean
declaration that corresponds to each part except the examples. Nothing
proves that correspondence, so review it when either side changes. Digests pin
the contracts of private functions, the proofs, the generated C and inline
Rust, the regeneration steps, the comparison tests and the Lean statements. The
check also refuses assumptions in the package and a changed feature gate. It
applies 169 changes to these files and the 62 shared edits, one at a time, and
requires each to be rejected. For the inlined functions the proof also shows that no addition or
subtraction wraps. For the other functions the model takes from the Makoto
release that no operation wraps, every array access is in bounds and every
loop ends.

The proof assumes the following about the host:

- C and Rust agree on the calling convention and on the layout of the state,
  which has 290 words or 1,160 bytes. The generated C, its compiler and the
  copies of the inlined functions behave like their source.
- A state starts from `State::new`, and only this package changes it.
- The index offers every live document to the model.
- Field discovery and the parsing of numbers and IDs are correct. Numbers and
  IDs fit 32 bits.
- The documents that a filter selects pass every leaf that it requires. The
  model treats the paths and tests of these leaves as given.
- `partition_point`, `min_by_key` and the other library calls of the
  reference obey their documentation.

Turning windows into keys, reading documents and the final filter are outside
the proof, and so are the row count and the extent of all IDs.

## Proved command properties

Each row describes the theorem's observation point. A successful route selection
can still lead to a handler error.

| Surface | Checked contract | Proof |
| --- | --- | --- |
| `kasumictl` | Inventory of 32 command spellings, including help aliases and session. Profile data/admin routing for arbitrary trailing arguments, failure exit-code separation, and the exact database error codes classified as uncertain for writes. | [Client](Kasumi/Client.lean) |
| `kasumid` | The 67 positive operator argument forms agree with the reviewed grammar and are disjoint for arbitrary argv. The 4 top-level serve/help spellings are disjoint from those forms. Entry and exit checks cover logging, core limits, archive mode and process drain. | [Daemon](Kasumi/Daemon.lean) |
| `kasumi-authority` | Exact accepted argument lists for help, configuration checking, provisioning and serving. A failed configuration load prevents provisioning. Serving requires signals and a completed runtime open. | [Authority](Kasumi/Authority.lean) |
| `kasumi-live-transfer` on Unix | Export option rejection, ordinary import codec selection, positive filtered import counts, verification argument binding, and the exact trailer acceptance condition on decoded counts, digest and end of input. | [Transfer](Kasumi/Transfer.lean) |
| Five `kasumi-bench` binaries | Embedded and loopback workload bounds, compare workload dispatch, capacity modes, network write prerequisites, and the mutation count in each prefix of a configured network workload. | [Benchmark](Kasumi/Benchmark.lean) |
| Native gRPC | All 99 unary RPC signatures in the six protobuf services agree with the concrete Rust implementations. Service-qualified method names are unique. Endpoint registration follows the hosted lifecycle, recovery and target configuration. | [Native](Kasumi/Native.lean) |
| MCP | All five registrations agree with their argument types, database methods and read-only hints. Discovery lists exactly the tools for the supplied scopes, including write scope for receipt lookup. | [MCP](Kasumi/Mcp.lean) |
| Management | For all 13 command variants, preparation performs the specified checks in order. Post-execution encoding or release failure yields an unknown outcome for mutations and preserves the original error for status. | [Management](Kasumi/Management.lean) |
| Ordered engine | All 24 operation tags obey the revision/retirement routing rule. Only `Mutate` takes the ordinary mutation receipt path. The installed Control guard implements the per-operation lifecycle policy. The tenant, credential expiry, purpose and incarnation checks agree with their admission specification. | [Ordered](Kasumi/Ordered.lean), [Admission](Kasumi/Admission.lean) |
| Document writes | For put, patch and delete, successful per-target execution has the specified body, version, collection epoch and optional receipt entry. Proofs cover append-only mode, absent or stale versions, missing patch targets, and seven SDK builder forms. | [Mutation](Kasumi/Mutation.lean) |
| JSON merge patch | For arbitrary target and patch trees, successful object patches agree with the unbounded JSON Merge Patch specification. The depth check rejects over-nested object patches. Unmentioned members retain their previous values. Objects correspond to Rust maps by lookup on unique keys. | [Merge patch](Kasumi/MergePatch.lean), [RFC 7396 §2](https://www.rfc-editor.org/rfc/rfc7396.html#section-2) |
| Batch read dependencies | For all five assertion kinds, the ordinary read gate accepts exactly when every supplied assertion passes its name and prior-snapshot checks, addresses are unique and the list has at most 512 entries. Time boundaries are inclusive. Document version lookup accounts for archived IDs. | [Batch](Kasumi/Batch.lean) |
| Receipt replay | An authorized receipt miss can reach fresh preparation. A validated retained row preserves documents, indexes and receipt rows. Matching digests reuse the stored outcome and differing digests conflict. Audit capacity can mask the response. | [Replay](Kasumi/Replay.lean) |
| Fresh mutation batches | A returned rejection candidate retains the prior documents and has an empty change set. A returned success candidate selects the entire validated attempt. Source and invariant faults can terminate preparation. | [Atomicity](Kasumi/Atomic.lean) |
| Publication | For ordinary singles and standalone groups, reader visibility requires publisher confirmation and all route-specific checks. Frozen owners and refused callbacks preserve the visible generation. The guard releases after the visible swap on normal return. | [Publication](Kasumi/Publication.lean) |
| Logical-ID paging | With strictly ordered live and archived row keys, the row-backed page is the first `limit` distinct keys of their union strictly after the cursor. | [Query](Kasumi/Query.lean) |

## API behavior

[The command index](Kasumi/ApiContracts.lean) links each of the 99 native RPCs
and five MCP tools to a specific theorem. Lean checks the index against both
registrations. Each declaration states its inputs, observations and assumptions.

### A counterexample to the query guide

On a collection with no indexes, store one document named `row` with body
`{"o":{"n":1},"a":[1,2],"n":1.25}`. Use `"allow_scan":true` in each query.
The guide specifies that explicit `eq` accepts an object or array. The public
Rust query engine produced the following results with default limits.

| Filter | Result from the engine |
| --- | --- |
| `{"/n":{"eq":1.25}}` | One matching row, `row` |
| `{"/o":{"eq":{"n":1}}}` | `INVALID_ARGUMENT` |
| `{"/a":{"eq":[1,2]}}` | `INVALID_ARGUMENT` |

Lean proves that both operands match their stored fields and that the
source-checked equality validator rejects them before the scan. The MCP
schema also excludes both types. These witnesses disprove conformance to the
whole-object and whole-array equality rule in the current guide.
[Query guide](../../docs/query-language.md#filters) ·
[Counterexample](Kasumi/QueryEquality.lean) · [MCP schema](../../crates/kasumi-server/src/mcp.rs)

Run the same queries against the Rust engine from the repository root. An
offline build of `kasumi-query` requires its Cargo dependencies and the
Lindera IPADIC dictionary in the local build cache.

```sh
python3 verification/lean/query_equality.py
```

### Shared API behavior

The bounded SDK has 12 call sites that supply their own path to Tonic.
Their paths select the intended methods on the mounted server. For calls that
send a `ReadSnapshotRequest` to another RPC, Lean checks that the outgoing
message and the declared request use the same field number and wire shape.
For the eight JSON response paths the literal reader checks the length and
returns the complete original JSON bytes within the configured budget.
[Bounded SDK routes](Kasumi/SdkRoutes.lean), [JSON envelope](Kasumi/SdkJsonEnvelope.lean)

For all five MCP tools, the modern JSON-RPC envelope preserves the selected
handler's structured value, error flag and request ID. The server's counting
writer accepts exactly those completed envelopes at or below 16 MiB for any
sequence of serializer writes. This assumes the supplied compact JSON bytes for
the value. [MCP envelope](Kasumi/McpEnvelope.lean)

Every successful stateless seek continuation reports the first page's revision,
and every returned row is at or below that revision. A changed binding expires
the cursor when the old and new digests differ. This covers the SDK's revision
check across arbitrarily many successful pages. [Seek continuation](Kasumi/SeekContinuation.lean)

The offline differential check compares 594 canonical request encodings, 594
response encodings and 594 noncanonical request decodings against the generated
Rust Prost types. The cases include length boundaries, nested records, oneof
alternatives, floating-point bit patterns, duplicate fields, reordered fields
and unknown length-delimited fields. The MCP check compares 16 envelopes with
the server’s rmcp and Serde dependencies, including escaped and numeric request
IDs, explicit null values and both result flags.

```sh
python3 verification/lean/compare_wire.py
python3 verification/lean/compare_wire.py --mcp
```

| API | Observable property and assumptions |
| --- | --- |
| Data ReadSnapshot | Point results preserve request order and query pages must have no remaining rows. A bounded read returns a time within both bounds and revalidates point versions, collection epochs and authority epochs. A later mutation that retains a changed point dependency fails its read gate. Query execution, physical reads and resource checks are external. [Snapshot read](Kasumi/SnapshotReadApi.lean) |
| Admin ControlSignerMaintenance | Stage and activate eligibility, receipt replay, signer generation and previous-key retention are checked. The local compare-and-persist step and handoff can fail after acceptance. Physical persistence and crypto are inputs. [Control signer](Kasumi/ControlSignerApi.lean) |
| Admin private operations | Eight RPCs cover catalog release, backup owner and scope, pinned inventory pages, key-retention coverage, and retirement fence and abort history. Authenticated object reads, external confirmations, durable decisions and crypto are inputs. [Private administration](Kasumi/PrivateAdminApi.lean) |
| Admin custody and source retirement | Seven RPCs cover receipt reconstruction, self-removal with a lost acknowledgement, and which orderings of abort and retirement can seal the source. State is observed at the specified quorum and release checks. [Custody](Kasumi/CustodyApi.lean) |
| Admin ActivateSchema, SchemaActivationStatus, ArchiveHistory | Activation replay preserves data. A deterministic failure rolls back the proposed schema changes and records rejection. Archive publication preserves document IDs and versions over validated prefix intervals. Index validation, encoding, durable writes and reads are external. [Schema](Kasumi/SchemaHistoryApi.lean), [history archival](Kasumi/SchemaHistoryApiArchive.lean) |
| HTTP GET /recovery/{operation_id} | Authorization precedes UUID parsing. A successful read returns the requested ID and selected record's phase, revision, pending flag and terminal flag. The final checks require a serving node, live audit store and the original Control fence. [Recovery observation](Kasumi/RecoveryHttp.lean) |
| Admin CreateBackupCheckpoint, VerifyBackupCheckpoint, BackupSessionStatus, AbortBackupSession, CleanupBackupSession | The selected claim governs readback. An already published root goes through completion before abort can win. Creation compares six published-root fields to verified graph readback. A cleanup result reports the returned page of an aborted session. Authenticated destination reads, graph verification and physical deletion are inputs. [Backups](Kasumi/BackupApi.lean) |
| Data AdmitMutationCapacity | A released result attests to the batch digest and exact generation epochs. The admitted operations have distinct targets, pass current checks on immutable history and include only complete puts or deletes. Encoded sizes, schema validation and durable audit are inputs. [Capacity admission](Kasumi/CapacityApi.lean) |
| Data staged transactions | Begin and Append check outer bounds before target names and preserve the first operation error. Finalize flattens admitted chunks in order. Its multi-operation writer agrees with the ordinary document and epoch updates while omitting per-target receipt entries. Index validation selects the new state or leaves the old documents in place for a recorded rejection. The proof assumes the specified manifest, digest, row, quota and resource checks. Physical publication remains open. [Staged transactions](Kasumi/StagedApi.lean), [multi-operation finalization](Kasumi/StagedFinalize.lean) |
| Authority commands beyond leases | The 13 methods have contracts for selected authority state, lifetime, status or service errors. Execution and later lookup agree on a permanent receipt. Host writes, consensus, signing and parts of signer maintenance remain open. [Authority](Kasumi/AuthorityApi.lean) |
| Admin audit commands | Six security audit methods and four tenant audit methods have contracts for current metadata, backlog, retained history, scoped cursors or prune replay. Cryptographic chain verification, object deletion and durable commit are external. [Audit](Kasumi/AuditApi.lean) |
| Canonical native request and response | The response codecs cover all 32 top-level reply messages, including optional, repeated and oneof fields. For each of the 99 signatures a client/server frame exchange preserves the decoded handler result. Collections instantiates the handler with tenant routing, permission filtering and ordered serialized definitions. Get instantiates it for absent and returned documents, including their ID, version and body. The generated Tonic client paths and server unary dispatch select the same registered implementation for every signature. General handler effects, compression, HTTP/2 trailers and network delivery remain open. [Generated dispatch](Kasumi/TonicDispatch.lean), [exchange](Kasumi/ApiExchange.lean), [responses](Kasumi/ResponseWire.lean) |
| Compiled Rust query defaults | Lean interprets the MIR emitted for QueryRequest::is_aggregate, page_size and result_limit. These results use the actual compiler control flow and trust the stated Rust and standard-library semantics, including the 64-bit target. [MIR refinement](Kasumi/MirApi.lean) |
| Query projections | The field-selection trie, missing branches, selected rows and page boundaries have proofs for fresh default-ID scans. Scalar encoding, physical sources and admission are inputs. [Projection](Kasumi/QueryProjection.lean) |
| Count and average | A count over an admitted group counts every row for a fieldless count and only present, nonnull fields for a field count. Given exact postings, subtracting the null count from field presence agrees with the row counter. The decimal average coefficient rounds to the nearest integer at the requested scale, including negative halfway cases. A successful short long-division path agrees with the arbitrary-precision result, including exact early returns. Group enumeration, weighted decimal sums, decimal input parsing and serialization remain external. [Aggregate arithmetic](Kasumi/AggregateApi.lean) |
| Explicit query sorting | For either registered Query adapter, a fresh unranked snapshot with explicit scalar sort keys returns the ordered prefix when it fits. An omitted selection keeps the full bodies, and a valid field selection projects them. For any candidate count, the normal-return Floyd heapsort preserves all matches and orders them by each requested direction, then by document ID. For a single field, traversing the postings yields the same order given unique IDs, a complete partition by key in the requested direction and ascending IDs within each posting. Byte-limited pages retain the remaining ordered suffix. The model takes resolved scalar keys, measured row bytes and physical source rows as inputs. [Ordered query](Kasumi/OrderedQueryApi.lean), [Heap restoration](Kasumi/HeapOrder.lean), [Heap extraction](Kasumi/OrderedQueryApiDrain.lean) |
| Replicated read barrier | The vendored majority loop requires a strict majority in each voting configuration. Two accepted rounds sharing a configuration must share a real voter. A released indexed read has applied through the requested index in the sampled term. This does not cover elections, replication of the logs, or progress. [Quorum reads](Kasumi/QuorumRead.lean) |
| MCP discovery | The supported version, tools capability, private discovery result and scope-filtered tool list follow the server settings and vendored handler. The declared MCP version rejects the legacy ping and initialize methods at their modeled handlers. [Protocol](Kasumi/McpProtocol.lean) |
| All 99 native requests | For every typed request fitting its supplied decode limit and the 32-bit frame length, decoding its canonical uncompressed protobuf/gRPC encoding returns the original arguments. The theorem handles all five request shapes, default-field omission, UTF-8, varint lengths and the big-endian frame. A separate decoder proves last-value semantics for repeated singular fields, reordering of independent fields and skipping unknown length-delimited fields numbered 3 or higher. [Request bytes](Kasumi/RequestWire.lean), [merged fields](Kasumi/RequestMerge.lean) |
| LifecycleControl | The seven methods have proofs for command dispatch, selected status, retained intent/change, scoped signatures, topology release or target writer observations. Signatures, quorum and I/O are external. [Lifecycle](Kasumi/LifecycleApi.lean) |
| All mounted native RPCs and all five MCP tools | An absent, duplicate, opaque or malformed bearer is rejected before body admission or dispatch. Native gRPC emits Unauthenticated. MCP challenges the caller with HTTP 401 after origin validation, or refuses an invalid origin with HTTP 403. A declared native body above the route-specific limit is refused after authentication. The SDK classifies that refusal as transient and a missing bearer as nontransient, with or without structured status details. For the two public OAuth discovery GET paths, the logical response fields and external-provider condition are exact. [Ingress](Kasumi/ApiEntry.lean), [SDK status](Kasumi/IngressExchange.lean) |
| Data ReadChangeFeed and ReadRestoreLineage | Feed selection checks the cursor identity, head and retention floor. Page construction preserves event order and scope, and stops before an oversized event. Lineage projection preserves stored checkpoint order and commitments. Successful release requires an acyclic chain and matching authorization samples. Physical enumeration, measured sizes and hashing are external. [History reads](Kasumi/HistoryApi.lean) |
| Embedded local open and shutdown | Reopening requires matching installed metadata. Only the initializing path can publish a new deployment binding and genesis. A shutdown that still owns a proposal, backup producer or consensus group stops before releasing the underlying stores. Subsequent attempts retain already recorded issues. Storage effects, scheduling and successful child termination remain external. [Bootstrap](Kasumi/EmbeddedOpen.lean), [shutdown](Kasumi/EmbeddedShutdown.lean) |
| Embedded Database::get_shared | A selected live or archived document keeps its original data and admission owner. A stored document keeps its existing owner and other documents carry the point history and charge. An authoritative miss bypasses materialization. Both routes recheck release and credential liveness. Arc reference counting and successful storage reads are assumptions. [Shared Get](Kasumi/SharedGet.lean) |
| Data Get and MCP get | Under the specified routing, authorization, storage and release checks, a missing collection is an error and an absent document is a successful empty result. Live and archived lookups preserve ID and version. [Get](Kasumi/Get.lean) |
| Data Collections and MCP collections | Both decoded responses give the same ordered definitions permitted by the grants. Every returned definition passes the post-audit epoch check. [Collections](Kasumi/Collections.lean) |
| Data Query and MCP query | A fresh, default-ID-order full-document scan matches its filter and returns the correct count- and byte-bounded prefix and pinned suffix. The proof covers inline data with the scalar and Boolean predicates specified in the module. The decimal fast path represents signed plain spellings of up to 18 digits exactly. Fractional equality, membership and range tests use rational order, and a half-open range pages the matching inline rows in order. The BigDecimal slow path, complete aggregate execution, physical hydration and general cursor lifetime remain open. A separate projection proof covers field selection. [Query API](Kasumi/QueryApi.lean), [decimal predicates](Kasumi/QueryDecimal.lean) |
| Native Query, SDK row decoding | For a canonical response, the bounded SDK checks IDs, versions, finite score bits, cursor, row count and decode budgets. A default-order scan returns the selected bodies and pinned suffix. For a ranked search, the copied prefix is maximal under the count and byte limits. The suffix keeps the remaining order when a page stops early. The hypotheses cover parsing, serialization, transport delivery and release. [Scan exchange](Kasumi/QuerySdkScan.lean) · [Ranked exchange](Kasumi/QuerySdkRank.lean) |
| Prefix text search | For a fresh full-document row query with default ordering and no structured filter, the native SDK receives the byte-bounded prefix of the ranked matches. The directory proof constructs the candidate list from scorer events, stored row identities and the selected generation’s live versions and bodies. It assumes coherent postings, correct enumeration and scores from Tantivy, successful reads and the applicable admission checks. All earlier terms and a word starting with the final prefix must occur in one field. Expansion permits 64 distinct spellings per slot and 256 distinct slot/spelling pairs over the query. At the expansion and packing stages, a positive row limit requires expansion to fit and the first ranked match, if present, to fit the byte budget. Posting work and the candidate cap are additional checks before delivery. The compiled Rust and Makoto binary32 comparisons agree on score order. Document IDs break ties. [Directory query through the SDK](Kasumi/ScoredPrefixExchange.lean) · [Expansion and packing](Kasumi/PrefixExchange.lean) · [Dictionary membership](Kasumi/PrefixDictionary.lean) · [Score ordering](Kasumi/TextRank.lean) |
| Text search posting budget | Before scoring, each planned occurrence contributes its document frequency across all shards. Repeated query terms are charged each time. Lean proves the exact inclusive threshold of eight times the candidate cap, including 64-bit saturation, for successful frequency reads. [Posting-work proof](Kasumi/TextPostings.lean) |
| Text search scorer output | A successful result maps each eligible ID to the score returned for its current, live document. Deleted rows and stale versions are skipped. A duplicate eligible ID produces `UNAVAILABLE` below capacity. At capacity, the next eligible row produces `RESOURCE_EXHAUSTED`. [Scorer collection](Kasumi/TextMatches.lean) |
| Data OpenSnapshotLease, CloseSnapshotLease, ReadSnapshotPage, ScanSnapshotPage | The lease table prunes expired entries, enforces identity and scope, and binds reads to a pinned generation. Closing is idempotent for the authorized caller. Physical reads, barriers and output handoff are external. [Snapshot leases](Kasumi/SnapshotApi.lean) |
| Admin CreateCredential, RenewCredential, RecoverCredential, RevokeCredential, CredentialStatus | Issuing and replaying preserve the original family specification and signing generation. Revocation is idempotent. A fresh recovery requires the latest issuance in the time window. The projection assumes a canonical ledger, atomic successful writes where indicated, and the named cryptographic and audit effects. [Credentials](Kasumi/CredentialsApi.lean) |
| TargetRecovery | The five handlers have proofs for packet and receipt binding, deletion, start and history reads, and release checks. The underlying remote execution and physical deletion are external. [Target recovery](Kasumi/TargetApi.lean) |
| Data Receipt and MCP receipt | A successful point read at the selected receipt head distinguishes missing, rejected and committed outcomes. An ahead-of-head row is invisible. Release rechecks write permission on every original collection. Principal/key equality assumes no digest collision with the requested pair. [Receipt](Kasumi/ReceiptApi.lean), [SDK resolution](Kasumi/SdkReceiptExchange.lean) |
| Data Mutate and MCP mutate | For an ordinary batch of any admitted length, publication installs the specified document values and collection epochs. Untouched keys retain their old values. Every distinct target has a receipt entry at the applying revision, including an absent delete. A rejected batch discards the private prefix. The two adapters can lose the acknowledgement after commitment. The proofs take successful external schema, resource, storage and publication checks as inputs. [Batch writer](Kasumi/BatchWriteApi.lean), [native mutation through SDK validation](Kasumi/MutationExchange.lean) |
| SDK next_page and query_all | Completed pagination concatenates the verified pages in order and checks each continuation revision. Failure and waiting for another page are separate outcomes. A pooled page must belong to the same pool and routes back to the originating member. The deadline and RPC outcomes are inputs. [SDK paging](Kasumi/SdkPaging.lean), [pool affinity](Kasumi/SdkPagingPool.lean) |
| SDK receipt and document decoding | A missing receipt, a stored rejection, and a stored commit remain distinct through the native frame exchange and SDK validator. A commit requires the original scope, digest and exact target paths. The name validator and target extraction are checked against rustc MIR for all strings and mutation variants. The Get and Collections server replies feed the SDK literal parser on their actual response payloads. A Get miss returns an absent document, a present document must match the requested ID, and Collections decodes the permitted definitions in server order under its shared budget. [SDK resolution](Kasumi/SdkReceiptExchange.lean), [compiled name and target decisions](Kasumi/ReceiptMir.lean), [SDK read exchange](Kasumi/SdkReadExchange.lean) |
| Admin ReadPolicyLimits and ReadSchema | A released policy/limits snapshot contains the seven fields from the sampled generation, with tenant, incarnation, size, audit and epoch conditions. Schema readback preserves requested absent names and checks each selected name after the barrier. [Administrative reads](Kasumi/AdminRead.lean) |
| Admin SetSuspended native exchange | For an authorized ordinary installation, the request bit determines the stored flag. The SDK receives a nonzero revision and an empty version map after publication and handoff. Theorems also cover a revoked grant, pending restore and a lost acknowledgement. [Administration exchange](Kasumi/AdminExchange.lean) |
| Native gRPC errors | Structured status details preserve all 16 Kasumi codes and the bounded message. The SDK falls back to the transport code when details are absent. Losing details changes retry classification for QuotaExceeded and AuditUnavailable. The proof also covers callback metadata. [Status exchange](Kasumi/GrpcError.lean) |
| Admin CreateCollection, ReplaceCollection, SetPolicy, SetLimits and SetSuspended | State and epoch transitions, unchanged documents and withheld acknowledgement after commitment. Validator, proposal and persistence outcomes are external inputs. [Administrative writes](Kasumi/AdminWrite.lean) |
| Admin Manage | All 13 typed payloads reach their selected executor. Selected concrete transitions cover key rotation and voter publication. [Management API](Kasumi/ManagementApi.lean) |
| Authority DiscoverLease and AcquireLease | A signed claim carries the exact request, revision and term. Credential lifetime is capped by both the manifest limit and remaining validity. A stopped target cannot produce a lease view. Opt-in permanent fence observations are distinguished from a serving identity. This assumes valid installed state, the specified state reads, signing and release effects. [Authority leases](Kasumi/AuthorityLease.lean) |
| RecoveryControl | The seven handlers have proofs for dispatch or response behavior. Status and Stop include the journal transition, replay, term/epoch checks and sampled observations. Distributed recovery progress and execution of remote effects remain open. [Recovery](Kasumi/RecoveryApi.lean) |
| Protected HTTP health, readiness, metrics and compaction | Status, release and body handling, including the compaction report when individual database requests are refused. [HTTP observations](Kasumi/Observation.lean) |
| Resident unique indexes | For a single-field unique constraint in one changed collection, the two passes release old keys before claiming new ones. A key swap succeeds. A duplicate between final documents, including an unaffected document, conflicts. A missing original posting for a required owner is corruption. For an admitted ordinary write, the resident fallback returns the private candidate and receipt or the named uniqueness conflict. Staged finalization commits or rolls back according to this check when its other gates pass. The final-key proofs assume an accurate prior index, scalar interpretation and repeatable document deltas. [Ordinary mutation](Kasumi/UniqueOrdinary.lean) · [Staged validation](Kasumi/UniqueIndex.lean) |
| Resident compound unique indexes | An admitted ordinary or staged batch accepts exactly when the final tuples are unique under the selected constraint. Field order, missing components, explicit nulls, swaps and collisions are covered. The short-key directory accepts encoded tuples up to and including 720 bytes. Larger tuples use the overflow map. The proof assumes coherent prior postings, a complete change journal, successful reads and canonical scalar encodings. [Write decisions](Kasumi/CompoundUnique.lean) · [Tuple encoding length](Kasumi/CompoundUniqueWidth.lean) |
| Local write durability | For one nonempty native transaction without rollover or a concurrent writer, a crash at any byte of the 204-byte commit frame recovers the old or new generation under the documented persistence and torn-write assumptions. If one predecessor copy is damaged, the restoration barrier preserves the only intact copy until its mirror is durable. An acknowledged transaction recovers the successor and leaves both copies intact. [Durability](Kasumi/Durable.lean), [root restoration](Kasumi/RootRecovery.lean) |

## Makoto packages

The checks of the page decoder, the directory pages, the learned fields, the counted
pages, the row blocks, the filter programs and the joint count tables share [makoto_package.py](scripts/makoto_package.py). Each records the reviewed text of its
package. The shared part refuses the ways around that text that independent lists of
edits have found: other files that a tool would pick up, symbols or macros of Rust in
place of the generated C or an imported macro, another crate under the name of the
standard library, a Lean declaration that takes a name from a reviewed statement,
wrapped regeneration, a test harness that compares Makoto with itself or that times something else
than its lines say, and changed Cargo, `cc`, toolchain, Lake, audit or `check.py` settings.

Not every caller is pinned. The rule is the same for the seven packages:

- Every function of the crate that names the binding, its Cargo feature or an entry
  function is pinned, because it decides whether Makoto runs or receives its result.
  Entry functions turn bytes into an accepted page, or create a learned field. The check finds these places itself. A new one stops it
  until somebody reviews it. A long function is pinned only in the statements that name
  the binding.
- The code through which a result passes on is pinned too: the type that holds it, its
  accessors, the cache that keeps it, and the arithmetic that turns it into a position.
- A limit that this code applies to the values that enter or leave the port is pinned:
  the returned groups and their bytes, the candidates of a prediction, the height of a
  tree. For the row blocks these are the sizes of a key, a value, a block and the
  directory, and the number of blocks. A limit of code further away is left to the tests.
- The names that this code uses must be bound as before in its file and, where a module
  imports everything from its parent, in the parent.
- For the joint table, the code that decides which queries reach it and which keys and
  documents it gets is pinned as well: the plan of a filter, `execute_in` up to the end of
  the grouped queries, the stored postings that take a filter away from the table, the values
  of a record, their keys, the postings, the changes of a write, and what is done with the
  counts. Both sides of a test read these. The fixture that builds and changes the index of
  a test is pinned function by function.
- Code that only uses the resulting Rust values is not pinned. Page editing, packing,
  batches and the writers of a format are examples. The tests of these crates cover it,
  and the release gate runs them with all features. This check does not run them.

The packages of `kasumi-query` share one regeneration script and one test harness. The
check reduces the script to what it does for one package: it drops a branch, table entry
or option only if this package cannot reach it and evaluating it has no other effect.
It compares the rest. In the harness it compares everything but the list of components.
A new package can therefore be added to both without a new digest for the others.

Published times come from four harnesses, one in each of `kasumi-query`, `kasumi-kv`,
`kasumi-store` and `kasumi-frozen-run`. All of them are compared in full. Each must also
contain the statements that take the time of the thread, run the loop, alternate the order,
drop four pairs and keep thirty, pair the port with Rust and the control with Rust, and
print the middle ratio of Rust to Makoto. No digest excuses their absence. The 138 files of
`kasumi-query` and the one of each other crate that hand two sides to a harness are
compared in full too, because they choose the code of each side. A further one stops the check, and so does a file that takes
or prints such times by itself. Five additional Rust comparisons with `bench_` entry
points are pinned separately. Three cover schema checks, aggregates and ordering in
`kasumi-query`. Two measure the storage census and the live writer's point cache.
The check also pins the timing code for persisted text counts in `kasumi-engine`
and ascending table scans in `kasumi-kv`.
These comparisons use their own sample counts and measure changes within Rust.
What a file means by "Rust" is still a matter of reading.

These checks catch drift and the listed kinds of tampering. They do not turn a model
that was transcribed by hand into a proof about the source. That a Lean definition
says the same as the Rust or Makoto text beside it, that a contract clause says the
same as the theorem named for it, and that a new digest was recorded after a review
all remain a matter of reading. The C compiler, its flags in the environment and in
`~/.cargo/config.toml`, and whether the pinned C is what the frozen compiler emits
are outside `check.py`. Run `python3 -I -B` on the package's `makoto/regenerate.py`
for the last.

## Proof boundary

The kernel checks the Lean theorems. Correspondence with Rust relies on
reviewed source projections and Python extractors. Some extractors translate
decision tables. Others recognize a specific Rust control-flow fragment and
check it against a manually written model. A few effectful callers are pinned
by digest so that changes require renewed review. Regenerating extracted
source calls for reviewing the changed semantics and rebuilding the proofs.

The database proofs distinguish receipt lookup, preparation of a candidate,
publisher confirmation, and reader visibility. The MIR proofs interpret the compiler
output for three query methods, mutation target extraction, the name validator and
the timestamp decision for ordered command admission. Credential expiry at the
sampled timestamp is a typed refusal for every 64-bit timestamp and expiry
pair. [Compiled admission](Kasumi/AdmissionMir.lean). Other models use the source correspondence
described above. They treat returned I/O,
authorization, schema-validation and resource-check results as inputs where
the relevant module abstracts those calls. The query proof assumes ordered
source keys. The patch proof compares logical object contents and leaves byte
serialization outside its specification.

End-to-end command correctness remains open. In particular, the suite leaves
Rust compilation, full handler effects, the rest of query evaluation, general filesystem
durability across crashes, network behavior, cryptography, and distributed Raft
safety and liveness outside its theorems. The repository's integration and
release tests exercise real implementations at several of those boundaries.
