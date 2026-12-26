-- Checked against the classifier's cursor arithmetic.
import Std
namespace Kasumi.ClassifierCursor.Source

def eligible (total : Nat) : Nat := if total ≥ 64 then 1 else 0
def posting (length total : Nat) : Nat :=
  if total > 1152921504606846975 then 1 else if length ≤ 16 * total then 1 else 0
def lookahead (length total : Nat) : Nat :=
  if total = 0 ∨ length = 0 then 0 else
    let gap := (length - 1) / total
    if gap ≥ 16 then 0 else 2 * (1 + gap)
def pair (left right : Nat) : Nat := if left ≥ 64 ∧ right ≥ 64 then 1 else 0

-- Rust usize arithmetic on the 64-bit target. div_ceil is specified
-- mathematically, with a positive divisor at the call site.
def maxWord : Nat := 2^64 - 1
def rustEligible (total : Nat) : Prop := total ≥ 64
def rustPosting (length total : Nat) : Prop := length ≤ min maxWord (total * 16)
def rustLookahead (length total : Nat) : Nat := 2 * ((length + total - 1) / total)
def rustPair (left right : Nat) : Prop := min left right ≥ 64

end Kasumi.ClassifierCursor.Source
