import Kasumi.JointFold

/-! Second independent check of milestone 61. A concrete table shows that the hypotheses of the
theorems can hold together, and concrete results show what the contracts leave open. -/

open Kasumi.Joint
namespace JointCheck

/-- Two rows, and two classes in use. Class 0 has the larger key. -/
def s : Counts where
  rows := 2
  cell r c := if r = 0 ∧ c = 0 then 1 else if r = 1 ∧ c = 1 then 2 else 0
  total c := if c = 0 then 1 else if c = 1 then 2 else 0

def t : Table where
  len := 18
  word k := if k = 0 ∨ k = 8 then 1 else if k = 10 ∨ k = 17 then 2 else 0
  total := s.total
  rank k := if k = 0 then 1 else if k = 1 then 0 else 8

def key (c : Nat) : Nat := if c = 0 then 5 else if c = 1 then 3 else if c = 2 then 4 else 100 + c

instance (len row : Nat) : Decidable (has len row) := inferInstanceAs (Decidable (_ ∧ _))

abbrev less : Nat → Nat → Prop := fun a b => a < b

theorem order : Order less := ⟨fun a => Nat.lt_irrefl a, fun _ _ _ => Nat.lt_trans, fun a b => by
  show a = b ∨ a < b ∨ b < a; omega⟩

theorem valid : s.Valid := ⟨by decide, by decide⟩

theorem holds : Holds t s := by
  have cell : ∀ r, r < 2 → ∀ c, c < 8 → t.word (9 * r + c) = s.cell r c := by decide
  exact ⟨rfl, by decide, fun r c hr hc => cell r hr c hc, by decide, by decide⟩

theorem ranked : Ranked less key t.total t.rank [1, 0] := by
  refine ⟨by decide, by decide, ?_⟩
  intro c
  constructor
  · intro h
    have : c = 1 ∨ c = 0 := by simpa using h
    rcases this with rfl | rfl <;> decide
  · rintro ⟨hc, h⟩
    have all : ∀ c, c < 8 → t.total c ≠ 0 → c ∈ [1, 0] := by decide
    exact all c hc h

/-! A new class between the two. The right place is 1. -/

example : place less key 2 [1, 0] = 1 := by decide

/-- The words and totals after one more document in row 0 and class 2, with given ranks. -/
def added (ranks : List Nat) : Table where
  len := 18
  word k := if k = 2 then 1 else if k = 8 then 2 else t.word k
  total c := if c = 2 then 1 else t.total c
  rank k := ranks.getD k 8

theorem add_at (at_ : Nat) (h : at_ < 3) :
    Add t (added ([1, 0].insertIdx at_ 2)) 0 2 at_ 3 := by
  have can : addable t 0 2 at_ := by
    refine ⟨by decide, by decide, .inr ⟨by omega, by decide⟩⟩
  have words : ∀ k, k < t.len → k ≠ 9 * 0 + 2 → k ≠ 9 * 0 + 8 → (added [1, 2, 0]).word k = t.word k := by decide
  have totals : ∀ k, k < 8 → k ≠ 2 → (added [1, 2, 0]).total k = t.total k := by decide
  have after : ∀ a, a < 3 → ∀ k, k < 8 → a < k → (added ([1, 0].insertIdx a 2)).rank k = t.rank (k - 1) := by decide
  have before : ∀ a, a < 3 → ∀ k, k < a → (added ([1, 0].insertIdx a 2)).rank k = t.rank k := by decide
  have here : ∀ a, a < 3 → (added ([1, 0].insertIdx a 2)).rank a = 2 := by decide
  exact ⟨rfl, fun no => absurd can no, fun _ => (by decide : 3 = if t.total 2 = 0 then 3 else 1),
    fun _ => (by decide : (added []).word 2 = plus (t.word 2) 1), fun _ => (by decide : (added []).word 8 = plus (t.word 8) 1),
    fun _ => words, fun _ => (by decide : (added []).total 2 = plus (t.total 2) 1), fun _ => totals, (by intro h; cases h),
    fun _ => before at_ h, fun _ => here at_ h, fun _ k less small => after at_ h k small less⟩

/-- The hypotheses of the theorems on `add` hold together, and the theorems apply. -/
example : Holds (added [1, 2, 0]) (s.insert 0 2) ∧ Ranked less key (added [1, 2, 0]).total (added [1, 2, 0]).rank [1, 2, 0] := by
  have a : Add t (added [1, 2, 0]) 0 2 1 3 := add_at 1 (by decide)
  refine ⟨(add_holds holds valid (by decide) (by decide) (by decide) (fun _ => by decide) a).1, ?_⟩
  have := (add_ranked (key := key) (old := key) order ranked (by decide) (by decide) (fun _ _ => rfl) (by decide)
    (by decide) (a : Add t _ 0 2 (place less key 2 [1, 0]) 3) (by decide)).2
  exact this

/-- A wrong rank satisfies the contract of `add` and all of `Holds`, but the ranks are then
those of no sorted list. -/
example : Add t (added [2, 1, 0]) 0 2 0 3 ∧ Holds (added [2, 1, 0]) (s.insert 0 2) ∧
    ∀ l, ¬ Ranked less key (added [2, 1, 0]).total (added [2, 1, 0]).rank l := by
  have a : Add t (added [2, 1, 0]) 0 2 0 3 := add_at 0 (by decide)
  refine ⟨a, (add_holds holds valid (by decide) (by decide) (by decide) (fun _ => by decide) a).1, ?_⟩
  intro l h
  have zero := h.rank 0 (by decide)
  have one := h.rank 1 (by decide)
  match l, h, zero, one with
  | [], _, zero, _ => exact absurd zero (by decide)
  | [_], _, _, one => exact absurd one (by simp [added])
  | a :: b :: l, h, zero, one =>
    have ha : 2 = a := by simpa [added] using zero
    have hb : 1 = b := by simpa [added] using one
    subst ha hb
    have := (List.pairwise_cons.mp h.sorted).1 1 (by simp)
    exact absurd this (by decide)

/-! What `Load`, `Open` and `Close` of the Lean file leave open. The contracts of the package have a
clause for a refusal (`!result ==> table@ == old(table)@`), and `close` keeps its last row. -/

def broken : Table := { t with word := fun _ => 7 }

example : Load (fun _ => 0) 7 t broken False ∧ ¬ broken.words t :=
  ⟨⟨rfl, by decide, fun h => h.elim, fun h => h.elim⟩, fun h => absurd (h.2 0 (by decide)) (by decide)⟩

example : Open t broken 5 False ∧ ¬ broken.words t :=
  ⟨⟨rfl, by decide, fun h => h.elim, fun h => h.elim, fun h => h.elim⟩,
    fun h => absurd (h.2 0 (by decide)) (by decide)⟩

example : Close t broken 5 False ∧ ¬ broken.words t :=
  ⟨⟨rfl, by decide, fun h => h.elim, fun h => h.elim⟩, fun h => absurd (h.2 0 (by decide)) (by decide)⟩

/-- `Close` says nothing about the last row, which the host drops. -/
def closed : Table := { t with word := fun k => if k < 9 then t.word (k + 9) else 7 }

example : Close t closed 0 True ∧ closed.word 17 ≠ t.word 17 := by
  refine ⟨⟨rfl, by decide, fun _ k hk => by omega, fun _ => ?_⟩, by decide⟩
  have all : ∀ k, k < t.len - 9 → closed.word k = t.word (k + 9) := by decide
  exact fun k _ hk => all k hk

/-! The folds. Both rows are selected, and Rust visits the lowest first. -/

theorem members : Members [0, 1] 3 := by
  refine ⟨by decide, fun i => ?_⟩
  by_cases h : i < 2
  · have all : ∀ i, i < 2 → (i ∈ [0, 1] ↔ Nat.testBit 3 i = true) := by decide
    exact all i h
  · have small : Nat.testBit 3 i = false := Nat.testBit_lt_two_pow (Nat.lt_of_lt_of_le (by decide : 3 < 2 ^ 2)
      (Nat.pow_le_pow_right (by decide) (by omega)))
    simp [small]; omega

/-- With two checks both folds finish, and with one check both stop. -/
example : (fold (rowStep t) (visits 64 3) 2 fun _ => 0).map (settle t.rank 2) =
      (fold (rustRow s t.rank 2) [0, 1] 2 fun _ => 0).map summed ∧
    ((fold (rustRow s t.rank 2) [0, 1] 2 fun _ => 0).map fun b => (b 0, b 1, b 2)) = some (2, 1, 0) ∧
    (fold (rowStep t) (visits 64 3) 1 fun _ => 0).isNone ∧
    (fold (rustRow s t.rank 2) [0, 1] 1 fun _ => 0).isNone := by
  refine ⟨rows_rust order holds valid ranked (by decide) (by decide) members 2, by decide, by decide, by decide⟩

example : fold (classStep t) (visits 64 3) 2 (fun _ => 0, 0) =
    (fold (rustClass s) [0, 1] 2 fun _ => 0).map summed :=
  classes_rust holds valid (by decide) members 2

/-- The port visits the highest first. The state after one check differs from that of Rust. -/
example : visits 64 3 = [1, 0] := by decide

end JointCheck

#print axioms load_holds
#print axioms add_holds
#print axioms remove_holds
#print axioms shift_holds
#print axioms open_holds
#print axioms close_holds
#print axioms rebuild_rust
#print axioms place_first
#print axioms add_ranked
#print axioms add_same
#print axioms remove_ranked
#print axioms sorted_unique
#print axioms highest_spec
#print axioms visits_spec
#print axioms others_spec
#print axioms rows_rust
#print axioms classes_rust
