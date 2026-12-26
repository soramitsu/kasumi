import Kasumi.GroupBoundsSource

namespace Kasumi.GroupBounds
open Source

/-- Each new owner creates a pair with each former owner. -/
theorem pairs_succ (n : Nat) : rustPairs (n + 1) = rustPairs n + n := by
  unfold rustPairs
  rw [Nat.add_sub_cancel]
  cases n with
  | zero => decide
  | succ m =>
    rw [Nat.succ_sub_one, Nat.succ_mul (m + 1), Nat.mul_succ (m + 1)]
    omega

private theorem square (n : Nat) : n * n = rustPairs n + (rustPairs n + n) := by
  induction n with
  | zero => rfl
  | succ n ih =>
    rw [pairs_succ, Nat.succ_mul, Nat.mul_succ]
    omega

/-- The line through the pair counts at k and k+1 lies strictly below
the pair counts at every other natural number. -/
private theorem tangent (x k : Nat) :
    x * k ≤ rustPairs x + (rustPairs k + k) ∧
    (x * k = rustPairs x + (rustPairs k + k) ↔ k ≤ x ∧ x ≤ k + 1) := by
  induction k generalizing x with
  | zero =>
    cases x with
    | zero => decide
    | succ x =>
      rw [pairs_succ, Nat.mul_zero]
      cases x with
      | zero => decide
      | succ => omega
  | succ k ih =>
    cases x with
    | zero =>
      rw [Nat.zero_mul]
      omega
    | succ x =>
      have := ih x
      rw [pairs_succ, pairs_succ, Nat.succ_mul, Nat.mul_succ]
      omega

private theorem sum_tangent (xs : List Nat) (k : Nat) :
    xs.sum * k ≤ (xs.map rustPairs).sum + xs.length * (rustPairs k + k) ∧
    (xs.sum * k = (xs.map rustPairs).sum + xs.length * (rustPairs k + k) ↔
      ∀ x ∈ xs, k ≤ x ∧ x ≤ k + 1) := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    have point := tangent x k
    simp only [List.map_cons, List.sum_cons, List.length_cons, Nat.succ_mul,
      Nat.add_mul, List.forall_mem_cons]
    rw [← ih.2, ← point.2]
    omega

private theorem minimum_aux (xs : List Nat) :
    minimumPairs xs.sum xs.length ≤ (xs.map rustPairs).sum ∧
    ((xs.map rustPairs).sum = minimumPairs xs.sum xs.length ↔
      ∀ x ∈ xs, xs.sum / xs.length ≤ x ∧ x ≤ xs.sum / xs.length + 1) := by
  let k := xs.sum / xs.length
  have h := sum_tangent xs k
  have eq : xs.sum * k = minimumPairs xs.sum xs.length + xs.length * (rustPairs k + k) := by
    calc
      xs.sum * k = (xs.length * k + xs.sum % xs.length) * k :=
        congrArg (· * k) (Nat.div_add_mod xs.sum xs.length).symm
      _ = _ := by
        rw [Nat.add_mul, Nat.mul_assoc, square, Nat.mul_add, Nat.mul_add]
        unfold minimumPairs
        dsimp only [k]
        omega
  dsimp only [k] at h eq
  rw [← h.2]
  omega

private theorem uniform (xs : List Nat) (k : Nat) (lower : ∀ x ∈ xs, k ≤ x) :
    xs.length * k ≤ xs.sum ∧ (xs.length * k = xs.sum → ∀ x ∈ xs, x = k) := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    simp only [List.forall_mem_cons] at lower
    have := ih lower.2
    simp only [List.sum_cons, List.length_cons, List.forall_mem_cons, Nat.succ_mul]
    refine ⟨by omega, fun eq => ⟨by omega, this.2 (by omega)⟩⟩

/-- Summing the tangent inequality gives the exact minimum for the
partition. With no remainder, every posting must meet the floor. -/
theorem minimum_iff (xs : List Nat) :
    minimumPairs xs.sum xs.length ≤ (xs.map rustPairs).sum ∧
    ((xs.map rustPairs).sum = minimumPairs xs.sum xs.length ↔
      ∀ x ∈ xs, xs.sum / xs.length ≤ x ∧
        x ≤ xs.sum / xs.length + (if xs.sum % xs.length = 0 then 0 else 1)) := by
  obtain ⟨bound, flat⟩ := minimum_aux xs
  refine ⟨bound, flat.trans ?_⟩
  split
  · rename_i exactDivision
    constructor
    · intro h x hx
      have sums := Nat.div_add_mod xs.sum xs.length
      have u := uniform xs (xs.sum / xs.length) fun y hy => (h y hy).1
      have := u.2 (by omega) x hx
      omega
    · intro h x hx
      have := h x hx
      omega
  · rfl

private theorem conservative (xs : List Nat) (peak : Nat) (bound : ∀ x ∈ xs, x ≤ peak) :
    xs.sum ≤ xs.length * peak ∧ (∀ x ∈ xs, xs.sum ≤ x + (xs.length - 1) * peak) := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    simp only [List.forall_mem_cons] at bound
    obtain ⟨sum, tail⟩ := ih bound.2
    simp only [List.length_cons, List.sum_cons, List.forall_mem_cons, Nat.succ_mul,
      Nat.add_sub_cancel]
    refine ⟨by omega, by omega, ?_⟩
    intro y hy
    have := tail y hy
    have len : xs.length * peak = (xs.length - 1) * peak + peak := by
      have pos := List.length_pos_of_mem hy
      exact (congrArg (· * peak) (Nat.sub_add_cancel pos)).symm.trans (Nat.succ_mul _ _)
    omega

private theorem rust_contains (xs : List Nat) (peak : Nat) (fits : xs.sum < 2^64)
    (sizes : ∀ x ∈ xs, 1 ≤ x ∧ x ≤ peak) (x : Nat) (hx : x ∈ xs) :
    let b := rustWhole xs.sum xs.length peak (xs.map rustPairs).sum
    b.1 ≤ x ∧ x ≤ b.2 := by
  unfold rustWhole
  dsimp only
  split
  · rename_i test
    exact (minimum_iff xs).2.mp test.2.2 x hx
  · have := (conservative xs peak fun y hy => (sizes y hy).2).2 x hx
    have size := sizes x hx
    omega

private theorem product_fits (n : Nat) (fits : n < 2^64) : n * n < 2^128 :=
  Nat.mul_lt_mul_of_le_of_lt (c := 2^64) (d := 2^64) (Nat.le_of_lt fits) fits (by decide)

theorem partition_fits (xs : List Nat) (fits : xs.sum < 2^64) :
    (xs.map rustPairs).sum < 2^128 := by
  have bound : (xs.map rustPairs).sum ≤ xs.sum * xs.sum := by
    clear fits
    induction xs with
    | nil => simp
    | cons x xs ih =>
      simp only [List.map_cons, List.sum_cons]
      rw [Nat.add_mul, Nat.mul_add, Nat.mul_add]
      have := square x
      omega
  exact Nat.lt_of_le_of_lt bound (product_fits _ fits)

theorem minimum_fits (rows values : Nat) (fits : rows < 2^64) (positive : 0 < values) :
    let k := rows / values
    let e := rows % values
    e * k < 2^64 ∧ values * rustPairs k + e * k < 2^128 ∧
    k + (if e = 0 then 0 else 1) < 2^64 := by
  let k := rows / values
  let e := rows % values
  have eq : values * k + e = rows := Nat.div_add_mod rows values
  have small : e * k ≤ values * k := Nat.mul_le_mul_right _ (Nat.le_of_lt (Nat.mod_lt _ positive))
  have le : k ≤ rows := Nat.div_le_self _ _
  have bound : values * rustPairs k + e * k ≤ rows * rows := by
    calc
      _ ≤ values * (k * k) + e * k :=
        Nat.add_le_add_right (Nat.mul_le_mul_left _ (by rw [square k]; exact Nat.le_add_right _ _)) _
      _ = (values * k + e) * k := by rw [Nat.add_mul, Nat.mul_assoc]
      _ ≤ rows * rows := Nat.mul_le_mul (Nat.le_of_eq eq) le
  have kpos : k ≤ values * k := by simpa using Nat.mul_le_mul_right k positive
  change e * k < _ ∧ _ ∧ k + (if e = 0 then 0 else 1) < _
  exact ⟨by omega, Nat.lt_of_le_of_lt bound (product_fits _ fits), by split <;> omega⟩

private theorem choose_eq (n : Nat) (fits : n < 2^64) : choose n = rustPairs n := by
  have product : n * (n - 1) < 2^128 :=
    Nat.lt_of_le_of_lt (Nat.mul_le_mul_left _ (Nat.sub_le _ _)) (product_fits _ fits)
  unfold choose rustPairs
  split
  · subst n
    rfl
  · rw [Nat.mod_eq_of_lt product, Nat.shiftRight_eq_div_pow]

private theorem join_words (n : Nat) (fits : n < 2^128) :
    join (words n).1 (words n).2 = n := by
  have high : n / 2^64 < 2^64 := (Nat.div_lt_iff_lt_mul (by decide)).mpr fits
  have shift : (n / 2^64) <<< 64 < 2^128 := by
    rw [Nat.shiftLeft_eq]
    omega
  unfold words join
  dsimp only
  rw [Nat.shiftRight_eq_div_pow, Nat.mod_eq_of_lt high, Nat.mod_eq_of_lt shift,
    ← Nat.shiftLeft_add_eq_or_of_lt (Nat.mod_lt n (by decide : 0 < 2^64)),
    Nat.shiftLeft_eq, Nat.mul_comm, Nat.div_add_mod]

theorem pairs_eq (n : Nat) (fits : n < 2^64) :
    join (pairs n).1 (pairs n).2 = rustPairs n := by
  unfold pairs
  split
  · rename_i small
    rcases (show n = 0 ∨ n = 1 by omega) with rfl | rfl <;> decide
  rw [choose_eq n fits]
  have bound := product_fits _ fits
  rw [square] at bound
  exact join_words _ (by omega)

private theorem expected_eq (rows values : Nat) (fits : rows < 2^64) (pos : 0 < values) :
    expected rows values = minimumPairs rows values ∧
    ceiling (rows / values) (rows % values) =
      rows / values + (if rows % values = 0 then 0 else 1) := by
  obtain ⟨extra, total, ceil⟩ := minimum_fits rows values fits pos
  have part : values * rustPairs (rows / values) < 2^128 :=
    Nat.lt_of_le_of_lt (Nat.le_add_right _ _) total
  constructor
  · unfold expected minimumPairs
    dsimp only
    rw [choose_eq _ (Nat.lt_of_le_of_lt (Nat.div_le_self _ _) fits),
      Nat.mod_eq_of_lt part, Nat.mod_eq_of_lt extra, Nat.mod_eq_of_lt total]
  · unfold ceiling maxWord
    by_cases z : rows % values = 0
    · simp [z]
    · simp only [if_neg z] at ceil ⊢
      rw [if_neg (by omega)]

/-- Refinement for arbitrary 64-bit inputs and 128-bit pair counts,
including zero rows, an empty dictionary and a saturated product. -/
theorem whole_eq (rows values peak count : Nat) (r : rows < 2^64)
    (v : values < 2^64) (p : peak < 2^64) (c : count < 2^128) :
    whole rows values peak (words count).1 (words count).2 = rustWhole rows values peak count := by
  have sub (a b : Nat) : floorSub a b = a - b := by
    unfold floorSub
    split <;> omega
  have mul : (values - 1) * peak < 2^128 :=
    Nat.mul_lt_mul_of_le_of_lt (c := 2^64) (d := 2^64) (by omega) p (by decide)
  have sat : times (values - 1) peak = min (2^64 - 1) ((values - 1) * peak) := by
    unfold times maxWord
    rw [Nat.mod_eq_of_lt mul]
    dsimp only
    split <;> omega
  unfold whole rustWhole
  rw [sub, sub, sat, join_words count c]
  dsimp only
  have low (a : Nat) : (if a = 0 then 1 else a) = max a 1 := by split <;> omega
  rw [low]
  by_cases zero : values = 0
  · simp only [zero, ne_eq, not_true_eq_false, false_and, and_false, if_false]
  · have h := expected_eq rows values r (by omega)
    rw [h.1, h.2]

/-- Each length in a scalar partition lies in the Makoto range.
The stored peak only has to upper-bound the current lengths. -/
theorem contains (xs : List Nat) (peak : Nat) (fits : xs.sum < 2^64)
    (p : peak < 2^64) (sizes : ∀ x ∈ xs, 1 ≤ x ∧ x ≤ peak) (x : Nat) (hx : x ∈ xs) :
    let count := words (xs.map rustPairs).sum
    let b := whole xs.sum xs.length peak count.1 count.2
    b.1 ≤ x ∧ x ≤ b.2 := by
  have n := (uniform xs 1 fun y hy => (sizes y hy).1).1
  rw [Nat.mul_one] at n
  dsimp only
  rw [whole_eq _ _ _ _ fits (by omega) p (partition_fits xs fits)]
  exact rust_contains xs peak fits sizes x hx

/-- For a balanced partition, the returned endpoints are exactly the
floor and ceiling of the mean even if the peak overestimates every entry. -/
theorem balanced (xs : List Nat) (peak : Nat) (fits : xs.sum < 2^64)
    (p : peak < 2^64) (sizes : ∀ x ∈ xs, 1 ≤ x ∧ x ≤ peak) (nonempty : 0 < xs.length)
    (flat : (xs.map rustPairs).sum = minimumPairs xs.sum xs.length) :
    let count := words (xs.map rustPairs).sum
    whole xs.sum xs.length peak count.1 count.2 =
      (xs.sum / xs.length, xs.sum / xs.length + (if xs.sum % xs.length = 0 then 0 else 1)) := by
  have n := (uniform xs 1 fun y hy => (sizes y hy).1).1
  rw [Nat.mul_one] at n
  have bound := (conservative xs peak fun y hy => (sizes y hy).2).1
  have pos : peak > 0 := by
    apply Nat.pos_of_ne_zero
    intro h
    rw [h, Nat.mul_zero] at bound
    omega
  dsimp only
  rw [whole_eq _ _ _ _ fits (by omega) p (partition_fits xs fits)]
  unfold rustWhole
  dsimp only
  split
  · rfl
  · rename_i skip
    have full : xs.length * peak = (xs.length - 1) * peak + peak :=
      (congrArg (· * peak) (Nat.sub_add_cancel nonempty)).symm.trans (Nat.succ_mul _ _)
    have eq : xs.sum = xs.length * peak := by omega
    have div := (Nat.div_mod_unique nonempty (a := xs.sum) (d := peak) (c := 0)).mpr
      ⟨by omega, nonempty⟩
    rw [div.1, div.2, if_pos rfl, Nat.add_zero]
    exact Prod.ext (by dsimp; omega) rfl

end Kasumi.GroupBounds
