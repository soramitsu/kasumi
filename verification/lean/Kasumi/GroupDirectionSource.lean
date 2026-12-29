-- Checked against CountRank::from_order, the sort decisions and rank_groups.
import Std
namespace Kasumi.GroupDirection.Source

-- The only group column is scalar. Every value sort refers to the same
-- document count, so neither the slot nor the count alias affects a comparison.
inductive Key where
  | group (reverse : Bool)
  | value (reverse : Bool)

def encode : Option Key → UInt8 × UInt8
  | none => (0, 0)
  | some (.group d) => (1, if d then 1 else 0)
  | some (.value d) => (2, if d then 1 else 0)

def lead (kind desc : UInt8) : UInt8 :=
  if kind ≠ 2 then 0 else if desc = 1 then 2 else 1

def tie (kind desc : UInt8) : UInt8 :=
  if kind = 2 then 0 else if kind = 1 ∧ desc = 1 then 2 else 1

def inlineLead (kind desc : UInt8) : UInt8 :=
  if kind != 2 then 0 else if desc == 1 then 2 else 1

def inlineTie (kind desc : UInt8) : UInt8 :=
  match kind, desc with
  | 2, _ => 0
  | 1, 1 => 2
  | _, _ => 1

def decode (code : UInt8) : Option Bool :=
  if code = 0 then none else some (code == 2)

def step (f : UInt8 → UInt8 → UInt8) (key : Option Key) : Option Bool :=
  let (kind, desc) := encode key
  decode (f kind desc)

def ties : List Key → Option Bool
  | [] => step tie none
  | k :: ks => (step tie (some k)).orElse fun _ => ties ks

def resolve (keys : List Key) : Option (Bool × Bool) := do
  let descending ← step lead keys.head?
  let reverse ← ties keys.tail
  return (descending, reverse)

def firstGroup : List Key → Bool
  | [] => false
  | .value _ :: ks => firstGroup ks
  | .group d :: _ => d

def rust : List Key → Option (Bool × Bool)
  | .value d :: ks => some (d, firstGroup ks)
  | _ => none

def rankable (bound budget possible limit : Nat) : UInt8 :=
  if bound ≤ budget ∧ limit < possible then 1 else 0

def inlineRankable (bound budget possible limit : UInt64) : UInt8 :=
  if (if bound ≤ budget then decide (limit < possible) else false) then 1 else 0

def fromOrder (bound budget possible : Nat) (limit : Option Nat) (keys : List Key) :
    Option (Nat × Bool × Bool) := do
  let n ← limit
  if rankable bound budget possible n = 1 then
    return (n, ← resolve keys)
  else none

def directed (reverse : Bool) (ord : Ordering) : Ordering :=
  if reverse then ord.swap else ord

-- count and group are the respective comparisons of the same two rows.
-- Positions break any remaining ties in ascending group order.
def compareKeys (count group : Ordering) : List Key → Ordering
  | [] => group
  | k :: ks =>
    let cmp := match k with
      | .value d => directed d count
      | .group d => directed d group
    if cmp = .eq then compareKeys count group ks else cmp

end Kasumi.GroupDirection.Source
