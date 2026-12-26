-- Checked against Structured::conjunct_order, the three policy choices,
-- the sparse Makoto operations and their generated inline implementations.
import Kasumi.GroupCardSource

namespace Kasumi.GroupConjunct.Source
open GroupCutoff.Source (maxWord)

def selectPass (range pass : UInt8) : UInt8 := if range == pass then 1 else 0

def priority (x : UInt8) (a i : Nat) (y : UInt8) (b j : Nat) : UInt8 :=
  if x < y then 0 else if x > y then 2 else
  if a < b then 0 else if a > b then 2 else
  if i < j then 0 else if i > j then 2 else 1

def predicate (range pass : UInt8) : Bool := range == pass

def inlinePass (range pass : UInt8) : UInt8 := if range == pass then 1 else 0

def inlinePriority (x : UInt8) (a i : UInt64) (y : UInt8) (b j : UInt64) : UInt8 :=
  if x < y then 0 else if x > y then 2 else
  if a < b then 0 else if a > b then 2 else
  if i < j then 0 else if i > j then 2 else 1

structure Rank where
  unknown : Bool
  size : Nat
  pos : Nat

def rank (i : Nat) (k : Option UInt64) : Rank :=
  ⟨k.isNone, (k.map UInt64.toNat).getD maxWord, i⟩

def decode (tag : UInt8) : Ordering :=
  compare tag.toNat 1

def flagOrder (a b : Rank) : Ordering :=
  letI : Ord (Nat × Nat) := lexOrd
  letI : Ord (Bool × Nat × Nat) := lexOrd
  compare (a.unknown, a.size, a.pos) (b.unknown, b.size, b.pos)

structure Policy where
  pass : Bool → Bool → Bool
  budget : Nat → Nat → Nat
  cmp : Rank → Rank → Ordering

def makoto : Policy where
  pass range pass := predicate range.toUInt8 pass.toUInt8
  budget := GroupCard.Source.minimum
  cmp := flagOrder

def rust : Policy where
  pass range pass := range == pass
  budget := min
  cmp a b := (compare a.unknown.toNat b.unknown.toNat).then
    ((compare a.size b.size).then (compare a.pos b.pos))

def choose (mask : UInt8) : Policy where
  pass := if mask &&& 1 == 0 then makoto.pass else rust.pass
  budget := if mask &&& 2 == 0 then makoto.budget else rust.budget
  cmp := if mask &&& 4 == 0 then makoto.cmp else rust.cmp

-- The range flag is true exactly for a direct range leaf. A callback
-- receives the universe, current budget and resident flag on each call.
structure Child where
  range : Bool
  estimate : UInt64 → Nat → Bool → Except Nat (Option UInt64)

abbrev Slot := Child × Nat
abbrev Call := Nat × Nat

def schedule (d : Policy) (xs : List Child) : List Slot :=
  xs.zipIdx.filter (fun s => d.pass s.1.range false) ++
  xs.zipIdx.filter (fun s => d.pass s.1.range true)

def update (d : Policy) (budget : Nat) (k : Option UInt64) : Nat :=
  k.elim budget (fun n => d.budget budget n.toNat)

structure Result where
  calls : List Call
  outcome : Except Nat (Nat × List Rank)

def walk (d : Policy) (u : UInt64) (r : Bool) (budget : Nat) : List Slot → Result
  | [] => ⟨[], .ok (budget, [])⟩
  | (child, i) :: rest =>
    match child.estimate u budget r with
    | .error e => ⟨[(i, budget)], .error e⟩
    | .ok k =>
      let t := walk d u r (update d budget k) rest
      ⟨(i, budget) :: t.calls, t.outcome.map (fun (b, rs) => (b, rank i k :: rs))⟩

-- Model sort_unstable_by by its comparator and ordered permutation contract.
abbrev Sorter := (Rank → Rank → Ordering) → List Rank → List Rank

def order (d : Policy) (sort : Sorter) (u : UInt64) (r : Bool) (xs : List Child) :
    List Call × Except Nat (List Nat) :=
  let t := walk d u r u.toNat (schedule d xs)
  (t.calls, t.outcome.map (fun (_, rs) => (sort d.cmp rs).map Rank.pos))

end Kasumi.GroupConjunct.Source
