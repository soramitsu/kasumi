-- Checked against FieldIndex::candidates, visit_intersection, the Makoto
-- word operations and the generated native bindings.
import Kasumi.GroupRange

namespace Kasumi.GroupCandidate.Source
open GroupCutoff.Source (maxWord)

def estimate (n k u : Nat) : Nat :=
  let sum := GroupRange.Source.rows n k
  if sum > u then u else sum

def replace (n k : Nat) : UInt8 := if n < k then 1 else 0

def inlineEstimate (n k u : UInt64) : Nat :=
  let sum := GroupHistogram.Source.inlineMerge n k
  if sum > u.toNat then u.toNat else sum

def inlineReplace (n k : UInt64) : Bool := n < k

structure Policy where
  bound : Nat → Nat → Nat → Nat
  swap : Nat → Nat → Bool
  left : Nat → Nat → Bool
  reject : Nat → Nat → Bool

def makoto : Policy where
  bound := estimate
  swap n k := replace n k == 1
  left := GroupProbe.Source.makoto.decline
  reject := GroupRange.Source.makoto.reject

def rust : Policy where
  bound n k u := min (min maxWord (n + k)) u
  swap n k := n < k
  left k u := k ≤ u
  reject n cap := n > cap

-- Each test selector can request just one of the four reference decisions.
def choose (useBound useSwap useLeft useReject : Bool) : Policy where
  bound := if useBound then rust.bound else makoto.bound
  swap := if useSwap then rust.swap else makoto.swap
  left := if useLeft then rust.left else makoto.left
  reject := if useReject then rust.reject else makoto.reject

-- A document is represented by its rank in the ID order. Lists represent
-- finite sets extensionally, with an increasing order for cursor inputs.
abbrev Ids := List Nat

inductive Failure where
  | cancelled
  | budget
  | workspace (code : Nat)

abbrev Result := Except Failure Ids

def add (x : Nat) (ids : Ids) : Ids := if x ∈ ids then ids else x :: ids

def finish (d : Policy) (cap : Nat) (ids : Ids) : Result :=
  if d.reject ids.length cap then .error .budget else .ok ids

def one (d : Policy) (cap : Nat) (whole : Bool) (domain ids : Ids) (id : Nat) : Result :=
  finish d cap (if whole || id ∈ domain then add id ids else ids)

-- Each event takes one cancellation poll. A miss inserts nothing. Only
-- subset and absence walks charge after every hit.
abbrev Events := List (Option Nat)

def walk (d : Policy) (cap : Option Nat) (poll : Nat → Bool) (i : Nat) (ids : Ids) :
    Events → Result
  | [] => .ok ids
  | e :: es =>
    if poll i then
      match e with
      | none => walk d cap poll (i + 1) ids es
      | some x =>
        let next := add x ids
        if cap.any (d.reject next.length) then .error .budget
        else walk d cap poll (i + 1) next es
    else .error .cancelled

def sources (d : Policy) (ids posting : Ids) : Ids × Ids :=
  if d.swap ids.length posting.length then (posting, ids) else (ids, posting)

def union (d : Policy) (cap u : Nat) (poll : Nat → Bool) (ids posting : Ids) : Result :=
  if d.reject (d.bound ids.length posting.length u) cap then .error .budget
  else
    let (base, rest) := sources d ids posting
    match walk d none poll 0 base (rest.map some) with
    | .error e => .error e
    | .ok out => finish d cap out

def sides (d : Policy) (posting domain : Ids) : Ids × Ids :=
  if d.left posting.length domain.length then (posting, domain) else (domain, posting)

def probes (left right : Ids) : Events :=
  left.map (fun x => if x ∈ right then some x else none)

-- One event per comparison of live cursor heads. Equality emits the
-- left owner and advances both cursors.
def merge : Ids → Ids → Events
  | [], _ | _, [] => []
  | x :: xs, y :: ys =>
    if x < y then none :: merge xs (y :: ys)
    else if y < x then none :: merge (x :: xs) ys
    else some x :: merge xs ys
termination_by xs ys => xs.length + ys.length

inductive Space where
  | admitted
  | exhausted
  | failed (code : Nat)

def intersect (d : Policy) (cap : Nat) (poll : Nat → Bool) (wantMerge : Bool) (space : Space)
    (ids left right : Ids) : Result :=
  if wantMerge then
    match space with
    | .admitted => walk d (some cap) poll 0 ids (merge left right)
    | .failed e => .error (.workspace e)
    | .exhausted =>
      if poll 0 then walk d (some cap) poll 1 ids (probes left right)
      else .error .cancelled
  else walk d (some cap) poll 0 ids (probes left right)

def subset (d : Policy) (cap : Nat) (poll : Nat → Bool)
    (cost : Nat → Nat → Bool) (space : Space) (ids posting domain : Ids) : Result :=
  let (left, right) := sides d posting domain
  intersect d cap poll (cost left.length right.length) space ids left right

-- Nonresident universes may contain IDs absent from the entire index.
def absent (d : Policy) (cap : Nat) (poll : Nat → Bool) (domain present : Ids) : Result :=
  walk d (some cap) poll 0 []
    (domain.map (fun x => if x ∈ present then none else some x))

-- Inputs to successive invocations of the add callback. The surrounding
-- traversal supplies posting order, poll results, and workspace decisions.
inductive Posting where
  | single (id : Nat)
  | many (owners : Ids) (poll : Nat → Bool) (space : Space)

def applyPosting (d : Policy) (cap : Nat) (domain : Ids) (whole : Bool)
    (cost : Nat → Nat → Bool) (ids : Ids) : Posting → Result
  | .single x => one d cap whole domain ids x
  | .many owners poll space =>
    if whole then union d cap domain.length poll ids owners
    else subset d cap poll cost space ids owners domain

def collect (d : Policy) (cap : Nat) (domain : Ids) (whole : Bool)
    (cost : Nat → Nat → Bool) (ps : List Posting) : Result :=
  ps.foldlM (applyPosting d cap domain whole cost) []

end Kasumi.GroupCandidate.Source
