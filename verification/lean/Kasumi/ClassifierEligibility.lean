import Kasumi.ClassifierEligibilitySource

namespace Kasumi.ClassifierEligibility
open Source ClassifierWords ClassifierOffset

theorem exact_iff (w expected : Nat) : exactTag w expected = 1 ↔ w = expected := by
  simp [exactTag]

theorem fits_iff (w n : Nat) : fitsTag w n = 1 ↔ n + 8 ≤ w := by
  simp [fitsTag]
  omega

/-- The inline predicate tests the remaining byte count only after the
offset guard. No assumption on the input widths is needed. -/
theorem inline_eq (w n : UInt64) :
    (inlineExact w n = true ↔ exactTag w.toNat n.toNat = 1) ∧
    (inlineFits w n = true ↔ fitsTag w.toNat n.toNat = 1) := by
  constructor
  · simp [inlineExact, exact_iff, UInt64.toNat_inj]
  · by_cases h : n ≤ w
    · have le := UInt64.le_iff_toNat_le.mp h
      simp [inlineFits, h, UInt64.le_iff_toNat_le, UInt64.toNat_sub_of_le _ _ h, fits_iff]
      omega
    · have gt := mt UInt64.le_iff_toNat_le.mpr h
      simp [inlineFits, h, fits_iff]
      omega

/-- For a byte slice the Rust reference first takes the range n.. and then
requires a complete first chunk. Short keys remain on the ordinary path. -/
theorem first_chunk (x : Bytes) (n : Nat) :
    fitsTag x.length n = 1 ↔ n ≤ x.length ∧ 8 ≤ (x.drop n).length := by
  rw [fits_iff, List.length_drop]
  omega

/-- Width construction at the caller is safe even when other keys have
fewer bytes than the minimum candidate in lexicographic order. -/
theorem word_bound (lo hi : Bytes) (ends : List Bytes) (n : Nat)
    (ok : ClassifierOffset.Source.offset lo hi ends = some n) (limit : lo.length < 2^64) :
    n + 8 < 2^64 :=
  Nat.lt_of_le_of_lt (result lo hi ends n ok).1 limit

theorem suffix_order (x y : Bytes) (n : Nat) (agree : Agree x y n) :
    suffixOrder x y (n + 8) = tag (compare x y) := by
  unfold suffixOrder
  split
  · rename_i h
    rw [exact_iff, exact_iff] at h
    have right : y.length = n + 8 := h.2.trans h.1
    simpa only [last, h.1, right, Nat.add_sub_cancel] using suffix_cmp x y n agree h.1 right
  · rfl

theorem prefix_order (x y : Bytes) (n : Nat) (agree : Agree x y n) :
    prefixOrder x y n = tag (compare x y) := by
  unfold prefixOrder
  split
  · rename_i h
    exact prefix_cmp x y n agree ((fits_iff _ _).mp h.1) ((fits_iff _ _).mp h.2)
  · rfl

/-- The selected comparison agrees with full byte order for every pair in
the inspected intervals, including missing words and ties on a prefix. -/
theorem dispatch_order (lo hi : Bytes) (ends : List Bytes) (n : Nat)
    (ok : ClassifierOffset.Source.offset lo hi ends = some n)
    (head x y : Bytes) (hx : Inside lo hi ends x) (hy : Inside lo hi ends y) :
    dispatch head x y n = tag (compare x y) := by
  have agree := comparison_prefix lo hi ends n ok x y hx hy
  simp [dispatch, suffix_order x y n agree, prefix_order x y n agree]

/-- A comparison reports equality precisely on matching keys, even when an
eight-byte probe ties and the remainder of the key decides the result. -/
theorem equality_iff (lo hi : Bytes) (ends : List Bytes) (n : Nat)
    (ok : ClassifierOffset.Source.offset lo hi ends = some n)
    (head x y : Bytes) (hx : Inside lo hi ends x) (hy : Inside lo hi ends y) :
    dispatch head x y n = 1 ↔ x = y := by
  rw [dispatch_order _ _ _ _ ok _ _ _ hx hy, ← (show compare x y = .eq ↔ x = y from Std.compare_eq_iff_eq)]
  cases compare x y <;> decide

end Kasumi.ClassifierEligibility
