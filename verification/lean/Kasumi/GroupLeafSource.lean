-- Checked against the stored leaf callback, posting policy and ID ordering.
import Kasumi.GroupStored
import Kasumi.GroupRefill

namespace Kasumi.GroupLeaf.Source
open GroupCandidate.Source (Ids)
open GroupStored.Source (Batch Child Failure Result)

inductive Kind where
  | existsKey | equals | range | member

def tag : Kind → UInt8
  | .existsKey => 0
  | .equals => 1
  | .range => 2
  | .member => 3

def byValue (kind : UInt8) : UInt8 := if kind ≥ 2 then 1 else 0

def incomplete (available visited : UInt8) : UInt8 :=
  if available = 0 ∧ visited ≠ 0 then 1 else 0

def inlineMode (kind : UInt8) : Bool := kind ≥ 2

def inlineIncomplete (available visited : UInt8) : UInt8 :=
  let reject := if available == 0 then visited != 0 else false
  if reject then 1 else 0

-- Each recursive call removes one pair of equal bytes from the front.
abbrev Bytes := List (Fin 256)

def idTag : Bytes → Bytes → UInt8
  | [], [] => 1
  | [], _ :: _ => 0
  | _ :: _, [] => 2
  | a :: xs, b :: ys =>
    if a < b then 0 else if a > b then 2 else idTag xs ys

-- The executable loop entered with index i.
def idFrom (a b : Bytes) (i : Nat) : UInt8 :=
  if h : i < a.length ∧ i < b.length then
    if a[i]'h.1 < b[i]'h.2 then 0
    else if a[i]'h.1 > b[i]'h.2 then 2
    else idFrom a b (i + 1)
  else if i < a.length then 2 else if i < b.length then 0 else 1
termination_by a.length - i

-- The recursive functions in the Makoto contract. Its integers are
-- unbounded and can be negative.
def shorter (a b : Bytes) : Int :=
  if a.length < b.length then 0 else if a.length = b.length then 1 else 2

def order (a b : Bytes) (i stop : Int) : Int :=
  if stop ≤ i then shorter a b
  else if h : i < 0 ∨ a.length ≤ i ∨ b.length ≤ i then shorter a b
  else
    have ha : i.toNat < a.length := by omega
    have hb : i.toNat < b.length := by omega
    if a[i.toNat] < b[i.toNat] then 0
    else if a[i.toNat] > b[i.toNat] then 2
    else order a b (i + 1) stop
termination_by (stop - i).toNat

structure Policy where
  fits : Nat → Nat → Bool
  mode : Kind → Bool
  before : Nat → Nat → Bool
  corrupt : Bool → Bool → Bool

def makoto : Policy where
  fits := GroupRange.Source.makoto.allow
  mode k := byValue (tag k) == 1
  before x y := GroupRefill.Source.makoto.keep (compare x y)
  corrupt a v := incomplete a.toUInt8 v.toUInt8 == 1

def rust : Policy where
  fits size cap := size < cap
  mode k := match k with
    | .range | .member => true
    | _ => false
  before x y := x < y
  corrupt a v := !a && v

def choose (mask : UInt8) : Policy where
  fits := if mask &&& 1 == 0 then makoto.fits else rust.fits
  mode := if mask &&& 2 == 0 then makoto.mode else rust.mode
  before := if mask &&& 4 == 0 then makoto.before else rust.before
  corrupt := if mask &&& 8 == 0 then makoto.corrupt else rust.corrupt

-- One resolved field. The callback observes ID ranks in source order.
-- Reservations receive the visit index, ID and current live byte count.
structure Stream where
  kind : Kind
  rows : Ids
  poll : Nat → Bool
  reserve : Nat → Nat → Nat → Except Failure Nat
  finish : Except Failure Bool

def kept (r : Option Ids) (x : Nat) : Bool := r.all fun ids => ids.contains x

def invalid (d : Policy) (value : Bool) (held : Ids) (x : Nat) : Bool :=
  if value then held.contains x else held.max?.any fun prev => !d.before prev x

def walk (d : Policy) (s : Stream) (value : Bool) (r : Option Ids) (cap base i : Nat)
    (p : Batch) : Ids → Except Failure Batch
  | [] => .ok p
  | x :: xs =>
    if s.poll i then
      if kept r x then
        if d.fits p.ids.length cap then
          match s.reserve i x (base + p.bytes) with
          | .error e => .error e
          | .ok n =>
            if invalid d value p.ids x then .error .unordered
            else walk d s value r cap base (i + 1) ⟨x :: p.ids, p.bytes + n⟩ xs
        else .error .budget
      else walk d s value r cap base (i + 1) p xs
    else .error .cancelled

def finish (d : Policy) (visited : Bool) (p : Batch) : Except Failure Bool → Result
  | .error e => .error e
  | .ok available =>
    if d.corrupt available visited then .error .incomplete
    else if available then .ok (some p) else .ok none

-- On success every callback was reached, including any filtered rows.
def leaf (d : Policy) (s : Stream) (cap : Nat) : Child := fun r base =>
  match walk d s (d.mode s.kind) r cap base 0 ⟨[], 0⟩ s.rows with
  | .error e => .error e
  | .ok p => finish d (!s.rows.isEmpty) p s.finish

end Kasumi.GroupLeaf.Source
