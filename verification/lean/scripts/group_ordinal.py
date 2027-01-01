#!/usr/bin/env python3
"""Bind the ordinal scan, byte buffer and strict partition cutoff in collect_mixed."""

from group_intake import QUERY
from mutation import Fragment, exactly
from publication import at, sequence
from rust_source import body, read, write_or_check


def check_capacity(runs):
    # Only the leading guard matters. The rest of the cost decision
    # may accept or reject any field that passes it.
    src = read(QUERY + "makoto/cost/src/cost.mkt")
    Fragment(body(src, "pub fn bins(distinct: u64, remaining: u64, strings: u8, ranked: u8) -> u8")).take("""
        if distinct > 64 { return 0; }
    """)
    inline = read(QUERY + "makoto/cost/inline.rs")
    Fragment(body(inline, "pub fn makoto_6kasumi_4cost_bins(v0: u64, v1: u64, v2: u8, v3: u8) -> u8")).take("""
        let mut v4: bool; let mut v5: bool; let mut v6: u64;
        let mut v7: u64; let mut v8: u64; let mut v9: bool;
        let mut v10: u64; let mut v11: u64; let mut v12: bool;
        let mut v13: bool; let mut v14: bool; let mut v15: u8;
        v4 = v0 > 64u64;
        if v4 { return 0u8; }
    """)
    bridge = read(QUERY + "src/group_counts/makoto.rs")
    exactly(body(bridge, "fn bins(distinct: usize, remaining: usize, strings: bool, ranked: bool) -> bool"), """
        inline::makoto_6kasumi_4cost_bins(
            distinct as u64, remaining as u64, strings.into(), ranked.into(),
        ) == 1
    """)
    exactly(body(runs, "fn worthwhile(field: &FieldIndex, remaining: usize, ranked: bool) -> bool"), """
        super::bins(
            field.entries.len(), remaining, field.kind == ScalarType::String, ranked,
        )
    """)
    exactly(body(runs, "fn rust_bins(distinct: usize, remaining: usize, strings: bool, ranked: bool) -> bool"), """
        let threshold = if ranked { distinct.div_ceil(2) } else { distinct };
        strings && distinct <= MAX_STRINGS && remaining >= threshold.max(8)
    """)


def check_exports():
    src = read(QUERY + "makoto/ordinal/src/ordinal.mkt")
    exactly(body(src, "pub fn nonempty(count: u64) -> u8"),
            "if count > 0 { 1 } else { 0 }")
    exactly(body(src, "pub fn advance(used: u64) -> u64"),
            "if used >= 64 { return used; } used + 1")
    exactly(body(src, "pub fn partition(limit: u64, used: u64) -> u8"),
            "if limit < used { 1 } else { 0 }")

    inline = read(QUERY + "makoto/ordinal/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7ordinal_nonempty(v0: u64) -> bool"),
            "v0 > 0u64")
    exactly(body(inline, "pub mod slot_makoto_6kasumi_7ordinal_advance"), """
        #[derive(Clone, Copy)]
        #[repr(transparent)]
        pub struct Slot(u64);
        impl Slot {
            #[inline(always)]
            pub fn new(index: u64) -> Option<Self> {
                (index < 64u64).then_some(Self(index))
            }
            #[inline(always)]
            pub fn index(self) -> u64 { self.0 }
            #[inline(always)]
            pub fn advance(self) -> u64 { self.0 + 1 }
        }
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_7ordinal_advance(v0: u64) -> u64"), """
        let mut v1: bool; let mut v2: u64;
        v1 = v0 >= 64u64;
        if v1 { return v0; }
        v2 = (v0).wrapping_add(1u64);
        return v2;
    """)
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7ordinal_partition(v0: u64, v1: u64) -> bool"),
            "v0 < v1")


def check_binding():
    host = read(QUERY + "src/group_counts/runs/ordinal.rs")
    exactly(body(host, "mod inline"), """
        const _: () = assert!(super::MAX_STRINGS == 64);
        include!("../../../makoto/ordinal/inline.rs");
    """)
    exactly(body(host, "fn nonempty(count: u64, _rust: bool) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !_rust {
            return inline::predicate_makoto_6kasumi_7ordinal_nonempty(count);
        }
        count > 0
    """)
    exactly(body(host, "fn advance(used: usize, _rust: bool) -> usize"), """
        #[cfg(feature = "makoto-counts")]
        if !_rust {
            use inline::slot_makoto_6kasumi_7ordinal_advance::Slot;
            return Slot::new(used as u64).expect("ordinal slot was just filled").advance() as usize;
        }
        used + 1
    """)
    exactly(body(host, "fn partition(limit: usize, used: usize, _rust: bool) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !_rust {
            return inline::predicate_makoto_6kasumi_7ordinal_partition(limit as u64, used as u64);
        }
        limit < used
    """)
    exactly(body(host, "fn collect(counts: &[u64], out: &mut [u8; MAX_STRINGS], rust: bool) -> usize"), """
        debug_assert!(counts.len() <= MAX_STRINGS);
        let mut used = 0;
        for (i, &count) in counts.iter().enumerate() {
            if nonempty(count, rust) {
                out[used] = i as u8;
                used = advance(used, rust);
            }
        }
        used
    """)
    exactly(body(host, """pub(super) fn winners<'a>(
        counts: &[u64], rank: CountRank, out: &'a mut [u8; MAX_STRINGS],
    ) -> &'a [u8]"""), """
        #[cfg(all(test, feature = "makoto-counts"))]
        let (rust_collect, rust_partition) = {
            use crate::paired_bench::{CountOrdinal, CountPartition, Counts, reference};
            let component = reference();
            (
                matches!(component, Some(Counts | CountOrdinal)),
                matches!(component, Some(Counts | CountPartition)),
            )
        };
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let (rust_collect, rust_partition) = (
            !cfg!(feature = "makoto-counts"), !cfg!(feature = "makoto-counts"),
        );
        let used = collect(counts, out, rust_collect);
        let ordinals = &mut out[..used];
        let split = partition(rank.limit, used, rust_partition);
        #[cfg(all(test, feature = "makoto-counts"))]
        super::super::makoto::ordered_pages::observed_ordinals(used, split);
        if split {
            let (winners, _, _) = ordinals.select_nth_unstable_by_key(rank.limit, |&i| {
                super::super::priority(
                    counts[usize::from(i)], i, rank.descending, rank.reverse_ties,
                )
            });
            winners
        } else { ordinals }
    """)


def generate():
    check_exports()
    check_binding()
    # group_totals checks the complete clearing and final admission loops.
    runs = read(QUERY + "src/group_counts/runs.rs")
    at(runs, "const MAX_STRINGS: usize = 64;")
    check_capacity(runs)
    sequence(body(runs, "fn collect_mixed<"),
             "let count = std::mem::take(&mut bins.counts[i]);", """
        if let Some(rank) = rank {
            let mut ordinals = [0u8; MAX_STRINGS];
            for &i in ordinal::winners(&bins.counts[..bins.len], rank, &mut ordinals) {
    """)
    return """-- Checked against the mixed string ordinal scan and selection cutoff.
import Kasumi.GroupTotals

namespace Kasumi.GroupOrdinal.Source
open GroupTotals.Source (Bins Slot)

-- Only the initial rejection in cost::bins is needed. The remaining
-- decision on the number of candidates stays opaque.
def admitted (distinct : UInt64) (rest : Bool) : Bool :=
  if distinct > 64 then false else rest

def nonempty (count : Nat) : UInt8 := if count > 0 then 1 else 0
def advance (used : Nat) : Nat := if used ≥ 64 then used else used + 1
def partition (limit used : Nat) : UInt8 := if limit < used then 1 else 0

def inlineNonempty (count : UInt64) : Bool := count > 0
def inlineAdvance (used : UInt64) : UInt64 := if used ≥ 64 then used else used + 1
def inlinePartition (limit used : UInt64) : Bool := limit < used

-- After writing at index, the generated slot supplies the next length.
def inlineSlot (index : UInt64) : Option Nat :=
  if index < 64 then some (index + 1).toNat else none

-- Each grouped key that resolves to a bin takes its count before ranking.
def clear (bins : Bins) : List Slot → Bins
  | [] => bins
  | i :: keys => clear (fun j => if i = j then 0 else bins j) keys

def countAt (bins : Bins) (i : Nat) : Nat :=
  if h : i < 66 then bins ⟨i, h⟩ else 0

-- Scan the first n counts, retaining the written prefix of the byte
-- buffer and its length. None denotes a failed slot construction.
def gather (bins : Bins) : Nat → Option (Nat × List Nat)
  | 0 => some (0, [])
  | i + 1 => do
    let (used, bytes) ← gather bins i
    if nonempty (countAt bins i) != 0 then
      let written := bytes.take used ++ [(UInt8.ofNat i).toNat]
      let next ← inlineSlot (UInt64.ofNat used)
      return (next, written)
    else return (used, bytes)

-- select models the host's in-place selection as a returned list.
def page (select : Nat → List Nat → List Nat) (limit : Nat) (ids : List Nat) : List Nat :=
  if partition limit ids.length != 0 then (select limit ids).take limit else ids

end Kasumi.GroupOrdinal.Source
"""


if __name__ == "__main__":
    write_or_check("GroupOrdinalSource", generate())
