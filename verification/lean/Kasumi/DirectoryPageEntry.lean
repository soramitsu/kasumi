import Kasumi.DirectoryPageBytes

namespace Kasumi.DirectoryPage
open Source

/-! Keys. -/

/-- The key of the entry at `pos`. -/
def keyAt (s : Bytes) (pos : Nat) : Key :=
  ⟨slice s (pos + 5) (half s pos),
    if byte s (pos + 4) = 1 then some (slice s (pos + 5 + half s pos) (half s (pos + 2))) else none⟩

/-- A key as the binding passes it: a table, a row and whether there is one. -/
def keyOf (t r : Bytes) (kind : Nat) : Key := ⟨t, if kind = 1 then some r else none⟩

/-- What a zero `keyStatus` means. -/
structure KeyOk (s : Bytes) (used pos : Nat) : Prop where
  header : pos + 5 ≤ used
  inside : keyEnd s pos ≤ used
  table : 1 ≤ half s pos ∧ half s pos ≤ 1024
  row : half s (pos + 2) ≤ 4096
  kind : byte s (pos + 4) ≤ 1
  marker : byte s (pos + 4) = 0 → half s (pos + 2) = 0
  text : utf8 s (pos + 5) (pos + 5 + half s pos)

theorem keyStatus_zero {s : Bytes} {used pos : Nat} : keyStatus s used pos = 0 ↔ KeyOk s used pos := by
  constructor
  · intro h
    simp only [keyStatus] at h
    split at h; · omega
    split at h; · omega
    split at h; · omega
    split at h; · omega
    split at h; · omega
    split at h; · omega
    rename_i text
    exact ⟨by omega, by omega, by omega, by omega, by omega, by omega, Classical.not_not.mp text⟩
  · rintro ⟨h1, h2, h3, h4, h5, h6, h7⟩
    simp only [keyStatus]
    rw [if_neg (by omega), if_neg (by omega), if_neg (by omega), if_neg (by omega), if_neg (by omega),
      if_neg (by simpa using h7)]

/-- The three-part comparison is the order of `DirectoryKey`. -/
theorem keyRank_eq (s : Bytes) (x : Nat) (t : Bytes) (y yn : Nat) (r : Bytes) (z zn kind : Nat)
    (hx : keyEnd s x ≤ s.length) (kx : byte s (x + 4) ≤ 1)
    (hy : y + yn ≤ t.length) (hz : z + zn ≤ r.length) (kk : kind ≤ 1)
    (empty : byte s (x + 4) = 0 → half s (x + 2) = 0) (none' : kind = 0 → zn = 0) :
    keyRank s x t y yn r z zn kind =
      mark ((keyAt s x).compare ⟨slice t y yn, if kind = 1 then some (slice r z zn) else none⟩) := by
  simp only [keyEnd] at hx
  have whole : (keyAt s x).compare ⟨slice t y yn, if kind = 1 then some (slice r z zn) else none⟩ =
      (compareOfLessAndEq (slice s (x + 5) (half s x)) (slice t y yn)).then
        (compareRows (if byte s (x + 4) = 1 then
          some (slice s (x + 5 + half s x) (half s (x + 2))) else none)
          (if kind = 1 then some (slice r z zn) else none)) := rfl
  rw [whole]
  simp only [keyRank]
  rw [rank_eq s t (x + 5) (half s x) y yn (by omega) hy]
  generalize compareOfLessAndEq (slice s (x + 5) (half s x)) (slice t y yn) = o
  cases o with
  | lt => simp [mark, Ordering.then]
  | gt => simp [mark, Ordering.then]
  | eq =>
    simp only [mark, ne_eq, not_true_eq_false, if_false, Ordering.then]
    by_cases a : byte s (x + 4) = 1
    · by_cases b : kind = 1
      · simp only [a, b, if_true, Nat.lt_irrefl, if_false, compareRows, gt_iff_lt]
        rw [rank_eq s r _ _ z zn (by omega) hz]
        rfl
      · have : kind = 0 := by omega
        simp [a, this, compareRows]
    · have a : byte s (x + 4) = 0 := by omega
      by_cases b : kind = 1
      · simp [a, b, compareRows]
      · have b : kind = 0 := by omega
        simp [a, b, compareRows, empty a, none' b, rank, order]

theorem compare_eq {x y : Bytes} : compareOfLessAndEq x y = .eq ↔ x = y := by
  simp only [compareOfLessAndEq]
  constructor
  · intro h
    split at h
    · cases h
    · split at h
      · assumption
      · cases h
  · rintro rfl
    simp [List.lt_irrefl]

theorem compare_lt {x y : Bytes} : compareOfLessAndEq x y = .lt ↔ x < y := by
  simp only [compareOfLessAndEq]
  constructor
  · intro h
    split at h
    · assumption
    · split at h <;> cases h
  · intro h; rw [if_pos h]

theorem compareRows_eq {x y : Option Bytes} : compareRows x y = .eq ↔ x = y := by
  cases x <;> cases y <;> simp [compareRows, compare_eq]

theorem Key.compare_eq {x y : Key} : x.compare y = .eq ↔ x = y := by
  obtain ⟨t, r⟩ := x; obtain ⟨t', r'⟩ := y
  simp only [Key.compare, Source.Key.mk.injEq]
  rw [← DirectoryPage.compare_eq, ← compareRows_eq]
  cases compareOfLessAndEq t t' <;> simp [Ordering.then]

def rowBefore : Option Bytes → Option Bytes → Prop
  | none, some _ => True
  | some x, some y => x < y
  | _, none => False

theorem Key.compare_lt {x y : Key} :
    x.compare y = .lt ↔ x.table < y.table ∨ (x.table = y.table ∧ rowBefore x.row y.row) := by
  obtain ⟨t, r⟩ := x; obtain ⟨t', r'⟩ := y
  have rows : compareRows r r' = .lt ↔ rowBefore r r' := by
    cases r <;> cases r' <;> simp only [compareRows, rowBefore, DirectoryPage.compare_lt, reduceCtorEq]
  simp only [Key.compare, ← rows, ← DirectoryPage.compare_lt, ← DirectoryPage.compare_eq]
  cases compareOfLessAndEq t t' <;> simp [Ordering.then]

theorem Key.trans {x y z : Key} (h : x.compare y = .lt) (h' : y.compare z = .lt) : x.compare z = .lt := by
  rw [Key.compare_lt] at *
  rcases h with h | ⟨e, h⟩ <;> rcases h' with h' | ⟨e', h'⟩
  · exact .inl (List.lt_trans h h')
  · exact .inl (e' ▸ h)
  · exact .inl (e ▸ h')
  · refine .inr ⟨e.trans e', ?_⟩
    revert h h'
    cases x.row <;> cases y.row <;> cases z.row <;> simp [rowBefore]
    exact List.lt_trans

theorem Key.asymm {x y : Key} (h : x.compare y = .lt) : y.compare x = .gt := by
  cases back : y.compare x with
  | gt => rfl
  | lt =>
    have := Key.compare_eq.mpr (rfl : x = x)
    rw [Key.trans h back] at this; cases this
  | eq =>
    rw [Key.compare_eq] at back
    subst back
    have := Key.compare_eq.mpr (rfl : y = y)
    rw [h] at this; cases this

/-- `decode_key` accepts what `keyStatus` accepts and names the same failure. -/
theorem decodeKey_cases (s : Bytes) (used pos : Nat) (hu : used ≤ s.length) (hp : pos ≤ used) :
    (KeyOk s used pos ∧
      decodeKey (slice s pos (used - pos)) = .ok (keyAt s pos, 5 + half s pos + half s (pos + 2))) ∨
    ∃ e, decodeKey (slice s pos (used - pos)) = .error e ∧ keyStatus s used pos = code e ∧ code e ≠ 0 := by
  have size := slice_length s pos (used - pos) (by omega)
  simp only [decodeKey, size]
  by_cases h5 : pos + 5 > used
  · exact .inr ⟨.keyHeader, by rw [if_pos (by omega)], by simp only [keyStatus]; rw [if_pos h5]; rfl, by decide⟩
  rw [if_neg (by omega), slice_slice _ _ _ _ _ (by omega), slice_slice _ _ _ _ _ (by omega),
    slice_slice _ _ _ _ _ (by omega), number_half _ _ (by omega), number_half _ _ (by omega),
    number_byte _ _ (by omega), Nat.add_zero]
  by_cases fine : half s pos = 0 ∨ half s pos > 1024 ∨ half s (pos + 2) > 4096 ∨ byte s (pos + 4) > 1 ∨
      (byte s (pos + 4) = 0 ∧ half s (pos + 2) ≠ 0) ∨ 5 + half s pos + half s (pos + 2) > used - pos
  · refine .inr ⟨.key, by rw [if_pos fine], ?_, by decide⟩
    simp only [keyStatus, code, keyEnd]
    rw [if_neg h5]
    split; · rfl
    split; · rfl
    split; · rfl
    split; · rfl
    omega
  rw [if_neg fine, slice_slice _ _ _ _ _ (by omega), slice_slice _ _ _ _ _ (by omega)]
  have text := utf8_iff s (pos + 5) (pos + 5 + half s pos) (by omega)
  rw [show pos + 5 + half s pos - (pos + 5) = half s pos by omega] at text
  by_cases good : Utf8 (slice s (pos + 5) (half s pos))
  · refine .inl ⟨⟨by omega, by simp only [keyEnd]; omega, by omega, by omega, by omega, by omega,
      text.mpr good⟩, ?_⟩
    rw [if_pos good]
    simp only [keyAt, Nat.add_assoc]
  · refine .inr ⟨.text, by rw [if_neg good], ?_, by decide⟩
    simp only [keyStatus, code, keyEnd]
    rw [if_neg h5, if_neg (by omega), if_neg (by omega), if_neg (by omega), if_neg (by omega),
      if_pos (by rwa [text])]

/-! Entries. -/

/-- `page_entry` accepts what `keyStatus` and the size check accept. -/
theorem pageEntry_cases (s : Bytes) (used pos : Nat) (leaf : Bool) (hu : used ≤ s.length)
    (hs : 64 ≤ s.length) (hp : pos ≤ used) (kind : leaf = decide (byte s 44 = 0)) :
    (KeyOk s used pos ∧ next s leaf pos ≤ used ∧
      pageEntry s pos used =
        .ok (⟨keyAt s pos, slice s (keyEnd s pos) (width leaf)⟩, next s leaf pos)) ∨
    ∃ e, pageEntry s pos used = .error e ∧ code e ≠ 0 ∧
      ((keyStatus s used pos = code e) ∨ (keyStatus s used pos = 0 ∧ next s leaf pos > used ∧ e = .value)) := by
  simp only [pageEntry, bind]
  rw [if_neg (by omega), number_byte _ _ (by omega)]
  have wide : valueBytes (byte s 44) = width leaf := by
    subst kind; by_cases h : byte s 44 = 0 <;> simp [valueBytes, width, h]
  rw [wide]
  rcases decodeKey_cases s used pos hu hp with ⟨ok, eq⟩ | ⟨e, eq, status, nonzero⟩
  · rw [eq]
    have stop : pos + (5 + half s pos + half s (pos + 2)) = keyEnd s pos := by simp only [keyEnd]; omega
    simp only [Except.bind, stop]
    by_cases over : keyEnd s pos + width leaf > used
    · rw [if_pos over]
      exact .inr ⟨.value, rfl, by decide, .inr ⟨keyStatus_zero.mpr ok, over, rfl⟩⟩
    · rw [if_neg over]
      refine .inl ⟨ok, by simp only [next]; omega, ?_⟩
      rw [show keyEnd s pos + width leaf - keyEnd s pos = width leaf by omega]; rfl
  · rw [eq]
    exact .inr ⟨e, rfl, nonzero, .inl status⟩

theorem any_word (s : Bytes) (i : Nat) (fits : i + 32 ≤ s.length) :
    ((slice s i 32).drop 8).any (· ≠ 0) = true ↔
      (word s (i + 8) ≠ 0 ∨ word s (i + 16) ≠ 0 ∨ word s (i + 24) ≠ 0) := by
  have rest : (slice s i 32).drop 8 = slice s (i + 8) 24 := by
    simp [slice, List.drop_take, List.drop_drop]
  have zeros : (slice s (i + 8) 24).any (· ≠ 0) = false ↔
      word s (i + 8) = 0 ∧ word s (i + 16) = 0 ∧ word s (i + 24) = 0 := by
    rw [any_nonzero _ _ _ (by omega)]
    simp only [word_zero]
    constructor
    · intro h
      exact ⟨fun j hj => h j (by omega),
        fun j hj => by
          have := h (8 + j) (by omega); rwa [show i + 8 + (8 + j) = i + 16 + j by omega] at this,
        fun j hj => by
          have := h (16 + j) (by omega); rwa [show i + 8 + (16 + j) = i + 24 + j by omega] at this⟩
    · rintro ⟨a, b, c⟩ j hj
      by_cases h8 : j < 8
      · exact a j h8
      · by_cases h16 : j < 16
        · have := b (j - 8) (by omega); rwa [show i + 16 + (j - 8) = i + 8 + j by omega] at this
        · have := c (j - 16) (by omega); rwa [show i + 24 + (j - 16) = i + 8 + j by omega] at this
  rw [rest]
  cases h : (slice s (i + 8) 24).any (· ≠ 0) with
  | false => have := zeros.mp h; simp; omega
  | true => rw [h] at zeros; simp at zeros ⊢; omega

theorem decodeValue_cases (s : Bytes) (v kind generation : Nat) (key : Key) (fits : v + 32 ≤ s.length)
    (same : key.row = none ↔ kind = 0) :
    (valueStatus s v kind generation = 0 ∧ decodeValue key (slice s v 32) generation = .ok ()) ∨
    ∃ e, decodeValue key (slice s v 32) generation = .error e ∧ code e ≠ 0 ∧
      valueStatus s v kind generation = code e := by
  simp only [decodeValue, valueStatus]
  rw [slice_slice _ _ _ _ _ (by omega), slice_slice _ _ _ _ _ (by omega), slice_slice _ _ _ _ _ (by omega),
    slice_slice _ _ _ _ _ (by omega), number_word _ _ (by omega), number_word _ _ (by omega),
    number_word _ _ (by omega), number_quad _ _ (by omega)]
  simp only [Nat.add_zero]
  have zeros := any_word s v fits
  by_cases table : kind = 0
  · rw [if_pos (same.mpr table)]
    by_cases bad : word s (v + 8) ≠ 0 ∨ word s (v + 16) ≠ 0 ∨ word s (v + 24) ≠ 0
    · rw [if_pos (zeros.mpr bad), if_pos ⟨table, bad⟩]
      exact .inr ⟨.table, rfl, by decide, rfl⟩
    · rw [if_neg (mt zeros.mp bad), if_neg (fun h => bad h.2), if_neg (fun h => h.1 table)]
      by_cases version : word s v = 0 ∨ word s v > generation
      · rw [if_pos version, if_pos version]
        exact .inr ⟨.version, rfl, by decide, rfl⟩
      · rw [if_neg version, if_neg version]
        exact .inl ⟨rfl, rfl⟩
  · rw [if_neg (mt same.mp table), if_neg (fun h => table h.1)]
    by_cases bad : word s (v + 8) = 0 ∨ quad s (v + 24) > 41943040 ∨ word s (v + 16) < 116 ∨
        word s (v + 16) + quad s (v + 24) > 67108864
    · rw [if_pos ⟨table, bad⟩, if_pos (by omega)]
      exact .inr ⟨.location, rfl, by decide, rfl⟩
    · have fine : ¬(word s (v + 8) = 0 ∨ quad s (v + 24) > 41943040 ∨ word s (v + 16) < 116 ∨
          2 ^ 64 ≤ word s (v + 16) + quad s (v + 24) ∨ word s (v + 16) + quad s (v + 24) > 67108864) := by
        omega
      rw [if_neg (fun h => bad h.2), if_neg fine]
      by_cases version : word s v = 0 ∨ word s v > generation
      · rw [if_pos version, if_pos version]
        exact .inr ⟨.version, rfl, by decide, rfl⟩
      · rw [if_neg version, if_neg version]
        exact .inl ⟨rfl, rfl⟩

theorem decodeChild_cases (s : Bytes) (v total : Nat) (fits : v + 56 ≤ s.length) :
    (decodeChild (slice s v 56) = .ok (word s (v + 48)) ∧
      childStatus s v total = if total + word s (v + 48) < 2 ^ 64 then 0 else 14) ∨
    ∃ e, decodeChild (slice s v 56) = .error e ∧ code e ≠ 0 ∧ childStatus s v total = code e := by
  simp only [decodeChild, childStatus]
  rw [slice_slice _ _ _ _ _ (by omega), slice_slice _ _ _ _ _ (by omega), slice_slice _ _ _ _ _ (by omega),
    number_word _ _ (by omega), number_word _ _ (by omega), number_word _ _ (by omega)]
  simp only [Nat.add_zero]
  by_cases bad : word s v = 0 ∨ word s v = 18446744073709551615 ∨ word s (v + 8) = 18446744073709551615
  · rw [if_pos (by omega), if_pos bad]
    exact .inr ⟨.reference, rfl, by decide, rfl⟩
  rw [if_neg (by omega), if_neg bad]
  by_cases empty : word s (v + 48) = 0
  · rw [if_pos empty, if_pos empty]
    exact .inr ⟨.child, rfl, by decide, rfl⟩
  rw [if_neg empty, if_neg empty]
  refine .inl ⟨rfl, ?_⟩
  by_cases over : total + word s (v + 48) < 2 ^ 64
  · rw [if_pos over, if_neg (by omega)]
  · rw [if_neg over, if_pos (by omega)]

end Kasumi.DirectoryPage
