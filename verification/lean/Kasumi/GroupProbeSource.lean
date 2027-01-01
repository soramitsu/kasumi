-- Checked against Structured::intersect_range_posting, ScalarRange::cardinality,
-- Makoto posting, the generated predicates and the host binding.
import Std

namespace Kasumi.GroupProbe.Source

def nonempty (rows : Nat) : UInt8 := if rows ≠ 0 then 1 else 0
def smaller (other rows : Nat) : UInt8 := if other ≤ rows then 1 else 0

def inlineNonempty (rows : UInt64) : Bool := rows != 0
def inlineSmaller (other rows : UInt64) : Bool := other ≤ rows

structure Decisions where
  lookup : Nat → Bool
  decline : Nat → Nat → Bool

def makoto : Decisions where
  lookup n := nonempty n == 1
  decline m n := smaller m n == 1

def rust : Decisions where
  lookup n := n != 0
  decline m n := m ≤ n

inductive Failure where
  | cancelled
  | budget
  | invalidKey

-- First pass over the selected scalar postings. Each value is polled
-- before either the value count or the row count can exceed the cap.
def charge (cap : Nat) (poll : Nat → Bool) (values rows : Nat) :
    List (List α) → Except Failure Nat
  | [] => .ok rows
  | p :: ps =>
    if poll values then
      if values + 1 > cap then .error .budget
      else if rows + p.length > cap then .error .budget
      else charge cap poll (values + 1) (rows + p.length) ps
    else .error .cancelled

-- Results are represented in range traversal order. The host inserts
-- each retained range owner into a set. Polls continue from the first pass.
def scan [DecidableEq α] (other : List α) (poll : Nat → Bool) (i : Nat) :
    List α → Except Failure (List α)
  | [] => .ok []
  | x :: xs =>
    if poll i then
      let keep := decide (x ∈ other)
      match scan other poll (i + 1) xs with
      | .error e => .error e
      | .ok rest => .ok (if keep then x :: rest else rest)
    else .error .cancelled

abbrev Result (α : Type) := Except Failure (Option (List α))

-- A successful None means fall back to the regular conjunction.
-- The second key lookup and the existing cost helper are inputs.
def probe [DecidableEq α] (d : Decisions) (cap : Nat) (poll : Nat → Bool)
    (ps : List (List α)) (second : Unit → Result α) (merge : Nat → Nat → Bool) : Result α :=
  match charge cap poll 0 0 ps with
  | .error e => .error e
  | .ok n =>
    if d.lookup n then
      match second () with
      | .error e => .error e
      | .ok none => .ok (some [])
      | .ok (some other) =>
        if d.decline other.length n then .ok none
        else if merge n other.length then .ok none
        else
          match scan other poll ps.length ps.flatten with
          | .error e => .error e
          | .ok ids => .ok (some ids)
    else .ok (some [])

end Kasumi.GroupProbe.Source
