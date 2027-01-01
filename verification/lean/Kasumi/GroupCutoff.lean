import Kasumi.GroupCutoffSource

namespace Kasumi.GroupCutoff
open Source

theorem eligible_iff (distinct matched rows : Nat) :
    eligible distinct matched rows = 1 ↔ rustEligible distinct matched rows := by
  simp [eligible, rustEligible]

/-- The charge for additional dictionaries is at most 56 steps. -/
theorem setup_fits (distinct values : Nat) (hd : distinct ≤ 8) (hv : values ≤ 8) :
    (distinct - 1) * values ≤ 56 ∧
    ((distinct - 1) * values) % (2^64) = (distinct - 1) * values := by
  have bound : (distinct - 1) * values ≤ 7 * 8 := Nat.mul_le_mul (by omega) hv
  exact ⟨bound, Nat.mod_eq_of_lt (by omega)⟩

theorem budget_eq (documents upper distinct values : Nat)
    (hd : 1 ≤ distinct ∧ distinct ≤ 8) (hv : 1 ≤ values ∧ values ≤ 8) :
    budget documents upper distinct values = rustBudget documents upper distinct values := by
  unfold budget
  rw [if_neg (by omega), (setup_fits distinct values hd.2 hv.2).2]
  unfold remaining rustBudget
  dsimp only
  repeat' first | split | omega

/-- For a positive classification estimate, the combined cost may tie
document reads, but must strictly improve on ordered intersections. -/
theorem budget_iff (documents upper distinct values estimate : Nat)
    (hd : 1 ≤ distinct ∧ distinct ≤ 8) (hv : 1 ≤ values ∧ values ≤ 8)
    (positive : estimate > 0) :
    estimate ≤ budget documents upper distinct values ↔
      estimate + (distinct - 1) * values ≤ documents ∧
      estimate + (distinct - 1) * values < upper := by
  rw [budget_eq documents upper distinct values hd hv]
  unfold rustBudget
  omega

theorem step_eq (cost charge cutoff : Nat) (fits : charge ≤ maxWord) :
    step cost charge cutoff = rustStep cost charge cutoff := by
  have add : plus cost charge = min maxWord (cost + charge) := by
    unfold plus
    split <;> omega
  simp [step, rustStep, add]

/-- The early exit makes exactly the same decision as scanning all
postings and saturating the total, even at a maximal cutoff. -/
theorem walk_iff (cutoff cost : Nat) (charges : List Nat)
    (base : cost ≤ maxWord) (fits : ∀ c ∈ charges, c ≤ maxWord) :
    walk cutoff cost charges ↔ min maxWord (cost + charges.sum) ≤ cutoff := by
  induction charges generalizing cost with
  | nil => simp [walk, Nat.min_eq_right base]
  | cons c cs ih =>
    have charge := fits c (by simp)
    have rest : ∀ x ∈ cs, x ≤ maxWord := fun x h => fits x (by simp [h])
    have tail := ih (min maxWord (cost + c)) (Nat.min_le_left _ _) rest
    simp only [walk, step_eq cost c cutoff charge, rustStep, List.sum_cons, tail]
    split <;> simp <;> omega

end Kasumi.GroupCutoff
