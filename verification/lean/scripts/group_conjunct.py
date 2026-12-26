#!/usr/bin/env python3
"""Check the two estimation passes, budget updates and conjunct ranking."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    sparse = read(QUERY + "makoto/sparse/src/sparse.mkt")
    exactly(body(sparse, "pub fn scheduled(range: u8, pass: u8) -> u8"),
            "if range == pass { 1 } else { 0 }")
    exactly(body(sparse, "pub fn minimum(a: u64, b: u64) -> u64"),
            "if a < b { a } else { b }")
    exactly(body(sparse, """
        pub fn priority(au: u8, an: u64, ap: u64, bu: u8, bn: u64, bp: u64) -> u8
    """), """
        if au < bu { return 0; }
        if au > bu { return 2; }
        if an < bn { return 0; }
        if an > bn { return 2; }
        if ap < bp { return 0; }
        if ap > bp { 2 } else { 1 }
    """)
    inline = read(QUERY + "makoto/sparse/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_minimum(v0: u64, v1: u64) -> u64"),
            "v0.min(v1)")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_6sparse_scheduled(v0: u8, v1: u8) -> bool"),
            "v0 == v1")
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_scheduled(v0: u8, v1: u8) -> u8"), """
        let mut v2: bool;
        let mut v3: u8;
        v2 = v0 == v1;
        if v2 { v3 = 1u8; } else { v3 = 0u8; }
        return v3;
    """)
    exactly(body(inline, """
        pub fn flag_order_makoto_6kasumi_6sparse_priority(
            v0: bool, v1: u64, v2: u64, v3: bool, v4: u64, v5: u64) -> ::core::cmp::Ordering
    """), """
        (v0, v1, v2).cmp(&(v3, v4, v5))
    """)
    exactly(body(inline, """
        pub fn makoto_6kasumi_6sparse_priority(
            v0: u8, v1: u64, v2: u64, v3: u8, v4: u64, v5: u64) -> u8
    """), """
        let mut v6: bool;
        let mut v7: bool;
        let mut v8: bool;
        let mut v9: bool;
        let mut v10: bool;
        let mut v11: bool;
        let mut v12: u8;
        v6 = v0 < v3;
        if v6 { return 0u8; }
        v7 = v0 > v3;
        if v7 { return 2u8; }
        v8 = v1 < v4;
        if v8 { return 0u8; }
        v9 = v1 > v4;
        if v9 { return 2u8; }
        v10 = v2 < v5;
        if v10 { return 0u8; }
        v11 = v2 > v5;
        if v11 { v12 = 2u8; } else { v12 = 1u8; }
        return v12;
    """)


def check_binding():
    sparse = read(QUERY + "src/structured/sparse.rs")
    exactly(body(sparse, "mod inline"), 'include!("../../makoto/sparse/inline.rs");')
    at(sparse, "pub(crate) mod conjunct;")
    bridge = read(QUERY + "src/structured/sparse/conjunct.rs")
    at(bridge, """
        #[cfg(feature = "makoto-counts")]
        use super::inline;
        use std::cmp::Ordering;
    """)
    for i, name in enumerate(("PASS", "BUDGET", "COMPARE")):
        at(bridge, f"""
            #[cfg(feature = "makoto-counts")]
            pub(in crate::structured) const {name}: u8 = {1 << i};
        """)
    at(bridge, """
        type Rank = (bool, usize, usize);
        #[derive(Clone, Copy, Default)]
        pub(in crate::structured) struct Policy {
            #[cfg(feature = "makoto-counts")] rust: u8,
        }
    """)
    exactly(body(bridge, "impl Policy"), """
        #[inline]
        pub(in crate::structured) fn current() -> Self {
            #[cfg(all(test, feature = "makoto-counts"))]
            {
                use crate::paired_bench::{
                    CountConjunctBudget, CountConjunctCompare, CountConjunctPass, Counts, reference,
                };
                let rust = match reference() {
                    Some(Counts) => u8::MAX,
                    Some(CountConjunctPass) => PASS,
                    Some(CountConjunctBudget) => BUDGET,
                    Some(CountConjunctCompare) => COMPARE,
                    _ => 0,
                };
                Self { rust }
            }
            #[cfg(not(all(test, feature = "makoto-counts")))]
            Self::default()
        }

        #[inline]
        pub(in crate::structured) fn pass(self, range: bool, pass: bool) -> bool {
            #[cfg(feature = "makoto-counts")]
            if self.rust & PASS == 0 {
                return inline::predicate_makoto_6kasumi_6sparse_scheduled(range.into(), pass.into());
            }
            range == pass
        }

        #[inline]
        pub(in crate::structured) fn budget(self, budget: usize, estimate: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if self.rust & BUDGET == 0 {
                return inline::makoto_6kasumi_6sparse_minimum(budget as u64, estimate as u64) as usize;
            }
            budget.min(estimate)
        }

        #[inline]
        pub(in crate::structured) fn compare(self, a: Rank, b: Rank) -> Ordering {
            #[cfg(feature = "makoto-counts")]
            if self.rust & COMPARE == 0 {
                return inline::flag_order_makoto_6kasumi_6sparse_priority(
                    a.0, a.1 as u64, a.2 as u64, b.0, b.1 as u64, b.2 as u64,
                );
            }
            a.cmp(&b)
        }
    """)


def check_walk():
    host = read(QUERY + "src/structured.rs")
    at(host, "use sparse::conjunct;")
    exactly(body(host, """
        fn conjunct_order(&self, children: &[Node<'_>], universe: usize,
            resident_universe: bool,) -> Result<Vec<usize>>
    """), """
        let policy = conjunct::Policy::current();
        let mut ranked = Vec::with_capacity(children.len());
        let mut budget = universe;
        let range = |node: &Node<'_>| {
            matches!(node, Node::Leaf { test: Test::Range { .. }, .. })
        };
        for pass in [false, true] {
            for (position, child) in children.iter().enumerate() {
                #[cfg(all(test, feature = "makoto-counts"))]
                conjunct::observe(conjunct::PASS);
                if !policy.pass(range(child), pass) {
                    continue;
                }
                let estimate = self.estimate(child, universe, budget, resident_universe)?;
                if let Some(estimate) = estimate {
                    #[cfg(all(test, feature = "makoto-counts"))]
                    conjunct::observe(conjunct::BUDGET);
                    budget = policy.budget(budget, estimate);
                }
                ranked.push((estimate.is_none(), estimate.unwrap_or(usize::MAX), position));
            }
        }
        ranked.sort_unstable_by(|&a, &b| {
            #[cfg(all(test, feature = "makoto-counts"))]
            conjunct::observe(conjunct::COMPARE);
            policy.compare(a, b)
        });
        Ok(ranked.into_iter().map(|(_, _, position)| position).collect())
    """)


def generate():
    check_decisions()
    check_binding()
    check_walk()
    return """-- Checked against Structured::conjunct_order, the three policy choices,
-- the sparse Makoto operations and their generated inline implementations.
import Kasumi.GroupCardSource

namespace Kasumi.GroupConjunct.Source
open GroupCutoff.Source (maxWord)

def selectPass (range pass : UInt8) : UInt8 := if range == pass then 1 else 0

def priority (x : UInt8) (a i : Nat) (y : UInt8) (b j : Nat) : UInt8 :=
  if x < y then 0 else if x > y then 2 else
  if a < b then 0 else if a > b then 2 else
  if i < j then 0 else if i > j then 2 else 1

def predicate (range pass : UInt8) : Bool := range == pass

def inlinePass (range pass : UInt8) : UInt8 := if range == pass then 1 else 0

def inlinePriority (x : UInt8) (a i : UInt64) (y : UInt8) (b j : UInt64) : UInt8 :=
  if x < y then 0 else if x > y then 2 else
  if a < b then 0 else if a > b then 2 else
  if i < j then 0 else if i > j then 2 else 1

structure Rank where
  unknown : Bool
  size : Nat
  pos : Nat

def rank (i : Nat) (k : Option UInt64) : Rank :=
  ⟨k.isNone, (k.map UInt64.toNat).getD maxWord, i⟩

def decode (tag : UInt8) : Ordering :=
  compare tag.toNat 1

def flagOrder (a b : Rank) : Ordering :=
  letI : Ord (Nat × Nat) := lexOrd
  letI : Ord (Bool × Nat × Nat) := lexOrd
  compare (a.unknown, a.size, a.pos) (b.unknown, b.size, b.pos)

structure Policy where
  pass : Bool → Bool → Bool
  budget : Nat → Nat → Nat
  cmp : Rank → Rank → Ordering

def makoto : Policy where
  pass range pass := predicate range.toUInt8 pass.toUInt8
  budget := GroupCard.Source.minimum
  cmp := flagOrder

def rust : Policy where
  pass range pass := range == pass
  budget := min
  cmp a b := (compare a.unknown.toNat b.unknown.toNat).then
    ((compare a.size b.size).then (compare a.pos b.pos))

def choose (mask : UInt8) : Policy where
  pass := if mask &&& 1 == 0 then makoto.pass else rust.pass
  budget := if mask &&& 2 == 0 then makoto.budget else rust.budget
  cmp := if mask &&& 4 == 0 then makoto.cmp else rust.cmp

-- The range flag is true exactly for a direct range leaf. A callback
-- receives the universe, current budget and resident flag on each call.
structure Child where
  range : Bool
  estimate : UInt64 → Nat → Bool → Except Nat (Option UInt64)

abbrev Slot := Child × Nat
abbrev Call := Nat × Nat

def schedule (d : Policy) (xs : List Child) : List Slot :=
  xs.zipIdx.filter (fun s => d.pass s.1.range false) ++
  xs.zipIdx.filter (fun s => d.pass s.1.range true)

def update (d : Policy) (budget : Nat) (k : Option UInt64) : Nat :=
  k.elim budget (fun n => d.budget budget n.toNat)

structure Result where
  calls : List Call
  outcome : Except Nat (Nat × List Rank)

def walk (d : Policy) (u : UInt64) (r : Bool) (budget : Nat) : List Slot → Result
  | [] => ⟨[], .ok (budget, [])⟩
  | (child, i) :: rest =>
    match child.estimate u budget r with
    | .error e => ⟨[(i, budget)], .error e⟩
    | .ok k =>
      let t := walk d u r (update d budget k) rest
      ⟨(i, budget) :: t.calls, t.outcome.map (fun (b, rs) => (b, rank i k :: rs))⟩

-- Model sort_unstable_by by its comparator and ordered permutation contract.
abbrev Sorter := (Rank → Rank → Ordering) → List Rank → List Rank

def order (d : Policy) (sort : Sorter) (u : UInt64) (r : Bool) (xs : List Child) :
    List Call × Except Nat (List Nat) :=
  let t := walk d u r u.toNat (schedule d xs)
  (t.calls, t.outcome.map (fun (_, rs) => (sort d.cmp rs).map Rank.pos))

end Kasumi.GroupConjunct.Source
"""


if __name__ == "__main__":
    write_or_check("GroupConjunctSource", generate())
