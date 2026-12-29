import Kasumi.ClassifierCursorSource

namespace Kasumi.ClassifierCursor
open Source

theorem eligible_iff (total : Nat) : eligible total = 1 ↔ rustEligible total := by
  simp [eligible, rustEligible]

theorem pair_iff (left right : Nat) : pair left right = 1 ↔ rustPair left right := by
  simp [pair, rustPair]
  omega

/-- The multiply branch is taken only while its product fits a word. -/
theorem cutoff (total : Nat) :
    total ≤ 1152921504606846975 ↔ 16 * total ≤ maxWord := by
  unfold maxWord
  omega

theorem posting_iff (length total : Nat) (fits : length ≤ maxWord) :
    posting length total = 1 ↔ length ≤ 16 * total := by
  unfold posting
  split
  · have := cutoff total
    omega
  · simp

theorem saturated (length total : Nat) (fits : length ≤ maxWord) :
    posting length total = 1 ↔ rustPosting length total := by
  rw [posting_iff _ _ fits]
  unfold rustPosting
  omega

/-- On an admitted nonempty posting, subtracting before the division
avoids an overflowing addition even near the largest machine length. -/
theorem admitted (length total : Nat) (fits : length ≤ maxWord) (positive : 0 < length)
    (start : eligible total = 1) (accept : posting length total = 1) :
    lookahead length total = rustLookahead length total ∧
    2 ≤ lookahead length total ∧ lookahead length total ≤ 32 := by
  have ht : total ≥ 64 := (eligible_iff total).mp start
  have hn := (posting_iff length total fits).mp accept
  have pos : 0 < total := by omega
  have spacing : (length - 1) / total < 16 :=
    (Nat.div_lt_iff_lt_mul pos).mpr (by omega)
  have add : length + total - 1 = length - 1 + total := by omega
  unfold lookahead rustLookahead
  rw [if_neg (by omega)]
  dsimp only
  rw [if_neg (by omega), add, Nat.add_div_right _ pos]
  have bounds (gap : Nat) (h : gap < 16) :
      2 ≤ 2 * (1 + gap) ∧ 2 * (1 + gap) ≤ 32 := by omega
  exact ⟨congrArg (2 * ·) (Nat.add_comm 1 _), bounds _ spacing⟩

end Kasumi.ClassifierCursor
