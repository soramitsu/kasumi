-- Checked against the shared byte interval in the group classifier.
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
