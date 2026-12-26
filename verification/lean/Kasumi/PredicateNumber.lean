/-! Numbers as words: the Makoto function `number` gives plain decimal texts
words that order as the numbers do. -/

namespace Kasumi.Predicate.Number

/-- The word of zero. -/
def zero : Nat := 9223372036854775808

/-- The distance of two decimal exponents. -/
def unit : Nat := 144115188075855872

/-- One conditional multiplication of `pack`. -/
def step (limit factor places : Nat) (s : Nat × Nat) : Nat × Nat :=
  if s.1 < limit then (s.1 * factor, s.2 + places) else s

def scaled (n scale : Nat) : Nat × Nat :=
  step 10000000000000000 10 1 (step 10000000000000000 10 1 (step 1000000000000000 100 2
    (step 10000000000000 10000 4 (step 1000000000 100000000 8 (n, scale)))))

def size (n scale : Nat) : Nat := (32 - (scaled n scale).2) * unit + (scaled n scale).1

def pack (n scale : Nat) (negative : Bool) : Nat :=
  if n = 0 then zero else if negative then zero - size n scale else zero + size n scale

/-- A step only moves the point and stays below 10^17. -/
theorem step_spec {n scale k low limit factor places : Nat} {s : Nat × Nat}
    (power : factor = 10 ^ places) (limits : limit * factor = 100000000000000000)
    (reach : low * factor ≤ limit) (positive : 0 < factor) (m : s.1 = n * 10 ^ k)
    (p : s.2 = scale + k) (lower : low ≤ s.1) (upper : s.1 < 100000000000000000) :
    ∃ k', k' ≤ k + places ∧ (step limit factor places s).1 = n * 10 ^ k' ∧
      (step limit factor places s).2 = scale + k' ∧ low * factor ≤ (step limit factor places s).1 ∧
      (step limit factor places s).1 < 100000000000000000 := by
  unfold step
  split
  case isTrue h =>
    refine ⟨k + places, by omega, ?_, by simp only; omega, Nat.mul_le_mul_right _ lower, ?_⟩
    · simp only; rw [m, power, Nat.pow_add, Nat.mul_assoc]
    · simp only; rw [← limits]; exact Nat.mul_lt_mul_of_pos_right h positive
  case isFalse h => exact ⟨k, by omega, m, p, by omega, upper⟩

/-- The scaling only moves the point, and leaves 17 digits. -/
theorem scaled_spec {n scale : Nat} (positive : 0 < n) (small : n < 100000000000000000) :
    ∃ k, k ≤ 16 ∧ (scaled n scale).1 = n * 10 ^ k ∧ (scaled n scale).2 = scale + k ∧
      10000000000000000 ≤ n * 10 ^ k ∧ n * 10 ^ k < 100000000000000000 := by
  obtain ⟨_, a, m, p, l, u⟩ := step_spec (n := n) (scale := scale) (k := 0) (low := 1)
    (limit := 1000000000) (factor := 100000000) (places := 8) (s := (n, scale))
    (by decide) (by decide) (by decide) (by decide) (by simp) (by simp) positive small
  obtain ⟨_, b, m, p, l, u⟩ := step_spec (limit := 10000000000000) (factor := 10000) (places := 4)
    (by decide) (by decide) (by decide) (by decide) m p l u
  obtain ⟨_, c, m, p, l, u⟩ := step_spec (limit := 1000000000000000) (factor := 100) (places := 2)
    (by decide) (by decide) (by decide) (by decide) m p l u
  obtain ⟨_, d, m, p, l, u⟩ := step_spec (limit := 10000000000000000) (factor := 10) (places := 1)
    (by decide) (by decide) (by decide) (by decide) m p l u
  obtain ⟨k, e, m, p, l, u⟩ := step_spec (limit := 10000000000000000) (factor := 10) (places := 1)
    (by decide) (by decide) (by decide) (by decide) m p l u
  exact ⟨k, by omega, m, p, by rw [← m]; exact l, by rw [← m]; exact u⟩

/-- The number in units of 10^-16. -/
def magnitude (n scale : Nat) : Nat := n * 10 ^ (16 - scale)

def value (n scale : Nat) (negative : Bool) : Int :=
  if negative then -(magnitude n scale : Int) else magnitude n scale

theorem floating {m m' e e' : Nat} (low : 10000000000000000 ≤ m') (high : m < 100000000000000000)
    (h : e < e') : m * 10 ^ e < m' * 10 ^ e' := by
  have grow : 10 ^ (e + 1) ≤ 10 ^ e' := Nat.pow_le_pow_right (by omega) h
  have one : 0 < 10 ^ e := Nat.pow_pos (by omega)
  calc m * 10 ^ e < 100000000000000000 * 10 ^ e := Nat.mul_lt_mul_of_pos_right high one
    _ = 10000000000000000 * 10 ^ (e + 1) := by rw [Nat.pow_succ]; omega
    _ ≤ 10000000000000000 * 10 ^ e' := Nat.mul_le_mul_left _ grow
    _ ≤ m' * 10 ^ e' := Nat.mul_le_mul_right _ low

/-- Sizes order as magnitudes. -/
theorem size_lt {n s n' s' : Nat} (p : 0 < n) (b : n < 100000000000000000) (c : s ≤ 16)
    (p' : 0 < n') (b' : n' < 100000000000000000) (c' : s' ≤ 16) :
    size n s < size n' s' ↔ magnitude n s < magnitude n' s' := by
  obtain ⟨k, hk, m, places, low, high⟩ := scaled_spec (scale := s) p b
  obtain ⟨k', hk', m', places', low', high'⟩ := scaled_spec (scale := s') p' b'
  have shift : ∀ {n s k : Nat}, s ≤ 16 → k ≤ 16 →
      magnitude n s * 10 ^ 16 = n * 10 ^ k * 10 ^ (32 - (s + k)) := by
    intro n s k h g
    unfold magnitude
    rw [Nat.mul_assoc, Nat.mul_assoc, ← Nat.pow_add, ← Nat.pow_add]
    congr 2; omega
  have scale : magnitude n s < magnitude n' s' ↔
      magnitude n s * 10 ^ 16 < magnitude n' s' * 10 ^ 16 :=
    (Nat.mul_lt_mul_right (by omega)).symm
  rw [scale, shift c hk, shift c' hk']
  unfold size unit
  rw [m, places, m', places']
  generalize n * 10 ^ k = x at *
  generalize n' * 10 ^ k' = y at *
  generalize 32 - (s + k) = e at *
  generalize 32 - (s' + k') = e' at *
  rcases Nat.lt_trichotomy e e' with h | h | h
  · have := floating low' high h
    constructor <;> intro _ <;> omega
  · subst h
    rw [Nat.mul_lt_mul_right (Nat.pow_pos (by omega))]
    omega
  · have := floating low high' h
    constructor <;> intro _ <;> omega

theorem size_bound {n s : Nat} (p : 0 < n) (b : n < 100000000000000000) :
    0 < size n s ∧ size n s < 4755801206503243776 := by
  obtain ⟨k, hk, m, places, low, high⟩ := scaled_spec (scale := s) p b
  unfold size unit
  rw [m]
  have : 32 - (scaled n s).2 ≤ 32 := by omega
  generalize 32 - (scaled n s).2 = e at *
  omega

theorem magnitude_pos {n s : Nat} (p : 0 < n) : 0 < magnitude n s :=
  Nat.mul_pos p (Nat.pow_pos (by omega))

/-- The words of two numbers order as the numbers. -/
theorem pack_lt {n s n' s' : Nat} {g g' : Bool} (b : n < 100000000000000000) (c : s ≤ 16)
    (b' : n' < 100000000000000000) (c' : s' ≤ 16) :
    pack n s g < pack n' s' g' ↔ value n s g < value n' s' g' := by
  have none_ : ∀ s, magnitude 0 s = 0 := fun s => by simp [magnitude]
  rcases Nat.eq_zero_or_pos n with h | h <;> rcases Nat.eq_zero_or_pos n' with h' | h'
  · subst h; subst h'; simp [pack, value, none_]
  · subst h
    have := size_bound (s := s') h' b'; have := magnitude_pos (s := s') h'
    cases g <;> cases g' <;>
      simp only [pack, value, none_, zero, Nat.ne_of_gt h', ↓reduceIte, Bool.false_eq_true] <;>
      omega
  · subst h'
    have := size_bound (s := s) h b; have := magnitude_pos (s := s) h
    cases g <;> cases g' <;>
      simp only [pack, value, none_, zero, Nat.ne_of_gt h, ↓reduceIte, Bool.false_eq_true] <;>
      omega
  · have := size_bound (s := s) h b; have := size_bound (s := s') h' b'
    have := magnitude_pos (s := s) h; have := magnitude_pos (s := s') h'
    have up := size_lt h b c h' b' c'
    have down := size_lt h' b' c' h b c
    cases g <;> cases g' <;>
      simp only [pack, value, zero, Nat.ne_of_gt h, Nat.ne_of_gt h', ↓reduceIte,
        Bool.false_eq_true] <;> omega

theorem pack_eq {n s n' s' : Nat} {g g' : Bool} (b : n < 100000000000000000) (c : s ≤ 16)
    (b' : n' < 100000000000000000) (c' : s' ≤ 16) :
    pack n s g = pack n' s' g' ↔ value n s g = value n' s' g' := by
  have := pack_lt (g := g) (g' := g') b c b' c'
  have := pack_lt (g := g') (g' := g) b' c' b c
  omega

/-- A number has a word between those of Booleans and 2^64. -/
theorem pack_range {n s : Nat} {g : Bool} (b : n < 100000000000000000) :
    4 ≤ pack n s g ∧ pack n s g < 18446744073709551615 := by
  unfold pack
  rcases Nat.eq_zero_or_pos n with h | h
  · simp [h, zero]
  · have := size_bound (s := s) h b
    simp only [Nat.ne_of_gt h, ↓reduceIte, zero]
    split <;> omega

/-! The text of a number. -/

def digit (b : Nat) : Prop := 48 ≤ b ∧ b ≤ 57
instance (b : Nat) : Decidable (digit b) := inferInstanceAs (Decidable (_ ∧ _))

/-- The loop of `number` over the bytes behind the sign. Words wrap. -/
def read : List Nat → Nat → Nat → Nat → Option (Nat × Nat × Nat)
  | [], n, digits, point => some (n, digits, point)
  | b :: rest, n, digits, point =>
    if digit b then read rest ((n * 10 + (b - 48)) % 18446744073709551616) (digits + 1) point
    else if b = 46 ∧ point = 0 ∧ 0 < digits then read rest n digits digits
    else none

/-- Digits behind the point. Zero means that there was none. -/
def places (digits point : Nat) : Nat := if point = 0 then 0 else digits - point

def number (text : List Nat) : Nat :=
  if text.length = 0 ∨ 19 < text.length then 0
  else
    let negative := text.head? = some 45
    match read (if negative then text.drop 1 else text) 0 0 0 with
    | none => 0
    | some (n, digits, point) =>
      if point = digits ∨ 16 < places digits point ∨ 100000000000000000 ≤ n then 0
      else pack n (places digits point) negative

/-- The number that digits denote. -/
def digits (text : List Nat) (n : Nat := 0) : Nat := text.foldl (fun n b => n * 10 + (b - 48)) n

theorem digits_bound {text : List Nat} (h : ∀ b ∈ text, digit b) (n : Nat) :
    digits text n < (n + 1) * 10 ^ text.length := by
  induction text generalizing n with
  | nil => simp [digits]
  | cons b rest ih =>
    have d := h b (by simp)
    have := ih (fun x m => h x (by simp [m])) (n * 10 + (b - 48))
    unfold digit at d
    calc digits (b :: rest) n = digits rest (n * 10 + (b - 48)) := rfl
      _ < (n * 10 + (b - 48) + 1) * 10 ^ rest.length := this
      _ ≤ ((n + 1) * 10) * 10 ^ rest.length := Nat.mul_le_mul_right _ (by omega)
      _ = (n + 1) * 10 ^ (rest.length + 1) := by rw [Nat.pow_succ]; ac_rfl

/-- One more digit fits if all of them do. -/
theorem room {n b count : Nat} (d : digit b)
    (fits : (n + 1) * 10 ^ (count + 1) ≤ 18446744073709551616) :
    (n * 10 + (b - 48) + 1) * 10 ^ count ≤ 18446744073709551616 ∧
      n * 10 + (b - 48) < 18446744073709551616 := by
  have one : 0 < 10 ^ count := Nat.pow_pos (by omega)
  have next : (n * 10 + (b - 48) + 1) * 10 ^ count ≤ (n + 1) * 10 * 10 ^ count :=
    Nat.mul_le_mul_right _ (by unfold digit at d; omega)
  have same : (n + 1) * 10 * 10 ^ count = (n + 1) * 10 ^ (count + 1) := by
    rw [Nat.pow_succ]; ac_rfl
  have := Nat.le_mul_of_pos_right (n * 10 + (b - 48) + 1) one
  omega

/-- Behind the point only digits follow. -/
theorem read_fraction {text : List Nat} {n count point : Nat} (p : 0 < point)
    {r : Nat × Nat × Nat} (h : read text n count point = some r)
    (fits : (n + 1) * 10 ^ text.length ≤ 18446744073709551616) :
    (∀ b ∈ text, digit b) ∧ r = (digits text n, count + text.length, point) := by
  induction text generalizing n count with
  | nil => simp [read] at h; simp [digits, h]
  | cons b rest ih =>
    unfold read at h
    split at h
    case isTrue d =>
      obtain ⟨next, small⟩ := room d fits
      rw [Nat.mod_eq_of_lt small] at h
      obtain ⟨all, eq⟩ := ih h next
      refine ⟨by simpa [d] using all, ?_⟩
      rw [eq]; simp [digits]; omega
    case isFalse => simp [Nat.ne_of_gt p] at h

/-- What the loop reads: digits, and possibly a point and more digits. -/
theorem read_plain {text : List Nat} {n count : Nat} {r : Nat × Nat × Nat}
    (h : read text n count 0 = some r)
    (fits : (n + 1) * 10 ^ text.length ≤ 18446744073709551616) :
    (∀ b ∈ text, digit b) ∧ r = (digits text n, count + text.length, 0) ∨
    ∃ whole fraction, text = whole ++ 46 :: fraction ∧ (∀ b ∈ whole ++ fraction, digit b) ∧
      0 < count + whole.length ∧
      r = (digits (whole ++ fraction) n, count + whole.length + fraction.length,
        count + whole.length) := by
  induction text generalizing n count with
  | nil => left; simp [read] at h; simp [digits, h]
  | cons b rest ih =>
    unfold read at h
    split at h
    case isTrue d =>
      obtain ⟨next, small⟩ := room d fits
      rw [Nat.mod_eq_of_lt small] at h
      rcases ih h next with ⟨all, eq⟩ | ⟨whole, fraction, parts, all, some_, eq⟩
      · left
        refine ⟨by simpa [d] using all, ?_⟩
        rw [eq]; simp [digits]; omega
      · right
        refine ⟨b :: whole, fraction, by simp [parts], by simpa [d] using all,
          by simp; omega, ?_⟩
        rw [eq]; simp [digits]; omega
    case isFalse =>
      split at h
      case isTrue point =>
        have fits' : (n + 1) * 10 ^ rest.length ≤ 18446744073709551616 := by
          refine Nat.le_trans (Nat.mul_le_mul_left _ ?_) fits
          exact Nat.pow_le_pow_right (by omega) (by simp)
        obtain ⟨all, eq⟩ := read_fraction point.2.2 h fits'
        right
        exact ⟨[], rest, by simp [point.1], by simpa using all, by simpa using point.2.2,
          by simpa using eq⟩
      case isFalse => simp at h

/-- A text with a word is a plain decimal, and the word is that of its number. -/
theorem number_spec {text : List Nat} (h : number text ≠ 0) :
    ∃ (negative : Bool) (whole fraction : List Nat),
      text = (if negative then [45] else []) ++ whole ++
        (if fraction = [] then [] else 46 :: fraction) ∧
      whole ≠ [] ∧ (∀ b ∈ whole ++ fraction, digit b) ∧ fraction.length ≤ 16 ∧
      digits (whole ++ fraction) < 100000000000000000 ∧
      number text = pack (digits (whole ++ fraction)) fraction.length negative := by
  unfold number at h ⊢
  split at h
  case isTrue => simp at h
  case isFalse size =>
    have body : ∃ (negative : Bool) (rest : List Nat),
        text = (if negative then [45] else []) ++ rest ∧
        (if text.head? = some 45 then text.drop 1 else text) = rest ∧
        decide (text.head? = some 45) = negative := by
      cases text with
      | nil => simp at size
      | cons b tail =>
        by_cases m : b = 45
        · exact ⟨true, tail, by simp [m], by simp [m], by simp [m]⟩
        · exact ⟨false, b :: tail, by simp, by simp [m], by simp [m]⟩
    obtain ⟨negative, rest, whole_, drop, sign⟩ := body
    have short : rest.length ≤ 19 := by
      have := congrArg List.length whole_
      simp at this; omega
    have fits : (0 + 1) * 10 ^ rest.length ≤ 18446744073709551616 :=
      Nat.le_trans (by simpa using Nat.pow_le_pow_right (by omega) short) (by omega : 10 ^ 19 ≤ _)
    simp only [size, ↓reduceIte, drop, sign] at h ⊢
    split at h
    case h_1 => simp at h
    case h_2 n count point found =>
      split at h
      case isTrue => simp at h
      case isFalse good =>
        simp only [good, ↓reduceIte]
        rcases read_plain found fits with ⟨all, eq⟩ | ⟨whole, fraction, parts, all, some_, eq⟩
        · simp only [Prod.mk.injEq] at eq
          obtain ⟨rfl, rfl, rfl⟩ := eq
          refine ⟨negative, rest, [], by simpa using whole_, ?_, by simpa using all, by simp,
            by simp only [List.append_nil]; omega, by simp [places]⟩
          intro empty; subst empty; simp at good
        · simp only [Prod.mk.injEq] at eq
          obtain ⟨rfl, rfl, rfl⟩ := eq
          have split : places (0 + whole.length + fraction.length) (0 + whole.length) =
              fraction.length := by
            unfold places; rw [if_neg (by omega)]; omega
          rw [split] at good ⊢
          have long : fraction ≠ [] := by
            intro empty; subst empty; simp at good
          refine ⟨negative, whole, fraction, by simp [long, whole_, parts], ?_, all, by omega,
            by omega, rfl⟩
          intro empty; subst empty; simp at some_

end Kasumi.Predicate.Number
