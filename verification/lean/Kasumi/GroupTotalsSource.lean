-- Checked against the mixed string bins, run admission and alias updates.
import Kasumi.GroupSample
import Kasumi.GroupHistogram

namespace Kasumi.GroupTotals.Source
open GroupHistogram.Source (checkedMerge fastIncrement)

-- The ordered dictionary supplies slots 0..63. Missing and null have
-- distinct slots 64 and 65. None means the value bypasses the bins.
abbrev Slot := Fin 66
abbrev Bins := Slot → Nat

def defer (ranked : Bool) (i : Slot) (n : Nat) : Bool :=
  (ranked && i.val < 64) || n > 1

def pending (ranked : Bool) (i : Slot) (n : Nat) : Nat :=
  if ranked && i.val < 64 then n else if n > 0 then n - 1 else 0

def record (ranked : Bool) (bins : Bins) : Option Slot → Bins × Bool
  | none => (bins, false)
  | some i =>
    let n := fastIncrement (bins i)
    (fun j => if j = i then n else bins j, defer ranked i n)

-- For each known slot, count the direct admissions requested by the
-- record decision. Unknown values have no corresponding bin.
def walk (ranked : Bool) (bins : Bins) : List (Option Slot) → Bins × Bins
  | [] => (bins, fun _ => 0)
  | x :: xs =>
    let (next, deferred) := record ranked bins x
    let (out, direct) := walk ranked next xs
    (out, fun i => (if x = some i ∧ !deferred then 1 else 0) + direct i)

-- The flag is the "count overflow" error. The returned list records the
-- caller's mutable slice at return, including any unvisited suffix.
def addCount (n : Nat) : List Nat → List Nat × Bool
  | [] => ([], false)
  | count :: counts =>
    match checkedMerge count n with
    | none => (count :: counts, true)
    | some total =>
      let (rest, failed) := addCount n counts
      (total :: rest, failed)

end Kasumi.GroupTotals.Source
