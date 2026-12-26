-- Checked against Structured::candidates, complement, the Makoto posting
-- decisions, generated arithmetic and native feature bindings.
import Kasumi.GroupCandidate

namespace Kasumi.GroupBoolean.Source
open GroupCandidate.Source (Ids add)

def minus (domain excluded : Nat) : Nat :=
  if excluded > domain then 0 else domain - excluded

def half (excluded domain : Nat) : UInt8 := if excluded ≤ domain / 2 then 1 else 0

def empty (n : Nat) : UInt8 := if n = 0 then 1 else 0

def inlineMinus (u e : UInt64) : UInt64 := if e > u then 0 else u - e

def inlineHalf (e u : UInt64) : UInt8 := if e ≤ u / 2 then 1 else 0

def inlineEmpty (n : UInt64) : Bool := n == 0

structure Policy where
  swap : Nat → Nat → Bool
  walk : Nat → Bool
  reject : Nat → Nat → Bool
  subtract : Nat → Nat → Nat
  remove : Nat → Nat → Bool
  stop : Nat → Bool

def makoto : Policy where
  swap := GroupCandidate.Source.makoto.swap
  walk := GroupProbe.Source.makoto.lookup
  reject := GroupRange.Source.makoto.reject
  subtract := minus
  remove e u := half e u == 1
  stop n := empty n == 1

def rust : Policy where
  swap n k := n < k
  walk n := n != 0
  reject n cap := n > cap
  subtract u e := u - e
  remove e u := e ≤ u / 2
  stop n := n == 0

def choose (s w r m h t : Bool) : Policy where
  swap := if s then rust.swap else makoto.swap
  walk := if w then rust.walk else makoto.walk
  reject := if r then rust.reject else makoto.reject
  subtract := if m then rust.subtract else makoto.subtract
  remove := if h then rust.remove else makoto.remove
  stop := if t then rust.stop else makoto.stop

inductive Failure where
  | cancelled
  | budget
  | host (code : Nat)

abbrev Result := Except Failure Ids
abbrev Poll := Nat → Bool

-- The poll precedes each insertion, removal or membership test.
def visit (step : Ids → Nat → Ids) (poll : Poll) (i : Nat) (ids : Ids) : Ids → Result
  | [] => .ok ids
  | x :: xs =>
    if poll i then visit step poll (i + 1) (step ids x) xs
    else .error .cancelled

def bases (d : Policy) (ids other : Ids) : Ids × Ids :=
  if d.swap ids.length other.length then (other, ids) else (ids, other)

def combine (d : Policy) (cap : Nat) (poll : Poll) (shared : Bool) (ids other : Ids) : Result :=
  let (base, rest) := bases d ids other
  let work := if d.walk rest.length && !shared then rest else []
  match visit (fun acc x => add x acc) poll 0 base work with
  | .error e => .error e
  | .ok out => if d.reject out.length cap then .error .budget else .ok out

-- Every disjunct sees the original domain. Its result and cancellation
-- outcomes are supplied by the host. Root sharing depends on the accumulator.
structure Branch where
  child : Result
  shared : Ids → Bool
  poll : Poll

def disjoin (d : Policy) (cap : Nat) (ids : Ids) : List Branch → Result
  | [] => .ok ids
  | b :: bs =>
    match b.child with
    | .error e => .error e
    | .ok other =>
      match combine d cap b.poll (b.shared ids) ids other with
      | .error e => .error e
      | .ok out => disjoin d cap out bs

-- These child calls are already in the order selected by conjunct_order.
def narrow (d : Policy) (ids : Ids) : List (Ids → Result) → Result
  | [] => .ok ids
  | child :: rest =>
    match child ids with
    | .error e => .error e
    | .ok next => if d.stop next.length then .ok next else narrow d next rest

def retain (excluded acc : Ids) (x : Nat) : Ids :=
  if x ∈ excluded then acc else acc ++ [x]

def complement (d : Policy) (poll : Poll) (domain excluded : Ids) : Result :=
  if d.remove excluded.length domain.length then visit List.erase poll 0 domain excluded
  else visit (retain excluded) poll 0 [] domain

-- A missing child denotes the canonical Not(All), which never recurses.
def negate (d : Policy) (cap : Nat) (poll : Poll) (domain : Ids) : Option Result → Result
  | none => .ok []
  | some (.error e) => .error e
  | some (.ok excluded) =>
    if d.reject (d.subtract domain.length excluded.length) cap then .error .budget
    else complement d poll domain excluded

-- Earlier scan and two-index shortcuts, including their failures, are
-- supplied at the branch boundary. No Boolean decision runs before entry.
inductive Plan where
  | shortcut (value : Result)
  | andThen (order : List (Ids → Result))
  | orElse (children : List Branch)
  | neg (child : Option Result) (poll : Poll)

def candidates (d : Policy) (alive : Bool) (cap : Nat) (domain : Ids) (plan : Plan) : Result :=
  if alive then
    match plan with
    | .shortcut value => value
    | .andThen order => narrow d domain order
    | .orElse children => disjoin d cap [] children
    | .neg child poll => negate d cap poll domain child
  else .error .cancelled

end Kasumi.GroupBoolean.Source
