-- Checked against the short-key guards, comparator, and membership callers.
import Kasumi.ClassifierTiny
import Kasumi.ClassifierBins

namespace Kasumi.ClassifierShort.Source
open ClassifierWords

def shortKey (n : Nat) : UInt8 := if n ≥ 8 ∧ n ≤ 16 then 1 else 0

def inlineShort (n : UInt64) : UInt8 :=
  if n ≥ 8 && n ≤ 16 then 1 else 0

def windowOrder (x y : Bytes) : Nat :=
  let tails := if y.length = 8 then none else some (last 8 x, last 8 y)
  tag (ClassifierWords.Source.nativePair (first 8 x) (first 8 y) tails)

def ownerOrder (x y : Bytes) : Nat :=
  if ClassifierEligibility.Source.exactTag y.length x.length = 1 then
    windowOrder x y
  else tag (compare x y)

-- The small-collection path and a failed prefix inspection use the same
-- constructor on each remaining candidate, including interior keys.
def tailOrder (head lo hi total : Nat) (offset : Option Nat) (x y : Bytes) : Option Nat :=
  let mode := ClassifierTiny.Source.lookup head lo hi total
  if mode = 3 ∨ (mode = 2 ∧ offset = none) then
    some (if shortKey x.length = 1 then ownerOrder x y else tag (compare x y))
  else none

inductive Posting where
  | one (owner : Bytes)
  | many (keys : List Bytes)

-- An ordered set is modeled by its keys. A successful probe has a
-- matching owner with comparison tag one, independent of traversal.
def containsWith (x : Bytes) : Posting → Bool
  | .one y => y == x
  | .many keys =>
    if shortKey x.length = 1 then keys.any (fun y => ownerOrder x y == 1)
    else keys.contains x

-- Actual accumulator order, with an uninterrupted membership scan.
def countedTail (posting : Posting) (xs : List Bytes) : Except Nat Nat × List Bytes :=
  ClassifierBins.Source.matched (fun x => .ok (containsWith x posting))
    GroupHistogram.Source.fastIncrement 0 xs

-- Mathematical reference for a successful scan. The second component
-- describes the bytes left in the caller's peekable iterator.
def matchingTail (posting : Posting) : List Bytes → Nat × List Bytes
  | [] => (0, [])
  | x :: xs =>
    if containsWith x posting then
      let (n, rest) := matchingTail posting xs
      (n + 1, rest)
    else (0, x :: xs)

end Kasumi.ClassifierShort.Source
