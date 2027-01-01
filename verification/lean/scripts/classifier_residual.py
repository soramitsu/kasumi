#!/usr/bin/env python3
"""Check the residual coverage gate and current-position hit selection."""

from group_intake import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_exports():
    src = read(QUERY + "makoto/residual/src/residual.mkt")
    exactly(body(src, "pub fn limit(size: u64, total: u64, values: u64) -> u64"), """
        if size == 0 || total != size || values == 0 { return values; }
        values - 1
    """)
    exactly(body(src, "pub fn prefer(present: u8, index: u64, fallback: u64) -> u64"), """
        if present == 0 { return fallback; }
        index
    """)
    inline = read(QUERY + "makoto/residual/inline.rs")
    exactly(body(inline, """pub fn reduced_makoto_6kasumi_8residual_limit(
        v0: u64, v1: u64, v2: u64) -> Option<u64>"""), """
        (v0 != 0 && v1 == v0 && v2 != 0).then_some(v2.wrapping_sub(1))
    """)
    exactly(body(inline, """pub fn makoto_6kasumi_8residual_limit(
        v0: u64, v1: u64, v2: u64) -> u64"""), """
        let mut v3: bool; let mut v4: bool; let mut v5: bool;
        let mut v6: bool; let mut v7: bool; let mut v8: u64;
        v3 = v0 == 0u64;
        if v3 { v4 = true; } else { v5 = v1 != v0; v4 = v5; }
        if v4 { v6 = true; } else { v7 = v2 == 0u64; v6 = v7; }
        if v6 { return v2; }
        v8 = (v2).wrapping_sub(1u64);
        return v8;
    """)
    exactly(body(inline, """pub fn makoto_6kasumi_8residual_prefer(
        v0: u8, v1: u64, v2: u64) -> u64"""), """
        let mut v3: bool;
        v3 = v0 == 0u8;
        if v3 { return v2; }
        return v1;
    """)
    exactly(body(inline, """pub fn optional_makoto_6kasumi_8residual_prefer(
        index: Option<u64>, fallback: Option<u64>) -> Option<u64>"""), "index.or(fallback)")


def check_binding():
    histogram = read(QUERY + "src/group_counts/histogram.rs")
    exactly(body(histogram, "fn checked_add(total: usize, count: usize) -> Option<usize>"), """
        inline::checked_makoto_6kasumi_9histogram_merge(total as u64, count as u64)
            .map(|sum| sum as usize)
    """)
    bridge = read(QUERY + "src/group_counts/classify/residual.rs")
    at(bridge, "use super::histogram;")
    exactly(body(bridge, "mod inline"), 'include!("../../../makoto/residual/inline.rs");')
    exactly(body(bridge, "fn rust_reference() -> bool"), """
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{CountResidual, Counts};
            Counts.use_rust() | CountResidual.use_rust()
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        { !cfg!(feature = "makoto-counts") }
    """)
    exactly(body(bridge, """fn last(
        resident: Option<usize>, lengths: impl ExactSizeIterator<Item = usize>,
    ) -> Option<usize>"""), """
        if rust_reference() { last_with::<true>(resident, lengths) }
        else { last_with::<false>(resident, lengths) }
    """)
    exactly(body(bridge, """fn last_with<const RUST: bool>(
        resident: Option<usize>, mut lengths: impl ExactSizeIterator<Item = usize>,
    ) -> Option<usize>"""), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            let size = resident.filter(|&size| size != 0)?;
            let values = lengths.len();
            let total = lengths.try_fold(0, histogram::checked_add)?;
            return inline::reduced_makoto_6kasumi_8residual_limit(
                size as u64, total as u64, values as u64,
            ).map(|index| index as usize);
        }
        let values = lengths.len();
        resident.filter(|&size| size != 0 && lengths.try_fold(0usize, usize::checked_add) == Some(size))
            .map(|_| values - 1)
    """)
    at(bridge, 'pub(super) struct Selection(#[cfg(feature = "makoto-counts")] bool);')
    exactly(body(bridge, "impl Selection"), """
        #[inline]
        pub(super) fn new() -> Self { Self(#[cfg(feature = "makoto-counts")] rust_reference(),) }
        #[inline]
        pub(super) fn probes(self, residual: Option<usize>, values: usize) -> usize {
            #[cfg(feature = "makoto-counts")]
            if !self.0 { return self.resolve(residual, Some(values)).unwrap(); }
            residual.unwrap_or(values)
        }
        #[inline]
        pub(super) fn resolve(self, explicit: Option<usize>, residual: Option<usize>) -> Option<usize> {
            #[cfg(feature = "makoto-counts")]
            if !self.0 {
                return inline::optional_makoto_6kasumi_8residual_prefer(
                    explicit.map(|i| i as u64), residual.map(|i| i as u64),
                ).map(|i| i as usize);
            }
            explicit.or(residual)
        }
    """)


def generate():
    check_exports()
    check_binding()
    return """-- Checked against the coverage test and current-order probes in the classifier.
import Kasumi.ClassifierBins
namespace Kasumi.ClassifierResidual.Source
open GroupHistogram.Source

def checked (acc : Nat) : List Nat → Option Nat
  | [] => some acc
  | n :: ns =>
    match checkedMerge acc n with
    | some sum => checked sum ns
    | none => none

def limit (size total values : Nat) : Nat :=
  if size = 0 ∨ total ≠ size ∨ values = 0 then values else values - 1

def prefer (present : UInt8) (index fallback : Nat) : Nat :=
  if present = 0 then fallback else index

def inlineLimit (size total values : UInt64) : UInt64 :=
  if size == 0 || total != size || values == 0 then values else values - 1

def inlineReduced (size total values : UInt64) : Option UInt64 :=
  if size != 0 && total == size && values != 0 then some (values - 1) else none

def inlinePrefer (present : UInt8) (index fallback : UInt64) : UInt64 :=
  if present == 0 then fallback else index

def optional (index fallback : Option Nat) : Option Nat := index.or fallback

-- The decoded result of inlineReduced, proved against the scalar limit.
def reduced (s t v : Nat) : Option Nat :=
  if s ≠ 0 ∧ t = s ∧ v ≠ 0 then some (v - 1) else none

def last (resident : Option Nat) (ns : List Nat) : Option Nat :=
  match resident with
  | none | some 0 => none
  | some size =>
    let values := ns.length
    match checked 0 ns with
    | none => none
    | some total => reduced size total values

def enabled (resident : Option Nat) (ns : List Nat) : Bool := (last resident ns).isSome

def probes (residual : Option Nat) (values : Nat) : Nat :=
  (optional residual (some values)).getD values

def resolve (hit residual : Option Nat) : Option Nat :=
  optional hit residual

end Kasumi.ClassifierResidual.Source
"""


if __name__ == "__main__":
    write_or_check("ClassifierResidualSource", generate())
