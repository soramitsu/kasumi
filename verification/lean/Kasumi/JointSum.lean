/-! Sums of counts. Words of the kernel wrap at 2^64, counts do not. -/

namespace Kasumi.Joint

/-- `plus` of the package. -/
def plus (a b : Nat) : Nat := (a + b) % 18446744073709551616

/-- The first `n` values. -/
def sum (f : Nat → Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => sum f n + f n

/-- `sum` of the package: `n` words from `start`. -/
def words (f : Nat → Nat) (start : Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => plus (words f start n) (f (start + n))

/-- The values of the members of a list. -/
def pick (f : Nat → Nat) : List Nat → Nat
  | [] => 0
  | i :: l => f i + pick f l

theorem sum_congr {f g : Nat → Nat} {n : Nat} (h : ∀ i, i < n → f i = g i) : sum f n = sum g n := by
  induction n with
  | zero => rfl
  | succ n ih => simp only [sum]; rw [ih fun i hi => h i (by omega), h n (by omega)]

theorem sum_le {f g : Nat → Nat} {n : Nat} (h : ∀ i, i < n → f i ≤ g i) : sum f n ≤ sum g n := by
  induction n with
  | zero => exact Nat.le_refl _
  | succ n ih =>
    have := ih fun i hi => h i (by omega)
    have := h n (by omega)
    simp only [sum]; omega

theorem sum_zero {f : Nat → Nat} {n : Nat} (h : ∀ i, i < n → f i = 0) : sum f n = 0 := by
  induction n with
  | zero => rfl
  | succ n ih => simp only [sum]; rw [ih fun i hi => h i (by omega), h n (by omega)]

theorem le_sum (f : Nat → Nat) {i n : Nat} (h : i < n) : f i ≤ sum f n := by
  induction n with
  | zero => omega
  | succ n ih =>
    simp only [sum]
    by_cases e : i = n
    · subst e; omega
    · have := ih (by omega); omega

theorem sum_add (f g : Nat → Nat) (n : Nat) : sum (fun i => f i + g i) n = sum f n + sum g n := by
  induction n with
  | zero => rfl
  | succ n ih => simp only [sum, ih]; omega

theorem sum_swap (f : Nat → Nat → Nat) (m n : Nat) :
    sum (fun i => sum (f i) n) m = sum (fun k => sum (fun i => f i k) m) n := by
  induction m with
  | zero => exact (sum_zero fun _ _ => rfl).symm
  | succ m ih => simp only [sum, ih, ← sum_add]

/-- Two sums that differ in one value. -/
theorem sum_one {f g : Nat → Nat} {n i : Nat} (hi : i < n) (h : ∀ k, k < n → k ≠ i → g k = f k) :
    sum g n + f i = sum f n + g i := by
  induction n with
  | zero => omega
  | succ n ih =>
    simp only [sum]
    by_cases e : i = n
    · subst e
      rw [sum_congr (g := f) fun k hk => h k (by omega) (by omega)]
      omega
    · have := ih (by omega) fun k hk => h k (by omega)
      have := h n (by omega) (by omega)
      omega

/-- A value that enters at `r`. -/
theorem sum_insert {f g : Nat → Nat} {n r : Nat} (hr : r ≤ n)
    (before : ∀ k, k < r → g k = f k) (after : ∀ k, r < k → k ≤ n → g k = f (k - 1)) :
    sum g (n + 1) = sum f n + g r := by
  induction n with
  | zero =>
    have : r = 0 := by omega
    subst this; simp [sum]
  | succ n ih =>
    by_cases e : r = n + 1
    · subst e
      show sum g (n + 1) + g (n + 1) = _
      rw [sum_congr (g := f) fun k hk => before k hk]
    · have := ih (by omega) fun k a b => after k a (by omega)
      show sum g (n + 1) + g (n + 1) = sum f n + f n + g r
      rw [after (n + 1) (by omega) (by omega)]
      simp only [Nat.add_sub_cancel]; omega

theorem plus_lt (a b : Nat) : plus a b < 18446744073709551616 := Nat.mod_lt _ (by decide)

theorem plus_eq {a b : Nat} (h : a + b < 18446744073709551616) : plus a b = a + b := Nat.mod_eq_of_lt h

theorem words_sum {f : Nat → Nat} {start n : Nat}
    (h : sum (fun k => f (start + k)) n < 18446744073709551616) :
    words f start n = sum (fun k => f (start + k)) n := by
  induction n with
  | zero => rfl
  | succ n ih =>
    simp only [sum] at h
    simp only [words, sum]
    rw [ih (by omega), plus_eq h]

/-- Members without repetition: the sum of all places that belong to the list. -/
theorem pick_sum (f : Nat → Nat) {l : List Nat} {n : Nat} (once : l.Nodup) (h : ∀ i ∈ l, i < n) :
    pick f l = sum (fun i => if i ∈ l then f i else 0) n := by
  induction l with
  | nil => exact (sum_zero fun i _ => by simp).symm
  | cons a l ih =>
    have ha : a ∉ l := (List.nodup_cons.mp once).1
    have rest := ih (List.nodup_cons.mp once).2 fun i hi => h i (List.mem_cons_of_mem _ hi)
    have hn : a < n := h a List.mem_cons_self
    have := sum_one (f := fun i => if i ∈ l then f i else 0)
      (g := fun i => if i ∈ a :: l then f i else 0) hn (by
        intro k _ hk
        simp [hk])
    simp only [ha, if_false, List.mem_cons, true_or, if_true] at this
    simp only [pick, List.mem_cons]
    omega

theorem pick_le (f : Nat → Nat) {l : List Nat} {n : Nat} (once : l.Nodup) (h : ∀ i ∈ l, i < n) :
    pick f l ≤ sum f n := by
  rw [pick_sum f once h]
  exact sum_le fun i _ => by split <;> omega

/-- The order of the members does not matter. -/
theorem pick_same (f : Nat → Nat) {l m : List Nat} {n : Nat} (hl : l.Nodup) (hm : m.Nodup)
    (bound : ∀ i ∈ l, i < n) (same : ∀ i, i ∈ l ↔ i ∈ m) : pick f l = pick f m := by
  rw [pick_sum f hl bound, pick_sum f hm fun i hi => bound i ((same i).mpr hi)]
  exact sum_congr fun i _ => by simp [same i]

theorem pick_one (l : List Nat) : pick (fun _ => 1) l = l.length := by
  induction l with
  | nil => rfl
  | cons _ l ih => simp only [pick, ih, List.length_cons]; omega

theorem length_same {l m : List Nat} {n : Nat} (hl : l.Nodup) (hm : m.Nodup)
    (bound : ∀ i ∈ l, i < n) (same : ∀ i, i ∈ l ↔ i ∈ m) : l.length = m.length := by
  rw [← pick_one, ← pick_one, pick_same _ hl hm bound same]

theorem pick_congr {f g : Nat → Nat} {l : List Nat} (h : ∀ i ∈ l, f i = g i) : pick f l = pick g l := by
  induction l with
  | nil => rfl
  | cons a l ih =>
    simp only [pick]
    rw [h a List.mem_cons_self, ih fun i hi => h i (List.mem_cons_of_mem _ hi)]

theorem pick_swap (f : Nat → Nat → Nat) (l : List Nat) (n : Nat) :
    pick (fun i => sum (f i) n) l = sum (fun k => pick (fun i => f i k) l) n := by
  induction l with
  | nil => exact (sum_zero fun _ _ => rfl).symm
  | cons a l ih => simp only [pick, ih, ← sum_add]

/-- A list by its places. -/
theorem sum_get (f : Nat → Nat) (l : List Nat) (d : Nat) :
    sum (fun k => f (l.getD k d)) l.length = pick f l := by
  induction l with
  | nil => rfl
  | cons a l ih =>
    have := sum_insert (f := fun k => f (l.getD k d)) (g := fun k => f ((a :: l).getD k d))
      (n := l.length) (r := 0) (by omega) (by omega) (by
        intro k hk _
        obtain ⟨j, rfl⟩ : ∃ j, k = j + 1 := ⟨k - 1, by omega⟩
        rfl)
    simp only [pick, List.length_cons]
    rw [this, ih]
    simp only [List.getD_cons_zero]; omega

end Kasumi.Joint
