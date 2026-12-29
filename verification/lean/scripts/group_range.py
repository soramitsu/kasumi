#!/usr/bin/env python3
"""Check scalar visits, cardinality and the two independent candidate caps."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    src = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(src, "pub fn visit(visited: u64, cap: u64) -> u8"),
            "if visited < cap { 1 } else { 0 }")
    exactly(body(src, "pub fn rows(total: u64, length: u64) -> u64"), """
        if total > u64::MAX - length { return u64::MAX; }
        total + length
    """)
    exactly(body(src, "pub fn values(total: u64) -> u64"), "rows(total, 1)")
    exactly(body(src, "pub fn over(total: u64, cap: u64) -> u8"),
            "if total > cap { 1 } else { 0 }")
    inline = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_visit(v0: u64, v1: u64) -> bool"),
            "v0 < v1")
    exactly(body(inline, """pub fn overflowing_makoto_6kasumi_7posting_rows(
            v0: u64, v1: u64) -> (u64, bool)"""), "v0.overflowing_add(v1)")
    exactly(body(inline, """pub fn overflowing_makoto_6kasumi_7posting_values(
            v0: u64) -> (u64, bool)"""), "v0.overflowing_add(1u64)")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_over(v0: u64, v1: u64) -> bool"),
            "v0 > v1")


def check_binding():
    # group_posting.py checks the common policy, native include and selectors.
    bridge = read(QUERY + "src/structured/posting.rs")
    exactly(body(bridge, "fn visit(self, visited: usize, cap: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_visit {
            return inline::predicate_makoto_6kasumi_7posting_visit(visited as u64, cap as u64);
        }
        visited + 1 <= cap
    """)
    exactly(body(bridge, "fn rows(self, total: usize, length: usize) -> usize"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_rows {
            let (sum, overflow) =
                inline::overflowing_makoto_6kasumi_7posting_rows(total as u64, length as u64);
            debug_assert!(!overflow);
            return sum as usize;
        }
        total + length
    """)
    exactly(body(bridge, "fn values(self, total: usize) -> usize"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_values {
            let (sum, overflow) =
                inline::overflowing_makoto_6kasumi_7posting_values(total as u64);
            debug_assert!(!overflow);
            return sum as usize;
        }
        total + 1
    """)
    exactly(body(bridge, "fn over(self, total: usize, cap: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_limit {
            return inline::predicate_makoto_6kasumi_7posting_over(total as u64, cap as u64);
        }
        total > cap
    """)


def check_charge(host):
    # GroupProbe uses the same charge. GroupRange.cardinality_charge
    # relates its one-counter result to both counters of this visitor.
    exactly(body(host, "fn entries(&self) -> impl DoubleEndedIterator<Item = (&'a Scalar, &'a Posting)>"), """
        self.bounds.as_ref().into_iter().flat_map(|(lower, upper)| {
            self.field.entries.range::<_, Scalar>((lower.as_ref(), upper.as_ref()))
        })
    """)
    exactly(body(host, "fn check_size(size: usize, limit: usize) -> Result<()>"), """
        if size > limit { Err(exhausted("query candidate budget exceeded")) }
        else { Ok(()) }
    """)
    exactly(body(host, """fn visit(
        &self, visit_cap: Option<usize>, cancellation: &QueryCancellation,
        mut visit: impl FnMut(&Posting) -> Result<()>,
    ) -> Result<()>"""), """
        let policy = posting::Policy::current();
        #[cfg(all(test, feature = "makoto-counts"))]
        let mut visits = 0;
        for (visited, (_, posting)) in self.entries().enumerate() {
            cancellation.check()?;
            if let Some(cap) = visit_cap && !policy.visit(visited, cap) {
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_range(posting::Stage::Visit(visited + 1, false));
                return Err(exhausted("query candidate budget exceeded"));
            }
            visit(posting)?;
            #[cfg(all(test, feature = "makoto-counts"))]
            { visits = visited + 1; }
        }
        #[cfg(all(test, feature = "makoto-counts"))]
        if visits != 0 {
            posting::observe_range(if visit_cap.is_some() {
                posting::Stage::Visit(visits, true)
            } else {
                posting::Stage::Uncapped(visits)
            });
        }
        Ok(())
    """)
    exactly(body(host, """fn cardinality(
        &self, cap: usize, cancellation: &QueryCancellation,
    ) -> Result<(usize, usize)>"""), """
        let policy = posting::Policy::current();
        let (mut rows, mut values) = (0usize, 0);
        self.visit(Some(cap), cancellation, |posting| {
            rows = policy.rows(rows, posting.len());
            values = policy.values(values);
            if policy.over(rows, cap) {
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_range(posting::Stage::Cardinality(rows, values, false));
                return Err(exhausted("query candidate budget exceeded"));
            }
            Ok(())
        })?;
        #[cfg(all(test, feature = "makoto-counts"))]
        posting::observe_range(posting::Stage::Cardinality(rows, values, true));
        Ok((rows, values))
    """)


def generate():
    check_decisions()
    check_binding()
    host = read(QUERY + "src/structured.rs")
    check_charge(host)
    at(host, """
        Test::Range { lower, upper } => {
            ScalarRange::new(self, *lower, *upper)?.visit(
                whole.then_some(cap), cancellation, add,
            )?;
        }
    """)
    return """\
-- Checked against the scalar range visitor, cardinality callback,
-- Makoto posting operations and generated inline host bindings.
import Kasumi.GroupHistogram
import Kasumi.GroupProbe

namespace Kasumi.GroupRange.Source
open GroupProbe.Source (Failure)
open GroupHistogram.Source (overflowing)

def admit (visited cap : Nat) : UInt8 := if visited < cap then 1 else 0
def rows := GroupHistogram.Source.merge
def values (total : Nat) := rows total 1
def over (total cap : Nat) : UInt8 := if total > cap then 1 else 0

def inlineAdmit (visited cap : UInt64) : Bool := visited < cap
def inlineOver (total cap : UInt64) : Bool := total > cap

structure Policy where
  allow : Nat → Nat → Bool
  add : Nat → Nat → Nat
  bump : Nat → Nat
  reject : Nat → Nat → Bool

-- Both additions take the low word after a debug assertion on the carry.
def makoto : Policy where
  allow i cap := admit i cap == 1
  add n k := (overflowing n k).1
  bump n := (overflowing n 1).1
  reject n cap := over n cap == 1

def rust : Policy where
  allow i cap := i + 1 ≤ cap
  add n k := n + k
  bump n := n + 1
  reject n cap := n > cap

-- The state represents all effects of the callback. The error type is
-- arbitrary so cancellation and budget errors can be distinguished from
-- any failure returned by a candidate collector.
def visit (d : Policy) (cap : Option Nat) (poll : Nat → Bool)
    (cancel budget : ε) (f : σ → List α → Except ε σ) (i : Nat) (s : σ) :
    List (List α) → Except ε σ
  | [] => .ok s
  | p :: ps =>
    if poll i then
      if cap.all (d.allow i) then
        match f s p with
        | .error e => .error e
        | .ok t => visit d cap poll cancel budget f (i + 1) t ps
      else .error budget
    else .error cancel

def count (d : Policy) (cap : Nat) (s : Nat × Nat) (p : List α) :
    Except Failure (Nat × Nat) :=
  let n := d.add s.1 p.length
  let v := d.bump s.2
  if d.reject n cap then .error .budget else .ok (n, v)

def cardinality (d : Policy) (cap : Nat) (poll : Nat → Bool)
    (ps : List (List α)) : Except Failure (Nat × Nat) :=
  visit d (some cap) poll .cancelled .budget (count d cap) 0 (0, 0) ps

end Kasumi.GroupRange.Source
"""


if __name__ == "__main__":
    write_or_check("GroupRangeSource", generate())
