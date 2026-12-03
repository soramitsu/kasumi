import Kasumi.UniqueKeys
import Kasumi.UniqueIndexSource

namespace Kasumi.UniqueClaims
open UniqueRelease

/-- Rust inserts an occupied marker with an empty ID set in the private
validation tree. Subsequent claims inspect only key presence. -/
def occupy (p : Posting) (key : String) : Posting :=
  fun k => if k = key then some [] else p k

def insertKeys (p : Posting) : List String → Option Posting
  | [] => some p
  | key :: rest => if (p key).isSome then none else insertKeys (occupy p key) rest

/-- The second visit traverses the same immutable delta view as the first.
Raw-unchanged values and absent scalar keys never insert. -/
def insertRows (p : Posting) : List Delta → Option Posting
  | [] => some p
  | d :: rest =>
    if d.unchanged then insertRows p rest
    else match d.newKey with
      | none => insertRows p rest
      | some key => if UniqueIndex.Source.claimConflicts (p key).isSome then none else insertRows (occupy p key) rest

theorem insert_projection (p : Posting) (xs : List Delta) :
    insertRows p xs = insertKeys p (UniqueKeys.claims xs) := by
  induction xs generalizing p with
  | nil => rfl
  | cons d rest ih =>
    cases f : d.unchanged <;> cases k : d.newKey <;>
      simp [insertRows,insertKeys,UniqueIndex.Source.claimConflicts,UniqueKeys.claims,f,k,ih]

private theorem marked {p : Posting} {k y : String} :
    occupy p k y = none ↔ y ≠ k ∧ p y = none := by
  by_cases h : y = k <;> simp [occupy,h]

/-- A private claim pass succeeds iff all arriving keys are distinct and
vacant in the tree presented to that pass. This also covers occupied empty
markers written earlier in the same batch. -/
theorem insert_exact (p : Posting) (ks : List String) :
    (insertKeys p ks).isSome = true ↔ ks.Nodup ∧ ∀ k ∈ ks, p k = none := by
  induction ks generalizing p with
  | nil => simp [insertKeys]
  | cons k ks ih =>
    cases head : p k with
    | some owners => simp [insertKeys,head]
    | none =>
      simp only [insertKeys,head,Option.isSome_none,Bool.false_eq_true,if_false,ih,marked,
        List.nodup_cons,List.forall_mem_cons,true_and]
      grind

end Kasumi.UniqueClaims
