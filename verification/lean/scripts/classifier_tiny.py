#!/usr/bin/env python3
"""Check the tiny lookup strategy, per-key admission and fixed-width guard."""

from group_intake import QUERY
from mutation import exactly
from rust_source import body, read, write_or_check


def check_lookup():
    # The width used as N by FixedTiny comes from the first surviving ID.
    # Different interior keys and tree owners have no such width guarantee.
    src = read(QUERY + "makoto/cost/src/cost.mkt")
    exactly(body(src, "pub fn lookup(first: u64, lo: u64, hi: u64, total: u64) -> u8"), """
        if first <= 7 {
            if first >= 4 && lo == first && hi == first { return 1; }
            return 0;
        }
        if total >= 64 { 2 } else { 3 }
    """)
    inline = read(QUERY + "makoto/cost/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_4cost_lookup(v0: u64, v1: u64, v2: u64, v3: u64) -> u8"), """
        let mut v4: bool; let mut v5: bool; let mut v6: bool; let mut v7: bool;
        let mut v8: bool; let mut v9: bool; let mut v10: bool; let mut v11: u8;
        v4 = v0 <= 7u64;
        if v4 {
            v5 = v0 >= 4u64;
            if v5 { v7 = v1 == v0; v6 = v7; } else { v6 = false; }
            if v6 { v9 = v2 == v0; v8 = v9; } else { v8 = false; }
            if v8 { return 1u8; }
            return 0u8;
        }
        v10 = v3 >= 64u64;
        if v10 { v11 = 2u8; } else { v11 = 3u8; }
        return v11;
    """)
    host = read(QUERY + "src/group_counts/makoto.rs")
    exactly(body(host, "mod inline"), 'include!("../../makoto/cost/inline.rs");')
    exactly(body(host, "fn lookup(first: usize, lo: usize, hi: usize, total: usize) -> Lookup"), """
        decode_lookup(inline::makoto_6kasumi_4cost_lookup(
            first as u64, lo as u64, hi as u64, total as u64,
        ))
    """)
    exactly(body(host, "fn decode_lookup(code: u8) -> Lookup"), """
        match code {
            0 => Lookup::Tiny, 1 => Lookup::FixedTiny, 2 => Lookup::Inspect, 3 => Lookup::Short,
            _ => unreachable!("invalid dictionary lookup"),
        }
    """)
    classifier = read(QUERY + "src/group_counts/classify.rs")
    exactly(body(classifier, "fn rust_lookup(first: usize, lo: usize, hi: usize, total: usize) -> Lookup"), """
        match first {
            4..=7 if lo == first && hi == first => Lookup::FixedTiny,
            0..=7 => Lookup::Tiny,
            8.. if total >= 64 => Lookup::Inspect,
            _ => Lookup::Short,
        }
    """)


def generate():
    check_lookup()
    src = read(QUERY + "makoto/tiny/src/tiny.mkt")
    exactly(body(src, "pub fn admit(width: u64) -> u8"), "if width <= 7 { 1 } else { 0 }")
    exactly(body(src, "pub fn fixed(width: u64, owner: u64, expected: u64) -> u8"),
            "if width == expected && owner == expected { 1 } else { 0 }")

    inline = read(QUERY + "makoto/tiny/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_4tiny_admit(v0: u64) -> bool"), "v0 <= 7u64")
    exactly(body(inline, "pub fn makoto_6kasumi_4tiny_admit(v0: u64) -> u8"), """
        let mut v1: bool; let mut v2: u8;
        v1 = v0 <= 7u64;
        if v1 { v2 = 1u8; } else { v2 = 0u8; }
        return v2;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_4tiny_fixed(v0: u64, v1: u64, v2: u64) -> u8"), """
        let mut v3: bool; let mut v4: bool; let mut v5: bool; let mut v6: u8;
        v3 = v0 == v2;
        if v3 { v5 = v1 == v2; v4 = v5; } else { v4 = false; }
        if v4 { v6 = 1u8; } else { v6 = 0u8; }
        return v6;
    """)

    host = read(QUERY + "src/group_counts/classify/tiny.rs")
    exactly(body(host, "mod inline"), 'include!("../../../makoto/tiny/inline.rs");')
    exactly(body(host, "fn admit<const RUST: bool>(width: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST { return inline::predicate_makoto_6kasumi_4tiny_admit(width as u64); }
        width <= 7
    """)
    exactly(body(host, "fn fixed<const RUST: bool>(width: usize, owner: usize, expected: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::makoto_6kasumi_4tiny_fixed(width as u64, owner as u64, expected as u64) == 1;
        }
        width == expected && owner == expected
    """)

    # classifier_bins checks the fixed arms and tail dispatch. classifier_words
    # checks both constructors, each comparison, and the byte loads.
    return """-- Checked against the classifier lookup, per-key guards and tiny comparators.
import Kasumi.ClassifierEligibility

namespace Kasumi.ClassifierTiny.Source
open ClassifierWords

def lookup (head lo hi total : Nat) : UInt8 :=
  if head ≤ 7 then
    if 4 ≤ head ∧ lo = head ∧ hi = head then 1 else 0
  else if 64 ≤ total then 2 else 3

def inlineLookup (head lo hi total : UInt64) : UInt8 :=
  if head ≤ 7 then
    if head ≥ 4 && lo == head && hi == head then 1 else 0
  else if total ≥ 64 then 2 else 3

def rustLookup (head lo hi total : Nat) : UInt8 :=
  if 4 ≤ head ∧ head ≤ 7 ∧ lo = head ∧ hi = head then 1
  else if head ≤ 7 then 0 else if 64 ≤ total then 2 else 3

def admit (width : Nat) : UInt8 := if width ≤ 7 then 1 else 0
def fixed (width owner expected : Nat) : UInt8 :=
  if width = expected ∧ owner = expected then 1 else 0

def inlineAdmit (width : UInt64) : Bool := width ≤ 7
def inlineFixed (width owner expected : UInt64) : UInt8 :=
  if width == expected && owner == expected then 1 else 0

-- Only admitted keys reach the tiny encoding. The narrow loads are
-- zero-extended. Larger keys join their first and last four bytes.
def pack (x : Bytes) : BitVec 64 :=
  if x.length < 4 then load 8 x else joined x

def ordinary (x y : Bytes) : Nat :=
  if ClassifierEligibility.Source.exactTag x.length y.length = 1 then
    tag (ClassifierWords.Source.nativeWord (pack x) (pack y))
  else tag (compare x y)

def specialized (x y : Bytes) (n : Nat) : Nat :=
  if fixed x.length y.length n = 1 then
    tag (ClassifierWords.Source.nativeWord (pack x) (joined y))
  else ordinary x y

-- None denotes the non-tiny strategies. An unencodable candidate
-- on either tiny strategy takes the ordinary string lookup.
def dispatch (head lo hi total : Nat) (x y : Bytes) : Option Nat :=
  let mode := lookup head lo hi total
  if mode ≤ 1 then
    some (if admit x.length = 1 then
            if mode = 1 then specialized x y head else ordinary x y
          else tag (compare x y))
  else none

end Kasumi.ClassifierTiny.Source
"""


if __name__ == "__main__":
    write_or_check("ClassifierTinySource", generate())
