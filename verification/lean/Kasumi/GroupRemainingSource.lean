-- Checked against Fill::top_counts and the remaining-match decisions.
import Std
namespace Kasumi.GroupRemaining.Source

structure Rules where
  empty : Nat → Bool
  consume : Nat → Nat → Option Nat

def emptyTag (left : Nat) : Nat := if left = 0 then 1 else 0

def consumeTag (left count : Nat) : Nat × Nat :=
  if count > left then (0, left) else (1, left - count)

def makoto : Rules where
  empty left := emptyTag left == 1
  consume left count :=
    let (ok, next) := consumeTag left count
    if ok = 1 then some next else none

def inlineEmpty (left : UInt64) : Bool := left == 0

def inlineConsume (left count : UInt64) : Nat × Nat :=
  if count > left then (0, left.toNat) else (1, (left - count).toNat)

def rust : Rules where
  empty left := left == 0
  consume left count := if count ≤ left then some (left - count) else none

inductive Action where
  | stop | skip | count

-- Annotate each posting with its true intersection size. Only a counted
-- posting reads that size. Before the heap fills the action is count.
abbrev Visit := Action × Nat

def walk (d : Rules) (left : Nat) : List Visit → Option Nat
  | [] => some left
  | (action, n) :: xs =>
    if d.empty left then some left
    else match action with
    | .stop => some left
    | .skip => walk d left xs
    | .count => (d.consume left n).bind fun next => walk d next xs

end Kasumi.GroupRemaining.Source
