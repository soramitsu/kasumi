-- Checked against the posting predicates, field tags and both planner paths.
import Std

namespace Kasumi.GroupPosting.Source

inductive Kind where
  | string | number | boolean | decimal | stringArray | numberArray

def tag : Kind → UInt8
  | .string => 0
  | .number => 1
  | .boolean => 2
  | .decimal => 3
  | .stringArray => 4
  | .numberArray => 5

def array : Kind → Bool
  | .stringArray | .numberArray => true
  | _ => false

def bounded (rows size : Nat) : UInt8 := if rows ≥ 2 ∧ rows ≤ size / 2 then 1 else 0
def repeated (entries size : Nat) : UInt8 := if entries ≠ size then 1 else 0
def scalar (kind : Nat) : UInt8 := if kind < 4 then 1 else 0

def inlineBounded (rows size : UInt64) : UInt8 :=
  if rows ≥ 2 && rows ≤ size / 2 then 1 else 0
def inlineRepeated (entries size : UInt64) : Bool := entries != size
def inlineScalar (kind : UInt8) : Bool := kind < 4

-- At this point the filter is a leaf and the field exists. Passing these
-- tests permits dispatch on the filter, which may still return no postings.
def group (rows size entries : Nat) (kind : Kind) : Bool :=
  bounded rows size == 1 && repeated entries size == 1 && scalar (tag kind).toNat == 1

def rust (rows size entries : Nat) (kind : Kind) : Bool :=
  !(rows < 2 || rows > size / 2 || entries == size || array kind)

-- A successful count_range has already established a scalar field. Only
-- the dictionary comparison precedes the attempt to reserve an iterator.
def sparse (entries size : Nat) : Bool := repeated entries size == 1

def covers (rows target : Nat) : UInt8 := if rows = target then 1 else 0
def tooMany (count target : Nat) : UInt8 := if count > target / 2 then 1 else 0
def inlineCovers (rows target : UInt64) : Bool := rows == target
def inlineTooMany (count target : UInt64) : UInt8 := if count > target / 2 then 1 else 0

structure Decisions where
  exactSize : Nat → Nat → Bool
  stop : Nat → Nat → Bool

def makoto : Decisions where
  exactSize n t := covers n t == 1
  stop c t := tooMany c t == 1

def reference : Decisions where
  exactSize n t := n == t
  stop c t := c > t / 2

-- The equality lookup can miss. Only a found key has a length to compare.
def equality (d : Decisions) (target : Nat) (found : Option Nat) : Bool :=
  found.any fun n => d.exactSize n target

-- One poll result per dictionary entry. Missing and null entries carry
-- no selected length. The host stores the first page and the resume keys
-- separately, with the same running counters across both parts.
abbrev Entry := Bool × Option Nat

inductive Outcome where
  | cancelled
  | cutoff
  | uncovered
  | accepted

def walk (d : Decisions) (target count rows : Nat) : List Entry → Outcome
  | [] => if d.exactSize rows target then .accepted else .uncovered
  | (ok, value) :: rest =>
    if ok then
      match value with
      | none => walk d target count rows rest
      | some n =>
        if d.stop (count + 1) target then .cutoff
        else walk d target (count + 1) (rows + n) rest
    else .cancelled

end Kasumi.GroupPosting.Source
