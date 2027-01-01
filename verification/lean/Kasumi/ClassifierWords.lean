import Kasumi.ClassifierWordsSource

namespace Kasumi.ClassifierWords
open Source

abbrev Bytes := List (Fin 256)

def tag : Ordering → Nat
  | .lt => 0
  | .eq => 1
  | .gt => 2

/-- A checked load reads bytes in big-endian order. -/
def bigEndian : Bytes → Nat
  | [] => 0
  | x :: xs => x.val * 256 ^ xs.length + bigEndian xs

def load (width : Nat) (xs : Bytes) : BitVec (8 * width) :=
  BitVec.ofNat (8 * width) (bigEndian xs)

private theorem bound (xs : Bytes) : bigEndian xs < 256 ^ xs.length := by
  induction xs with
  | nil => decide
  | cons x xs ih =>
    have h := Nat.mul_le_mul_right (256 ^ xs.length) x.isLt
    rw [Nat.succ_mul, Nat.mul_comm 256] at h
    rw [bigEndian, List.length_cons, Nat.pow_succ]
    omega

private theorem load_value (n : Nat) (xs : Bytes) (h : xs.length ≤ n) :
    (load n xs).toNat = bigEndian xs := by
  have fits := Nat.lt_of_lt_of_le (bound xs) (Nat.pow_le_pow_right (by decide) h)
  rw [load, BitVec.toNat_ofNat, Nat.pow_mul]
  exact Nat.mod_eq_of_lt fits

private theorem radix (a b c d base : Nat) (hb : b < base) (hd : d < base) :
    compare (a * base + b) (c * base + d) =
    (compare a c).then (compare b d) := by
  rcases Nat.lt_trichotomy a c with lt | eq | gt
  · have h := Nat.mul_le_mul_right base lt
    rw [Nat.succ_mul] at h
    rw [Nat.compare_eq_lt.mpr lt, Ordering.lt_then, Nat.compare_eq_lt]
    omega
  · subst c
    rw [Nat.compare_eq_eq.mpr rfl, Ordering.eq_then]
    cases order : compare b d
    · rw [Nat.compare_eq_lt] at order ⊢
      omega
    · rw [Nat.compare_eq_eq] at order ⊢
      omega
    · rw [Nat.compare_eq_gt] at order ⊢
      omega
  · have h := Nat.mul_le_mul_right base gt
    rw [Nat.succ_mul] at h
    rw [Nat.compare_eq_gt.mpr gt, Ordering.gt_then, Nat.compare_eq_gt]
    omega

theorem bigEndian_order (xs ys : Bytes) (same : xs.length = ys.length) :
    compare (bigEndian xs) (bigEndian ys) = compare xs ys := by
  induction xs generalizing ys with
  | nil => cases ys <;> simp_all [bigEndian]
  | cons x xs ih =>
    cases ys with
    | nil => simp at same
    | cons y ys =>
      simp only [List.length_cons, Nat.succ.injEq] at same
      rw [bigEndian, bigEndian, same, radix _ _ _ _ _ (by rw [← same]; exact bound xs)
        (bound ys), ih ys same, List.compare_cons_cons]
      rfl

theorem word_order (x y : BitVec 64) :
    word x y = tag (compare x.toNat y.toNat) := by
  simp only [word, BitVec.lt_def, BitVec.toNat_eq]
  split
  · rename_i h
    rw [Nat.compare_eq_lt.mpr h, tag]
  · split
    · rename_i h
      rw [Nat.compare_eq_eq.mpr h, tag]
    · rw [Nat.compare_eq_gt.mpr (by omega), tag]

theorem native_word (x y : BitVec 64) : tag (nativeWord x y) = word x y :=
  (word_order x y).symm

theorem native_pair (x y : BitVec 64) (tails : Option (BitVec 64 × BitVec 64)) :
    tag (nativePair x y tails) = match tails with
      | none => word x y
      | some (a, b) => pair x a y b := by
  rcases tails with _ | ⟨a, b⟩
  · exact native_word x y
  · by_cases h : x = y <;> simp [nativePair, native_word, pair, h]

/-- Reading the last words on a tie gives the order of reading them first. -/
theorem late_pair (x y : BitVec 64) (tails : Option (Unit → BitVec 64 × BitVec 64)) :
    latePair x y tails = nativePair x y (tails.map (· ())) := by
  rcases tails with _ | tails
  · rfl
  · by_cases h : x = y <;> simp [latePair, nativePair, nativeWord, h, ← BitVec.toNat_eq]

/-- Unequal first words decide the order without the last ones. -/
theorem late_unread (x y : BitVec 64) (h : x ≠ y) (f g : Unit → BitVec 64 × BitVec 64) :
    latePair x y (some f) = latePair x y (some g) := by
  simp [latePair, nativeWord, h, ← BitVec.toNat_eq]

theorem pair_order (a b c d : BitVec 64) :
    pair a b c d = tag ((compare a.toNat c.toNat).then (compare b.toNat d.toNat)) := by
  simp only [pair, BitVec.toNat_eq]
  cases h : compare a.toNat c.toNat <;>
    simp [← Nat.compare_eq_eq, h, word_order]

theorem join_value (x y : BitVec 32) :
    (Source.join x y).toNat = x.toNat * 2^32 + y.toNat := by
  have fit : x.toNat <<< 32 < 2^64 := by
    rw [Nat.shiftLeft_eq]
    omega
  rw [Source.join, BitVec.toNat_or, BitVec.toNat_shiftLeft, BitVec.toNat_setWidth_of_le (by decide),
      BitVec.toNat_setWidth_of_le (by decide), Nat.mod_eq_of_lt fit,
      ← Nat.shiftLeft_add_eq_or_of_lt y.isLt, Nat.shiftLeft_eq]

/-- The second chunk can start anywhere up to the end of the first.
Revisiting a byte only matters on a tie, when the visited bytes agree. -/
theorem overlap (xs ys : Bytes) (n start : Nat) (covered : start ≤ n) :
    (compare (xs.take n) (ys.take n)).then (compare (xs.drop start) (ys.drop start))
      = compare xs ys := by
  induction n generalizing start xs ys with
  | zero =>
    have : start = 0 := by omega
    simp [this]
  | succ n ih =>
    cases xs with
    | nil => cases ys <;> simp
    | cons x xs =>
      cases ys with
      | nil => simp
      | cons y ys =>
        rw [List.take_succ_cons, List.take_succ_cons, List.compare_cons_cons,
            List.compare_cons_cons, Ordering.then_assoc]
        cases start with
        | zero =>
          rw [List.drop_zero, List.drop_zero, List.compare_cons_cons]
          cases compare x y <;> simp
          exact ih xs ys 0 (by omega)
        | succ start =>
          rw [List.drop_succ_cons, List.drop_succ_cons, ih xs ys start (by omega)]

def first (n : Nat) (xs : Bytes) := load n (xs.take n)
def last (n : Nat) (xs : Bytes) := load n (xs.drop (xs.length - n))

private theorem window_order (n : Nat) (xs ys : Bytes)
    (same : xs.length = ys.length) (covered : xs.length ≤ 2 * n) :
    (compare (first n xs).toNat (first n ys).toNat).then
        (compare (last n xs).toNat (last n ys).toNat) = compare xs ys := by
  unfold first last
  rw [load_value _ _ (by simp [Nat.min_le_left]), load_value _ _ (by simp [Nat.min_le_left]),
      load_value _ _ (by rw [List.length_drop]; omega),
      load_value _ _ (by rw [List.length_drop]; omega),
      bigEndian_order _ _ (by simp [same]), bigEndian_order _ _ (by simp [same]),
      ← same, overlap _ _ _ _ (by omega)]

/-- A single unsigned word suffices for any equal-width inputs of up to
eight bytes. This includes the smaller zero-extended tiny ID loads. -/
theorem single (xs ys : Bytes) (same : xs.length = ys.length) (fits : xs.length ≤ 8) :
    word (load 8 xs) (load 8 ys) = tag (compare xs ys) := by
  rw [word_order, load_value _ _ fits, load_value _ _ (by omega), bigEndian_order _ _ same]

def joined (xs : Bytes) : BitVec 64 := Source.join (first 4 xs) (last 4 xs)

/-- Two overlapping 32-bit loads are joined for lengths 4 through 7. -/
theorem tiny (xs ys : Bytes) (same : xs.length = ys.length)
    (fits : 4 ≤ xs.length ∧ xs.length ≤ 7) :
    word (joined xs) (joined ys) = tag (compare xs ys) := by
  unfold joined
  rw [word_order, join_value, join_value, radix _ _ _ _ _ (last 4 xs).isLt (last 4 ys).isLt,
      window_order _ _ _ same (by omega)]

/-- The first and final 64-bit words cover lengths 8 through 16. -/
theorem short (xs ys : Bytes) (same : xs.length = ys.length)
    (fits : 8 ≤ xs.length ∧ xs.length ≤ 16) :
    pair (first 8 xs) (last 8 xs) (first 8 ys) (last 8 ys) = tag (compare xs ys) := by
  rw [pair_order, window_order _ _ _ same (by omega)]

/-- For an eight-byte key both windows coincide, so the native ordering
can omit both final words. Wider keys still compare both windows. -/
theorem window (xs ys : Bytes) (same : xs.length = ys.length)
    (fits : 8 ≤ xs.length ∧ xs.length ≤ 16) :
    (if ys.length = 8 then word (first 8 xs) (first 8 ys)
     else pair (first 8 xs) (last 8 xs) (first 8 ys) (last 8 ys)) = tag (compare xs ys) := by
  split
  · unfold first
    rw [List.take_of_length_le (show xs.length ≤ 8 by omega),
        List.take_of_length_le (show ys.length ≤ 8 by omega)]
    exact single xs ys same (by omega)
  · exact short xs ys same fits

private theorem common (pre xs ys : Bytes) :
    compare (pre ++ xs) (pre ++ ys) = compare xs ys := by
  induction pre <;> simp_all

/-- Once the caller certifies a common prefix, comparing the remaining
eight bytes compares the whole ID. -/
theorem suffix (pre xs ys : Bytes) (left : xs.length = 8) (right : ys.length = 8) :
    word (load 8 xs) (load 8 ys) = tag (compare (pre ++ xs) (pre ++ ys)) := by
  rw [single xs ys (by omega) (by omega), common]

/-- The shared-prefix probe may leave bytes uncovered. Use the complete
comparison on ties, including for unequal tail lengths. -/
theorem prefix_probe (pre xs ys : Bytes) (left : 8 ≤ xs.length) (right : 8 ≤ ys.length) :
    let probe := word (first 8 xs) (first 8 ys)
    let full := tag (compare (pre ++ xs) (pre ++ ys))
    (if probe = 1 then full else probe) = full := by
  dsimp only [first]
  rw [single _ _ (by rw [List.length_take_of_le left, List.length_take_of_le right])
      (by simp [List.length_take_of_le left]), common]
  have key := overlap xs ys 8 0 (by decide)
  rw [List.drop_zero, List.drop_zero] at key
  cases hit : compare (xs.take 8) (ys.take 8) <;> rw [hit] at key
  · rw [Ordering.lt_then] at key
    rw [← key]
    rfl
  · simp [tag]
  · rw [Ordering.gt_then] at key
    rw [← key]
    rfl

end Kasumi.ClassifierWords
