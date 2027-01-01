#!/usr/bin/env python3
"""Check the shared byte interval and the exact endpoints used to narrow it."""

from group_intake import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_package():
    src = read(QUERY + "makoto/offset/src/offset.mkt")
    exactly(body(src, "pub fn reserve(width: u64) -> u64"), """
        if width < 8 { return u64::MAX; }
        width - 8
    """)
    exactly(body(src, "pub fn required(shared: u64) -> u64"),
            "if shared < 8 { shared } else { 8 }")
    exactly(body(src, "pub fn bound(shared: u64, width: u64) -> u64"),
            "if shared < width { shared } else { width }")
    exactly(body(src, "pub fn enough(shared: u64, required: u64) -> u8"),
            "if shared >= required { 1 } else { 0 }")
    exactly(body(src, "pub fn common(a: &[u8], b: &[u8]) -> usize"), """
        let mut i: usize = 0;
        while i < a.len() && i < b.len()
            invariant i <= a.len() && i <= b.len()
            invariant forall |j in 0..i| a[j] == b[j]
            decreases a.len() - i
        {
            if a[i] != b[i] { return i; }
            i += 1;
        }
        i
    """)


def check_inline():
    inline = read(QUERY + "makoto/offset/inline.rs")
    exactly(body(inline, "pub fn checked_makoto_6kasumi_6offset_reserve(v0: u64) -> Option<u64>"),
            "v0.checked_sub(8u64)")
    exactly(body(inline, "pub fn makoto_6kasumi_6offset_reserve(v0: u64) -> u64"), """
        let mut v1: bool; let mut v2: u64;
        v1 = v0 < 8u64;
        if v1 { return 18446744073709551615u64; }
        v2 = (v0).wrapping_sub(8u64);
        return v2;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_6offset_required(v0: u64) -> u64"), """
        let mut v1: bool; let mut v2: u64;
        v1 = v0 < 8u64;
        if v1 { v2 = v0; } else { v2 = 8u64; }
        return v2;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_6offset_bound(v0: u64, v1: u64) -> u64"),
            "v0.min(v1)")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_6offset_enough(v0: u64, v1: u64) -> bool"),
            "v0 >= v1")
    exactly(body(inline, "pub fn makoto_6kasumi_6offset_enough(v0: u64, v1: u64) -> u8"), """
        let mut v2: bool; let mut v3: u8;
        v2 = v0 >= v1;
        if v2 { v3 = 1u8; } else { v3 = 0u8; }
        return v3;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_6offset_common(v0: &[u8], v1: &[u8]) -> usize"), """
        let n = v0.len().min(v1.len());
        let (a, b) = (&v0[..n], &v1[..n]);
        if n == 0 { return 0; }
        if n >= 17 {
            let diff = u128::from_le_bytes(*a.first_chunk().unwrap()) ^ u128::from_le_bytes(*b.first_chunk().unwrap());
            if diff != 0 { return diff.trailing_zeros() as usize / 8; }
            if n > 48 {
                if a[16..] == b[16..] { return n; }
                #[inline(never)]
                fn mismatch(a: &[u8], b: &[u8]) -> usize {
                    let (a, x) = a.as_chunks::<8>();
                    let (b, y) = b.as_chunks::<8>();
                    for (i, (&l, &r)) in a.iter().zip(b).enumerate() {
                        let diff = u64::from_le_bytes(l) ^ u64::from_le_bytes(r);
                        if diff != 0 { return i * 8 + diff.trailing_zeros() as usize / 8; }
                    }
                    a.len() * 8 + x.iter().zip(y).take_while(|(l, r)| l == r).count()
                }
                return 16 + mismatch(&a[16..], &b[16..]);
            }
            if n > 32 {
                let diff = u128::from_le_bytes(*a[16..].first_chunk().unwrap())
                    ^ u128::from_le_bytes(*b[16..].first_chunk().unwrap());
                if diff != 0 { return 16 + diff.trailing_zeros() as usize / 8; }
            }
            let diff = u128::from_le_bytes(*a.last_chunk().unwrap()) ^ u128::from_le_bytes(*b.last_chunk().unwrap());
            if diff == 0 { return n; }
            return n - 16 + diff.trailing_zeros() as usize / 8;
        }
    """ + "".join(f"""
        if n >= {w} {{
            let diff = u{8*w}::from_le_bytes(*a.first_chunk().unwrap()) ^ u{8*w}::from_le_bytes(*b.first_chunk().unwrap());
            if diff != 0 {{ return diff.trailing_zeros() as usize / 8; }}
            let diff = u{8*w}::from_le_bytes(*a.last_chunk().unwrap()) ^ u{8*w}::from_le_bytes(*b.last_chunk().unwrap());
            return n - {w} + diff.trailing_zeros() as usize / 8;
        }}
    """ for w in (8, 4, 2)) + """
        usize::from(a[0] == b[0])
    """)
    exactly(body(inline, "pub fn bounded_makoto_6kasumi_6offset_common(v0: &[u8], v1: &[u8], limit: usize) -> usize"), """
        let n = limit.min(v0.len()).min(v1.len());
        let (a, b) = (&v0[..n], &v1[..n]);
        if a == b { return n; }
        #[inline(never)]
        fn mismatch(a: &[u8], b: &[u8]) -> usize {
            makoto_6kasumi_6offset_common(a, b)
        }
        mismatch(a, b)
    """)


def check_binding():
    impl = read(QUERY + "src/group_counts/classify/offset.rs")
    exactly(body(impl, "mod inline"), 'include!("../../../makoto/offset/inline.rs");')
    for name, args, result, makoto, rust in (
        ("reserve", "width: usize", "Option<usize>",
         "inline::checked_makoto_6kasumi_6offset_reserve(width as u64).map(|shared| shared as usize)",
         "width.checked_sub(8)"),
        ("required", "shared: usize", "usize",
         "inline::makoto_6kasumi_6offset_required(shared as u64) as usize", "shared.min(8)"),
        ("bound", "shared: usize, width: usize", "usize",
         "inline::makoto_6kasumi_6offset_bound(shared as u64, width as u64) as usize", "shared.min(width)"),
        ("enough", "shared: usize, required: usize", "bool",
         "inline::predicate_makoto_6kasumi_6offset_enough(shared as u64, required as u64)",
         "shared >= required"),
        ("common", "first: &[u8], other: &[u8]", "usize",
         "inline::makoto_6kasumi_6offset_common(first, other)",
         """if first == other { return first.len(); }
            other.iter().zip(first).take_while(|(a, b)| a == b).count()"""),
        ("bounded", "first: &[u8], other: &[u8], limit: usize", "usize",
         "inline::bounded_makoto_6kasumi_6offset_common(first, other, limit)",
         """let n = bound::<RUST>(limit, other.len());
            common::<RUST>(&first[..n], &other[..n])"""),
    ):
        exactly(body(impl, f"fn {name}<const RUST: bool>({args}) -> {result}"), f"""
            #[cfg(feature = "makoto-counts")]
            if !RUST {{ return {makoto}; }}
            {rust}
        """)


def check_caller():
    host = read(QUERY + "src/group_counts/classify.rs")
    at(host, "mod offset;")
    at(host, 'const USE_RUST: bool = !cfg!(feature = "makoto-counts");')
    exactly(body(host, "fn shared_interval_offset("), """
        #[cfg(all(test, feature = "makoto-counts"))]
        {
            use crate::paired_bench::{CountOffset, Counts};
            if Counts.use_rust() | CountOffset.use_rust() {
                return shared_interval_offset_with::<true>(lo, hi, postings);
            }
        }
        shared_interval_offset_with::<USE_RUST>(lo, hi, postings)
    """)
    exactly(body(host, "fn shared_interval_offset_with<const RUST: bool>"), """
        let first = lo.as_bytes();
        let mut shared = offset::reserve::<RUST>(first.len())?;
        if !RUST && shared == 0 { return Some(0); }
        let required = offset::required::<RUST>(shared);
        let mut include = |other: &Arc<str>| {
            shared = offset::bounded::<RUST>(first, other.as_bytes(), shared);
            offset::enough::<RUST>(shared, required)
        };
        if !include(hi) { return None; }
        for &(posting, _) in postings {
            let endpoints = match posting {
                Posting::One(key) => (key, None),
                Posting::Many(ids) => {
                    let Some(lo) = ids.get_min() else { continue; };
                    (lo, ids.get_max())
                }
            };
            if !include(endpoints.0) || endpoints.1.is_some_and(|end| !include(end)) {
                return None;
            }
        }
        Some(shared)
    """)


def generate():
    check_package()
    check_inline()
    check_binding()
    check_caller()
    return """-- Checked against the shared byte interval in the group classifier.
import Kasumi.ClassifierWords
namespace Kasumi.ClassifierOffset.Source
open ClassifierWords

def reserve (width : Nat) : Nat := if width < 8 then 2^64 - 1 else width - 8
def checkedReserve (width : UInt64) : Option UInt64 := if width < 8 then none else some (width - 8)
def required (cap : Nat) : Nat := min cap 8
def bound (cap width : Nat) : Nat := min cap width
def enough (n need : Nat) : UInt8 := if n ≥ need then 1 else 0

-- Number of verified bytes before the first mismatch or the end of a slice.
def common : Bytes → Bytes → Nat
  | a :: xs, b :: ys => if a = b then common xs ys + 1 else 0
  | _, _ => 0

-- Little-endian loads put the first inspected byte at the least significant end.
def little (w : Nat) : Bytes → BitVec (w * 8)
  | [] => 0
  | x :: xs => (little w xs <<< 8) ||| (⟨x⟩ : BitVec 8).setWidth (w * 8)

-- The trailing zero count of a zero XOR spans the entire last word.
def windows (w n : Nat) (a b : Bytes) : Nat :=
  let diff := little w (a.take w) ^^^ little w (b.take w)
  if diff ≠ 0 then diff.ctz.toNat / 8 else
    let diff := little w (a.drop (n - w)) ^^^ little w (b.drop (n - w))
    n - w + diff.ctz.toNat / 8

-- Each recursive step advances the byte position by one complete chunk.
def scan (xs ys : Bytes) : Nat :=
  if 8 ≤ xs.length ∧ 8 ≤ ys.length then
    let diff := little 8 (xs.take 8) ^^^ little 8 (ys.take 8)
    if diff ≠ 0 then diff.ctz.toNat / 8
    else 8 + scan (xs.drop 8) (ys.drop 8)
  else ((xs.zip ys).takeWhile (fun p => p.1 == p.2)).length
termination_by xs.length
decreasing_by simp; omega

def finish16 (n : Nat) (a b : Bytes) : Nat :=
  let diff := little 16 (a.drop (n - 16)) ^^^ little 16 (b.drop (n - 16))
  if diff = 0 then n else n - 16 + diff.ctz.toNat / 8

-- Lengths 33 through 48 need one more word before the last load.
def wide (n : Nat) (a b : Bytes) : Nat :=
  let diff := little 16 (a.take 16) ^^^ little 16 (b.take 16)
  if diff ≠ 0 then diff.ctz.toNat / 8 else
    if n > 48 then
      if a.drop 16 = b.drop 16 then n else 16 + scan (a.drop 16) (b.drop 16)
    else if n > 32 then
      let diff := little 16 ((a.drop 16).take 16) ^^^ little 16 ((b.drop 16).take 16)
      if diff ≠ 0 then 16 + diff.ctz.toNat / 8 else finish16 n a b
    else finish16 n a b

def inlineCommon (xs ys : Bytes) : Nat :=
  let n := min xs.length ys.length
  let a := xs.take n
  let b := ys.take n
  if n = 0 then 0
  else if n ≥ 17 then wide n a b
  else if n ≥ 8 then windows 8 n a b
  else if n ≥ 4 then windows 4 n a b
  else if n ≥ 2 then windows 2 n a b
  else if a.head? = b.head? then 1 else 0

def rustCommon (xs ys : Bytes) : Nat :=
  if xs = ys then xs.length else ((ys.zip xs).takeWhile (fun p => p.1 == p.2)).length

def shrink (base other : Bytes) (cap : Nat) : Nat :=
  let n := min (min cap base.length) other.length
  let a := base.take n
  let b := other.take n
  if a = b then n else inlineCommon a b

def rustShrink (base other : Bytes) (cap : Nat) : Nat :=
  let n := bound cap other.length
  rustCommon (base.take n) (other.take n)

-- The high candidate is followed by each posting's extrema in visit order.
def walk (base : Bytes) (need cap : Nat) : List Bytes → Option Nat
  | [] => some cap
  | other :: rest =>
    let n := shrink base other cap
    if enough n need = 1 then walk base need n rest else none

def offset (lo hi : Bytes) (ends : List Bytes) : Option Nat :=
  if lo.length < 8 then none else
    let cap := lo.length - 8
    if cap = 0 then some 0 else walk lo (required cap) cap (hi :: ends)

end Kasumi.ClassifierOffset.Source
"""


if __name__ == "__main__":
    write_or_check("ClassifierOffsetSource", generate())
