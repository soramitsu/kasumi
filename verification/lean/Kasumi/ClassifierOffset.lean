import Kasumi.ClassifierOffsetSource

namespace Kasumi.ClassifierOffset
open Source ClassifierWords

theorem reserve_eq (w : UInt64) :
    (checkedReserve w).map UInt64.toNat =
      (if w.toNat < 8 then none else some (reserve w.toNat)) := by
  by_cases h : w.toNat < 8
  · simp [checkedReserve, UInt64.lt_iff_toNat_lt, h]
  · have le : (8 : UInt64) ≤ w := by simp [UInt64.le_iff_toNat_le]; omega
    simp [checkedReserve, UInt64.not_lt.mpr le, UInt64.toNat_sub_of_le _ _ le, reserve, h]

theorem enough_iff (n need : Nat) : enough n need = 1 ↔ need ≤ n := by simp [enough]

def Agree (xs ys : Bytes) (n : Nat) : Prop :=
  n ≤ xs.length ∧ n ≤ ys.length ∧ xs.take n = ys.take n

theorem common_iff (xs ys : Bytes) (n : Nat) : n ≤ common xs ys ↔ Agree xs ys n := by
  induction n generalizing xs ys with
  | zero => simp [Agree]
  | succ n ih =>
    cases xs with
    | nil => simp [Agree, common]
    | cons x xs =>
      cases ys with
      | nil => simp [Agree, common]
      | cons y ys =>
        by_cases eq : x = y
        · subst y
          simp [Agree, common, ih]
        · simp [Agree, common, eq]

theorem zipped_eq (xs ys : Bytes) :
    ((xs.zip ys).takeWhile (fun p => p.1 == p.2)).length = common xs ys := by
  induction xs generalizing ys with
  | nil => simp [common]
  | cons x xs ih =>
    cases ys with
    | nil => simp [common]
    | cons y ys =>
      by_cases eq : x = y
      · subst y
        simp [common, ih]
      · simp [common, eq]

theorem rust_common (xs ys : Bytes) : rustCommon xs ys = common xs ys := by
  unfold rustCommon
  split
  · rename_i eq
    subst ys
    exact Nat.le_antisymm ((common_iff xs xs _).mpr ⟨Nat.le_refl _, Nat.le_refl _, rfl⟩)
      ((common_iff xs xs _).mp (Nat.le_refl _)).1
  · rw [zipped_eq]
    have symm (a b : Bytes) : common a b ≤ common b a := by
      obtain ⟨ha, hb, eq⟩ := (common_iff a b _).mp (Nat.le_refl _)
      exact (common_iff b a _).mpr ⟨hb, ha, eq.symm⟩
    exact Nat.le_antisymm (symm ys xs) (symm xs ys)

theorem clipped (xs ys : Bytes) (cap k : Nat) :
    k ≤ common (xs.take cap) (ys.take cap) ↔ k ≤ cap ∧ Agree xs ys k := by
  rw [common_iff]
  simp only [Agree, List.length_take, List.take_take]
  constructor
  · rintro ⟨left, right, eq⟩
    rw [Nat.min_eq_left (show k ≤ cap by omega)] at eq
    exact ⟨by omega, by omega, by omega, eq⟩
  · rintro ⟨le, a, b, eq⟩
    rw [Nat.min_eq_left le]
    exact ⟨by omega, by omega, eq⟩

private theorem clipped_min (xs ys : Bytes) (w : Nat) :
    common (xs.take w) (ys.take w) = min w (common xs ys) := by
  apply Nat.le_antisymm
  · obtain ⟨le, agree⟩ := (clipped xs ys w _).mp (Nat.le_refl _)
    exact Nat.le_min.mpr ⟨le, (common_iff _ _ _).mpr agree⟩
  · exact (clipped xs ys w _).mpr ⟨Nat.min_le_left _ _,
      (common_iff _ _ _).mp (Nat.min_le_right _ _)⟩

private theorem first_bits (w : Nat) (positive : 0 < w)
    (x : Fin 256) (xs : Bytes) (i : Nat) (lt : i < 8) :
    (little w (x :: xs)).getLsbD i = (⟨x⟩ : BitVec 8).getLsbD i := by
  simp [little, lt, show i < w * 8 by omega]

private theorem later_bits (w : Nat) (x : Fin 256) (xs : Bytes) (i : Nat) (lt : i + 8 < w * 8) :
    (little w (x :: xs)).getLsbD (i + 8) = (little w xs).getLsbD i := by
  have low : (⟨x⟩ : BitVec 8).getLsbD (i + 8) = false :=
    BitVec.getLsbD_of_ge _ _ (by omega)
  simp only [little, BitVec.getLsbD_or, BitVec.getLsbD_shiftLeft, BitVec.getLsbD_setWidth,
    low, decide_eq_true lt, decide_eq_false (show ¬ i + 8 < 8 by omega)]
  simp

private theorem little_iff (w : Nat) (xs ys : Bytes) (k : Nat) (small : k ≤ w)
    (a : k ≤ xs.length) (b : k ≤ ys.length) :
    (∀ i, i < k * 8 → (little w xs).getLsbD i = (little w ys).getLsbD i) ↔
    xs.take k = ys.take k := by
  induction k generalizing xs ys with
  | zero => simp
  | succ k ih =>
    cases xs with
    | nil => simp at a
    | cons x xs =>
      cases ys with
      | nil => simp at b
      | cons y ys =>
        have rest := ih xs ys (by omega) (Nat.le_of_succ_le_succ a) (Nat.le_of_succ_le_succ b)
        simp only [List.take_succ_cons, List.cons.injEq]
        constructor
        · intro eq
          have e : (⟨x⟩ : BitVec 8) = ⟨y⟩ := by
            apply BitVec.eq_of_getLsbD_eq_iff.mpr
            intro i hi
            simpa only [first_bits w (by omega) _ _ i hi] using eq i (by omega)
          refine ⟨congrArg BitVec.toFin e, rest.mp ?_⟩
          intro i hi
          simpa only [later_bits w _ _ i (by omega)] using eq (i + 8) (by omega)
        · rintro ⟨rfl, e⟩ i hi
          by_cases lt : i < 8
          · simp only [first_bits w (by omega) _ _ i lt]
          · have n : i - 8 + 8 = i := by omega
            have r := rest.mpr e (i - 8) (by omega)
            rw [← n, later_bits w _ _ _ (by omega), later_bits w _ _ _ (by omega)]
            exact r

private theorem distance_iff {w : Nat} (x y : BitVec (w * 8)) (k : Nat) (small : k ≤ w) :
    k ≤ (x ^^^ y).ctz.toNat / 8 ↔ ∀ i, i < k * 8 → x.getLsbD i = y.getLsbD i := by
  have bits (i : Nat) : (x ^^^ y).getLsbD i = false ↔ x.getLsbD i = y.getLsbD i := by
    rw [BitVec.getLsbD_xor]
    cases x.getLsbD i <;> cases y.getLsbD i <;> decide
  constructor
  · intro h i hi
    exact (bits i).mp (BitVec.getLsbD_false_of_lt_ctz (by omega))
  · intro agree
    apply Classical.byContradiction
    intro h
    have ne : x ^^^ y ≠ 0 := by
      apply BitVec.ctz_lt_iff_ne_zero.mp
      simp only [BitVec.lt_def, BitVec.natCast_eq_ofNat, BitVec.toNat_ofNat, Nat.mod_two_pow_self]
      omega
    have zero := (bits _).mpr (agree (x ^^^ y).ctz.toNat (by omega))
    rw [BitVec.getLsbD_true_ctz_of_ne_zero ne] at zero
    contradiction

/-- With two complete little-endian words, every eight low zero bits of
the XOR represent one further equal byte. This includes equal words. -/
theorem word_distance (w : Nat) (xs ys : Bytes) (left : xs.length = w) (right : ys.length = w) :
    (little w xs ^^^ little w ys).ctz.toNat / 8 = common xs ys := by
  have iff (k : Nat) (le : k ≤ w) :
      k ≤ (little w xs ^^^ little w ys).ctz.toNat / 8 ↔ k ≤ common xs ys := by
    rw [distance_iff _ _ k le, little_iff w xs ys k le (by omega) (by omega), common_iff]
    simp [Agree, left, right, le]
  have small : (little w xs ^^^ little w ys).ctz.toNat / 8 ≤ w := by
    have bound := BitVec.clz_le (x := (little w xs ^^^ little w ys).reverse)
    rw [BitVec.le_def] at bound
    rw [BitVec.ctz]
    simp only [BitVec.natCast_eq_ofNat, BitVec.toNat_ofNat, Nat.mod_two_pow_self] at bound
    omega
  have len := ((common_iff xs ys _).mp (Nat.le_refl _)).1
  exact Nat.le_antisymm ((iff _ small).mp (Nat.le_refl _))
    ((iff _ (by omega)).mpr (Nat.le_refl _))

private theorem common_append (pre xs ys : Bytes) :
    common (pre ++ xs) (pre ++ ys) = pre.length + common xs ys := by
  induction pre with
  | nil => simp
  | cons h t ih => simp [common, ih]; omega

private theorem common_drop (xs ys : Bytes) (i : Nat) (matched : i ≤ common xs ys) :
    i + common (xs.drop i) (ys.drop i) = common xs ys := by
  obtain ⟨left, _, eq⟩ := (common_iff xs ys _).mp matched
  have step := common_append (xs.take i) (xs.drop i) (ys.drop i)
  rw [List.length_take_of_le left, List.take_append_drop, eq, List.take_append_drop] at step
  exact step.symm

/-- A differing first word gives the exact result. A zero XOR permits
advancing to any starting offset within the matched word. -/
private theorem probe (w : Nat) (xs ys : Bytes) (left : w ≤ xs.length) (right : w ≤ ys.length) :
    let d := little w (xs.take w) ^^^ little w (ys.take w)
    (d ≠ 0 → d.ctz.toNat / 8 = common xs ys) ∧ (¬ d ≠ 0 → w ≤ common xs ys) := by
  let d := little w (xs.take w) ^^^ little w (ys.take w)
  have distance : d.ctz.toNat / 8 = min w (common xs ys) := by
    unfold d
    rw [word_distance w _ _ (List.length_take_of_le left)
      (List.length_take_of_le right), clipped_min]
  have nz := BitVec.ctz_lt_iff_ne_zero (x := d)
  simp only [BitVec.lt_def, BitVec.natCast_eq_ofNat, BitVec.toNat_ofNat, Nat.mod_two_pow_self] at nz
  constructor
  · intro ne
    have := nz.mpr ne
    change d.ctz.toNat / 8 = _
    omega
  · intro same
    have := mt nz.mp same
    omega

/-- If the first word matches, the last word begins within that
matched range and covers every remaining byte. This includes equal
slices and the case where both loads address the same bytes. -/
theorem windows_eq (w n : Nat) (a b : Bytes) (left : a.length = n) (right : b.length = n)
    (fits : w ≤ n) (covered : n ≤ 2 * w) :
    windows w n a b = common a b := by
  have first := probe w a b (by omega) (by omega)
  unfold windows
  dsimp only
  split
  · rename_i ne
    exact first.1 ne
  · rename_i same
    have matched := first.2 same
    rw [← common_drop a b (n - w) (by omega)]
    rw [← word_distance w _ _ (by rw [List.length_drop]; omega) (by rw [List.length_drop]; omega)]

/-- A differing word gives a byte displacement. Equal words advance
the base by eight and the short tail uses the byte iterator. -/
theorem scan_eq (xs ys : Bytes) : scan xs ys = common xs ys := by
  rw [scan]
  split
  · rename_i h
    have first := probe 8 xs ys h.1 h.2
    dsimp only
    split
    · rename_i ne
      exact first.1 ne
    · rename_i same
      rw [scan_eq (xs.drop 8) (ys.drop 8)]
      exact common_drop xs ys 8 (first.2 same)
  · exact zipped_eq _ _
termination_by xs.length
decreasing_by simp; omega

theorem chunk_bound (n i : Nat) (h : i < n / 8) (diff : BitVec 64) (ne : diff ≠ 0) :
    i * 8 + diff.ctz.toNat / 8 < n := by
  have bits := BitVec.ctz_lt_iff_ne_zero.mpr ne
  simp only [BitVec.lt_def, BitVec.natCast_eq_ofNat, BitVec.toNat_ofNat] at bits
  omega

/-- The mismatch helper receives equally long bounded slices. Each side
has the same number of full chunks and the same tail length. -/
theorem bounded_lengths (xs ys : Bytes) :
    let n := min xs.length ys.length
    (xs.take n).length = n ∧ (ys.take n).length = n := by
  exact ⟨List.length_take_of_le (Nat.min_le_left _ _), List.length_take_of_le (Nat.min_le_right _ _)⟩

theorem tail_bound (n : Nat) (x y : Bytes) (h : x.length = n % 8) :
    n / 8 * 8 = n - x.length ∧
    n / 8 * 8 + ((x.zip y).takeWhile (fun p => p.1 == p.2)).length ≤ n := by
  rw [zipped_eq]
  have len := ((common_iff x y _).mp (Nat.le_refl _)).1
  omega

/-- Both suffixes start at byte 16. Restoring the skipped bytes to the
mismatch position remains within the bounded input length. -/
theorem suffix_bound (a b : Bytes) (n : Nat) (left : a.length = n) (right : b.length = n)
    (long : 32 < n) :
    (a.drop 16).length = n - 16 ∧ (b.drop 16).length = n - 16 ∧
    16 + scan (a.drop 16) (b.drop 16) ≤ n := by
  have le := ((common_iff (a.drop 16) (b.drop 16) _).mp (Nat.le_refl _)).1
  rw [scan_eq, List.length_drop, List.length_drop]
  rw [List.length_drop] at le
  omega

/-- The last word may overlap an earlier load. Every byte before that
last window has already matched, so a zero XOR gives the full length. -/
theorem finish16_eq (n : Nat) (a b : Bytes) (left : a.length = n) (right : b.length = n)
    (fits : 16 ≤ n) (covered : n - 16 ≤ common a b) :
    finish16 n a b = common a b := by
  rw [← common_drop a b (n - 16) covered]
  rw [← word_distance 16 _ _ (by rw [List.length_drop]; omega) (by rw [List.length_drop]; omega)]
  unfold finish16
  dsimp only
  split
  · rename_i last
    rw [BitVec.ctz_eq_reverse_clz, BitVec.clz_eq_iff_eq_zero.mpr
      (BitVec.reverse_eq_zero_iff.mpr last)]
    simp [Nat.sub_add_cancel fits]
  · rfl

/-- For 33–48 bytes, a differing middle word has priority over the
overlapping last word. Otherwise the first 32 bytes are known equal. -/
theorem wide_eq (n : Nat) (a b : Bytes) (left : a.length = n) (right : b.length = n)
    (fits : 17 ≤ n) : wide n a b = common a b := by
  have first := probe 16 a b (by omega) (by omega)
  unfold wide
  dsimp only
  split
  · rename_i ne
    exact first.1 ne
  rename_i same
  have covered := first.2 same
  have restore := common_drop a b 16 covered
  split
  · rename_i long
    rw [← restore]
    split
    · rename_i eq
      have entire : common (a.drop 16) (a.drop 16) = (a.drop 16).length := by
        simpa [rustCommon] using (rust_common (a.drop 16) (a.drop 16)).symm
      rw [← eq, entire, (suffix_bound a b n left right (by omega)).1]
      omega
    · rw [scan_eq]
  split
  · have mid := probe 16 (a.drop 16) (b.drop 16)
      (by rw [List.length_drop]; omega) (by rw [List.length_drop]; omega)
    split
    · rename_i ne
      rw [mid.1 ne, restore]
    · rename_i sameMid
      have := mid.2 sameMid
      exact finish16_eq n a b left right (by omega) (by omega)
  · exact finish16_eq n a b left right (by omega) (by omega)

/-- Reaching the final branch permits both byte reads. -/
theorem single_eq (a b : Bytes) (n : Nat) (left : a.length = n) (right : b.length = n)
    (nonempty : n ≠ 0) (short : ¬ n ≥ 2) :
    0 < a.length ∧ 0 < b.length ∧ (if a.head? = b.head? then 1 else 0) = common a b := by
  refine ⟨by omega, by omega, ?_⟩
  obtain ⟨x, rfl⟩ := List.length_eq_one_iff.mp (show a.length = 1 by omega)
  obtain ⟨y, rfl⟩ := List.length_eq_one_iff.mp (show b.length = 1 by omega)
  simp [common]

theorem inline_common (xs ys : Bytes) : inlineCommon xs ys = common xs ys := by
  let n := min xs.length ys.length
  have longest := (common_iff xs ys _).mp (Nat.le_refl _)
  have le : common xs ys ≤ n := Nat.le_min.mpr ⟨longest.1, longest.2.1⟩
  have limited : common (xs.take n) (ys.take n) = common xs ys := by
    rw [clipped_min, Nat.min_eq_right le]
  obtain ⟨left, right⟩ := bounded_lengths xs ys
  unfold inlineCommon
  dsimp only
  rw [← limited]
  split
  · rw [limited]
    unfold n at le
    omega
  split
  · exact wide_eq n _ _ left right (by unfold n; omega)
  split
  · exact windows_eq 8 n _ _ left right (by unfold n; omega) (by unfold n; omega)
  split
  · exact windows_eq 4 n _ _ left right (by unfold n; omega) (by unfold n; omega)
  split
  · exact windows_eq 2 n _ _ left right (by unfold n; omega) (by unfold n; omega)
  · exact (single_eq _ _ _ left right ‹_› ‹_›).2.2

/-- Both bounded slices fit, even for a cap larger than either input. -/
theorem shrink_bounds (base other : Bytes) (cap : Nat) :
    let n := min (min cap base.length) other.length
    n ≤ cap ∧ n ≤ base.length ∧ n ≤ other.length := by
  dsimp only
  omega

/-- The generated entry checks equality before calling the ordinary scan. -/
theorem shrink_min (base other : Bytes) (cap : Nat) :
    shrink base other cap = min cap (common base other) := by
  have ⟨left, right, _⟩ := (common_iff base other _).mp (Nat.le_refl _)
  unfold shrink
  dsimp only
  split
  · rename_i eq
    obtain ⟨_, a, b⟩ := shrink_bounds base other cap
    have same := (common_iff base other _).mpr ⟨a, b, eq⟩
    omega
  · rw [inline_common, clipped_min]
    omega

/-- The Rust walk already keeps the cap inside the first ID. Its single
length check therefore gives safe slices and the same result. -/
theorem shrink_rust (base other : Bytes) (cap : Nat) (safe : cap ≤ base.length) :
    let n := bound cap other.length
    n ≤ base.length ∧ n ≤ other.length ∧ shrink base other cap = rustShrink base other cap := by
  dsimp only [rustShrink, bound]
  rw [rust_common, clipped_min, shrink_min]
  have right := ((common_iff base other _).mp (Nat.le_refl _)).2.1
  omega

theorem shrink_iff (base other : Bytes) (cap k : Nat) :
    k ≤ shrink base other cap ↔ k ≤ cap ∧ Agree base other k := by
  rw [shrink_min, Nat.le_min, common_iff]

theorem walk_iff (base : Bytes) (need cap k : Nat) (ends : List Bytes)
    (allowed : need ≤ cap) (safe : cap ≤ base.length) :
    (∃ n, walk base need cap ends = some n ∧ k ≤ n) ↔
      max need k ≤ cap ∧ ∀ x ∈ ends, Agree base x (max need k) := by
  induction ends generalizing cap with
  | nil => simp [walk]; omega
  | cons x xs ih =>
    let next := shrink base x cap
    have nextLe := ((shrink_iff base x cap next).mp (Nat.le_refl _)).1
    have spec := shrink_iff base x cap (max need k)
    by_cases accepted : need ≤ next
    · have ok := (enough_iff next need).mpr accepted
      dsimp [next] at ok
      simp only [walk, if_pos ok, List.forall_mem_cons]
      rw [ih _ accepted (by omega), spec, and_assoc]
    · have no : enough next need ≠ 1 := mt (enough_iff next need).mp accepted
      have fail : ¬ (max need k ≤ cap ∧ Agree base x (max need k)) := by
        rw [← spec]
        change ¬ max need k ≤ next
        omega
      dsimp [next] at no
      simp only [walk, if_neg no, List.forall_mem_cons]
      simp [← and_assoc, fail]

/-- At width eight, reserving the final word already leaves an empty
prefix. Inspecting any remaining extrema can only return that prefix. -/
theorem zero_cap (lo : Bytes) (ends : List Bytes) :
    walk lo (required 0) 0 ends = some 0 := by
  induction ends with
  | nil => rfl
  | cons x xs ih =>
    simpa [walk, required, shrink_min, enough] using ih

theorem offset_iff (lo hi : Bytes) (ends : List Bytes) (k : Nat) :
    (∃ n, offset lo hi ends = some n ∧ k ≤ n) ↔
      k + 8 ≤ lo.length ∧
      ∀ x ∈ hi :: ends, Agree lo x (max (required (lo.length - 8)) k) := by
  by_cases short : lo.length < 8
  · simp [offset, short, show ¬ k + 8 ≤ lo.length by omega]
  let cap := lo.length - 8
  have full : offset lo hi ends = walk lo (required cap) cap (hi :: ends) := by
    unfold offset
    rw [if_neg short]
    by_cases h : cap = 0
    · simp [cap] at h
      simp [cap, h, zero_cap]
    · simp [cap] at h
      simp [cap, h]
  have req : required cap ≤ cap := Nat.min_le_left _ _
  rw [full, walk_iff _ _ _ _ _ req (by unfold cap; omega)]
  have h : max (required cap) k ≤ cap ↔ k + 8 ≤ lo.length := by unfold cap at *; omega
  rw [h]

theorem result (lo hi : Bytes) (ends : List Bytes) (n : Nat) (ok : offset lo hi ends = some n) :
    n + 8 ≤ lo.length ∧ required (lo.length - 8) ≤ n ∧
    ∀ x ∈ hi :: ends, Agree lo x n := by
  have h := (offset_iff lo hi ends n).mp ⟨n, ok, Nat.le_refl _⟩
  let k := required (lo.length - 8)
  have h2 : k + 8 ≤ lo.length := by unfold k required; omega
  have agree : ∀ x ∈ hi :: ends, Agree lo x k := by
    have h0 := (offset_iff lo hi ends 0).mp ⟨n, ok, Nat.zero_le _⟩
    simpa [k] using h0.2
  obtain ⟨m, hm, le⟩ := (offset_iff lo hi ends k).mpr ⟨h2, by simpa [k] using agree⟩
  have same := Option.some.inj (hm.symm.trans ok)
  subst m
  rw [Nat.max_eq_right le] at h
  exact ⟨h.1, le, h.2⟩

/-- Byte prefixes are convex in lexicographic order. This argument also
works for variable-width keys and offsets inside UTF-8 code points. -/
theorem interval (lo mid hi : Bytes) (n : Nat) (ends : Agree lo hi n)
    (left : compare lo mid ≠ .gt) (right : compare mid hi ≠ .gt) : Agree lo mid n := by
  have a := overlap lo mid n n (Nat.le_refl _)
  have b := overlap mid hi n n (Nat.le_refl _)
  rw [← ends.2.2, Std.OrientedOrd.eq_swap (a := mid.take n) (b := lo.take n)] at b
  have eq : lo.take n = mid.take n := by
    apply Std.compare_eq_iff_eq.mp
    cases h : compare (lo.take n) (mid.take n) with
    | eq => rfl
    | lt => simp [h] at b; exact (right b.symm).elim
    | gt => simp [h] at a; exact (left a.symm).elim
  have len := congrArg List.length eq
  simp only [List.length_take] at len
  exact ⟨ends.1, by have := ends.1; omega, eq⟩

def Inside (lo hi : Bytes) (ends : List Bytes) (x : Bytes) : Prop :=
  ∃ a ∈ lo :: hi :: ends, ∃ b ∈ lo :: hi :: ends, compare a x ≠ .gt ∧ compare x b ≠ .gt

theorem inside_prefix (lo hi : Bytes) (ends : List Bytes) (n : Nat)
    (ok : offset lo hi ends = some n) (x : Bytes) (inside : Inside lo hi ends x) :
    Agree lo x n := by
  obtain ⟨length, _, matched⟩ := result lo hi ends n ok
  have each (a : Bytes) (mem : a ∈ lo :: hi :: ends) : Agree lo a n := by
    rcases List.mem_cons.mp mem with rfl | h
    · exact ⟨by omega, by omega, rfl⟩
    · exact matched _ h
  obtain ⟨a, ma, b, mb, left, right⟩ := inside
  have ha := each a ma
  have hb := each b mb
  have ab : Agree a b n := ⟨ha.2.1, hb.2.1, ha.2.2.symm.trans hb.2.2⟩
  have mid := interval a x b n ab left right
  exact ⟨ha.1, mid.2.1, ha.2.2.trans mid.2.2⟩

theorem comparison_prefix (lo hi : Bytes) (ends : List Bytes) (n : Nat)
    (ok : offset lo hi ends = some n)
    (x y : Bytes) (hx : Inside lo hi ends x) (hy : Inside lo hi ends y) :
    Agree x y n := by
  have a := inside_prefix _ _ _ _ ok x hx
  have b := inside_prefix _ _ _ _ ok y hy
  exact ⟨a.2.1, b.2.1, a.2.2.symm.trans b.2.2⟩

/-- The checked width is specific to each key. An interior member of a
lexical interval can be shorter than either endpoint. -/
theorem suffix_cmp (x y : Bytes) (n : Nat) (shared : Agree x y n)
    (left : x.length = n + 8) (right : y.length = n + 8) :
    tag (ClassifierWords.Source.nativeWord (load 8 (x.drop n)) (load 8 (y.drop n))) =
      tag (compare x y) := by
  rw [native_word, suffix (x.take n) _ _ (by simp [left]) (by simp [right])]
  rw [List.take_append_drop, shared.2.2, List.take_append_drop]

theorem prefix_cmp (x y : Bytes) (n : Nat) (shared : Agree x y n)
    (left : n + 8 ≤ x.length) (right : n + 8 ≤ y.length) :
    let probe := tag (ClassifierWords.Source.nativeWord (first 8 (x.drop n)) (first 8 (y.drop n)))
    (if probe = 1 then tag (compare x y) else probe) = tag (compare x y) := by
  have h := prefix_probe (x.take n) (x.drop n) (y.drop n)
    (by rw [List.length_drop]; omega) (by rw [List.length_drop]; omega)
  rw [List.take_append_drop, shared.2.2, List.take_append_drop] at h
  simpa only [native_word] using h

end Kasumi.ClassifierOffset
