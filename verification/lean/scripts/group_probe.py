#!/usr/bin/env python3
"""Check the budgeted intersection of a scalar range and one posting."""

from group_range import check_charge
from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    src = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(src, "pub fn nonempty(matches: u64) -> u8"),
            "if matches != 0 { 1 } else { 0 }")
    exactly(body(src, "pub fn smaller(other: u64, matches: u64) -> u8"),
            "if other <= matches { 1 } else { 0 }")
    inline = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_nonempty(v0: u64) -> bool"),
            "v0 != 0u64")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_smaller(v0: u64, v1: u64) -> bool"),
            "v0 <= v1")


def check_binding():
    # group_posting.py checks the policy selector and native include.
    bridge = read(QUERY + "src/structured/posting.rs")
    exactly(body(bridge, "fn nonempty(self, matches: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_nonempty {
            return inline::predicate_makoto_6kasumi_7posting_nonempty(matches as u64);
        }
        matches != 0
    """)
    exactly(body(bridge, "fn smaller(self, other: usize, matches: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_size {
            return inline::predicate_makoto_6kasumi_7posting_smaller(other as u64, matches as u64);
        }
        other <= matches
    """)


def check_call(host):
    at(host, """
        if let [first, second] = order.as_slice()
            && resident_universe
            && universe.ptr_eq(&self.ids)
            && let Some(ids) = self.intersect_range_posting(
                &children[*first], &children[*second], cap, cancellation,
            )?
        { return Ok(ids); }
    """)
    exactly(body(host, "fn contains(&self, id: &str) -> bool"), """
        match self {
            Self::One(owner) => owner.as_ref() == id,
            Self::Many(ids) => ids.contains(id),
        }
    """)
    exactly(body(host, """fn intersect_range_posting(
        &self, first: &Node<'_>, second: &Node<'_>, cap: usize, cancellation: &QueryCancellation,
    ) -> Result<Option<IdSet>>"""), """
        let (
            Node::Leaf { test: Test::Range { .. }, .. },
            Node::Leaf { path, test },
        ) = (first, second) else { return Ok(None); };
        if !matches!(test, Test::Eq(_) | Test::Contains(_) | Test::Exists(false)) {
            return Ok(None);
        }
        let Some(field) = self.fields.get(*path) else { return Ok(None); };
        let Some(range) = self.count_range(first, &[])? else { return Ok(None); };
        let (matches, _) = range.cardinality(cap, cancellation)?;
        let mut result = IdSet::new();
        let policy = posting::Policy::current();
        if policy.nonempty(matches) {
            let key = match test {
                Test::Eq(value) | Test::Contains(value) => scalar(Some(value), Some(field.kind))?,
                Test::Exists(false) => Scalar::Missing,
                _ => unreachable!("checked single-posting predicate"),
            };
            if let Some(other) = field.entries.get(&key) {
                if policy.smaller(other.len(), matches) {
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_probe(posting::Probe::SmallerOrEqual);
                    return Ok(None);
                }
                if crate::group_counts::intersect(matches, other.len()).0 ==
                    crate::group_counts::Intersect::Merge {
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_probe(posting::Probe::Merge);
                    return Ok(None);
                }
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_probe(posting::Probe::Scan);
                for (_, posting) in range.entries() {
                    for id in posting {
                        cancellation.check()?;
                        if other.contains(id) { result.insert(id.clone()); }
                    }
                }
            } else {
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_probe(posting::Probe::Absent);
            }
        } else {
            #[cfg(all(test, feature = "makoto-counts"))]
            posting::observe_probe(posting::Probe::Empty);
        }
        Ok(Some(result))
    """)


def generate():
    check_decisions()
    check_binding()
    host = read(QUERY + "src/structured.rs")
    check_charge(host)
    check_call(host)
    return """-- Checked against Structured::intersect_range_posting, ScalarRange::cardinality,
-- Makoto posting, the generated predicates and the host binding.
import Std

namespace Kasumi.GroupProbe.Source

def nonempty (rows : Nat) : UInt8 := if rows ≠ 0 then 1 else 0
def smaller (other rows : Nat) : UInt8 := if other ≤ rows then 1 else 0

def inlineNonempty (rows : UInt64) : Bool := rows != 0
def inlineSmaller (other rows : UInt64) : Bool := other ≤ rows

structure Decisions where
  lookup : Nat → Bool
  decline : Nat → Nat → Bool

def makoto : Decisions where
  lookup n := nonempty n == 1
  decline m n := smaller m n == 1

def rust : Decisions where
  lookup n := n != 0
  decline m n := m ≤ n

inductive Failure where
  | cancelled
  | budget
  | invalidKey

-- First pass over the selected scalar postings. Each value is polled
-- before either the value count or the row count can exceed the cap.
def charge (cap : Nat) (poll : Nat → Bool) (values rows : Nat) :
    List (List α) → Except Failure Nat
  | [] => .ok rows
  | p :: ps =>
    if poll values then
      if values + 1 > cap then .error .budget
      else if rows + p.length > cap then .error .budget
      else charge cap poll (values + 1) (rows + p.length) ps
    else .error .cancelled

-- Results are represented in range traversal order. The host inserts
-- each retained range owner into a set. Polls continue from the first pass.
def scan [DecidableEq α] (other : List α) (poll : Nat → Bool) (i : Nat) :
    List α → Except Failure (List α)
  | [] => .ok []
  | x :: xs =>
    if poll i then
      let keep := decide (x ∈ other)
      match scan other poll (i + 1) xs with
      | .error e => .error e
      | .ok rest => .ok (if keep then x :: rest else rest)
    else .error .cancelled

abbrev Result (α : Type) := Except Failure (Option (List α))

-- A successful None means fall back to the regular conjunction.
-- The second key lookup and the existing cost helper are inputs.
def probe [DecidableEq α] (d : Decisions) (cap : Nat) (poll : Nat → Bool)
    (ps : List (List α)) (second : Unit → Result α) (merge : Nat → Nat → Bool) : Result α :=
  match charge cap poll 0 0 ps with
  | .error e => .error e
  | .ok n =>
    if d.lookup n then
      match second () with
      | .error e => .error e
      | .ok none => .ok (some [])
      | .ok (some other) =>
        if d.decline other.length n then .ok none
        else if merge n other.length then .ok none
        else
          match scan other poll ps.length ps.flatten with
          | .error e => .error e
          | .ok ids => .ok (some ids)
    else .ok (some [])

end Kasumi.GroupProbe.Source
"""


if __name__ == "__main__":
    write_or_check("GroupProbeSource", generate())
