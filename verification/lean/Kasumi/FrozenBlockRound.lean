import Kasumi.FrozenBlockIndex

namespace Kasumi.FrozenBlock
open Source

/-! The decoder inverts the encoder, and a block that it returns also passes the
index of plain blocks. -/

theorem slice_left (xs ys : Bytes) (n : Nat) (h : n = xs.length) : slice (xs ++ ys) 0 n = xs := by
  subst h; simp [slice]

theorem slice_right (xs ys : Bytes) (a n : Nat) : slice (xs ++ ys) (xs.length + a) n = slice ys a n := by
  simp [slice, List.drop_append, List.drop_eq_nil_of_le (show xs.length ≤ xs.length + a by omega)]

theorem slice_within (s : Bytes) (m a n : Nat) (h : a + n ≤ m) : slice (s.take m) a n = slice s a n := by
  simp only [slice, List.drop_take, List.take_take]
  rw [Nat.min_eq_left (by omega)]

/-- The coded form of the plain row at `pos` behind the key `previous`. -/
def codedRow (s : Bytes) (pos : Nat) (previous : Bytes) : Bytes :=
  little 2 (alike (keyAt s pos) previous) ++
    (little 2 (half s pos - alike (keyAt s pos) previous) ++
      (slice s (pos + 2) 4 ++ slice s (pos + 6 + alike (keyAt s pos) previous)
        (half s pos + quad s (pos + 2) - alike (keyAt s pos) previous)))

/-- The key before the row at `pos` lies at `lo..hi`. -/
def Before (pos lo hi : Nat) : Prop := lo ≤ hi ∧ hi ≤ pos ∧ (pos = 0 → lo = hi)

/-- The Rust decoder expands the coded form of a row that continues the block. -/
theorem rustDecode_row (s first last rest : Bytes) (pos lo hi : Nat) (offsets : List UInt16)
    (good : rowStatus s pos = 0) (place : Before pos lo hi)
    (order : if pos = 0 then keyAt s pos = first else slice s lo (hi - lo) < keyAt s pos) :
    rustDecode first last s.length (codedRow s pos (slice s lo (hi - lo)) ++ rest) (s.take pos) offsets
        lo hi =
      rustDecode first last s.length rest (s.take (pos + rowLen s pos)) (offsets ++ [UInt16.ofNat pos])
        (pos + 6) (pos + 6 + half s pos) := by
  obtain ⟨_, a, b, c, d⟩ := (rowStatus_cases s pos).resolve_right (by omega)
  obtain ⟨le, inside, zero⟩ := place
  simp only [rowLen] at d
  have keyLen : (keyAt s pos).length = half s pos := slice_length _ _ _ (by omega)
  have oldLen : (slice s lo (hi - lo)).length = hi - lo := slice_length _ _ _ (by omega)
  have most := alike_le (keyAt s pos) (slice s lo (hi - lo))
  have same := alike_prefix (keyAt s pos) (slice s lo (hi - lo))
  rw [keyLen, oldLen] at most
  simp only [codedRow]
  generalize alike (keyAt s pos) (slice s lo (hi - lo)) = shared at *
  generalize tail : slice s (pos + 6 + shared) (half s pos + quad s (pos + 2) - shared) = data
  have dataLen : data.length = half s pos + quad s (pos + 2) - shared := by
    rw [← tail]; exact slice_length _ _ _ (by omega)
  have sizeLen : (slice s (pos + 2) 4).length = 4 := slice_length _ _ _ (by omega)
  simp only [List.append_assoc]
  generalize whole : little 2 shared ++ (little 2 (half s pos - shared) ++ (slice s (pos + 2) 4 ++
    (data ++ rest))) = input
  have len : input.length = 8 + data.length + rest.length := by
    rw [← whole]; simp only [List.length_append, little_length, sizeLen]; omega
  have one : number (slice input 0 2) = shared := by
    rw [← whole, slice_left _ _ _ (little_length _ _).symm, number_little _ _ (by omega)]
  have two : number (slice input 2 2) = half s pos - shared := by
    have := slice_right (little 2 shared) (little 2 (half s pos - shared) ++ (slice s (pos + 2) 4 ++
      (data ++ rest))) 0 2
    rw [little_length, whole, Nat.add_zero] at this
    rw [this, slice_left _ _ _ (little_length _ _).symm, number_little _ _ (by omega)]
  have skip4 : ∀ a n, slice input (4 + a) n = slice (slice s (pos + 2) 4 ++ (data ++ rest)) a n := by
    intro a n
    have := slice_right (little 2 shared ++ little 2 (half s pos - shared)) (slice s (pos + 2) 4 ++
      (data ++ rest)) a n
    rwa [List.length_append, little_length, little_length, List.append_assoc, whole] at this
  have three : number (slice input 4 4) = quad s (pos + 2) := by
    have := skip4 0 4
    rw [Nat.add_zero] at this
    rw [this, slice_left _ _ _ sizeLen.symm, number_quad _ _ (by omega)]
  have four : slice input 8 data.length = data := by
    have := slice_right (slice s (pos + 2) 4) (data ++ rest) 0 data.length
    rw [sizeLen, ← skip4] at this
    rw [show (8 : Nat) = 4 + (4 + 0) from rfl, this, slice_left _ _ _ rfl]
  have five : input.drop (8 + data.length) = rest := by
    rw [← whole, ← List.append_assoc, ← List.append_assoc, ← List.append_assoc]
    rw [List.drop_append_of_le_length (by
      simp only [List.length_append, little_length, sizeLen]; omega)]
    rw [List.drop_eq_nil_of_le (by simp only [List.length_append, little_length, sizeLen]; omega),
      List.nil_append]
  have nonempty : input ≠ [] := by intro e; rw [e] at len; simp at len; omega
  have takeLen : (s.take pos).length = pos := by simp; omega
  have amount : half s pos - shared + quad s (pos + 2) = data.length := by omega
  have total : shared + (half s pos - shared) = half s pos := by omega
  rw [rustDecode, if_neg nonempty, dif_neg (show ¬input.length < 8 by omega)]
  simp only [one, two, three, amount, total, takeLen, four, five]
  rw [if_neg (show ¬(shared > hi - lo ∨ half s pos > 4096 ∨ quad s (pos + 2) > 33554432) by omega),
    if_neg (show ¬input.length < 8 + data.length by omega),
    if_neg (show ¬6 + half s pos + quad s (pos + 2) > s.length - pos by omega)]
  have suffix : data.take (half s pos - shared) = (keyAt s pos).drop shared := by
    rw [← tail, slice_take _ _ _ _ (by omega), keyAt, slice_skip]
  have older : slice (s.take pos) (lo + shared) (hi - (lo + shared)) =
      (slice s lo (hi - lo)).drop shared := by
    rw [slice_within _ _ _ _ (by omega), slice_skip, show hi - (lo + shared) = hi - lo - shared by omega]
  have ordered : if s.take pos = [] then data.take (half s pos - shared) = first
      else slice (s.take pos) (lo + shared) (hi - (lo + shared)) < data.take (half s pos - shared) := by
    rw [suffix, older]
    by_cases h : pos = 0
    · have none : shared = 0 := by have := zero h; omega
      rw [if_pos (by simp [h]), none, List.drop_zero]
      rwa [if_pos h] at order
    · rw [if_neg (by intro e; rw [e] at takeLen; simp at takeLen; omega)]
      rw [if_neg h] at order
      exact (lt_skip _ _ _ same.symm).mpr order
  rw [if_neg (not_not_intro ordered)]
  congr 1
  rw [little_half _ _ (by omega), little_quad _ _ (by omega), slice_within _ _ _ _ (by omega)]
  have copied : slice s lo shared = slice s (pos + 6) shared := by
    have := same.symm
    rwa [slice_take _ _ _ _ (by omega), keyAt, slice_take _ _ _ _ (by omega)] at this
  rw [copied, ← tail, ← slice_append, ← slice_append, ← slice_append, take_slice]
  congr 1
  simp only [rowLen]; omega

theorem round_end (s first last : Bytes) (places : List UInt16)
    (pos lo hi : Nat) (offsets : List UInt16) (out : Bytes) (stop : pos = s.length)
    (place : Before pos lo hi) (some : pos ≠ 0 → offsets ≠ [])
    (ok : rustIndex s first last (s.drop pos) (prior s pos lo (hi - lo)) offsets = .ok places) :
    ∃ c, rustEncode (s.drop pos) (slice s lo (hi - lo)) out = .ok (out ++ c) ∧
      rustDecode first last s.length c (s.take pos) offsets lo hi = .ok (s, places) := by
  obtain ⟨le, below, zero⟩ := place
  have done : s.drop pos = [] := by simp; omega
  rw [done, rustIndex, if_pos rfl] at ok
  split at ok
  · cases ok
  rename_i last'
  have last' := Classical.not_not.mp last'
  simp only [Except.ok.injEq] at ok
  subst ok
  simp only [prior] at last'
  split at last'
  · cases last'
  rename_i later
  refine ⟨[], by rw [done, rustEncode, if_pos rfl, List.append_nil], ?_⟩
  rw [rustDecode, if_pos rfl, stop, List.take_length, if_neg (not_not_intro rfl), if_neg ?_]
  rw [Option.some.injEq] at last'
  exact fun bad => bad.elim (some later) (fun h => h last')

/-- The rows from `pos` on, coded behind the key at `lo..hi` and expanded
again. -/
theorem round_sim (s first last : Bytes) (places : List UInt16) (small : s.length ≤ 32768) (n : Nat) :
    ∀ (pos lo hi : Nat) (offsets : List UInt16) (out : Bytes), s.length - pos ≤ n → pos ≤ s.length →
    Before pos lo hi → (pos ≠ 0 → offsets ≠ []) →
    rustIndex s first last (s.drop pos) (prior s pos lo (hi - lo)) offsets = .ok places →
    ∃ c, rustEncode (s.drop pos) (slice s lo (hi - lo)) out = .ok (out ++ c) ∧
      rustDecode first last s.length c (s.take pos) offsets lo hi = .ok (s, places) := by
  induction n with
  | zero =>
    intro pos lo hi offsets out left inside place some ok
    exact round_end s first last places pos lo hi offsets out (by omega) place some ok
  | succ n ih =>
    intro pos lo hi offsets out left inside place some ok
    by_cases stop : pos = s.length
    · exact round_end s first last places pos lo hi offsets out stop place some ok
    obtain ⟨le, below, zero⟩ := place
    have index := rustIndex_next s first last pos lo (hi - lo) offsets (by omega) (by omega)
    by_cases good : rowStatus s pos = 0
    case neg =>
      rw [if_pos good] at index
      obtain ⟨e, index, _⟩ := index
      rw [index] at ok; cases ok
    rw [if_neg (not_not_intro good)] at index
    by_cases order : continues s first pos lo (hi - lo)
    case neg => rw [if_pos order] at index; rw [index] at ok; cases ok
    rw [if_neg (not_not_intro order), if_neg (by omega)] at index
    rw [index] at ok
    obtain ⟨_, a, b, c, d⟩ := (rowStatus_cases s pos).resolve_right (by omega)
    have fits := d
    simp only [rowLen] at fits
    have encode := rustEncode_next s pos (slice s lo (hi - lo)) out (by omega)
    rw [if_pos good] at encode
    have next := ih (pos + rowLen s pos) (pos + 6) (pos + 6 + half s pos) (offsets ++ [UInt16.ofNat pos])
      (out ++ codedRow s pos (slice s lo (hi - lo))) (by simp only [rowLen]; omega) d
      ⟨by omega, by simp only [rowLen]; omega, by simp only [rowLen]; omega⟩ (by simp)
      (by rwa [Nat.add_sub_cancel_left])
    obtain ⟨more, encoded, decoded⟩ := next
    rw [Nat.add_sub_cancel_left] at encoded
    refine ⟨codedRow s pos (slice s lo (hi - lo)) ++ more, ?_, ?_⟩
    · rw [← List.append_assoc, encode]; exact encoded
    · rw [rustDecode_row s first last more pos lo hi offsets good ⟨le, below, zero⟩ ?_]
      · exact decoded
      · have := (continues_iff s first pos lo (hi - lo) (by omega) (by omega)).mp order
        by_cases h : pos = 0
        · rw [if_pos h]; simpa [prior, h] using this
        · rw [if_neg h]; simpa [prior, h] using this

/-- A block that the index accepts survives encoding and decoding. -/
theorem decode_encode (s first last : Bytes) (places : List UInt16) (small : s.length ≤ 32768)
    (ok : rustIndex s first last s none [] = .ok places) :
    ∃ c, rustEncode s [] [] = .ok c ∧ rustDecode first last s.length c [] [] 0 0 = .ok (s, places) := by
  have := round_sim s first last places small s.length 0 0 0 [] [] (by omega) (by omega)
    ⟨by omega, by omega, fun _ => rfl⟩ (fun h => absurd rfl h) (by simpa [prior] using ok)
  simpa [slice_zero] using this

/-! Every decoded block passes the index. -/

theorem half_take {s : Bytes} {m pos : Nat} (h : pos + 2 ≤ m) (h' : m ≤ s.length) :
    half (s.take m) pos = half s pos := by
  rw [← number_half _ _ (by simp; omega), ← number_half s _ (by omega), slice_within _ _ _ _ h]

theorem quad_take {s : Bytes} {m pos : Nat} (h : pos + 4 ≤ m) (h' : m ≤ s.length) :
    quad (s.take m) pos = quad s pos := by
  rw [← number_quad _ _ (by simp; omega), ← number_quad s _ (by omega), slice_within _ _ _ _ h]

theorem indexed_end (first last : Bytes) (raw : Nat) (s : Bytes) (places : List UInt16)
    (input rows : Bytes) (offsets : List UInt16) (lo hi : Nat) (stop : input = [])
    (some : rows = [] ↔ offsets = [])
    (ok : rustDecode first last raw input rows offsets lo hi = .ok (s, places)) :
    s.length = raw ∧ s.take rows.length = rows ∧
      rustIndex s first last (s.drop rows.length) (prior s rows.length lo (hi - lo)) offsets =
        .ok places := by
  rw [rustDecode, if_pos stop] at ok
  split at ok
  · cases ok
  rename_i total
  split at ok
  · cases ok
  rename_i last'
  simp only [Except.ok.injEq, Prod.mk.injEq] at ok
  obtain ⟨rfl, rfl⟩ := ok
  refine ⟨by omega, List.take_length, ?_⟩
  have later : rows.length ≠ 0 := fun h => last' (.inl (some.mp (List.eq_nil_of_length_eq_zero h)))
  have same : slice rows lo (hi - lo) = last := Classical.not_not.mp fun e => last' (.inr e)
  rw [List.drop_length, rustIndex, if_pos rfl, prior, if_neg later, same, if_neg (not_not_intro rfl)]

/-- What one round of the Rust decoder appends: a row that fits behind the ones
before it. -/
theorem decode_indexed_sim (first last : Bytes) (raw : Nat) (small : raw ≤ 32768) (s : Bytes)
    (places : List UInt16) (n : Nat) : ∀ (input rows : Bytes) (offsets : List UInt16) (lo hi : Nat),
    input.length ≤ n → rows.length ≤ raw → Before rows.length lo hi → (rows = [] ↔ offsets = []) →
    rustDecode first last raw input rows offsets lo hi = .ok (s, places) →
    s.length = raw ∧ s.take rows.length = rows ∧
      rustIndex s first last (s.drop rows.length) (prior s rows.length lo (hi - lo)) offsets = .ok places := by
  induction n with
  | zero =>
    intro input rows offsets lo hi left room place some ok
    exact indexed_end first last raw s places input rows offsets lo hi (by simpa using left) some ok
  | succ n ih =>
    intro input rows offsets lo hi left room place some ok
    by_cases stop : input = []
    · exact indexed_end first last raw s places input rows offsets lo hi stop some ok
    obtain ⟨le, below, zero⟩ := place
    rw [rustDecode, if_neg stop] at ok
    split at ok
    · cases ok
    rename_i long
    simp only at ok
    split at ok
    · cases ok
    rename_i limits
    split at ok
    · cases ok
    rename_i whole
    split at ok
    · cases ok
    rename_i past
    by_cases order : if rows = [] then (slice input 8 (number (slice input 2 2) +
        number (slice input 4 4))).take (number (slice input 2 2)) = first
      else slice rows (lo + number (slice input 0 2)) (hi - (lo + number (slice input 0 2))) <
        (slice input 8 (number (slice input 2 2) + number (slice input 4 4))).take (number (slice input 2 2))
    case neg => rw [if_pos order] at ok; cases ok
    rw [if_neg (not_not_intro order)] at ok
    generalize number (slice input 0 2) = shared at *
    generalize number (slice input 2 2) = suffix at *
    generalize number (slice input 4 4) = value at *
    have tailLen : (slice input 8 (suffix + value)).length = suffix + value :=
      slice_length _ _ _ (by omega)
    generalize slice input 8 (suffix + value) = tail at *
    have oldLen : (slice rows lo shared).length = shared := slice_length _ _ _ (by omega)
    generalize body : little 2 (shared + suffix) ++ (little 4 value ++ (slice rows lo shared ++ tail)) = row
      at ok
    have rowLength : row.length = 6 + shared + suffix + value := by
      rw [← body]; simp only [List.length_append, little_length, oldLen, tailLen]; omega
    have next := ih _ _ _ _ _ (by simp only [List.length_drop]; omega)
      (by rw [List.length_append]; omega)
      ⟨by omega, by rw [List.length_append]; omega, by rw [List.length_append]; omega⟩
      (by constructor <;> intro h <;> simp at h <;> (try (rw [h.2] at rowLength; simp at rowLength; omega)))
      ok
    obtain ⟨total, taken, index⟩ := next
    rw [Nat.add_sub_cancel_left, List.length_append, rowLength] at index
    rw [List.length_append, rowLength] at taken
    have reach : rows.length + (6 + shared + suffix + value) ≤ s.length := by omega
    have old : s.take rows.length = rows := by
      have := congrArg (List.take rows.length) taken
      rwa [List.take_take, Nat.min_eq_left (by omega), List.take_append_of_le_length (by omega),
        List.take_length] at this
    -- Reads of the new row.
    have read : ∀ a n, a + n ≤ row.length → slice s (rows.length + a) n = slice row a n := by
      intro a n h
      rw [← slice_within s (rows.length + (6 + shared + suffix + value)) _ _ (by omega), taken, slice_right]
    have one : half s rows.length = shared + suffix := by
      have := read 0 2 (by omega)
      rw [Nat.add_zero, ← body, slice_left _ _ _ (little_length _ _).symm] at this
      rw [← number_half _ _ (by omega), this, number_little _ _ (by omega)]
    have two : quad s (rows.length + 2) = value := by
      have := read 2 4 (by omega)
      have skip := slice_right (little 2 (shared + suffix)) (little 4 value ++ (slice rows lo shared ++ tail))
        0 4
      rw [little_length, body, Nat.add_zero] at skip
      rw [skip, slice_left _ _ _ (little_length _ _).symm] at this
      rw [← number_quad _ _ (by omega), this, number_little _ _ (by omega)]
    have key : keyAt s rows.length = slice rows lo shared ++ tail.take suffix := by
      have := read 6 (shared + suffix) (by omega)
      have skip := slice_right (little 2 (shared + suffix) ++ little 4 value) (slice rows lo shared ++ tail)
        0 (shared + suffix)
      rw [List.length_append, little_length, little_length, List.append_assoc, body] at skip
      rw [keyAt, one, this, show (6 : Nat) = 2 + 4 + 0 from rfl, skip]
      simp only [slice, List.drop_zero] at oldLen ⊢
      rw [List.take_append, oldLen, Nat.add_sub_cancel_left, List.take_of_length_le (by omega)]
    have good : rowStatus s rows.length = 0 := by
      simp only [rowStatus, rowLen]
      rw [if_neg (by omega), if_neg (by omega), if_neg (by omega)]
    have keeps : slice s lo (hi - lo) = slice rows lo (hi - lo) := by
      conv => rhs; rw [← old]
      rw [slice_within _ _ _ _ (by omega)]
    have rising : continues s first rows.length lo (hi - lo) := by
      rw [continues_iff _ _ _ _ _ (by omega) (by omega), prior, keeps, key]
      by_cases h : rows.length = 0
      · have : rows = [] := List.eq_nil_of_length_eq_zero h
        rw [if_pos this] at order
        have none : shared = 0 := by have := zero h; omega
        rw [if_pos h]
        exact .inl ⟨rfl, by rw [none, slice_zero, List.nil_append, order]⟩
      · have : rows ≠ [] := by intro e; exact h (by rw [e]; rfl)
        rw [if_neg this] at order
        rw [if_neg h]
        refine .inr ⟨_, rfl, ?_⟩
        rw [show hi - lo = shared + (hi - (lo + shared)) by omega, slice_append]
        exact (append_lt _ _ _).mpr order
    have step := rustIndex_next s first last rows.length lo (hi - lo) offsets (by omega) (by omega)
    rw [if_neg (not_not_intro good), if_neg (not_not_intro rising), if_neg (by omega)] at step
    refine ⟨total, old, ?_⟩
    rw [step, show rowLen s rows.length = 6 + shared + suffix + value by simp only [rowLen]; omega, one]
    exact index

/-- The index accepts every block that the decoder returns, with the same
offsets. -/
theorem decode_indexed (c first last s : Bytes) (raw : Nat) (places : List UInt16) (small : raw ≤ 32768)
    (ok : rustDecode first last raw c [] [] 0 0 = .ok (s, places)) :
    s.length = raw ∧ rustIndex s first last s none [] = .ok places := by
  have := decode_indexed_sim first last raw small s places c.length c [] [] 0 0 (by omega) (by simp)
    ⟨by omega, by simp, fun _ => rfl⟩ (by simp) ok
  exact ⟨this.1, by simpa [prior] using this.2.2⟩

/-! The rows of an accepted block. -/

theorem rustKey_eq (s : Bytes) (o : List UInt16) (k : Nat) (h : item o k + 2 ≤ s.length) :
    rustKey s (o.getD k 0) = keyAt s (item o k) := by
  show slice s (item o k + 6) (number (slice s (item o k) 2)) = _
  rw [number_half _ _ h]; rfl

/-- A block that both validators accept. -/
structure Block (s first last : Bytes) (o : List UInt16) : Prop where
  small : s.length ≤ 32768
  some : 0 < o.length
  count : 6 * o.length ≤ s.length
  fits : ∀ i, i < o.length → fits s (item o i)
  first : keyAt s (item o 0) = first
  last : keyAt s (item o (o.length - 1)) = last
  next : ∀ i, i + 1 < o.length → keyAt s (item o i) < keyAt s (item o (i + 1))

/-- The rows that the index has passed. -/
structure Passed (s first : Bytes) (pos lo width : Nat) (o : List UInt16) : Prop where
  place : pos = 0 ↔ o = []
  count : 6 * o.length ≤ pos
  fits : ∀ i, i < o.length → fits s (item o i)
  first : o ≠ [] → keyAt s (item o 0) = first
  last : o ≠ [] → lo = item o (o.length - 1) + 6 ∧ width = half s (item o (o.length - 1))
  next : ∀ i, i + 1 < o.length → keyAt s (item o i) < keyAt s (item o (i + 1))

theorem block_end (s first last : Bytes) (places : List UInt16) (small : s.length ≤ 32768)
    (pos lo width : Nat) (o : List UInt16) (stop : pos = s.length)
    (passed : Passed s first pos lo width o)
    (ok : rustIndex s first last (s.drop pos) (prior s pos lo width) o = .ok places) :
    Block s first last places := by
  rw [rustIndex, if_pos (by simp; omega)] at ok
  split at ok
  · cases ok
  rename_i last'
  have last' := Classical.not_not.mp last'
  simp only [Except.ok.injEq] at ok
  subst ok
  simp only [prior] at last'
  split at last'
  · cases last'
  rename_i later
  have some : o ≠ [] := fun z => later (passed.place.mpr z)
  obtain ⟨at_, wide⟩ := passed.last some
  rw [Option.some.injEq] at last'
  exact ⟨small, List.length_pos_iff.mpr some, by have := passed.count; omega, passed.fits,
    passed.first some, by rw [keyAt, ← at_, ← wide]; exact last', passed.next⟩

theorem block_sim (s first last : Bytes) (places : List UInt16) (small : s.length ≤ 32768) (n : Nat) :
    ∀ (pos lo width : Nat) (o : List UInt16), s.length - pos ≤ n → pos ≤ s.length →
    lo + width ≤ s.length → Passed s first pos lo width o →
    rustIndex s first last (s.drop pos) (prior s pos lo width) o = .ok places →
    Block s first last places := by
  induction n with
  | zero =>
    intro pos lo width o left inside before passed ok
    exact block_end s first last places small pos lo width o (by omega) passed ok
  | succ n ih =>
    intro pos lo width o left inside before passed ok
    by_cases stop : pos = s.length
    · exact block_end s first last places small pos lo width o stop passed ok
    have index := rustIndex_next s first last pos lo width o (by omega) before
    by_cases good : rowStatus s pos = 0
    case neg =>
      rw [if_pos good] at index
      obtain ⟨e, index, _⟩ := index
      rw [index] at ok; cases ok
    rw [if_neg (not_not_intro good)] at index
    by_cases order : continues s first pos lo width
    case neg => rw [if_pos order] at index; rw [index] at ok; cases ok
    rw [if_neg (not_not_intro order), if_neg (by omega)] at index
    rw [index] at ok
    obtain ⟨_, a, b, c, d⟩ := (rowStatus_cases s pos).resolve_right (by omega)
    have inside' := d
    simp only [rowLen] at d
    have rising := (continues_iff s first pos lo width (by omega) before).mp order
    have old : ∀ i, i < o.length → item (o ++ [UInt16.ofNat pos]) i = item o i := by
      intro i h; rw [item_append, if_pos h]
    have new : item (o ++ [UInt16.ofNat pos]) o.length = pos := by
      rw [item_append, if_neg (by omega), if_pos rfl]; simp; omega
    refine ih (pos + rowLen s pos) (pos + 6) (half s pos) _ (by simp only [rowLen]; omega) inside'
      (by omega) ?_ ok
    constructor
    · simp only [rowLen]; constructor
      · intro h; omega
      · intro h; simp at h
    · have := passed.count; simp only [List.length_append, List.length_singleton, rowLen]; omega
    · intro i h
      simp only [List.length_append, List.length_singleton] at h
      by_cases e : i = o.length
      · rw [e, new]; exact ⟨a, by omega⟩
      · rw [old i (by omega)]; exact passed.fits i (by omega)
    · intro _
      by_cases e : o = []
      · subst e
        have zero := passed.place.mpr rfl
        have : item ([] ++ [UInt16.ofNat pos]) 0 = pos := new
        rw [this]
        simpa [prior, zero] using rising
      · rw [old 0 (by have := List.length_pos_iff.mpr e; omega)]; exact passed.first e
    · intro _
      simp only [List.length_append, List.length_singleton, Nat.add_sub_cancel, new]
      trivial
    · intro i h
      simp only [List.length_append, List.length_singleton] at h
      by_cases e : i + 1 = o.length
      · have some : o ≠ [] := by intro z; rw [z] at e; simp at e
        have later : pos ≠ 0 := fun z => some (passed.place.mp z)
        obtain ⟨at_, wide⟩ := passed.last some
        rw [old i (by omega), e, new]
        simp only [prior, if_neg later] at rising
        rcases rising with ⟨h, _⟩ | ⟨k, h, rising⟩
        · cases h
        · simp only [Option.mem_def, Option.some.injEq] at h
          subst h
          rw [show i = o.length - 1 by omega, keyAt, ← at_, ← wide]
          exact rising
      · rw [old i (by omega), old (i + 1) (by omega)]; exact passed.next i (by omega)

/-- An accepted block has the named first and last keys, and its keys rise. -/
theorem index_block (s first last : Bytes) (places : List UInt16) (small : s.length ≤ 32768)
    (ok : rustIndex s first last s none [] = .ok places) : Block s first last places :=
  block_sim s first last places small s.length 0 0 0 [] (by omega) (by omega) (by omega)
    ⟨by simp, by simp, by simp, by simp, by simp, by simp⟩ (by simpa [prior] using ok)

theorem Block.rising {s first last : Bytes} {o : List UInt16} (block : Block s first last o) {i j : Nat}
    (h : i < j) (h' : j < o.length) : keyAt s (item o i) < keyAt s (item o j) := by
  induction j with
  | zero => omega
  | succ j ih =>
    have step := block.next j h'
    by_cases e : i = j
    · rwa [e]
    · exact List.lt_trans (ih (by omega) (by omega)) step

end Kasumi.FrozenBlock
