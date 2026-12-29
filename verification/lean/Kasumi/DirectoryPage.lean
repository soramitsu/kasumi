import Kasumi.DirectoryPageEntry

namespace Kasumi.DirectoryPage
open Source

/-! The entry loops. -/

/-- The key that the generated loop refers to by position. -/
def previous (s : Bytes) (prior : Nat) : Option Key := if prior = 0 then none else some (keyAt s prior)

theorem rises_iff {s : Bytes} {used x y : Nat} (hu : used ≤ s.length) (hx : KeyOk s used x)
    (hy : KeyOk s used y) : rises s x y ↔ (keyAt s x).compare (keyAt s y) = .lt := by
  have hx' := hx.inside; have hy' := hy.inside
  simp only [keyEnd] at hx' hy'
  have := keyRank_eq s x s (y + 5) (half s y) s (y + 5 + half s y) (half s (y + 2)) (byte s (y + 4))
    (by simp only [keyEnd]; omega) hx.kind (by omega) (by omega) hy.kind hx.marker hy.marker
  simp only [rises, this]
  show mark (Key.compare (keyAt s x) (keyAt s y)) = mark .lt ↔ _
  exact mark_inj

/-- The state after one accepted entry. -/
def step (index pos count : Nat) (info : Samples) : Samples :=
  { last := pos
    quarter := if index = count / 4 then pos else info.quarter
    half := if index = count / 2 then pos else info.half
    three := if index = 3 * count / 4 then pos else info.three }

/-- One round of both loops: either both accept the entry or they refuse it
alike. A leaf adds one per entry, so its count never overflows. -/
theorem loop_step (s : Bytes) (count used total generation left index pos prior entries : Nat)
    (info : Samples) (leaf : Bool) (hu : used ≤ s.length) (hs : 64 ≤ s.length) (hp : pos ≤ used)
    (start : 64 ≤ pos)     (kind : leaf = decide (byte s 44 = 0)) (before : prior ≠ 0 → KeyOk s used prior)
    (small : leaf = true → entries + 1 < 2 ^ 64) :
    (KeyOk s used pos ∧ bodyStatus s used leaf generation pos prior entries = 0 ∧
      next s leaf pos ≤ used ∧ entries + counted s leaf pos < 2 ^ 64 ∧
      loop s (byte s 44) count used total generation (left + 1) index pos (previous s prior) entries info =
        loop s (byte s 44) count used total generation left (index + 1) (next s leaf pos)
          (previous s pos) (entries + counted s leaf pos) (step index pos count info)) ∨
    ∃ e, loop s (byte s 44) count used total generation (left + 1) index pos (previous s prior) entries
        info = .error e ∧ code e ≠ 0 ∧
      (keyStatus s used pos = code e ∨
        (keyStatus s used pos = 0 ∧ bodyStatus s used leaf generation pos prior entries = code e)) := by
  simp only [loop, bind]
  rcases pageEntry_cases s used pos leaf hu hs hp kind with ⟨ok, fits, eq⟩ | ⟨e, eq, nonzero, status⟩
  case inr =>
    rw [eq]
    refine .inr ⟨e, rfl, nonzero, ?_⟩
    rcases status with status | ⟨zero, over, rfl⟩
    · exact .inl status
    · exact .inr ⟨zero, by simp only [bodyStatus]; rw [if_pos over]; rfl⟩
  rw [eq]
  simp only [Except.bind]
  have body : bodyStatus s used leaf generation pos prior entries =
      if prior ≠ 0 ∧ ¬rises s prior pos then 8
      else if leaf then valueStatus s (keyEnd s pos) (byte s (pos + 4)) generation
      else childStatus s (keyEnd s pos) entries := by
    simp only [bodyStatus]; rw [if_neg (by omega)]
  have zero := keyStatus_zero.mpr ok
  have rising : (previous s prior).any (fun previous => previous.compare (keyAt s pos) ≠ .lt) = true ↔
      prior ≠ 0 ∧ ¬rises s prior pos := by
    by_cases first : prior = 0
    · simp [previous, first]
    · simp [previous, first, rises_iff hu (before first) ok]
  by_cases order : prior ≠ 0 ∧ ¬rises s prior pos
  · rw [if_pos (rising.mpr order)]
    exact .inr ⟨.order, rfl, by decide, .inr ⟨zero, by rw [body, if_pos order]; rfl⟩⟩
  rw [if_neg (mt rising.mp order)]
  rw [if_neg order] at body
  have here : previous s pos = some (keyAt s pos) := by simp [previous]; omega
  have over : keyEnd s pos + width leaf ≤ s.length := by simp only [next] at fits; omega
  by_cases h : byte s 44 = 0
  · have isLeaf : leaf = true := by simp [kind, h]
    subst isLeaf
    simp only [if_true] at body
    simp only [h, if_true]
    have row : (keyAt s pos).row = none ↔ byte s (pos + 4) = 0 := by
      have := ok.kind
      simp only [keyAt]
      by_cases one : byte s (pos + 4) = 1 <;> simp [one]
      omega
    rcases decodeValue_cases s (keyEnd s pos) (byte s (pos + 4)) generation (keyAt s pos)
        (by simpa [width] using over) row with ⟨good, eq⟩ | ⟨e, eq, nonzero, bad⟩
    · simp only [width, if_true, eq, Except.map]
      rw [if_pos (small rfl)]
      exact .inl ⟨ok, body.trans good, fits, by simpa [counted] using small rfl, by simp only [here, counted, if_true]; rfl⟩
    · simp only [width, if_true, eq, Except.map]
      exact .inr ⟨e, rfl, nonzero, .inr ⟨zero, body.trans bad⟩⟩
  · have isBranch : leaf = false := by simp [kind, h]
    subst isBranch
    simp only [Bool.false_eq_true, if_false] at body
    simp only [h, if_false]
    rcases decodeChild_cases s (keyEnd s pos) entries (by simpa [width] using over) with
      ⟨eq, status⟩ | ⟨e, eq, nonzero, bad⟩
    · simp only [width, Bool.false_eq_true, if_false, eq]
      by_cases sum : entries + word s (keyEnd s pos + 48) < 2 ^ 64
      · rw [if_pos sum]
        rw [if_pos sum] at status
        exact .inl ⟨ok, body.trans status, fits, by simpa [counted] using sum,
          by simp only [here, counted, Bool.false_eq_true, if_false]; rfl⟩
      · rw [if_neg sum]
        rw [if_neg sum] at status
        exact .inr ⟨.overflow, rfl, by decide, .inr ⟨zero, body.trans status⟩⟩
    · simp only [width, Bool.false_eq_true, if_false, eq]
      exact .inr ⟨e, rfl, nonzero, .inr ⟨zero, body.trans bad⟩⟩

/-- A result by its number. Zero stands for an accepted page. -/
def status {α : Type} : Read α → Nat
  | .ok _ => 0
  | .error e => code e

theorem next_after (s : Bytes) (leaf : Bool) (pos : Nat) : pos + 37 ≤ next s leaf pos := by
  simp only [next, keyEnd, width]; split <;> omega

theorem loop_eq (s : Bytes) (count used total generation : Nat) (leaf : Bool) (hu : used ≤ s.length)
    (hs : 64 ≤ s.length) (kind : leaf = decide (byte s 44 = 0)) (left index pos prior entries : Nat)
    (info : Samples) (hp : pos ≤ used) (start : 64 ≤ pos) (before : prior ≠ 0 → KeyOk s used prior)
    (small : leaf = true → entries + left < 2 ^ 64) :
    status (loop s (byte s 44) count used total generation left index pos (previous s prior) entries info) =
      walk s used leaf generation total pos left prior entries := by
  induction left generalizing index pos prior entries info with
  | zero =>
    simp only [loop, walk]
    split <;> rfl
  | succ left ih =>
    simp only [walk]
    rcases loop_step s count used total generation left index pos prior entries info leaf hu hs hp start
        kind before (fun h => by have := small h; omega) with
      ⟨ok, body, fits, _, eq⟩ | ⟨e, eq, nonzero, status⟩
    · rw [if_neg (by simpa using keyStatus_zero.mpr ok), if_neg (by simpa using body), eq]
      have := next_after s leaf pos
      exact ih _ _ _ _ _ fits (by omega) (fun _ => ok) (fun h => by
        have := small h; subst h; simp only [counted, if_true]; omega)
    · rw [eq]
      rcases status with status | ⟨zero, status⟩
      · rw [if_pos (by omega), status]; rfl
      · rw [if_neg (by omega), if_pos (by omega), status]; rfl

/-- What the loop leaves behind in an accepted page. -/
theorem loop_samples (s : Bytes) (count used total generation : Nat) (leaf : Bool) (hu : used ≤ s.length)
    (hs : 64 ≤ s.length) (kind : leaf = decide (byte s 44 = 0)) (left index prior entries : Nat)
    (info found : Samples) (whole : index + left = count) (hp : entryAt s leaf index ≤ used)
    (start : 64 ≤ entryAt s leaf index) (before : prior ≠ 0 → KeyOk s used prior)
    (small : leaf = true → entries + left < 2 ^ 64)
    (ok : loop s (byte s 44) count used total generation left index (entryAt s leaf index)
      (previous s prior) entries info = .ok found) :
    found.last = (if left = 0 then info.last else entryAt s leaf (count - 1)) ∧
      found.quarter = (if index ≤ count / 4 ∧ left ≠ 0 then entryAt s leaf (count / 4) else info.quarter) ∧
      found.half = (if index ≤ count / 2 ∧ left ≠ 0 then entryAt s leaf (count / 2) else info.half) ∧
      found.three = (if index ≤ 3 * count / 4 ∧ left ≠ 0 then entryAt s leaf (3 * count / 4)
        else info.three) := by
  induction left generalizing index prior entries info with
  | zero =>
    simp only [loop] at ok
    split at ok
    · cases ok
    · cases ok; simp
  | succ left ih =>
    rcases loop_step s count used total generation left index _ prior entries info leaf hu hs hp start
        kind before (fun h => by have := small h; omega) with
      ⟨good, body, fits, _, eq⟩ | ⟨e, eq, _⟩
    case inr => rw [eq] at ok; cases ok
    rw [eq] at ok
    have := next_after s leaf (entryAt s leaf index)
    have := ih (index + 1) _ _ _ (by omega) fits (by simp only [entryAt]; omega) (fun _ => good) (fun h => by
        have := small h; subst h; simp only [counted, if_true]; omega) ok
    obtain ⟨last, quarter, half, three⟩ := this
    rw [last, quarter, half, three]
    simp only [step]
    refine ⟨?_, ?_, ?_, ?_⟩
    · by_cases zero : left = 0
      · rw [if_pos zero, if_neg (by omega)]; congr 1; omega
      · rw [if_neg zero, if_neg (by omega)]
    all_goals
      split
      · rw [if_pos (by omega)]
      · split
        · rename_i same; rw [if_pos (by omega), same]
        · rw [if_neg (by omega)]

/-! The header. -/

theorem quad_bytes {s : Bytes} {i a b c d : Nat} (h : quad s i = a + 256 * b + 65536 * c + 16777216 * d)
    (ha : a < 256) (hb : b < 256) (hc : c < 256) :
    byte s i = a ∧ byte s (i + 1) = b ∧ byte s (i + 2) = c ∧ byte s (i + 3) = d := by
  have := byte_lt s i; have := byte_lt s (i + 1); have := byte_lt s (i + 2); have := byte_lt s (i + 3)
  simp only [quad, half, Nat.add_assoc, Nat.reduceAdd] at *
  omega

theorem magic_iff (s : Bytes) (hs : 16 ≤ s.length) :
    slice s 0 16 = magic ↔ word s 0 = 5417066523289403723 ∧ word s 8 = 3616443484875605078 := by
  have all := slice_eq s magic 0 0 16 (by omega) (by decide)
  rw [show slice magic 0 16 = magic by decide] at all
  rw [all]
  constructor
  · intro h
    have at' (i : Nat) (hi : i < 16) : byte s i = byte magic i := by simpa using h i hi
    simp only [word, quad, half, Nat.reduceAdd, Nat.zero_add]
    rw [at' 0 (by omega), at' 1 (by omega), at' 2 (by omega), at' 3 (by omega), at' 4 (by omega),
      at' 5 (by omega), at' 6 (by omega), at' 7 (by omega), at' 8 (by omega), at' 9 (by omega),
      at' 10 (by omega), at' 11 (by omega), at' 12 (by omega), at' 13 (by omega), at' 14 (by omega),
      at' 15 (by omega)]
    decide
  · rintro ⟨low, high⟩ i hi
    have q0 := quad_lt s 0; have q4 := quad_lt s 4; have q8 := quad_lt s 8; have q12 := quad_lt s 12
    simp only [word, Nat.zero_add, Nat.reduceAdd] at low high
    have b0 := quad_bytes (s := s) (i := 0) (a := 75) (b := 65) (c := 83) (d := 85) (by omega)
      (by omega) (by omega) (by omega)
    have b4 := quad_bytes (s := s) (i := 4) (a := 77) (b := 73) (c := 45) (d := 75) (by omega)
      (by omega) (by omega) (by omega)
    have b8 := quad_bytes (s := s) (i := 8) (a := 86) (b := 68) (c := 73) (d := 82) (by omega)
      (by omega) (by omega) (by omega)
    have b12 := quad_bytes (s := s) (i := 12) (a := 48) (b := 48) (c := 48) (d := 50) (by omega)
      (by omega) (by omega) (by omega)
    simp only [Nat.zero_add, Nat.reduceAdd] at b0 b4 b8 b12 ⊢
    have : i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 ∨ i = 5 ∨ i = 6 ∨ i = 7 ∨ i = 8 ∨ i = 9 ∨ i = 10 ∨
        i = 11 ∨ i = 12 ∨ i = 13 ∨ i = 14 ∨ i = 15 := by omega
    rcases this with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl |
      rfl | rfl <;> simp only [b0, b4, b8, b12] <;> decide

theorem same_iff (s group : Bytes) (hs : 36 ≤ s.length) (size : group.length = 16) :
    same s 20 group 0 16 ↔ slice s 20 16 = group := by
  have all := slice_eq s group 20 0 16 (by omega) (by omega)
  rw [show slice group 0 16 = group by simp [slice, List.take_of_length_le, size]] at all
  rw [all, same, order_same]

theorem headed_iff (s group : Bytes) (hs : 64 ≤ s.length) (size : group.length = 16) :
    headed s group ↔ ¬(slice s 0 16 ≠ magic ∨ number (slice s 16 4) ≠ 2 ∨ slice s 20 16 ≠ group ∨
      number (slice s 45 1) ≠ 0 ∨ (slice s 60 4).any (· ≠ 0)) := by
  have zeros := any_nonzero s 60 4 (by omega)
  rw [← quad_zero] at zeros
  rw [number_quad _ _ (by omega), number_byte _ _ (by omega)]
  simp only [not_or, Decidable.not_not, Bool.not_eq_true, zeros, magic_iff s (by omega),
    ← same_iff s group (by omega) size, headed]
  constructor
  · rintro ⟨a, b, c, d, e, f⟩; exact ⟨⟨a, b⟩, c, d, e, f⟩
  · rintro ⟨⟨a, b⟩, c, d, e, f⟩; exact ⟨a, b, c, d, e, f⟩

theorem clear_iff (s : Bytes) (used : Nat) (fits : used ≤ s.length) :
    clear s used ↔ (s.drop used).any (· ≠ 0) = false := by
  have rest : s.drop used = slice s used (s.length - used) := by
    simp [slice, List.take_of_length_le]
  rw [rest, any_nonzero _ _ _ (by omega)]
  constructor
  · intro h i hi; exact h _ (by omega) (by omega)
  · intro h j low high
    have := h (j - used) (by omega)
    rwa [show used + (j - used) = j by omega] at this

/-- The samples as the word that the store keeps with a validated page. -/
def pack (info : Samples) : Nat :=
  info.last + 65536 * info.quarter + 4294967296 * info.half + 281474976710656 * info.three

/-- The number that the binding reads: the packed samples or a status. -/
def result : Read Samples → Nat
  | .ok info => pack info
  | .error e => code e

/-- What the header checks establish for the entry loops. -/
structure Header (s group : Bytes) (ceiling : Nat) : Prop where
  size : s.length = 16384
  headed : headed s group
  bounded : bounded s ceiling

/-- After the header both validators run their entry loops. -/
theorem rust_eq (s group : Bytes) (ceiling : Nat) (size : s.length = 16384) (sixteen : group.length = 16) :
    (¬headed s group ∧ rust s group ceiling = .error .header) ∨
    (headed s group ∧ ¬bounded s ceiling ∧ rust s group ceiling = .error .bounds) ∨
    (Header s group ceiling ∧ rust s group ceiling =
      loop s (byte s 44) (half s 46) (quad s 48) (word s 52) (word s 36) (half s 46) 0 64 none 0
        ⟨0, 0, 0, 0⟩) := by
  have head := headed_iff s group (by omega) sixteen
  simp only [rust]
  by_cases h : headed s group
  case neg => rw [if_pos (Decidable.not_not.mp (mt head.mpr h))]; exact .inl ⟨h, rfl⟩
  rw [if_neg (head.mp h), number_word _ _ (by omega), number_byte _ _ (by omega), number_half _ _ (by omega),
    number_quad _ _ (by omega), number_word _ _ (by omega)]
  have bounds : bounded s ceiling ↔ ¬(word s 36 = 0 ∨ word s 36 > ceiling ∨ byte s 44 ≥ 48 ∨ half s 46 = 0 ∨
      quad s 48 < 64 ∨ quad s 48 > 16384 ∨ (s.drop (quad s 48)).any (· ≠ 0)) := by
    simp only [bounded, not_or, Bool.not_eq_true, size]
    constructor
    · rintro ⟨a, b, c, d, e, f, g⟩
      exact ⟨by omega, by omega, by omega, d, by omega, by omega, (clear_iff s _ (by omega)).mp g⟩
    · rintro ⟨a, b, c, d, e, f, g⟩
      exact ⟨by omega, by omega, by omega, d, by omega, by omega, (clear_iff s _ (by omega)).mpr g⟩
  by_cases b : bounded s ceiling
  case neg =>
    rw [if_pos (Decidable.not_not.mp (mt bounds.mpr b))]; exact .inr (.inl ⟨h, b, rfl⟩)
  rw [if_neg (bounds.mp b)]
  exact .inr (.inr ⟨⟨size, h, b⟩, rfl⟩)

theorem entries_eq {s group : Bytes} {ceiling : Nat} (header : Header s group ceiling)
    (info : Samples) :
    status (loop s (byte s 44) (half s 46) (quad s 48) (word s 52) (word s 36) (half s 46) 0 64 none 0 info) =
      entriesStatus s := by
  obtain ⟨size, -, -, -, -, -, low, high, -⟩ := header
  have := half_lt s 46
  exact loop_eq s _ _ _ _ (byte s 44 = 0) high (by omega) rfl _ 0 64 0 0 info low (by omega)
    (by omega) (by omega)

/-- For every page and group the two validators accept the same pages with the
same samples, and otherwise name the same first failure. -/
theorem validators_agree (s group : Bytes) (ceiling : Nat) (size : s.length = 16384)
    (sixteen : group.length = 16) :
    result (rust s group ceiling) = validate s group ceiling := by
  simp only [validate]
  rcases rust_eq s group ceiling size sixteen with ⟨h, eq⟩ | ⟨h, b, eq⟩ | ⟨header, eq⟩
  · have page : pageStatus s group ceiling = 2 := by simp only [pageStatus]; rw [if_pos h]
    rw [page, eq]; rfl
  · have page : pageStatus s group ceiling = 3 := by
      simp only [pageStatus]; rw [if_neg (Classical.not_not.mpr h), if_pos b]
    rw [page, eq]; rfl
  · have agree := entries_eq header ⟨0, 0, 0, 0⟩
    have page : pageStatus s group ceiling = entriesStatus s := by
      simp only [pageStatus]
      rw [if_neg (Classical.not_not.mpr header.headed), if_neg (Classical.not_not.mpr header.bounded)]
    rw [page, eq]
    have := half_lt s 46
    obtain ⟨-, -, -, -, -, some, low, high, -⟩ := header
    cases ran : loop s (byte s 44) (half s 46) (quad s 48) (word s 52) (word s 36) (half s 46) 0 64 none 0
        ⟨0, 0, 0, 0⟩ with
    | error e =>
      rw [ran] at agree
      have : code e ≠ 0 := by cases e <;> decide
      rw [if_pos (by rw [← agree]; exact this), ← agree]; rfl
    | ok info =>
      rw [ran] at agree
      rw [if_neg (by rw [← agree]; simp [status])]
      have := loop_samples s (half s 46) _ _ _ (byte s 44 = 0) high (by omega) rfl _ 0 0 0 _ info
        (Nat.zero_add _) low (by simp [entryAt]) (by omega) (by omega) ran
      obtain ⟨last, quarter, half, three⟩ := this
      simp only [result, pack, samples]
      rw [last, quarter, half, three, if_neg some, if_pos ⟨by omega, some⟩, if_pos ⟨by omega, some⟩,
        if_pos ⟨by omega, some⟩]

end Kasumi.DirectoryPage
