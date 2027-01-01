import Kasumi.ClassifierTinySource

namespace Kasumi.ClassifierTiny
open Source ClassifierWords

theorem lookup_eq (head lo hi total : Nat) :
    lookup head lo hi total = rustLookup head lo hi total := by
  by_cases h : head ≤ 7 <;> simp [lookup, rustLookup, h]

theorem inline_lookup (head lo hi total : UInt64) :
    inlineLookup head lo hi total = lookup head.toNat lo.toNat hi.toNat total.toNat := by
  simp [inlineLookup, lookup, UInt64.le_iff_toNat_le, UInt64.toNat_inj, and_assoc]

theorem tiny_iff (head lo hi total : Nat) :
    lookup head lo hi total ≤ 1 ↔ head ≤ 7 := by
  unfold lookup
  split <;> split <;> simp_all

/-- Only the first surviving ID and the endpoints have this length.
The inner comparator must check both of its own inputs. -/
theorem fixed_iff (head lo hi total : Nat) :
    lookup head lo hi total = 1 ↔ 4 ≤ head ∧ head ≤ 7 ∧ lo = head ∧ hi = head := by
  by_cases h : head ≤ 7
  · simp [lookup, h]
  · simp [lookup, h]
    split <;> decide

theorem admit_iff (width : Nat) : admit width = 1 ↔ width ≤ 7 := by
  simp [admit]

theorem owner_iff (width owner expected : Nat) :
    fixed width owner expected = 1 ↔ width = expected ∧ owner = expected := by
  simp [fixed]

/-- The fixed array conversion succeeds, both four-byte chunks exist,
and the candidate is encodable on every fixed-word path. -/
theorem fixed_load (head lo hi total : Nat) (x y : Bytes)
    (strategy : lookup head lo hi total = 1)
    (guard : fixed x.length y.length head = 1) :
    admit x.length = 1 ∧ y.length = head ∧ 4 ≤ x.length ∧ 4 ≤ y.length := by
  rw [fixed_iff] at strategy
  rw [owner_iff] at guard
  rw [admit_iff]
  omega

theorem inline_eq (w o n : UInt64) :
    (inlineAdmit w = true ↔ admit w.toNat = 1) ∧
    inlineFixed w o n = fixed w.toNat o.toNat n.toNat := by
  simp [inlineAdmit, inlineFixed, admit_iff, fixed, UInt64.le_iff_toNat_le, UInt64.toNat_inj]

/-- Zero through three bytes use zero extension. Four through seven
use overlapping windows. Unequal widths always compare the strings. -/
theorem ordinary_order (x y : Bytes) (ok : admit x.length = 1) :
    ordinary x y = tag (compare x y) := by
  rw [admit_iff] at ok
  unfold ordinary
  simp only [ClassifierEligibility.exact_iff]
  split
  · rename_i eq
    rw [native_word]
    by_cases small : x.length < 4
    · have right : y.length < 4 := eq ▸ small
      simpa only [pack, if_pos small, if_pos right] using single x y eq (by omega)
    · have right : ¬y.length < 4 := eq ▸ small
      simpa only [pack, if_neg small, if_neg right] using tiny x y eq (by omega)
  · rfl

/-- Fixed-width lookup falls back to the ordinary tiny comparator for
a different candidate width, a different owner width, or both. -/
theorem specialized_order (x y : Bytes) (ok : admit x.length = 1)
    (n : Nat) (valid : 4 ≤ n ∧ n ≤ 7) :
    specialized x y n = tag (compare x y) := by
  unfold specialized
  simp only [owner_iff]
  split
  · rename_i h
    rw [native_word, pack, if_neg (by omega)]
    exact tiny x y (by omega) (by omega)
  · exact ordinary_order x y ok

theorem dispatch_order (head lo hi total : Nat) (x y : Bytes) :
    dispatch head lo hi total x y =
      if head ≤ 7 then some (tag (compare x y)) else none := by
  unfold dispatch
  dsimp only
  simp only [tiny_iff]
  by_cases valid : head ≤ 7
  · simp only [if_pos valid]
    split
    · rename_i ok
      split
      · rename_i h
        have bounds := (fixed_iff _ _ _ _).mp h
        rw [specialized_order x y ok head ⟨bounds.1, valid⟩]
      · rw [ordinary_order x y ok]
    · rfl
  · simp [valid]

theorem equality_iff (head lo hi total : Nat) (x y : Bytes) :
    dispatch head lo hi total x y = some 1 ↔ head ≤ 7 ∧ x = y := by
  rw [dispatch_order, ← (show compare x y = .eq ↔ x = y from Std.compare_eq_iff_eq)]
  by_cases h : head ≤ 7 <;> cases compare x y <;> simp [tag, h]

end Kasumi.ClassifierTiny
