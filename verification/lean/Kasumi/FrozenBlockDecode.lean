import Kasumi.FrozenBlockEncode

namespace Kasumi.FrozenBlock
open Source

/-! The generated decoder accepts and writes what the Rust decoder does. -/

theorem codeStatus_cases (c : Bytes) (pos width : Nat) :
    (codeStatus c pos width = 0 ∧ pos + 8 ≤ c.length ∧ half c pos ≤ width ∧ widthAt c pos ≤ 4096 ∧
      quad c (pos + 4) ≤ 33554432 ∧ pos + codeLen c pos ≤ c.length) ∨
    (codeStatus c pos width = 1 ∧ c.length < pos + 8) ∨
    (codeStatus c pos width = 2 ∧ pos + 8 ≤ c.length ∧
      (half c pos > width ∨ widthAt c pos > 4096 ∨ quad c (pos + 4) > 33554432)) ∨
    (codeStatus c pos width = 1 ∧ pos + 8 ≤ c.length ∧
      ¬(half c pos > width ∨ widthAt c pos > 4096 ∨ quad c (pos + 4) > 33554432) ∧
      c.length < pos + codeLen c pos) := by
  simp only [codeStatus]
  split
  · exact .inr (.inl ⟨rfl, by omega⟩)
  split
  · exact .inr (.inr (.inl ⟨rfl, by omega, by assumption⟩))
  split
  · exact .inr (.inr (.inr ⟨rfl, by omega, by assumption, by omega⟩))
  · exact .inl ⟨rfl, by omega, by omega, by omega, by omega, by omega⟩

theorem orderKey_eq (s : Bytes) (a : Nat) (c : Bytes) (j b : Nat) (t : Bytes) (q : Nat) (left tie : Nat)
    (same : ∀ i, i < left → byte t (q + i) = letter c j (b + i)) :
    orderKey s a c j b left tie = order s a t q left tie := by
  induction left generalizing a b q with
  | zero => rfl
  | succ left ih =>
    have here := same 0 (by omega)
    simp only [Nat.add_zero] at here
    simp only [orderKey, order, here]
    rw [ih (a + 1) (b + 1) (q + 1) (fun i h => by
      have := same (i + 1) (by omega)
      rwa [show q + (i + 1) = q + 1 + i by omega, show b + (i + 1) = b + 1 + i by omega] at this)]

theorem rankKey_eq (s : Bytes) (a an : Nat) (c : Bytes) (j b bn : Nat) (t : Bytes) (q : Nat)
    (same : ∀ i, i < bn → byte t (q + i) = letter c j (b + i)) :
    rankKey s a an c j b bn = rank s a an t q bn := by
  simp only [rankKey, rank]
  split
  · exact orderKey_eq _ _ _ _ _ _ _ _ _ fun i h => same i (by omega)
  split
  · exact orderKey_eq _ _ _ _ _ _ _ _ _ fun i h => same i (by omega)
  · exact orderKey_eq _ _ _ _ _ _ _ _ _ fun i h => same i (by omega)

theorem plain_step (c : Bytes) (j p : Nat) :
    plain c (j + 1) p = if p < place c j then plain c j p else plainByte c j (p - place c j) := by
  simp only [plain]
  split
  · rw [if_neg (by omega)]
  · rw [if_pos (by omega)]

/-- The rows and offsets after the coded rows before number `j`, and where the
last key among them is. -/
structure Restored (c : Bytes) (j : Nat) (rows : Bytes) (offsets : List UInt16) (lo hi width : Nat) :
    Prop where
  length : rows.length = place c j
  bytes : ∀ p, p < rows.length → byte rows p = plain c j p
  count : offsets.length = j
  places : ∀ k, k < j → item offsets k = place c k
  first : j = 0 → lo = 0 ∧ width = 0
  range : hi = lo + width
  inside : hi ≤ rows.length
  key : ∀ i, i < width → byte rows (lo + i) = letter c j i

theorem place_low (c : Bytes) (j : Nat) : 6 * j ≤ place c j := by
  induction j with
  | zero => simp [place]
  | succ j ih => simp only [place, plainLen]; omega

/-- The plain form of one coded row. -/
def expanded (c rows : Bytes) (pos lo : Nat) : Bytes :=
  little 2 (widthAt c pos) ++ (slice c (pos + 4) 4 ++ (slice rows lo (half c pos) ++
    slice c (pos + 8) (half c (pos + 2) + quad c (pos + 4))))

theorem expanded_length (c rows : Bytes) (pos lo : Nat) (fits : pos + codeLen c pos ≤ c.length)
    (inside : lo + half c pos ≤ rows.length) : (expanded c rows pos lo).length = plainLen c pos := by
  simp only [codeLen] at fits
  simp only [expanded, List.length_append, little_length, plainLen, widthAt]
  rw [slice_length _ _ _ (by omega), slice_length _ _ _ inside, slice_length _ _ _ (by omega)]
  omega

theorem letter_step (c : Bytes) (j i : Nat) :
    letter c (j + 1) i = if i < half c (start c j) then letter c j i
      else byte c (start c j + 8 + i - half c (start c j)) := by
  simp only [letter]
  split
  · rw [if_neg (by omega)]
  · rw [if_pos (by omega)]

theorem expanded_byte (c rows : Bytes) (j lo width i : Nat)
    (fits : start c j + codeLen c (start c j) ≤ c.length) (small : widthAt c (start c j) ≤ 4096)
    (inside : lo + width ≤ rows.length) (shared : half c (start c j) ≤ width)
    (key : ∀ i, i < width → byte rows (lo + i) = letter c j i) (h : i < plainLen c (start c j)) :
    byte (expanded c rows (start c j) lo) i = plainByte c j i := by
  simp only [codeLen] at fits
  simp only [plainLen, widthAt] at h
  simp only [expanded, byte_append, little_length, plainByte]
  rw [slice_length _ _ _ (by omega), slice_length _ _ _ (by omega)]
  by_cases h0 : i = 0
  · subst h0; simp only [if_true, show (0 : Nat) < 2 by omega]; exact (byte_two _).1
  by_cases h1 : i = 1
  · subst h1
    simp only [show (1 : Nat) < 2 by omega, if_true, show (1 : Nat) ≠ 0 by omega, if_false]
    rw [(byte_two _).2]; omega
  rw [if_neg (by omega), if_neg h0, if_neg h1]
  by_cases h6 : i < 6
  · rw [if_pos (by omega), if_pos h6, byte_slice _ _ _ _ (by omega)]
    congr 1; omega
  rw [if_neg (by omega), if_neg h6, letter_step]
  by_cases h' : i - 6 < half c (start c j)
  · rw [if_pos (by omega), if_pos h', byte_slice _ _ _ _ (by omega), ← key _ (by omega)]
    congr 1
  · rw [if_neg (by omega), if_neg h', byte_slice _ _ _ _ (by omega)]
    congr 1; omega

theorem item_append (xs : List UInt16) (y : UInt16) (k : Nat) :
    item (xs ++ [y]) k = if k < xs.length then item xs k else if k = xs.length then y.toNat else 0 := by
  simp only [item, List.getD_eq_getElem?_getD, List.getElem?_append]
  split
  · rfl
  · by_cases h : k = xs.length
    · simp [h]
    · rw [if_neg h, List.getElem?_eq_none (by simp; omega)]; rfl

theorem restored_step {c : Bytes} {j : Nat} {rows : Bytes} {offsets : List UInt16} {lo hi width : Nat}
    (state : Restored c j rows offsets lo hi width)
    (fits : start c j + codeLen c (start c j) ≤ c.length) (small : widthAt c (start c j) ≤ 4096)
    (shared : half c (start c j) ≤ width) (low : rows.length ≤ 65535) :
    Restored c (j + 1) (rows ++ expanded c rows (start c j) lo) (offsets ++ [UInt16.ofNat rows.length])
      (rows.length + 6) (rows.length + 6 + widthAt c (start c j)) (widthAt c (start c j)) := by
  have inside := state.inside
  have range := state.range
  have len := expanded_length c rows (start c j) lo fits (by omega)
  have key := state.key
  have at_ : ∀ i, i < plainLen c (start c j) →
      byte (rows ++ expanded c rows (start c j) lo) (rows.length + i) = plainByte c j i := by
    intro i h
    rw [byte_append, if_neg (by omega), Nat.add_sub_cancel_left]
    exact expanded_byte c rows j lo width i fits small (by omega) shared key h
  constructor
  · rw [List.length_append, len, state.length]; rfl
  · intro p h
    rw [plain_step, ← state.length]
    split
    · rename_i h
      rw [byte_append, if_pos h, state.bytes p h]
    · rw [List.length_append, len] at h
      have := at_ (p - rows.length) (by omega)
      rwa [show rows.length + (p - rows.length) = p by omega] at this
  · simp [state.count]
  · intro k h
    rw [item_append, state.count]
    split
    · exact state.places k (by assumption)
    · rw [if_pos (by omega), show k = j by omega, ← state.length]
      simp; omega
  · intro h; omega
  · rfl
  · rw [List.length_append, len]; simp only [plainLen]; omega
  · intro i h
    rw [show rows.length + 6 + i = rows.length + (6 + i) by omega, at_ _ (by simp only [plainLen]; omega)]
    simp only [plainByte]
    rw [if_neg (by omega), if_neg (by omega), if_neg (by omega), Nat.add_sub_cancel_left]

theorem rises_iff {c first : Bytes} {j : Nat} {rows : Bytes} {offsets : List UInt16} {lo hi width : Nat}
    (state : Restored c j rows offsets lo hi width)
    (fits : start c j + codeLen c (start c j) ≤ c.length) (shared : half c (start c j) ≤ width) :
    rises c first j (start c j) width ↔
      if rows = [] then slice c (start c j + 8) (half c (start c j + 2)) = first
      else slice rows (lo + half c (start c j)) (hi - (lo + half c (start c j))) <
        slice c (start c j + 8) (half c (start c j + 2)) := by
  simp only [codeLen] at fits
  have inside := state.inside
  have range := state.range
  have low := place_low c j
  have len := state.length
  simp only [rises]
  by_cases h : j = 0
  · have : rows = [] := by apply List.eq_nil_of_length_eq_zero; rw [len, h]; rfl
    rw [if_pos h, if_pos this, rank_same _ _ _ _ (by omega)]
  · have : rows ≠ [] := by intro e; rw [e] at len; simp at len; omega
    rw [if_neg h, if_neg this, rankKey_eq _ _ _ _ _ _ _ rows (lo + half c (start c j)) (fun i h => by
      rw [show lo + half c (start c j) + i = lo + (half c (start c j) + i) by omega]
      exact state.key _ (by omega)), rank_eq _ _ _ _ _ _ (by omega) (by omega), mark_gt,
      show hi - (lo + half c (start c j)) = width - half c (start c j) by omega]

/-- One round of the Rust loop. -/
theorem rustDecode_next (c first last : Bytes) (raw j : Nat) (rows : Bytes) (offsets : List UInt16)
    (lo hi width : Nat) (h : start c j < c.length) (state : Restored c j rows offsets lo hi width)
    (room : rows.length ≤ raw) :
    if codeStatus c (start c j) width ≠ 0 then
      ∃ e, rustDecode first last raw (c.drop (start c j)) rows offsets lo hi = .error e ∧
        code e = codeStatus c (start c j) width
    else if rows.length + plainLen c (start c j) > raw then
      rustDecode first last raw (c.drop (start c j)) rows offsets lo hi = .error .past
    else if ¬rises c first j (start c j) width then
      rustDecode first last raw (c.drop (start c j)) rows offsets lo hi = .error .order
    else
      rustDecode first last raw (c.drop (start c j)) rows offsets lo hi =
        rustDecode first last raw (c.drop (start c (j + 1))) (rows ++ expanded c rows (start c j) lo)
          (offsets ++ [UInt16.ofNat rows.length]) (rows.length + 6)
          (rows.length + 6 + widthAt c (start c j)) := by
  have len : (c.drop (start c j)).length = c.length - start c j := by simp
  have range := state.range
  rcases codeStatus_cases c (start c j) width with
    ⟨eq, a, b, d, e, f⟩ | ⟨eq, a⟩ | ⟨eq, a, b⟩ | ⟨eq, a, b, d⟩
  all_goals rw [eq, rustDecode, if_neg (drop_ne h)]
  case inr.inl => rw [if_pos (by decide), dif_pos (by omega)]; exact ⟨_, rfl, rfl⟩
  all_goals
    rw [dif_neg (show ¬(c.drop (start c j)).length < 8 by omega)]
    simp only [slice_drop, Nat.add_zero]
    rw [number_half _ _ (by omega), number_half _ _ (by omega), number_quad _ _ (by omega),
      show hi - lo = width by omega, show half c (start c j) + half c (start c j + 2) =
        widthAt c (start c j) from rfl]
  · rw [if_neg (by decide)]
    have ordered := rises_iff (first := first) state f b
    simp only [codeLen] at f
    rw [if_neg (show ¬(half c (start c j) > width ∨ widthAt c (start c j) > 4096 ∨
        quad c (start c j + 4) > 33554432) by omega),
      if_neg (show ¬(c.drop (start c j)).length < 8 + (half c (start c j + 2) + quad c (start c j + 4)) by
        omega)]
    rw [slice_take _ _ _ _ (by omega)]
    by_cases past : rows.length + plainLen c (start c j) > raw
    · rw [if_pos past, if_pos (show 6 + widthAt c (start c j) + quad c (start c j + 4) >
        raw - rows.length by simp only [plainLen] at past; omega)]
    rw [if_neg past, if_neg (show ¬(6 + widthAt c (start c j) + quad c (start c j + 4) >
      raw - rows.length) by simp only [plainLen] at past; omega)]
    by_cases order : rises c first j (start c j) width
    · rw [if_neg (not_not_intro order), if_neg (not_not_intro (ordered.mp order)), List.drop_drop,
        little_quad _ _ (by omega)]
      rw [show start c j + (8 + (half c (start c j + 2) + quad c (start c j + 4))) = start c (j + 1) by
        simp only [start, codeLen]; omega]
      rfl
    · rw [if_pos order, if_pos (mt ordered.mpr order)]
  · rw [if_pos (by decide), if_pos b]; exact ⟨_, rfl, rfl⟩
  · simp only [codeLen] at d
    rw [if_pos (by decide), if_neg b, if_pos (show (c.drop (start c j)).length <
      8 + (half c (start c j + 2) + quad c (start c j + 4)) by omega)]
    exact ⟨_, rfl, rfl⟩

theorem codesFrom_stop (c : Bytes) (pos stop : Nat) (h : pos ≥ stop) : codesFrom c pos stop = 0 := by
  rw [codesFrom, if_pos h]

theorem codesFrom_next (c : Bytes) (pos stop : Nat) (h : pos < stop) :
    codesFrom c pos stop = 1 + codesFrom c (pos + codeLen c pos) stop := by
  rw [codesFrom, if_neg (show ¬pos ≥ stop by omega)]

theorem decodeStatus_step (c first last : Bytes) (raw j pos done width stop : Nat) (h : pos < stop) :
    decodeStatus c first last raw j pos done width stop =
      if codeStatus c pos width ≠ 0 then codeStatus c pos width
      else if done + plainLen c pos > raw then 3
      else if ¬rises c first j pos width then 4
      else decodeStatus c first last raw (j + 1) (pos + codeLen c pos) (done + plainLen c pos)
        (widthAt c pos) stop := by
  rw [decodeStatus, if_neg (show ¬pos ≥ stop by omega)]

theorem decodeStatus_stop (c first last : Bytes) (raw j pos done width stop : Nat) (h : pos ≥ stop) :
    decodeStatus c first last raw j pos done width stop =
      if done ≠ raw then 5
      else if j = 0 ∨ rankKey last 0 last.length c j 0 width ≠ 1 then 6
      else 0 := by
  rw [decodeStatus, if_pos h]

theorem decode_end (c first last : Bytes) (raw : Nat)
    (j : Nat) (rows : Bytes) (offsets : List UInt16) (lo hi width : Nat)
    (stop : start c j = c.length) (state : Restored c j rows offsets lo hi width) :
    match rustDecode first last raw (c.drop (start c j)) rows offsets lo hi with
    | .ok (all, places) => decodeStatus c first last raw j (start c j) (place c j) width c.length = 0 ∧
        all.length = raw ∧
        ∃ lo hi width, Restored c (j + codesFrom c (start c j) c.length) all places lo hi width
    | .error e =>
        decodeStatus c first last raw j (start c j) (place c j) width c.length = code e := by
  have inside := state.inside
  have range := state.range
  rw [rustDecode, if_pos (by simp; omega), decodeStatus_stop _ _ _ _ _ _ _ _ _ (by omega),
    codesFrom_stop _ _ _ (by omega), ← state.length]
  by_cases total : rows.length = raw
  · rw [if_neg (not_not_intro total), if_neg (not_not_intro total)]
    have none : offsets = [] ↔ j = 0 := by
      rw [← state.count]; exact List.length_eq_zero_iff.symm
    have same : rankKey last 0 last.length c j 0 width = 1 ↔ slice rows lo (hi - lo) = last := by
      rw [rankKey_eq _ _ _ _ _ _ _ rows lo (fun i h => by simpa using state.key i h),
        rank_eq _ _ _ _ _ _ (by omega) (by omega), mark_eq, slice_all _ _ rfl,
        show hi - lo = width by omega]
      exact eq_comm
    by_cases bad : offsets = [] ∨ slice rows lo (hi - lo) ≠ last
    · rw [if_pos bad, if_pos (bad.imp none.mp (mt same.mp))]; rfl
    · rw [if_neg bad, if_neg (mt (Or.imp none.mpr (mt same.mpr)) bad)]
      exact ⟨rfl, total, lo, hi, width, state⟩
  · rw [if_pos total, if_pos total]; rfl

theorem decode_sim (c first last : Bytes) (raw : Nat) (small : raw ≤ 65535) (n : Nat) :
    ∀ (j : Nat) (rows : Bytes) (offsets : List UInt16) (lo hi width : Nat),
    c.length - start c j ≤ n → start c j ≤ c.length → rows.length ≤ raw →
    Restored c j rows offsets lo hi width →
    match rustDecode first last raw (c.drop (start c j)) rows offsets lo hi with
    | .ok (all, places) => decodeStatus c first last raw j (start c j) (place c j) width c.length = 0 ∧
        all.length = raw ∧
        ∃ lo hi width, Restored c (j + codesFrom c (start c j) c.length) all places lo hi width
    | .error e =>
        decodeStatus c first last raw j (start c j) (place c j) width c.length = code e := by
  induction n with
  | zero =>
    intro j rows offsets lo hi width left inside room state
    exact decode_end c first last raw j rows offsets lo hi width (by omega) state
  | succ n ih =>
    intro j rows offsets lo hi width left inside room state
    by_cases stop : start c j = c.length
    · exact decode_end c first last raw j rows offsets lo hi width stop state
    have step := rustDecode_next c first last raw j rows offsets lo hi width (by omega) state room
    rw [decodeStatus_step _ _ _ _ _ _ _ _ _ (by omega), ← state.length]
    split at step
    · rename_i bad
      obtain ⟨e, step, status⟩ := step
      rw [step, if_pos bad]
      exact status.symm
    rename_i good
    rw [if_neg good]
    split at step
    · rename_i past
      rw [step, if_pos past]; rfl
    rename_i past
    rw [if_neg past]
    split at step
    · rename_i order
      rw [step, if_pos order]; rfl
    rename_i order
    rw [if_neg order, step]
    obtain ⟨_, a, b, d, e, f⟩ := (codeStatus_cases c (start c j) width).resolve_right (by omega)
    have next := restored_step state f d b (by omega)
    have := ih (j + 1) _ _ _ _ _ (by simp only [start, codeLen]; omega) (by simpa only [start] using f)
      (by rw [next.length]; simp only [place]; rw [← state.length]; omega) next
    rw [codesFrom_next _ _ _ (by omega), show j + (1 + codesFrom c (start c j + codeLen c (start c j)) c.length)
      = j + 1 + codesFrom c (start c j + codeLen c (start c j)) c.length by omega]
    rw [state.length] at this ⊢
    exact this

/-- The generated decoder accepts what the Rust decoder accepts, with the same
rows and offsets, or returns the status of the same message. -/
theorem decode_exact (input first last rows : Bytes) (offsets : List UInt16) (result : Nat)
    (contract : Decode input first last rows offsets result)
    (room : decodable input.length first.length last.length rows.length offsets.length) :
    match rustDecode first last rows.length input [] [] 0 0 with
    | .ok (bytes, places) => result = 8 + places.length ∧ places.length ≤ offsets.length ∧
        rows = bytes ∧ offsets.take places.length = places
    | .error e => result = code e := by
  obtain ⟨_, bad, good, bytes, items⟩ := contract
  have sim := decode_sim input first last rows.length room.2.2.2.1 input.length 0 [] [] 0 0 0
    (by omega) (by simp [start]) (by simp)
    ⟨rfl, by simp, rfl, by omega, fun _ => ⟨rfl, rfl⟩, rfl, by simp, by omega⟩
  simp only [start, place, List.drop_zero, Nat.zero_add] at sim
  cases found : rustDecode first last rows.length input [] [] 0 0 with
  | ok all =>
    obtain ⟨all, places⟩ := all
    rw [found] at sim
    obtain ⟨zero, total, _, _, _, state⟩ := sim
    have good := good ⟨room, zero⟩
    have bytes := bytes ⟨room, zero⟩
    have items := items ⟨room, zero⟩
    have count : places.length = codeCount input := state.count
    refine ⟨by omega, by omega, bytes_ext total.symm fun i h => ?_, ?_⟩
    · rw [bytes i h, state.bytes i (by omega)]; rfl
    · apply List.ext_getElem (by simp; omega)
      intro k h h'
      have one := items k (by omega)
      have two := state.places k (by rw [← state.count]; exact h')
      rw [← two] at one
      simp only [item, List.getD_eq_getElem?_getD] at one
      rw [List.getElem?_eq_getElem (by omega), List.getElem?_eq_getElem h'] at one
      simpa using UInt16.toNat_inj.mp one
  | error e =>
    rw [found] at sim
    show result = code e
    rw [bad ⟨room, by rw [show decoded _ _ _ _ = code e from sim]; exact code_ne e⟩]
    exact sim

end Kasumi.FrozenBlock
