import Kasumi.DirectoryPageRank

namespace Kasumi.DirectoryPage
open Source

/-! The bounds that a parent gives. -/

theorem encoded_eq {s k : Bytes} {used pos : Nat} (hu : used ≤ s.length) (hs : KeyOk s used pos)
    (hk : KeyOk k k.length 0) (exact' : whole k) : equals s pos k ↔ keyAt s pos = keyAt k 0 := by
  have sIn := hs.inside; have kIn := hk.inside
  have size := exact'.2
  have sKind := hs.kind; have kKind := hk.kind
  have sMark := hs.marker; have kMark := hk.marker
  simp only [keyEnd, Nat.zero_add] at sIn kIn size sKind kKind sMark kMark
  simp only [equals, same, order_same, Nat.zero_add]
  constructor
  · rintro ⟨_, all⟩
    have b (i : Nat) (h : i < k.length) := all i h
    have h0 := b 0 (by omega); have h1 := b 1 (by omega); have h2 := b 2 (by omega)
    have h3 := b 3 (by omega); have h4 := b 4 (by omega)
    have table : half s pos = half k 0 := by
      simp only [half, Nat.zero_add]; simp only [Nat.add_zero] at h0; omega
    have row : half s (pos + 2) = half k 2 := by
      simp only [half, Nat.add_assoc, Nat.reduceAdd]; omega
    have first : slice s (pos + 5) (half s pos) = slice k 5 (half k 0) := by
      rw [table, slice_eq _ _ _ _ _ (by omega) (by omega)]
      intro i h
      have := b (5 + i) (by omega)
      rwa [← Nat.add_assoc] at this
    have second : slice s (pos + 5 + half s pos) (half s (pos + 2)) = slice k (5 + half k 0) (half k 2) := by
      rw [table, row, slice_eq _ _ _ _ _ (by omega) (by omega)]
      intro i h
      have := b (5 + half k 0 + i) (by omega)
      rwa [show pos + (5 + half k 0 + i) = pos + 5 + half k 0 + i by omega] at this
    simp only [keyAt, Nat.zero_add, first, second, h4]
  · intro same
    simp only [keyAt, Nat.zero_add, Source.Key.mk.injEq] at same
    obtain ⟨first, second⟩ := same
    have table : half s pos = half k 0 := by
      have := congrArg List.length first
      rwa [slice_length _ _ _ (by omega), slice_length _ _ _ (by omega)] at this
    have kind : byte s (pos + 4) = byte k 4 := by
      by_cases a : byte s (pos + 4) = 1 <;> by_cases b : byte k 4 = 1 <;> simp [a, b] at second ⊢ <;> omega
    have row : half s (pos + 2) = half k 2 ∧
        slice s (pos + 5 + half s pos) (half s (pos + 2)) = slice k (5 + half k 0) (half k 2) := by
      by_cases one : byte k 4 = 1
      · rw [if_pos (kind.trans one), if_pos one] at second
        have second := Option.some.inj second
        have := congrArg List.length second
        rw [slice_length _ _ _ (by omega), slice_length _ _ _ (by omega)] at this
        exact ⟨this, second⟩
      · have a := sMark (by omega); have b := kMark (by omega)
        exact ⟨by omega, by rw [a, b, slice_zero, slice_zero]⟩
    obtain ⟨row, second⟩ := row
    refine ⟨by omega, fun i h => ?_⟩
    have low := byte_lt s pos; have low' := byte_lt k 0
    have mid := byte_lt s (pos + 2); have mid' := byte_lt k 2
    by_cases head : i < 5
    · have : i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 := by omega
      simp only [half, Nat.add_assoc, Nat.reduceAdd, Nat.zero_add] at table row
      rcases this with rfl | rfl | rfl | rfl | rfl
      · simp only [Nat.add_zero]; omega
      · omega
      · omega
      · omega
      · exact kind
    · rw [table] at first second
      rw [row] at second
      rw [slice_eq _ _ _ _ _ (by omega) (by omega)] at first second
      by_cases name : i < 5 + half k 0
      · have := first (i - 5) (by omega)
        rwa [show pos + 5 + (i - 5) = pos + i by omega, show 5 + (i - 5) = i by omega] at this
      · have := second (i - 5 - half k 0) (by omega)
        rwa [show pos + 5 + half k 0 + (i - 5 - half k 0) = pos + i by omega,
          show 5 + half k 0 + (i - 5 - half k 0) = i by omega] at this

/-- An empty bound, or the complete encoding of one key. A branch page gives its
children the encoded keys of its own entries. -/
def Bound (k : Bytes) : Prop := k = [] ∨ (KeyOk k k.length 0 ∧ whole k)

theorem decode_bound {k : Bytes} (ok : KeyOk k k.length 0) (exact' : whole k) :
    decodeKey k = .ok (keyAt k 0, k.length) := by
  have same : slice k 0 (k.length - 0) = k := by simp [slice]
  have size := exact'.2
  simp only [keyEnd, Nat.zero_add] at size
  rcases decodeKey_cases k k.length 0 (Nat.le_refl _) (by omega) with ⟨_, eq⟩ | ⟨e, _, status, nonzero⟩
  · rw [same] at eq
    rw [eq]; simp only [Nat.zero_add]; congr 2
  · have := keyStatus_zero.mpr ok; omega

theorem slice_half (s : Bytes) (a n i : Nat) (fits : i + 2 ≤ n) :
    half (slice s a n) i = half s (a + i) := by
  simp only [half]
  rw [byte_slice _ _ _ _ (by omega), byte_slice _ _ _ _ (by omega), Nat.add_assoc]

/-- The key bytes of an accepted entry, which `Bounds::child_at` copies for the
child, are a bound with that key. -/
theorem entry_bound {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) {i : Nat} (h : i < count s) :
    Bound (slice s (start s i) (keyEnd s (start s i) - start s i)) ∧
      keyAt (slice s (start s i) (keyEnd s (start s i) - start s i)) 0 = keyNo s i := by
  have ok := page.key i h
  have top := page.size
  show Bound _ ∧ _ = keyAt s (start s i)
  generalize start s i = pos at *
  have inside := ok.inside
  have size : keyEnd s pos - pos = 5 + half s pos + half s (pos + 2) := by simp only [keyEnd]; omega
  simp only [keyEnd] at inside
  rw [size]
  have length := slice_length s pos (5 + half s pos + half s (pos + 2)) (by omega)
  have table := slice_half s pos (5 + half s pos + half s (pos + 2)) 0 (by omega)
  have row := slice_half s pos (5 + half s pos + half s (pos + 2)) 2 (by omega)
  have kind := byte_slice s pos (5 + half s pos + half s (pos + 2)) 4 (by omega)
  generalize whole' : slice s pos (5 + half s pos + half s (pos + 2)) = k at *
  simp only [Nat.add_zero] at table
  have name : slice k 5 (half k 0) = slice s (pos + 5) (half s pos) := by
    rw [table, ← whole', slice_slice _ _ _ _ _ (by omega)]
  have rest : slice k (5 + half k 0) (half k 2) = slice s (pos + 5 + half s pos) (half s (pos + 2)) := by
    rw [table, row, ← whole', slice_slice _ _ _ _ _ (by omega), Nat.add_assoc]
  refine ⟨.inr ⟨⟨by omega, ?_, by rw [table]; exact ok.table, by rw [Nat.zero_add, row]; exact ok.row,
    by rw [Nat.zero_add, kind]; exact ok.kind,
    by rw [Nat.zero_add, Nat.zero_add, kind, row]; exact ok.marker, ?_⟩, by omega, ?_⟩, ?_⟩
  · simp only [keyEnd, Nat.zero_add]; omega
  · rw [utf8_iff _ _ _ (by omega)]
    have := (utf8_iff s (pos + 5) (pos + 5 + half s pos) (by omega)).mp ok.text
    rw [show pos + 5 + half s pos - (pos + 5) = half s pos by omega] at this
    rwa [show 0 + 5 + half k 0 - (0 + 5) = half k 0 by omega, Nat.zero_add, name]
  · simp only [keyEnd, Nat.zero_add]; omega
  · simp only [keyAt, Nat.zero_add, name, rest, kind]

def packRange : Range → Nat
  | .inside => 0
  | .minimum => 16
  | .exceeds => 17

/-- On an accepted page both range checks compare the first key with `lower` and
the last one with `upper`, in this order. -/
theorem ranges_agree {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (lower upper : Bytes)
    (low : Bound lower) (high : Bound upper) :
    ∃ range, rustRange s (used s) (info s) lower upper = .ok range ∧
      within s (samples s (isLeaf s) (count s)) lower upper = packRange range ∧
      (range = .minimum ↔ lower ≠ [] ∧ keyNo s 0 ≠ keyAt lower 0) ∧
      (range = .inside ↔ (lower ≠ [] → keyNo s 0 = keyAt lower 0) ∧
        (upper ≠ [] → (keyNo s (count s - 1)).compare (keyAt upper 0) = .lt)) := by
  have some := page.some
  have size := page.size
  have first := page.key 0 some
  have last := page.key (count s - 1) (by omega)
  have fit := page.fit (i := count s - 1) (by omega)
  have length (k : Bytes) : k.length ≠ 0 ↔ k ≠ [] := by cases k <;> simp
  have readFirst := read_entry page some
  have readLast := read_entry page (i := count s - 1) (by omega)
  have lastKey (ok : KeyOk upper upper.length 0) (exact' : whole upper) :
      below s (start s (count s - 1)) upper ↔
        (keyNo s (count s - 1)).compare (keyAt upper 0) = .lt := by
    have inside := ok.inside
    have kind := ok.kind; have marker := ok.marker
    simp only [keyEnd, Nat.zero_add] at inside kind marker
    have := last.inside
    have eq := keyRank_eq s (start s (count s - 1)) upper 5 (half upper 0) upper (5 + half upper 0)
      (half upper 2) (byte upper 4) (by omega) last.kind (by omega) (by omega) kind last.marker marker
    simp only [below, eq]
    show mark _ = mark .lt ↔ _
    rw [mark_inj]
    simp only [keyAt, Nat.zero_add]
  simp only [within, (sample_eq page).1]
  change ∃ range, _ ∧ rangeStatus s _ lower upper (used s) (isLeaf s) = _ ∧ _
  simp only [rangeStatus, length]
  -- The first key.
  by_cases minimum : lower ≠ [] ∧ keyNo s 0 ≠ keyAt lower 0
  · obtain ⟨given', differ⟩ := minimum
    obtain ⟨ok, exact'⟩ := low.resolve_left given'
    refine ⟨.minimum, ?_, ?_, by simp [given', differ], by simp [given', differ]⟩
    · have : pageEntry s 64 (used s) = _ := readFirst
      simp only [rustRange, firstIs, bind, if_neg given', this, Except.bind, decode_bound ok exact', differ,
        decide_false, Bool.false_eq_true, if_false]
    · rw [if_neg (by simp [exact']), if_pos ⟨given', mt (encoded_eq (by omega) first ok exact').mp differ⟩]
      rfl
  have equal (given' : lower ≠ []) : keyNo s 0 = keyAt lower 0 :=
    Decidable.byContradiction fun differ => minimum ⟨given', differ⟩
  have rustFirst : firstIs s (used s) lower = .ok true := by
    simp only [firstIs]
    by_cases given' : lower = []
    · rw [if_pos given']
    · obtain ⟨ok, exact'⟩ := low.resolve_left given'
      have : pageEntry s 64 (used s) = _ := readFirst
      rw [if_neg given', this]
      simp only [bind, Except.bind, decode_bound ok exact', equal given', decide_true]
  have firstStatus (rest : Nat) : (if lower ≠ [] ∧ ¬whole lower then 1
      else if lower ≠ [] ∧ ¬equals s 64 lower then 16 else rest) = rest := by
    by_cases given' : lower = []
    · simp [given']
    · obtain ⟨ok, exact'⟩ := low.resolve_left given'
      have : equals s 64 lower := (encoded_eq (by omega) first ok exact').mpr (equal given')
      simp [exact', this]
  rw [firstStatus]
  simp only [rustRange, bind, rustFirst, Except.bind, if_true]
  by_cases given' : upper = []
  · refine ⟨.inside, ?_, ?_, ?_, ?_⟩
    · simp [lastBelow, given']
    · simp [given', packRange]
    · simp only [reduceCtorEq, false_iff]; exact minimum
    · simp only [true_iff]; exact ⟨equal, fun h => absurd given' h⟩
  obtain ⟨ok, exact'⟩ := high.resolve_left given'
  have rustLast : lastBelow s (used s) (info s).last upper =
      .ok (decide ((keyNo s (count s - 1)).compare (keyAt upper 0) = .lt)) := by
    simp only [lastBelow, info]
    rw [if_neg given', readLast]
    simp only [bind, Except.bind, decode_bound ok exact']
  rw [rustLast]
  have valid : ¬(upper ≠ [] ∧ (¬whole upper ∨ ¬fits s (used s) (isLeaf s) (start s (count s - 1)))) := by
    simp [exact', fit]
  rw [if_neg valid]
  have edge := lastKey ok exact'
  by_cases inside : (keyNo s (count s - 1)).compare (keyAt upper 0) = .lt
  · rw [if_neg (fun h => h.2 (edge.mpr inside))]
    refine ⟨.inside, by simp [inside], rfl, ?_, ?_⟩
    · simp only [reduceCtorEq, false_iff]; exact minimum
    · simp only [true_iff]; exact ⟨equal, fun _ => inside⟩
  · rw [if_pos ⟨given', mt edge.mp inside⟩]
    refine ⟨.exceeds, by simp [inside], rfl, ?_, ?_⟩
    · simp only [reduceCtorEq, false_iff]; exact minimum
    · simp only [reduceCtorEq, false_iff]; exact fun h => inside (h.2 given')

end Kasumi.DirectoryPage
