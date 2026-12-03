import Kasumi.TextExpansionSource

namespace Kasumi.TextExpansionPlan
open Kasumi.TextExpansion.Source (Mode slots)

private abbrev Slot := Nat × Nat × Nat

private def fieldsAt (m : Mode) (fields alt count term : Nat) : List Slot :=
  if m == .fuzzy || (m == .prefix && term + 1 == count) then
    (List.range fields).map fun field => (alt, term, field)
  else []

private def termsAt (m : Mode) (fields : Nat) (row : Nat × Nat) : List Slot :=
  (List.range row.1).flatMap (fieldsAt m fields row.2 row.1)

private theorem mem_fields (m : Mode) (fields alt count term a t f : Nat) :
    (a, t, f) ∈ fieldsAt m fields alt count term ↔ a = alt ∧ t = term ∧ f < fields ∧
      (m = .fuzzy ∨ (m = .prefix ∧ t + 1 = count)) := by
  simp only [fieldsAt]
  split <;> rename_i guard <;> simp at guard <;> simp [List.mem_map] <;> grind

private theorem mem_terms (m : Mode) (fields count alt a t f : Nat) :
    (a, t, f) ∈ termsAt m fields (count, alt) ↔ a = alt ∧ t < count ∧ f < fields ∧
      (m = .fuzzy ∨ (m = .prefix ∧ t + 1 = count)) := by
  simp [termsAt, List.mem_flatMap, mem_fields]
  grind

/-- A slot's alternative must exist, its token and field must be in bounds,
    and the mode must expand this token. -/
theorem mem_slots (m : Mode) (counts : List Nat) (fields a t f : Nat) :
    (a, t, f) ∈ slots m counts fields ↔ ∃ n, counts[a]? = some n ∧ t < n ∧ f < fields ∧
      (m = .fuzzy ∨ (m = .prefix ∧ t + 1 = n)) := by
  change (a, t, f) ∈ counts.zipIdx.flatMap (termsAt m fields) ↔ _
  simp only [List.mem_flatMap, Prod.exists, List.mk_mem_zipIdx_iff_getElem?, mem_terms]
  grind

theorem fuzzy_slots (counts : List Nat) (fields a t f : Nat) :
    (a, t, f) ∈ slots .fuzzy counts fields ↔ ∃ n, counts[a]? = some n ∧ t < n ∧ f < fields := by
  simp [mem_slots]

theorem prefix_slots (counts : List Nat) (fields a t f : Nat) :
    (a, t, f) ∈ slots .prefix counts fields ↔ counts[a]? = some (t + 1) ∧ f < fields := by
  simp only [mem_slots]
  grind

theorem other_slots (counts : List Nat) (fields : Nat) : slots .other counts fields = [] := by
  apply List.eq_nil_iff_forall_not_mem.mpr
  rintro ⟨a,t,f⟩
  simp [mem_slots]

private theorem terms_unique (m : Mode) (fields : Nat) (row : Nat × Nat) :
    (termsAt m fields row).Nodup := by
  apply List.pairwise_flatMap.mpr
  constructor
  · intro term _
    unfold fieldsAt
    split
    · apply List.pairwise_map.mpr
      exact List.nodup_range.imp (fun ne eq => ne (congrArg (fun v : Slot => v.2.2) eq))
    · exact .nil
  · apply List.nodup_range.imp
    intro t u ne x hx y hy eq
    subst y
    obtain ⟨a, i, f⟩ := x
    exact ne (((mem_fields ..).1 hx).2.1.symm.trans ((mem_fields ..).1 hy).2.1)

/-- Each query alternative, term and field triple is emitted at most once. -/
theorem slots_nodup (m : Mode) (counts : List Nat) (fields : Nat) :
    (slots m counts fields).Nodup := by
  change (counts.zipIdx.flatMap (termsAt m fields)).Nodup
  apply List.pairwise_flatMap.mpr
  refine ⟨fun row _ => terms_unique m fields row, ?_⟩
  have nd : (counts.zipIdx.map Prod.snd).Nodup := by
    rw [List.zipIdx_map_snd]
    exact List.nodup_range' 1
  apply (List.pairwise_map.mp nd).imp
  rintro ⟨c,a⟩ ⟨d,b⟩ ne ⟨v,t,f⟩ hx y hy eq
  subst y
  exact ne (((mem_terms ..).1 hx).1.symm.trans ((mem_terms ..).1 hy).1)

private theorem fuzzy_term_count (fields count alt : Nat) :
    (termsAt .fuzzy fields (count, alt)).length = count * fields := by
  simp [termsAt, fieldsAt, List.length_flatMap, List.map_const', List.sum_replicate_nat]

private theorem prefix_term_count (fields count alt : Nat) :
    (termsAt .prefix fields (count, alt)).length = if count = 0 then 0 else fields := by
  cases count with
  | zero => simp [termsAt]
  | succ n =>
    have dropped : (List.range n).flatMap (fieldsAt .prefix fields alt (n+1)) = [] := by
      apply List.flatMap_eq_nil_iff.mpr
      intro i hi
      have ne := Nat.ne_of_lt (List.mem_range.mp hi)
      simp [fieldsAt, ne]
    simp [termsAt, List.range_succ, List.flatMap_append, dropped, fieldsAt]

theorem fuzzy_slot_count (counts : List Nat) (fields : Nat) :
    (slots .fuzzy counts fields).length = counts.sum * fields := by
  suffices ∀ start, ((counts.zipIdx start).flatMap (termsAt .fuzzy fields)).length =
      counts.sum * fields by exact this 0
  induction counts with
  | nil => simp
  | cons n ns ih =>
    intro start
    simp [List.zipIdx_cons, fuzzy_term_count, ih, Nat.add_mul]

theorem prefix_slot_count (counts : List Nat) (fields : Nat) :
    (slots .prefix counts fields).length = (counts.countP (· != 0)) * fields := by
  suffices ∀ start, ((counts.zipIdx start).flatMap (termsAt .prefix fields)).length =
      (counts.countP (· != 0)) * fields by exact this 0
  induction counts with
  | nil => simp
  | cons n ns ih =>
    intro start
    by_cases zero : n = 0 <;>
      simp [List.zipIdx_cons, prefix_term_count, ih, zero, Nat.add_mul, Nat.add_comm]

end Kasumi.TextExpansionPlan
