import Kasumi.GroupEstimateSource
import Kasumi.GroupNarrow

namespace Kasumi.GroupEstimate
open Source
open GroupCutoff.Source (maxWord)

theorem limit_eq (budget : Nat) : makoto.limit budget = min budget 4096 := by
  simp only [makoto, limit]
  split <;> omega

theorem add_eq (total : Nat) (length : UInt64) :
    makoto.add total length = min maxWord (total + length.toNat) := by
  exact GroupIntake.accumulate_eq _ _ (Nat.le_pred_of_lt length.toNat_lt)

theorem stop_iff (total visited cap : Nat) :
    makoto.stop total visited cap ↔ total > cap ∨ visited ≥ cap := by
  simp [makoto, stop]
  omega

theorem broad_eq (u total : Nat) :
    makoto.broad u total = max u total := by
  simp only [makoto, broad]
  split <;> omega

theorem inline_eq (n k cap : UInt64) :
    inlineLimit cap = makoto.limit cap.toNat ∧
    inlineAdd n k = makoto.add n.toNat k ∧
    (inlineStop n k cap == 1) = makoto.stop n.toNat k.toNat cap.toNat ∧
    inlineBroad n k = makoto.broad n.toNat k.toNat := by
  refine ⟨?_, (GroupHistogram.inline_eq n k).1, ?_, ?_⟩
  · simp [inlineLimit, makoto, limit, UInt64.lt_iff_toNat_lt]
  · simp [inlineStop, makoto, stop, GT.gt, GE.ge, UInt64.lt_iff_toNat_lt,
      UInt64.le_iff_toNat_le]
  · simp [inlineBroad, makoto, broad, GT.gt, UInt64.lt_iff_toNat_lt]

theorem policy_eq : makoto = rust := by
  have h : makoto.stop = rust.stop := by
    funext n i c
    rw [Bool.eq_iff_iff, stop_iff]
    simp [rust]
  change Policy.mk makoto.limit makoto.add makoto.stop makoto.broad = _
  rw [h, funext limit_eq, funext (fun n => funext (add_eq n)),
      funext (fun u => funext (broad_eq u))]
  rfl

theorem choose_eq (l a s b : Bool) : choose l a s b = rust := by
  simp [choose, policy_eq]

theorem estimate_eq (l a s b : Bool) (u budget : Nat) (r : Range) :
    estimate (choose l a s b) u budget r = estimate rust u budget r := by
  rw [choose_eq]

theorem shortcuts (d : Policy) (u budget : Nat) :
    estimate d u budget .invalid = none ∧
    estimate d u budget .empty = some ⟨0, false, 0⟩ ∧
    estimate d u budget (.entries []) = some ⟨0, false, 0⟩ := by
  exact ⟨rfl, rfl, rfl⟩

def rows (ks : List UInt64) : Nat := (ks.map UInt64.toNat).sum

theorem rows_cons (k : UInt64) (ks : List UInt64) :
    rows (k :: ks) = k.toNat + rows ks := by simp [rows]

/-- The visit counter is zero based. Check it only after charging the
entire posting. A row sum equal to the limit still fits. -/
theorem step (u cap i n : Nat) (k : UInt64) (ks : List UInt64)
    (bounded : cap ≤ 4096) :
    walk rust u cap i n (k :: ks) =
      if n + k.toNat ≤ cap ∧ i < cap then walk rust u cap (i + 1) (n + k.toNat) ks
      else ⟨i + 1, true, max u (min maxWord (n + k.toNat))⟩ := by
  simp only [walk, rust, Bool.or_eq_true, decide_eq_true_eq]
  have small : cap < maxWord := by unfold maxWord; omega
  split
  · rw [if_neg (by omega)]
  · rw [if_pos (by omega), Nat.min_eq_right (by omega)]

theorem fitting_prefix (u cap i n : Nat) (pre rest : List UInt64)
    (bounded : cap ≤ 4096) (size : n + rows pre ≤ cap) (count : i + pre.length ≤ cap) :
    walk rust u cap i n (pre ++ rest) =
      walk rust u cap (i + pre.length) (n + rows pre) rest := by
  induction pre generalizing i n with
  | nil => rfl
  | cons k ks ih =>
    rw [rows_cons] at size ⊢
    rw [List.length_cons] at count ⊢
    rw [List.cons_append, step _ _ _ _ _ _ bounded, if_pos (by omega),
        ih _ _ (by omega) (by omega)]
    congr 1 <;> omega

/-- Once either limit is exceeded, the first offending posting is
included and no later lengths affect the estimate or visit count. -/
theorem first_over (u budget : Nat) (pre : List UInt64) (k : UInt64) (rest : List UInt64)
    (size : rows pre ≤ min budget 4096) (count : pre.length ≤ min budget 4096)
    (over : rows pre + k.toNat > min budget 4096 ∨ pre.length ≥ min budget 4096) :
    estimate makoto u budget (.entries (pre ++ k :: rest)) =
      some ⟨pre.length + 1, true, max u (min maxWord (rows pre + k.toNat))⟩ := by
  rw [policy_eq, estimate, show rust.limit budget = min budget 4096 from rfl,
    fitting_prefix _ _ _ _ _ _ (Nat.min_le_right _ _) (by omega) (by omega),
    Nat.zero_add, Nat.zero_add, step _ _ _ _ _ _ (Nat.min_le_right _ _), if_neg (by omega)]

theorem finished_iff (u cap i n : Nat) (ks : List UInt64)
    (bounded : cap ≤ 4096) (size : n ≤ cap) (count : i ≤ cap) :
    (walk rust u cap i n ks).stopped = false ↔
      n + rows ks ≤ cap ∧ i + ks.length ≤ cap := by
  induction ks generalizing i n with
  | nil => simp [walk, rows, size, count]
  | cons k ks ih =>
    rw [step _ _ _ _ _ _ bounded, rows_cons, List.length_cons]
    split
    · rw [ih _ _ (by omega) (by omega)]
      omega
    · constructor
      · intro h; cases h
      · intro h; exfalso; omega

theorem completed (u budget : Nat) (ks : List UInt64)
    (size : rows ks ≤ min budget 4096) (count : ks.length ≤ min budget 4096) :
    estimate makoto u budget (.entries ks) = some ⟨ks.length, false, rows ks⟩ := by
  have h := fitting_prefix u (min budget 4096) 0 0 ks [] (Nat.min_le_right _ _)
    (by simpa using size) (by simpa using count)
  simpa [policy_eq, estimate, rust, walk] using congrArg some h

/-- The loop needs at most one observation beyond the cap, even when
postings have zero rows. A stop always reports at least the universe. -/
theorem walk_bounds (u cap i n : Nat) (ks : List UInt64)
    (bounded : cap ≤ 4096) (size : n ≤ cap) (count : i ≤ cap) :
    let result := walk rust u cap i n ks
    result.visited ≤ min (cap + 1) (i + ks.length) ∧
      if result.stopped then u ≤ result.size else result.size ≤ cap := by
  induction ks generalizing i n with
  | nil => simp [walk, size]; omega
  | cons k ks ih =>
    rw [step _ _ _ _ _ _ bounded, List.length_cons]
    split
    · simpa [Nat.add_assoc, Nat.add_comm, Nat.add_left_comm] using
        ih (i + 1) (n + k.toNat) (by omega) (by omega)
    · exact ⟨by dsimp; omega, Nat.le_max_left _ _⟩

/-- In the narrow range caller, budget is the survivor count and the
universe is the collection size. An early stop is exactly the case
that chooses record reads. Ties on either budget still finish normally. -/
theorem narrow_direct_iff (g : GroupNarrow.Source.Guards) (n u : Nat)
    (ok : GroupNarrow.ready g) (small : 8 * n < u) (ks : List UInt64) (out : Result)
    (evaluated : estimate makoto u n (.entries ks) = some out) :
    GroupNarrow.Source.route GroupNarrow.Source.makoto g n u (.known out.size) = .direct ↔
      rows ks > min n 4096 ∨ ks.length > min n 4096 := by
  rw [policy_eq, estimate, Option.some.injEq] at evaluated
  subst out
  rw [(GroupNarrow.eligible g n u ok small).2.2]
  have bound := (walk_bounds u (min n 4096) 0 0 ks (Nat.min_le_right _ _)
    (Nat.zero_le _) (Nat.zero_le _)).2
  have fits := finished_iff u (min n 4096) 0 0 ks (Nat.min_le_right _ _)
    (Nat.zero_le _) (Nat.zero_le _)
  change (if n < (walk rust u (min n 4096) 0 0 ks).size then
    GroupNarrow.Source.Route.direct else .fallback) = .direct ↔ _
  split at bound
  · rename_i h
    rw [if_pos (by omega)]
    simp [h] at fits
    simp only [true_iff]
    omega
  · rename_i h
    rw [if_neg (by omega)]
    simp [Bool.eq_false_iff.mpr h] at fits
    simp only [reduceCtorEq, false_iff]
    omega

end Kasumi.GroupEstimate
