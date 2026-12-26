#!/usr/bin/env python3
"""Check admission of computed counts, heap growth and priority conversion."""

from mutation import exactly
from rust_source import body, read, write_or_check

QUERY = "crates/kasumi-query/"


def check_rank(host):
    exactly(body(host, "fn rust_count_key("), """
        if descending { !count } else { count }
    """)
    bridge = read(QUERY + "src/group_counts/makoto.rs")
    exactly(body(bridge, "fn count_key("), """
        inline::makoto_6kasumi_4cost_count_key(count as u64, descending.into()) as usize
    """)
    src = read(QUERY + "makoto/cost/src/cost.mkt")
    exactly(body(src, "pub fn count_key(count: u64, descending: u8) -> u64"), """
        if descending == 1 { u64::MAX - count } else { count }
    """)


def check_decisions():
    src = read(QUERY + "makoto/admission/src/admission.mkt")
    exactly(body(src, "pub fn admit(count: u64, used: u64, limit: u64) -> u8"), """
        if count == 0 { return 0; }
        if used < limit { 1 } else { 2 }
    """)
    exactly(body(src, "pub fn grow(slots: u64, limit: u64) -> u64"), """
        if limit == 0 { return 0; }
        if slots == 0 { return 1; }
        if slots > limit / 2 { return limit; }
        slots * 2
    """)


def check_binding():
    bridge = read(QUERY + "src/group_counts/admission.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/admission/inline.rs");')
    exactly(body(bridge, "enum Action"), "Ignore, Insert, Compare,")
    exactly(body(bridge, "fn decode(code: u8) -> Action"), """
        match code {
            0 => Action::Ignore,
            1 => Action::Insert,
            2 => Action::Compare,
            _ => unreachable!("invalid heap admission tag"),
        }
    """)
    exactly(body(bridge, """fn admit<const RUST: bool>(
        count: usize, used: usize, limit: usize) -> Action"""), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return decode(inline::makoto_6kasumi_9admission_admit(
                count as u64, used as u64, limit as u64,
            ));
        }
        if count == 0 { Action::Ignore }
        else if used < limit { Action::Insert }
        else { Action::Compare }
    """)
    exactly(body(bridge, "fn grow<const RUST: bool>(slots: usize, limit: usize) -> usize"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::makoto_6kasumi_9admission_grow(slots as u64, limit as u64) as usize;
        }
        slots.saturating_mul(2).max(1).min(limit)
    """)


def check_heap(host):
    exactly(body(host, "fn top_counts<'e>("), """
        #[cfg(all(test, feature = "makoto-counts"))]
        if crate::paired_bench::Counts.use_rust() {
            return self.top_counts_with::<true>(entries, limit, descending, iterator_bytes);
        }
        self.top_counts_with::<false>(entries, limit, descending, iterator_bytes)
    """)
    exactly(body(host, "fn top_counts_with<'e, const RUST: bool>("), """
        use admission::Action;
        let rank = |count| count_key(count, descending);
        type Entry<'a> = (usize, usize, &'a Scalar);
        let mut winners: BinaryHeap<Entry> = BinaryHeap::new();
        let (mut slots, mut bytes) = (0usize, 0);
        let mut remaining = self.matched;
        for (tie, (ordinal, (value, posting))) in entries.enumerate() {
            self.cancellation.check()?;
            if remaining::empty::<RUST>(remaining) { break; }
            if winners.len() == limit {
                let cutoff = rank(winners.peek().expect("positive group limit").0);
                let action = frontier(remaining, posting.len(), cutoff, descending);
                #[cfg(all(test, feature = "makoto-counts"))]
                makoto::heap_pages::inspect_frontier(action);
                match action {
                    Frontier::Stop => break,
                    Frontier::Skip => continue,
                    Frontier::Count => {}
                }
            }
            let count = (self.count)(ordinal, posting)?;
            remaining = remaining::consume::<RUST>(remaining, count).ok_or_else(|| {
                kasumi_types::Error::new(
                    ErrorCode::Corruption, "posting count exceeds remaining matches",
                )
            })?;
            let action = admission::admit::<RUST>(count, winners.len(), limit);
            if action == Action::Ignore { continue; }
            let entry = (rank(count), tie, value);
            if action == Action::Insert {
                if winners.len() == slots {
                    let next = admission::grow::<RUST>(slots, limit);
                    #[cfg(all(test, feature = "makoto-counts"))]
                    admission_queries::observe_growth(next);
                    let next_bytes = crate::allocation::vec_bytes::<Entry>(next)?;
                    self.memory.reserve(next_bytes)?;
                    winners.reserve_exact(next - slots);
                    self.memory.release(bytes)?;
                    (slots, bytes) = (next, next_bytes);
                }
                winners.push(entry);
            } else if let Some(mut worst) = winners.peek_mut()
                && lowest::replace::<RUST>(entry.0, worst.0) {
                *worst = entry;
            }
        }
        self.memory.release(iterator_bytes)?;
        for (priority, _, value) in winners {
            self.cancellation.check()?;
            self.insert(value, rank(priority))?;
        }
        self.memory.release(bytes)
    """)


def generate():
    host = read(QUERY + "src/group_counts.rs")
    check_rank(host)
    check_decisions()
    check_binding()
    check_heap(host)
    return """-- Checked against Fill::top_counts and the admission, growth and priority functions.
import Kasumi.GroupLowestSource
namespace Kasumi.GroupAdmission.Source
open Kasumi.GroupLowest.Source (Entry)

def wordMax : Nat := 2^64 - 1

inductive Action where
  | ignore | insert | compare

structure Rules where
  admit : Nat → Nat → Nat → Action
  grow : Nat → Nat → Nat
  replace : Nat → Nat → Bool

def tag (n used limit : Nat) : Nat :=
  if n = 0 then 0 else if used < limit then 1 else 2

def makoto : Rules where
  admit n used limit :=
    match tag n used limit with
    | 0 => .ignore
    | 1 => .insert
    | _ => .compare
  grow slots limit :=
    if limit = 0 then 0
    else if slots = 0 then 1
    else if slots > limit / 2 then limit else slots * 2
  replace := GroupLowest.Source.makoto.replace

def rust : Rules where
  admit n used limit :=
    if n = 0 then .ignore else if used < limit then .insert else .compare
  grow slots limit := min (max (min (slots * 2) wordMax) 1) limit
  replace := GroupLowest.Source.rust.replace

def rank (desc : Bool) (count : Nat) := if desc then wordMax - count else count

def ranked (desc : Bool) (x : Entry) : Entry := (rank desc x.1, x.2)

structure State where
  kept : List Entry
  slots : Nat

-- Input entries are the counts delivered to admission and their scan
-- ordinals. The heap stores priorities in place of the original counts.
def step (d : Rules) (heapify : List Entry → List Entry) (desc : Bool)
    (limit : Nat) (s : State) (x : Entry) : State :=
  match d.admit x.1 s.kept.length limit with
  | .ignore => s
  | .insert =>
    let capacity := if s.kept.length = s.slots then d.grow s.slots limit else s.slots
    ⟨heapify (ranked desc x :: s.kept), capacity⟩
  | .compare =>
    match s.kept with
    | [] => s
    | w :: ws =>
      if d.replace (rank desc x.1) w.1
      then ⟨heapify (ranked desc x :: ws), s.slots⟩ else s

def page (d : Rules) (heapify : List Entry → List Entry) (desc : Bool)
    (limit : Nat) (xs : List Entry) : State :=
  xs.foldl (step d heapify desc limit) ⟨[], 0⟩

end Kasumi.GroupAdmission.Source
"""


if __name__ == "__main__":
    write_or_check("GroupAdmissionSource", generate())
