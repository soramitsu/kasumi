import Kasumi.GroupRequestSource

namespace Kasumi.GroupRequest
open Source ClassifierWords GroupCutoff.Source

/-- Generated Rust and source decisions agree for every word and byte input. -/
theorem inline_eq (flag : UInt8) (x y : UInt64) :
    inlineRanks flag x = ranks flag x.toNat ∧
    inlineComplete x y = complete x.toNat y.toNat ∧
    inlineWithin x y = (within x.toNat y.toNat == 1) ∧
    inlineSelective x y flag = selective x.toNat y.toNat flag := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · by_cases h : flag = 0 <;> simp [inlineRanks, ranks, h, ← UInt64.toNat_inj]
  · by_cases h : x.toNat = 0 <;> simp [inlineComplete, complete, ← UInt64.toNat_inj, h]
  · rw [Bool.eq_iff_iff]
    simp [inlineWithin, within, UInt64.le_iff_toNat_le]
  · by_cases h : flag = 1 <;> simp [inlineSelective, selective, h, UInt64.le_iff_toNat_le]

/-- A short byte slice cannot match the prefix. The check works even if
the first eight bytes of a longer field end inside a UTF-8 character. -/
theorem prefix_iff (bytes : Bytes) :
    firstWord bytes = 3420028085488415535 ↔ valuesPrefix <+: bytes := by
  have len : valuesPrefix.length = 8 := by decide
  unfold firstWord
  split
  · rename_i long
    have size := List.length_take_of_le long
    have code : (load 8 valuesPrefix).toNat = 3420028085488415535 := by decide
    have order := single (bytes.take 8) valuesPrefix (size.trans len.symm) (Nat.le_of_eq size)
    rw [word_order] at order
    have inj {a b : Ordering} : tag a = tag b → a = b := by
      cases a <;> cases b <;> decide
    rw [← code, ← Nat.compare_eq_eq, inj order, Std.compare_eq_iff_eq, List.prefix_iff_eq_take, len,
      eq_comm]
  · rename_i short
    exact iff_of_false (by decide) (fun h => short (len ▸ h.length_le))

theorem matches_head_iff (bytes : Bytes) :
    matchesHead bytes ↔ firstWord bytes = 3420028085488415535 := by
  have code : bigEndianBytes 3420028085488415535 = valuesPrefix := by decide
  have len : valuesPrefix.length = 8 := by decide
  rw [prefix_iff]
  by_cases h : 8 ≤ bytes.length
  · simp [matchesHead, h, code, List.prefix_iff_eq_take, len]
    exact eq_comm
  · exact iff_of_false (by simp [matchesHead, h]) (fun hp => h (len ▸ hp.length_le))

/-- The lazy Boolean helper agrees with the word-based Makoto export.
For an unlimited request the field supplier need not be inspected. -/
theorem inline_prefix_eq (limited : Bool) (getField : Unit → Option Bytes) :
    inlinePrefix limited getField =
      (if !limited then ranks 0 0 == 1
       else ranks 1 (firstWord ((getField ()).getD [])) == 1) := by
  cases limited with
  | false => rfl
  | true =>
    unfold inlinePrefix
    cases getField () with
    | none => decide
    | some bytes =>
      rw [Bool.eq_iff_iff]
      simp [ranks, matches_head_iff]

theorem ranks_eq (limited : Bool) (field : Option Bytes) :
    rankCounts limited field = rustRanks limited field := by
  unfold rankCounts
  rw [inline_prefix_eq]
  cases limited with
  | false => rfl
  | true =>
    cases field with
    | none => decide
    | some bytes =>
      rw [Bool.eq_iff_iff]
      simp [rustRanks, ranks, prefix_iff, List.isPrefixOf_iff_prefix]

theorem selective_bool_eq (n rows : UInt64) (ranked : Bool) :
    inlineSelectiveBool n rows ranked =
      (selective n.toNat rows.toNat (if ranked then 1 else 0) == 1) := by
  rw [Bool.eq_iff_iff]
  cases ranked <;> simp [inlineSelectiveBool, selective, UInt64.le_iff_toNat_le]

theorem selective_iff (n rows : Nat) (ranked : Bool) :
    selective n rows (if ranked then 1 else 0) = 1 ↔ ranked ∧ 2 * n ≤ rows := by
  cases ranked <;> simp [selective] <;> omega

/-- Only available estimates consume the cutoff, so a missing estimate
requires no bound on dictionary size. -/
theorem posting_eq (limited : Bool) (field : Option Bytes)
    (n rows values documents upper : Nat) (estimate : Option Nat)
    (valid : ∀ cost, estimate = some cost → 1 ≤ values ∧ values ≤ 8) :
    posting limited field n rows values documents upper estimate =
      rustPosting limited field n rows values documents upper estimate := by
  rw [Bool.eq_iff_iff]
  cases estimate with
  | none => simp [posting, rustPosting, complete, within]
  | some cost =>
    simp [posting, rustPosting, complete, within, selective, ranks_eq, and_assoc,
      GroupCutoff.budget_eq documents upper 1 values (by decide) (valid cost rfl)]

theorem posting_iff (limited : Bool) (field : Option Bytes)
    (n rows values documents upper : Nat) (estimate : Option Nat)
    (valid : ∀ cost, estimate = some cost → 1 ≤ values ∧ values ≤ 8) :
    posting limited field n rows values documents upper estimate ↔
      n = 0 ∨ n = rows ∨ upper ≤ documents ∨
      (rustRanks limited field ∧ 2 * n ≤ rows ∧
        ∃ cost, estimate = some cost ∧ cost ≤ documents ∧ cost < upper) := by
  rw [posting_eq _ _ _ _ _ _ _ _ valid]
  by_cases early : n = 0 ∨ n = rows
  · rcases early with h | h <;> simp [rustPosting, h]
  by_cases ordered : upper ≤ documents
  · simp [rustPosting, ordered]
  cases estimate <;> cases h : rustRanks limited field <;>
    simp [rustPosting, rustBudget, early, ordered, h] <;> omega

end Kasumi.GroupRequest
