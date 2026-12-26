-- Checked against CountRank::whole_prefix and the Makoto and Rust winner steps.
import Std
namespace Kasumi.GroupWinner.Source

abbrev Step := Nat → Nat → Nat → Nat → Nat × Nat

def step (winners length best limit : Nat) : Nat × Nat :=
  if length ≠ best ∨ winners ≥ limit then (winners, 0)
  else (winners + 1, if winners + 1 = limit then 1 else 0)

def rustStep (winners length best limit : Nat) : Nat × Nat :=
  if length = best then (winners + 1, if winners + 1 = limit then 1 else 0)
  else (winners, 0)

-- Input lengths are already in the requested tie order. A successful
-- return counts entries from the beginning of the current suffix.
def walk (update : Step) (best limit winners : Nat) : List Nat → Option Nat
  | [] => none
  | x :: xs =>
      let (next, stop) := update winners x best limit
      if stop = 1 then some 1
      else (walk update best limit next xs).map Nat.succ

def cap (values : Nat) := min (values / 32) 64

def probe (best limit : Nat) (xs : List Nat) : Option Nat :=
  walk step best limit 0 (xs.take (cap xs.length))

-- The generated counter retains the original limit until it fills.
abbrev Counter := Nat × Nat

def newCounter (count limit : Nat) : Option Counter :=
  if count < limit then some (count, limit) else none

def activeStep (s : Counter) (a b : Nat) : Nat × Option Counter :=
  if a = b then
    let n := s.1 + 1
    if n = s.2 then (n, none) else (n, some (n, s.2))
  else (s.1, some s)

-- A missing successor terminates the scan at the current posting.
def wholeWinners {S : Type} (advance : S → Nat → Option S) (state : S) :
    List Nat → Option Nat
  | [] => none
  | x :: xs =>
    match advance state x with
    | none => some 1
    | some next => (wholeWinners advance next xs).map Nat.succ

def rustAdvance (best limit w x : Nat) : Option Nat :=
  let (next, stop) := rustStep w x best limit
  if stop = 1 then none else some next

def activeProbe (best limit : Nat) (xs : List Nat) : Option Nat :=
  (newCounter 0 limit).bind fun s =>
    wholeWinners (fun c x => (activeStep c x best).2) s (xs.take (cap xs.length))

end Kasumi.GroupWinner.Source
