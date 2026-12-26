#!/usr/bin/env python3
"""Check the non-range estimates and all seven independent reference switches."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    sparse = read(QUERY + "makoto/sparse/src/sparse.mkt")
    exactly(body(sparse, "pub fn minimum(a: u64, b: u64) -> u64"),
            "if a < b { a } else { b }")
    exactly(body(sparse, "pub fn existence(wanted: u8, resident: u8) -> u8"), """
        if wanted != 0 { return 0; }
        if resident != 0 { 1 } else { 2 }
    """)
    inline = read(QUERY + "makoto/sparse/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_minimum(v0: u64, v1: u64) -> u64"), """
        v0.min(v1)
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_existence(v0: u8, v1: u8) -> u8"), """
        if v0 != 0 { 0 } else { 2 - u8::from(v1 != 0) }
    """)
    exactly(body(inline, """
        pub fn flags_makoto_6kasumi_6sparse_existence(v0: bool, v1: bool) -> u8
    """), "if v0 { 0 } else if v1 { 1 } else { 2 }")
    posting = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(posting, "pub fn rows(total: u64, length: u64) -> u64"), """
        if total > u64::MAX - length { return u64::MAX; }
        total + length
    """)
    exactly(body(posting, "pub fn minus(universe: u64, excluded: u64) -> u64"), """
        if excluded > universe { return 0; }
        universe - excluded
    """)
    generated = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(generated, "pub fn makoto_6kasumi_7posting_rows(v0: u64, v1: u64) -> u64"),
            "v0.saturating_add(v1)")
    exactly(body(generated, "pub fn makoto_6kasumi_7posting_minus(v0: u64, v1: u64) -> u64"), """
        let mut v2: bool; let mut v3: u64;
        v2 = v1 > v0;
        if v2 { return 0u64; }
        v3 = (v0).wrapping_sub(v1);
        return v3;
    """)


def check_binding():
    sparse = read(QUERY + "src/structured/sparse.rs")
    exactly(body(sparse, "mod inline"), 'include!("../../makoto/sparse/inline.rs");')
    at(sparse, "pub(crate) mod card;")
    posting = read(QUERY + "src/structured/posting.rs")
    exactly(body(posting, "mod inline"), 'include!("../../makoto/posting/inline.rs");')
    for name in ("rows", "minus"):
        at(posting, f"""
            #[cfg(feature = "makoto-counts")]
            pub(super) use inline::makoto_6kasumi_7posting_{name} as saturating_{name};
        """)
    bridge = read(QUERY + "src/structured/sparse/card.rs")
    at(bridge, """
        #[cfg(feature = "makoto-counts")]
        use super::inline;
        #[cfg(feature = "makoto-counts")]
        use crate::structured::posting;
    """)
    bits = ("MIN", "SUM", "CAP", "LIST", "ROUTE", "MISSING", "ABSENT")
    for i, bit in enumerate(bits):
        at(bridge, f"""
            #[cfg(feature = "makoto-counts")]
            pub(in crate::structured) const {bit}: u8 = {1 << i};
        """)
    at(bridge, """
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
                    CountCardAbsent, CountCardCap, CountCardList, CountCardMin, CountCardMissing,
                    CountCardRoute, CountCardSum, Counts, reference,
                };
                let rust = match reference() {
                    Some(Counts) => u8::MAX,
                    Some(CountCardMin) => MIN,
                    Some(CountCardSum) => SUM,
                    Some(CountCardCap) => CAP,
                    Some(CountCardList) => LIST,
                    Some(CountCardRoute) => ROUTE,
                    Some(CountCardMissing) => MISSING,
                    Some(CountCardAbsent) => ABSENT,
                    _ => 0,
                };
                Self { rust }
            }
            #[cfg(not(all(test, feature = "makoto-counts")))]
            Self::default()
        }

        #[inline]
        pub(in crate::structured) fn minimum(self, best: usize, next: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if self.rust & MIN == 0 {
                return inline::makoto_6kasumi_6sparse_minimum(best as u64, next as u64) as usize;
            }
            best.min(next)
        }

        #[inline]
        pub(in crate::structured) fn sum(self, total: usize, next: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if self.rust & SUM == 0 {
                return posting::saturating_rows(total as u64, next as u64) as usize;
            }
            total.saturating_add(next)
        }

        #[inline]
        pub(in crate::structured) fn cap(self, total: usize, universe: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if self.rust & CAP == 0 {
                return inline::makoto_6kasumi_6sparse_minimum(total as u64, universe as u64) as usize;
            }
            total.min(universe)
        }

        #[inline]
        pub(in crate::structured) fn list(self, total: usize, count: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if self.rust & LIST == 0 {
                return posting::saturating_rows(total as u64, count as u64) as usize;
            }
            total.saturating_add(count)
        }

        #[inline]
        pub(in crate::structured) fn route(self, wanted: bool, resident: bool) -> u8 {
            #[cfg(feature = "makoto-counts")]
            if self.rust & ROUTE == 0 {
                return inline::flags_makoto_6kasumi_6sparse_existence(wanted, resident);
            }
            if wanted {
                0
            } else if resident {
                1
            } else {
                2
            }
        }

        #[inline]
        pub(in crate::structured) fn missing(self, count: usize, universe: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if self.rust & MISSING == 0 {
                return inline::makoto_6kasumi_6sparse_minimum(count as u64, universe as u64) as usize;
            }
            count.min(universe)
        }

        #[inline]
        pub(in crate::structured) fn absent(self, universe: usize, present: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if self.rust & ABSENT == 0 {
                return posting::saturating_minus(universe as u64, present as u64) as usize;
            }
            universe.saturating_sub(present)
        }
    """)


def check_walk():
    host = read(QUERY + "src/structured.rs")
    at(host, "use sparse::card;")
    walk = body(host, """
        fn estimate(&self, node: &Node<'_>, universe: usize, budget: usize,
            resident_universe: bool,) -> Result<Option<usize>>
    """)
    # The range estimate projection checks the rest of this body.
    exactly(walk[:at(walk, "Test::Range { lower, upper } =>")], """
        Ok(match node {
            Node::All => Some(universe),
            Node::Not(child) => matches!(**child, Node::All).then_some(0),
            Node::And(children) => {
                let policy = card::Policy::current();
                let mut best = None;
                for child in children {
                    if let Some(estimate) =
                        self.estimate(child, universe, budget, resident_universe)?
                    {
                        best = Some(best.map_or(estimate, |prior| {
                            #[cfg(all(test, feature = "makoto-counts"))]
                            card::observe(card::MIN);
                            policy.minimum(prior, estimate)
                        }));
                    }
                }
                best
            }
            Node::Or(children) => {
                let policy = card::Policy::current();
                let mut total = 0usize;
                for child in children {
                    match self.estimate(child, universe, budget, resident_universe)? {
                        Some(estimate) => {
                            #[cfg(all(test, feature = "makoto-counts"))]
                            card::observe(card::SUM);
                            total = policy.sum(total, estimate);
                        }
                        None => return Ok(None),
                    }
                }
                #[cfg(all(test, feature = "makoto-counts"))]
                card::observe(card::CAP);
                Some(policy.cap(total, universe))
            }
            Node::Leaf { path, test } => {
                let Some(index) = self.fields.get(*path) else {
                    return Ok(None);
                };
                let kind = Some(index.kind);
                let ids = |value: &Value| -> Result<usize> {
                    Ok(index
                        .entries
                        .get(&scalar(Some(value), kind)?)
                        .map_or(0, Posting::len))
                };
                Some(match test {
                    Test::Eq(value) | Test::Contains(value) => ids(value)?,
                    Test::In(values) => {
                        let policy = card::Policy::current();
                        values.iter().try_fold(0usize, |total, value| {
                            ids(value).map(|count| {
                                #[cfg(all(test, feature = "makoto-counts"))]
                                card::observe(card::LIST);
                                policy.list(total, count)
                            })
                        })?
                    }
                    Test::Exists(wanted) => {
                        let policy = card::Policy::current();
                        #[cfg(all(test, feature = "makoto-counts"))]
                        card::observe(card::ROUTE);
                        match policy.route(*wanted, resident_universe) {
                            0 => index.present.len(),
                            1 => {
                                let count =
                                    index.entries.get(&Scalar::Missing).map_or(0, Posting::len);
                                #[cfg(all(test, feature = "makoto-counts"))]
                                card::observe(card::MISSING);
                                policy.missing(count, universe)
                            }
                            _ => {
                                #[cfg(all(test, feature = "makoto-counts"))]
                                card::observe(card::ABSENT);
                                policy.absent(universe, index.present.len())
                            }
                        }
                    }
    """)


def generate():
    check_decisions()
    check_binding()
    check_walk()
    return """-- Checked against Structured::estimate, the seven card selectors, the
-- sparse and posting operations and the generated inline bindings.
import Kasumi.GroupEstimateSource
import Kasumi.GroupBooleanSource

namespace Kasumi.GroupCard.Source
open GroupCutoff.Source (maxWord)

def minimum (a b : Nat) : Nat := if a < b then a else b

def existence (wanted resident : UInt8) : UInt8 :=
  if wanted != 0 then 0 else if resident != 0 then 1 else 2

def inlineMinimum (a b : UInt64) : Nat := (min a b).toNat

def inlineExistence (w r : UInt8) : UInt8 :=
  if w != 0 then 0 else 2 - (r != 0).toUInt8

def flags (w r : Bool) : UInt8 :=
  if w then 0 else if r then 1 else 2

structure Policy where
  best : Nat → Nat → Nat
  sum : Nat → UInt64 → Nat
  cap : Nat → Nat → Nat
  list : Nat → UInt64 → Nat
  route : Bool → Bool → UInt8
  missing : Nat → Nat → Nat
  absent : Nat → Nat → Nat

def makoto : Policy where
  best := minimum
  sum := GroupEstimate.Source.makoto.add
  cap := minimum
  list := GroupEstimate.Source.makoto.add
  route := flags
  missing := minimum
  absent := GroupBoolean.Source.minus

def rust : Policy where
  best := min
  sum n k := min maxWord (n + k.toNat)
  cap := min
  list n k := min maxWord (n + k.toNat)
  route w r := if w then 0 else if r then 1 else 2
  missing := min
  absent u p := u - p

def choose (mask : UInt8) : Policy where
  best := if mask &&& 1 == 0 then makoto.best else rust.best
  sum := if mask &&& 2 == 0 then makoto.sum else rust.sum
  cap := if mask &&& 4 == 0 then makoto.cap else rust.cap
  list := if mask &&& 8 == 0 then makoto.list else rust.list
  route := if mask &&& 16 == 0 then makoto.route else rust.route
  missing := if mask &&& 32 == 0 then makoto.missing else rust.missing
  absent := if mask &&& 64 == 0 then makoto.absent else rust.absent

-- Each input is one child estimate or scalar lookup in source order.
-- None denotes an unknown child estimate, but an absent posting in IN.
-- Natural tags distinguish errors. The consumed prefix includes a failing
-- child or lookup. For Exists, visited counts missing-key lookups.
abbrev Input := Except Nat (Option UInt64)
structure Result where
  visited : Nat
  outcome : Except Nat (Option Nat)

def keep (d : Policy) (best : Option Nat) : Option UInt64 → Option Nat
  | none => best
  | some k => some (best.elim k.toNat (fun n => d.best n k.toNat))

def conjunction (d : Policy) (i : Nat) (best : Option Nat) : List Input → Result
  | [] => ⟨i, .ok best⟩
  | .error e :: _ => ⟨i + 1, .error e⟩
  | .ok k :: ks => conjunction d (i + 1) (keep d best k) ks

def disjunction (d : Policy) (u i n : Nat) : List Input → Result
  | [] => ⟨i, .ok (some (d.cap n u))⟩
  | .error e :: _ => ⟨i + 1, .error e⟩
  | .ok none :: _ => ⟨i + 1, .ok none⟩
  | .ok (some k) :: ks => disjunction d u (i + 1) (d.sum n k) ks

def inList (d : Policy) (i n : Nat) : List Input → Result
  | [] => ⟨i, .ok (some n)⟩
  | .error e :: _ => ⟨i + 1, .error e⟩
  | .ok k :: ks => inList d (i + 1) (d.list n (k.getD 0)) ks

def existsTest (d : Policy) (u : Nat) (w r : Bool) (p : UInt64) (m : Option UInt64) : Result :=
  match d.route w r with
  | 0 => ⟨0, .ok (some p.toNat)⟩
  | 1 => ⟨1, .ok (some (d.missing (m.getD 0).toNat u))⟩
  | _ => ⟨0, .ok (some (d.absent u p.toNat))⟩

inductive Test where
  | eqOrContains (value : Input)
  | values (lookups : List Input)
  | existsKey (wanted : Bool) (present : UInt64) (missing : Option UInt64)

inductive Plan where
  | all
  | negated (isAll : Bool)
  | andNode (children : List Input)
  | orNode (children : List Input)
  | leaf (indexed : Bool) (test : Test)

def estimate (d : Policy) (u : UInt64) (r : Bool) : Plan → Result
  | .all => ⟨0, .ok (some u.toNat)⟩
  | .negated isAll => ⟨0, .ok (if isAll then some 0 else none)⟩
  | .andNode children => conjunction d 0 none children
  | .orNode children => disjunction d u.toNat 0 0 children
  | .leaf false _ => ⟨0, .ok none⟩
  | .leaf true (.eqOrContains (.error e)) => ⟨1, .error e⟩
  | .leaf true (.eqOrContains (.ok k)) => ⟨1, .ok (some (k.getD 0).toNat)⟩
  | .leaf true (.values lookups) => inList d 0 0 lookups
  | .leaf true (.existsKey w p m) => existsTest d u.toNat w r p m

end Kasumi.GroupCard.Source
"""


if __name__ == "__main__":
    write_or_check("GroupCardSource", generate())
