-- Checked against the run schedule and the seed, probe and advance exports.
import Kasumi.ClassifierShort

namespace Kasumi.GroupSchedule.Source
open ClassifierWords ClassifierShort.Source
open GroupCutoff.Source (maxWord)

-- Subtraction precedes the zero check and wraps at zero.
def probe (q : Nat) : UInt8 :=
  let prev := if q = 0 then maxWord else q - 1
  if q &&& prev = 0 ∧ q ≠ 0 then 1 else 0

def seed (n : Nat) : Nat := (n + 1) % 2^64

def advance (q run : Nat) : Nat :=
  if run ≠ 1 then 1 else if q = maxWord then q else q + 1

def inlineProbe (q : UInt64) : UInt8 :=
  if (q &&& (q - 1)) == 0 && q != 0 then 1 else 0

def inlineSeed (n : UInt64) : Nat :=
  (n + 1).toNat

def inlineAdvance (q run : UInt64) : Nat :=
  if run ≠ 1 then 1 else if q = 18446744073709551615 then q.toNat else (q + 1).toNat

-- One seed has already been removed. A missing tail is the ordered
-- fallback. A present but empty tail is the last seed of a posting.
structure Outcome where
  lookup : Bool
  run : Nat
  rest : List Bytes
  next : Nat

def visit (q : Nat) (tail : Option (List Bytes)) (group : Option Posting) : Except Nat Outcome :=
  let xs := tail.getD []
  if xs.isEmpty then .ok ⟨false, 1, xs, q⟩ else
    let lookup := probe q != 0
    match (if lookup then group else none) with
    | none => .ok ⟨lookup, 1, xs, advance q 1⟩
    | some posting =>
      let (hits, rest) := countedTail posting xs
      match hits with
      | .error e => .error e
      | .ok n =>
        let run := seed n
        .ok ⟨lookup, run, rest, advance q run⟩

end Kasumi.GroupSchedule.Source
