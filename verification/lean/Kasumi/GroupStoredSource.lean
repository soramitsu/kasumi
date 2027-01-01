-- Checked against Structured::stored_candidates and its posting policy.
-- GroupBoolean and GroupRange check the empty and visit implementations.
import Kasumi.GroupBoolean

namespace Kasumi.GroupStored.Source
open GroupCandidate.Source (Ids)

structure Policy where
  stop : Nat → Bool
  adopt : Nat → Bool
  fits : Nat → Nat → Bool

def makoto : Policy where
  stop := GroupBoolean.Source.makoto.stop
  adopt := GroupBoolean.Source.makoto.stop
  fits := GroupRange.Source.makoto.allow

def rust : Policy where
  stop n := n == 0
  adopt n := n == 0
  fits n cap := n < cap

def choose (mask : UInt8) : Policy where
  stop := if mask &&& 1 == 0 then makoto.stop else rust.stop
  adopt := if mask &&& 2 == 0 then makoto.adopt else rust.adopt
  fits := if mask &&& 4 == 0 then makoto.fits else rust.fits

structure Batch where
  ids : Ids
  bytes : Nat

inductive Failure where
  | cancelled
  | budget
  | unordered
  | incomplete
  | host (code : Nat)

-- None requests fallback. The callback sees its restriction and the
-- additional live bytes held by its parent when the child starts.
abbrev Result := Except Failure (Option Batch)
abbrev Child := Option Ids → Nat → Result

def input (r : Option Ids) (prev : Option Batch) : Option Ids :=
  (prev.map Batch.ids).or r

def live (prev : Option Batch) : Nat := (prev.map Batch.bytes).getD 0

-- Conjuncts are supplied in the order returned by conjunct_order.
def narrow (d : Policy) (initial : Option Ids) (prev : Option Batch) : List Child → Result
  | [] => .ok prev
  | c :: cs =>
    match c (input initial prev) (live prev) with
    | .error e => .error e
    | .ok none => .ok none
    | .ok (some next) =>
      if d.stop next.ids.length then .ok (some next)
      else narrow d initial (some next) cs

structure Branch where
  child : Child
  poll : Nat → Bool
  -- Position, ID and live bytes above the baseline. On success the
  -- callback supplies the additional bytes charged by reserve_posting_id.
  reserve : Nat → Nat → Nat → Except Failure Nat

def merge (d : Policy) (cap : Nat) (b : Branch) (held i : Nat) (a : Batch) :
    Ids → Except Failure Batch
  | [] => .ok a
  | x :: xs =>
    if b.poll i then
      if x ∈ a.ids then merge d cap b held (i + 1) a xs
      else if d.fits a.ids.length cap then
        match b.reserve i x (a.bytes + held) with
        | .error e => .error e
        | .ok n => merge d cap b held (i + 1) ⟨x :: a.ids, a.bytes + n⟩ xs
      else .error .budget
    else .error .cancelled

-- Moving the posting keeps its charge. Merging holds it for the entire
-- walk and retains only the accumulator and new reservations at exit.
def combine (d : Policy) (cap : Nat) (b : Branch) (a p : Batch) : Except Failure Batch :=
  if d.adopt a.ids.length then .ok ⟨p.ids, a.bytes + p.bytes⟩
  else merge d cap b p.bytes 0 a p.ids

def disjoin (d : Policy) (cap : Nat) (initial : Option Ids) (a : Batch) :
    List Branch → Result
  | [] => .ok (some a)
  | b :: bs =>
    match b.child initial a.bytes with
    | .error e => .error e
    | .ok none => .ok none
    | .ok (some p) =>
      match combine d cap b a p with
      | .error e => .error e
      | .ok next => disjoin d cap initial next bs

inductive Plan where
  | andThen (order : Except Failure (List Child))
  | orElse (branches : List Branch)
  | leaf (child : Child)
  | unsupported

def candidates (d : Policy) (alive : Bool) (initial : Option Ids) (cap : Nat)
    (plan : Plan) : Result :=
  if alive then
    match plan with
    | .andThen (.error e) => .error e
    | .andThen (.ok cs) => narrow d initial none cs
    | .orElse [] => .ok none
    | .orElse bs => disjoin d cap initial ⟨[], 0⟩ bs
    | .leaf child => child initial 0
    | .unsupported => .ok none
  else .error .cancelled

def retained : Result → Nat
  | .ok (some p) => p.bytes
  | _ => 0

end Kasumi.GroupStored.Source
