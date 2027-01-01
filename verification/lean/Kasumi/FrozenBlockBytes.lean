import Kasumi.FrozenBlockSource

namespace Kasumi.FrozenBlock
open Source

/-! Numbers, joined lists and common prefixes in the block models. -/

theorem code_ne (e : FrozenBlock.Source.Error) : code e ≠ 0 := by cases e <;> decide

theorem slice_drop (s : Bytes) (pos a n : Nat) : slice (s.drop pos) a n = slice s (pos + a) n := by
  simp [slice, List.drop_drop]

theorem slice_all (s : Bytes) (n : Nat) (h : n = s.length) : slice s 0 n = s := by simp [slice, h]

theorem slice_take (s : Bytes) (a n m : Nat) (h : m ≤ n) : (slice s a n).take m = slice s a m := by
  simp [slice, List.take_take, Nat.min_eq_left h]

theorem slice_skip (s : Bytes) (a n m : Nat) : (slice s a n).drop m = slice s (a + m) (n - m) := by
  simp [slice, List.drop_take, List.drop_drop]

theorem take_slice (s : Bytes) (a n : Nat) : s.take a ++ slice s a n = s.take (a + n) := by
  simp [slice, List.take_add]

theorem byte_append (xs ys : Bytes) (i : Nat) :
    byte (xs ++ ys) i = if i < xs.length then byte xs i else byte ys (i - xs.length) := by
  simp only [byte, List.getD_eq_getElem?_getD, List.getElem?_append]
  split <;> rfl

theorem byte_past (s : Bytes) (i : Nat) (h : s.length ≤ i) : byte s i = 0 := by
  simp [byte, List.getD_eq_getElem?_getD, List.getElem?_eq_none h]

theorem bytes_ext {xs ys : Bytes} (len : xs.length = ys.length)
    (all : ∀ i, i < xs.length → byte xs i = byte ys i) : xs = ys := by
  have := (slice_eq xs ys 0 0 xs.length (by omega) (by omega)).mpr (by simpa using all)
  rwa [slice_all _ _ rfl, slice_all _ _ len] at this

/-! Little-endian numbers. -/

theorem little_length (n x : Nat) : (little n x).length = n := by
  induction n generalizing x with
  | zero => rfl
  | succ n ih => simp [little, ih]

theorem byte_little (n x i : Nat) (h : i < n) : byte (little n x) i = x / 256 ^ i % 256 := by
  induction n generalizing x i with
  | zero => omega
  | succ n ih =>
    cases i with
    | zero => simp [little, byte_cons_zero]
    | succ i =>
      rw [little, byte_cons_succ, ih _ _ (by omega), Nat.div_div_eq_div_mul, Nat.pow_succ, Nat.mul_comm]

theorem little_number (bs : Bytes) : little bs.length (number bs) = bs := by
  induction bs with
  | nil => rfl
  | cons b bs ih =>
    have hb := UInt8.toNat_lt b
    have h : number (b :: bs) = b.toNat + 256 * number bs := rfl
    rw [List.length_cons, little, h, show (b.toNat + 256 * number bs) / 256 = number bs by omega, ih]
    congr 1
    apply UInt8.toNat_inj.mp
    simp

theorem number_little (n x : Nat) (h : x < 256 ^ n) : number (little n x) = x := by
  induction n generalizing x with
  | zero => simp at h; simp [little, number, h]
  | succ n ih =>
    have : number (little (n + 1) x) = (UInt8.ofNat x).toNat + 256 * number (little n (x / 256)) := rfl
    rw [this, ih _ (by rw [Nat.pow_succ] at h; omega)]
    simp; omega

theorem little_slice (s : Bytes) (pos n : Nat) (h : pos + n ≤ s.length) :
    little n (number (slice s pos n)) = slice s pos n := by
  have := little_number (slice s pos n)
  rwa [slice_length _ _ _ h] at this

theorem little_quad (s : Bytes) (pos : Nat) (h : pos + 4 ≤ s.length) :
    little 4 (quad s pos) = slice s pos 4 := by rw [← number_quad s pos h, little_slice _ _ _ h]

theorem little_half (s : Bytes) (pos : Nat) (h : pos + 2 ≤ s.length) :
    little 2 (half s pos) = slice s pos 2 := by rw [← number_half s pos h, little_slice _ _ _ h]

theorem byte_two (x : Nat) : byte (little 2 x) 0 = x % 256 ∧ byte (little 2 x) 1 = x / 256 % 256 := by
  constructor <;> rw [byte_little _ _ _ (by omega)] <;> simp

/-! The word loop of `shared_prefix` finds the first unequal byte. -/

theorem trailing_low (k x : Nat) (h : x % 2 ^ k ≠ 0) : trailing x < k := by
  induction k generalizing x with
  | zero => simp [Nat.mod_one] at h
  | succ k ih =>
    rw [trailing]
    split
    · omega
    · rename_i even
      have : x / 2 % 2 ^ k ≠ 0 := by
        intro zero
        apply h
        rw [Nat.pow_succ, Nat.mul_comm, Nat.mod_mul, zero]
        omega
      have := ih _ this
      omega

theorem trailing_skip (k x : Nat) (some : x ≠ 0) (h : x % 2 ^ k = 0) :
    trailing x = k + trailing (x / 2 ^ k) := by
  induction k generalizing x with
  | zero => simp
  | succ k ih =>
    have twice : 2 ^ (k + 1) = 2 * 2 ^ k := Nat.pow_succ'
    rw [twice, Nat.mod_mul] at h
    have even : x % 2 = 0 := by omega
    have rest : x / 2 % 2 ^ k = 0 := by omega
    rw [trailing, dif_neg (by omega), ih (x / 2) (by omega) rest, Nat.div_div_eq_div_mul, twice]
    omega

theorem number_cons (x : UInt8) (xs : Bytes) : number (x :: xs) = x.toNat + 256 * number xs := rfl

theorem xor_zero {x y : Nat} (h : x ^^^ y = 0) : x = y := by
  apply Nat.eq_of_testBit_eq
  intro i
  have : (x ^^^ y).testBit i = false := by rw [h]; exact Nat.zero_testBit i
  rw [Nat.testBit_xor] at this
  simpa using this

theorem alike_words (a b : Bytes) (len : a.length = b.length) :
    if number a ^^^ number b = 0 then a = b
    else trailing (number a ^^^ number b) / 8 = alike a b := by
  induction a generalizing b with
  | nil =>
    cases b with
    | nil => simp [number]
    | cons _ _ => simp at len
  | cons x xs ih =>
    cases b with
    | nil => simp at len
    | cons y ys =>
      have ih := ih ys (by simpa using len)
      have hx := UInt8.toNat_lt x
      have hy := UInt8.toNat_lt y
      rw [number_cons, number_cons]
      have high : (x.toNat + 256 * number xs ^^^ y.toNat + 256 * number ys) / 2 ^ 8 =
          number xs ^^^ number ys := by
        rw [Nat.xor_div_two_pow]; congr 1 <;> omega
      have low : (x.toNat + 256 * number xs ^^^ y.toNat + 256 * number ys) % 2 ^ 8 =
          x.toNat ^^^ y.toNat := by
        rw [Nat.xor_mod_two_pow]; congr 1 <;> omega
      generalize x.toNat + 256 * number xs ^^^ y.toNat + 256 * number ys = z at *
      by_cases same : x = y
      · subst same
        rw [Nat.xor_self] at low
        by_cases zero : z = 0
        · rw [if_pos zero]
          rw [← high, zero, Nat.zero_div, if_pos rfl] at ih
          rw [ih]
        · rw [if_neg zero]
          rw [if_neg (by rw [← high]; omega)] at ih
          rw [trailing_skip 8 z zero low, high]
          simp only [alike, if_true]
          omega
      · have ne : x.toNat ^^^ y.toNat ≠ 0 := by
          exact fun h => same (UInt8.toNat_inj.mp (xor_zero h))
        rw [if_neg (by intro zero; subst zero; simp at low; exact ne low.symm)]
        have := trailing_low 8 z (by rw [low]; exact ne)
        simp only [alike, if_neg same]
        omega

theorem alike_self (a : Bytes) : alike a a = a.length := by
  induction a with
  | nil => rfl
  | cons x xs ih => simp [alike, ih]

theorem alike_append (a b c d : Bytes) (len : a.length = b.length) :
    alike (a ++ c) (b ++ d) = if a = b then a.length + alike c d else alike a b := by
  induction a generalizing b with
  | nil =>
    cases b with
    | nil => simp
    | cons _ _ => simp at len
  | cons x xs ih =>
    cases b with
    | nil => simp at len
    | cons y ys =>
      have ih := ih ys (by simpa using len)
      simp only [List.cons_append, alike, ih, List.cons.injEq]
      by_cases h : x = y <;> by_cases t : xs = ys <;> simp [h, t]
      omega

theorem words_eq (a b : Bytes) (len i : Nat) (ha : len ≤ a.length) (hb : len ≤ b.length)
    (h : 8 * i ≤ len) :
    words a b len i = 8 * i + alike (slice a (8 * i) (len - 8 * i)) (slice b (8 * i) (len - 8 * i)) := by
  fun_induction words a b len i with
  | case1 i more diff some =>
    have := alike_words (slice a (8 * i) 8) (slice b (8 * i) 8)
      (by rw [slice_length _ _ _ (by omega), slice_length _ _ _ (by omega)])
    rw [if_neg some] at this
    rw [show len - 8 * i = 8 + (len - 8 * i - 8) by omega, slice_append, slice_append,
      alike_append _ _ _ _ (by rw [slice_length _ _ _ (by omega), slice_length _ _ _ (by omega)]),
      if_neg (by intro same; exact some (by simp only [diff, same, Nat.xor_self]))]
    simp only [diff]
    omega
  | case2 i more diff none ih =>
    have := alike_words (slice a (8 * i) 8) (slice b (8 * i) 8)
      (by rw [slice_length _ _ _ (by omega), slice_length _ _ _ (by omega)])
    rw [if_pos (by simpa [diff] using none)] at this
    rw [ih (by omega), show len - 8 * i = 8 + (len - 8 * (i + 1)) by omega, slice_append, slice_append,
      alike_append _ _ _ _ (by rw [slice_length _ _ _ (by omega), slice_length _ _ _ (by omega)]),
      if_pos this, slice_length _ _ _ (by omega)]
    simp only [show 8 * (i + 1) = 8 * i + 8 by omega]
    omega
  | case3 i done => rfl

theorem alike_le (a b : Bytes) : alike a b ≤ a.length ∧ alike a b ≤ b.length := by
  induction a generalizing b with
  | nil => simp [alike]
  | cons x xs ih =>
    cases b with
    | nil => simp [alike]
    | cons y ys =>
      have := ih ys
      simp only [alike, List.length_cons]
      split <;> omega

theorem alike_take (a b : Bytes) (n : Nat) (h : min a.length b.length ≤ n) :
    alike (a.take n) (b.take n) = alike a b := by
  induction a generalizing b n with
  | nil => simp [alike]
  | cons x xs ih =>
    cases b with
    | nil => cases n <;> simp [alike]
    | cons y ys =>
      cases n with
      | zero => simp at h
      | succ n =>
        simp only [List.take_succ_cons, alike]
        rw [ih ys n (by simp only [List.length_cons] at h; omega)]

/-- `shared_prefix` counts the equal leading bytes. -/
theorem shared_eq (a b : Bytes) : sharedPrefix a b = alike a b := by
  rw [sharedPrefix, words_eq _ _ _ _ (by omega) (by omega) (by omega)]
  simp only [Nat.mul_zero, Nat.zero_add, Nat.sub_zero, slice, List.drop_zero]
  exact alike_take a b _ (Nat.le_refl _)

theorem alike_prefix (a b : Bytes) : a.take (alike a b) = b.take (alike a b) := by
  induction a generalizing b with
  | nil => simp [alike]
  | cons x xs ih =>
    cases b with
    | nil => simp [alike]
    | cons y ys =>
      simp only [alike]
      split
      · rename_i h; subst h; simp [ih ys]
      · simp

theorem common_eq (s t : Bytes) (a an b bn : Nat) (ha : a + an ≤ s.length) (hb : b + bn ≤ t.length) :
    common s a t b (min an bn) = alike (slice s a an) (slice t b bn) := by
  induction an generalizing a b bn with
  | zero => simp [common, slice_zero, alike]
  | succ an ih =>
    cases bn with
    | zero => simp [common, slice_zero, slice_succ _ _ _ (show a < s.length by omega), alike]
    | succ bn =>
      rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), Nat.succ_min_succ, common, alike,
        ih (a + 1) (b + 1) bn (by omega) (by omega)]
      simp only [byte, ne_eq, UInt8.toNat_inj, ite_not]
      split <;> omega

/-! Order after a common prefix. -/

theorem append_lt (p a b : Bytes) : p ++ a < p ++ b ↔ a < b := by
  induction p with
  | nil => simp
  | cons x xs ih => simp [ih]

theorem lt_skip (a b : Bytes) (n : Nat) (same : a.take n = b.take n) : a.drop n < b.drop n ↔ a < b := by
  conv => rhs; rw [← List.take_append_drop n a, ← List.take_append_drop n b, same]
  exact (append_lt _ _ _).symm

theorem eq_skip (a b : Bytes) (n : Nat) (same : a.take n = b.take n) : a.drop n = b.drop n ↔ a = b := by
  constructor
  · intro h; rw [← List.take_append_drop n a, ← List.take_append_drop n b, same, h]
  · intro h; rw [h]

theorem mark_eq {a b : Bytes} : mark (compareOfLessAndEq a b) = 1 ↔ a = b := by
  rw [show (1 : Nat) = mark .eq from rfl, mark_inj]
  simp only [compareOfLessAndEq]
  constructor
  · intro h
    split at h
    · cases h
    · split at h
      · assumption
      · cases h
  · intro h; subst h; simp

theorem mark_gt {a b : Bytes} : mark (compareOfLessAndEq a b) = 2 ↔ b < a := by
  rw [show (2 : Nat) = mark .gt from rfl, mark_inj]
  simp only [compareOfLessAndEq]
  constructor
  · intro h
    split at h
    · cases h
    · split at h
      · cases h
      · rename_i le ne
        exact Std.lt_of_le_of_ne (List.not_lt.mp le) (Ne.symm ne)
  · intro h
    rw [if_neg (List.lt_asymm h), if_neg (fun e => List.lt_irrefl _ (e ▸ h))]

theorem mark_less {a b : Bytes} : mark (compareOfLessAndEq a b) = 0 ↔ a < b := by
  rw [show (0 : Nat) = mark .lt from rfl, mark_inj]
  simp only [compareOfLessAndEq]
  constructor
  · intro h
    split at h
    · assumption
    · split at h <;> cases h
  · intro h; rw [if_pos h]

theorem rank_same (s t : Bytes) (a an : Nat) (ha : a + an ≤ s.length) :
    rank s a an t 0 t.length = 1 ↔ slice s a an = t := by
  rw [rank_eq _ _ _ _ _ _ ha (by omega), mark_eq, slice_all _ _ rfl]

end Kasumi.FrozenBlock
