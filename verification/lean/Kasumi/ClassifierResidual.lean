import Kasumi.ClassifierResidualSource

namespace Kasumi.ClassifierResidual
open Source ClassifierBins.Source GroupHistogram.Source
open GroupCutoff.Source (maxWord)

/-- A carry stops the fold, even when the wrapped sum would match the
collection size. Every prefix is representable when the full sum is. -/
theorem checked_eq (acc : Nat) (ns : List Nat) (fits : acc ≤ maxWord) :
    checked acc ns = if acc + ns.sum ≤ maxWord then some (acc + ns.sum) else none := by
  induction ns generalizing acc with
  | nil => simp [checked, fits]
  | cons n ns ih =>
    by_cases step : acc + n ≤ maxWord
    · simp [checked, checkedMerge, step, ih _ step, Nat.add_assoc]
    · have fail : ¬ acc + (n + ns.sum) ≤ maxWord := by omega
      simp [checked, checkedMerge, step, fail]

theorem limit_eq (size total values : Nat) :
    limit size total values =
      if size ≠ 0 ∧ total = size ∧ values ≠ 0 then values - 1 else values := by
  unfold limit
  split <;> split <;> omega

theorem inline_limit (s t v : UInt64) :
    (inlineLimit s t v).toNat = limit s.toNat t.toNat v.toNat := by
  simp only [inlineLimit, Bool.or_eq_true, beq_iff_eq, bne_iff_ne, ← UInt64.toNat_inj,
    UInt64.toNat_zero, Ne, or_assoc, limit]
  split
  · rfl
  · rename_i h
    exact UInt64.toNat_sub_of_le v 1 (by simp [UInt64.le_iff_toNat_le]; omega)

theorem inline_reduced (s t v : UInt64) :
    (inlineReduced s t v).map UInt64.toNat = reduced s.toNat t.toNat v.toNat := by
  simp only [inlineReduced, Bool.and_eq_true, beq_iff_eq, bne_iff_ne, ← UInt64.toNat_inj,
    UInt64.toNat_zero, Ne, and_assoc, reduced]
  split
  · have le : (1 : UInt64) ≤ v := by simp [UInt64.le_iff_toNat_le]; omega
    simp [UInt64.toNat_sub_of_le _ _ le]
  · rfl

theorem reduced_eq (s t v : Nat) :
    reduced s t v = (if limit s t v < v then some (limit s t v) else none) := by
  rw [limit_eq]
  unfold reduced
  split <;> simp_all <;> omega

theorem inline_prefer (flag : UInt8) (i r : UInt64) :
    (inlinePrefer flag i r).toNat = prefer flag i.toNat r.toNat := by
  simp [inlinePrefer, prefer]
  split <;> rfl

/-- The length fold runs only for a positive resident size. Replacing a
failed fold by zero cannot satisfy the equality to that size. -/
theorem zero_default (size values : Nat) (total : Option Nat) (positive : 0 < size) :
    reduced size (total.getD 0) values = match total with
      | none => none
      | some n => reduced size n values := by
  cases total with
  | none => simp [reduced, Nat.ne_of_lt positive]
  | some => rfl

theorem positive_last (n : Nat) (ns : List Nat) :
    last (some (n+1)) ns = match checked 0 ns with
      | none => none
      | some total => reduced (n+1) total ns.length := rfl

theorem last_eq (size : Nat) (ns : List Nat) (width : size ≤ maxWord) :
    last (some size) ns =
      if size ≠ 0 ∧ ns.sum = size then some (ns.length - 1) else none := by
  cases size with
  | zero => simp [last]
  | succ n =>
    cases ns with
    | nil => simp [positive_last, checked, reduced]
    | cons x xs =>
      by_cases fits : x + xs.sum ≤ maxWord
      · by_cases same : x + xs.sum = n + 1
        · simp [positive_last, checked_eq 0 _ (Nat.zero_le _), same, width, reduced]
        · simp [positive_last, checked_eq 0 _ (Nat.zero_le _), fits, same, reduced]
      · have ne : x + xs.sum ≠ n + 1 := by omega
        simp [positive_last, checked_eq 0 _ (Nat.zero_le _), fits, ne]

theorem enabled_iff (size : Nat) (ns : List Nat) (width : size ≤ maxWord) :
    enabled (some size) ns ↔ size ≠ 0 ∧ ns.sum = size := by
  rw [enabled, last_eq _ _ width]
  split <;> simp_all

theorem unknown (ns : List Nat) : last none ns = none ∧ last (some 0) ns = none := ⟨rfl, rfl⟩

theorem overflow (size : Nat) (ns : List Nat) (large : maxWord < ns.sum) :
    last (some size) ns = none := by
  cases size with
  | zero => rfl
  | succ n => simp [positive_last, checked_eq 0 ns (Nat.zero_le _), Nat.not_le.mpr large]

theorem last_active (u : Option Nat) (ns : List Nat) (i : Nat) (got : last u ns = some i) :
    i + 1 = ns.length := by
  rcases u with _ | (_ | n)
  · contradiction
  · contradiction
  simp only [positive_last, reduced_eq] at got
  split at got
  · contradiction
  · split at got
    · simp only [Option.some.injEq] at got
      rename_i lt
      rw [got] at lt
      unfold limit at got
      split at got <;> omega
    · contradiction

/-- Lifting the total function distinguishes two absent inputs from a
present ordinal of zero. Unused payloads may be arbitrary. -/
theorem optional_eq (h r : Option Nat) (absentHit absentResidual : Nat) :
    optional h r =
      if h.isSome || r.isSome then
        some (prefer (if h.isSome then 1 else 0) (h.getD absentHit) (r.getD absentResidual))
      else none := by
  cases h <;> cases r <;> simp [Source.optional, prefer, Option.or]

theorem probes_present (r : Option Nat) (d : Nat) :
    resolve r (some d) = some (probes r d) := by
  cases r <;> rfl

theorem probes_eq (r : Option Nat) (d : Nat) (valid : ∀ i, r = some i → i < d) :
    probes r d = r.getD d ∧ probes r d ≤ d := by
  cases r with
  | none => exact ⟨rfl, Nat.le_refl _⟩
  | some i => exact ⟨rfl, Nat.le_of_lt (valid i rfl)⟩

theorem resolve_eq (h r : Option Slot) :
    resolve (h.map Fin.val) (r.map Fin.val) = (h.or r).map Fin.val := by
  cases h <;> rfl

theorem resolve_active (h r : Option Nat) (d : Nat)
    (valid : ∀ i, r = some i → i < d)
    (probe : ∀ i, h = some i → i < probes r d) (i : Nat) (got : resolve h r = some i) :
    i < d := by
  cases h with
  | none => exact valid i got
  | some k =>
    have eq : k = i := Option.some.inj got
    subst k
    exact Nat.lt_of_lt_of_le (probe i rfl) (probes_eq _ _ valid).2

/-- Equal cardinality plus containment and a duplicate-free union imply
coverage. Use distinct resident IDs as the finite collection. -/
private theorem complete (xs ys : List Nat) (unique : xs.Nodup) (resident : ys.Nodup)
    (sub : xs ⊆ ys) (eq : xs.length = ys.length) : ys ⊆ xs := by
  induction xs generalizing ys with
  | nil => cases ys <;> simp_all
  | cons x xs ih =>
    have hx : x ∈ ys := sub (by simp)
    obtain ⟨fresh, unique⟩ := List.nodup_cons.mp unique
    have tail : xs ⊆ ys.erase x := by
      intro y hy
      exact (resident.mem_erase_iff).mpr ⟨by rintro rfl; contradiction, sub (by simp [hy])⟩
    have rest := ih _ unique (resident.erase x) tail (by rw [List.length_erase_of_mem hx, ← eq]; simp)
    intro y hy
    by_cases equal : y = x
    · simp [equal]
    · exact List.mem_cons_of_mem _ (rest (resident.mem_erase_iff.mpr ⟨equal, hy⟩))

def Contains (groups : List (List Nat)) (i : Slot) (doc : Nat) : Prop :=
  doc ∈ groups[i.val]?.getD []

theorem resident_group (groups : List (List Nat)) (ids : List Nat) (doc : Nat)
    (distinct : groups.flatten.Nodup) (unique : ids.Nodup) (sub : groups.flatten ⊆ ids)
    (resident : doc ∈ ids) (width : ids.length ≤ maxWord) (small : groups.length ≤ 8)
    (ok : enabled (some ids.length) (groups.map List.length)) :
    ∃ j : Slot, j.val < groups.length ∧ Contains groups j doc := by
  have card : groups.flatten.length = ids.length := by
    rw [List.length_flatten]
    exact ((enabled_iff _ _ width).mp ok).2
  have all := complete _ _ distinct unique sub card
  obtain ⟨group, member, found⟩ := List.mem_flatten.mp (all resident)
  obtain ⟨j, h, rfl⟩ := List.getElem_of_mem member
  refine ⟨⟨j, by omega⟩, h, ?_⟩
  simpa [Contains, List.getElem?_eq_getElem h] using found

-- Every original dictionary ordinal still occurs among the active slots.
def Present (ord : Order) (d : Nat) : Prop :=
  ∀ j : Slot, j.val < d → ∃ i : Slot, i.val < d ∧ ord i = j

theorem initial (d : Nat) : Present id d := fun j h => ⟨j, h, rfl⟩

theorem after_swap (ord : Order) (d : Nat) (present : Present ord d)
    (hit : Slot) (active : hit.val < d) : Present (swap ord hit) d := by
  intro j hj
  obtain ⟨i, hi, rfl⟩ := present j hj
  by_cases front : i = 0
  · subst i
    exact ⟨hit, active, (ClassifierBins.swap_front ord hit).2⟩
  by_cases same : i = hit
  · subst i
    exact ⟨0, by simp; omega, (ClassifierBins.swap_front ord hit).1⟩
  exact ⟨i, hi, by simp [swap, front, same]⟩

/-- Missing every explicit probe forces a resident hit at the current
last slot. In particular this slot may hold a different original ordinal
after a prior residual hit was moved to the front. -/
theorem missed_last (groups : List (List Nat)) (doc : Nat) (ord : Order) (last : Slot)
    (present : Present ord groups.length) (final : last.val + 1 = groups.length)
    (found : ∃ j : Slot, j.val < groups.length ∧ Contains groups j doc)
    (miss : ∀ i : Slot, i.val < last.val → ¬ Contains groups (ord i) doc) :
    Contains groups (ord last) doc := by
  obtain ⟨j, active, member⟩ := found
  obtain ⟨i, small, rfl⟩ := present j active
  have ge : ¬ i.val < last.val := fun h => miss i h member
  have same : i = last := Fin.ext (by omega)
  exact same ▸ member

/-- A nonresident query scans all active postings and cannot infer any
membership from a miss, even if the posting lengths happen to cover. -/
theorem nonresident (ns : List Nat) :
    probes (last none ns) ns.length = ns.length ∧ resolve none (last none ns) = none := by
  exact ⟨rfl, rfl⟩

theorem explicit_hit (hit : Slot) (r : Option Nat) :
    resolve (some hit.val) r = some hit.val := by
  rfl

theorem forced_hit (groups : List (List Nat)) (ids : List Nat) (doc : Nat)
    (distinct : groups.flatten.Nodup) (unique : ids.Nodup) (sub : groups.flatten ⊆ ids)
    (resident : doc ∈ ids) (width : ids.length ≤ maxWord) (small : groups.length ≤ 8)
    (ord : Order) (present : Present ord groups.length) (i : Slot)
    (got : last (some ids.length) (groups.map List.length) = some i.val)
    (miss : ∀ j : Slot, j.val < probes (some i.val) groups.length → ¬ Contains groups (ord j) doc) :
    resolve none (some i.val) = some i.val ∧ Contains groups (ord i) doc ∧
      Present (swap ord i) groups.length := by
  have active := last_active _ _ _ got
  rw [List.length_map] at active
  have covered : enabled (some ids.length) (groups.map List.length) := by simp [enabled, got]
  have found := resident_group _ _ _ distinct unique sub resident width small covered
  exact ⟨rfl, missed_last _ _ _ _ present active found miss,
    after_swap _ _ present i (by omega)⟩

end Kasumi.ClassifierResidual
