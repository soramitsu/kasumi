import Kasumi.ClassifierShortSource

namespace Kasumi.ClassifierShort
open Source ClassifierWords

theorem short_iff (n : Nat) : shortKey n = 1 ↔ 8 ≤ n ∧ n ≤ 16 := by
  simp [shortKey]

/-- Both inline checks agree with their source guards, including when
the owner is an arbitrary width outside the short interval. -/
theorem inline_eq (n m : UInt64) :
    inlineShort n = shortKey n.toNat ∧
    (ClassifierEligibility.Source.inlineExact m n = true ↔ m.toNat = n.toNat) := by
  simp [inlineShort, shortKey, UInt64.le_iff_toNat_le, ClassifierEligibility.Source.inlineExact,
    UInt64.toNat_inj]

theorem loads_fit (x y : Bytes) (ok : shortKey x.length = 1)
    (hit : ClassifierEligibility.Source.exactTag y.length x.length = 1) :
    8 ≤ x.length ∧ 8 ≤ y.length ∧ y.length - 8 ≤ 8 := by
  rw [short_iff] at ok
  rw [ClassifierEligibility.exact_iff] at hit
  omega

/-- At eight bytes the first word is the entire key. At nine through
sixteen the two windows cover every byte, even when they overlap. -/
theorem window_order (x y : Bytes) (ok : shortKey x.length = 1)
    (same : y.length = x.length) : windowOrder x y = tag (compare x y) := by
  have h := window x y same.symm ((short_iff _).mp ok)
  unfold windowOrder
  dsimp only
  rw [native_pair]
  split at h <;> rename_i p <;> simp [p, h]

theorem first_tie (x y : Bytes) (ok : shortKey x.length = 1)
    (same : y.length = x.length) (wide : 8 < y.length) (tie : first 8 x = first 8 y) :
    ClassifierWords.Source.word (last 8 x) (last 8 y) = tag (compare x y) := by
  have h := window_order x y ok same
  simpa [windowOrder, native_pair, ClassifierWords.Source.pair, tie, Nat.ne_of_gt wide] using h

/-- An unequal owner width must select ordinary string order before the
owner loads. There is no lower or upper bound on that owner's width. -/
theorem owner_order (x y : Bytes) (ok : shortKey x.length = 1) :
    ownerOrder x y = tag (compare x y) := by
  unfold ownerOrder
  simp only [ClassifierEligibility.exact_iff]
  split
  · exact window_order x y ok ‹_›
  · rfl

theorem owner_equal (x y : Bytes) (ok : shortKey x.length = 1) :
    ownerOrder x y = 1 ↔ x = y := by
  rw [owner_order _ _ ok, ← (show compare x y = .eq ↔ x = y from Std.compare_eq_iff_eq)]
  cases compare x y <;> simp [tag]

theorem dispatch_order (head lo hi total : Nat) (offset : Option Nat) (x y : Bytes) :
    tailOrder head lo hi total offset x y =
      if 8 ≤ head ∧ (total < 64 ∨ offset = none) then some (tag (compare x y)) else none := by
  have key : (if shortKey x.length = 1 then ownerOrder x y else tag (compare x y)) =
      tag (compare x y) := by
    split
    · exact owner_order x y ‹_›
    · rfl
  unfold tailOrder
  dsimp only
  rw [key]
  by_cases small : head ≤ 7
  · simp [ClassifierTiny.Source.lookup, small, show ¬8 ≤ head by omega]
    split <;> simp
  · by_cases few : total < 64
    · simp [ClassifierTiny.Source.lookup, small, show 8 ≤ head by omega, few, Nat.not_le.mpr few]
    · simp [ClassifierTiny.Source.lookup, small, show 8 ≤ head by omega, few, Nat.le_of_not_gt few]

def Source.Posting.owners : Posting → List Bytes
  | .one y => [y]
  | .many keys => keys

theorem contains_iff (x : Bytes) (posting : Posting) :
    containsWith x posting = true ↔ x ∈ posting.owners := by
  cases posting with
  | one y =>
    simp only [containsWith, Posting.owners, beq_iff_eq, List.mem_singleton]
    exact eq_comm
  | many keys =>
    simp only [containsWith, Posting.owners]
    split
    · rename_i ok
      simp [owner_equal _ _ ok]
    · simp

/-- A successful scan counts the exact initial run. The iterator
still starts at the first miss, if there was one. -/
theorem matching_tail (posting : Posting) (xs : List Bytes) :
    matchingTail posting xs =
      ((xs.takeWhile posting.owners.contains).length, xs.dropWhile posting.owners.contains) := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    have hit : containsWith x posting = posting.owners.contains x := by
      apply Bool.eq_iff_iff.mpr
      simp [contains_iff]
    cases h : posting.owners.contains x <;>
      simp only [matchingTail, hit, h, ih, List.takeWhile_cons, List.dropWhile_cons] <;> simp

theorem matching_bound (posting : Posting) (xs : List Bytes) (fits : xs.length < 2^64) :
    (matchingTail posting xs).1 < 2^64 := by
  rw [matching_tail]
  exact Nat.lt_of_le_of_lt (List.takeWhile_prefix posting.owners.contains).length_le fits

/-- The forward accumulator counts the same ordered run as the reference
and leaves the original keys, including the first miss, in the iterator. -/
theorem counted_tail (posting : Posting) (xs : List Bytes) (fits : xs.length < 2^64) :
    countedTail posting xs =
      (.ok (xs.takeWhile posting.owners.contains).length, xs.dropWhile posting.owners.contains) := by
  have run (ys : List Bytes) (count : Nat) :
      ClassifierBins.Source.matched (fun x => .ok (containsWith x posting)) Nat.succ count ys =
        (.ok (count + (matchingTail posting ys).1), (matchingTail posting ys).2) := by
    induction ys generalizing count with
    | nil => rfl
    | cons y ys ih =>
      cases h : containsWith y posting <;>
        simp [ClassifierBins.Source.matched, matchingTail, h, ih, Nat.succ_add, Nat.add_assoc]
  unfold countedTail
  rw [ClassifierBins.matched_eq _ _ _ (by unfold GroupCutoff.Source.maxWord; omega),
      run, matching_tail, Nat.zero_add]

/-- collect_runs already counted the seed. Restoring it to the matched
tail still fits the original posting and the unsigned run count. -/
theorem seeded_run (posting : Posting) (seed : Bytes) (xs : List Bytes) (n : Nat)
    (fits : (seed :: xs).length < 2^64) (ok : (countedTail posting xs).1 = .ok n) :
    1 + n ≤ (seed :: xs).length ∧ 1 + n < 2^64 := by
  simp only [List.length_cons] at fits ⊢
  rw [counted_tail _ _ (by omega)] at ok
  simp only [Except.ok.injEq] at ok
  have := (List.takeWhile_prefix posting.owners.contains (l := xs)).length_le
  omega

end Kasumi.ClassifierShort
