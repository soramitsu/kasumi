# Independent analysis of patch 0005 (written before opening NOTES.txt, mutants-*.txt or the author's logs)

Sources read: patches 0004 and 0005, and at 2388a218 `rust_inline.rs` (all), `stream_prefix.rs` (all),
`stream_order/same/shared.rs.txt`, the inline Rust tests of `emission_tests/stream_prefix.rs`.

## What the patch changes
Only `Body::skip_common_prefix` in `rust_inline.rs` and its templates. The recognizer
(`stream_prefix::analyze`), the C emitter and the source loop that follows the skip are untouched, so:
- the set of accepted loops is the same as in base (0004), and so is the plan of each;
- the C output must be byte-identical to base. This is testable.

### A. Range checks (all exits: Constants, Position, Resume)
Before: `if shared != 0 && left <= A.len() && shared <= A.len() - left && right ... && reads` and then
`&A[left..left + shared]`. The test of a stream was left out if a limit already implied it (`plan.within`).
After: `ranges = A.get(left..).and_then(|s| s.get(..shared)).zip(B.get(right..)...)`, computed only if the
guards of the other reads hold, then `if let Some((a, b)) = ranges`.

`get(left..)` is Some iff left <= len. `get(..shared)` on the rest is Some iff shared <= len - left. That is
exactly the old test. `get` never panics. Differences:
 1. `shared != 0` is gone for EVERY exit. With shared == 0 the body can now run with two empty slices.
    Constants: `first` gives (0, 0, [], []), no return, cursors move by 0.
    Position/Resume: shared_prefix([], []) = 0, cursors move by 0, `0 < 0` is false so no return.
    So the body has no effect. It WOULD matter if a skip ever moved the cursors by `skipped - 1`
    (the shelved 0003 did). At 2388a218 there is no such path.
 2. A stream that is `within` a limit is now checked too. If the limit is right the check cannot fail when
    shared > 0. If shared == 0 and the start is past the end: None, nothing skipped, as before.
 3. The guards of the other reads are evaluated with shared == 0 too. They are comparisons of pure sums.
The evaluation of `left`/`right` moved behind the guards of the other reads. Sums are pure and wrapping.

### B. Order and equality
`first(a, b)`: if both have >= 16 bytes, the first 16 as big-endian u128 and the remainders. Else `short`:
 8..=15: first 8 << 64 | last 8. 4..=7: first 4 << 32 | last 4. 1..=3: s[0], s[n/2], s[n-1]. 0: 0.
Both lengths equal `shared`, so both take the same branch. For overlapping words: if the high words are
equal, the overlap in the low words is equal, so the most significant difference of the low words is the
first difference of the ranges. n=1: (s0,s0,s0); n=2: (s0,s1,s1); n=3: (s0,s1,s2). All bytes are covered.
Order: `x != y` returns by x < y; else, if there is a remainder, by `a.cmp(b)`, lexicographic on u8.
Equality: `x != y || (!a.is_empty() && a != b)`. If neither returns, all `shared` bytes are equal and the
cursors move by `shared`, as before.

### C. Observable behaviour
Skip reads only through slices, writes only locals (cursors), and returns only constants or the position.
Cursors may not be `&mut` parameters (analyze returns None for an exact assignment to a caller's place), so
no caller-visible state changes inside the skip. A difference returns only when both ranges and all other
reads are in bounds, and every limit admits those iterations.

### D. Things to try to break
 - names: `a, b, x, y, ranges, first, shared, order` against locals (`v{n}`, `arg{n}`, `helper{n}`): disjoint.
 - `{start}..` with a start such as `*v3`, `(v3 as usize)`, `3usize`, a chain of wrapping calls: precedence.
 - `{bytes}` of an array local, which needs auto-ref for `.get`; borrow of an array while cursors are assigned.
 - type inference of `first_chunk()`/`last_chunk()`/`split_first_chunk()` (8, 4 and 16 from `from_be_bytes`).
 - new warnings under `-D warnings` and clippy in a consumer crate.
 - debug profile: overflow checks inside the templates.
 - `usize` other than 64 bits: excluded by the const assert at the top of each definition.

### E. Tests edited
`emission_tests/stream_prefix.rs` (two tests): the edits change the anchor used to build the "slow" copy that
disables the skip: from `if shared != 0` to `= ranges {`. Must check that the replacement really disables the
skip (else fast == slow and the differential is vacuous). `emission_tests/ordered_ranges.rs` exists only
since 0004; edits add a third result and new assertions. Nothing is removed. To confirm by experiment.

Expectation from reading: sound. The rest of the review tries to refute this.
