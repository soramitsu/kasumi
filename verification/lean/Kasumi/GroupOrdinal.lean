import Kasumi.GroupOrdinalSource

namespace Kasumi.GroupOrdinal
open Source
open GroupTotals.Source (Bins Slot)

/-- Each key contributes at most one string. The field length is
a host usize, and admission checks it before building the dictionary. -/
theorem dictionary_bound (strings : List Bool) (width : strings.length < 2^64)
    (rest : Bool) (ok : admitted (UInt64.ofNat strings.length) rest) :
    (strings.filter id).length ≤ 64 := by
  have := List.length_filter_le id strings
  simp [admitted, UInt64.lt_iff_toNat_lt, Nat.mod_eq_of_lt width] at ok
  omega

theorem inline_eq (count used limit : UInt64) :
    inlineNonempty count = (nonempty count.toNat != 0) ∧
    (inlineAdvance used).toNat = advance used.toNat ∧
    inlinePartition limit used = (partition limit.toNat used.toNat != 0) := by
  refine ⟨?_, ?_, ?_⟩
  · rw [Bool.eq_iff_iff]
    simp [inlineNonempty, nonempty, UInt64.lt_iff_toNat_lt]
    omega
  · simp [inlineAdvance, advance, UInt64.le_iff_toNat_le]
    split <;> simp <;> omega
  · rw [Bool.eq_iff_iff]
    simp [inlinePartition, partition, UInt64.lt_iff_toNat_lt]

theorem slot_eq (used : UInt64) :
    inlineSlot used =
      if used.toNat < 64 then some (advance used.toNat) else none := by
  simp [inlineSlot, UInt64.lt_iff_toNat_lt]
  split
  · rename_i room
    simp [advance, Nat.not_le.mpr room, Nat.mod_eq_of_lt (show used.toNat + 1 < 2^64 by omega)]
  · rfl

def ordinals (bins : Bins) (n : Nat) : List Nat :=
  (List.range n).filter (fun i => countAt bins i > 0)

theorem ordered (bins : Bins) (n : Nat) :
    (ordinals bins n).Pairwise (· < ·) ∧ (ordinals bins n).length ≤ n := by
  refine ⟨List.pairwise_lt_range.sublist (List.filter_sublist ..), ?_⟩
  simpa using List.length_filter_le (fun i => decide (countAt bins i > 0)) (List.range n)

/-- There is one slot for each possible string. Before a write the
number of prior hits is at most the ordinal about to be stored. -/
theorem slot_safe (bins : Bins) (i : Nat) (room : i < 64) :
    let used := (ordinals bins i).length
    used < 64 ∧ inlineSlot (UInt64.ofNat used) = some (used + 1) ∧
      (UInt8.ofNat i).toNat = i := by
  have upto := (ordered bins i).2
  have bound := Nat.lt_of_le_of_lt upto room
  simp [slot_eq, Nat.mod_eq_of_lt (show (ordinals bins i).length < 2^64 by omega), bound,
    advance, Nat.not_le.mpr bound, Nat.mod_eq_of_lt (show i < 2^8 by omega)]

/-- All scanner prefixes equal the original enumeration followed by
a positive-count filter, including when every slot is populated. -/
theorem gather_eq (bins : Bins) (n : Nat) (bound : n ≤ 64) :
    gather bins n = some ((ordinals bins n).length, ordinals bins n) := by
  induction n with
  | zero => simp [gather, ordinals]
  | succ i ih =>
    obtain ⟨_, slot, byte⟩ := slot_safe bins i bound
    have step : ordinals bins (i + 1) =
        ordinals bins i ++ (if countAt bins i > 0 then [i] else []) := by
      by_cases h : 0 < countAt bins i <;> simp [ordinals, List.range_succ, h]
    rw [gather, ih (by omega), step]
    by_cases hit : countAt bins i > 0 <;> simp [nonempty, hit, slot, byte]

theorem clear_eq (bins : Bins) (keys : List Slot) (i : Slot) :
    clear bins keys i = if i ∈ keys then 0 else bins i := by
  induction keys generalizing bins with
  | nil => simp [clear]
  | cons j keys ih =>
    by_cases h : i = j
    · subst j
      simp [clear, ih]
    · simp [clear, ih, h, Ne.symm h]

/-- Membership after the map loop excludes every cleared bin. The
bound on n excludes both special slots even if they remain nonzero. -/
theorem remaining_iff (bins : Bins) (keys : List Slot) (n : Nat)
    (bound : n ≤ 64) (i : Slot) :
    i.val ∈ ordinals (clear bins keys) n ↔
      i.val < n ∧ i.val < 64 ∧ i ∉ keys ∧ 0 < bins i := by
  by_cases taken : i ∈ keys <;>
    simp [ordinals, countAt, i.isLt, clear_eq, taken] <;> omega

theorem mixed_iff (matched : Nat) (entries : List GroupSample.Source.Entry)
    (fallback : GroupSample.Source.fallback matched entries)
    (width : matched ≤ GroupCutoff.Source.maxWord) (xs : List (Option Slot))
    (remaining : xs.length ≤ matched - 8) (keys : List Slot) (n : Nat)
    (bound : n ≤ 64) (i : Slot) :
    let bins := (GroupTotals.Source.walk true (fun _ => 0) xs).1
    i.val ∈ ordinals (clear bins keys) n ↔
      i.val < n ∧ i.val < 64 ∧ i ∉ keys ∧ some i ∈ xs := by
  have hits := (GroupTotals.mixed_eq _ _ fallback width true _ remaining i).1
  simp only [remaining_iff _ _ _ bound, hits, List.count_pos_iff]

/-- The pivot is an existing index in the written slice. At equality
there is no pivot and the original dictionary order is retained. -/
theorem partition_iff (bins : Bins) (n limit : Nat) (bound : n ≤ 64) :
    let used := (ordinals bins n).length
    partition limit used = 1 ↔ limit < used ∧ limit < n ∧ limit < 64 := by
  have := (ordered bins n).2
  simp [partition]
  omega

theorem no_split (select : Nat → List Nat → List Nat) (ids : List Nat)
    (limit : Nat) (fits : ids.length ≤ limit) : page select limit ids = ids := by
  simp [page, partition, Nat.not_lt.mpr fits]

/-- Returning the left slice directly agrees with the earlier Rust
loop's take(limit), including a zero or an oversized limit. -/
theorem page_eq (select : Nat → List Nat → List Nat) (ids : List Nat) (limit : Nat) :
    page select limit ids =
      (if limit < ids.length then select limit ids else ids).take limit := by
  by_cases split : limit < ids.length
  · simp [page, partition, split]
  · have fits := Nat.le_of_not_lt split
    simp [no_split _ _ _ fits, split, List.take_of_length_le fits]

/-- For an in-bounds pivot, assume the host produces a permutation
with its first limit elements at least as good as the rest. No order
within either partition is required. -/
theorem winners (bins : Bins) (n limit : Nat) (bound : n ≤ 64)
    (select : Nat → List Nat → List Nat) (better : Nat → Nat → Prop)
    (host : let ids := ordinals bins n
      limit < ids.length →
      (select limit ids).Perm ids ∧
      ∀ i ∈ (select limit ids).take limit, ∀ j ∈ (select limit ids).drop limit, better i j) :
    let ids := ordinals bins n
    let chosen := page select limit ids
    chosen.length = min limit ids.length ∧ chosen.Nodup ∧
      (∀ i ∈ chosen, i < n ∧ i < 64 ∧ 0 < countAt bins i) ∧
      ∃ rest, (chosen ++ rest).Perm ids ∧ ∀ i ∈ chosen, ∀ j ∈ rest, better i j := by
  let ids := ordinals bins n
  let chosen := page select limit ids
  suffices size : chosen.length = min limit ids.length ∧
      ∃ rest, (chosen ++ rest).Perm ids ∧ ∀ i ∈ chosen, ∀ j ∈ rest, better i j by
    obtain ⟨rest, perm, sep⟩ := size.2
    have unique : ids.Nodup := List.nodup_range.sublist (List.filter_sublist ..)
    refine ⟨size.1, (List.nodup_append.mp (perm.nodup_iff.mpr unique)).1,
      ?_, rest, perm, sep⟩
    intro i hi
    have mem : i ∈ ids := perm.mem_iff.mp (List.mem_append_left rest hi)
    simp [ids, ordinals] at mem
    exact ⟨mem.1, Nat.lt_of_lt_of_le mem.1 bound, mem.2⟩
  by_cases split : limit < ids.length
  · obtain ⟨perm, sep⟩ := host split
    have eq : chosen = (select limit ids).take limit := by simp [chosen, page, partition, split]
    rw [eq]
    exact ⟨by simp [ids, perm.length_eq], (select limit ids).drop limit,
      by rw [List.take_append_drop]; exact perm, sep⟩
  · have fits := Nat.le_of_not_lt split
    have eq : chosen = ids := no_split _ _ _ fits
    rw [eq]
    exact ⟨(Nat.min_eq_right fits).symm, [], by simp, by simp⟩

end Kasumi.GroupOrdinal
