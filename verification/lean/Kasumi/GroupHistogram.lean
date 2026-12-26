import Kasumi.GroupHistogramSource

namespace Kasumi.GroupHistogram
open Source GroupCutoff.Source

theorem merge_eq (total part : Nat) (fits : total + part ≤ maxWord) :
    merge total part = total + part := by
  have h := GroupIntake.accumulate_eq total part (by omega)
  exact h.trans (Nat.min_eq_right fits)

theorem inline_eq (total part : UInt64) :
    inlineMerge total part = merge total.toNat part.toNat ∧
    inlineIncrement total = increment total.toNat := by
  exact ⟨GroupIntake.inline_accumulate_eq total part, GroupIntake.inline_accumulate_eq total 1⟩

theorem overflow_eq (a b : Nat) (fits : a + b ≤ maxWord) :
    overflowing a b = (a + b, false) := by
  have h := Nat.not_lt.mpr fits
  unfold maxWord at fits
  simp [overflowing, h, Nat.mod_eq_of_lt (show a + b < 2^64 by omega)]

/-- The optional entry is the sum-and-carry projection with a carry
decoded as absence. It preserves exact sums at the word limit. -/
theorem checked_carry (a b : Nat) :
    checkedMerge a b = (if (overflowing a b).2 then none else some (overflowing a b).1) := by
  by_cases fits : a + b ≤ maxWord
  · simp [checkedMerge, fits, overflow_eq a b fits]
  · simp [checkedMerge, fits, overflowing, Nat.lt_of_not_ge fits]

theorem checked_scalar (a b : UInt64) :
    (checkedMerge a.toNat b.toNat).getD maxWord = merge a.toNat b.toNat ∧
    (checkedIncrement a.toNat).getD maxWord = increment a.toNat := by
  have eq (x y : Nat) : (checkedMerge x y).getD maxWord = min maxWord (x + y) := by
    unfold checkedMerge
    split
    · rename_i ok
      exact (Nat.min_eq_right ok).symm
    · rename_i large
      exact (Nat.min_eq_left (Nat.le_of_lt (Nat.lt_of_not_ge large))).symm
  rw [← (inline_eq a b).1, ← (inline_eq a b).2]
  exact ⟨eq _ _, eq a.toNat 1⟩

theorem fast_eq (a b : Nat) (fits : a + b ≤ maxWord) :
    fastMerge a b = a + b := congrArg Prod.fst (overflow_eq a b fits)

theorem fast_total (a b : UInt64) (fits : a.toNat + b.toNat ≤ maxWord) :
    fastMerge a.toNat b.toNat = inlineMerge a b := by
  rw [fast_eq _ _ fits, (inline_eq a b).1, merge_eq _ _ fits]

theorem fast_increment (a : UInt64) (fits : a.toNat < maxWord) :
    fastIncrement a.toNat = inlineIncrement a := fast_total a 1 fits

theorem singleton_slot (values rows i : Nat) (array : UInt8)
    (allowed : GroupIntake.Source.dictionary values array rows = 1)
    (found : i < values) : i < 8 := by
  simp [GroupIntake.Source.dictionary] at allowed
  omega

theorem missing_group (bins : Bins) : add bins (.one none) = bins := rfl

/-- A partial bin cannot exceed its posting's length. Singleton contributions
have that property by construction, even for a missing group. -/
def Valid : Posting → Prop
  | .many n (.ok counts) => ∀ i, counts i ≤ n
  | _ => True

theorem contribution_bound (p : Posting) (h : Valid p) (i : Slot) :
    contribution p i ≤ length p := by
  match p with
  | .many _ (.ok _) => exact h i
  | .many _ (.error _) => exact Nat.zero_le _
  | .one none => exact Nat.zero_le _
  | .one (some _) => simp [contribution, length]; split <;> decide

/-- Every updated slot agrees with exact Rust addition, including the
seven unaffected slots of a singleton hit. -/
theorem add_eq (bins : Bins) (p : Posting)
    (fits : ∀ i, bins i + contribution p i ≤ maxWord) (i : Slot) :
    add bins p i = bins i + contribution p i := by
  match p with
  | .many _ (.ok _) => exact fast_eq _ _ (fits i)
  | .many _ (.error _) | .one none => rfl
  | .one (some hit) =>
    by_cases eq : i = hit
    · have hi := fits i
      simp [contribution, eq] at hi
      simpa [add, contribution, fastIncrement, eq] using fast_eq (bins hit) 1 hi
    · simp [add, contribution, eq]

def volume (xs : List Visit) : Nat := (xs.map (fun v => length v.posting)).sum
def sumAt (xs : List Visit) (i : Slot) : Nat := (xs.map (fun v => contribution v.posting i)).sum

def firstError : List Visit → Option Nat
  | [] => none
  | v :: vs => v.cancel.orElse fun _ =>
    match v.posting with
    | .many _ (.error err) => some err
    | _ => firstError vs

def reference (bins : Bins) (xs : List Visit) : Except Nat Bins :=
  match firstError xs with
  | some err => .error err
  | none => .ok (fun i => bins i + sumAt xs i)

theorem sum_bound (xs : List Visit) (valid : ∀ v ∈ xs, Valid v.posting) (i : Slot) :
    sumAt xs i ≤ volume xs := by
  induction xs with
  | nil => exact Nat.le_refl _
  | cons v vs ih =>
    exact Nat.add_le_add (contribution_bound _ (valid v (by simp)) i)
      (ih (fun x h => valid x (by simp [h])))

/-- The fallback returns exactly the per-slot sums or the first host error.
Cancellation is observed before consulting the partial counts. -/
theorem fallback_eq (bins : Bins) (xs : List Visit) (valid : ∀ v ∈ xs, Valid v.posting)
    (fits : ∀ i, bins i + volume xs ≤ maxWord) :
    fallback bins xs = reference bins xs := by
  induction xs generalizing bins with
  | nil => rfl
  | cons v vs ih =>
    have head := valid v (by simp)
    have tail : ∀ w ∈ vs, Valid w.posting := fun w h => valid w (by simp [h])
    have safe (i : Slot) : bins i + contribution v.posting i + volume vs ≤ maxWord := by
      have h := fits i
      change bins i + (length v.posting + volume vs) ≤ maxWord at h
      have := contribution_bound v.posting head i
      omega
    have step := add_eq bins v.posting (fun i => by have := safe i; omega)
    have next := ih (add bins v.posting) tail (fun i => by rw [step]; exact safe i)
    have result : fallback (add bins v.posting) vs =
        match firstError vs with
        | some err => .error err
        | none => .ok (fun i => bins i + sumAt (v :: vs) i) := by
      rw [next, reference]
      simp only [step, sumAt, List.map_cons, List.sum_cons, Nat.add_assoc]
    rcases v with ⟨_ | err, (⟨n, ⟨fail⟩ | ⟨counts⟩⟩ | ⟨hit⟩)⟩
    all_goals first | rfl | exact result

theorem cancel_first (bins : Bins) (p : Posting) (err : Nat) (vs : List Visit) :
    fallback bins (⟨some err, p⟩ :: vs) = .error err := rfl

theorem pair_shortcut (xs : List Visit) (paired : pairable xs) (bins : Bins) :
    classify xs (.ok (some bins)) = .ok bins := by simp [classify, paired]

theorem pair_error (xs : List Visit) (paired : pairable xs) (e : Nat) :
    classify xs (.error e) = .error e := by simp [classify, paired]

/-- Derive the arithmetic bound from the exact selection and cutoff used
by the planner. The pair result is relevant only for a pair of many-ID
postings, and only a declined pair can reach this fallback. -/
theorem selected_eq (get : Nat → Visit) (inputs : List (Option Nat)) (rows : Nat)
    (width : rows ≤ maxWord) (admit : GroupIntake.Source.operands inputs.length = 1)
    (sizes : ∀ p, length (get p).posting ≤ maxWord)
    (cutoff : let counts := GroupIntake.Source.tally (fun p => length (get p).posting) [] 0 0 inputs
              eligible counts.1 counts.2 rows = 1)
    (valid : ∀ p, Valid (get p).posting)
    (pair : Except Nat (Option Bins))
    (declined : pairable ((GroupIntake.Source.collect [] inputs).map get) → pair = .ok none) :
    let xs := (GroupIntake.Source.collect [] inputs).map get
    classify xs pair = reference (fun _ => 0) xs ∧ ∀ i, 2 * sumAt xs i ≤ rows := by
  let xs := (GroupIntake.Source.collect [] inputs).map get
  have bounded : 2 * volume xs ≤ rows := by
    have h := (GroupIntake.tally_eligible_iff _ sizes inputs admit rows width).mp cutoff
    simpa [volume, xs, List.map_map, Function.comp_def] using h.2
  have known : ∀ v ∈ xs, Valid v.posting := by
    intro v mem
    obtain ⟨p, _, rfl⟩ := List.mem_map.mp mem
    exact valid p
  constructor
  · have eq := fallback_eq (fun _ => 0) xs known (fun i => by dsimp; omega)
    change classify xs pair = _
    by_cases h : pairable xs
    · simpa [classify, h, declined h] using eq
    · simpa [classify, h] using eq
  · exact fun i => Nat.le_trans (Nat.mul_le_mul_left _ (sum_bound xs known i)) bounded

theorem output_eq (bins : Bins) (i : Slot) :
    output bins ⟨i.val, by omega⟩ = bins i := by simp [output, i.isLt]

theorem padding_zero (bins : Bins) (i : Fin 64) (h : 8 ≤ i.val) :
    output bins i = 0 := by simp [output, Nat.not_lt.mpr h]

end Kasumi.GroupHistogram
