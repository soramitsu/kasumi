import Kasumi.GroupRangeSource

namespace Kasumi.GroupRange
open Source
open GroupProbe.Source (Failure charge)
open GroupCutoff.Source (maxWord)
open GroupHistogram.Source (overflowing)

theorem inline_eq (n cap : UInt64) :
    inlineAdmit n cap = makoto.allow n.toNat cap.toNat ∧
    inlineOver n cap = makoto.reject n.toNat cap.toNat := by
  constructor <;> rw [Bool.eq_iff_iff] <;>
    simp [inlineAdmit, inlineOver, UInt64.lt_iff_toNat_lt, makoto, admit, over]

theorem additions_eq (n k i : Nat) (r : n + k ≤ maxWord) (v : i + 1 ≤ maxWord) :
    overflowing n k = (rows n k, false) ∧ overflowing i 1 = (values i, false) := by
  rw [GroupHistogram.overflow_eq n k r, GroupHistogram.overflow_eq i 1 v]
  simp [rows, values, GroupHistogram.merge_eq _ _ r, GroupHistogram.merge_eq _ _ v]

structure Exact (d : Policy) : Prop where
  admit : ∀ i cap, d.allow i cap = decide (i + 1 ≤ cap)
  rows : ∀ n k, n + k ≤ maxWord → d.add n k = n + k
  values : ∀ v, v + 1 ≤ maxWord → d.bump v = v + 1
  over : ∀ n cap, d.reject n cap = decide (n > cap)

theorem exact_makoto : Exact makoto where
  admit i cap := by rw [Bool.eq_iff_iff]; simp [makoto, admit]; omega
  rows _ _ h := GroupHistogram.fast_eq _ _ h
  values _ h := GroupHistogram.fast_eq _ _ h
  over n cap := by rw [Bool.eq_iff_iff]; simp [makoto, over]

theorem exact_rust : Exact rust where
  admit _ _ := rfl
  rows _ _ _ := rfl
  values _ _ := rfl
  over _ _ := rfl

variable {α σ ε : Type}

section Visitor

variable (cap : Option Nat) (poll : Nat → Bool) (cancel budget : ε)
  (f : σ → List α → Except ε σ)

/-- A visit cap limits callback invocations. The subset collector
passes none, leaving the callback responsible for its own budget. -/
theorem visit_eq (i : Nat) (s : σ) (ps : List (List α)) :
    visit makoto cap poll cancel budget f i s ps =
      visit rust cap poll cancel budget f i s ps := by
  have guard : makoto.allow = rust.allow := by
    funext j k
    rw [exact_makoto.admit, exact_rust.admit]
  induction ps generalizing i s with
  | nil => rfl
  | cons p ps ih =>
    simp only [visit, guard]
    cases f s p <;> simp [ih]

theorem visit_append (before after : List (List α)) (i : Nat) (s t : σ)
    (prior : visit makoto cap poll cancel budget f i s before = .ok t) :
    visit makoto cap poll cancel budget f i s (before ++ after) =
      visit makoto cap poll cancel budget f (i + before.length) t after := by
  induction before generalizing i s with
  | nil =>
    simp [visit] at prior
    simp [prior]
  | cons p ps ih =>
    simp only [List.cons_append, List.length_cons, visit] at prior ⊢
    split at prior <;> try contradiction
    split at prior <;> try contradiction
    split at prior <;> try contradiction
    rw [if_pos (by assumption), if_pos (by assumption)]
    simp only [Nat.add_comm ps.length, ← Nat.add_assoc]
    exact ih _ _ prior

private theorem allow_eq (i : Nat) :
    makoto.allow i = fun n => decide (i < n) := by
  funext n
  rw [exact_makoto.admit]
  rfl

/-- A successful call runs exactly the same callbacks in the same
order as an ordinary fold. Each reached value has passed its poll
and, if supplied, its own visit cap. -/
theorem visit_success (i : Nat) (s t : σ) (ps : List (List α)) :
    visit makoto cap poll cancel budget f i s ps = .ok t ↔
      ps.foldlM f s = .ok t ∧
      ∀ j, i ≤ j → j < i + ps.length → poll j ∧ cap.all (fun n => decide (j < n)) := by
  induction ps generalizing i s with
  | nil =>
    simp only [visit, List.foldlM_nil, List.length_nil]
    exact ⟨fun h => ⟨h, fun j a b => by omega⟩, fun h => h.1⟩
  | cons p ps ih =>
    have step : (∀ j, i ≤ j → j < i + (ps.length + 1) →
        poll j ∧ cap.all (fun n => decide (j < n))) ↔
        (poll i ∧ cap.all (fun n => decide (i < n))) ∧
        ∀ j, i + 1 ≤ j → j < i + 1 + ps.length →
          poll j ∧ cap.all (fun n => decide (j < n)) := by
      constructor
      · intro h
        exact ⟨h i (by omega) (by omega), fun j a b => h j (by omega) (by omega)⟩
      · rintro ⟨first, rest⟩ j a b
        by_cases eq : j = i
        · exact eq ▸ first
        · exact rest j (by omega) (by omega)
    rw [List.length_cons, step, visit, allow_eq, List.foldlM_cons]
    by_cases ok : poll i
    · by_cases allowed : cap.all (fun n => decide (i < n))
      · simp only [ok, allowed, ↓reduceIte, true_and]
        cases reply : f s p with
        | error e => simp [bind, Except.bind]
        | ok u => exact ih _ _
      · simp [ok, allowed]
    · simp [ok]

/-- After any successful prefix, cancellation wins over the cap.
A cap failure wins over the callback, whose own error is also final. -/
theorem next_visit (before after : List (List α)) (p : List α) (s t : σ)
    (prior : visit makoto cap poll cancel budget f 0 s before = .ok t) :
    visit makoto cap poll cancel budget f 0 s (before ++ p :: after) =
      if poll before.length then
        if cap.all (fun n => decide (before.length < n)) then
          match f t p with
          | .error e => .error e
          | .ok u => visit makoto cap poll cancel budget f (before.length + 1) u after
        else .error budget
      else .error cancel := by
  rw [visit_append _ _ _ _ _ _ _ _ _ _ prior, Nat.zero_add, visit]
  rw [allow_eq]
  cases f t p <;> rfl

theorem uncapped (i : Nat) (s : σ) (ps : List (List α)) :
    visit makoto none (fun _ => true) cancel budget f i s ps =
      ps.foldlM f s := by
  induction ps generalizing i s with
  | nil => rfl
  | cons p ps ih =>
    rw [visit, List.foldlM_cons]
    cases f s p <;> simp [ih] <;> rfl

end Visitor

-- The first projection is exactly the charge used by range intersection.
def withValues (v : Nat) : Except Failure Nat → Except Failure (Nat × Nat)
  | .ok n => .ok (n, v)
  | .error e => .error e

theorem count_eq {d : Policy} (exact : Exact d) (cap n v : Nat) (p : List α)
    (r : n + p.length ≤ maxWord) (k : v + 1 ≤ maxWord) :
    count d cap (n, v) p =
      if n + p.length > cap then .error .budget else .ok (n + p.length, v + 1) := by
  simp [count, exact.rows n p.length r, exact.values v k, exact.over]

theorem charge_eq {d : Policy} (exact : Exact d) (cap : Nat) (poll : Nat → Bool)
    (n v : Nat) (ps : List (List α)) (r : n + ps.flatten.length ≤ maxWord)
    (k : v + ps.length ≤ maxWord) :
    visit d (some cap) poll .cancelled .budget (count d cap) v (n, v) ps =
      withValues (v + ps.length) (charge cap poll v n ps) := by
  induction ps generalizing n v with
  | nil => simp [visit, charge, withValues]
  | cons p ps ih =>
    simp only [List.length_cons, List.flatten_cons, List.length_append] at r k
    have step := count_eq exact cap n v p (by omega) (by omega)
    by_cases ok : poll v
    · by_cases full : v + 1 > cap
      · simp [visit, exact.admit, charge, ok, full, Nat.not_le_of_lt full, withValues]
      · by_cases over : n + p.length > cap
        · simp [visit, exact.admit, charge, ok, full, Nat.le_of_not_gt full, step, over, withValues]
        · simp [visit, exact.admit, charge, ok, full, Nat.le_of_not_gt full, step, over]
          rw [Nat.add_comm ps.length, ← Nat.add_assoc]
          exact ih _ _ (by omega) (by omega)
    · simp [visit, charge, ok, withValues]

/-- The selected postings partition a subset of a finite collection.
A nonempty posting accounts for at least one distinct row. -/
structure Partition (ps : List (List α)) (ids : List α) : Prop where
  nonempty : ∀ p ∈ ps, p ≠ []
  distinct : ps.flatten.Nodup
  members : ps.flatten ⊆ ids
  fits : ids.length ≤ maxWord

theorem subset_length (xs ys : List α) (distinct : xs.Nodup) (members : xs ⊆ ys) :
    xs.length ≤ ys.length := by
  classical
  induction xs generalizing ys with
  | nil => simp
  | cons a xs ih =>
    obtain ⟨fresh, tail⟩ := List.nodup_cons.mp distinct
    have mem : a ∈ ys := members (by simp)
    have rest : xs ⊆ ys.erase a := by
      intro x hx
      have ne : x ≠ a := fun h => fresh (h ▸ hx)
      exact (List.mem_erase_of_ne ne).mpr (members (by simp [hx]))
    have h := ih _ tail rest
    rw [List.length_erase_of_mem mem] at h
    have := List.length_pos_of_mem mem
    simp only [List.length_cons]
    omega

theorem partition_size (ps : List (List α)) (ids : List α) (valid : Partition ps ids) :
    ps.length ≤ ps.flatten.length ∧ ps.flatten.length ≤ maxWord := by
  refine ⟨?_, Nat.le_trans (subset_length _ _ valid.distinct valid.members) valid.fits⟩
  have nonempty := valid.nonempty
  clear valid
  induction ps with
  | nil => simp
  | cons p ps ih =>
    simp only [List.mem_cons, forall_eq_or_imp] at nonempty
    have := ih nonempty.2
    have := List.length_pos_iff.mpr nonempty.1
    simp only [List.length_cons, List.flatten_cons, List.length_append]
    omega

theorem counters_fit (before after : List (List α)) (p ids : List α)
    (valid : Partition (before ++ p :: after) ids) :
    before.length + 1 ≤ maxWord ∧ before.flatten.length + p.length ≤ maxWord := by
  have bounds := partition_size _ _ valid
  simp only [List.flatten_append, List.length_append, List.flatten_cons, List.length_cons] at bounds
  omega

/-- Both debug carry checks pass even on a row that exceeds the cap. -/
theorem no_carry (before after : List (List α)) (p ids : List α)
    (valid : Partition (before ++ p :: after) ids) :
    overflowing before.flatten.length p.length =
      (rows before.flatten.length p.length, false) ∧
    overflowing before.length 1 = (values before.length, false) := by
  have fit := counters_fit _ _ _ _ valid
  exact additions_eq _ _ _ fit.2 fit.1

theorem cardinality_charge {d : Policy} (exact : Exact d) (cap : Nat) (poll : Nat → Bool)
    (ps : List (List α)) (ids : List α) (valid : Partition ps ids) :
    cardinality d cap poll ps = withValues ps.length (charge cap poll 0 0 ps) := by
  have bounds := partition_size _ _ valid
  simpa [cardinality] using charge_eq exact cap poll 0 0 ps (by omega) (by omega)

theorem cardinality_eq (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (ids : List α) (valid : Partition ps ids) :
    cardinality makoto cap poll ps = cardinality rust cap poll ps := by
  rw [cardinality_charge exact_makoto _ _ _ _ valid, cardinality_charge exact_rust _ _ _ _ valid]

theorem cardinality_iff (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (ids : List α) (valid : Partition ps ids) (n v : Nat) :
    cardinality makoto cap poll ps = .ok (n, v) ↔
      n = ps.flatten.length ∧ v = ps.length ∧ n ≤ cap ∧ v ≤ cap ∧
      GroupProbe.polled poll 0 v := by
  rw [cardinality_charge exact_makoto _ _ _ _ valid]
  have output : ∀ z, withValues ps.length z = .ok (n, v) ↔
      z = .ok n ∧ v = ps.length := by
    intro z
    cases z <;> simp [withValues, eq_comm]
  rw [output, GroupProbe.charge_iff _ _ _ _ _ _ (by omega) (by omega)]
  simp only [Nat.zero_add]
  constructor
  · rintro ⟨⟨eq, r, k, ok⟩, rfl⟩
    exact ⟨eq, rfl, r, k, ok⟩
  · rintro ⟨eq, rfl, r, k, ok⟩
    exact ⟨⟨eq, r, k, ok⟩, rfl⟩

/-- The first failing value decides the error, including the case where
cancellation and one or both budget limits coincide. -/
theorem first_stop (cap : Nat) (poll : Nat → Bool) (before after : List (List α))
    (p ids : List α) (valid : Partition (before ++ p :: after) ids)
    (prior : cardinality makoto cap poll before =
      .ok (before.flatten.length, before.length))
    (stop : ¬poll before.length ∨ before.length + 1 > cap ∨
      before.flatten.length + p.length > cap) :
    cardinality makoto cap poll (before ++ p :: after) =
      .error (if poll before.length then .budget else .cancelled) := by
  have fit := counters_fit _ _ _ _ valid
  unfold cardinality at *
  rw [next_visit _ _ _ _ _ _ _ _ _ _ prior]
  by_cases ok : poll before.length
  · by_cases full : before.length < cap
    · have over : before.flatten.length + p.length > cap := by
        rcases stop with h | h | h
        · contradiction
        · omega
        · exact h
      rw [count_eq exact_makoto cap _ _ p fit.2 fit.1, if_pos over]
      simp [ok, full]
    · simp [ok, full]
  · simp [ok]

end Kasumi.GroupRange
