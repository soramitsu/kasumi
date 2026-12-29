-- Checked against the range arm of Structured::estimate, the sparse
-- and posting Makoto operations, their generated bindings and the four selectors.
import Kasumi.GroupRangeSource

namespace Kasumi.GroupEstimate.Source
open GroupCutoff.Source (maxWord)

def limit (budget : Nat) : Nat := if budget < 4096 then budget else 4096
def add := GroupRange.Source.rows
def stop (total visited cap : Nat) : UInt8 :=
  if total > cap ∨ visited ≥ cap then 1 else 0
def broad (u total : Nat) : Nat := if u > total then u else total

def inlineLimit (budget : UInt64) : Nat := if budget < 4096 then budget.toNat else 4096
def inlineAdd := GroupHistogram.Source.inlineMerge
def inlineStop (total visited cap : UInt64) : UInt8 :=
  if total > cap ∨ visited ≥ cap then 1 else 0
def inlineBroad (u total : UInt64) : Nat := if u > total then u.toNat else total.toNat

-- Posting lengths are machine words. Intermediate totals are represented
-- by naturals so the exact sum remains available when addition saturates.
structure Policy where
  limit : Nat → Nat
  add : Nat → UInt64 → Nat
  stop : Nat → Nat → Nat → Bool
  broad : Nat → Nat → Nat

def makoto : Policy where
  limit := limit
  add n k := add n k.toNat
  stop n i cap := stop n i cap == 1
  broad := broad

def rust : Policy where
  limit n := min n 4096
  add n k := min maxWord (n + k.toNat)
  stop n i cap := n > cap || i ≥ cap
  broad := max

def choose (l a s b : Bool) : Policy where
  limit := if l then rust.limit else makoto.limit
  add := if a then rust.add else makoto.add
  stop := if s then rust.stop else makoto.stop
  broad := if b then rust.broad else makoto.broad

structure Result where
  visited : Nat
  stopped : Bool
  size : Nat

def walk (d : Policy) (u cap i n : Nat) : List UInt64 → Result
  | [] => ⟨i, false, n⟩
  | k :: ks =>
    let total := d.add n k
    if d.stop total i cap then ⟨i + 1, true, d.broad u total⟩
    else walk d u cap (i + 1) total ks

-- The input is the outcome of index_range and the empty_range check.
-- Distinguish an empty interval from a valid interval with no postings.
inductive Range where
  | invalid
  | empty
  | entries (lengths : List UInt64)

def estimate (d : Policy) (u budget : Nat) : Range → Option Result
  | .invalid => none
  | .empty => some ⟨0, false, 0⟩
  | .entries lengths => some (walk d u (d.limit budget) 0 0 lengths)

end Kasumi.GroupEstimate.Source
