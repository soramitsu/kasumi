-- Checked against Structured::estimate, the seven card selectors, the
-- sparse and posting operations and the generated inline bindings.
import Kasumi.GroupEstimateSource
import Kasumi.GroupBooleanSource

namespace Kasumi.GroupCard.Source
open GroupCutoff.Source (maxWord)

def minimum (a b : Nat) : Nat := if a < b then a else b

def existence (wanted resident : UInt8) : UInt8 :=
  if wanted != 0 then 0 else if resident != 0 then 1 else 2

def inlineMinimum (a b : UInt64) : Nat := (min a b).toNat

def inlineExistence (w r : UInt8) : UInt8 :=
  if w != 0 then 0 else 2 - (r != 0).toUInt8

def flags (w r : Bool) : UInt8 :=
  if w then 0 else if r then 1 else 2

structure Policy where
  best : Nat → Nat → Nat
  sum : Nat → UInt64 → Nat
  cap : Nat → Nat → Nat
  list : Nat → UInt64 → Nat
  route : Bool → Bool → UInt8
  missing : Nat → Nat → Nat
  absent : Nat → Nat → Nat

def makoto : Policy where
  best := minimum
  sum := GroupEstimate.Source.makoto.add
  cap := minimum
  list := GroupEstimate.Source.makoto.add
  route := flags
  missing := minimum
  absent := GroupBoolean.Source.minus

def rust : Policy where
  best := min
  sum n k := min maxWord (n + k.toNat)
  cap := min
  list n k := min maxWord (n + k.toNat)
  route w r := if w then 0 else if r then 1 else 2
  missing := min
  absent u p := u - p

def choose (mask : UInt8) : Policy where
  best := if mask &&& 1 == 0 then makoto.best else rust.best
  sum := if mask &&& 2 == 0 then makoto.sum else rust.sum
  cap := if mask &&& 4 == 0 then makoto.cap else rust.cap
  list := if mask &&& 8 == 0 then makoto.list else rust.list
  route := if mask &&& 16 == 0 then makoto.route else rust.route
  missing := if mask &&& 32 == 0 then makoto.missing else rust.missing
  absent := if mask &&& 64 == 0 then makoto.absent else rust.absent

-- Each input is one child estimate or scalar lookup in source order.
-- None denotes an unknown child estimate, but an absent posting in IN.
-- Natural tags distinguish errors. The consumed prefix includes a failing
-- child or lookup. For Exists, visited counts missing-key lookups.
abbrev Input := Except Nat (Option UInt64)
structure Result where
  visited : Nat
  outcome : Except Nat (Option Nat)

def keep (d : Policy) (best : Option Nat) : Option UInt64 → Option Nat
  | none => best
  | some k => some (best.elim k.toNat (fun n => d.best n k.toNat))

def conjunction (d : Policy) (i : Nat) (best : Option Nat) : List Input → Result
  | [] => ⟨i, .ok best⟩
  | .error e :: _ => ⟨i + 1, .error e⟩
  | .ok k :: ks => conjunction d (i + 1) (keep d best k) ks

def disjunction (d : Policy) (u i n : Nat) : List Input → Result
  | [] => ⟨i, .ok (some (d.cap n u))⟩
  | .error e :: _ => ⟨i + 1, .error e⟩
  | .ok none :: _ => ⟨i + 1, .ok none⟩
  | .ok (some k) :: ks => disjunction d u (i + 1) (d.sum n k) ks

def inList (d : Policy) (i n : Nat) : List Input → Result
  | [] => ⟨i, .ok (some n)⟩
  | .error e :: _ => ⟨i + 1, .error e⟩
  | .ok k :: ks => inList d (i + 1) (d.list n (k.getD 0)) ks

def existsTest (d : Policy) (u : Nat) (w r : Bool) (p : UInt64) (m : Option UInt64) : Result :=
  match d.route w r with
  | 0 => ⟨0, .ok (some p.toNat)⟩
  | 1 => ⟨1, .ok (some (d.missing (m.getD 0).toNat u))⟩
  | _ => ⟨0, .ok (some (d.absent u p.toNat))⟩

inductive Test where
  | eqOrContains (value : Input)
  | values (lookups : List Input)
  | existsKey (wanted : Bool) (present : UInt64) (missing : Option UInt64)

inductive Plan where
  | all
  | negated (isAll : Bool)
  | andNode (children : List Input)
  | orNode (children : List Input)
  | leaf (indexed : Bool) (test : Test)

def estimate (d : Policy) (u : UInt64) (r : Bool) : Plan → Result
  | .all => ⟨0, .ok (some u.toNat)⟩
  | .negated isAll => ⟨0, .ok (if isAll then some 0 else none)⟩
  | .andNode children => conjunction d 0 none children
  | .orNode children => disjunction d u.toNat 0 0 children
  | .leaf false _ => ⟨0, .ok none⟩
  | .leaf true (.eqOrContains (.error e)) => ⟨1, .error e⟩
  | .leaf true (.eqOrContains (.ok k)) => ⟨1, .ok (some (k.getD 0).toNat)⟩
  | .leaf true (.values lookups) => inList d 0 0 lookups
  | .leaf true (.existsKey w p m) => existsTest d u.toNat w r p m

end Kasumi.GroupCard.Source
