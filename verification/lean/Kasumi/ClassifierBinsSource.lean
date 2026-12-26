-- Checked against the single and paired classifier and their prefix and tail loops.
import Kasumi.GroupHistogram
namespace Kasumi.ClassifierBins.Source
open GroupHistogram.Source

-- One observation per candidate. A failed lookahead leaves the candidate
-- in the iterator. Cancellation aborts before advancing either iterator.
def shared : List (Except Nat Bool) → Except Nat Nat
  | [] | .ok false :: _ => .ok 0
  | .error e :: _ => .error e
  | .ok true :: xs => (shared xs).map Nat.succ

-- Both matched-ID loops check cancellation before the membership test.
-- Retain the unconsumed iterator even on error. A prefix observation
-- includes the host's lookahead result for this occurrence.
def matched {α : Type} (probe : α → Except Nat Bool) (step : Nat → Nat) (count : Nat) :
    List α → Except Nat Nat × List α
  | [] => (.ok count, [])
  | x :: xs =>
    match probe x with
    | .error e => (.error e, x :: xs)
    | .ok false => (.ok count, x :: xs)
    | .ok true => matched probe step (step count) xs

abbrev Arithmetic := Nat → Nat → Nat
abbrev Order := Slot → Slot
abbrev Probe := Except Nat (Order → Option Slot)

def write (op : Arithmetic) (bins : Bins) (hit : Slot) (n : Nat) : Bins :=
  fun i => if i = hit then op (bins i) n else bins i

def swap (order : Order) (hit : Slot) : Order :=
  fun i => if i = 0 then order hit else if i = hit then order 0 else order i

-- A hit is an index in the current probe order. The residual, when
-- available, is the final position in that order, even after a swap.
def remaining (op : Arithmetic) (last : Option Slot) (order : Order) (bins : Bins) :
    List Probe → Except Nat Bins
  | [] => .ok bins
  | .error e :: _ => .error e
  | .ok probe :: xs =>
    match (probe order).or last with
    | none => remaining op last order bins xs
    | some i => remaining op last (swap order i) (write op bins (order i) 1) xs

def single (op : Arithmetic) (slot : Slot) (n : Nat) (last : Option Slot)
    (xs : List Probe) : Except Nat Bins :=
  remaining op last id (write op (fun _ => 0) slot n) xs

def paired (op : Arithmetic) (a b : Slot) (m n : Nat) (last : Option Slot)
    (xs : List Probe) : Except Nat Bins :=
  remaining op last id (write op (write op (fun _ => 0) a m) b n) xs

end Kasumi.ClassifierBins.Source
