import Kasumi.FrozenBlockBytes

namespace Kasumi.FrozenBlock
open Source

/-! The generated encoder writes the bytes of the Rust encoder. -/

/-- The key of the plain row at `pos`. -/
def keyAt (s : Bytes) (pos : Nat) : Bytes := slice s (pos + 6) (half s pos)

theorem rowStatus_cases (s : Bytes) (pos : Nat) :
    (rowStatus s pos = 0 ∧ pos + 6 ≤ s.length ∧ half s pos ≤ 4096 ∧ quad s (pos + 2) ≤ 33554432 ∧
      pos + rowLen s pos ≤ s.length) ∨
    (rowStatus s pos = 1 ∧ s.length < pos + 6) ∨
    (rowStatus s pos = 2 ∧ pos + 6 ≤ s.length ∧ (half s pos > 4096 ∨ quad s (pos + 2) > 33554432)) ∨
    (rowStatus s pos = 1 ∧ pos + 6 ≤ s.length ∧ ¬(half s pos > 4096 ∨ quad s (pos + 2) > 33554432) ∧
      s.length < pos + rowLen s pos) := by
  simp only [rowStatus]
  split
  · exact .inr (.inl ⟨rfl, by omega⟩)
  split
  · exact .inr (.inr (.inl ⟨rfl, by omega, by assumption⟩))
  split
  · exact .inr (.inr (.inr ⟨rfl, by omega, by assumption, by omega⟩))
  · exact .inl ⟨rfl, by omega, by omega, by omega, by omega⟩

/-- The key before plain row `j`. -/
def before (s : Bytes) : Nat → Bytes
  | 0 => []
  | j + 1 => keyAt s (rowAt s j)

theorem kept_eq (s : Bytes) (j : Nat) (here : rowAt s j + 6 + half s (rowAt s j) ≤ s.length)
    (last : 0 < j → rowAt s (j - 1) + 6 + half s (rowAt s (j - 1)) ≤ s.length) :
    kept s j = alike (keyAt s (rowAt s j)) (before s j) := by
  cases j with
  | zero => cases h : keyAt s (rowAt s 0) <;> simp [kept, before, alike]
  | succ j => exact common_eq _ _ _ _ _ _ here (last (by omega))

theorem codeOf_step (s : Bytes) (j p : Nat) :
    codeOf s (j + 1) p = if p < codeAt s j then codeOf s j p else codeByte s j (p - codeAt s j) := by
  simp only [codeOf]
  split
  · rw [if_neg (by omega)]
  · rw [if_pos (by omega)]

/-- The bytes of one coded row. -/
def coded (s : Bytes) (j : Nat) : Bytes :=
  little 2 (kept s j) ++ (little 2 (half s (rowAt s j) - kept s j) ++
    (slice s (rowAt s j + 2) 4 ++
      slice s (rowAt s j + 6 + kept s j) (half s (rowAt s j) + quad s (rowAt s j + 2) - kept s j)))

theorem coded_length (s : Bytes) (j : Nat) (some : kept s j ≤ half s (rowAt s j))
    (fits : rowAt s j + rowLen s (rowAt s j) ≤ s.length) :
    (coded s j).length = 8 + half s (rowAt s j) - kept s j + quad s (rowAt s j + 2) := by
  simp only [rowLen] at fits
  simp only [coded, List.length_append, little_length]
  rw [slice_length _ _ _ (by omega), slice_length _ _ _ (by omega)]
  omega

theorem coded_byte (s : Bytes) (j i : Nat) (some : kept s j ≤ half s (rowAt s j))
    (small : half s (rowAt s j) ≤ 4096) (fits : rowAt s j + rowLen s (rowAt s j) ≤ s.length)
    (h : i < 8 + half s (rowAt s j) - kept s j + quad s (rowAt s j + 2)) :
    byte (coded s j) i = codeByte s j i := by
  simp only [rowLen] at fits
  simp only [coded, byte_append, little_length, codeByte]
  rw [slice_length _ _ _ (by omega)]
  by_cases h0 : i = 0
  · subst h0; simp only [if_true, show (0 : Nat) < 2 by omega]; exact (byte_two _).1
  by_cases h1 : i = 1
  · subst h1
    simp only [show (1 : Nat) < 2 by omega, if_true, show (1 : Nat) ≠ 0 by omega, if_false]
    rw [(byte_two _).2]; omega
  rw [if_neg (by omega), if_neg h0, if_neg h1]
  by_cases h2 : i = 2
  · subst h2; simp only [show (2 : Nat) - 2 < 2 by omega, if_true]; exact (byte_two _).1
  by_cases h3 : i = 3
  · subst h3
    simp only [show (3 : Nat) - 2 < 2 by omega, if_true, show (3 : Nat) ≠ 2 by omega, if_false]
    rw [(byte_two _).2]; omega
  rw [if_neg (by omega), if_neg h2, if_neg h3]
  by_cases h8 : i < 8
  · rw [if_pos (by omega), if_pos h8, byte_slice _ _ _ _ (by omega)]
    congr 1; omega
  · rw [if_neg (by omega), if_neg h8, byte_slice _ _ _ _ (by omega)]
    congr 1; omega

/-- What both encoders have after the rows from `j` on. -/
def Written (s : Bytes) (j : Nat) (out : Bytes) : Prop :=
  out.length = codeAt s j ∧ ∀ p, p < out.length → byte out p = codeOf s j p

theorem written_step {s : Bytes} {j : Nat} {out : Bytes} (done : Written s j out)
    (some : kept s j ≤ half s (rowAt s j)) (small : half s (rowAt s j) ≤ 4096)
    (fits : rowAt s j + rowLen s (rowAt s j) ≤ s.length) : Written s (j + 1) (out ++ coded s j) := by
  have len := coded_length s j some fits
  constructor
  · rw [List.length_append, len, done.1]; simp only [codeAt]; omega
  · intro p h
    rw [List.length_append, len] at h
    rw [byte_append, codeOf_step, ← done.1]
    split
    · exact done.2 p (by assumption)
    · exact coded_byte s j _ some small fits (by omega)

theorem drop_ne {s : Bytes} {pos : Nat} (h : pos < s.length) : s.drop pos ≠ [] := by simp; omega

theorem encodeStatus_stop (s : Bytes) (pos stop : Nat) (h : pos ≥ stop) : encodeStatus s pos stop = 0 := by
  rw [encodeStatus, if_pos h]

theorem encodeStatus_bad (s : Bytes) (pos stop : Nat) (h : pos < stop) (bad : rowStatus s pos ≠ 0) :
    encodeStatus s pos stop = rowStatus s pos := by
  rw [encodeStatus, if_neg (show ¬pos ≥ stop by omega), if_pos bad]

theorem encodeStatus_next (s : Bytes) (pos stop : Nat) (h : pos < stop) (good : rowStatus s pos = 0) :
    encodeStatus s pos stop = encodeStatus s (pos + rowLen s pos) stop := by
  rw [encodeStatus, if_neg (show ¬pos ≥ stop by omega), if_neg (show ¬rowStatus s pos ≠ 0 by omega)]

theorem rowsFrom_stop (s : Bytes) (pos stop : Nat) (h : pos ≥ stop) : rowsFrom s pos stop = 0 := by
  rw [rowsFrom, if_pos h]

theorem rowsFrom_next (s : Bytes) (pos stop : Nat) (h : pos < stop) :
    rowsFrom s pos stop = 1 + rowsFrom s (pos + rowLen s pos) stop := by
  rw [rowsFrom, if_neg (show ¬pos ≥ stop by omega)]

/-- One round of the Rust loop. -/
theorem rustEncode_next (s : Bytes) (pos : Nat) (previous out : Bytes) (h : pos < s.length) :
    if rowStatus s pos = 0 then
      rustEncode (s.drop pos) previous out =
        rustEncode (s.drop (pos + rowLen s pos)) (keyAt s pos)
          (out ++ (little 2 (alike (keyAt s pos) previous) ++
            (little 2 (half s pos - alike (keyAt s pos) previous) ++
              (slice s (pos + 2) 4 ++ slice s (pos + 6 + alike (keyAt s pos) previous)
                (half s pos + quad s (pos + 2) - alike (keyAt s pos) previous)))))
    else ∃ e, rustEncode (s.drop pos) previous out = .error e ∧ code e = rowStatus s pos := by
  have len : (s.drop pos).length = s.length - pos := by simp
  rcases rowStatus_cases s pos with ⟨eq, a, b, c, d⟩ | ⟨eq, a⟩ | ⟨eq, a, b⟩ | ⟨eq, a, b, c⟩
  all_goals rw [eq, rustEncode, if_neg (drop_ne h)]
  case inr.inl => rw [if_neg (by decide), dif_pos (by omega)]; exact ⟨_, rfl, rfl⟩
  all_goals
    rw [dif_neg (show ¬(s.drop pos).length < 6 by omega)]
    simp only [slice_drop, Nat.add_zero]
    rw [number_half _ _ (by omega), number_quad _ _ (by omega)]
  · rw [if_pos trivial]
    simp only [rowLen] at d
    rw [if_neg (show ¬(half s pos > 4096 ∨ quad s (pos + 2) > 33554432) by omega),
      if_neg (show ¬(s.drop pos).length < 6 + (half s pos + quad s (pos + 2)) by omega),
      slice_take _ _ _ _ (by omega), shared_eq, slice_skip, little_quad _ _ (by omega), List.drop_drop]
    rw [show pos + (6 + (half s pos + quad s (pos + 2))) = pos + rowLen s pos by simp only [rowLen]; omega]
    rfl
  · rw [if_neg (by decide), if_pos b]; exact ⟨_, rfl, rfl⟩
  · simp only [rowLen] at c
    rw [if_neg (by decide), if_neg b,
      if_pos (show (s.drop pos).length < 6 + (half s pos + quad s (pos + 2)) by omega)]
    exact ⟨_, rfl, rfl⟩

theorem encode_sim (s : Bytes) (n : Nat) : ∀ (j : Nat) (out : Bytes), s.length - rowAt s j ≤ n →
    rowAt s j ≤ s.length → Written s j out →
    (0 < j → rowAt s (j - 1) + 6 + half s (rowAt s (j - 1)) ≤ s.length) →
    match rustEncode (s.drop (rowAt s j)) (before s j) out with
    | .ok all => encodeStatus s (rowAt s j) s.length = 0 ∧
        Written s (j + rowsFrom s (rowAt s j) s.length) all
    | .error e => encodeStatus s (rowAt s j) s.length = code e := by
  induction n with
  | zero =>
    intro j out left inside done last
    rw [rustEncode, if_pos (by simp; omega), encodeStatus_stop _ _ _ (by omega),
      rowsFrom_stop _ _ _ (by omega)]
    exact ⟨rfl, done⟩
  | succ n ih =>
    intro j out left inside done last
    by_cases stop : rowAt s j = s.length
    · rw [rustEncode, if_pos (by simp; omega), encodeStatus_stop _ _ _ (by omega),
        rowsFrom_stop _ _ _ (by omega)]
      exact ⟨rfl, done⟩
    have step := rustEncode_next s (rowAt s j) (before s j) out (by omega)
    rcases rowStatus_cases s (rowAt s j) with ⟨eq, a, b, c, d⟩ | ⟨eq, a⟩ | ⟨eq, a, b⟩ | ⟨eq, a, b, c⟩
    · rw [if_pos eq] at step
      rw [step, encodeStatus_next _ _ _ (by omega) eq, rowsFrom_next _ _ _ (by omega)]
      have some : kept s j ≤ half s (rowAt s j) := by
        have := (alike_le (keyAt s (rowAt s j)) (before s j)).1
        simp only [rowLen] at d
        rw [← kept_eq s j (by omega) last, keyAt, slice_length _ _ _ (by omega)] at this
        exact this
      have next := ih (j + 1) (out ++ coded s j) (by simp only [rowAt, rowLen]; omega)
        (by simp only [rowAt]; omega) (written_step done some b d)
        (by intro _; simp only [Nat.add_sub_cancel]; simp only [rowLen] at d; omega)
      rw [← kept_eq s j (by simp only [rowLen] at d; omega) last,
        show j + (1 + rowsFrom s (rowAt s j + rowLen s (rowAt s j)) s.length) =
          j + 1 + rowsFrom s (rowAt s j + rowLen s (rowAt s j)) s.length by omega]
      exact next
    all_goals
      rw [if_neg (by omega)] at step
      obtain ⟨e, step, status⟩ := step
      rw [step, encodeStatus_bad _ _ _ (by omega) (by omega)]
      exact status.symm

/-- The generated encoder writes what the Rust encoder writes, or returns the
status of the same message. -/
theorem encode_exact (rows out : Bytes) (result : Nat) (contract : Encode rows out result)
    (room : encodable rows.length out.length) :
    match rustEncode rows [] [] with
    | .ok bytes => result = 8 + bytes.length ∧ bytes.length ≤ out.length ∧ out.take bytes.length = bytes
    | .error e => result = code e := by
  obtain ⟨_, bad, good, bytes⟩ := contract
  have sim := encode_sim rows rows.length 0 [] (by omega) (by simp [rowAt])
    ⟨rfl, by simp⟩ (by omega)
  simp only [rowAt, List.drop_zero, before, Nat.zero_add] at sim
  cases found : rustEncode rows [] [] with
  | ok all =>
    rw [found] at sim
    obtain ⟨zero, len, same⟩ := sim
    have good := good ⟨room, zero⟩
    have bytes := bytes ⟨room, zero⟩
    rw [rowCount, ← len] at good bytes
    refine ⟨good.1, by omega, bytes_ext (by simp; omega) fun i h => ?_⟩
    simp only [List.length_take] at h
    have : byte (out.take all.length) i = byte out i := by
      have := byte_slice out 0 all.length i (by omega)
      simpa [slice] using this
    rw [this, bytes i (by omega), same i (by omega)]
  | error e =>
    rw [found] at sim
    show result = code e
    rw [bad ⟨room, by rw [show _ = code e from sim]; exact code_ne e⟩]
    exact sim

end Kasumi.FrozenBlock
