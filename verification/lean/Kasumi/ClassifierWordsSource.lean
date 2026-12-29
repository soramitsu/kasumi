-- Checked against the classifier's Makoto word operations.
import Std
namespace Kasumi.ClassifierWords.Source

def join (first last : BitVec 32) : BitVec 64 :=
  first.setWidth 64 <<< 32 ||| last.setWidth 64

def word (left right : BitVec 64) : Nat :=
  if left < right then 0 else if left = right then 1 else 2

def pair (left tail right last : BitVec 64) : Nat :=
  if left = right then word tail last else word left right

def nativeWord (x y : BitVec 64) : Ordering := compare x.toNat y.toNat

def nativePair (x y : BitVec 64) : Option (BitVec 64 × BitVec 64) → Ordering
  | none => nativeWord x y
  | some (a, b) => nativeWord (if x = y then a else x) (if x = y then b else y)

/-- The last words are an unread result. Only the tie arm forces it. -/
def latePair (x y : BitVec 64) : Option (Unit → BitVec 64 × BitVec 64) → Ordering
  | none => nativeWord x y
  | some tails =>
    if nativeWord x y ≠ .eq then nativeWord x y
    else nativeWord (tails ()).1 (tails ()).2

end Kasumi.ClassifierWords.Source
