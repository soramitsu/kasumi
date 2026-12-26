-- Checked against the coverage test and current-order probes in the classifier.
import Kasumi.ClassifierBins
namespace Kasumi.ClassifierResidual.Source
open GroupHistogram.Source

def checked (acc : Nat) : List Nat → Option Nat
  | [] => some acc
  | n :: ns =>
    match checkedMerge acc n with
    | some sum => checked sum ns
    | none => none

def limit (size total values : Nat) : Nat :=
  if size = 0 ∨ total ≠ size ∨ values = 0 then values else values - 1

def prefer (present : UInt8) (index fallback : Nat) : Nat :=
  if present = 0 then fallback else index

def inlineLimit (size total values : UInt64) : UInt64 :=
  if size == 0 || total != size || values == 0 then values else values - 1

def inlineReduced (size total values : UInt64) : Option UInt64 :=
  if size != 0 && total == size && values != 0 then some (values - 1) else none

def inlinePrefer (present : UInt8) (index fallback : UInt64) : UInt64 :=
  if present == 0 then fallback else index

def optional (index fallback : Option Nat) : Option Nat := index.or fallback

-- The decoded result of inlineReduced, proved against the scalar limit.
def reduced (s t v : Nat) : Option Nat :=
  if s ≠ 0 ∧ t = s ∧ v ≠ 0 then some (v - 1) else none

def last (resident : Option Nat) (ns : List Nat) : Option Nat :=
  match resident with
  | none | some 0 => none
  | some size =>
    let values := ns.length
    match checked 0 ns with
    | none => none
    | some total => reduced size total values

def enabled (resident : Option Nat) (ns : List Nat) : Bool := (last resident ns).isSome

def probes (residual : Option Nat) (values : Nat) : Nat :=
  (optional residual (some values)).getD values

def resolve (hit residual : Option Nat) : Option Nat :=
  optional hit residual

end Kasumi.ClassifierResidual.Source
