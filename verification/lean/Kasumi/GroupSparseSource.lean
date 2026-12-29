-- Checked against Makoto sparse, the generated inline functions,
-- structured/sparse.rs and Structured::sparse_run_postings.
import Std

namespace Kasumi.GroupSparse.Source

def cutoff (size : Nat) : Nat :=
  if size % 8 = 0 then size / 8 else size / 8 + 1
def single (rows limit : Nat) : UInt8 := if rows ≥ 2 ∧ rows < limit then 1 else 0
def below (rows limit : Nat) : UInt8 := if rows < limit then 1 else 0
def multiple (values rows : Nat) : UInt8 :=
  if values ≠ 0 ∧ values ≤ rows / 2 then 1 else 0

def inlineCutoff (size : UInt64) : UInt64 :=
  if size % 8 == 0 then size / 8 else size / 8 + 1
def inlineSingle (rows limit : UInt64) : UInt8 :=
  if rows ≥ 2 && rows < limit then 1 else 0
def inlineBelow (rows limit : UInt64) : Bool := rows < limit
def inlineMultiple (values rows : UInt64) : UInt8 :=
  if values != 0 && values ≤ rows / 2 then 1 else 0

structure Decisions where
  limit : Nat → Nat
  one : Nat → Nat → Bool
  more : Nat → Nat → Bool
  accept : Nat → Nat → Bool

def makoto : Decisions where
  limit := cutoff
  one n k := single n k == 1
  more n k := below n k == 1
  accept v n := multiple v n == 1

def rust : Decisions where
  limit n := (n + 7) / 8
  one n k := n ≥ 2 && n < k
  more n k := n < k
  accept v n := !(v == 0 || v > n / 2)

inductive Outcome where
  | fallback
  | cancelled (prior : Nat)
  | overCap (prior rows : Nat)
  | accepted (rows : Nat)

-- Lengths of the ordered scalar postings after range and workspace
-- setup. The same step visits the retained page and the remaining keys.
-- poll i is the check just before the posting with zero-based index i.
def walk (d : Decisions) (limit cap : Nat) (poll : Nat → Bool)
    (values rows : Nat) : List Nat → Outcome
  | [] => if d.accept values rows then .accepted rows else .fallback
  | n :: ns =>
    if poll values then
      let total := rows + n
      if total > cap then .overCap values total
      else if d.more total limit then walk d limit cap poll (values + 1) total ns
      else .fallback
    else .cancelled values

def select (d : Decisions) (size cap : Nat) (poll : Nat → Bool)
    (lengths : List Nat) : Outcome :=
  let limit := d.limit size
  match lengths with
  | [] => .fallback
  | [n] =>
    if poll 0 then
      if n > cap then .overCap 0 n
      else if d.one n limit then .accepted n
      else .fallback
    else .cancelled 0
  | _ :: _ :: _ => walk d limit cap poll 0 0 lengths

end Kasumi.GroupSparse.Source
