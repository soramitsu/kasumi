-- Checked against the generated width guards and the classifier's dispatch and key loads.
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
