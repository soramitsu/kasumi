-- Checked against the scalar range visitor, cardinality callback,
-- Makoto posting operations and generated inline host bindings.
import Kasumi.GroupHistogram
import Kasumi.GroupProbe

namespace Kasumi.GroupRange.Source
open GroupProbe.Source (Failure)
open GroupHistogram.Source (overflowing)

def admit (visited cap : Nat) : UInt8 := if visited < cap then 1 else 0
def rows := GroupHistogram.Source.merge
def values (total : Nat) := rows total 1
def over (total cap : Nat) : UInt8 := if total > cap then 1 else 0

def inlineAdmit (visited cap : UInt64) : Bool := visited < cap
def inlineOver (total cap : UInt64) : Bool := total > cap

structure Policy where
  allow : Nat → Nat → Bool
  add : Nat → Nat → Nat
  bump : Nat → Nat
  reject : Nat → Nat → Bool

-- Both additions take the low word after a debug assertion on the carry.
def makoto : Policy where
  allow i cap := admit i cap == 1
  add n k := (overflowing n k).1
  bump n := (overflowing n 1).1
  reject n cap := over n cap == 1

def rust : Policy where
  allow i cap := i + 1 ≤ cap
  add n k := n + k
  bump n := n + 1
  reject n cap := n > cap

-- The state represents all effects of the callback. The error type is
-- arbitrary so cancellation and budget errors can be distinguished from
-- any failure returned by a candidate collector.
def visit (d : Policy) (cap : Option Nat) (poll : Nat → Bool)
    (cancel budget : ε) (f : σ → List α → Except ε σ) (i : Nat) (s : σ) :
    List (List α) → Except ε σ
  | [] => .ok s
  | p :: ps =>
    if poll i then
      if cap.all (d.allow i) then
        match f s p with
        | .error e => .error e
        | .ok t => visit d cap poll cancel budget f (i + 1) t ps
      else .error budget
    else .error cancel

def count (d : Policy) (cap : Nat) (s : Nat × Nat) (p : List α) :
    Except Failure (Nat × Nat) :=
  let n := d.add s.1 p.length
  let v := d.bump s.2
  if d.reject n cap then .error .budget else .ok (n, v)

def cardinality (d : Policy) (cap : Nat) (poll : Nat → Bool)
    (ps : List (List α)) : Except Failure (Nat × Nat) :=
  visit d (some cap) poll .cancelled .budget (count d cap) 0 (0, 0) ps

end Kasumi.GroupRange.Source
