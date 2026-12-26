import Kasumi.FrozenBlockSearch

namespace Kasumi.FrozenBlock
open Source

/-! What the generated functions do for the blocks of a sorted run. -/

theorem Block.fits_list {s first last : Bytes} {o : List UInt16} (block : Block s first last o) :
    o.length ≤ 5461 := by have := block.small; have := block.count; omega

theorem sampled_all {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {skip : Nat} {key : Bytes} (skips : Skips s o skip key) (groups : Nat) (h : 8 * groups ≤ o.length)
    (n : Nat) : ∀ g, groups - g ≤ n → sampled s o skip g groups := by
  induction n with
  | zero => intro g left; rw [sampled, if_pos (by omega)]; trivial
  | succ n ih =>
    intro g left
    rw [sampled]
    split
    · trivial
    · rw [if_neg]
      · exact ih (g + 1) (by omega)
      · rintro (bad | bad)
        · exact bad (block.fits _ (by omega))
        · have := (skips.rows (8 * g + 7) (by omega)).1; omega

/-- The key of the first row is a key that the directory routes to the block. -/
theorem Block.routed {s first last : Bytes} {o : List UInt16} (block : Block s first last o) :
    ¬last < first := by
  have some := block.some
  rw [← block.first, ← block.last]
  exact block.ordered (by omega) (by omega)

/-- The generated heads are those of Rust. -/
theorem heads_exact (s first last : Bytes) (o : List UInt16) (out : List UInt32) (result : Nat)
    (block : Block s first last o) (contract : Heads s o out result) (room : out.length = o.length / 8) :
    (result, out) = rustHeads s o := by
  obtain ⟨_, good, items⟩ := contract
  have small := block.small
  have most := block.fits_list
  have some := block.some
  have skips := skips_outer block (key := first) (List.lt_irrefl _) block.routed
  have ok : headable s o out.length := by
    refine ⟨by omega, some, by omega, room, block.fits 0 some, block.fits _ (by omega), ?_⟩
    rw [outer_eq block]
    exact sampled_all block skips _ (by omega) _ _ (Nat.le_refl _)
  rw [rustHeads_eq block]
  refine Prod.ext ((good ok).1.trans (outer_eq block)) (List.ext_getElem (by simp [room]) fun g h h' => ?_)
  replace h : g < out.length := h
  have one := items ok g h
  have fit := block.fits (8 * g + 7) (by omega)
  have more := (skips.rows (8 * g + 7) (by omega)).1
  rw [outer_eq block, headOf, headAt_eq] at one
  rw [show item o (8 * g + 7) + 6 + half s (item o (8 * g + 7)) - (item o (8 * g + 7) + 6 +
    alike first last) = half s (item o (8 * g + 7)) - alike first last by omega, ← slice_skip] at one
  simp only [entry, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h, Option.getD_some] at one
  simpa [keyAt] using UInt32.toNat_inj.mp one

/-- The states of a decoded block. Its heads appear after repeated reads. -/
def Known (s : Bytes) (o : List UInt16) (shared : Nat) (heads : List UInt32) : Prop :=
  (shared, heads) = (0, []) ∨ (shared, heads) = rustHeads s o

/-- What a scan of all rows answers. -/
def scan (s : Bytes) (o : List UInt16) (key : Bytes) : Option UInt16 := o.find? (rustKey s · == key)

theorem scan_target {s first last : Bytes} {o : List UInt16} (block : Block s first last o) (key : Bytes) :
    ∃ target, Target s o key target ∧ scan s o key = target.map fun i => o.getD i 0 := by
  cases found : scan s o key with
  | none =>
    refine ⟨none, fun i h same => ?_, rfl⟩
    have := List.find?_eq_none.mp found (o.getD i 0) (by simp [List.getD_eq_getElem?_getD, h])
    exact this (by rw [rustKey_of block h]; exact beq_iff_eq.mpr same)
  | some p =>
    obtain ⟨i, h, rfl⟩ := List.getElem_of_mem (List.mem_of_find?_eq_some found)
    have same : o.getD i 0 = o[i] := by simp [List.getD_eq_getElem?_getD, h]
    refine ⟨some i, ⟨h, ?_⟩, by rw [Option.map_some, same]⟩
    have := List.find?_some (p := (rustKey s · == key)) found
    rw [← rustKey_of block h, same]
    exact beq_iff_eq.mp this

/-- For a key that the directory routes to the block, the generated search, the
Rust search and a scan of all rows give the same answer. -/
theorem find_exact (s first last key : Bytes) (o : List UInt16) (heads : List UInt32) (shared result : Nat)
    (block : Block s first last o) (known : Known s o shared heads) (low : ¬key < first)
    (high : ¬last < key) (length : key.length ≤ 65535) (contract : Find s o heads shared key result)
    (found : Option UInt16) :
    result = (scan s o key).elim 65536 UInt16.toNat ∧
      (RustFind s o heads shared key found ↔ found = scan s o key) := by
  obtain ⟨_, good⟩ := contract
  have small := block.small
  have most := block.fits_list
  obtain ⟨target, answer, same⟩ := scan_target block key
  have main : ∀ (skips : Skips s o shared key) (known : heads = [] ∨ heads = headsOf s o shared),
      result = (scan s o key).elim 65536 UInt16.toNat ∧
        (RustFind s o heads shared key found ↔ found = scan s o key) := by
    intro skips known
    have groups : heads.length ≤ 8191 := by
      rcases known with rfl | rfl
      · simp
      · rw [headsOf_length]; omega
    rw [good ⟨by omega, by omega, groups, length, skips.key⟩, seek_spec block skips heads known answer, same]
    refine ⟨by cases target <;> rfl, rustFind_iff block skips heads known answer found⟩
  rcases known with known | known
  · obtain ⟨rfl, rfl⟩ := Prod.mk.injEq .. ▸ known
    exact main ⟨fun i _ => ⟨by omega, by simp⟩, by omega⟩ (.inl rfl)
  · rw [rustHeads_eq block] at known
    obtain ⟨rfl, rfl⟩ := Prod.mk.injEq .. ▸ known
    exact main (skips_outer block low high) (.inr rfl)

/-- The rows that the generated index accepts have strictly rising keys between
the two named ones. A longer block has one row. -/
theorem index_ordered (s first last : Bytes) (offsets : List UInt16) (result : Nat)
    (contract : Index s first last offsets result)
    (room : indexable s.length first.length last.length offsets.length) (accepted : 8 ≤ result) :
    if s.length ≤ 32768 then Block s first last (offsets.take (result - 8))
    else offsets.take (result - 8) = [0] ∧ keyAt s 0 = first ∧ keyAt s 0 = last := by
  have exact := index_exact s first last offsets result contract room
  cases ok : rustIndex s first last s none [] with
  | error e =>
    rw [ok] at exact
    have : code e < 8 := by cases e <;> decide
    have : result = code e := exact
    omega
  | ok places =>
    rw [ok] at exact
    obtain ⟨eq, _, taken⟩ := exact
    rw [show result - 8 = places.length by omega, taken]
    split
    · rename_i small
      exact index_block s first last places small ok
    · rename_i long
      have step := rustIndex_next s first last 0 0 0 [] (by omega) (by omega)
      rw [show prior s 0 0 0 = none from rfl, List.drop_zero, ok] at step
      split at step
      · obtain ⟨_, bad, _⟩ := step; cases bad
      rename_i good
      split at step
      · cases step
      rename_i order
      split at step
      · cases step
      rename_i second
      obtain ⟨_, a, b, c, d⟩ := (rowStatus_cases s 0).resolve_right (by omega)
      have whole : 0 + rowLen s 0 = s.length := by omega
      simp only [rowLen] at d
      rw [whole, List.drop_length, rustIndex, if_pos rfl] at step
      split at step
      · cases step
      rename_i last'
      have last' := Classical.not_not.mp last'
      rw [prior, if_neg (by omega), Option.some.injEq] at last'
      have := (continues_iff s first 0 0 0 (by omega) (by omega)).mp (Classical.not_not.mp order)
      simp only [Except.ok.injEq] at step
      refine ⟨by rw [step]; rfl, by simpa [prior] using this, last'⟩

/-- So do the rows that the generated decoder accepts, and the generated index
accepts them with the same offsets. -/
theorem decode_ordered (input first last rows : Bytes) (offsets : List UInt16) (result : Nat)
    (contract : Decode input first last rows offsets result)
    (room : decodable input.length first.length last.length rows.length offsets.length)
    (small : rows.length ≤ 32768) (accepted : 8 ≤ result) :
    Block rows first last (offsets.take (result - 8)) ∧
      rustIndex rows first last rows none [] = .ok (offsets.take (result - 8)) := by
  have exact := decode_exact input first last rows offsets result contract room
  cases ok : rustDecode first last rows.length input [] [] 0 0 with
  | error e =>
    rw [ok] at exact
    have : code e < 8 := by cases e <;> decide
    have : result = code e := exact
    omega
  | ok all =>
    obtain ⟨all, places⟩ := all
    rw [ok] at exact
    obtain ⟨eq, _, same, taken⟩ := exact
    rw [show result - 8 = places.length by omega, taken]
    have index := (decode_indexed input first last all rows.length places small ok).2
    rw [← same] at index
    exact ⟨index_block rows first last places small index, index⟩

/-- The generated decoder inverts the generated encoder on every block that the
generated index accepts. -/
theorem round_trip (s first last out rows : Bytes) (offsets places : List UInt16) (one two three : Nat)
    (small : s.length ≤ 32768) (index : Index s first last offsets one)
    (indexable : indexable s.length first.length last.length offsets.length) (accepted : 8 ≤ one)
    (encode : Encode s out two) (encodable : encodable s.length out.length)
    (decode : Decode (out.take (two - 8)) first last rows places three)
    (decodable : decodable (out.take (two - 8)).length first.length last.length rows.length places.length)
    (length : rows.length = s.length) :
    8 ≤ two ∧ three = one ∧ rows = s ∧ places.take (three - 8) = offsets.take (one - 8) := by
  have a := index_exact s first last offsets one index indexable
  have b := encode_exact s out two encode encodable
  have c := decode_exact _ first last rows places three decode decodable
  cases ok : rustIndex s first last s none [] with
  | error e =>
    rw [ok] at a
    have : code e < 8 := by cases e <;> decide
    have : one = code e := a
    omega
  | ok all =>
    rw [ok] at a
    obtain ⟨a1, _, a2⟩ := a
    obtain ⟨coded, encoded, restored⟩ := decode_encode s first last all small ok
    rw [encoded] at b
    obtain ⟨b1, _, b2⟩ := b
    rw [show two - 8 = coded.length by omega, b2, length, restored] at c
    obtain ⟨c1, _, c2, c3⟩ := c
    refine ⟨by omega, by omega, c2, ?_⟩
    rw [show three - 8 = all.length by omega, show one - 8 = all.length by omega, c3, a2]

end Kasumi.FrozenBlock
