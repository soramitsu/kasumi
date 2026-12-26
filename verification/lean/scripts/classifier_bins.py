#!/usr/bin/env python3
"""Check classifier prefix, tail and production callers against their Lean model."""

from group_intake import QUERY
from mutation import exactly
from publication import at, sequence
from rust_source import body, read, reviewed_body, write_or_check


def check_callers(src):
    # GroupHistogram checks the IN caller. The ordinary selective planner
    # can pass nonresident candidates, with no half-collection precondition.
    plan = body(read(QUERY + "src/group_counts.rs"), "fn plan<")
    at(plan, """
        if other == Alternative::Classify {
            let bins = memory.scope(|memory| {
                memory.reserve(workspace::imbl_iterator_bytes()?)?;
                classify::counts(
                    field, candidates, resident_candidates.then_some(universe), cancellation, memory,
                ).map(|bins| (bins, 0))
            })?;
            return Ok(Some(PostingCounts { filtered: Filtered::ByValue(bins), ..counts }));
        }
    """)
    # Bind the reviewed fast returns, workspace errors and all key-width
    # dispatches as well as the explicit iterator wiring checked below.
    for name, digest in (
        ("counts", "9b86bcea3748449b6f8db60bb0abac6d1174233c18ad2324ce7a5c5eba64f1c0"),
        ("pair_counts", "c484a7a122f497ed00685d711fa00d2f036e3382ddbff30545c470c570480cec"),
    ):
        reviewed_body(src, f"fn {name}<", digest)
    sequence(body(src, "fn counts<"),
             "let mut counts = [0; MAX_VALUES];",
             "let mut ids = candidates.iter().peekable();",
             "count_prefix(candidates.len(), &mut ids, postings, &mut counts, cancellation, memory,)?;",
             "count_tail(ids,")
    sequence(body(src, "fn pair_counts<"),
             "let mut counts = [0; MAX_VALUES];",
             "count_prefix(left.len(), &mut a, postings, &mut counts, cancellation, memory,)?;",
             "count_prefix(right.len(), &mut b, postings, &mut counts, cancellation, memory,)?;",
             """let ids = std::iter::from_fn(|| match (a.peek(), b.peek()) {
                (Some(x), Some(y)) if x < y => a.next(),
                (Some(_), None) => a.next(),
                _ => b.next(),
             });""",
             "count_tail(ids.peekable(),", "left.len() + right.len(),")
    exactly(body(src, """fn shared_prefix<'a, W: QueryWorkspace>(
        group: &IdSet, start: &str,
        candidates: &mut Peekable<impl Iterator<Item = &'a Arc<str>>>,
        total: usize, cancellation: &QueryCancellation, memory: &mut QueryMemory<W>,
    ) -> Result<usize>"""), """
        memory.scope(|memory| {
            if let Err(error) = memory.reserve(workspace::imbl_iterator_bytes()?) {
                cancellation.check()?;
                return if error.code == ErrorCode::ResourceExhausted {
                    Ok((0, 0))
                } else {
                    Err(error)
                };
            }
            let mut posted = group.range::<_, str>((Bound::Included(start), Bound::Unbounded));
            let lookahead = cursor::lookahead(group.len(), total);
            let increment = histogram::shared_step();
            let mut matched = 0;
            while let Some(&candidate) = candidates.peek() {
                cancellation.check()?;
                if !posted.by_ref().take(lookahead).any(|owner| Arc::ptr_eq(owner, candidate)) {
                    break;
                }
                candidates.next();
                matched = increment(matched);
            }
            Ok((matched, 0))
        })
    """)
    at(src, "mod residual;")
    at(src, "mod eligibility;")
    at(src, "mod tiny;")
    arms = "".join(f"""
        {n} => count_remaining(
            ids, postings, residual, counts, cancellation, FixedTiny::<{n}, RUST, RUST_TINY>::new,
        ),
    """ for n in range(4, 8))
    exactly(body(src, "fn count_fixed_tiny<'a, const RUST: bool, const RUST_TINY: bool>"), f"""
        match width {{
            {arms}
            _ => unreachable!("fixed tiny search requires four through seven bytes"),
        }}
    """)
    args = "ids, endpoints, total, postings, resident_universe, counts, cancellation,"
    exactly(body(src, "fn count_tail<"), f"""
        #[cfg(all(test, feature = "makoto-counts"))]
        if crate::paired_bench::Counts.use_rust() {{
            return count_tail_with::<true, true, true, true>({args});
        }}
        #[cfg(all(test, feature = "makoto-counts"))]
        if crate::paired_bench::CountEligibility.use_rust() {{
            return count_tail_with::<false, true, false, false>({args});
        }}
        #[cfg(all(test, feature = "makoto-counts"))]
        if crate::paired_bench::CountTiny.use_rust() {{
            return count_tail_with::<false, false, true, false>({args});
        }}
        #[cfg(all(test, feature = "makoto-counts"))]
        if crate::paired_bench::CountShort.use_rust() {{
            return count_tail_with::<false, false, false, true>({args});
        }}
        count_tail_with::<USE_RUST, USE_RUST, USE_RUST, USE_RUST>({args})
    """)
    exactly(body(src, """fn count_tail_with<
        'a, const RUST: bool, const RUST_ELIGIBILITY: bool, const RUST_TINY: bool, const RUST_SHORT: bool, >"""), """
        let Some(first) = ids.peek() else { return Ok(()); };
        let residual = residual::last(
            resident_universe, postings.iter().map(|(posting, _)| posting.len()),
        );
        let (lo, hi) = endpoints();
        match lookup(first.len(), lo.len(), hi.len(), total) {
            Lookup::FixedTiny => {
                count_fixed_tiny::<RUST, RUST_TINY>(
                    first.len(), ids, postings, residual, counts, cancellation,
                )?;
            }
            Lookup::Tiny => count_remaining(
                ids, postings, residual, counts, cancellation, TinyId::<RUST, RUST_TINY>::new,
            )?,
            Lookup::Inspect if let Some(offset) = shared_interval_offset(lo, hi, postings) => {
                let width = offset + 8;
                if eligibility::exact::<RUST_ELIGIBILITY>(first.len(), width) {
                    count_remaining(ids, postings, residual, counts, cancellation, |text| {
                        SuffixId::<RUST, RUST_ELIGIBILITY>::new(text, width)
                    })?;
                } else {
                    count_remaining(ids, postings, residual, counts, cancellation, |text| {
                        PrefixId::<RUST, RUST_ELIGIBILITY>::new(text, offset)
                    })?;
                }
            }
            Lookup::Inspect | Lookup::Short => {
                count_remaining(
                    ids, postings, residual, counts, cancellation, ShortId::<RUST, RUST_SHORT>::new,
                )?;
            }
        }
        Ok(())
    """)


def generate():
    src = read(QUERY + "src/group_counts/classify.rs")
    check_callers(src)
    at(src, "pub(super) const MAX_VALUES: usize = 8;")
    at(src, """use super::{
        FieldIndex, IdSet, Posting, QueryCancellation, Result, endpoint, histogram, lookup, short_key,
    };""")
    exactly(body(src, "fn count_prefix<"), """
        if cursor::eligible(total)
            && let Some(&start) = ids.peek()
            && let Some((group, ordinal)) = postings.iter().find_map(|&(posting, ordinal)| {
                let Posting::Many(group) = posting else { return None; };
                (cursor::posting(group.len(), total)
                    && group.get(start).is_some_and(|owner| Arc::ptr_eq(owner, start)))
                .then_some((group, ordinal))
            })
        {
            let run = shared_prefix(group, start, ids, total, cancellation, memory)?;
            histogram::prefix(&mut counts[ordinal], run);
        }
        Ok(())
    """)
    exactly(body(src, "fn count_remaining<"), """
        let hit_bin = histogram::hits();
        let decisions = residual::Selection::new();
        let probes = decisions.probes(residual, postings.len());
        for id in ids {
            cancellation.check()?;
            let key = pack(id);
            let hit = postings[..probes].iter().position(|(posting, _)| match (&key, posting) {
                (Some(key), Posting::Many(ids)) => ids.contains(key),
                _ => posting.contains(id),
            });
            if let Some(hit) = decisions.resolve(hit, residual) {
                hit_bin(&mut counts[postings[hit].1]);
                postings.swap(0, hit);
            }
        }
        Ok(())
    """)
    return """-- Checked against the single and paired classifier and their prefix and tail loops.
import Kasumi.GroupHistogram
namespace Kasumi.ClassifierBins.Source
open GroupHistogram.Source

-- One observation per candidate. A failed lookahead leaves the candidate
-- in the iterator. Cancellation aborts before advancing either iterator.
def shared : List (Except Nat Bool) → Except Nat Nat
  | [] | .ok false :: _ => .ok 0
  | .error e :: _ => .error e
  | .ok true :: xs => (shared xs).map Nat.succ

-- Both matched-ID loops check cancellation before the membership test.
-- Retain the unconsumed iterator even on error. A prefix observation
-- includes the host's lookahead result for this occurrence.
def matched {α : Type} (probe : α → Except Nat Bool) (step : Nat → Nat) (count : Nat) :
    List α → Except Nat Nat × List α
  | [] => (.ok count, [])
  | x :: xs =>
    match probe x with
    | .error e => (.error e, x :: xs)
    | .ok false => (.ok count, x :: xs)
    | .ok true => matched probe step (step count) xs

abbrev Arithmetic := Nat → Nat → Nat
abbrev Order := Slot → Slot
abbrev Probe := Except Nat (Order → Option Slot)

def write (op : Arithmetic) (bins : Bins) (hit : Slot) (n : Nat) : Bins :=
  fun i => if i = hit then op (bins i) n else bins i

def swap (order : Order) (hit : Slot) : Order :=
  fun i => if i = 0 then order hit else if i = hit then order 0 else order i

-- A hit is an index in the current probe order. The residual, when
-- available, is the final position in that order, even after a swap.
def remaining (op : Arithmetic) (last : Option Slot) (order : Order) (bins : Bins) :
    List Probe → Except Nat Bins
  | [] => .ok bins
  | .error e :: _ => .error e
  | .ok probe :: xs =>
    match (probe order).or last with
    | none => remaining op last order bins xs
    | some i => remaining op last (swap order i) (write op bins (order i) 1) xs

def single (op : Arithmetic) (slot : Slot) (n : Nat) (last : Option Slot)
    (xs : List Probe) : Except Nat Bins :=
  remaining op last id (write op (fun _ => 0) slot n) xs

def paired (op : Arithmetic) (a b : Slot) (m n : Nat) (last : Option Slot)
    (xs : List Probe) : Except Nat Bins :=
  remaining op last id (write op (write op (fun _ => 0) a m) b n) xs

end Kasumi.ClassifierBins.Source
"""


if __name__ == "__main__":
    write_or_check("ClassifierBinsSource", generate())
