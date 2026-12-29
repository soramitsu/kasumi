-- Checked against the classify_in shortcut, fallback and histogram operations.
import Kasumi.GroupIntake
namespace Kasumi.GroupHistogram.Source
open GroupCutoff.Source

abbrev Slot := Fin 8
abbrev Bins := Slot → Nat

def merge (total part : Nat) : Nat := plus total part
def increment (total : Nat) : Nat := merge total 1

def inlineMerge (total part : UInt64) : Nat := min maxWord (total.toNat + part.toNat)
def inlineIncrement (total : UInt64) : Nat := inlineMerge total 1

-- An exact sum at the word limit is distinct from overflow.
def checkedMerge (total part : Nat) : Option Nat :=
  if total + part ≤ maxWord then some (total + part) else none
def checkedIncrement (total : Nat) : Option Nat := checkedMerge total 1

-- Overflowing addition on the unsigned 64-bit target. The host checks
-- the flag in debug builds and takes the low word in both profiles.
def overflowing (total part : Nat) : Nat × Bool :=
  ((total + part) % (2^64), decide (maxWord < total + part))
def fastMerge (total part : Nat) : Nat := (overflowing total part).1
def fastIncrement (total : Nat) : Nat := fastMerge total 1

-- The lookup result for a singleton is the first matching dictionary slot.
-- An ID with no group leaves the array unchanged.
inductive Posting where
  | many (length : Nat) (counts : Except Nat Bins)
  | one (slot : Option Slot)

def length : Posting → Nat
  | .many n _ => n
  | .one _ => 1

def contribution : Posting → Bins
  | .many _ (.ok counts) => counts
  | .many _ (.error _) | .one none => fun _ => 0
  | .one (some hit) => fun i => if i = hit then 1 else 0

def add (bins : Bins) : Posting → Bins
  | .many _ (.ok counts) => fun i => fastMerge (bins i) (counts i)
  | .many _ (.error _) | .one none => bins
  | .one (some hit) => fun i => if i = hit then fastIncrement (bins i) else bins i

-- Each selected posting is visited once. The cancellation check and any
-- error in the many-ID classifier are supplied by the host.
structure Visit where
  cancel : Option Nat
  posting : Posting

def fallback (bins : Bins) : List Visit → Except Nat Bins
  | [] => .ok bins
  | v :: tail =>
    match v.cancel with
    | some err => .error err
    | none =>
      match v.posting with
      | .many _ (.error err) => .error err
      | p => fallback (add bins p) tail

-- Only a pair of many-ID postings invokes pair_counts. A successful
-- shortcut returns immediately and a decline uses the ordinary loop.
def pairable : List Visit → Bool
  | [⟨_, .many _ _⟩, ⟨_, .many _ _⟩] => true
  | _ => false

def classify (xs : List Visit) (pair : Except Nat (Option Bins)) : Except Nat Bins :=
  if pairable xs then
    match pair with
    | .error err => .error err
    | .ok (some bins) => .ok bins
    | .ok none => fallback (fun _ => 0) xs
  else fallback (fun _ => 0) xs

def output (bins : Bins) (i : Fin 64) : Nat :=
  if h : i.val < 8 then bins ⟨i.val, h⟩ else 0

end Kasumi.GroupHistogram.Source
