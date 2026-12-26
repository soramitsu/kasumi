import Kasumi.FrozenBlockDecode

namespace Kasumi.FrozenBlock
open Source

/-! The generated index accepts and writes what the Rust index does. -/

/-- The key before the plain row at `pos`, as Rust keeps it. -/
def prior (s : Bytes) (pos at' width : Nat) : Option Bytes :=
  if pos = 0 then none else some (slice s at' width)

theorem continues_iff (s first : Bytes) (pos at' width : Nat) (fits : pos + 6 + half s pos ≤ s.length)
    (inside : at' + width ≤ s.length) :
    continues s first pos at' width ↔
      (prior s pos at' width = none ∧ keyAt s pos = first ∨
        ∃ k ∈ prior s pos at' width, k < keyAt s pos) := by
  simp only [continues, prior]
  by_cases h : pos = 0
  · rw [if_pos h, if_pos h, rank_same _ _ _ _ fits]; simp [keyAt]
  · rw [if_neg h, if_neg h, rank_eq _ _ _ _ _ _ fits inside, mark_gt]; simp [keyAt]

theorem indexStatus_stop (s first last : Bytes) (pos at' width stop : Nat) (h : pos ≥ stop) :
    indexStatus s first last pos at' width stop =
      if pos = 0 ∨ rank s at' width last 0 last.length ≠ 1 then 6 else 0 := by
  rw [indexStatus, if_pos h]

theorem indexStatus_step (s first last : Bytes) (pos at' width stop : Nat) (h : pos < stop) :
    indexStatus s first last pos at' width stop =
      if rowStatus s pos ≠ 0 then rowStatus s pos
      else if ¬continues s first pos at' width then 4
      else if s.length > 32768 ∧ pos + rowLen s pos < s.length then 5
      else indexStatus s first last (pos + rowLen s pos) (pos + 6) (half s pos) stop := by
  rw [indexStatus, if_neg (show ¬pos ≥ stop by omega)]

/-- One round of the Rust loop. -/
theorem rustIndex_next (s first last : Bytes) (pos at' width : Nat) (offsets : List UInt16)
    (h : pos < s.length) (inside : at' + width ≤ s.length) :
    if rowStatus s pos ≠ 0 then
      ∃ e, rustIndex s first last (s.drop pos) (prior s pos at' width) offsets = .error e ∧
        code e = rowStatus s pos
    else if ¬continues s first pos at' width then
      rustIndex s first last (s.drop pos) (prior s pos at' width) offsets = .error .order
    else if s.length > 32768 ∧ pos + rowLen s pos < s.length then
      rustIndex s first last (s.drop pos) (prior s pos at' width) offsets = .error .second
    else
      rustIndex s first last (s.drop pos) (prior s pos at' width) offsets =
        rustIndex s first last (s.drop (pos + rowLen s pos))
          (prior s (pos + rowLen s pos) (pos + 6) (half s pos)) (offsets ++ [UInt16.ofNat pos]) := by
  have len : (s.drop pos).length = s.length - pos := by simp
  rcases rowStatus_cases s pos with ⟨eq, a, b, c, d⟩ | ⟨eq, a⟩ | ⟨eq, a, b⟩ | ⟨eq, a, b, c⟩
  all_goals rw [eq, rustIndex, if_neg (drop_ne h)]
  case inr.inl => rw [if_pos (by decide), dif_pos (by omega)]; exact ⟨_, rfl, rfl⟩
  all_goals
    rw [dif_neg (show ¬(s.drop pos).length < 6 by omega)]
    simp only [slice_drop, Nat.add_zero]
    rw [number_half _ _ (by omega), number_quad _ _ (by omega)]
  · rw [if_neg (by decide)]
    simp only [rowLen] at d
    have ordered := continues_iff s first pos at' width (by omega) inside
    rw [if_neg (show ¬(half s pos > 4096 ∨ quad s (pos + 2) > 33554432) by omega),
      if_neg (show ¬(s.drop pos).length < 6 + (half s pos + quad s (pos + 2)) by omega),
      slice_take _ _ _ _ (by omega), List.drop_drop,
      show pos + (6 + (half s pos + quad s (pos + 2))) = pos + rowLen s pos by simp only [rowLen]; omega,
      show slice s (pos + 6) (half s pos) = keyAt s pos from rfl]
    by_cases order : continues s first pos at' width
    · rw [if_neg (not_not_intro order), if_neg (not_not_intro (ordered.mp order))]
      have more : s.drop (pos + rowLen s pos) ≠ [] ↔ pos + rowLen s pos < s.length := by simp
      by_cases second : s.length > 32768 ∧ pos + rowLen s pos < s.length
      · rw [if_pos second, if_pos ⟨second.1, more.mpr second.2⟩]
      · rw [if_neg second, if_neg (fun h => second ⟨h.1, more.mp h.2⟩), len,
          show s.length - (s.length - pos) = pos by omega, prior, if_neg (by simp only [rowLen]; omega)]
        rfl
    · rw [if_pos order, if_pos (mt ordered.mpr order)]
  · rw [if_pos (by decide), if_pos b]; exact ⟨_, rfl, rfl⟩
  · simp only [rowLen] at c
    rw [if_pos (by decide), if_neg b,
      if_pos (show (s.drop pos).length < 6 + (half s pos + quad s (pos + 2)) by omega)]
    exact ⟨_, rfl, rfl⟩

/-- The offsets of the first `j` rows. A block that is longer than its offsets
can say has one row. -/
def Placed (s : Bytes) (j : Nat) (offsets : List UInt16) : Prop :=
  offsets.length = j ∧ ∀ k, k < j → item offsets k = rowAt s k

theorem placed_step {s : Bytes} {j : Nat} {offsets : List UInt16} (done : Placed s j offsets)
    (small : rowAt s j ≤ 65535) : Placed s (j + 1) (offsets ++ [UInt16.ofNat (rowAt s j)]) := by
  refine ⟨by simp [done.1], fun k h => ?_⟩
  rw [item_append, done.1]
  split
  · exact done.2 k (by assumption)
  · rw [if_pos (by omega), show k = j by omega]; simp; omega

theorem index_end (s first last : Bytes)
    (j at' width : Nat) (offsets : List UInt16) (stop : rowAt s j = s.length)
    (before : at' + width ≤ s.length) (done : Placed s j offsets) :
    match rustIndex s first last (s.drop (rowAt s j)) (prior s (rowAt s j) at' width) offsets with
    | .ok all => indexStatus s first last (rowAt s j) at' width s.length = 0 ∧
        Placed s (j + rowsFrom s (rowAt s j) s.length) all
    | .error e => indexStatus s first last (rowAt s j) at' width s.length = code e := by
  rw [rustIndex, if_pos (by simp; omega), indexStatus_stop _ _ _ _ _ _ _ (by omega),
    rowsFrom_stop _ _ _ (by omega)]
  have same : (rowAt s j = 0 ∨ rank s at' width last 0 last.length ≠ 1) ↔
      prior s (rowAt s j) at' width ≠ some last := by
    rw [Ne, Ne, rank_same _ _ _ _ before, prior]
    by_cases h : rowAt s j = 0 <;> simp [h]
  by_cases bad : prior s (rowAt s j) at' width ≠ some last
  · rw [if_pos bad, if_pos (same.mpr bad)]; rfl
  · rw [if_neg bad, if_neg (mt same.mp bad)]; exact ⟨rfl, done⟩

theorem index_sim (s first last : Bytes) (n : Nat) : ∀ (j at' width : Nat) (offsets : List UInt16),
    s.length - rowAt s j ≤ n → rowAt s j ≤ s.length → at' + width ≤ s.length → Placed s j offsets →
    (s.length > 32768 → j = 0 ∨ rowAt s j = s.length) →
    match rustIndex s first last (s.drop (rowAt s j)) (prior s (rowAt s j) at' width) offsets with
    | .ok all => indexStatus s first last (rowAt s j) at' width s.length = 0 ∧
        Placed s (j + rowsFrom s (rowAt s j) s.length) all
    | .error e => indexStatus s first last (rowAt s j) at' width s.length = code e := by
  induction n with
  | zero =>
    intro j at' width offsets left inside before done long
    exact index_end s first last j at' width offsets (by omega) before done
  | succ n ih =>
    intro j at' width offsets left inside before done long
    by_cases stop : rowAt s j = s.length
    · exact index_end s first last j at' width offsets stop before done
    have step := rustIndex_next s first last (rowAt s j) at' width offsets (by omega) before
    rw [indexStatus_step _ _ _ _ _ _ _ (by omega)]
    split at step
    · rename_i bad
      obtain ⟨e, step, status⟩ := step
      rw [step, if_pos bad]
      exact status.symm
    rename_i good
    rw [if_neg good]
    split at step
    · rename_i order
      rw [step, if_pos order]; rfl
    rename_i order
    rw [if_neg (not_not_intro (Classical.not_not.mp order))]
    split at step
    · rename_i second
      rw [step, if_pos second]; rfl
    rename_i second
    rw [if_neg second, step]
    obtain ⟨_, a, b, c, d⟩ := (rowStatus_cases s (rowAt s j)).resolve_right (by omega)
    have small : rowAt s j ≤ 65535 := by
      by_cases h : s.length > 32768
      · rcases long h with h | h
        · subst h; simp [rowAt]
        · omega
      · omega
    have next := ih (j + 1) (rowAt s j + 6) (half s (rowAt s j)) _
      (by simp only [rowAt, rowLen]; omega) (by simpa only [rowAt] using d)
      (by simp only [rowLen] at d; omega) (placed_step done small)
      (by intro h; right; simp only [rowAt]; omega)
    rw [rowsFrom_next _ _ _ (by omega), show j + (1 + rowsFrom s (rowAt s j + rowLen s (rowAt s j)) s.length) =
      j + 1 + rowsFrom s (rowAt s j + rowLen s (rowAt s j)) s.length by omega]
    exact next

/-- The generated index accepts what the Rust index accepts, with the same
offsets, or returns the status of the same message. -/
theorem index_exact (bytes first last : Bytes) (offsets : List UInt16) (result : Nat)
    (contract : Index bytes first last offsets result)
    (room : indexable bytes.length first.length last.length offsets.length) :
    match rustIndex bytes first last bytes none [] with
    | .ok places => result = 8 + places.length ∧ places.length ≤ offsets.length ∧
        offsets.take places.length = places
    | .error e => result = code e := by
  obtain ⟨_, bad, good, items⟩ := contract
  have sim := index_sim bytes first last bytes.length 0 0 0 [] (by omega) (by simp [rowAt]) (by omega)
    ⟨rfl, by omega⟩ (fun _ => .inl rfl)
  simp only [rowAt, List.drop_zero, Nat.zero_add] at sim
  rw [show prior bytes 0 0 0 = none from rfl] at sim
  cases found : rustIndex bytes first last bytes none [] with
  | ok places =>
    rw [found] at sim
    obtain ⟨zero, state⟩ := sim
    have good := good ⟨room, zero⟩
    have items := items ⟨room, zero⟩
    have count : places.length = rowCount bytes := state.1
    refine ⟨by omega, by omega, List.ext_getElem (by simp; omega) fun k h h' => ?_⟩
    have one := items k (by omega)
    have two := state.2 k (by rw [← state.1]; exact h')
    rw [← two] at one
    simp only [item, List.getD_eq_getElem?_getD] at one
    rw [List.getElem?_eq_getElem (by omega), List.getElem?_eq_getElem h'] at one
    simpa using UInt16.toNat_inj.mp one
  | error e =>
    rw [found] at sim
    show result = code e
    rw [bad ⟨room, by rw [show indexed _ _ _ = code e from sim]; exact code_ne e⟩]
    exact sim

end Kasumi.FrozenBlock
