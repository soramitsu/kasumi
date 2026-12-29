-- Checked against the sample decisions, state updates and collect_runs.
import Kasumi.GroupSchedule

namespace Kasumi.GroupSample.Source
open ClassifierWords

def start (matched : Nat) : UInt8 := if matched > 8 then 1 else 0
def record (len run : Nat) : Nat := if run > 1 ∨ len ≥ 8 then 0 else len + 1
def full (len : Nat) : UInt8 := if len = 8 then 1 else 0

def inlineStart (matched : UInt64) : Bool := matched > 8
def inlineRecord (len run : UInt64) : UInt64 :=
  if run > 1 || len ≥ 8 then 0 else len + 1
def inlineFull (len : UInt64) : Bool := len == 8

-- Return the updated activity and length, and the slot to write, if any.
def step (active : Bool) (len run : Nat) : Bool × Nat × Option Nat :=
  if !active then (false, len, none) else
    let next := record len run
    if next = 0 then (false, len, none) else (true, next, some len)

-- Ordered (seed ID, verified run length) pairs across posting boundaries.
abbrev Entry := Bytes × Nat

structure Result where
  len : Nat
  written : List Bytes
  unread : List Entry

def walk (active : Bool) (len : Nat) : List Entry → Result
  | [] => ⟨len, [], []⟩
  | (id, run) :: xs =>
    let (on, next, slot) := step active len run
    if slot.isSome then
      if full next != 0 then ⟨next, [id], xs⟩ else
        let rest := walk on next xs
        {rest with written := id :: rest.written}
    else walk on next xs

def sample (matched : Nat) : List Entry → Result :=
  walk (start matched != 0) 0

def fallback (matched : Nat) (xs : List Entry) : Bool :=
  full (sample matched xs).len != 0

end Kasumi.GroupSample.Source
