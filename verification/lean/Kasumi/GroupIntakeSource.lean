-- Checked against the early gates and posting selection in classify_in.
import Kasumi.GroupRequest
namespace Kasumi.GroupIntake.Source
open ClassifierWords GroupRequest.Source

def operands (n : Nat) : UInt8 :=
  if 2 ≤ n ∧ n ≤ 8 then 1 else 0

def dictionary (values : Nat) (array : UInt8) (rows : Nat) : UInt8 :=
  if 1 ≤ values ∧ values ≤ 8 ∧ array = 0 ∧ rows ≠ 0 then 1 else 0

def inlineOperands (n : UInt64) : UInt8 :=
  if (if n ≥ 2 then decide (n ≤ 8) else false) then 1 else 0

def inlineDictionary (values : UInt64) (array : UInt8) (rows : UInt64) : UInt8 :=
  let range := if values ≥ 1 then decide (values ≤ 8) else false
  let scalar := if range then array == 0 else false
  if (if scalar then rows != 0 else false) then 1 else 0

def inlineDictionaryBool (values : UInt64) (array : Bool) (rows : UInt64) : Bool :=
  !array && decide (1 ≤ values ∧ values ≤ 8) && rows != 0

-- The six Rust variants collapse to the two cases inspected by the guard.
-- None represents a failed count_field lookup or a missing filter index.
def accepts (n : Nat) (limited : Bool) (field : Option Bytes)
    (values : Option Nat) (array : Option Bool) (rows : Nat) : Bool :=
  if operands n != 1 || !rankCounts limited field then false else
    match values, array with
    | some v, some a => dictionary v (if a then 1 else 0) rows == 1
    | _, _ => false

-- Each operand resolves to an optional posting identity. Append only
-- the first occurrence, retaining the insertion order of the fixed array.
def collect (seen : List Nat) : List (Option Nat) → List Nat
  | [] => seen
  | none :: tail => collect seen tail
  | some p :: tail => collect (if p ∈ seen then seen else seen ++ [p]) tail

def advance (distinct : Nat) : Nat := if distinct ≥ 8 then distinct else distinct + 1

def inlineAdvance (distinct : UInt64) : UInt64 :=
  if distinct ≥ 8 then distinct else distinct + 1

def newSlot (index : UInt64) : Option UInt64 :=
  if index < 8 then some index else none

def slotAdvance (index : UInt64) : UInt64 := index + 1

def accumulate (matched length : Nat) : Nat := GroupCutoff.Source.plus matched length

def inlineAccumulate (matched length : UInt64) : Nat :=
  min GroupCutoff.Source.maxWord (matched.toNat + length.toNat)

-- Inputs name the results of successful operand lookups. Each present
-- identity has a fixed length and contributes only on its first insertion.
def tally (size : Nat → Nat) (seen : List Nat) (distinct matched : Nat) :
    List (Option Nat) → Nat × Nat
  | [] => (distinct, matched)
  | none :: tail => tally size seen distinct matched tail
  | some p :: tail =>
    if p ∈ seen then tally size seen distinct matched tail else
      tally size (seen ++ [p]) (advance distinct) (accumulate matched (size p)) tail

def total (size : Nat → Nat) (seen : List Nat) : Nat :=
  min GroupCutoff.Source.maxWord (seen.map size).sum

end Kasumi.GroupIntake.Source
