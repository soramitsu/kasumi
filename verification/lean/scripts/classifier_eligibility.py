#!/usr/bin/env python3
"""Check per-key width decisions and the guarded optional word load."""

from group_intake import QUERY
from mutation import exactly
from rust_source import body, read, write_or_check


def generate():
    src = read(QUERY + "makoto/eligibility/src/eligibility.mkt")
    exactly(body(src, "pub fn exact(width: u64, expected: u64) -> u8"),
            "if width == expected { 1 } else { 0 }")
    exactly(body(src, "pub fn fits(width: u64, offset: u64) -> u8"),
            "if offset <= width && width - offset >= 8 { 1 } else { 0 }")

    inline = read(QUERY + "makoto/eligibility/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_11eligibility_exact(v0: u64, v1: u64) -> bool"),
            "v0 == v1")
    exactly(body(inline, "pub fn makoto_6kasumi_11eligibility_exact(v0: u64, v1: u64) -> u8"), """
        let mut v2: bool; let mut v3: u8;
        v2 = v0 == v1;
        if v2 { v3 = 1u8; } else { v3 = 0u8; }
        return v3;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_11eligibility_fits(v0: u64, v1: u64) -> u8"), """
        let mut v2: bool; let mut v3: bool; let mut v4: u64; let mut v5: bool; let mut v6: u8;
        v2 = v1 <= v0;
        if v2 {
            v4 = (v0).wrapping_sub(v1);
            v5 = v4 >= 8u64;
            v3 = v5;
        } else { v3 = false; }
        if v3 { v6 = 1u8; } else { v6 = 0u8; }
        return v6;
    """)

    host = read(QUERY + "src/group_counts/classify/eligibility.rs")
    exactly(body(host, "mod inline"), 'include!("../../../makoto/eligibility/inline.rs");')
    exactly(body(host, "fn exact<const RUST: bool>(width: usize, expected: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_11eligibility_exact(width as u64, expected as u64);
        }
        width == expected
    """)
    exactly(body(host, "fn fits<const RUST: bool>(width: usize, offset: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::makoto_6kasumi_11eligibility_fits(width as u64, offset as u64) == 1;
        }
        width.checked_sub(offset).is_some_and(|left| left >= 8)
    """)
    exactly(body(host, "fn word<const RUST: bool>(bytes: &[u8], offset: usize) -> Option<&[u8; 8]>"), """
        if RUST { return bytes.get(offset..)?.first_chunk(); }
        fits::<RUST>(bytes.len(), offset).then(|| bytes[offset..].first_chunk().unwrap())
    """)

    # classifier_bins checks tail dispatch, classifier_words both key constructors,
    # tree comparisons and the string fallback.
    return """-- Checked against the generated width guards and the classifier's dispatch and key loads.
import Kasumi.ClassifierOffset

namespace Kasumi.ClassifierEligibility.Source
open ClassifierWords

def exactTag (width expected : Nat) : UInt8 := if width = expected then 1 else 0
def fitsTag (width offset : Nat) : UInt8 :=
  if offset ≤ width ∧ width - offset ≥ 8 then 1 else 0

def inlineExact (width expected : UInt64) : Bool := width == expected
def inlineFits (width offset : UInt64) : Bool := offset ≤ width && width - offset ≥ 8

-- The query's first surviving key selects a packing strategy. Every later
-- key must pass the corresponding width check before a word can be used.
def suffixOrder (x y : Bytes) (width : Nat) : Nat :=
  if exactTag x.length width = 1 ∧ exactTag y.length x.length = 1 then
    tag (ClassifierWords.Source.nativeWord (last 8 x) (last 8 y))
  else tag (compare x y)

def prefixOrder (x y : Bytes) (offset : Nat) : Nat :=
  if fitsTag x.length offset = 1 ∧ fitsTag y.length offset = 1 then
    let probe := tag (ClassifierWords.Source.nativeWord (first 8 (x.drop offset)) (first 8 (y.drop offset)))
    if probe = 1 then tag (compare x y) else probe
  else tag (compare x y)

def dispatch (head x y : Bytes) (offset : Nat) : Nat :=
  let width := offset + 8
  if exactTag head.length width = 1 then suffixOrder x y width else prefixOrder x y offset

end Kasumi.ClassifierEligibility.Source
"""


if __name__ == "__main__":
    write_or_check("ClassifierEligibilitySource", generate())
