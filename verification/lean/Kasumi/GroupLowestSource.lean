-- Checked against Fill::whole_lowest and its two decision functions.
import Std
namespace Kasumi.GroupLowest.Source

structure Decisions where
  stop : Nat → Bool
  replace : Nat → Nat → Bool

def tagged : Decisions where
  stop cutoff := (if cutoff = 1 then 1 else 0) == 1
  replace count cutoff := (if count < cutoff then 1 else 0) == 1

def makoto : Decisions where
  stop cutoff := decide (cutoff = 1)
  replace count cutoff := decide (count < cutoff)

def rust : Decisions where
  stop cutoff := cutoff == 1
  replace count cutoff := decide (count < cutoff)

-- The count and unique scan ordinal determine the tuple comparison.
abbrev Entry := Nat × Nat

-- The heap exposes its greatest entry first. Replacing the root repairs
-- that ordering before the next peek. Failed operations are excluded.
def walk (d : Decisions) (heapify : List Entry → List Entry) :
    List Entry → List Entry → List Entry
  | [], heap => heap
  | _ :: _, [] => []
  | x :: xs, w :: ws =>
      if d.stop w.1 then w :: ws
      else if d.replace x.1 w.1 then walk d heapify xs (heapify (x :: ws))
      else walk d heapify xs (w :: ws)

def page (d : Decisions) (heapify : List Entry → List Entry) (limit : Nat) (xs : List Entry) :=
  walk d heapify (xs.drop limit) (heapify (xs.take limit))

end Kasumi.GroupLowest.Source
