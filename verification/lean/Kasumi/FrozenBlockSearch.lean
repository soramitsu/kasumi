import Kasumi.FrozenBlockRound

namespace Kasumi.FrozenBlock
open Source

/-! The generated search finds the row that the Rust search finds. -/

/-- Lists between two that share a prefix share it too. -/
theorem squeeze (n : Nat) (a b x : Bytes) (ha : n ≤ a.length) (hb : n ≤ b.length)
    (same : a.take n = b.take n) (low : ¬x < a) (high : ¬b < x) : n ≤ x.length ∧ x.take n = a.take n := by
  induction n generalizing a b x with
  | zero => simp
  | succ n ih =>
    match a, b, x with
    | [], _, _ => simp at ha
    | _, [], _ => simp at hb
    | c :: a, d :: b, [] => exact absurd (List.nil_lt_cons c a) low
    | c :: a, d :: b, y :: x =>
      simp only [List.take_succ_cons, List.cons.injEq] at same
      obtain ⟨rfl, same⟩ := same
      simp only [List.cons_lt_cons_iff, not_or, not_and] at low high
      have : y = c := UInt8.le_antisymm (UInt8.not_lt.mp high.1) (UInt8.not_lt.mp low.1)
      subst this
      have := ih a b x (by simpa using ha) (by simpa using hb) same (low.2 rfl) (high.2 rfl)
      simpa using this

/-! Heads sort like the keys. -/

/-- The first `n` bytes as a big-endian number, zero behind the end. -/
def top : Nat → Bytes → Nat
  | 0, _ => 0
  | n + 1, bs => 256 ^ n * byte bs 0 + top n bs.tail

theorem top_lt (n : Nat) (bs : Bytes) : top n bs < 256 ^ n := by
  induction n generalizing bs with
  | zero => simp [top]
  | succ n ih =>
    have := ih bs.tail
    have := byte_lt bs 0
    have : 256 ^ n * byte bs 0 ≤ 256 ^ n * 255 := Nat.mul_le_mul_left _ (by omega)
    simp only [top, Nat.pow_succ]
    omega

theorem top_nil (n : Nat) : top n [] = 0 := by
  induction n with
  | zero => rfl
  | succ n ih => simp [top, ih, byte]

theorem top_mono (n : Nat) (a b : Bytes) (h : a < b) : top n a ≤ top n b := by
  induction n generalizing a b with
  | zero => simp [top]
  | succ n ih =>
    match a, b with
    | [], _ => rw [top_nil]; omega
    | _ :: _, [] => simp at h
    | x :: a, y :: b =>
      simp only [top, byte_cons_zero, List.tail_cons]
      rcases List.cons_lt_cons_iff.mp h with less | ⟨rfl, rest⟩
      · have := top_lt n a
        have : 256 ^ n * (x.toNat + 1) ≤ 256 ^ n * y.toNat :=
          Nat.mul_le_mul_left _ (UInt8.lt_iff_toNat_lt.mp less)
        rw [Nat.mul_add] at this
        omega
      · have := ih a b rest; omega

theorem keyHead_top (bs : Bytes) : (keyHead bs).toNat = top 4 bs := by
  have small : ∀ x : UInt8, x.toNat < 256 := UInt8.toNat_lt
  match bs with
  | [] => rfl
  | [a] => have := small a; simp [keyHead, top, byte]; omega
  | [a, b] => have := small a; have := small b; simp [keyHead, top, byte]; omega
  | [a, b, c] =>
    have := small a; have := small b; have := small c; simp [keyHead, top, byte]; omega
  | a :: b :: c :: d :: _ =>
    have := small a; have := small b; have := small c; have := small d
    simp [keyHead, top, byte]; omega

theorem headAt_top (s : Bytes) (pos stop : Nat) : headAt s pos stop = top 4 (slice s pos (stop - pos)) := by
  have zero := peek_slice s pos stop 0
  rw [Nat.add_zero] at zero
  simp only [headAt, zero, peek_slice, top]
  have tail : ∀ (bs : Bytes) (i : Nat), byte bs.tail i = byte bs (i + 1) := by
    intro bs i; cases bs <;> simp [byte]
  simp only [tail, Nat.zero_add, Nat.reduceAdd]
  omega

theorem headAt_eq (s : Bytes) (pos stop : Nat) :
    headAt s pos stop = (keyHead (slice s pos (stop - pos))).toNat := by rw [headAt_top, keyHead_top]

/-! Halving. -/

theorem cut_spec (h : List UInt32) (head a b : Nat) (le : a ≤ b)
    (sorted : ∀ i j, a ≤ i → i ≤ j → j < b → entry h i ≤ entry h j) :
    a ≤ cut h head a b ∧ cut h head a b ≤ b ∧ (∀ i, a ≤ i → i < cut h head a b → entry h i < head) ∧
      ∀ i, cut h head a b ≤ i → i < b → head ≤ entry h i := by
  fun_induction cut h head a b with
  | case1 a b stop => exact ⟨by omega, by omega, fun i _ _ => by omega, fun i _ _ => by omega⟩
  | case2 a b more low ih =>
    obtain ⟨one, two, three, four⟩ := ih (by omega) fun i j h1 h2 h3 => sorted i j (by omega) h2 h3
    refine ⟨by omega, two, fun i h1 h2 => ?_, four⟩
    by_cases h : i < a + (b - a) / 2 + 1
    · have := sorted i (a + (b - a) / 2) h1 (by omega) (by omega); omega
    · exact three i (by omega) h2
  | case3 a b more high ih =>
    obtain ⟨one, two, three, four⟩ := ih (by omega) fun i j h1 h2 h3 => sorted i j h1 h2 (by omega)
    refine ⟨one, by omega, three, fun i h1 h2 => ?_⟩
    by_cases h : i < b - (b - a - (b - a) / 2)
    · exact four i h1 h
    · have := sorted (a + (b - a) / 2) i (by omega) (by omega) h2; omega

theorem run_spec (h : List UInt32) (head a groups : Nat) (le : a ≤ groups)
    (sorted : ∀ i j, a ≤ i → i ≤ j → j < groups → entry h i ≤ entry h j)
    (from' : ∀ i, a ≤ i → i < groups → head ≤ entry h i) :
    a ≤ run h head a groups ∧ run h head a groups ≤ groups ∧
      (∀ i, a ≤ i → i < run h head a groups → entry h i = head) ∧
      ∀ i, run h head a groups ≤ i → i < groups → head < entry h i := by
  simp only [run]
  split
  · rename_i stop
    refine ⟨by omega, le, fun i _ _ => by omega, fun i h1 h2 => ?_⟩
    have := sorted a i (by omega) h1 h2; have := from' a (by omega) (by omega); omega
  split
  · rename_i more stop
    refine ⟨by omega, by omega, fun i h1 h2 => ?_, fun i h1 h2 => ?_⟩
    · rw [show i = a by omega]; omega
    · have := sorted (a + 1) i (by omega) h1 h2; have := from' (a + 1) (by omega) (by omega); omega
  · rename_i one two
    obtain ⟨h1, h2, h3, h4⟩ := cut_spec h (head + 1) (a + 2) groups (by omega)
      fun i j h1 h2 h3 => sorted i j (by omega) h2 h3
    refine ⟨by omega, h2, fun i h5 h6 => ?_, fun i h5 h6 => by have := h4 i h5 h6; omega⟩
    by_cases e : i = a
    · subst e; omega
    by_cases e' : i = a + 1
    · subst e'; omega
    · have := h3 i (by omega) h6; have := from' i h5 (by omega); omega

theorem partition_unique {p : Nat → Prop} {n k l : Nat} (hk : Partition p n k) (hl : Partition p n l) :
    k = l := by
  rcases Nat.lt_trichotomy k l with h | h | h
  · exact absurd (hl.2.1 k h) (hk.2.2 k (Nat.le_refl _) (by have := hl.1; omega))
  · exact h
  · exact absurd (hk.2.1 l h) (hl.2.2 l (Nat.le_refl _) (by have := hk.1; omega))

/-! The rows of a block share the leading bytes that the search skips. -/

/-- Every key of the block, and the key that the search looks for, have the same
first `skip` bytes. -/
structure Skips (s : Bytes) (o : List UInt16) (skip : Nat) (key : Bytes) : Prop where
  rows : ∀ i, i < o.length → skip ≤ half s (item o i) ∧ (keyAt s (item o i)).take skip = key.take skip
  key : skip ≤ key.length

theorem Block.length {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {i : Nat} (h : i < o.length) : (keyAt s (item o i)).length = half s (item o i) :=
  slice_length _ _ _ (block.fits i h).2

theorem Block.ordered {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {i j : Nat} (h : i ≤ j) (h' : j < o.length) :
    ¬keyAt s (item o j) < keyAt s (item o i) := by
  by_cases e : i = j
  · subst e; exact List.lt_irrefl _
  · exact List.lt_asymm (block.rising (by omega) h')

theorem Block.unique {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {i j : Nat} (hi : i < o.length) (hj : j < o.length)
    (same : keyAt s (item o i) = keyAt s (item o j)) : i = j := by
  rcases Nat.lt_trichotomy i j with h | h | h
  · exact absurd (same ▸ block.rising h hj) (List.lt_irrefl _)
  · exact h
  · exact absurd (same ▸ block.rising h hi) (List.lt_irrefl _)

theorem outer_eq {s first last : Bytes} {o : List UInt16} (block : Block s first last o) :
    outer s o = alike first last := by
  have some := block.some
  rw [outer, common_eq _ _ _ _ _ _ (block.fits 0 some).2 (block.fits _ (by omega)).2, ← block.first,
    ← block.last]
  rfl

theorem rustKey_of {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {i : Nat} (h : i < o.length) : rustKey s (o.getD i 0) = keyAt s (item o i) :=
  rustKey_eq s o i (by have := (block.fits i h).1; omega)

theorem rustHeads_eq {s first last : Bytes} {o : List UInt16} (block : Block s first last o) :
    rustHeads s o = (alike first last, (List.range (o.length / 8)).map fun g =>
    keyHead ((keyAt s (item o (8 * g + 7))).drop (alike first last))) := by
  have some := block.some
  simp only [rustHeads]
  rw [rustKey_of block some, rustKey_of block (by omega), block.first, block.last]
  congr 1
  apply List.map_congr_left
  intro g h
  rw [rustKey_of block (by have := List.mem_range.mp h; omega)]

theorem skips_outer {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {key : Bytes} (low : ¬key < first) (high : ¬last < key) :
    Skips s o (alike first last) key := by
  have some := block.some
  have most := alike_le first last
  have same := alike_prefix first last
  have mine := squeeze _ first last key most.1 most.2 same low high
  refine ⟨fun i h => ?_, mine.1⟩
  have := squeeze _ first last (keyAt s (item o i)) most.1 most.2 same
    (by rw [← block.first]; exact block.ordered (by omega) h)
    (by rw [← block.last]; exact block.ordered (by omega) (by omega))
  rw [block.length h] at this
  exact ⟨this.1, by rw [this.2, mine.2]⟩

theorem slice_rest (xs : Bytes) (a : Nat) : slice xs a (xs.length - a) = xs.drop a := by
  rw [slice, List.take_of_length_le (by simp)]

/-- The comparison of the generated search. -/
theorem sought_eq {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {skip : Nat} {key : Bytes} (skips : Skips s o skip key) {i : Nat} (h : i < o.length) :
    sought s (item o i) key skip = mark (compareOfLessAndEq (keyAt s (item o i)) key) := by
  have fit := (block.fits i h).2
  have row := skips.rows i h
  have mine := skips.key
  rw [sought, rank_eq _ _ _ _ _ _ (by omega) (by omega)]
  have one : slice s (item o i + 6 + skip) (half s (item o i) - skip) = (keyAt s (item o i)).drop skip := by
    rw [keyAt, slice_skip]
  rw [one, slice_rest]
  simp only [compareOfLessAndEq, lt_skip _ _ _ row.2, eq_skip _ _ _ row.2]

/-- What a search for `key` must answer: the number of its row, or nothing. -/
def Target (s : Bytes) (o : List UInt16) (key : Bytes) : Option Nat → Prop
  | some i => i < o.length ∧ keyAt s (item o i) = key
  | none => ∀ i, i < o.length → keyAt s (item o i) ≠ key

theorem probe_spec {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {skip : Nat} {key : Bytes} (skips : Skips s o skip key) (low high : Nat)
    (inside : high ≤ o.length) :
    (∀ i, low ≤ i → i < high → keyAt s (item o i) = key → probe s o key skip low high = item o i) ∧
      ((∀ i, low ≤ i → i < high → keyAt s (item o i) ≠ key) → probe s o key skip low high = 65536) := by
  fun_induction probe s o key skip low high with
  | case1 low high stop => exact ⟨fun i _ _ => by omega, fun _ => rfl⟩
  | case2 low high more bad =>
    have m : low + (high - low) / 2 < o.length := by omega
    have := (skips.rows _ m).1
    have := block.fits _ m
    rcases bad with bad | bad
    · exact absurd this bad
    · omega
  | case3 low high more good here =>
    have m : low + (high - low) / 2 < o.length := by omega
    have eq := mark_eq.mp ((sought_eq block skips m).symm.trans here)
    refine ⟨fun i h1 h2 same => ?_, fun none => absurd eq (none _ (by omega) (by omega))⟩
    rw [block.unique (show i < o.length by omega) m (same.trans eq.symm)]
  | case4 low high more good other before ih =>
    have m : low + (high - low) / 2 < o.length := by omega
    have less := mark_less.mp ((sought_eq block skips m).symm.trans before)
    obtain ⟨found, none⟩ := ih inside
    refine ⟨fun i h1 h2 same => found i ?_ h2 same, fun h => none fun i h1 h2 => h i (by omega) h2⟩
    apply Classical.byContradiction
    intro early
    have := block.ordered (show i ≤ low + (high - low) / 2 by omega) m
    rw [same] at this
    exact this less
  | case5 low high more good other after ih =>
    have m : low + (high - low) / 2 < o.length := by omega
    have big : key < keyAt s (item o (low + (high - low) / 2)) := by
      have eq := sought_eq block skips m
      have := mark_lt (compareOfLessAndEq (keyAt s (item o (low + (high - low) / 2))) key)
      exact mark_gt.mp (by omega)
    obtain ⟨found, none⟩ := ih (by omega)
    refine ⟨fun i h1 h2 same => found i h1 ?_ same, fun h => none fun i h1 h2 => h i h1 (by omega)⟩
    apply Classical.byContradiction
    intro late
    have := block.ordered (show low + (high - low) / 2 ≤ i by omega) (show i < o.length by omega)
    rw [same] at this
    exact this big

/-! The groups that the heads leave. -/

/-- The heads of the last keys of the complete groups. -/
def headsOf (s : Bytes) (o : List UInt16) (skip : Nat) : List UInt32 :=
  (List.range (o.length / 8)).map fun g => keyHead ((keyAt s (item o (8 * g + 7))).drop skip)

theorem headsOf_get {s : Bytes} {o : List UInt16} {skip : Nat} {g : Nat} (h : g < o.length / 8) :
    (headsOf s o skip).getD g 0 = keyHead ((keyAt s (item o (8 * g + 7))).drop skip) := by
  simp [headsOf, List.getD_eq_getElem?_getD, h]

theorem headsOf_length {s : Bytes} {o : List UInt16} {skip : Nat} :
    (headsOf s o skip).length = o.length / 8 := by simp [headsOf]

theorem head_mono {skip : Nat} {key : Bytes} {a b : Bytes} (ha : a.take skip = key.take skip)
    (hb : b.take skip = key.take skip) (h : ¬b < a) : (keyHead (a.drop skip)).toNat ≤ (keyHead (b.drop skip)).toNat := by
  rw [keyHead_top, keyHead_top]
  by_cases e : a = b
  · subst e; omega
  · exact top_mono 4 _ _ ((lt_skip a b skip (ha.trans hb.symm)).mpr
      (Std.lt_of_le_of_ne (List.not_lt.mp h) e))

theorem headsOf_sorted {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {skip : Nat} {key : Bytes} (skips : Skips s o skip key) :
    ∀ i j, 0 ≤ i → i ≤ j → j < o.length / 8 →
    entry (headsOf s o skip) i ≤ entry (headsOf s o skip) j := by
  intro i j _ h h'
  simp only [entry]
  rw [headsOf_get (by omega), headsOf_get h']
  exact head_mono (skips.rows _ (by omega)).2 (skips.rows _ (by omega)).2
    (block.ordered (by omega) (by omega))

/-- The groups before `a` end before the key, and group `b` ends after it. -/
theorem window {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {skip : Nat} {key : Bytes} (skips : Skips s o skip key)
    {a b : Nat} (hb : b ≤ o.length / 8)
    (before : ∀ g, g < a → entry (headsOf s o skip) g < (keyHead (key.drop skip)).toNat)
    (after : ∀ g, b ≤ g → g < o.length / 8 → (keyHead (key.drop skip)).toNat < entry (headsOf s o skip) g)
    {i : Nat} (h : i < o.length) (same : keyAt s (item o i) = key) (ha : a ≤ o.length / 8) :
    8 * a ≤ i ∧ i < min (8 * (b + 1)) o.length := by
  constructor
  · apply Classical.byContradiction
    intro early
    have := before (i / 8) (by omega)
    simp only [entry] at this
    rw [headsOf_get (by omega)] at this
    have big := head_mono (a := key) (b := keyAt s (item o (8 * (i / 8) + 7))) rfl
      (skips.rows _ (by omega)).2 (by rw [← same]; exact block.ordered (by omega) (by omega))
    omega
  · apply Classical.byContradiction
    intro late
    have := after b (by omega) (by omega)
    simp only [entry] at this
    rw [headsOf_get (by omega)] at this
    have small := head_mono (a := keyAt s (item o (8 * b + 7))) (b := key)
      (skips.rows _ (by omega)).2 rfl (by rw [← same]; exact block.ordered (by omega) h)
    omega

/-- The generated search, with heads or without them. -/
theorem seek_spec {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {skip : Nat} {key : Bytes} (skips : Skips s o skip key)
    (heads : List UInt32) (known : heads = [] ∨ heads = headsOf s o skip)
    {target : Option Nat} (answer : Target s o key target) :
    seek s o heads key skip = target.elim 65536 (item o) := by
  have close : ∀ low high, high ≤ o.length →
      (∀ i, i < o.length → keyAt s (item o i) = key → low ≤ i ∧ i < high) →
      probe s o key skip low high = target.elim 65536 (item o) := by
    intro low high inside covers
    obtain ⟨found, none⟩ := probe_spec block skips low high inside
    cases target with
    | none => exact none fun i _ h => answer i (by omega)
    | some i => exact found i (covers i answer.1 answer.2).1 (covers i answer.1 answer.2).2 answer.2
  rw [seek]
  by_cases empty : heads.length = 0
  · rw [if_pos empty]
    exact close 0 _ (Nat.le_refl _) fun i h _ => ⟨by omega, h⟩
  rw [if_neg empty]
  have heads := known.resolve_left fun e => empty (by rw [e]; rfl)
  subst heads
  have sorted := headsOf_sorted block skips
  have head : headAt key skip key.length = (keyHead (key.drop skip)).toNat := by
    rw [headAt_eq, slice_rest]
  rw [headsOf_length, head]
  obtain ⟨_, a2, a3, a4⟩ := cut_spec (headsOf s o skip) (keyHead (key.drop skip)).toNat 0 (o.length / 8)
    (by omega) sorted
  generalize cut (headsOf s o skip) (keyHead (key.drop skip)).toNat 0 (o.length / 8) = a at *
  obtain ⟨b1, b2, _, b4⟩ := run_spec (headsOf s o skip) (keyHead (key.drop skip)).toNat a (o.length / 8) a2
    (fun i j _ h h' => sorted i j (by omega) h h') a4
  rw [narrow, if_neg (by omega), headsOf_length]
  generalize run (headsOf s o skip) (keyHead (key.drop skip)).toNat a (o.length / 8) = b at *
  exact close _ _ (by omega) fun i h same =>
    window block skips b2 (fun g h => a3 g (by omega) h) b4 h same a2

/-- The Rust search gives the same answer. -/
theorem rustFind_iff {s first last : Bytes} {o : List UInt16} (block : Block s first last o)
    {skip : Nat} {key : Bytes} (skips : Skips s o skip key)
    (heads : List UInt32) (known : heads = [] ∨ heads = headsOf s o skip)
    {target : Option Nat} (answer : Target s o key target) (found : Option UInt16) :
    RustFind s o heads skip key found ↔ found = target.map fun i => o.getD i 0 := by
  -- The comparison of whole keys decides as that of their ends.
  have compare : ∀ i, i < o.length → (compareOfLessAndEq ((rustKey s (o.getD i 0)).drop skip)
      (key.drop skip) = .eq ↔ keyAt s (item o i) = key) := by
    intro i h
    rw [rustKey_of block h, ← eq_skip _ _ _ (skips.rows i h).2, ← mark_eq, show (1 : Nat) = mark .eq from rfl,
      mark_inj]
  -- Every search that covers the row of the key ends there.
  have close : ∀ low high index, high ≤ o.length →
      (∀ i, i < o.length → keyAt s (item o i) = key → low ≤ i ∧ i < high) →
      (Search (fun i => compareOfLessAndEq ((rustKey s (o.getD i 0)).drop skip) (key.drop skip)) low high
        index ↔ index = target) := by
    intro low high index inside covers
    constructor
    · intro done
      cases index with
      | none =>
        cases target with
        | none => rfl
        | some i =>
          have range := covers i answer.1 answer.2
          exact absurd ((compare i answer.1).mpr answer.2) (done i range.1 range.2)
      | some k =>
        have here := (compare k (by have := done.2.1; omega)).mp done.2.2
        cases target with
        | none => exact absurd here (answer k (by have := done.2.1; omega))
        | some i => rw [block.unique (by have := done.2.1; omega) answer.1 (here.trans answer.2.symm)]
    · rintro rfl
      cases index with
      | none => exact fun i _ h e => answer i (by omega) ((compare i (by omega)).mp e)
      | some i =>
        have range := covers i answer.1 answer.2
        exact ⟨range.1, range.2, (compare i answer.1).mpr answer.2⟩
  by_cases empty : heads = []
  · subst empty
    simp only [RustFind, if_true]
    constructor
    · rintro ⟨_, _, index, ⟨rfl, rfl⟩, done, rfl⟩
      rw [(close 0 _ index (Nat.le_refl _) fun i h _ => ⟨by omega, h⟩).mp done]
    · rintro rfl
      exact ⟨_, _, target, ⟨rfl, rfl⟩, (close 0 _ target (Nat.le_refl _) fun i h _ => ⟨by omega, h⟩).mpr rfl,
        rfl⟩
  have heads := known.resolve_left empty
  subst heads
  have sorted := headsOf_sorted block skips
  obtain ⟨_, a2, a3, a4⟩ := cut_spec (headsOf s o skip) (keyHead (key.drop skip)).toNat 0 (o.length / 8)
    (by omega) sorted
  generalize cut (headsOf s o skip) (keyHead (key.drop skip)).toNat 0 (o.length / 8) = a at *
  obtain ⟨b1, b2, b3, b4⟩ := run_spec (headsOf s o skip) (keyHead (key.drop skip)).toNat a (o.length / 8) a2
    (fun i j _ h h' => sorted i j (by omega) h h') a4
  generalize run (headsOf s o skip) (keyHead (key.drop skip)).toNat a (o.length / 8) = b at *
  have covers := fun i h same => window block skips b2 (fun g h => a3 g (by omega) h) b4 (i := i) h same a2
  -- `partition_point` finds the same two borders.
  have one : Partition (fun g => (headsOf s o skip).getD g 0 < keyHead (key.drop skip))
      (headsOf s o skip).length a := by
    rw [headsOf_length]
    refine ⟨a2, fun i h => UInt32.lt_iff_toNat_lt.mpr (a3 i (by omega) h), fun i h h' less => ?_⟩
    have := a4 i h h'; have := UInt32.lt_iff_toNat_lt.mp less; simp only [entry] at *; omega
  have two : Partition (fun g => (headsOf s o skip).getD (a + g) 0 = keyHead (key.drop skip))
      ((headsOf s o skip).length - a) (b - a) := by
    rw [headsOf_length]
    refine ⟨by omega, fun i h => UInt32.toNat_inj.mp (b3 (a + i) (by omega) (by omega)), fun i h h' same => ?_⟩
    have := b4 (a + i) (by omega) (by omega)
    simp only [entry, same] at this; omega
  have next : (headsOf s o skip)[a]? = some (keyHead (key.drop skip)) ↔ a < b := by
    constructor
    · intro h
      apply Classical.byContradiction
      intro stop
      have small : a < o.length / 8 := by
        have := (List.getElem?_eq_some_iff.mp h).1; rwa [headsOf_length] at this
      have := b4 a (by omega) small
      simp only [entry, List.getD_eq_getElem?_getD, h, Option.getD_some] at this; omega
    · intro h
      have := UInt32.toNat_inj.mp (b3 a (by omega) h)
      rw [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem (by rw [headsOf_length]; omega)] at this
      rw [List.getElem?_eq_getElem (by rw [headsOf_length]; omega)]
      exact congrArg some this
  simp only [RustFind, if_neg empty]
  constructor
  · rintro ⟨_, _, index, ⟨a', b', first', second', rfl, rfl⟩, done, rfl⟩
    have := partition_unique first' one
    subst this
    have : b' = b := by
      split at second'
      · obtain ⟨d, hd, rfl⟩ := second'
        rw [partition_unique hd two]; omega
      · rename_i h; have := mt next.mpr h; omega
    subst this
    rw [show (b' + 1) * 8 = 8 * (b' + 1) by omega, show a' * 8 = 8 * a' by omega] at done
    rw [(close _ _ index (by omega) covers).mp done]
  · rintro rfl
    refine ⟨_, _, target, ⟨a, b, one, ?_, rfl, rfl⟩, ?_, rfl⟩
    · split
      · exact ⟨b - a, two, by omega⟩
      · rename_i h; have := mt next.mpr h; omega
    · rw [show (b + 1) * 8 = 8 * (b + 1) by omega, show a * 8 = 8 * a by omega]
      exact (close _ _ target (by omega) covers).mpr rfl

end Kasumi.FrozenBlock
