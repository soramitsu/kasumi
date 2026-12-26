#!/usr/bin/env python3
"""Check the indexed range estimator and each independent reference selector."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    src = read(QUERY + "makoto/sparse/src/sparse.mkt")
    exactly(body(src, "pub fn limit(budget: u64) -> u64"),
            "if budget < 4096 { budget } else { 4096 }")
    exactly(body(src, "pub fn stop(total: u64, visited: u64, limit: u64) -> u8"),
            "if total > limit || visited >= limit { 1 } else { 0 }")
    exactly(body(src, "pub fn broad(universe: u64, total: u64) -> u64"),
            "if universe > total { universe } else { total }")
    inline = read(QUERY + "makoto/sparse/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_limit(v0: u64) -> u64"), """
        let mut v1: bool; let mut v2: u64;
        v1 = v0 < 4096u64;
        if v1 { v2 = v0; } else { v2 = 4096u64; }
        return v2;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_stop(v0: u64, v1: u64, v2: u64) -> u8"), """
        let mut v3: bool; let mut v4: bool; let mut v5: bool; let mut v6: u8;
        v3 = v0 > v2;
        if v3 { v4 = true; } else { v5 = v1 >= v2; v4 = v5; }
        if v4 { v6 = 1u8; } else { v6 = 0u8; }
        return v6;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_broad(v0: u64, v1: u64) -> u64"), """
        let mut v2: bool; let mut v3: u64;
        v2 = v0 > v1;
        if v2 { v3 = v0; } else { v3 = v1; }
        return v3;
    """)

    # The range visitor checks the same source operation but uses its
    # overflowing export. This caller must consume the saturated sum.
    posting = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(posting, "pub fn rows(total: u64, length: u64) -> u64"), """
        if total > u64::MAX - length { return u64::MAX; }
        total + length
    """)
    rows = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(rows, "pub fn makoto_6kasumi_7posting_rows(v0: u64, v1: u64) -> u64"),
            "v0.saturating_add(v1)")


def check_binding():
    sparse = read(QUERY + "src/structured/sparse.rs")
    exactly(body(sparse, "mod inline"), 'include!("../../makoto/sparse/inline.rs");')
    at(sparse, "pub(crate) mod estimate;")
    posting = read(QUERY + "src/structured/posting.rs")
    exactly(body(posting, "mod inline"), 'include!("../../makoto/posting/inline.rs");')
    at(posting, """
        #[cfg(feature = "makoto-counts")]
        pub(super) use inline::makoto_6kasumi_7posting_rows as saturating_rows;
    """)
    bridge = read(QUERY + "src/structured/sparse/estimate.rs")
    at(bridge, """
        #[cfg(feature = "makoto-counts")]
        use super::inline;
        use crate::structured::RANGE_ESTIMATE_BUDGET;
    """)
    at(bridge, """
        #[derive(Default, Clone, Copy)]
        pub(in crate::structured) struct Policy {
            #[cfg(feature = "makoto-counts")] rust_limit: bool,
            #[cfg(feature = "makoto-counts")] rust_add: bool,
            #[cfg(feature = "makoto-counts")] rust_stop: bool,
            #[cfg(feature = "makoto-counts")] rust_broad: bool,
        }
    """)
    exactly(body(bridge, "impl Policy"), """
        #[inline]
        pub(in crate::structured) fn current() -> Self {
            #[cfg(all(test, feature = "makoto-counts"))] {
                use crate::paired_bench::{
                    CountEstimateAdd, CountEstimateBroad, CountEstimateLimit, CountEstimateStop,
                    Counts, reference,
                };
                let component = reference();
                Self {
                    rust_limit: matches!(component, Some(Counts | CountEstimateLimit)),
                    rust_add: matches!(component, Some(Counts | CountEstimateAdd)),
                    rust_stop: matches!(component, Some(Counts | CountEstimateStop)),
                    rust_broad: matches!(component, Some(Counts | CountEstimateBroad)),
                }
            }
            #[cfg(not(all(test, feature = "makoto-counts")))]
            Self::default()
        }
        #[inline]
        pub(in crate::structured) fn limit(self, budget: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if !self.rust_limit {
                return inline::makoto_6kasumi_6sparse_limit(budget as u64) as usize;
            }
            budget.min(RANGE_ESTIMATE_BUDGET)
        }
        #[inline]
        pub(in crate::structured) fn add(self, total: usize, length: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if !self.rust_add {
                return crate::structured::posting::saturating_rows(total as u64, length as u64)
                    as usize;
            }
            total.saturating_add(length)
        }
        #[inline]
        pub(in crate::structured) fn stop(self, total: usize, visited: usize, limit: usize) -> bool {
            #[cfg(feature = "makoto-counts")]
            if !self.rust_stop {
                return inline::makoto_6kasumi_6sparse_stop(
                    total as u64, visited as u64, limit as u64) == 1;
            }
            total > limit || visited >= limit
        }
        #[inline]
        pub(in crate::structured) fn broad(self, universe: usize, total: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if !self.rust_broad {
                return inline::makoto_6kasumi_6sparse_broad(universe as u64, total as u64) as usize;
            }
            universe.max(total)
        }
    """)


def check_walk():
    host = read(QUERY + "src/structured.rs")
    at(host, "const RANGE_ESTIMATE_BUDGET: usize = 4096;")
    walk = body(host, """
        fn estimate(&self, node: &Node<'_>, universe: usize, budget: usize,
            resident_universe: bool,) -> Result<Option<usize>>
    """)
    # Check the wrappers, lookup and range arm. Other node and leaf
    # estimates have their own arithmetic and are outside this projection.
    exactly(walk[:at(walk, "Node::All =>")], "Ok(match node {")
    start = at(walk, "Node::Leaf { path, test } =>")
    stop = at(walk, "Test::Eq(value) | Test::Contains(value)")
    exactly(walk[start:stop], """
        Node::Leaf { path, test } => {
            let Some(index) = self.fields.get(*path) else { return Ok(None); };
            let kind = Some(index.kind);
            let ids = |value: &Value| -> Result<usize> {
                Ok(index.entries.get(&scalar(Some(value), kind)?).map_or(0, Posting::len))
            };
            Some(match test {
    """)
    exactly(walk[at(walk, "Test::Range { lower, upper } =>"):], """
                Test::Range { lower, upper } => {
                    let range = index_range(*lower, *upper, kind)?;
                    if empty_range(&range) { return Ok(Some(0)); }
                    let policy = sparse::estimate::Policy::current();
                    let limit = policy.limit(budget);
                    #[cfg(all(test, feature = "makoto-counts"))]
                    let mut reached = 1;
                    let mut total = 0usize;
                    for (visited, (_, ids)) in index.entries.range(range).enumerate() {
                        #[cfg(all(test, feature = "makoto-counts"))]
                        { reached = 7; }
                        total = policy.add(total, ids.len());
                        if policy.stop(total, visited, limit) {
                            #[cfg(all(test, feature = "makoto-counts"))]
                            sparse::estimate::observe(15);
                            return Ok(Some(policy.broad(universe, total)));
                        }
                    }
                    #[cfg(all(test, feature = "makoto-counts"))]
                    sparse::estimate::observe(reached);
                    total
                }
            })
        }
    })
    """)


def generate():
    check_decisions()
    check_binding()
    check_walk()
    return """-- Checked against the range arm of Structured::estimate, the sparse
-- and posting Makoto operations, their generated bindings and the four selectors.
import Kasumi.GroupRangeSource

namespace Kasumi.GroupEstimate.Source
open GroupCutoff.Source (maxWord)

def limit (budget : Nat) : Nat := if budget < 4096 then budget else 4096
def add := GroupRange.Source.rows
def stop (total visited cap : Nat) : UInt8 :=
  if total > cap ∨ visited ≥ cap then 1 else 0
def broad (u total : Nat) : Nat := if u > total then u else total

def inlineLimit (budget : UInt64) : Nat := if budget < 4096 then budget.toNat else 4096
def inlineAdd := GroupHistogram.Source.inlineMerge
def inlineStop (total visited cap : UInt64) : UInt8 :=
  if total > cap ∨ visited ≥ cap then 1 else 0
def inlineBroad (u total : UInt64) : Nat := if u > total then u.toNat else total.toNat

-- Posting lengths are machine words. Intermediate totals are represented
-- by naturals so the exact sum remains available when addition saturates.
structure Policy where
  limit : Nat → Nat
  add : Nat → UInt64 → Nat
  stop : Nat → Nat → Nat → Bool
  broad : Nat → Nat → Nat

def makoto : Policy where
  limit := limit
  add n k := add n k.toNat
  stop n i cap := stop n i cap == 1
  broad := broad

def rust : Policy where
  limit n := min n 4096
  add n k := min maxWord (n + k.toNat)
  stop n i cap := n > cap || i ≥ cap
  broad := max

def choose (l a s b : Bool) : Policy where
  limit := if l then rust.limit else makoto.limit
  add := if a then rust.add else makoto.add
  stop := if s then rust.stop else makoto.stop
  broad := if b then rust.broad else makoto.broad

structure Result where
  visited : Nat
  stopped : Bool
  size : Nat

def walk (d : Policy) (u cap i n : Nat) : List UInt64 → Result
  | [] => ⟨i, false, n⟩
  | k :: ks =>
    let total := d.add n k
    if d.stop total i cap then ⟨i + 1, true, d.broad u total⟩
    else walk d u cap (i + 1) total ks

-- The input is the outcome of index_range and the empty_range check.
-- Distinguish an empty interval from a valid interval with no postings.
inductive Range where
  | invalid
  | empty
  | entries (lengths : List UInt64)

def estimate (d : Policy) (u budget : Nat) : Range → Option Result
  | .invalid => none
  | .empty => some ⟨0, false, 0⟩
  | .entries lengths => some (walk d u (d.limit budget) 0 0 lengths)

end Kasumi.GroupEstimate.Source
"""


if __name__ == "__main__":
    write_or_check("GroupEstimateSource", generate())
