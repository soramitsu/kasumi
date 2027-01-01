import Kasumi.LearnedFieldFit

/-! Predictions, windows and the planner. The windows of a reachable state
hold every fitted ID whose value lies in the range, and each result equals the
Rust implementation. -/

namespace Kasumi.LearnedField
open Source

/-! The interval of a prediction. -/

/-- Leaf `k` holds some value of the range `lo` to `hi`. -/
def Meets (f : State) (lo hi k : Nat) : Prop :=
  lo ≤ hi ∧ k < f.leaves ∧ f.valueLo k ≤ hi ∧ lo ≤ f.valueHi k

/-- Exact bounds of the IDs of all leaves that meet the range. -/
structure Bounds (f : State) (lo hi : Nat) (r : Nat × Nat) : Prop where
  around : ∀ k, Meets f lo hi k → r.1 ≤ f.idLo k ∧ f.idHi k ≤ r.2
  low : r.1 = maxWord ∨ ∃ k, Meets f lo hi k ∧ f.idLo k = r.1
  high : r.2 = 0 ∨ ∃ k, Meets f lo hi k ∧ f.idHi k = r.2

theorem Bounds.none {f : State} {lo hi : Nat} (h : ∀ k, ¬Meets f lo hi k) :
    Bounds f lo hi (maxWord, 0) :=
  ⟨fun k hk => absurd hk (h k), .inl rfl, .inl rfl⟩

theorem Bounds.one {f : State} {lo hi i : Nat} (at_ : Meets f lo hi i)
    (h : ∀ k, Meets f lo hi k → k = i) : Bounds f lo hi (f.idLo i, f.idHi i) :=
  ⟨fun k hk => by rw [h k hk]; exact ⟨Nat.le_refl _, Nat.le_refl _⟩, .inr ⟨i, at_, rfl⟩,
    .inr ⟨i, at_, rfl⟩⟩

theorem Ordered.starts {f : State} (h : Ordered f) (i j : Nat) (le : i ≤ j) :
    f.valueLo i ≤ f.valueLo j := by
  by_cases eq : i = j
  · subst eq; exact Nat.le_refl _
  · by_cases inside : j < f.leaves
    · have := h.apart i j (by omega) inside
      have := h.order i (by omega)
      omega
    · rw [(h.spare j (by omega)).1]; exact (h.leafWords i).1

theorem past_spec {f : State} (h : Valid f) (x : Nat) :
    past f.valueLo f.leaves x ≤ f.leaves ∧
      (∀ k, k < past f.valueLo f.leaves x → f.valueLo k ≤ x) ∧
      ∀ k, past f.valueLo f.leaves x ≤ k → k < f.leaves → x < f.valueLo k := by
  have wide (n : Nat) (hn : f.leaves ≤ n) :
      (if reached f.valueLo x n > f.leaves then f.leaves else reached f.valueLo x n) ≤ f.leaves ∧
        (∀ k, k < (if reached f.valueLo x n > f.leaves then f.leaves else reached f.valueLo x n) →
          f.valueLo k ≤ x) ∧
        ∀ k, (if reached f.valueLo x n > f.leaves then f.leaves else reached f.valueLo x n) ≤ k →
          k < f.leaves → x < f.valueLo k := by
    obtain ⟨_, small, large⟩ := below_spec f.valueLo h.starts (x + 1) n
    rw [reached_below]
    split
    · exact ⟨Nat.le_refl _, fun k hk => Nat.le_of_lt_succ (small k (by omega)), by omega⟩
    · exact ⟨by omega, fun k hk => Nat.le_of_lt_succ (small k hk),
        fun k hk leaf => large k hk (by omega)⟩
  have cap := h.leaves
  simp only [past]
  split
  · exact wide 8 (by assumption)
  · exact wide 64 cap

theorem hull_spec (lo hi : Words) (start n : Nat) :
    (∀ k, start ≤ k → k < start + n →
      (hull lo hi start n).1 ≤ lo k ∧ hi k ≤ (hull lo hi start n).2) ∧
      ((hull lo hi start n).1 = maxWord ∨
        ∃ k, start ≤ k ∧ k < start + n ∧ lo k = (hull lo hi start n).1) ∧
      ((hull lo hi start n).2 = 0 ∨
        ∃ k, start ≤ k ∧ k < start + n ∧ hi k = (hull lo hi start n).2) := by
  induction n with
  | zero => exact ⟨by omega, .inl rfl, .inl rfl⟩
  | succ n ih =>
    obtain ⟨around, low, high⟩ := ih
    simp only [hull]
    refine ⟨fun k hk lt => ?_, ?_, ?_⟩
    · by_cases last : k = start + n
      · subst last; constructor <;> split <;> omega
      · have := around k hk (by omega)
        constructor <;> split <;> omega
    · split
      · exact .inr ⟨start + n, by omega, by omega, rfl⟩
      · rcases low with low | ⟨k, a, b, eq⟩
        · exact .inl low
        · exact .inr ⟨k, a, by omega, eq⟩
    · split
      · exact .inr ⟨start + n, by omega, by omega, rfl⟩
      · rcases high with high | ⟨k, a, b, eq⟩
        · exact .inl high
        · exact .inr ⟨k, a, by omega, eq⟩

theorem pair_bounds {f : State} (h : Valid f) (short : f.leaves < 3) {lo hi : Nat}
    (hlo : lo ≤ maxWord) (range : lo ≤ hi) : Bounds f lo hi (pair f lo hi) := by
  have first := h.spare 0
  have second := h.spare 1
  have apart := h.apart 0 1 (by omega)
  have order := h.order 0
  have order' := h.order 1
  have w0 := h.leafWords 0
  have w1 := h.leafWords 1
  have cases (k : Nat) (hk : k < f.leaves) : k = 0 ∨ k = 1 := by omega
  rw [pair]
  split
  · refine .none fun k ⟨_, hk, a, b⟩ => ?_
    rcases cases k hk with rfl | rfl <;> omega
  · -- A meeting slot is a leaf or neutral.
    have slot (k : Nat) (hk : k < 2) :
        (Meets f lo hi k ∧ masked (f.valueLo k) (f.valueHi k) lo hi (f.idLo k) maxWord = f.idLo k ∧
          masked (f.valueLo k) (f.valueHi k) lo hi (f.idHi k) 0 = f.idHi k) ∨
        (¬Meets f lo hi k ∧ masked (f.valueLo k) (f.valueHi k) lo hi (f.idLo k) maxWord = maxWord ∧
          masked (f.valueLo k) (f.valueHi k) lo hi (f.idHi k) 0 = 0) := by
      have spare := h.spare k
      simp only [masked, Meets]
      by_cases a : f.valueLo k ≤ hi <;> by_cases b : lo ≤ f.valueHi k <;>
        simp only [a, b, if_true, if_false, and_true, and_false, true_and, false_and, not_false_eq_true,
          false_or, range]
      by_cases leaf : k < f.leaves
      · simp [leaf]
      · simp [leaf, spare (by omega)]
    dsimp only
    have s0 := slot 0 (by omega)
    have s1 := slot 1 (by omega)
    generalize masked (f.valueLo 0) (f.valueHi 0) lo hi (f.idLo 0) maxWord = a at s0 ⊢
    generalize masked (f.valueLo 1) (f.valueHi 1) lo hi (f.idLo 1) maxWord = b at s1 ⊢
    generalize masked (f.valueLo 0) (f.valueHi 0) lo hi (f.idHi 0) 0 = c at s0 ⊢
    generalize masked (f.valueLo 1) (f.valueHi 1) lo hi (f.idHi 1) 0 = d at s1 ⊢
    have low : lower a b = min a b := by simp only [lower]; split <;> omega
    have high : upper c d = max c d := by simp only [upper]; split <;> omega
    rw [low, high]
    rcases s0 with ⟨m0, rfl, rfl⟩ | ⟨m0, rfl, rfl⟩ <;> rcases s1 with ⟨m1, rfl, rfl⟩ | ⟨m1, rfl, rfl⟩
    · refine ⟨fun k hk => ?_, ?_, ?_⟩
      · rcases cases k hk.2.1 with rfl | rfl <;> dsimp only <;> omega
      · by_cases le : f.idLo 0 ≤ f.idLo 1
        · exact .inr ⟨0, m0, by dsimp only; omega⟩
        · exact .inr ⟨1, m1, by dsimp only; omega⟩
      · by_cases le : f.idHi 0 ≤ f.idHi 1
        · exact .inr ⟨1, m1, by dsimp only; omega⟩
        · exact .inr ⟨0, m0, by dsimp only; omega⟩
    · rw [Nat.min_eq_left w0.2.2.1, Nat.max_eq_left (Nat.zero_le _)]
      refine .one m0 fun k hk => ?_
      rcases cases k hk.2.1 with rfl | rfl
      · rfl
      · exact absurd hk m1
    · rw [Nat.min_eq_right w1.2.2.1, Nat.max_eq_right (Nat.zero_le _)]
      refine .one m1 fun k hk => ?_
      rcases cases k hk.2.1 with rfl | rfl
      · exact absurd hk m0
      · rfl
    · refine .none fun k hk => ?_
      rcases cases k hk.2.1 with rfl | rfl
      · exact m0 hk
      · exact m1 hk

theorem predict_bounds {f : State} (h : Valid f) {lo hi : Nat} (hlo : lo ≤ maxWord) :
    Bounds f lo hi (predict f lo hi) := by
  have cap := h.leaves
  rw [predict, if_neg (by omega)]
  split
  · exact .none fun k hk => by have := hk.1; omega
  · rename_i range
    split
    · rename_i single
      have only (k : Nat) (hk : k < f.leaves) : k = 0 := by omega
      split
      · rename_i inside
        exact .one ⟨by omega, by omega, inside⟩ fun k hk => only k hk.2.1
      · rename_i outside
        refine .none fun k hk => ?_
        obtain rfl := only k hk.2.1
        exact outside hk.2.2
    · rw [enclose]
      dsimp only
      split
      · exact pair_bounds h (by assumption) hlo (by omega)
      · obtain ⟨inside, small, large⟩ := locate_spec h hlo
        generalize locate f.valueHi f.leaves lo = i at inside small large
        have from_ (k : Nat) (hk : Meets f lo hi k) : i ≤ k := by
          false_or_by_contra
          have := small k (by omega)
          have := hk.2.2.2
          omega
        -- The last leaf is read once more in place of a slot past the arrays.
        generalize hs : (if i < 63 then i else 63) = s
        generalize ht : (if i < 63 then i + 1 else i) = t
        have hs : (i < 63 ∧ s = i) ∨ (63 ≤ i ∧ s = 63) := by split at hs <;> omega
        have ht : (i < 63 ∧ t = i + 1) ∨ (63 ≤ i ∧ t = i) := by split at ht <;> omega
        split
        · rename_i empty
          refine .none fun k hk => ?_
          have le := from_ k hk
          have := hk.2.1
          have := hk.2.2.1
          have := h.starts i k le
          obtain rfl : s = i := by omega
          omega
        · rename_i some_
          have leaf : i < f.leaves := by omega
          obtain rfl : s = i := by omega
          have start : f.valueLo s ≤ hi := by omega
          have here : Meets f lo hi s := ⟨by omega, leaf, start, large s (Nat.le_refl _)⟩
          split
          · rename_i alone
            refine .one here fun k hk => ?_
            have le := from_ k hk
            have := hk.2.1
            have := hk.2.2.1
            false_or_by_contra
            obtain ⟨last, rfl⟩ | last := ht
            · have := h.starts (s + 1) k (by omega)
              omega
            · omega
          · rw [sweep]
            obtain ⟨stopInside, reaches, beyond⟩ := past_spec h hi
            generalize past f.valueLo f.leaves hi = stop at stopInside reaches beyond
            have more : s < stop := by
              false_or_by_contra
              have := beyond s (by omega) leaf
              omega
            rw [if_neg (by omega)]
            obtain ⟨around, low, high⟩ :=
              hull_spec f.idLo f.idHi s (stop - s)
            have meets (k : Nat) (a : s ≤ k) (b : k < s + (stop - s)) : Meets f lo hi k :=
              ⟨by omega, by omega, reaches k (by omega), large k a⟩
            refine ⟨fun k hk => around k (from_ k hk) ?_, ?_, ?_⟩
            · false_or_by_contra
              have := beyond k (by omega) hk.2.1
              have := hk.2.2.1
              omega
            · rcases low with low | ⟨k, a, b, eq⟩
              · exact .inl low
              · exact .inr ⟨k, meets k a b, eq⟩
            · rcases high with high | ⟨k, a, b, eq⟩
              · exact .inl high
              · exact .inr ⟨k, meets k a b, eq⟩

/-- The exact interval, or nothing exactly when no leaf meets the range. -/
theorem predict_exact {f : State} (h : Valid f) {values : Interval} (hlo : values.lo ≤ maxWord) :
    match f.predict values with
    | some r => (∀ k, Meets f values.lo values.hi k → r.lo ≤ f.idLo k ∧ f.idHi k ≤ r.hi) ∧
        (∃ k, Meets f values.lo values.hi k ∧ f.idLo k = r.lo) ∧
        ∃ k, Meets f values.lo values.hi k ∧ f.idHi k = r.hi
    | none => ∀ k, ¬Meets f values.lo values.hi k := by
  have bounds := predict_bounds h (hi := values.hi) hlo
  have binding : f.predict values =
      if (predict f values.lo values.hi).1 ≤ (predict f values.lo values.hi).2 then
        some ⟨(predict f values.lo values.hi).1, (predict f values.lo values.hi).2⟩
      else none := rfl
  generalize Source.predict f values.lo values.hi = r at bounds binding
  obtain ⟨around, low, high⟩ := bounds
  by_cases le : r.1 ≤ r.2
  · -- An upright result comes from a leaf, which also gives the other end.
    rw [binding, if_pos le]
    have some_ : ∃ k, Meets f values.lo values.hi k := by
      rcases low with low | ⟨k, hk, _⟩
      · rcases high with high | ⟨k, hk, _⟩
        · have : 0 < maxWord := by decide
          omega
        · exact ⟨k, hk⟩
      · exact ⟨k, hk⟩
    obtain ⟨j, hj⟩ := some_
    have bound := around j hj
    have up := h.upright j hj.2.1
    have word := h.leafWords j
    refine ⟨around, ?_, ?_⟩
    · rcases low with low | low
      · exact ⟨j, hj, by dsimp only; omega⟩
      · exact low
    · rcases high with high | high
      · exact ⟨j, hj, by dsimp only; omega⟩
      · exact high
  · rw [binding, if_neg le]
    intro k hk
    have := around k hk
    have := h.upright k hk.2.1
    omega

theorem union_lo (a b : Interval) : (Reference.union a b).lo = min a.lo b.lo := rfl
theorem union_hi (a b : Interval) : (Reference.union a b).hi = max a.hi b.hi := rfl

theorem reduce_union (xs : List Interval) :
    match Reference.reduce Reference.union xs with
    | some r => (∀ x ∈ xs, r.lo ≤ x.lo ∧ x.hi ≤ r.hi) ∧ (∃ x ∈ xs, x.lo = r.lo) ∧
        ∃ x ∈ xs, x.hi = r.hi
    | none => xs = [] := by
  cases xs with
  | nil => rfl
  | cons x xs =>
    rw [Reference.reduce]
    dsimp only
    induction xs generalizing x with
    | nil => simp
    | cons y ys ih =>
      obtain ⟨around, ⟨a, ha, low⟩, b, hb, high⟩ := ih (Reference.union x y)
      rw [List.foldl_cons]
      refine ⟨fun z hz => ?_, ?_, ?_⟩
      · have both := around (Reference.union x y) (by simp)
        rw [union_lo, union_hi] at both
        rcases List.mem_cons.1 hz with rfl | hz
        · omega
        · rcases List.mem_cons.1 hz with rfl | hz
          · omega
          · exact around z (List.mem_cons_of_mem _ hz)
      · rcases List.mem_cons.1 ha with rfl | ha
        · rw [union_lo] at low
          by_cases le : x.lo ≤ y.lo
          · exact ⟨x, by simp, by omega⟩
          · exact ⟨y, by simp, by omega⟩
        · exact ⟨a, by simp [ha], low⟩
      · rcases List.mem_cons.1 hb with rfl | hb
        · rw [union_hi] at high
          by_cases le : x.hi ≤ y.hi
          · exact ⟨y, by simp, by omega⟩
          · exact ⟨x, by simp, by omega⟩
        · exact ⟨b, by simp [hb], high⟩

theorem mem_meeting {f : State} (h : Ordered f) (values x : Interval) :
    x ∈ ((view f).leaves.filter fun leaf => Reference.overlaps leaf.values values).map
        Reference.Leaf.ids ↔
      ∃ k, Meets f values.lo values.hi k ∧ x = ⟨f.idLo k, f.idHi k⟩ := by
  simp only [view, List.mem_map, List.mem_filter, List.mem_range, Reference.overlaps,
    decide_eq_true_eq, Meets]
  constructor
  · rintro ⟨leaf, ⟨⟨k, hk, rfl⟩, meet⟩, rfl⟩
    simp only [leafOf] at meet
    exact ⟨k, ⟨by omega, hk, by omega, by omega⟩, rfl⟩
  · rintro ⟨k, ⟨a, hk, b, c⟩, rfl⟩
    have := h.order k hk
    exact ⟨leafOf f k, ⟨⟨k, hk, rfl⟩, by simp only [leafOf]; omega⟩, rfl⟩

theorem predict_eq {f : State} (h : Valid f) {values : Interval} (hlo : values.lo ≤ maxWord) :
    f.predict values = Reference.predict (view f) values := by
  have flat := predict_exact h hlo
  have list := reduce_union
    (((view f).leaves.filter fun leaf => Reference.overlaps leaf.values values).map
      Reference.Leaf.ids)
  have mem := mem_meeting h.toOrdered values
  rw [Reference.predict]
  generalize ((view f).leaves.filter fun leaf => Reference.overlaps leaf.values values).map
    Reference.Leaf.ids = xs at list mem
  cases hf : f.predict values with
  | none =>
    rw [hf] at flat
    cases hr : Reference.reduce Reference.union xs with
    | none => rfl
    | some r =>
      rw [hr] at list
      obtain ⟨_, ⟨x, hx, _⟩, _⟩ := list
      obtain ⟨k, hk, _⟩ := (mem x).1 hx
      exact absurd hk (flat k)
  | some r =>
    rw [hf] at flat
    obtain ⟨around, ⟨a, ha, low⟩, b, hb, high⟩ := flat
    cases hr : Reference.reduce Reference.union xs with
    | none =>
      rw [hr] at list
      have := (mem ⟨f.idLo a, f.idHi a⟩).2 ⟨a, ha, rfl⟩
      rw [list] at this
      cases this
    | some s =>
      rw [hr] at list
      obtain ⟨around', ⟨x, hx, low'⟩, y, hy, high'⟩ := list
      have la := around' _ ((mem ⟨f.idLo a, f.idHi a⟩).2 ⟨a, ha, rfl⟩)
      have lb := around' _ ((mem ⟨f.idLo b, f.idHi b⟩).2 ⟨b, hb, rfl⟩)
      obtain ⟨j, hj, rfl⟩ := (mem x).1 hx
      obtain ⟨k, hk, rfl⟩ := (mem y).1 hy
      have fj := around j hj
      have fk := around k hk
      obtain ⟨rl, rh⟩ := r
      obtain ⟨sl, sh⟩ := s
      dsimp only at *
      rw [show rl = sl by omega, show rh = sh by omega]

/-! Exception windows. -/

/-- An exception for some value of the range among the first `n` has this ID. -/
def Listed (f : State) (values : Interval) (n id : Nat) : Prop :=
  ∃ k, k < n ∧ values.lo ≤ f.points k ∧ f.points k ≤ values.hi ∧ f.owners k = id

/-- The main interval, if any, does not hold the ID. -/
def Outside (main : Option Interval) (id : Nat) : Prop :=
  ∀ m, main = some m → id < m.lo ∨ m.hi < id

theorem seek_spec (ids : Words) (id n : Nat) :
    seek ids id n ≤ n ∧ (∀ k, seek ids id n ≤ k → k < n → id < ids k) ∧
      (0 < seek ids id n → ids (seek ids id n - 1) ≤ id) := by
  induction n with
  | zero => simp [seek]
  | succ n ih =>
    rw [seek]
    split
    · obtain ⟨le, above, at_⟩ := ih
      refine ⟨by omega, fun k hk lt => ?_, at_⟩
      by_cases last : k = n
      · subst last; omega
      · exact above k hk (by omega)
    · exact ⟨by omega, fun k _ _ => by omega, fun _ => by rw [Nat.add_sub_cancel]; omega⟩

/-- The first `n` IDs, of which `front` lie before the main interval. -/
structure Chosen (first last : Nat) (member : Nat → Prop) (found : Found) : Prop where
  front : found.2.2 ≤ found.2.1
  ascending : ∀ i j, i < j → j < found.2.1 → found.1 i < found.1 j
  before : ∀ i, i < found.2.2 → found.1 i < first
  after : ∀ i, found.2.2 ≤ i → i < found.2.1 → last < found.1 i
  mem : ∀ id, (∃ i, i < found.2.1 ∧ found.1 i = id) ↔ member id

theorem add_chosen {first last id : Nat} {member : Nat → Prop} {found : Found}
    (h : Chosen first last member found) (range : first ≤ last + 1)
    (outside : id < first ∨ last < id) :
    Chosen first last (fun x => member x ∨ x = id) (add found.1 found.2.1 found.2.2 first id) ∧
      (add found.1 found.2.1 found.2.2 first id).2.1 ≤ found.2.1 + 1 := by
  obtain ⟨ids, n, front⟩ := found
  obtain ⟨hf, ascending, before, after, mem⟩ := h
  dsimp only at *
  obtain ⟨le, above, below_⟩ := seek_spec ids id n
  rw [add]
  generalize seek ids id n = i at le above below_
  split
  · rename_i present
    refine ⟨⟨hf, ascending, before, after, fun x => ?_⟩, by dsimp only; omega⟩
    rw [mem]
    refine ⟨.inl, fun h => h.elim (fun h => h) ?_⟩
    rintro rfl
    exact (mem x).1 ⟨i - 1, by omega, present.2⟩
  · rename_i absent
    have shift (k : Nat) : put ids n i id k =
        if k = i then id else if i < k ∧ k ≤ n then ids (k - 1) else ids k :=
      up_apply ids i n id k le
    have small (k : Nat) (hk : k < i) : ids k < id := by
      have last := below_ (by omega)
      by_cases eq : k = i - 1
      · subst eq; omega
      · have := ascending k (i - 1) (by omega) (by omega); omega
    have place : (id < first → i ≤ front) ∧ (last < id → front ≤ i) := by
      constructor
      · intro lt
        false_or_by_contra
        have := small (i - 1) (by omega)
        have := after (i - 1) (by omega) (by omega)
        omega
      · intro lt
        false_or_by_contra
        have := above i (Nat.le_refl _) (by omega)
        have := before i (by omega)
        omega
    refine ⟨⟨?_, fun j k hjk hk => ?_, fun k hk => ?_, fun k hk lt => ?_, fun x => ?_⟩, ?_⟩
    · dsimp only; split <;> omega
    · dsimp only at hk ⊢
      rw [shift, shift]
      by_cases hj : j < i
      · rw [if_neg (show ¬j = i by omega), if_neg (show ¬(i < j ∧ j ≤ n) by omega)]
        by_cases hk' : k < i
        · rw [if_neg (show ¬k = i by omega), if_neg (show ¬(i < k ∧ k ≤ n) by omega)]
          exact ascending j k hjk (by omega)
        · by_cases eq : k = i
          · rw [if_pos eq]; exact small j hj
          · rw [if_neg eq, if_pos (by omega)]; exact ascending j (k - 1) (by omega) (by omega)
      · rw [if_neg (show ¬k = i by omega), if_pos (show i < k ∧ k ≤ n by omega)]
        by_cases eq : j = i
        · rw [if_pos eq]; exact above (k - 1) (by omega) (by omega)
        · rw [if_neg eq, if_pos (by omega)]
          exact ascending (j - 1) (k - 1) (by omega) (by omega)
    · dsimp only at hk ⊢
      rw [shift]
      by_cases eq : k = i
      · rw [if_pos eq]; split at hk <;> omega
      · rw [if_neg eq]
        split
        · exact before (k - 1) (by split at hk <;> omega)
        · exact before k (by split at hk <;> omega)
    · dsimp only at hk lt ⊢
      rw [shift]
      by_cases eq : k = i
      · rw [if_pos eq]; split at hk <;> omega
      · rw [if_neg eq]
        split
        · exact after (k - 1) (by split at hk <;> omega) (by omega)
        · exact after k (by split at hk <;> omega) (by omega)
    · dsimp only
      rw [← mem]
      constructor
      · rintro ⟨k, hk, eq⟩
        rw [shift] at eq
        split at eq
        · exact .inr eq.symm
        · split at eq
          · exact .inl ⟨k - 1, by omega, eq⟩
          · exact .inl ⟨k, by omega, eq⟩
      · rintro (⟨k, hk, eq⟩ | rfl)
        · by_cases low : k < i
          · exact ⟨k, by omega, by rw [shift, if_neg (by omega), if_neg (by omega)]; exact eq⟩
          · exact ⟨k + 1, by omega, by
              rw [shift, if_neg (by omega), if_pos (by omega), Nat.add_sub_cancel]; exact eq⟩
        · exact ⟨i, by omega, by rw [shift, if_pos rfl]⟩
    · exact Nat.le_refl _

theorem select_chosen (f : State) (values : Interval) (first last : Nat) (ids : Words)
    (range : first ≤ last + 1) (n : Nat) :
    Chosen first last (fun id => Listed f values n id ∧ (id < first ∨ last < id))
        (select f values.lo values.hi first last ids n) ∧
      (select f values.lo values.hi first last ids n).2.1 ≤ n := by
  induction n with
  | zero =>
    refine ⟨⟨Nat.le_refl _, by simp [select], by simp [select], by simp [select], fun id => ?_⟩,
      Nat.le_refl _⟩
    simp [select, Listed]
  | succ n ih =>
    obtain ⟨chosen, size⟩ := ih
    have step (id : Nat) : Listed f values (n + 1) id ↔ Listed f values n id ∨
        (values.lo ≤ f.points n ∧ f.points n ≤ values.hi ∧ f.owners n = id) := by
      constructor
      · rintro ⟨k, hk, h⟩
        by_cases last : k = n
        · subst last; exact .inr h
        · exact .inl ⟨k, by omega, h⟩
      · rintro (⟨k, hk, h⟩ | h)
        · exact ⟨k, by omega, h⟩
        · exact ⟨n, by omega, h⟩
    rw [select]
    split
    · rename_i take
      obtain ⟨more, grown⟩ := add_chosen chosen range (id := f.owners n) (by omega)
      refine ⟨{ more with mem := fun id => ?_ }, by omega⟩
      rw [more.mem, step]
      constructor
      · rintro (h | rfl)
        · exact ⟨.inl h.1, h.2⟩
        · exact ⟨.inr ⟨take.1, take.2.1, rfl⟩, by omega⟩
      · rintro ⟨h | h, out⟩
        · exact .inl ⟨h, out⟩
        · exact .inr h.2.2.symm
    · rename_i skip
      refine ⟨{ chosen with mem := fun id => ?_ }, by omega⟩
      rw [chosen.mem, step]
      constructor
      · rintro h; exact ⟨.inl h.1, h.2⟩
      · rintro ⟨h | h, out⟩
        · exact ⟨h, out⟩
        · exact absurd ⟨h.1, h.2.1, by omega⟩ skip

/-! The iterator. -/

def singles (ids : Words) (start n : Nat) : List Interval :=
  (List.range' start n).map fun k => point (ids k)

theorem drain_rest (ids : Words) (front count next n : Nat) (h : count < next + n) :
    Cursor.drain n ⟨ids, next, front, count, none⟩ = singles ids next (count - next) := by
  induction n generalizing next with
  | zero => rw [show count - next = 0 by omega]; rfl
  | succ n ih =>
    rw [Cursor.drain, Cursor.step]
    by_cases more : next < count
    · simp only [Option.isSome_none, Bool.false_eq_true, and_false, if_false, if_pos more]
      rw [ih (next + 1) (by omega), singles, singles,
        show count - next = count - (next + 1) + 1 by omega, List.range'_succ, List.map_cons]
    · simp only [Option.isSome_none, Bool.false_eq_true, and_false, if_false, if_neg more]
      rw [show count - next = 0 by omega]; rfl

theorem drain_all (ids : Words) (front count next n : Nat) (main : Interval) (hf : next ≤ front)
    (hc : front ≤ count) (h : count + 1 < next + n) :
    Cursor.drain n ⟨ids, next, front, count, some main⟩ =
      singles ids next (front - next) ++ main :: singles ids front (count - front) := by
  induction n generalizing next with
  | zero => omega
  | succ n ih =>
    rw [Cursor.drain, Cursor.step]
    by_cases here : next = front
    · subst here
      simp only [Option.isSome_some, and_self, if_true, Option.map_some]
      rw [drain_rest _ _ _ _ _ (by omega), Nat.sub_self]; rfl
    · simp only [here, false_and, if_false, if_pos (show next < count by omega)]
      rw [ih (next + 1) (by omega) (by omega), show front - next = front - (next + 1) + 1 by omega]
      simp only [singles, List.range'_succ, List.map_cons, List.cons_append]

theorem mem_singles {ids : Words} {start n : Nat} {r : Interval} :
    r ∈ singles ids start n ↔ ∃ k, start ≤ k ∧ k < start + n ∧ r = point (ids k) := by
  simp only [singles, List.mem_map, List.mem_range'_1]
  constructor
  · rintro ⟨k, ⟨a, b⟩, rfl⟩; exact ⟨k, a, b, rfl⟩
  · rintro ⟨k, a, b, rfl⟩; exact ⟨k, ⟨a, b⟩, rfl⟩

theorem singles_ascending {ids : Words} {start n : Nat}
    (h : ∀ i j, i < j → j < start + n → ids i < ids j) :
    (singles ids start n).Pairwise fun a b => a.hi < b.lo := by
  rw [singles, List.pairwise_map]
  refine List.Pairwise.imp_of_mem ?_ (List.pairwise_lt_range' (s := start) (n := n))
  intro i j _ hj lt
  exact h i j lt (List.mem_range'_1.1 hj).2

/-- What a list of windows must be: ascending, disjoint, and exactly the main
interval with the matching exceptions outside it. -/
structure Exact (f : State) (values : Interval) (main : Option Interval)
    (windows : List Interval) : Prop where
  ascending : windows.Pairwise fun a b => a.hi < b.lo
  mem : ∀ r, r ∈ windows ↔
    main = some r ∨ ∃ id, r = point id ∧ Listed f values f.exceptions id ∧ Outside main id

/-- Returning before the call when there are no exceptions leaves the result
of the generated function unchanged. -/
theorem cursor_eq {f : State} (h : Valid f) (values : Interval) (main : Option Interval)
    (ids : Words) : f.cursor values main ids =
      let outer := main.getD ⟨1, 0⟩
      let found := windows f values.lo values.hi outer.lo outer.hi ids
      ⟨found.1, 0, found.2.2, found.2.1, main⟩ := by
  have cap := h.exceptions
  rw [State.cursor]
  by_cases none : f.exceptions = 0
  · simp only [windows, none, if_true, select]
    rfl
  · simp only [none, if_false]

/-- The windows are exact, whatever the lent buffer holds. -/
theorem cursor_exact {f : State} (h : Valid f) (values : Interval) (main : Option Interval)
    (upright : ∀ m, main = some m → m.lo ≤ m.hi) (ids : Words) :
    Exact f values main ((f.cursor values main ids).drain 18) := by
  have cap := h.exceptions
  rw [cursor_eq h]
  dsimp only
  rw [windows, if_neg (by omega)]
  have range : (main.getD ⟨1, 0⟩).lo ≤ (main.getD ⟨1, 0⟩).hi + 1 := by
    cases main with
    | none => simp
    | some m => have := upright m rfl; simp only [Option.getD_some]; omega
  obtain ⟨chosen, size⟩ := select_chosen f values _ _ ids range f.exceptions
  generalize select f values.lo values.hi (main.getD ⟨1, 0⟩).lo (main.getD ⟨1, 0⟩).hi ids
    f.exceptions = found at chosen size
  obtain ⟨ids, count, front⟩ := found
  obtain ⟨hf, ascending, before, after, mem⟩ := chosen
  dsimp only at *
  have outside (id : Nat) : (id < (main.getD ⟨1, 0⟩).lo ∨ (main.getD ⟨1, 0⟩).hi < id) ↔
      Outside main id := by
    cases main with
    | none => simp only [Outside, Option.getD_none]; exact ⟨fun _ _ hm => by simp at hm, fun _ => by omega⟩
    | some m => simp [Outside]
  have single (r : Interval) : (∃ k, k < count ∧ r = point (ids k)) ↔
      ∃ id, r = point id ∧ Listed f values f.exceptions id ∧ Outside main id := by
    constructor
    · rintro ⟨k, hk, rfl⟩
      have := (mem (ids k)).1 ⟨k, hk, rfl⟩
      exact ⟨ids k, rfl, this.1, (outside _).1 this.2⟩
    · rintro ⟨id, rfl, listed, out⟩
      obtain ⟨k, hk, rfl⟩ := (mem id).2 ⟨listed, (outside _).2 out⟩
      exact ⟨k, hk, rfl⟩
  cases main with
  | none =>
    rw [drain_rest _ _ _ _ _ (by omega)]
    refine ⟨singles_ascending fun i j lt hj => ascending i j lt (by omega), fun r => ?_⟩
    rw [mem_singles, ← single]
    constructor
    · rintro ⟨k, _, hk, eq⟩; exact .inr ⟨k, by omega, eq⟩
    · rintro (h | ⟨k, hk, eq⟩)
      · cases h
      · exact ⟨k, by omega, by omega, eq⟩
  | some m =>
    have up := upright m rfl
    simp only [Option.getD_some] at before after
    rw [drain_all _ _ _ _ _ _ (by omega) hf (by omega)]
    refine ⟨?_, fun r => ?_⟩
    · rw [List.pairwise_append, List.pairwise_cons]
      refine ⟨singles_ascending fun i j lt hj => ascending i j lt (by omega),
        ⟨fun r hr => ?_, singles_ascending fun i j lt hj => ascending i j lt (by omega)⟩,
        fun r hr s hs => ?_⟩
      · obtain ⟨k, a, b, rfl⟩ := mem_singles.1 hr
        exact after k a (by omega)
      · obtain ⟨k, a, b, rfl⟩ := mem_singles.1 hr
        have low := before k (by omega)
        rcases List.mem_cons.1 hs with rfl | hs
        · exact low
        · obtain ⟨j, c, d, rfl⟩ := mem_singles.1 hs
          exact ascending k j (by omega) (by omega)
    · rw [List.mem_append, List.mem_cons, mem_singles, mem_singles, ← single, Option.some.injEq]
      constructor
      · rintro (⟨k, _, hk, eq⟩ | rfl | ⟨k, _, hk, eq⟩)
        · exact .inr ⟨k, by omega, eq⟩
        · exact .inl rfl
        · exact .inr ⟨k, by omega, eq⟩
      · rintro (rfl | ⟨k, hk, eq⟩)
        · exact .inr (.inl rfl)
        · by_cases low : k < front
          · exact .inl ⟨k, by omega, by omega, eq⟩
          · exact .inr (.inr ⟨k, by omega, by omega, eq⟩)

theorem windows_exact {f : State} (h : Valid f) (values : Interval) (main : Option Interval)
    (upright : ∀ m, main = some m → m.lo ≤ m.hi) :
    Exact f values main (f.windows values main) :=
  cursor_exact h values main upright _

/-! The windows of the Rust implementation. -/

theorem distance_zero {r : Interval} (up : r.lo ≤ r.hi) (id : Nat) :
    Reference.distance r id = 0 ↔ r.lo ≤ id ∧ id ≤ r.hi := by
  simp only [Reference.distance, if_neg (show ¬r.lo > r.hi by omega)]
  grind

theorem gather_spec (values : Interval) (pairs : List (Nat × Nat)) (all : List Interval)
    (up : ∀ a ∈ all, a.lo ≤ a.hi) (distinct : all.Pairwise fun a b => a.lo ≠ b.lo) :
    (∀ r, r ∈ Reference.gather values all pairs ↔ r ∈ all ∨ ∃ id, r = point id ∧
        (∃ v, (v, id) ∈ pairs ∧ values.lo ≤ v ∧ v ≤ values.hi) ∧
          ∀ a ∈ all, id < a.lo ∨ a.hi < id) ∧
      (Reference.gather values all pairs).Pairwise (fun a b => a.lo ≠ b.lo) ∧
      (Reference.gather values all pairs).length ≤ all.length + pairs.length := by
  induction pairs generalizing all with
  | nil => simp [Reference.gather, distinct]
  | cons p pairs ih =>
    obtain ⟨v, id⟩ := p
    have inside : Reference.overlaps values (point v) = true ↔ values.lo ≤ v ∧ v ≤ values.hi := by
      simp only [Reference.overlaps, point, decide_eq_true_eq]; omega
    have clear : (!all.any fun r => Reference.distance r id == 0) = true ↔
        ∀ a ∈ all, id < a.lo ∨ a.hi < id := by
      simp only [Bool.not_eq_true', List.any_eq_false, beq_iff_eq]
      refine forall_congr' fun a => forall_congr' fun ha => ?_
      rw [distance_zero (up a ha)]; omega
    rw [Reference.gather]
    split
    · rename_i take
      rw [Bool.and_eq_true, inside, clear] at take
      obtain ⟨mem, dist, size⟩ := ih (all ++ [point id])
        (fun a ha => by
          rcases List.mem_append.1 ha with ha | ha
          · exact up a ha
          · rw [List.mem_singleton.1 ha]; exact Nat.le_refl _)
        (by
          rw [List.pairwise_append]
          refine ⟨distinct, by simp, fun a ha b hb => ?_⟩
          rw [List.mem_singleton.1 hb]
          have := take.2 a ha
          have := up a ha
          simp only [point]; omega)
      refine ⟨fun r => ?_, dist, by
        simp only [List.length_append, List.length_cons, List.length_nil] at size ⊢; omega⟩
      rw [mem]
      constructor
      · rintro (hr | ⟨n, rfl, ⟨w, hw, a, b⟩, out⟩)
        · rcases List.mem_append.1 hr with hr | hr
          · exact .inl hr
          · exact .inr ⟨id, List.mem_singleton.1 hr, ⟨v, by simp, take.1⟩, take.2⟩
        · exact .inr ⟨n, rfl, ⟨w, by simp [hw], a, b⟩, fun a ha => out a (by simp [ha])⟩
      · rintro (hr | ⟨n, rfl, ⟨w, hw, a, b⟩, out⟩)
        · exact .inl (by simp [hr])
        · by_cases same : n = id
          · subst same; exact .inl (by simp)
          · rcases List.mem_cons.1 hw with hw | hw
            · exact absurd (congrArg Prod.snd hw) same
            · refine .inr ⟨n, rfl, ⟨w, hw, a, b⟩, fun a ha => ?_⟩
              rcases List.mem_append.1 ha with ha | ha
              · exact out a ha
              · rw [List.mem_singleton.1 ha]; simp only [point]; omega
    · rename_i skip
      rw [Bool.and_eq_true, inside, clear] at skip
      obtain ⟨mem, dist, size⟩ := ih all up distinct
      refine ⟨fun r => ?_, dist, by simp only [List.length_cons]; omega⟩
      rw [mem]
      constructor
      · rintro (hr | ⟨n, rfl, ⟨w, hw, a, b⟩, out⟩)
        · exact .inl hr
        · exact .inr ⟨n, rfl, ⟨w, by simp [hw], a, b⟩, out⟩
      · rintro (hr | ⟨n, rfl, ⟨w, hw, a, b⟩, out⟩)
        · exact .inl hr
        · rcases List.mem_cons.1 hw with hw | hw
          · cases hw; exact absurd ⟨⟨a, b⟩, out⟩ skip
          · exact .inr ⟨n, rfl, ⟨w, hw, a, b⟩, out⟩

theorem listed_view (f : State) (values : Interval) (id : Nat) :
    (∃ v, (v, id) ∈ (view f).exceptions ∧ values.lo ≤ v ∧ v ≤ values.hi) ↔
      Listed f values f.exceptions id := by
  simp only [view, List.mem_map, List.mem_range, Prod.mk.injEq, Listed]
  constructor
  · rintro ⟨_, ⟨k, hk, rfl, rfl⟩, a, b⟩; exact ⟨k, hk, a, b, rfl⟩
  · rintro ⟨k, hk, a, b, rfl⟩; exact ⟨_, ⟨k, hk, rfl, rfl⟩, a, b⟩

/-- Ascending lists with the same members are equal. -/
theorem ascending_unique {xs ys : List Interval} (hx : xs.Pairwise fun a b => a.lo < b.lo)
    (hy : ys.Pairwise fun a b => a.lo < b.lo) (mem : ∀ r, r ∈ xs ↔ r ∈ ys) : xs = ys := by
  induction xs generalizing ys with
  | nil =>
    cases ys with
    | nil => rfl
    | cons y ys => exact absurd ((mem y).2 (by simp)) (by simp)
  | cons x xs ih =>
    cases ys with
    | nil => exact absurd ((mem x).1 (by simp)) (by simp)
    | cons y ys =>
      rw [List.pairwise_cons] at hx hy
      have same : x = y := by
        rcases List.mem_cons.1 ((mem x).1 (by simp)) with h | h
        · exact h
        · rcases List.mem_cons.1 ((mem y).2 (by simp)) with h' | h'
          · exact h'.symm
          · have := hy.1 x h; have := hx.1 y h'; omega
      subst same
      congr 1
      refine ih hx.2 hy.2 fun r => ?_
      have := mem r
      simp only [List.mem_cons] at this
      constructor
      · intro hr
        rcases this.1 (.inr hr) with rfl | h
        · have := hx.1 r hr; omega
        · exact h
      · intro hr
        rcases this.2 (.inr hr) with rfl | h
        · have := hy.1 r hr; omega
        · exact h

/-- Every sort by the lower end returns the windows of the flat state. -/
theorem windows_unique {f : State} (h : Valid f) {values : Interval} {main : Option Interval}
    (upright : ∀ m, main = some m → m.lo ≤ m.hi) {sorted : List Interval}
    (perm : sorted.Perm (Reference.gather values main.toList (view f).exceptions))
    (order : sorted.Pairwise fun a b => a.lo ≤ b.lo) : sorted = f.windows values main := by
  have exact_ := windows_exact h values main upright
  obtain ⟨mem, distinct, _⟩ := gather_spec values (view f).exceptions main.toList
    (fun a ha => upright a (by simpa using ha)) (by cases main <;> simp)
  have flatUp : ∀ r ∈ f.windows values main, r.lo ≤ r.hi := by
    intro r hr
    rcases (exact_.mem r).1 hr with h | ⟨id, rfl, _⟩
    · exact upright r h
    · exact Nat.le_refl _
  refine ascending_unique ?_ ?_ fun r => ?_
  · have distinct := (perm.pairwise_iff fun h => Ne.symm h).2 distinct
    exact (order.and distinct).imp fun h => by omega
  · refine exact_.ascending.imp_of_mem fun ha _ lt => ?_
    have := flatUp _ ha; omega
  · rw [perm.mem_iff, mem, exact_.mem]
    simp only [listed_view, Option.mem_toList, Outside]

theorem windows_eq {f : State} (h : Valid f) {values : Interval} {main : Option Interval}
    (upright : ∀ m, main = some m → m.lo ≤ m.hi) :
    f.windows values main = Reference.windows (view f) values main := by
  symm
  refine windows_unique h upright (List.mergeSort_perm _ _) ?_
  refine (List.pairwise_mergeSort ?_ ?_ _).imp fun h => by simpa using h
  · intro a b c; simp only [decide_eq_true_eq]; omega
  · intro a b; simp only [Bool.or_eq_true, decide_eq_true_eq]; omega

/-! Soundness of a scan over the windows. -/

def Within (r : Interval) (x : Nat) : Prop := r.lo ≤ x ∧ x ≤ r.hi

theorem predict_upright {f : State} {values m : Interval} (h : f.predict values = some m) :
    m.lo ≤ m.hi := by
  simp only [State.predict] at h
  split at h
  · obtain rfl := Option.some.inj h; assumption
  · cases h

/-- A held pair with its value in the range has its ID in some window. -/
theorem windows_hold {f : State} (h : Valid f) {values : Interval} (hlo : values.lo ≤ maxWord)
    {x id : Nat} (held : Held f x id) (inside : Within values x) :
    ∃ w ∈ f.windows values (f.predict values), Within w id := by
  have exact_ := windows_exact h values (f.predict values) fun m => predict_upright
  have pred := predict_exact h hlo
  obtain ⟨a, b⟩ := inside
  rcases held with ⟨k, hk, v0, v1, i0, i1⟩ | ⟨k, hk, rfl, rfl⟩
  · have meets : Meets f values.lo values.hi k := ⟨by omega, hk, by omega, by omega⟩
    cases hm : f.predict values with
    | none => rw [hm] at pred; exact absurd meets (pred k)
    | some m =>
      rw [hm] at pred exact_
      have := pred.1 k meets
      exact ⟨m, (exact_.mem m).2 (.inl rfl), by omega, by omega⟩
  · by_cases out : Outside (f.predict values) (f.owners k)
    · exact ⟨point (f.owners k), (exact_.mem _).2 (.inr ⟨_, rfl, ⟨k, hk, a, b, rfl⟩, out⟩),
        Nat.le_refl _, Nat.le_refl _⟩
    · have : ∃ m, f.predict values = some m ∧ Within m (f.owners k) := by
        false_or_by_contra
        rename_i no
        refine out fun m hm => ?_
        false_or_by_contra
        exact no ⟨m, hm, by simp only [Within]; omega⟩
      obtain ⟨m, hm, within⟩ := this
      exact ⟨m, (exact_.mem m).2 (.inl hm), within⟩

/-- Skipping every ID outside the windows loses no fitted match. -/
theorem scan_sound {pairs : Pairs} (h : Fits pairs) {values : Interval}
    (hlo : values.lo ≤ maxWord) :
    ∀ p ∈ pairs, Within values p.1 →
      ∃ w ∈ (run pairs).windows values ((run pairs).predict values), Within w p.2 :=
  fun p hp inside => windows_hold (run_valid h) hlo (coverage h p hp) inside

/-- After any sequence of fits both implementations give the same windows. -/
theorem scan_eq {pairs : Pairs} (h : Fits pairs) {values : Interval} (hlo : values.lo ≤ maxWord) :
    (run pairs).predict values = Reference.predict (runReference pairs) values ∧
      (run pairs).windows values ((run pairs).predict values) =
        Reference.windows (runReference pairs) values
          (Reference.predict (runReference pairs) values) := by
  have eq := predict_eq (run_valid h) hlo
  rw [← run_eq h]
  exact ⟨eq, by rw [← eq]; exact windows_eq (run_valid h) fun m => predict_upright⟩

/-! Ranges, admission and preference. -/

/-- Parsed numbers are unsigned 32-bit words. -/
def Numbers (number : α → Option Nat) : Prop := ∀ v n, number v = some n → n ≤ maxWord

def Above (number : α → Option Nat) (x : Nat) : Bound α → Prop
  | .unbounded => True
  | .included v => ∃ n, number v = some n ∧ n ≤ x
  | .excluded v => ∃ n, number v = some n ∧ n < x

def Below (number : α → Option Nat) (x : Nat) : Bound α → Prop
  | .unbounded => True
  | .included v => ∃ n, number v = some n ∧ x ≤ n
  | .excluded v => ∃ n, number v = some n ∧ x < n

/-- The number `x` passes the test. -/
def Passes (number : α → Option Nat) (x : Nat) : Test α → Prop
  | .eq v => number v = some x
  | .range lower upper => Above number x lower ∧ Below number x upper
  | .other => False

/-- The first value at or above a lower end, if there is one. -/
def startOf : End → Option Nat
  | .unbounded => some 0
  | .included x => some x
  | .excluded x => if x + 1 ≤ maxWord then some (x + 1) else none

/-- The last value at or below an upper end, if there is one. -/
def stopOf : End → Option Nat
  | .unbounded => some maxWord
  | .included x => some x
  | .excluded x => if 1 ≤ x then some (x - 1) else none

theorem ends_eq {lower : End} (h : ∀ x, lower = .excluded x → x ≤ maxWord) (upper : End) :
    ends lower upper =
      (startOf lower).bind fun lo => (stopOf upper).map fun hi => ⟨lo, hi⟩ := by
  have last : ∀ x, lower = .excluded x → (x + 1 ≤ maxWord ↔ x ≠ maxWord) :=
    fun x hx => by have := h x hx; omega
  cases lower <;> cases upper <;>
    simp only [ends, End.parts, domain, startOf, stopOf] <;> grind

theorem interval_eq {number : α → Option Nat} (h : Numbers number) (test : Test α) :
    interval number test = Reference.domain number test := by
  cases test with
  | eq v => rfl
  | other => rfl
  | range lower upper =>
    have lo : Reference.lowerEnd number lower = (bound number lower).bind startOf := by
      cases lower <;> simp only [Reference.lowerEnd, bound, startOf, Option.bind_some]
      · rename_i v; cases number v <;> rfl
      · rename_i v; cases number v <;> rfl
    have hi : Reference.upperEnd number upper = (bound number upper).bind stopOf := by
      cases upper <;> simp only [Reference.upperEnd, bound, stopOf, Option.bind_some]
      · rename_i v; cases number v <;> rfl
      · rename_i v; cases number v <;> rfl
    have words : ∀ e, bound number lower = some e → ∀ x, e = .excluded x → x ≤ maxWord := by
      intro e he x hx
      subst hx
      cases lower with
      | unbounded => cases he
      | included v => simp [bound] at he
      | excluded v =>
        simp only [bound, Option.map_eq_some_iff, End.excluded.injEq] at he
        obtain ⟨n, hn, rfl⟩ := he
        exact h v n hn
    simp only [Reference.domain, interval]
    rw [lo, hi]
    cases hl : bound number lower with
    | none => rfl
    | some l =>
      cases hu : bound number upper with
      | none => simp
      | some u => simp only [Option.bind_some]; exact ends_eq (words l hl) u

/-- The interval of a range test holds exactly the numbers that pass it. No
number passes a test without an interval. -/
theorem interval_exact {number : α → Option Nat} (h : Numbers number) (test : Test α) {x : Nat}
    (hx : x ≤ maxWord) :
    Passes number x test ↔ ∃ r, interval number test = some r ∧ Within r x := by
  rw [interval_eq h]
  cases test with
  | eq v =>
    simp only [Passes, Reference.domain, Option.map_eq_some_iff]
    constructor
    · intro eq; exact ⟨_, ⟨x, eq, rfl⟩, Nat.le_refl _, Nat.le_refl _⟩
    · rintro ⟨_, ⟨n, eq, rfl⟩, a, b⟩
      simp only [point] at a b
      rw [eq, show n = x by omega]
  | other => simp [Passes, Reference.domain]
  | range lower upper =>
    have low : Above number x lower ↔ ∃ n, Reference.lowerEnd number lower = some n ∧ n ≤ x := by
      cases lower with
      | unbounded => simp [Above, Reference.lowerEnd]
      | included v => simp [Above, Reference.lowerEnd]
      | excluded v =>
        simp only [Above, Reference.lowerEnd, Option.bind_eq_some_iff]
        constructor
        · rintro ⟨n, hn, lt⟩; exact ⟨n + 1, ⟨n, hn, by rw [if_pos (by omega)]⟩, lt⟩
        · rintro ⟨m, ⟨n, hn, eq⟩, le⟩
          split at eq
          · obtain rfl := Option.some.inj eq; exact ⟨n, hn, le⟩
          · cases eq
    have high : Below number x upper ↔ ∃ n, Reference.upperEnd number upper = some n ∧ x ≤ n := by
      cases upper with
      | unbounded =>
        simp only [Below, Reference.upperEnd, Option.some.injEq, exists_eq_left', true_iff]
        exact hx
      | included v => simp [Below, Reference.upperEnd]
      | excluded v =>
        simp only [Below, Reference.upperEnd, Option.bind_eq_some_iff]
        constructor
        · rintro ⟨n, hn, lt⟩
          exact ⟨n - 1, ⟨n, hn, by rw [if_pos (by omega)]⟩, by omega⟩
        · rintro ⟨m, ⟨n, hn, eq⟩, le⟩
          split at eq
          · obtain rfl := Option.some.inj eq; exact ⟨n, hn, by omega⟩
          · cases eq
    simp only [Passes, low, high, Reference.domain, Option.bind_eq_some_iff,
      Option.map_eq_some_iff, Within]
    constructor
    · rintro ⟨⟨a, ha, la⟩, b, hb, lb⟩; exact ⟨⟨a, b⟩, ⟨a, ha, b, hb, rfl⟩, la, lb⟩
    · rintro ⟨_, ⟨a, ha, b, hb, rfl⟩, la, lb⟩; exact ⟨⟨a, ha, la⟩, b, hb, lb⟩

theorem interval_words {number : α → Option Nat} (h : Numbers number) {test : Test α}
    {r : Interval} (eq : interval number test = some r) : r.lo ≤ maxWord ∧ r.hi ≤ maxWord := by
  rw [interval_eq h] at eq
  cases test with
  | eq v =>
    simp only [Reference.domain, Option.map_eq_some_iff] at eq
    obtain ⟨n, hn, rfl⟩ := eq
    exact ⟨h v n hn, h v n hn⟩
  | other => cases eq
  | range lower upper =>
    simp only [Reference.domain, Option.bind_eq_some_iff, Option.map_eq_some_iff] at eq
    obtain ⟨a, ha, b, hb, rfl⟩ := eq
    constructor
    · cases lower with
      | unbounded => obtain rfl := Option.some.inj ha; exact Nat.zero_le _
      | included v => exact h v a ha
      | excluded v =>
        simp only [Reference.lowerEnd, Option.bind_eq_some_iff] at ha
        obtain ⟨n, hn, eq⟩ := ha
        split at eq
        · obtain rfl := Option.some.inj eq; assumption
        · cases eq
    · cases upper with
      | unbounded => obtain rfl := Option.some.inj hb; exact Nat.le_refl _
      | included v => exact h v b hb
      | excluded v =>
        simp only [Reference.upperEnd, Option.bind_eq_some_iff] at hb
        obtain ⟨n, hn, eq⟩ := hb
        have := h v n hn
        split at eq
        · obtain rfl := Option.some.inj eq; dsimp only; omega
        · cases eq

theorem allowance_eq (rows cap : Nat) (extent : Interval) :
    allowance rows cap extent.lo extent.hi =
      if 256 ≤ rows ∧ rows ≤ cap then Reference.span extent / 2 + 1 else 0 := by
  simp only [allowance, Reference.span]
  by_cases h : 256 ≤ rows ∧ rows ≤ cap
  · rw [if_neg (by omega), if_pos h]
    split
    · rfl
    · rw [show extent.hi - extent.lo = 0 by omega]
  · rw [if_pos (by omega), if_neg h]

theorem prefer_eq (first last limit : Nat) :
    prefer first last limit = if last - first < limit then (1, last - first) else (0, limit) := by
  simp only [prefer]
  have : (if first ≤ last then last - first else 0) = last - first := by split <;> omega
  rw [this]
  by_cases h : last - first < limit
  · rw [if_neg (by omega), if_pos h]
  · rw [if_pos (by omega), if_neg h]

/-! The inlined functions on machine words. No addition or subtraction wraps. -/

theorem inline_allowance (rows cap : UInt64) (first last : UInt32) :
    (inlineAllowance rows cap first last).toNat =
      allowance rows.toNat cap.toNat first.toNat last.toNat := by
  have h := last.toNat_lt
  simp only [inlineAllowance, allowance, UInt64.lt_iff_toNat_lt, UInt32.le_iff_toNat_le, gt_iff_lt]
  rw [show (256 : UInt64).toNat = 256 from rfl]
  have reject : ((if rows.toNat < 256 then true else decide (cap.toNat < rows.toNat)) = true) ↔
      (rows.toNat < 256 ∨ cap.toNat < rows.toNat) := by split <;> simp [*]
  simp only [reject]
  split
  · rfl
  · split
    · rename_i le
      rw [UInt32.toNat_add, UInt32.toNat_div,
        UInt32.toNat_sub_of_le _ _ (UInt32.le_iff_toNat_le.2 le)]
      rw [show (2 : UInt32).toNat = 2 from rfl, show (1 : UInt32).toNat = 1 from rfl]; omega
    · rfl

theorem inline_prefer (first last limit : UInt32) :
    ((inlinePrefer first last limit).1.toNat, (inlinePrefer first last limit).2.toNat) =
      prefer first.toNat last.toNat limit.toNat := by
  have span : (if first ≤ last then last - first else 0).toNat =
      if first.toNat ≤ last.toNat then last.toNat - first.toNat else 0 := by
    simp only [UInt32.le_iff_toNat_le]
    split
    · rename_i le; exact UInt32.toNat_sub_of_le _ _ (UInt32.le_iff_toNat_le.2 le)
    · rfl
  simp only [inlinePrefer, prefer, ge_iff_le, ← span]
  by_cases wide : limit ≤ if first ≤ last then last - first else 0
  · rw [if_pos wide, if_pos (UInt32.le_iff_toNat_le.1 wide)]; rfl
  · rw [if_neg wide, if_neg fun h => wide (UInt32.le_iff_toNat_le.2 h)]; rfl

theorem inline_domain (lowerKind start upperKind stop lo hi : UInt32) :
    ((inlineDomain lowerKind start upperKind stop lo hi).1.toNat,
      (inlineDomain lowerKind start upperKind stop lo hi).2.1.toNat,
      (inlineDomain lowerKind start upperKind stop lo hi).2.2.toNat) =
      domain lowerKind.toNat start.toNat upperKind.toNat stop.toNat lo.toNat hi.toNat := by
  have hs := start.toNat_lt
  have eq (a b : UInt32) : a = b ↔ a.toNat = b.toNat := UInt32.toNat_inj.symm
  have a : (if lowerKind > 2 then true else decide (upperKind > 2)) = true ↔
      (lowerKind.toNat > 2 ∨ upperKind.toNat > 2) := by
    simp only [gt_iff_lt, UInt32.lt_iff_toNat_lt, UInt32.toNat_ofNat]; split <;> simp [*] <;> omega
  have b : (if lowerKind == 2 then start == 4294967295 else false) = true ↔
      (lowerKind.toNat = 2 ∧ start.toNat = maxWord) := by
    simp only [beq_iff_eq, eq, UInt32.toNat_ofNat]; split <;> simp_all
  have c : (if upperKind == 2 then stop == 0 else false) = true ↔
      (upperKind.toNat = 2 ∧ stop.toNat = 0) := by
    simp only [beq_iff_eq, eq, UInt32.toNat_ofNat]; split <;> simp_all
  simp only [inlineDomain, domain, a, b, c]
  split
  · rfl
  · split
    · rfl
    · split
      · rfl
      · rename_i kinds top zero
        refine Prod.ext rfl (Prod.ext ?_ ?_)
        · simp only [beq_iff_eq, eq, UInt32.toNat_ofNat]
          split
          · rfl
          · split
            · rfl
            · rw [UInt32.toNat_add]; simp only [UInt32.toNat_ofNat]
              have : maxWord = 4294967295 := rfl
              omega
        · simp only [beq_iff_eq, eq, UInt32.toNat_ofNat]
          split
          · rfl
          · split
            · rfl
            · rw [UInt32.toNat_sub_of_le _ _ (UInt32.le_iff_toNat_le.2 (by
                simp only [UInt32.toNat_ofNat]; omega))]
              rfl

/-! The planner. -/

def viewed (p : Prediction State) : Prediction Reference.Field :=
  ⟨view p.field, p.main, p.values⟩

theorem find_view (fields : List (String × State)) (path : String) :
    find (fields.map fun f => (f.1, view f.2)) path = (find fields path).map view := by
  simp only [find, List.find?_map, Option.map_map]
  rfl

theorem minByKey_cons (key : α → Nat) (x : α) (xs : List α) :
    Reference.minByKey key (x :: xs) =
      match Reference.minByKey key xs with
      | none => some x
      | some y => if key y < key x then some y else some x := by
  induction xs generalizing x with
  | nil => rfl
  | cons z zs ih =>
    have left := ih z
    have right := ih (if key z < key x then z else x)
    simp only [Reference.minByKey, List.foldl_cons] at left right ⊢
    rw [right, left]
    cases zs with
    | nil => simp only [List.foldl_nil]; split <;> rfl
    | cons w ws => dsimp only; grind

/-- One walk against the best prediction of the Rust planner: a narrower one
replaces the state, and any other leaves it. -/
inductive Walked (s : Best) : Best → Option (Prediction Reference.Field) → Prop where
  | none : Walked s s none
  | take (p : Prediction State) (narrow : Reference.width p < s.1) :
      Walked s (Reference.width p, some p) (some (viewed p))
  | keep (p : Prediction Reference.Field) (wide : s.1 ≤ Reference.width p) : Walked s s (some p)

theorem offer_eq (field : State) (values : Interval) (s : Best) :
    offer field values s =
      if Reference.width (⟨field, field.predict values, values⟩ : Prediction State) < s.1 then
        (Reference.width (⟨field, field.predict values, values⟩ : Prediction State),
          some ⟨field, field.predict values, values⟩)
      else s := by
  have width : Reference.width (⟨field, field.predict values, values⟩ : Prediction State) =
      ((field.predict values).getD (point 0)).hi - ((field.predict values).getD (point 0)).lo := by
    cases h : field.predict values <;> simp [Reference.width, Reference.span, point]
  simp only [offer, prefer_eq, width]
  split
  · rfl
  · rfl

theorem Walked.next {s t u : Best} {p : Option (Prediction Reference.Field)}
    {rest : List (Prediction Reference.Field)} (first : Walked s t p)
    (more : Walked t u (Reference.minByKey Reference.width rest)) :
    Walked s u (Reference.minByKey Reference.width (p.toList ++ rest)) := by
  cases first with
  | none => exact more
  | take p narrow =>
    rw [Option.toList_some, List.singleton_append, minByKey_cons]
    generalize Reference.minByKey Reference.width rest = q at more ⊢
    cases more with
    | none => exact .take p narrow
    | take q less =>
      have less : Reference.width q < Reference.width p := less
      dsimp only
      rw [if_pos (show Reference.width (viewed q) < Reference.width (viewed p) from less)]
      exact .take q (by omega)
    | keep q wide =>
      have wide : Reference.width p ≤ Reference.width q := wide
      have eq : Reference.width (viewed p) = Reference.width p := rfl
      dsimp only
      rw [if_neg (by omega)]
      exact .take p narrow
  | keep p wide =>
    rw [Option.toList_some, List.singleton_append, minByKey_cons]
    generalize Reference.minByKey Reference.width rest = q at more ⊢
    cases more with
    | none => exact .keep p wide
    | take q less =>
      have eq : Reference.width (viewed q) = Reference.width q := rfl
      dsimp only
      rw [if_pos (by omega)]
      exact .take q less
    | keep q wide' =>
      dsimp only
      split
      · exact .keep q wide'
      · exact .keep p wide

/-- Every field state was reached by fitting. -/
def Sound (fields : List (String × State)) : Prop := ∀ f ∈ fields, Valid f.2

theorem find_mem {fields : List (String × σ)} {path : String} {state : σ}
    (h : find fields path = some state) : (path, state) ∈ fields := by
  simp only [find, Option.map_eq_some_iff] at h
  obtain ⟨⟨name, _⟩, hf, rfl⟩ := h
  have := List.find?_some hf
  simp only [beq_iff_eq] at this
  subst this
  exact List.mem_of_find?_eq_some hf

mutual
theorem walk_eq {number : α → Option Nat} (hn : Numbers number) {fields : List (String × State)}
    (hf : Sound fields) (node : Node α) (s : Best) :
    Walked s (walk number fields node s)
      (Reference.choose number (fields.map fun f => (f.1, view f.2)) node) := by
  cases node with
  | leaf path test =>
    rw [walk, Reference.choose, ← interval_eq hn, find_view]
    cases hi : interval number test with
    | none => exact .none
    | some values =>
      cases hs : find fields path with
      | none => exact .none
      | some state =>
        have valid : Valid state := hf _ (find_mem hs)
        simp only [Option.bind_some, Option.map_some]
        rw [← predict_eq valid (interval_words hn hi).1, offer_eq]
        split
        · rename_i narrow; exact .take ⟨state, state.predict values, values⟩ narrow
        · rename_i wide
          exact .keep (viewed ⟨state, state.predict values, values⟩) (Nat.le_of_not_lt wide)
  | and nodes => rw [walk, Reference.choose]; exact walkAll_eq hn hf nodes s
  | other => rw [walk, Reference.choose]; exact .none
theorem walkAll_eq {number : α → Option Nat} (hn : Numbers number)
    {fields : List (String × State)} (hf : Sound fields) (nodes : List (Node α)) (s : Best) :
    Walked s (walkAll number fields nodes s)
      (Reference.minByKey Reference.width
        (Reference.chooseAll number (fields.map fun f => (f.1, view f.2)) nodes)) := by
  cases nodes with
  | nil => rw [walkAll, Reference.chooseAll]; exact .none
  | cons node nodes =>
    rw [walkAll, Reference.chooseAll]
    exact (walk_eq hn hf node s).next (walkAll_eq hn hf nodes _)
end

/-- Both planners make the same choice for every filter, budget and extent. -/
theorem plan_eq {number : α → Option Nat} (hn : Numbers number) {fields : List (String × State)}
    (hf : Sound fields) (rows cap : Nat) (extent : Interval) (node : Node α) :
    (plan number fields rows cap extent node).map viewed =
      Reference.plan number (fields.map fun f => (f.1, view f.2)) rows cap extent node := by
  rw [plan, Reference.plan, allowance_eq]
  by_cases admitted : 256 ≤ rows ∧ rows ≤ cap
  · rw [if_pos admitted, if_neg (by omega), if_neg (by omega)]
    have walked := walk_eq hn hf node (Reference.span extent / 2 + 1, none)
    generalize walk number fields node (Reference.span extent / 2 + 1, none) = t at walked
    generalize Reference.choose number (fields.map fun f => (f.1, view f.2)) node = p at walked
    cases walked with
    | none => rfl
    | take p narrow =>
      have narrow : Reference.width p < Reference.span extent / 2 + 1 := narrow
      have eq : Reference.width (viewed p) = Reference.width p := rfl
      simp only [Option.bind_some, Option.map_some]
      rw [if_neg (by omega)]
    | keep p wide =>
      have wide : Reference.span extent / 2 + 1 ≤ Reference.width p := wide
      simp only [Option.bind_some, Option.map_none]
      rw [if_pos (by omega)]
  · rw [if_neg admitted, if_pos rfl, if_pos admitted]; rfl

/-- A leaf that every document selected by the filter must pass. -/
inductive Required : Node α → String → Test α → Prop where
  | leaf (path : String) (test : Test α) : Required (.leaf path test) path test
  | and {nodes : List (Node α)} {node : Node α} {path : String} {test : Test α}
      (mem : node ∈ nodes) (inner : Required node path test) : Required (.and nodes) path test

/-- The prediction belongs to this leaf and its field. -/
structure Answers (number : α → Option Nat) (fields : List (String × State))
    (p : Prediction State) (path : String) (test : Test α) : Prop where
  values : interval number test = some p.values
  field : find fields path = some p.field
  main : p.main = p.field.predict p.values

mutual
theorem walk_from (number : α → Option Nat) (fields : List (String × State)) (node : Node α)
    (s : Best) : (walk number fields node s).2 = s.2 ∨ ∃ p path test,
      (walk number fields node s).2 = some p ∧ Required node path test ∧
        Answers number fields p path test := by
  cases node with
  | leaf path test =>
    rw [walk]
    split
    · rename_i values field hv hf
      rw [offer_eq]
      split
      · exact .inr ⟨_, path, test, rfl, .leaf path test, hv, hf, rfl⟩
      · exact .inl rfl
    · exact .inl rfl
  | and nodes =>
    rw [walk]
    rcases walkAll_from number fields nodes s with h | ⟨p, path, test, h, ⟨node, mem, inner⟩, a⟩
    · exact .inl h
    · exact .inr ⟨p, path, test, h, .and mem inner, a⟩
  | other => rw [walk]; exact .inl rfl
theorem walkAll_from (number : α → Option Nat) (fields : List (String × State))
    (nodes : List (Node α)) (s : Best) : (walkAll number fields nodes s).2 = s.2 ∨
      ∃ p path test, (walkAll number fields nodes s).2 = some p ∧
        (∃ node, node ∈ nodes ∧ Required node path test) ∧ Answers number fields p path test := by
  cases nodes with
  | nil => rw [walkAll]; exact .inl rfl
  | cons node nodes =>
    rw [walkAll]
    rcases walkAll_from number fields nodes (walk number fields node s) with
      h | ⟨p, path, test, h, ⟨inner, mem, need⟩, a⟩
    · rcases walk_from number fields node s with h' | ⟨p, path, test, h', need, a⟩
      · exact .inl (h.trans h')
      · exact .inr ⟨p, path, test, h.trans h', ⟨node, by simp, need⟩, a⟩
    · exact .inr ⟨p, path, test, h, ⟨inner, by simp [mem], need⟩, a⟩
end

/-- A plan comes from one required leaf whose field the model has fitted. -/
theorem plan_required {number : α → Option Nat} {fields : List (String × State)} {rows cap : Nat}
    {extent : Interval} {node : Node α} {p : Prediction State}
    (h : plan number fields rows cap extent node = some p) :
    ∃ path test, Required node path test ∧ Answers number fields p path test := by
  rw [plan] at h
  split at h
  · cases h
  · rcases walk_from number fields node (allowance rows cap extent.lo extent.hi, none) with
      h' | ⟨q, path, test, h', need, a⟩
    · rw [h'] at h; cases h
    · rw [h'] at h
      obtain rfl := Option.some.inj h
      exact ⟨path, test, need, a⟩

/-- The scan loses no match. Each field was fitted with its own stream. For
some leaf that the filter requires, every fitted value that passes the leaf has
its ID in a window of the plan. -/
theorem plan_sound {number : α → Option Nat} (hn : Numbers number)
    {streams : List (String × Pairs)} (fits : ∀ s ∈ streams, Fits s.2) {rows cap : Nat}
    {extent : Interval} {node : Node α} {p : Prediction State}
    (h : plan number (streams.map fun s => (s.1, run s.2)) rows cap extent node = some p) :
    ∃ path test pairs, Required node path test ∧ (path, pairs) ∈ streams ∧
      ∀ q ∈ pairs, Passes number q.1 test →
        ∃ w ∈ p.field.windows p.values p.main, Within w q.2 := by
  obtain ⟨path, test, need, values, field, main⟩ := plan_required h
  have mem := find_mem field
  simp only [List.mem_map, Prod.mk.injEq] at mem
  obtain ⟨⟨_, pairs⟩, hs, rfl, state⟩ := mem
  refine ⟨_, test, pairs, need, hs, fun q hq pass => ?_⟩
  have fit := fits _ hs
  obtain ⟨r, hr, inside⟩ := (interval_exact hn test (fit q hq).1).1 pass
  rw [values] at hr
  obtain rfl := Option.some.inj hr
  rw [main, ← state]
  exact scan_sound fit (interval_words hn values).1 q hq inside

/-! The stored words. -/

/-- The words of a state in the order of its C fields. -/
def image (f : State) : List Nat :=
  (List.range 64).map f.valueLo ++ (List.range 64).map f.valueHi ++ (List.range 64).map f.idLo ++
    (List.range 64).map f.idHi ++ (List.range 16).map f.points ++ (List.range 16).map f.owners ++
    [f.leaves, f.exceptions]

theorem image_bytes (f : State) : 4 * (image f).length = 1160 := by simp [image]

theorem image_words {f : State} (h : Valid f) : ∀ x ∈ image f, x ≤ maxWord := by
  have := h.leaves
  have := h.exceptions
  have max : maxWord = 4294967295 := rfl
  simp only [image, List.mem_append, List.mem_map, List.mem_cons, List.not_mem_nil, or_false]
  rintro x ((((((⟨k, _, rfl⟩ | ⟨k, _, rfl⟩) | ⟨k, _, rfl⟩) | ⟨k, _, rfl⟩) | ⟨k, _, rfl⟩) |
    ⟨k, _, rfl⟩) | rfl | rfl)
  · exact (h.leafWords k).1
  · exact (h.leafWords k).2.1
  · exact (h.leafWords k).2.2.1
  · exact (h.leafWords k).2.2.2
  · exact (h.exceptionWords k).1
  · exact (h.exceptionWords k).2
  · omega
  · omega

/-- The 290 words determine the leaves and exceptions. No fit has used a slot
beyond them, since `Valid` leaves every later slot at its first value. -/
theorem image_view {f g : State} (hf : Valid f) (h : image f = image g) :
    view f = view g := by
  have capF := hf.leaves
  have capE := hf.exceptions
  simp only [image] at h
  obtain ⟨h, lengths⟩ := List.append_inj h (by simp)
  obtain ⟨h, owners⟩ := List.append_inj h (by simp)
  obtain ⟨h, points⟩ := List.append_inj h (by simp)
  obtain ⟨h, idHi⟩ := List.append_inj h (by simp)
  obtain ⟨h, idLo⟩ := List.append_inj h (by simp)
  obtain ⟨valueLo, valueHi⟩ := List.append_inj h (by simp)
  simp only [List.map_inj_left, List.mem_range] at owners points idHi idLo valueHi valueLo
  simp only [List.cons.injEq, and_true] at lengths
  simp only [view, ← lengths.1, ← lengths.2, Reference.Field.mk.injEq]
  constructor
  · refine List.map_congr_left fun k hk => ?_
    rw [List.mem_range] at hk
    simp only [leafOf, valueLo k (by omega), valueHi k (by omega), idLo k (by omega),
      idHi k (by omega)]
  · refine List.map_congr_left fun k hk => ?_
    rw [List.mem_range] at hk
    rw [points k (by omega), owners k (by omega)]

end Kasumi.LearnedField
