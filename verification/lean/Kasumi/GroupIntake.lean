import Kasumi.GroupIntakeSource

namespace Kasumi.GroupIntake
open Source ClassifierWords GroupRequest.Source GroupCutoff.Source

theorem inline_eq (n values rows : UInt64) (array : UInt8) :
    inlineOperands n = operands n.toNat ∧
    inlineDictionary values array rows = dictionary values.toNat array rows.toNat := by
  constructor
  · simp [inlineOperands, operands, UInt64.le_iff_toNat_le]
  · simp [inlineDictionary, dictionary, UInt64.le_iff_toNat_le, ← UInt64.toNat_inj, and_assoc]

theorem dictionary_bool_eq (values rows : UInt64) (array : Bool) :
    inlineDictionaryBool values array rows =
      (dictionary values.toNat (if array then 1 else 0) rows.toNat == 1) := by
  rw [Bool.eq_iff_iff]
  cases array <;>
    simp [inlineDictionaryBool, dictionary, UInt64.le_iff_toNat_le, ← UInt64.toNat_inj, and_assoc]

/-- Reach the operand loop exactly for Rust's original raw-count, request,
lookup, dictionary, scalar filter and nonempty collection conditions. -/
theorem accepts_iff (n : Nat) (limited : Bool) (field : Option Bytes)
    (values : Option Nat) (array : Option Bool) (rows : Nat) :
    accepts n limited field values array rows ↔
      2 ≤ n ∧ n ≤ 8 ∧ rustRanks limited field ∧
      (∃ v, values = some v ∧ 1 ≤ v ∧ v ≤ 8) ∧ array = some false ∧ rows ≠ 0 := by
  cases values <;> cases array <;>
    simp [accepts, operands, dictionary, GroupRequest.ranks_eq, and_assoc]

theorem collect_length (seen : List Nat) (inputs : List (Option Nat)) :
    (collect seen inputs).length ≤ seen.length + inputs.length := by
  induction inputs generalizing seen with
  | nil => simp [collect]
  | cons head tail ih =>
    cases head with
    | none => simp only [collect, List.length_cons]; have := ih seen; omega
    | some p =>
      simp only [collect, List.length_cons]
      split
      · have := ih seen; omega
      · have h := ih (seen ++ [p]); simp at h; omega

theorem collect_mem (seen : List Nat) (inputs : List (Option Nat)) (p : Nat) :
    p ∈ collect seen inputs ↔ p ∈ seen ∨ some p ∈ inputs := by
  induction inputs generalizing seen with
  | nil => simp [collect]
  | cons head tail ih =>
    cases head with
    | none => simp [collect, ih]
    | some q =>
      simp only [collect, ih]
      split
      · rename_i h
        simp only [List.mem_cons, Option.some.injEq]
        grind
      · simp [or_assoc]

theorem collect_nodup (seen : List Nat) (inputs : List (Option Nat)) (h : seen.Nodup) :
    (collect seen inputs).Nodup := by
  induction inputs generalizing seen with
  | nil => exact h
  | cons head tail ih =>
    cases head with
    | none => exact ih seen h
    | some p =>
      simp only [collect]
      apply ih
      split
      · exact h
      · rename_i fresh
        simp [List.nodup_append, h]
        rintro _ mem rfl
        exact fresh mem

/-- Before processing any admitted operand a fresh posting fits in the
eight-slot array, even if every previous operand was distinct. -/
theorem slot_available (prior rest : List (Option Nat)) (next : Option Nat)
    (admitted : operands (prior ++ next :: rest).length = 1) :
    (collect [] prior).length < 8 := by
  have h := collect_length [] prior
  simp [operands] at admitted
  simp at h
  omega

theorem advance_eq (distinct : UInt64) :
    (inlineAdvance distinct).toNat = advance distinct.toNat := by
  by_cases h : 8 ≤ distinct.toNat
  · simp [advance, inlineAdvance, UInt64.le_iff_toNat_le, h]
  · simp [advance, inlineAdvance, UInt64.le_iff_toNat_le, h,
      Nat.mod_eq_of_lt (show distinct.toNat + 1 < 2^64 by omega)]

theorem accumulate_eq (matched length : Nat) (fits : length ≤ maxWord) :
    accumulate matched length = min maxWord (matched + length) := by
  simpa [accumulate, step, rustStep] using congrArg Prod.fst (GroupCutoff.step_eq matched length 0 fits)

theorem inline_accumulate_eq (matched length : UInt64) :
    inlineAccumulate matched length = accumulate matched.toNat length.toNat := by
  have fits : length.toNat ≤ maxWord := Nat.le_pred_of_lt length.toNat_lt
  exact (accumulate_eq _ _ fits).symm

/-- At a valid insertion slot, the two generated calls return the same
pair as the original Rust increment and saturating addition. -/
theorem record_eq (distinct matched length : UInt64) (slot : distinct.toNat < 8) :
    ((inlineAdvance distinct).toNat, inlineAccumulate matched length) =
      (distinct.toNat + 1, min maxWord (matched.toNat + length.toNat)) := by
  rw [advance_eq, inline_accumulate_eq, accumulate_eq _ _ (Nat.le_pred_of_lt length.toNat_lt)]
  simp [advance, Nat.not_le.mpr slot]

theorem new_slot_iff (index slot : UInt64) :
    newSlot index = some slot ↔ index.toNat < 8 ∧ index = slot := by
  simp [newSlot, UInt64.lt_iff_toNat_lt]

theorem slot_record_eq (distinct matched length slot : UInt64) (ok : newSlot distinct = some slot) :
    ((slotAdvance slot).toNat, inlineAccumulate matched length) =
      (distinct.toNat + 1, min maxWord (matched.toNat + length.toNat)) := by
  obtain ⟨small, rfl⟩ := (new_slot_iff _ _).mp ok
  have lt : distinct < 8 := UInt64.lt_iff_toNat_lt.mpr small
  simpa [slotAdvance, inlineAdvance, UInt64.not_le.mpr lt] using record_eq distinct matched length small

/-- For every prefix that can reach the next admitted posting, the
constructor succeeds with that same index. -/
theorem slot_reached (prior rest : List (Option Nat)) (next : Option Nat)
    (admitted : operands (prior ++ next :: rest).length = 1) :
    let n := (collect [] prior).length
    ∃ slot, newSlot (UInt64.ofNat n) = some slot ∧ slot.toNat = n := by
  have bound := slot_available prior rest next admitted
  have fits : (collect [] prior).length < 2^64 := by omega
  refine ⟨UInt64.ofNat (collect [] prior).length, ?_⟩
  simp [new_slot_iff, Nat.mod_eq_of_lt fits, bound]

/-- On every suffix of an admitted request the counter agrees with the
length of the selected prefix and the saturated sum of its posting lengths.
In particular, every call to advance takes the increment branch. -/
theorem tally_eq (size : Nat → Nat) (fits : ∀ p, size p ≤ maxWord)
    (seen : List Nat) (inputs : List (Option Nat)) (bound : seen.length + inputs.length ≤ 8) :
    tally size seen seen.length (total size seen) inputs =
      ((collect seen inputs).length, total size (collect seen inputs)) := by
  induction inputs generalizing seen with
  | nil => rfl
  | cons head tail ih =>
    simp only [List.length_cons] at bound
    cases head with
    | none => exact ih seen (by omega)
    | some p =>
      by_cases duplicate : p ∈ seen
      · simp only [tally, collect, if_pos duplicate]
        exact ih seen (by omega)
      · have slot : seen.length < 8 := by omega
        have stepTotal : accumulate (total size seen) (size p) = total size (seen ++ [p]) := by
          rw [accumulate_eq _ _ (fits p)]
          simp [total]
          omega
        have stepLength : (seen ++ [p]).length = seen.length + 1 := by simp
        have step := ih (seen ++ [p]) (by rw [stepLength]; omega)
        rw [stepLength] at step
        simp only [tally, collect, if_neg duplicate, advance, if_neg (Nat.not_le.mpr slot), stepTotal]
        exact step

/-- The cutoff uses distinct postings after lookup. A saturated sum
cannot pass the half-collection test for a 64-bit collection size. -/
theorem tally_eligible_iff (size : Nat → Nat) (fits : ∀ p, size p ≤ maxWord)
    (inputs : List (Option Nat)) (admitted : operands inputs.length = 1)
    (rows : Nat) (width : rows ≤ maxWord) :
    (let counts := tally size [] 0 0 inputs
     eligible counts.1 counts.2 rows = 1) ↔
      2 ≤ (collect [] inputs).length ∧ 2 * ((collect [] inputs).map size).sum ≤ rows := by
  simp [operands] at admitted
  have count := tally_eq size fits [] inputs (by simp [admitted.2])
  change tally size [] 0 0 inputs = _ at count
  simp only [count, GroupCutoff.eligible_iff, rustEligible, total]
  unfold maxWord at *
  omega

/-- The later cutoff counts distinct, present postings. The raw operand
gate and dictionary gate discharge the upper bounds in the budget proof. -/
theorem budget_eq (inputs : List (Option Nat)) (limited : Bool) (field : Option Bytes)
    (values rows matched documents upper : Nat) (array : Bool)
    (start : accepts inputs.length limited field (some values) (some array) rows)
    (stop : eligible (collect [] inputs).length matched rows = 1) :
    budget documents upper (collect [] inputs).length values =
      rustBudget documents upper (collect [] inputs).length values := by
  rw [accepts_iff] at start
  simp at start
  have h := collect_length [] inputs
  simp at h
  rw [GroupCutoff.eligible_iff] at stop
  unfold rustEligible at stop
  apply GroupCutoff.budget_eq <;> omega

end Kasumi.GroupIntake
