import Kasumi.GroupPostingSource
import Kasumi.GroupSparse

namespace Kasumi.GroupPosting
open Source

theorem inline_eq (rows size entries : UInt64) (kind : UInt8) :
    inlineBounded rows size = bounded rows.toNat size.toNat ∧
    inlineRepeated entries size = (repeated entries.toNat size.toNat == 1) ∧
    inlineScalar kind = (scalar kind.toNat == 1) := by
  refine ⟨?_, ?_, ?_⟩
  · simp [inlineBounded, bounded, UInt64.le_iff_toNat_le]
  · rw [Bool.eq_iff_iff]
    simp [inlineRepeated, repeated, ← UInt64.toNat_inj]
  · rw [Bool.eq_iff_iff]
    simp [inlineScalar, scalar, UInt8.lt_iff_toNat_lt]

theorem bounded_iff (rows size : Nat) :
    bounded rows size = 1 ↔ 2 ≤ rows ∧ 2 * rows ≤ size := by
  simp [bounded]
  omega

/-- The last eligible size is included even for an odd collection.
The first ineligible size is rejected for both parities. -/
theorem half (size : Nat) (large : 4 ≤ size) :
    bounded (size / 2) size = 1 ∧ bounded (size / 2 + 1) size = 0 := by
  simp [bounded]
  omega

theorem scalar_eq (kind : Kind) :
    (scalar (tag kind).toNat == 1) = !array kind := by
  cases kind <;> decide

theorem sparse_iff (entries size : Nat) :
    sparse entries size ↔ entries ≠ size := by
  simp [sparse, repeated]

theorem group_iff (rows size entries : Nat) (kind : Kind) :
    group rows size entries kind ↔
      2 ≤ rows ∧ 2 * rows ≤ size ∧ entries ≠ size ∧ array kind = false := by
  simp [group, bounded_iff, scalar_eq, repeated, and_assoc]

theorem group_eq (rows size entries : Nat) (kind : Kind) :
    group rows size entries kind = rust rows size entries kind := by
  rw [Bool.eq_iff_iff, group_iff]
  simp [rust, and_assoc]
  omega

theorem inline_group (rows size entries : UInt64) (kind : Kind) :
    (inlineBounded rows size == 1 && inlineRepeated entries size && inlineScalar (tag kind)) =
      rust rows.toNat size.toNat entries.toNat kind := by
  obtain ⟨b, r, s⟩ := inline_eq rows size entries (tag kind)
  rw [b, r, s, ← group_eq]
  rfl

/-- Equal dictionary and collection sizes force every nonempty posting
to be a singleton when the postings together fit in the collection. -/
theorem partition (ns : List Nat) (positive : ∀ n ∈ ns, 0 < n) :
    ns.length ≤ ns.sum ∧ (ns.sum ≤ ns.length → ∀ n ∈ ns, n = 1) := by
  induction ns with
  | nil => simp
  | cons a rest ih =>
    simp only [List.forall_mem_cons] at positive
    obtain ⟨lower, equal⟩ := ih positive.2
    simp only [List.length_cons, List.sum_cons, List.forall_mem_cons]
    exact ⟨by omega, fun h => ⟨by omega, equal (by omega)⟩⟩

/-- Even if the unique-field rejection were skipped, no subrange of
such a partition could meet the sparse walk's minimum average.
This rules out acceptance, without equating errors to fallback. -/
theorem unique_range (size cap : Nat) (poll : Nat → Bool)
    (field selected : List Nat) (total : Nat)
    (positive : ∀ n ∈ field, 0 < n) (fits : field.sum ≤ size)
    (unique : field.length = size) (sub : selected ⊆ field) :
    GroupSparse.Source.select GroupSparse.Source.makoto size cap poll selected ≠
      .accepted total := by
  have ones := (partition field positive).2 (by omega)
  have sum : selected.sum = selected.length := by
    induction selected with
    | nil => simp
    | cons n ns ih =>
      simp only [List.cons_subset] at sub
      simp [ones n sub.1, ih sub.2, Nat.add_comm]
  rw [ne_eq, GroupSparse.select_iff]
  omega

theorem inline_coverage (n target : UInt64) :
    inlineCovers n target = (covers n.toNat target.toNat == 1) ∧
    inlineTooMany n target = tooMany n.toNat target.toNat := by
  constructor
  · rw [Bool.eq_iff_iff]
    simp [inlineCovers, covers, ← UInt64.toNat_inj]
  · simp [inlineTooMany, tooMany, UInt64.lt_iff_toNat_lt]

theorem coverage_eq : makoto = reference := by
  unfold makoto reference
  congr 1 <;> funext n t <;> rw [Bool.eq_iff_iff] <;> simp [covers, tooMany]

theorem equality_iff (target : Nat) (found : Option Nat) :
    equality makoto target found ↔ found = some target := by
  cases found <;> simp [equality, makoto, covers]

theorem cutoff_iff (count target : Nat) :
    makoto.stop count target ↔ target < 2 * count := by
  simp [makoto, tooMany]
  omega

theorem walk_eq (target : Nat) (entries : List Entry) :
    walk makoto target 0 0 entries = walk reference target 0 0 entries := by
  rw [coverage_eq]

def lengths (entries : List Entry) : List Nat := entries.filterMap Prod.snd

/-- Every prefix includes at most one counted value per selected row.
This also bounds the count just before a cutoff, when the extra posting
has been counted but its length has not yet been added. -/
theorem coverage_bound (size : UInt64) (before rest : List Entry)
    (positive : ∀ n ∈ lengths before, 0 < n)
    (bounded : (lengths (before ++ rest)).sum ≤ size.toNat) :
    (lengths before).length ≤ (lengths before).sum ∧ (lengths before).sum < 2^64 := by
  apply GroupSparse.prefix_bound size (lengths before) (lengths rest) positive
  simpa [lengths] using bounded

/-- A passing prefix leaves exactly the non-special count and row sum.
This includes the transition from a stored page to the remaining keys. -/
theorem walk_prefix (target count rows : Nat) (before after : List Entry)
    (ok : before.all Prod.fst)
    (fits : 2 * (count + (lengths before).length) ≤ target) :
    walk makoto target count rows (before ++ after) =
      walk makoto target (count + (lengths before).length) (rows + (lengths before).sum) after := by
  induction before generalizing count rows with
  | nil => simp [lengths]
  | cons entry before ih =>
    rcases entry with ⟨checked, value⟩
    simp only [List.all_cons, Bool.and_eq_true] at ok
    simp only [List.cons_append, walk, ok.1, ↓reduceIte]
    cases value with
    | none =>
      simpa [lengths] using ih count rows ok.2 (by simpa [lengths] using fits)
    | some n =>
      simp [lengths] at fits
      have more : ¬ makoto.stop (count + 1) target := by rw [cutoff_iff]; omega
      simp only [more, ih (count + 1) (rows + n) ok.2 (by unfold lengths; omega)]
      simp [lengths, Nat.add_assoc, Nat.add_comm 1]

/-- The next poll precedes both skipping a missing or null key and the
cutoff. At the first excess value no later poll or length is needed. -/
theorem reached (target : Nat) (before after : List Entry) (ok : before.all Prod.fst)
    (fits : 2 * (lengths before).length ≤ target) (checked : Bool) (value : Option Nat) :
    walk makoto target 0 0 (before ++ (checked, value) :: after) =
      if checked then
        match value with
        | none => walk makoto target (lengths before).length (lengths before).sum after
        | some n =>
          if target < 2 * ((lengths before).length + 1) then .cutoff
          else walk makoto target ((lengths before).length + 1) ((lengths before).sum + n) after
      else .cancelled := by
  rw [walk_prefix _ _ _ _ _ ok (by simpa using fits)]
  cases value <;> simp [walk, cutoff_iff]

private theorem admitted (target count rows : Nat) (entries : List Entry)
    (fits : 2 * count ≤ target) (accept : walk makoto target count rows entries = .accepted) :
    entries.all Prod.fst ∧ 2 * (count + (lengths entries).length) ≤ target ∧
      rows + (lengths entries).sum = target := by
  induction entries generalizing count rows with
  | nil =>
    simp [walk, makoto, covers] at accept
    simp [lengths, fits, accept]
  | cons entry entries ih =>
    rcases entry with ⟨checked, value⟩
    cases checked with
    | false => simp [walk] at accept
    | true =>
      cases value with
      | none =>
        simpa [lengths] using ih count rows fits (by simpa [walk] using accept)
      | some n =>
        simp [walk, cutoff_iff] at accept
        by_cases stop : target < 2 * (count + 1)
        · simp [stop] at accept
        · have h := ih (count + 1) (rows + n) (by omega) (by simpa [stop] using accept)
          simpa [lengths, Nat.add_assoc, Nat.add_comm 1] using h

theorem range_iff (target : Nat) (entries : List Entry) :
    walk makoto target 0 0 entries = .accepted ↔
      entries.all Prod.fst ∧ 2 * (lengths entries).length ≤ target ∧
        (lengths entries).sum = target := by
  constructor
  · intro accept
    simpa using admitted target 0 0 entries (by simp) accept
  · rintro ⟨ok, fits, size⟩
    have h := walk_prefix target 0 0 entries [] ok (by simpa using fits)
    rw [List.append_nil] at h
    rw [h]
    simp [walk, makoto, covers, size]

/-- A length check implies actual coverage only when the selected IDs are
distinct and each is a candidate. -/
theorem exact_ids {α : Type} [DecidableEq α] (ids candidates : List α)
    (unique : ids.Nodup) (subset : ids ⊆ candidates)
    (size : ids.length = candidates.length) : ids.Perm candidates := by
  induction ids generalizing candidates with
  | nil => simpa using size.symm
  | cons a ids ih =>
    have mem : a ∈ candidates := subset List.mem_cons_self
    apply List.cons_perm_iff_perm_erase.mpr
    refine ⟨mem, ih (candidates.erase a) (List.nodup_cons.mp unique).2 ?_ ?_⟩
    · intro b hb
      have diff : b ≠ a := by intro eq; subst b; exact (List.nodup_cons.mp unique).1 hb
      exact (List.mem_erase_of_ne diff).mpr (subset (List.mem_cons_of_mem a hb))
    · rw [List.length_erase_of_mem mem]
      simp [← size]

theorem equality_coverage {α : Type} [DecidableEq α] (ids candidates : List α)
    (unique : ids.Nodup) (subset : ids ⊆ candidates)
    (accept : equality makoto candidates.length (some ids.length)) :
    ids.Perm candidates := by
  exact exact_ids ids candidates unique subset (Option.some.inj ((equality_iff _ _).mp accept))

theorem range_coverage {α : Type} [DecidableEq α] (entries : List Entry)
    (postings : List (List α)) (candidates : List α)
    (sizes : lengths entries = postings.map List.length)
    (unique : postings.flatten.Nodup) (subset : postings.flatten ⊆ candidates)
    (accept : walk makoto candidates.length 0 0 entries = .accepted) :
    postings.flatten.Perm candidates := by
  apply exact_ids _ _ unique subset
  rw [List.length_flatten, ← sizes]
  exact ((range_iff _ _).mp accept).2.2

end Kasumi.GroupPosting
