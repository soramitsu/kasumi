#!/usr/bin/env python3
"""Check classify_in after posting selection through the final eight-bin copy."""

from group_intake import QUERY, check_calls, check_selector
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_fallback():
    # Continue from the intake check to rule out any intervening writes.
    at(read(QUERY + "src/joint_counts.rs"), "pub(crate) const MAX_ROWS: usize = 64;")
    cursor = check_calls()
    cursor.expect("""
        let cutoff = cutoff::budget(
            document_cost(matched, universe), ordered_upper(values, matched, universe),
            distinct, values,
        );
        if !classify_within(values, matched, universe, cutoff, || {
            selected.iter().flatten().all(|posting| match posting {
                Posting::Many(ids) => classify::likely_packed_ids(ids, &structured.ids),
                Posting::One(_) => false,
            })
        }) { return Ok(None); }
        let bins = memory.scope(|memory| {
            memory.reserve(workspace::imbl_iterator_bytes()?)?;
            if let [Some(Posting::Many(left)), Some(Posting::Many(right))] = selected
                && let Some(bins) =
                    classify::pair_counts(field, left, right, universe, cancellation, memory)?
            {
                return Ok((bins, 0));
            }
            let mut bins = [0; classify::MAX_VALUES];
            for posting in selected.iter().flatten() {
                cancellation.check()?;
                match posting {
                    Posting::Many(ids) => {
                        let partial = classify::counts(field, ids, Some(universe), cancellation, memory)?;
                        histogram::merge(&mut bins, partial);
                    }
                    Posting::One(id) => {
                        if let Some(i) = field.entries.values().position(|group| group.contains(id)) {
                            histogram::singleton(&mut bins[i]);
                        }
                    }
                }
            }
            Ok((bins, 0))
        })?;
        let mut output = [0; crate::joint_counts::MAX_ROWS];
        output[..bins.len()].copy_from_slice(&bins);
        Ok(Some(KnownCounts { field, matched, bins: output, }))
    """)
    cursor.done()


def check_decisions():
    src = read(QUERY + "makoto/histogram/src/histogram.mkt")
    exactly(body(src, "pub fn merge(total: u64, count: u64) -> u64"), """
        if total > u64::MAX - count { return u64::MAX; }
        total + count
    """)
    exactly(body(src, "pub fn increment(total: u64) -> u64"), "merge(total, 1)")
    inline = read(QUERY + "makoto/histogram/inline.rs")
    exactly(body(inline, """pub fn checked_makoto_6kasumi_9histogram_merge(
        v0: u64, v1: u64) -> Option<u64>"""), "v0.checked_add(v1)")
    exactly(body(inline, """pub fn checked_makoto_6kasumi_9histogram_increment(
        v0: u64) -> Option<u64>"""), "v0.checked_add(1u64)")
    exactly(body(inline, """pub fn overflowing_makoto_6kasumi_9histogram_merge(
        v0: u64, v1: u64) -> (u64, bool)"""), "v0.overflowing_add(v1)")
    exactly(body(inline, """pub fn overflowing_makoto_6kasumi_9histogram_increment(
        v0: u64) -> (u64, bool)"""), "v0.overflowing_add(1u64)")
    exactly(body(inline, "pub fn makoto_6kasumi_9histogram_merge(v0: u64, v1: u64) -> u64"),
            "v0.saturating_add(v1)")
    exactly(body(inline, "pub fn makoto_6kasumi_9histogram_increment(v0: u64) -> u64"), """
        #[inline(always)]
        #[allow(unused_mut, unused_variables, unused_assignments)]
        #[allow(clippy::needless_return, clippy::too_many_arguments)]
        fn helper6(v0: u64, v1: u64) -> u64 { v0.saturating_add(v1) }
        let mut v1: u64;
        let arg0 = v0;
        let arg1 = 1u64;
        v1 = helper6(arg0, arg1);
        return v1;
    """)


def check_binding():
    bridge = read(QUERY + "src/group_counts/histogram.rs")
    at(bridge, "use super::classify::MAX_VALUES;")
    check_selector(bridge, "CountHistogram")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/histogram/inline.rs");')
    exactly(body(bridge, "fn add<const RUST: bool>(total: usize, count: usize) -> usize"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            let (sum, overflow) =
                inline::overflowing_makoto_6kasumi_9histogram_merge(total as u64, count as u64);
            debug_assert!(!overflow);
            return sum as usize;
        }
        total + count
    """)
    exactly(body(bridge, "fn increment<const RUST: bool>(total: usize) -> usize"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return increment_u64::<false>(total as u64) as usize;
        }
        total + 1
    """)
    exactly(body(bridge, "fn increment_u64<const RUST: bool>(total: u64) -> u64"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            let (sum, overflow) = inline::overflowing_makoto_6kasumi_9histogram_increment(total);
            debug_assert!(!overflow);
            return sum;
        }
        total + 1
    """)
    for fn, ty, selector, op in (
        ("shared_step", "usize", "CountShared", "increment"),
        ("tail_step", "u64", "CountTail", "increment_u64"),
    ):
        exactly(body(bridge, f"fn {fn}() -> impl Fn({ty}) -> {ty}"), f"""
            #[cfg(all(test, feature = "makoto-counts"))]
            let rust = {{
                use crate::paired_bench::{{{selector}, Counts}};
                matches!(crate::paired_bench::reference(), Some(Counts | {selector}))
            }};
            #[cfg(not(all(test, feature = "makoto-counts")))]
            let rust = !cfg!(feature = "makoto-counts");
            move |count| {{
                if rust {{ {op}::<true>(count) }} else {{ {op}::<false>(count) }}
            }}
        """)
    exactly(body(bridge, """fn merge_bins<const RUST: bool>(
        bins: &mut [usize; MAX_VALUES], partial: [usize; MAX_VALUES])"""), """
        for (bin, count) in bins.iter_mut().zip(partial) {
            *bin = add::<RUST>(*bin, count);
        }
    """)
    exactly(body(bridge, "fn merge(bins: &mut [usize; MAX_VALUES], partial: [usize; MAX_VALUES])"), """
        if rust_reference() { merge_bins::<true>(bins, partial); }
        else { merge_bins::<false>(bins, partial); }
    """)
    exactly(body(bridge, "fn singleton(bin: &mut usize)"), """
        *bin = if rust_reference() { increment::<true>(*bin) } else { increment::<false>(*bin) };
    """)
    exactly(body(bridge, "fn prefix(bin: &mut usize, run: usize)"), """
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{CountPrefix, Counts};
            if Counts.use_rust() || CountPrefix.use_rust() {
                *bin = add::<true>(*bin, run);
                return;
            }
        }
        *bin = add::<{ !cfg!(feature = "makoto-counts") }>(*bin, run);
    """)
    exactly(body(bridge, "fn hits() -> impl Fn(&mut usize)"), """
        #[cfg(all(test, feature = "makoto-counts"))]
        let rust = {
            use crate::paired_bench::{CountRemaining, Counts};
            Counts.use_rust() || CountRemaining.use_rust()
        };
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let rust = !cfg!(feature = "makoto-counts");
        move |bin| {
            *bin = if rust { increment::<true>(*bin) } else { increment::<false>(*bin) };
        }
    """)


def generate():
    check_decisions()
    check_binding()
    check_fallback()
    return """-- Checked against the classify_in shortcut, fallback and histogram operations.
import Kasumi.GroupIntake
namespace Kasumi.GroupHistogram.Source
open GroupCutoff.Source

abbrev Slot := Fin 8
abbrev Bins := Slot → Nat

def merge (total part : Nat) : Nat := plus total part
def increment (total : Nat) : Nat := merge total 1

def inlineMerge (total part : UInt64) : Nat := min maxWord (total.toNat + part.toNat)
def inlineIncrement (total : UInt64) : Nat := inlineMerge total 1

-- An exact sum at the word limit is distinct from overflow.
def checkedMerge (total part : Nat) : Option Nat :=
  if total + part ≤ maxWord then some (total + part) else none
def checkedIncrement (total : Nat) : Option Nat := checkedMerge total 1

-- Overflowing addition on the unsigned 64-bit target. The host checks
-- the flag in debug builds and takes the low word in both profiles.
def overflowing (total part : Nat) : Nat × Bool :=
  ((total + part) % (2^64), decide (maxWord < total + part))
def fastMerge (total part : Nat) : Nat := (overflowing total part).1
def fastIncrement (total : Nat) : Nat := fastMerge total 1

-- The lookup result for a singleton is the first matching dictionary slot.
-- An ID with no group leaves the array unchanged.
inductive Posting where
  | many (length : Nat) (counts : Except Nat Bins)
  | one (slot : Option Slot)

def length : Posting → Nat
  | .many n _ => n
  | .one _ => 1

def contribution : Posting → Bins
  | .many _ (.ok counts) => counts
  | .many _ (.error _) | .one none => fun _ => 0
  | .one (some hit) => fun i => if i = hit then 1 else 0

def add (bins : Bins) : Posting → Bins
  | .many _ (.ok counts) => fun i => fastMerge (bins i) (counts i)
  | .many _ (.error _) | .one none => bins
  | .one (some hit) => fun i => if i = hit then fastIncrement (bins i) else bins i

-- Each selected posting is visited once. The cancellation check and any
-- error in the many-ID classifier are supplied by the host.
structure Visit where
  cancel : Option Nat
  posting : Posting

def fallback (bins : Bins) : List Visit → Except Nat Bins
  | [] => .ok bins
  | v :: tail =>
    match v.cancel with
    | some err => .error err
    | none =>
      match v.posting with
      | .many _ (.error err) => .error err
      | p => fallback (add bins p) tail

-- Only a pair of many-ID postings invokes pair_counts. A successful
-- shortcut returns immediately and a decline uses the ordinary loop.
def pairable : List Visit → Bool
  | [⟨_, .many _ _⟩, ⟨_, .many _ _⟩] => true
  | _ => false

def classify (xs : List Visit) (pair : Except Nat (Option Bins)) : Except Nat Bins :=
  if pairable xs then
    match pair with
    | .error err => .error err
    | .ok (some bins) => .ok bins
    | .ok none => fallback (fun _ => 0) xs
  else fallback (fun _ => 0) xs

def output (bins : Bins) (i : Fin 64) : Nat :=
  if h : i.val < 8 then bins ⟨i.val, h⟩ else 0

end Kasumi.GroupHistogram.Source
"""


if __name__ == "__main__":
    write_or_check("GroupHistogramSource", generate())
