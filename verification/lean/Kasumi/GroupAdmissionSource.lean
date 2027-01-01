-- Checked against Fill::top_counts and the admission, growth and priority functions.
import Kasumi.GroupLowestSource
namespace Kasumi.GroupAdmission.Source
open Kasumi.GroupLowest.Source (Entry)

def wordMax : Nat := 2^64 - 1

inductive Action where
  | ignore | insert | compare

structure Rules where
  admit : Nat → Nat → Nat → Action
  grow : Nat → Nat → Nat
  replace : Nat → Nat → Bool

def tag (n used limit : Nat) : Nat :=
  if n = 0 then 0 else if used < limit then 1 else 2

def makoto : Rules where
  admit n used limit :=
    match tag n used limit with
    | 0 => .ignore
    | 1 => .insert
    | _ => .compare
  grow slots limit :=
    if limit = 0 then 0
    else if slots = 0 then 1
    else if slots > limit / 2 then limit else slots * 2
  replace := GroupLowest.Source.makoto.replace

def rust : Rules where
  admit n used limit :=
    if n = 0 then .ignore else if used < limit then .insert else .compare
  grow slots limit := min (max (min (slots * 2) wordMax) 1) limit
  replace := GroupLowest.Source.rust.replace

def rank (desc : Bool) (count : Nat) := if desc then wordMax - count else count

def ranked (desc : Bool) (x : Entry) : Entry := (rank desc x.1, x.2)

structure State where
  kept : List Entry
  slots : Nat

-- Input entries are the counts delivered to admission and their scan
-- ordinals. The heap stores priorities in place of the original counts.
def step (d : Rules) (heapify : List Entry → List Entry) (desc : Bool)
    (limit : Nat) (s : State) (x : Entry) : State :=
  match d.admit x.1 s.kept.length limit with
  | .ignore => s
  | .insert =>
    let capacity := if s.kept.length = s.slots then d.grow s.slots limit else s.slots
    ⟨heapify (ranked desc x :: s.kept), capacity⟩
  | .compare =>
    match s.kept with
    | [] => s
    | w :: ws =>
      if d.replace (rank desc x.1) w.1
      then ⟨heapify (ranked desc x :: ws), s.slots⟩ else s

def page (d : Rules) (heapify : List Entry → List Entry) (desc : Bool)
    (limit : Nat) (xs : List Entry) : State :=
  xs.foldl (step d heapify desc limit) ⟨[], 0⟩

end Kasumi.GroupAdmission.Source
