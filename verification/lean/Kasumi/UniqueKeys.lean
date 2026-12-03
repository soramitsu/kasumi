import Kasumi.UniqueRelease

namespace Kasumi.UniqueKeys
open UniqueRelease

/-- The new keys that enter the single-field constraint's insertion pass. -/
def claims (xs : List Delta) : List String :=
  xs.filterMap fun d => if d.unchanged then none else d.newKey

/-- The surviving resident keys and all new claims are jointly unique exactly
    when claims are distinct and each claim was released or previously absent. -/
theorem final_keys_nodup {priorKeys : List String} {p : Posting} (xs : List Delta)
    (uniquePrior : priorKeys.Nodup) (faithful : ∀ k, k ∈ priorKeys ↔ (p k).isSome = true) :
    ((priorKeys.filter (fun k => !(freed xs).contains k)) ++ claims xs).Nodup ↔
      (claims xs).Nodup ∧ ∀ k ∈ claims xs, k ∈ freed xs ∨ p k = none := by
  have retained (k : String) :
      k ∈ priorKeys.filter (fun k => !(freed xs).contains k) ↔ k ∈ priorKeys ∧ k ∉ freed xs := by
    simp
  rw [List.nodup_append]
  constructor
  · rintro ⟨_, distinct, disjoint⟩
    refine ⟨distinct, fun k claim => ?_⟩
    by_cases released : k ∈ freed xs
    · exact Or.inl released
    · refine Or.inr (Option.not_isSome_iff_eq_none.mp (fun present => ?_))
      exact disjoint k ((retained k).2 ⟨(faithful k).2 present, released⟩) k claim rfl
  · rintro ⟨distinct, available⟩
    refine ⟨uniquePrior.filter _, distinct, ?_⟩
    intro a survives b claim eq
    subst b
    obtain ⟨resident, held⟩ := (retained a).1 survives
    rcases available a claim with released | absent
    · exact held released
    · exact Option.isSome_iff_ne_none.mp ((faithful a).1 resident) absent

end Kasumi.UniqueKeys
