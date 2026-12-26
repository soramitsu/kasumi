import Kasumi.GroupTotalsSource

namespace Kasumi.GroupTotals
open Source
open GroupCutoff.Source (maxWord)
open GroupHistogram.Source (checkedMerge fastIncrement)

-- One hit either admits the first occurrence directly or defers one
-- more count. Ranked strings defer even their first occurrence.
theorem one_more (ranked : Bool) (i : Slot) (n : Nat) :
    (if !defer ranked i (n + 1) then 1 else 0) + pending ranked i (n + 1) =
      pending ranked i n + 1 := by
  cases ranked <;> by_cases h : i.val < 64 <;> cases n <;> simp [defer, pending, h]

/-- The increment is exact and the decision observes the new count.
Other slots remain unchanged, including when the lookup misses. -/
theorem record_eq (ranked : Bool) (bins : Bins) (x : Option Slot)
    (room : ∀ i, bins i < maxWord) :
    record ranked bins x =
      ((fun i => bins i + if x = some i then 1 else 0),
       match x with
       | none => false
       | some i => (ranked && i.val < 64) || bins i > 0) := by
  cases x with
  | none => simp [record]
  | some i =>
    have exactInc : fastIncrement (bins i) = bins i + 1 := GroupHistogram.fast_eq _ 1 (room i)
    simp only [record, exactInc, Prod.mk.injEq]
    constructor
    · funext j
      by_cases same : j = i
      · simp [same]
      · simp [same, Ne.symm same]
    · simp [defer]

/-- For every prefix of a bounded stream, each marked slot counts the
hits to it, and direct admissions plus pending additions count each
of those hits once. -/
theorem walk_eq (ranked : Bool) (bins : Bins) (xs : List (Option Slot))
    (fits : ∀ i, bins i + xs.length ≤ maxWord) (i : Slot) :
    let (out, direct) := walk ranked bins xs
    out i = bins i + xs.count (some i) ∧
      direct i + pending ranked i (out i) = pending ranked i (bins i) + xs.count (some i) := by
  induction xs generalizing bins with
  | nil => simp [walk]
  | cons x xs ih =>
    have room (j : Slot) : bins j < maxWord := by
      have := fits j
      simp only [List.length_cons] at this
      omega
    let next := (record ranked bins x).1
    have hit (j : Slot) : next j = bins j + if x = some j then 1 else 0 := by
      simp [next, record_eq _ _ _ room]
    have safe (j : Slot) : next j + xs.length ≤ maxWord := by
      have := fits j
      simp only [List.length_cons] at this
      rw [hit]
      split <;> omega
    obtain ⟨total, credit⟩ := ih next safe
    have delta : (if x = some i ∧ !(record ranked bins x).2 then 1 else 0) +
        pending ranked i (next i) =
        pending ranked i (bins i) + (if x = some i then 1 else 0) := by
      rw [hit]
      by_cases h : x = some i
      · subst x
        have step := one_more ranked i (bins i)
        simpa [record_eq _ _ _ room, defer] using step
      · simp [h]
    rw [hit] at total
    simp only [walk, List.count_cons, beq_iff_eq]
    unfold next at credit total delta
    constructor <;> omega

/-- The sample leaves at most matched - 8 documents to visit. Given
that visit bound, every increment from an empty dictionary is exact. -/
theorem mixed_eq (matched : Nat) (entries : List GroupSample.Source.Entry)
    (fallback : GroupSample.Source.fallback matched entries)
    (width : matched ≤ maxWord) (ranked : Bool) (xs : List (Option Slot))
    (remaining : xs.length ≤ matched - 8) (i : Slot) :
    let (out, direct) := walk ranked (fun _ => 0) xs
    out i = xs.count (some i) ∧ direct i + pending ranked i (out i) = xs.count (some i) := by
  have := (GroupSample.fallback_ids _ _ fallback).2.2
  have zero : pending ranked i 0 = 0 := by simp [pending]
  simpa [zero] using walk_eq ranked (fun _ => 0) xs (fun _ => by dsimp; omega) i

theorem add_exact (n : Nat) (aliases : List Nat)
    (fits : ∀ c ∈ aliases, c + n ≤ maxWord) :
    addCount n aliases = (aliases.map (· + n), false) := by
  induction aliases with
  | nil => rfl
  | cons c cs ih =>
    have h := fits c (by simp)
    simp [addCount, checkedMerge, h, ih (fun a ha => fits a (by simp [ha]))]

/-- A failure commits precisely the earlier aliases. Even aliases
after the failure whose own additions would fit retain their old values. -/
theorem add_overflow (n : Nat) (before : List Nat) (bad : Nat) (after : List Nat)
    (fits : ∀ c ∈ before, c + n ≤ maxWord) (overflow : maxWord < bad + n) :
    addCount n (before ++ bad :: after) = (before.map (· + n) ++ bad :: after, true) := by
  induction before with
  | nil => simp [addCount, checkedMerge, Nat.not_le_of_lt overflow]
  | cons c cs ih =>
    have h := fits c (by simp)
    simp [addCount, checkedMerge, h, ih (fun a ha => fits a (by simp [ha]))]

theorem add_run (q : Nat) (tail : Option (List ClassifierWords.Bytes))
    (group : Option ClassifierShort.Source.Posting)
    (out : GroupSchedule.Source.Outcome)
    (ok : GroupSchedule.Source.visit q tail group = .ok out)
    (bound : q ≤ maxWord) (fits : (tail.getD []).length + 1 ≤ maxWord)
    (aliases : List Nat) (room : ∀ c ∈ aliases, c + (tail.getD []).length + 1 ≤ maxWord) :
    addCount out.run aliases =
      (aliases.map (fun c => c + ((tail.getD []).length + 1 - out.rest.length)), false) := by
  have consumed := (GroupSchedule.accounting q tail group bound fits out ok).2.1
  have step : (tail.getD []).length + 1 - out.rest.length = out.run := by omega
  simp only [step]
  exact add_exact _ aliases (fun c hc => by have := room c hc; omega)

/-- When a sampled group is retained, any direct charge followed by
the pending contribution adds exactly the hits after the sample. -/
theorem mixed_aliases (matched : Nat) (entries : List GroupSample.Source.Entry)
    (fallback : GroupSample.Source.fallback matched entries)
    (width : matched ≤ maxWord) (ranked : Bool) (xs : List (Option Slot))
    (remaining : xs.length ≤ matched - 8) (i : Slot)
    (aliases : List Nat) (sampled : ∀ c ∈ aliases, c ≤ 8) :
    let (out, direct) := walk ranked (fun _ => 0) xs
    let (updated, failed) := addCount (direct i) aliases
    failed = false ∧ addCount (pending ranked i (out i)) updated =
      (aliases.map (· + xs.count (some i)), false) := by
  have := (GroupSample.fallback_ids _ _ fallback).2.2
  have hits := List.count_le_length (a := some i) (l := xs)
  have sum := (mixed_eq _ _ fallback width ranked xs remaining i).2
  let direct := (walk ranked (fun _ => 0) xs).2 i
  let rest := pending ranked i ((walk ranked (fun _ => 0) xs).1 i)
  change direct + rest = xs.count (some i) at sum
  have first := add_exact direct aliases (fun c hc => by have := sampled c hc; omega)
  have second := add_exact rest (aliases.map (· + direct)) (by
    intro c hc
    obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hc
    have := sampled x hx
    omega)
  change (addCount direct aliases).2 = false ∧ addCount rest (addCount direct aliases).1 = _
  rw [first]
  simpa [List.map_map, Function.comp_def, Nat.add_assoc, sum] using second

end Kasumi.GroupTotals
