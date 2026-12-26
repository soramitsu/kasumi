-- Checked against the mixed string ordinal scan and selection cutoff.
import Kasumi.GroupTotals

namespace Kasumi.GroupOrdinal.Source
open GroupTotals.Source (Bins Slot)

-- Only the initial rejection in cost::bins is needed. The remaining
-- decision on the number of candidates stays opaque.
def admitted (distinct : UInt64) (rest : Bool) : Bool :=
  if distinct > 64 then false else rest

def nonempty (count : Nat) : UInt8 := if count > 0 then 1 else 0
def advance (used : Nat) : Nat := if used ≥ 64 then used else used + 1
def partition (limit used : Nat) : UInt8 := if limit < used then 1 else 0

def inlineNonempty (count : UInt64) : Bool := count > 0
def inlineAdvance (used : UInt64) : UInt64 := if used ≥ 64 then used else used + 1
def inlinePartition (limit used : UInt64) : Bool := limit < used

-- After writing at index, the generated slot supplies the next length.
def inlineSlot (index : UInt64) : Option Nat :=
  if index < 64 then some (index + 1).toNat else none

-- Each grouped key that resolves to a bin takes its count before ranking.
def clear (bins : Bins) : List Slot → Bins
  | [] => bins
  | i :: keys => clear (fun j => if i = j then 0 else bins j) keys

def countAt (bins : Bins) (i : Nat) : Nat :=
  if h : i < 66 then bins ⟨i, h⟩ else 0

-- Scan the first n counts, retaining the written prefix of the byte
-- buffer and its length. None denotes a failed slot construction.
def gather (bins : Bins) : Nat → Option (Nat × List Nat)
  | 0 => some (0, [])
  | i + 1 => do
    let (used, bytes) ← gather bins i
    if nonempty (countAt bins i) != 0 then
      let written := bytes.take used ++ [(UInt8.ofNat i).toNat]
      let next ← inlineSlot (UInt64.ofNat used)
      return (next, written)
    else return (used, bytes)

-- select models the host's in-place selection as a returned list.
def page (select : Nat → List Nat → List Nat) (limit : Nat) (ids : List Nat) : List Nat :=
  if partition limit ids.length != 0 then (select limit ids).take limit else ids

end Kasumi.GroupOrdinal.Source
