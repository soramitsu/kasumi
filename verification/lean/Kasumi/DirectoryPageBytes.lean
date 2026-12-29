import Kasumi.DirectoryPageSource

namespace Kasumi.DirectoryPage
open Source

/-! Reads, comparisons and UTF-8 in the page models. -/

theorem byte_lt (s : Bytes) (i : Nat) : byte s i < 256 := UInt8.toNat_lt _

theorem half_lt (s : Bytes) (i : Nat) : half s i < 65536 := by
  have := byte_lt s i; have := byte_lt s (i + 1); simp only [half]; omega

theorem quad_lt (s : Bytes) (i : Nat) : quad s i < 4294967296 := by
  have := half_lt s i; have := half_lt s (i + 2); simp only [quad]; omega

theorem word_lt (s : Bytes) (i : Nat) : word s i < 18446744073709551616 := by
  have := quad_lt s i; have := quad_lt s (i + 4); simp only [word]; omega

theorem slice_length (s : Bytes) (start n : Nat) (fits : start + n ≤ s.length) :
    (slice s start n).length = n := by simp [slice]; omega

theorem slice_zero (s : Bytes) (start : Nat) : slice s start 0 = [] := by simp [slice]

theorem slice_succ (s : Bytes) (start n : Nat) (fits : start < s.length) :
    slice s start (n + 1) = s.getD start 0 :: slice s (start + 1) n := by
  rw [slice, List.drop_eq_getElem_cons fits, List.take_succ_cons, slice, List.getD,
    List.getElem?_eq_getElem fits, Option.getD_some]

theorem slice_slice (s : Bytes) (a n b m : Nat) (fits : b + m ≤ n) :
    slice (slice s a n) b m = slice s (a + b) m := by
  simp only [slice, List.drop_take, List.drop_drop, List.take_take]
  rw [Nat.min_eq_left (by omega)]

theorem byte_slice (s : Bytes) (a n i : Nat) (fits : i < n) :
    byte (slice s a n) i = byte s (a + i) := by
  simp only [byte, slice, List.getD_eq_getElem?_getD, List.getElem?_take, if_pos fits,
    List.getElem?_drop]

theorem number_byte (s : Bytes) (i : Nat) (fits : i + 1 ≤ s.length) :
    number (slice s i 1) = byte s i := by
  rw [slice_succ _ _ _ (by omega), slice_zero]
  simp [number, byte]

theorem number_half (s : Bytes) (i : Nat) (fits : i + 2 ≤ s.length) :
    number (slice s i 2) = half s i := by
  rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_zero]
  simp [number, half, byte]

theorem number_quad (s : Bytes) (i : Nat) (fits : i + 4 ≤ s.length) :
    number (slice s i 4) = quad s i := by
  rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega),
    slice_succ _ _ _ (by omega), slice_zero]
  simp only [number, quad, half, byte, List.foldr, Nat.add_assoc, Nat.reduceAdd]
  omega

theorem number_word (s : Bytes) (i : Nat) (fits : i + 8 ≤ s.length) :
    number (slice s i 8) = word s i := by
  rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega),
    slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega),
    slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_zero]
  simp only [number, word, quad, half, byte, List.foldr, Nat.add_assoc, Nat.reduceAdd]
  omega

/-- Two ranges are equal exactly when their bytes are. -/
theorem slice_eq (s t : Bytes) (a b n : Nat) (ha : a + n ≤ s.length) (hb : b + n ≤ t.length) :
    slice s a n = slice t b n ↔ ∀ i < n, byte s (a + i) = byte t (b + i) := by
  constructor
  · intro same i h
    rw [← byte_slice s a n i h, same, byte_slice t b n i h]
  · intro all
    apply List.ext_getElem
    · rw [slice_length _ _ _ ha, slice_length _ _ _ hb]
    · intro i h1 h2
      have h : i < n := by rwa [slice_length _ _ _ ha] at h1
      have here := all i h
      simp only [byte, UInt8.toNat_inj, List.getD_eq_getElem?_getD] at here
      rw [List.getElem?_eq_getElem (by omega), List.getElem?_eq_getElem (by omega)] at here
      simpa [slice] using here

theorem any_nonzero (s : Bytes) (a n : Nat) (fits : a + n ≤ s.length) :
    (slice s a n).any (· ≠ 0) = false ↔ ∀ i < n, byte s (a + i) = 0 := by
  induction n generalizing a with
  | zero => simp [slice_zero]
  | succ n ih =>
    rw [slice_succ _ _ _ (by omega), List.any_cons, Bool.or_eq_false_iff, ih _ (by omega)]
    constructor
    · rintro ⟨first, rest⟩ i h
      cases i with
      | zero => simpa [byte, ← UInt8.toNat_inj] using first
      | succ i => have := rest i (by omega); rwa [show a + (i + 1) = a + 1 + i by omega]
    · intro all
      refine ⟨by simpa [byte, ← UInt8.toNat_inj] using all 0 (by omega), fun i h => ?_⟩
      have := all (i + 1) (by omega)
      rwa [show a + 1 + i = a + (i + 1) by omega]

theorem quad_zero (s : Bytes) (i : Nat) : quad s i = 0 ↔ ∀ j < 4, byte s (i + j) = 0 := by
  simp only [quad, half]
  constructor
  · intro h j hj
    have : j = 0 ∨ j = 1 ∨ j = 2 ∨ j = 3 := by omega
    rcases this with rfl | rfl | rfl | rfl <;> simp only [Nat.add_assoc, Nat.reduceAdd, Nat.add_zero] at * <;> omega
  · intro h
    have h0 := h 0 (by omega); have h1 := h 1 (by omega)
    have h2 := h 2 (by omega); have h3 := h 3 (by omega)
    simp only [Nat.add_assoc, Nat.reduceAdd, Nat.add_zero] at *
    omega

theorem word_zero (s : Bytes) (i : Nat) : word s i = 0 ↔ ∀ j < 8, byte s (i + j) = 0 := by
  have low := quad_zero s i
  have high := quad_zero s (i + 4)
  constructor
  · intro h j hj
    simp only [word] at h
    by_cases near : j < 4
    · exact low.mp (by omega) j near
    · have := high.mp (by omega) (j - 4) (by omega)
      rwa [show i + 4 + (j - 4) = i + j by omega] at this
  · intro h
    simp only [word]
    have := low.mpr fun j hj => h j (by omega)
    have := high.mpr fun j hj => by
      have := h (4 + j) (by omega)
      rwa [← Nat.add_assoc] at this
    omega

/-! Order. -/

/-- The three results of a comparison as the generated code numbers them. -/
def mark : Ordering → Nat
  | .lt => 0
  | .eq => 1
  | .gt => 2

theorem mark_inj {a b : Ordering} : mark a = mark b ↔ a = b := by
  cases a <;> cases b <;> simp [mark]

theorem mark_lt (o : Ordering) : mark o < 3 := by cases o <;> simp [mark]

theorem compare_cons (x y : UInt8) (xs ys : Bytes) :
    compareOfLessAndEq (x :: xs) (y :: ys) =
      if x < y then .lt else if y < x then .gt else compareOfLessAndEq xs ys := by
  by_cases lt : x < y
  · have : x :: xs < y :: ys := List.cons_lt_cons_iff.mpr (.inl lt)
    simp only [compareOfLessAndEq, if_pos lt, if_pos this]
  · by_cases gt : y < x
    · have ne : x ≠ y := by rintro rfl; exact lt gt
      have : ¬x :: xs < y :: ys := by simp [List.cons_lt_cons_iff, lt, ne]
      simp [compareOfLessAndEq, lt, gt, ne, this]
    · have eq : x = y := UInt8.le_antisymm (UInt8.not_lt.mp gt) (UInt8.not_lt.mp lt)
      subst eq
      simp [compareOfLessAndEq]

theorem compare_nil_cons (y : UInt8) (ys : Bytes) : compareOfLessAndEq [] (y :: ys) = .lt := by
  simp [compareOfLessAndEq]

theorem compare_cons_nil (x : UInt8) (xs : Bytes) : compareOfLessAndEq (x :: xs) [] = .gt := by
  simp [compareOfLessAndEq]

/-- The byte loop is the order that Rust gives byte slices. -/
theorem rank_eq (s t : Bytes) (a an b bn : Nat) (ha : a + an ≤ s.length) (hb : b + bn ≤ t.length) :
    rank s a an t b bn = mark (compareOfLessAndEq (slice s a an) (slice t b bn)) := by
  induction an generalizing a b bn with
  | zero =>
    cases bn with
    | zero => simp [rank, order, slice_zero, compareOfLessAndEq, mark]
    | succ bn => rw [slice_zero, slice_succ t b bn (by omega), compare_nil_cons]; simp [rank, order, mark]
  | succ an ih =>
    cases bn with
    | zero =>
      rw [slice_zero, slice_succ s a an (by omega), compare_cons_nil]; simp [rank, order, mark]
    | succ bn =>
      rw [slice_succ s a an (by omega), slice_succ t b bn (by omega), compare_cons]
      have here : rank s a (an + 1) t b (bn + 1) =
          if byte s a < byte t b then 0 else if byte s a > byte t b then 2
          else rank s (a + 1) an t (b + 1) bn := by
        simp only [rank, order, Nat.add_lt_add_iff_right, Nat.add_right_cancel_iff]
        split
        · rfl
        · split <;> rfl
      rw [here, ih (a + 1) (b + 1) bn (by omega) (by omega)]
      simp only [byte, UInt8.lt_iff_toNat_lt, gt_iff_lt]
      split
      · rfl
      · split <;> rfl

theorem order_same (s t : Bytes) (a b n : Nat) :
    order s a t b n 1 = 1 ↔ ∀ i < n, byte s (a + i) = byte t (b + i) := by
  induction n generalizing a b with
  | zero => simp [order]
  | succ n ih =>
    simp only [order]
    split
    · constructor
      · intro h; cases h
      · intro h; have := h 0 (by omega); simp only [Nat.add_zero] at this; omega
    · split
      · constructor
        · intro h; cases h
        · intro h; have := h 0 (by omega); simp only [Nat.add_zero] at this; omega
      · rw [ih]
        constructor
        · intro h i hi
          cases i with
          | zero => simp only [Nat.add_zero]; omega
          | succ i =>
            have := h i (by omega)
            rwa [show a + (i + 1) = a + 1 + i by omega, show b + (i + 1) = b + 1 + i by omega]
        · intro h i hi
          have := h (i + 1) (by omega)
          rwa [show a + 1 + i = a + (i + 1) by omega, show b + 1 + i = b + (i + 1) by omega]

/-! UTF-8. -/

theorem shape_one {a b c d : Nat} (h : a < 128) : shape a b c d = 1 := by simp [shape, h]

theorem shape_two {a b c d : Nat} (ha : 194 ≤ a) (ha' : a < 224) (hb : cont b) : shape a b c d = 2 := by
  simp only [shape, hb, not_true_eq_false, or_false]
  rw [if_neg (by omega), if_neg (by omega), if_pos ha']

theorem shape_three {a b c d : Nat} (ha : 224 ≤ a) (ha' : a < 240) (hb : cont b) (hc : cont c)
    (long : a ≠ 224 ∨ 160 ≤ b) (plain : a ≠ 237 ∨ b < 160) : shape a b c d = 3 := by
  simp only [shape, hb, hc, not_true_eq_false, or_false]
  rw [if_neg (by omega), if_neg (by omega), if_neg (by omega), if_neg (by simp), if_pos ha',
    if_neg (by omega)]

theorem shape_four {a b c d : Nat} (ha : 240 ≤ a) (ha' : a ≤ 244) (hb : cont b) (hc : cont c) (hd : cont d)
    (long : a ≠ 240 ∨ 144 ≤ b) (last : a ≠ 244 ∨ b < 144) : shape a b c d = 4 := by
  simp only [shape, hb, hc, hd, not_true_eq_false, or_false]
  rw [if_neg (by omega), if_neg (by omega), if_neg (by omega), if_neg (by simp), if_neg (by omega),
    if_neg (by simp), if_neg (by omega)]

theorem shape_cases {a b c d w : Nat} (h : shape a b c d = w) (some : w ≠ 0) :
    (w = 1 ∧ a < 128) ∨ (w = 2 ∧ 194 ≤ a ∧ a < 224 ∧ cont b) ∨
    (w = 3 ∧ 224 ≤ a ∧ a < 240 ∧ cont b ∧ cont c ∧ (a ≠ 224 ∨ 160 ≤ b) ∧ (a ≠ 237 ∨ b < 160)) ∨
    (w = 4 ∧ 240 ≤ a ∧ a ≤ 244 ∧ cont b ∧ cont c ∧ cont d ∧ (a ≠ 240 ∨ 144 ≤ b) ∧ (a ≠ 244 ∨ b < 144)) := by
  simp only [shape] at h
  split at h
  · exact .inl ⟨h.symm, by assumption⟩
  split at h
  · omega
  rename_i two
  simp only [not_or, Decidable.not_not] at two
  split at h
  · exact .inr (.inl ⟨h.symm, by omega, by omega, two.2.2⟩)
  split at h
  · omega
  rename_i hc
  simp only [Decidable.not_not] at hc
  split at h
  · split at h
    · omega
    · exact .inr (.inr (.inl ⟨h.symm, by omega, by omega, two.2.2, hc, by omega, by omega⟩))
  split at h
  · omega
  rename_i hd
  simp only [Decidable.not_not] at hd
  split at h
  · omega
  · exact .inr (.inr (.inr ⟨h.symm, by omega, by omega, two.2.2, hc, hd, by omega, by omega⟩))

theorem byte_cons_zero (x : UInt8) (xs : Bytes) : byte (x :: xs) 0 = x.toNat := rfl
theorem byte_cons_succ (x : UInt8) (xs : Bytes) (i : Nat) : byte (x :: xs) (i + 1) = byte xs i := by
  simp [byte]

theorem ofNat_byte (n : Nat) (h : n < 256) : (UInt8.ofNat n).toNat = n := by
  simp [Nat.mod_eq_of_lt h]

/-- The first bytes of a character's encoding have its length as their shape,
whatever follows them. -/
theorem shape_encoded (c : Char) (rest : Bytes) :
    shape (byte (String.utf8EncodeChar c ++ rest) 0) (byte (String.utf8EncodeChar c ++ rest) 1)
        (byte (String.utf8EncodeChar c ++ rest) 2) (byte (String.utf8EncodeChar c ++ rest) 3) =
      (String.utf8EncodeChar c).length ∧ 0 < (String.utf8EncodeChar c).length := by
  have valid : c.val.toNat < 0xd800 ∨ 0xdfff < c.val.toNat ∧ c.val.toNat < 0x110000 := c.valid
  simp only [String.utf8EncodeChar]
  generalize c.val.toNat = n at *
  split
  · simp only [List.cons_append, List.nil_append, byte_cons_zero, List.length_cons, List.length_nil]
    rw [ofNat_byte _ (by omega)]
    exact ⟨shape_one (by omega), by omega⟩
  split
  · simp only [List.cons_append, List.nil_append, byte_cons_zero, byte_cons_succ, List.length_cons,
      List.length_nil]
    rw [ofNat_byte _ (by omega), ofNat_byte _ (by omega)]
    exact ⟨shape_two (by omega) (by omega) ⟨by omega, by omega⟩, by omega⟩
  split
  · simp only [List.cons_append, List.nil_append, byte_cons_zero, byte_cons_succ, List.length_cons,
      List.length_nil]
    rw [ofNat_byte _ (by omega), ofNat_byte _ (by omega), ofNat_byte _ (by omega)]
    exact ⟨shape_three (by omega) (by omega) ⟨by omega, by omega⟩ ⟨by omega, by omega⟩
      (by omega) (by omega), by omega⟩
  · simp only [List.cons_append, List.nil_append, byte_cons_zero, byte_cons_succ, List.length_cons,
      List.length_nil]
    rw [ofNat_byte _ (by omega), ofNat_byte _ (by omega), ofNat_byte _ (by omega),
      ofNat_byte _ (by omega)]
    exact ⟨shape_four (by omega) (by omega) ⟨by omega, by omega⟩ ⟨by omega, by omega⟩
      ⟨by omega, by omega⟩ (by omega) (by omega), by omega⟩

theorem byte_ofNat {x : UInt8} {n : Nat} (h : x.toNat = n) : UInt8.ofNat n = x := by
  subst h; exact UInt8.ofNat_toNat

theorem char_of (n : Nat) (valid : n < 0xd800 ∨ 0xdfff < n ∧ n < 0x110000) :
    ∃ c : Char, c.val.toNat = n := ⟨Char.ofNatAux n valid, rfl⟩

/-- Bytes with a shape are the encoding of a character. -/
theorem shape_decodes (s : Bytes) (pos w : Nat) (some : w ≠ 0) (fits : pos + w ≤ s.length)
    (h : shape (byte s pos) (byte s (pos + 1)) (byte s (pos + 2)) (byte s (pos + 3)) = w) :
    ∃ c : Char, String.utf8EncodeChar c = slice s pos w := by
  have ha := byte_lt s pos; have hb := byte_lt s (pos + 1)
  have hc := byte_lt s (pos + 2); have hd := byte_lt s (pos + 3)
  rcases shape_cases h some with ⟨rfl, small⟩ | ⟨rfl, low, high, cb⟩ |
      ⟨rfl, low, high, cb, cc, long, plain⟩ | ⟨rfl, low, high, cb, cc, cd, long, last⟩
  · obtain ⟨c, value⟩ := char_of (byte s pos) (by omega)
    refine ⟨c, ?_⟩
    rw [slice_succ _ _ _ (by omega), slice_zero]
    simp only [String.utf8EncodeChar, value]
    rw [if_pos (by omega), byte_ofNat (x := s.getD pos 0) (show byte s pos = _ from rfl)]
  · simp only [cont] at cb
    obtain ⟨c, value⟩ := char_of ((byte s pos - 192) * 64 + (byte s (pos + 1) - 128)) (by omega)
    refine ⟨c, ?_⟩
    rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_zero]
    simp only [String.utf8EncodeChar, value]
    rw [if_neg (by omega), if_pos (by omega),
      byte_ofNat (x := s.getD pos 0) (show byte s pos = _ by omega),
      byte_ofNat (x := s.getD (pos + 1) 0) (show byte s (pos + 1) = _ by omega)]
  · simp only [cont] at cb cc
    obtain ⟨c, value⟩ := char_of ((byte s pos - 224) * 4096 + (byte s (pos + 1) - 128) * 64 +
      (byte s (pos + 2) - 128)) (by omega)
    refine ⟨c, ?_⟩
    rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_zero]
    simp only [String.utf8EncodeChar, value]
    rw [if_neg (by omega), if_neg (by omega), if_pos (by omega),
      byte_ofNat (x := s.getD pos 0) (show byte s pos = _ by omega),
      byte_ofNat (x := s.getD (pos + 1) 0) (show byte s (pos + 1) = _ by omega),
      byte_ofNat (x := s.getD (pos + 1 + 1) 0) (show byte s (pos + 2) = _ by omega)]
  · simp only [cont] at cb cc cd
    obtain ⟨c, value⟩ := char_of ((byte s pos - 240) * 262144 + (byte s (pos + 1) - 128) * 4096 +
      (byte s (pos + 2) - 128) * 64 + (byte s (pos + 3) - 128)) (by omega)
    refine ⟨c, ?_⟩
    rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega),
      slice_succ _ _ _ (by omega), slice_zero]
    simp only [String.utf8EncodeChar, value]
    rw [if_neg (by omega), if_neg (by omega), if_neg (by omega),
      byte_ofNat (x := s.getD pos 0) (show byte s pos = _ by omega),
      byte_ofNat (x := s.getD (pos + 1) 0) (show byte s (pos + 1) = _ by omega),
      byte_ofNat (x := s.getD (pos + 1 + 1) 0) (show byte s (pos + 2) = _ by omega),
      byte_ofNat (x := s.getD (pos + 1 + 1 + 1) 0) (show byte s (pos + 3) = _ by omega)]

theorem slice_append (s : Bytes) (start m n : Nat) :
    slice s start (m + n) = slice s start m ++ slice s (start + m) n := by
  simp [slice, List.take_add]

theorem peek_slice (s : Bytes) (pos stop i : Nat) :
    peek s (pos + i) stop = byte (slice s pos (stop - pos)) i := by
  simp only [peek]
  split
  · rw [byte_slice _ _ _ _ (by omega)]
  · simp only [byte, slice, List.getD_eq_getElem?_getD, List.getElem?_take]
    rw [if_neg (by omega)]; rfl

/-- The generated scan accepts exactly the encodings of character sequences. -/
theorem utf8_iff (s : Bytes) (pos stop : Nat) (fits : stop ≤ s.length) :
    utf8 s pos stop ↔ Utf8 (slice s pos (stop - pos)) := by
  fun_induction utf8 s pos stop with
  | case1 pos done =>
    rw [show stop - pos = 0 by omega, slice_zero]
    exact ⟨fun _ => ⟨[], rfl⟩, fun _ => trivial⟩
  | case2 pos more bad =>
    simp only [false_iff]
    rintro ⟨cs, eq⟩
    cases cs with
    | nil =>
      have := slice_length s pos (stop - pos) (by omega)
      rw [eq] at this; simp at this; omega
    | cons c cs =>
      have := shape_encoded c (cs.flatMap String.utf8EncodeChar)
      rw [← List.flatMap_cons, ← eq, ← peek_slice, ← peek_slice, ← peek_slice, ← peek_slice] at this
      simp only [scalar] at bad
      simp only [Nat.add_zero] at this
      omega
  | case3 pos more good ih =>
    generalize width : scalar s pos stop = w at *
    have inside : pos + w ≤ stop := by
      simp only [scalar] at width
      rcases shape_cases width good with ⟨rfl, _⟩ | ⟨rfl, _, _, cb⟩ | ⟨rfl, _, _, _, cc, _⟩ |
          ⟨rfl, _, _, _, _, cd, _⟩
      · omega
      · simp only [cont, peek] at cb; split at cb <;> omega
      · simp only [cont, peek] at cc; split at cc <;> omega
      · simp only [cont, peek] at cd; split at cd <;> omega
    rw [ih]
    have parts : slice s pos (stop - pos) = slice s pos w ++ slice s (pos + w) (stop - (pos + w)) := by
      rw [← slice_append]; congr 1; omega
    constructor
    · rintro ⟨cs, eq⟩
      have : ∃ c : Char, String.utf8EncodeChar c = slice s pos w := by
        apply shape_decodes s pos w good (by omega)
        simp only [scalar] at width
        have found := shape_cases width good
        have plain (i : Nat) (h : i < w) : peek s (pos + i) stop = byte s (pos + i) := by
          rw [peek, if_pos (by omega)]
        have p0 := plain 0 (by omega)
        simp only [Nat.add_zero] at p0
        rw [p0] at found
        rcases found with ⟨rfl, small⟩ | ⟨rfl, low, high, cb⟩ |
            ⟨rfl, low, high, cb, cc, long, below⟩ | ⟨rfl, low, high, cb, cc, cd, long, last⟩
        · exact shape_one small
        · rw [plain 1 (by omega)] at cb; exact shape_two low high cb
        · rw [plain 1 (by omega)] at cb long below; rw [plain 2 (by omega)] at cc
          exact shape_three low high cb cc long below
        · rw [plain 1 (by omega)] at cb long last; rw [plain 2 (by omega)] at cc
          rw [plain 3 (by omega)] at cd
          exact shape_four low high cb cc cd long last
      obtain ⟨c, first⟩ := this
      exact ⟨c :: cs, by rw [parts, eq, List.flatMap_cons, first]⟩
    · rintro ⟨cs, eq⟩
      cases cs with
      | nil =>
        have := slice_length s pos (stop - pos) (by omega)
        rw [eq] at this; simp at this; omega
      | cons c cs =>
        have := shape_encoded c (cs.flatMap String.utf8EncodeChar)
        rw [← List.flatMap_cons, ← eq, ← peek_slice, ← peek_slice, ← peek_slice, ← peek_slice] at this
        simp only [Nat.add_zero] at this
        simp only [scalar] at width
        rw [width] at this
        rw [parts, List.flatMap_cons] at eq
        exact ⟨cs, (List.append_inj eq (by rw [slice_length _ _ _ (by omega)]; exact this.1)).2⟩

end Kasumi.DirectoryPage
