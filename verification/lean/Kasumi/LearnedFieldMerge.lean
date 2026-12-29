import Kasumi.LearnedFieldSource

/-! The array loops of the Makoto field package. Its choice of the leaves to
merge is the first of the cheapest neighbors, as if the new leaf were stored. -/

namespace Kasumi.LearnedField
open Source

/-! Loops over the arrays. -/

theorem rise_apply (n start : Nat) (a : Words) (k : Nat) :
    rise n start a k = if start < k ∧ k ≤ start + n then a (k - 1) else a k := by
  induction n generalizing a with
  | zero => rw [rise, if_neg (by omega)]
  | succ n ih =>
    rw [rise, ih]
    simp only [write]
    grind

theorem sink_apply (n start : Nat) (a : Words) (k : Nat) :
    sink n start a k = if start ≤ k ∧ k < start + n then a (k + 1) else a k := by
  induction n generalizing a start with
  | zero => rw [sink, if_neg (by omega)]
  | succ n ih =>
    rw [sink, ih]
    simp only [write]
    grind

theorem up_apply (a : Words) (start stop x k : Nat) (h : start ≤ stop) :
    up a start stop x k =
      if k = start then x else if start < k ∧ k ≤ stop then a (k - 1) else a k := by
  rw [up, write, rise_apply, Nat.add_sub_cancel' h]

theorem down_apply (a : Words) (start stop x k : Nat) (h : start ≤ stop) :
    down a start stop x k =
      if k = stop then x else if start ≤ k ∧ k < stop then a (k + 1) else a k := by
  rw [down, write, sink_apply, Nat.add_sub_cancel' h]

/-- `a` without entry `cut + 1`, and with `joint` for entry `cut`. -/
def glue (a : Words) (cut joint : Nat) : Words :=
  fun k => if k = cut then joint else if k < cut then a k else a (k + 1)

theorem join_eq (a : Words) (i x cut joint : Nat) :
    join a i x cut joint = glue (pick a i x) cut joint := by
  funext k
  simp only [join, write, glue]
  by_cases h : k = cut
  · rw [if_pos h, if_pos h]
  · rw [if_neg h, if_neg h]
    by_cases left : cut + 1 < i
    · rw [if_pos left, down_apply _ _ _ _ _ (by omega)]
      simp only [pick]
      grind
    · rw [if_neg left]
      by_cases right : cut > i
      · rw [if_pos right, up_apply _ _ _ _ _ (by omega)]
        simp only [pick]
        grind
      · rw [if_neg right]
        simp only [pick]
        grind

theorem up_eq (a : Words) (i n x : Nat) (h : i ≤ n) (spare : ∀ k, n ≤ k → a k = a n) :
    up a i n x = pick a i x := by
  funext k
  rw [up_apply _ _ _ _ _ h]
  simp only [pick]
  by_cases past : n < k
  · rw [if_neg (by omega), if_neg (by omega), if_neg (by omega), if_neg (by omega),
      spare k (by omega), spare (k - 1) (by omega)]
  · grind

/-! Searches. -/

theorem below_spec (a : Words) (rising : ∀ i j, i ≤ j → a i ≤ a j) (x n : Nat) :
    below a x n ≤ n ∧ (∀ k, k < below a x n → a k < x) ∧
      ∀ k, below a x n ≤ k → k < n → x ≤ a k := by
  induction n with
  | zero => simp [below]
  | succ n ih =>
    obtain ⟨le, small, large⟩ := ih
    rw [below]
    split
    · rename_i h
      have all : below a x n = n := by
        false_or_by_contra
        have := large _ (Nat.le_refl _) (by omega)
        have := rising (below a x n) n le
        omega
      rw [all]
      refine ⟨Nat.le_refl _, fun k hk => ?_, fun k _ _ => by omega⟩
      have := rising k n (by omega)
      omega
    · refine ⟨by omega, small, fun k _ hk => ?_⟩
      by_cases last : k = n
      · subst last; omega
      · exact large k (by omega) (by omega)

theorem reached_below (a : Words) (x n : Nat) : reached a x n = below a (x + 1) n := by
  induction n with
  | zero => rfl
  | succ n ih => simp only [reached, below, ih, Nat.lt_succ_iff]

theorem least_spec (a : Words) (n : Nat) (words : ∀ k, k < n → a k ≤ maxWord) :
    (∀ k, k < n → least a n ≤ a k) ∧ (0 < n → ∃ k, k < n ∧ a k = least a n) ∧
      least a n ≤ maxWord := by
  induction n with
  | zero => simp [least]
  | succ n ih =>
    obtain ⟨low, attained, word⟩ := ih fun k hk => words k (by omega)
    have last := words n (by omega)
    rw [least]
    split
    · refine ⟨fun k hk => ?_, fun _ => ⟨n, by omega, rfl⟩, by omega⟩
      by_cases h : k = n
      · subst h; omega
      · have := low k (by omega); omega
    · refine ⟨fun k hk => ?_, fun _ => ?_, word⟩
      · by_cases h : k = n
        · subst h; omega
        · exact low k (by omega)
      · by_cases h : 0 < n
        · obtain ⟨k, hk, eq⟩ := attained h
          exact ⟨k, by omega, eq⟩
        · obtain rfl : n = 0 := by omega
          exact ⟨0, by omega, by simp only [least] at *; omega⟩

theorem firstFrom_spec (a : Words) (x n k : Nat) :
    k ≤ firstFrom a x n k ∧ firstFrom a x n k ≤ k + n ∧
      (firstFrom a x n k < k + n → a (firstFrom a x n k) = x) ∧
      ∀ j, k ≤ j → j < firstFrom a x n k → a j ≠ x := by
  induction n generalizing k with
  | zero => simp only [firstFrom]; exact ⟨by omega, by omega, by omega, by omega⟩
  | succ n ih =>
    rw [firstFrom]
    split
    · rename_i h; exact ⟨by omega, by omega, fun _ => h, by omega⟩
    · rename_i h
      obtain ⟨low, high, hit, miss⟩ := ih (k + 1)
      refine ⟨by omega, by omega, fun _ => hit (by omega), fun j hj hlt => ?_⟩
      by_cases eq : j = k
      · subst eq; exact h
      · exact miss j (by omega) hlt

/-- The first of the smallest values among the first `n`. -/
structure First (key : Nat → Nat) (n c : Nat) : Prop where
  inside : c < n
  least : ∀ k, k < n → key c ≤ key k
  first : ∀ k, k < c → key c < key k

theorem First.unique {key : Nat → Nat} {n c d : Nat} (hc : First key n c) (hd : First key n d) :
    c = d := by
  have := hc.least d hd.inside
  have := hd.least c hc.inside
  rcases Nat.lt_trichotomy c d with h | h | h
  · have := hd.first c h; omega
  · exact h
  · have := hc.first d h; omega

theorem lowest_first (a : Words) (n : Nat) (pos : 0 < n) (words : ∀ k, k < n → a k ≤ maxWord) :
    First a n (lowest a n) := by
  obtain ⟨low, attained, _⟩ := least_spec a n words
  obtain ⟨m, hm, eq⟩ := attained pos
  obtain ⟨_, high, hit, miss⟩ := firstFrom_spec a (least a n) n 0
  have inside : lowest a n < n := by
    false_or_by_contra
    rw [lowest] at *
    exact miss m (by omega) (by omega) eq
  have value : a (lowest a n) = least a n := hit (by rw [lowest] at inside; omega)
  refine ⟨inside, fun k hk => value ▸ low k hk, fun k hk => ?_⟩
  have := low k (by omega)
  have := miss k (by omega) hk
  omega

theorem minByKey_first (key : Nat → Nat) (n : Nat) :
    ∃ c, Reference.minByKey key (List.range (n + 1)) = some c ∧ First key (n + 1) c := by
  induction n with
  | zero => exact ⟨0, rfl, by omega, fun k hk => by simp [show k = 0 by omega], by omega⟩
  | succ n ih =>
    obtain ⟨c, eq, inside, low, first⟩ := ih
    refine ⟨if key (n + 1) < key c then n + 1 else c, ?_, ?_⟩
    · rw [List.range_succ (n := n + 1)]
      rw [List.range_succ_eq_map] at eq ⊢
      simp only [Reference.minByKey, List.cons_append, Option.some.injEq] at eq ⊢
      rw [List.foldl_append, eq]
      rfl
    · split
      · refine ⟨by omega, fun k hk => ?_, fun k hk => ?_⟩
        · by_cases h : k = n + 1
          · subst h; omega
          · have := low k (by omega); omega
        · have := low k (by omega); omega
      · refine ⟨by omega, fun k hk => ?_, first⟩
        by_cases h : k = n + 1
        · subst h; omega
        · exact low k (by omega)

/-! Merge prices. -/

theorem cost_eq (lo hi nextLo nextHi : Nat) :
    cost lo hi nextLo nextHi = max hi nextHi - min lo nextLo := by
  simp only [cost, lower, upper]; grind

theorem costs_apply (lo hi out : Words) (n k : Nat) :
    costs lo hi out n k =
      if k < n then cost (lo k) (hi k) (lo (k + 1)) (hi (k + 1)) else out k := by
  induction n with
  | zero => simp [costs]
  | succ n ih =>
    rw [costs, write, ih]
    by_cases h : k = n
    · subst h; simp
    · rw [if_neg h]
      by_cases inside : k < n
      · rw [if_pos inside, if_pos (by omega)]
      · rw [if_neg inside, if_neg (by omega)]

/-- The common width of entries `k` and `k + 1` after inserting `id` at `i`. -/
def price (lo hi : Words) (i id k : Nat) : Nat :=
  cost (pick lo i id k) (pick hi i id k) (pick lo i id (k + 1)) (pick hi i id (k + 1))

theorem choose_first (lo hi : Words) (i id : Nat) (hi64 : i ≤ 64) (hid : id ≤ maxWord)
    (words : ∀ k, hi k ≤ maxWord) :
    First (price lo hi i id) 64 (choose lo hi i id).1 ∧
      (choose lo hi i id).2 = price lo hi i id (choose lo hi i id).1 := by
  have cap (a b c d : Nat) (hb : b ≤ maxWord) (hd : d ≤ maxWord) : cost a b c d ≤ maxWord := by
    rw [cost_eq]; omega
  -- Prices of the array without the new entry, as the source fills them.
  generalize hbefore : (if i > 0 then cost (lo (i - 1)) (hi (i - 1)) id id else maxWord) = before
  generalize hafter : (if i < 64 then cost id id (lo i) (hi i) else maxWord) = after
  generalize hprices : (if i > 0 then write (costs lo hi (fun _ => 0) 63) (i - 1) maxWord
    else costs lo hi (fun _ => 0) 63) = prices
  have wordBefore : before ≤ maxWord := by
    subst hbefore; split
    · exact cap _ _ _ _ (words _) hid
    · exact Nat.le_refl _
  have wordAfter : after ≤ maxWord := by
    subst hafter; split
    · exact cap _ _ _ _ hid (words _)
    · exact Nat.le_refl _
  have gap : 0 < i → prices (i - 1) = maxWord := by
    intro h; subst hprices; rw [if_pos h, write, if_pos rfl]
  have keep (k : Nat) (hk : k < 63) (h : k + 1 ≠ i) :
      prices k = cost (lo k) (hi k) (lo (k + 1)) (hi (k + 1)) := by
    subst hprices
    split
    · rw [write, if_neg (by omega), costs_apply, if_pos hk]
    · rw [costs_apply, if_pos hk]
  have wordPrices (k : Nat) (hk : k < 63) : prices k ≤ maxWord := by
    by_cases h : k + 1 = i
    · subst h; exact Nat.le_of_eq (gap (by omega))
    · rw [keep k hk h]; exact cap _ _ _ _ (words _) (words _)
  have ahead (k : Nat) (h : k + 1 < i) : price lo hi i id k = prices k := by
    rw [keep k (by omega) (by omega)]
    simp only [price, pick, if_pos h, if_pos (show k < i by omega)]
  have left (h : 0 < i) : price lo hi i id (i - 1) = before := by
    subst hbefore
    simp only [price, pick, if_pos h, if_pos (show i - 1 < i by omega),
      show i - 1 + 1 = i by omega, Nat.lt_irrefl, if_false, if_true]
  have right (h : i < 64) : price lo hi i id i = after := by
    subst hafter
    simp only [price, pick, if_pos h, if_neg (show ¬i + 1 < i by omega),
      if_neg (show ¬i + 1 = i by omega), Nat.lt_irrefl, if_false, if_true, Nat.add_sub_cancel]
  have behind (k : Nat) (h : i < k) (hk : k < 64) : price lo hi i id k = prices (k - 1) := by
    rw [keep (k - 1) (by omega) (by omega)]
    simp only [price, pick, if_neg (show ¬k < i by omega), if_neg (show ¬k = i by omega),
      if_neg (show ¬k + 1 < i by omega), if_neg (show ¬k + 1 = i by omega),
      Nat.add_sub_cancel, show k - 1 + 1 = k by omega]
  have noBefore : i = 0 → before = maxWord := by
    intro h; subst hbefore; rw [if_neg (by omega)]
  have noAfter : i = 64 → after = maxWord := by
    intro h; subst hafter; rw [if_neg (by omega)]
  obtain ⟨cutInside, cutLeast, cutFirst⟩ := lowest_first prices 63 (by omega) wordPrices
  have edge : lower before after = min before after := by simp only [lower]; split <;> omega
  have result : choose lo hi i id =
      if min before after < prices (lowest prices 63) ∨
          (min before after = prices (lowest prices 63) ∧ i ≤ lowest prices 63 + 1) then
        (if i > 0 ∧ before ≤ after then i - 1 else i, min before after)
      else if lowest prices 63 < i then (lowest prices 63, prices (lowest prices 63))
      else (lowest prices 63 + 1, prices (lowest prices 63)) := by
    simp only [choose, hbefore, hafter, hprices, edge]
  rw [result]
  generalize lowest prices 63 = cut at cutInside cutLeast cutFirst ⊢
  -- Every virtual price is one of these four.
  have shape (k : Nat) (hk : k < 64) :
      (k + 1 < i ∧ price lo hi i id k = prices k) ∨ (k + 1 = i ∧ price lo hi i id k = before) ∨
        (k = i ∧ price lo hi i id k = after) ∨
        (i < k ∧ price lo hi i id k = prices (k - 1)) := by
    rcases Nat.lt_trichotomy (k + 1) i with h | h | h
    · exact .inl ⟨h, ahead k h⟩
    · subst h; exact .inr (.inl ⟨rfl, left (by omega)⟩)
    · by_cases eq : k = i
      · subst eq; exact .inr (.inr (.inl ⟨rfl, right hk⟩))
      · exact .inr (.inr (.inr ⟨by omega, behind k (by omega) hk⟩))
  have bound (k : Nat) (hk : k < 63) := cutLeast k hk
  split
  · rename_i take
    split
    · rename_i side
      have value := left side.1
      refine ⟨⟨by dsimp only; omega, fun k hk => ?_, fun k hk => ?_⟩, by dsimp only; omega⟩
      · have := bound k; have := bound (k - 1)
        dsimp only; rcases shape k hk with h | h | h | h <;> omega
      · dsimp only at hk ⊢
        have := bound k (by omega); have := cutFirst k
        rcases shape k (by omega) with h | h | h | h <;> omega
    · rename_i side
      have inside : i < 64 := by omega
      have value := right inside
      refine ⟨⟨inside, fun k hk => ?_, fun k hk => ?_⟩, by dsimp only; omega⟩
      · have := bound k; have := bound (k - 1)
        dsimp only; rcases shape k hk with h | h | h | h <;> omega
      · dsimp only at hk ⊢
        have := cutFirst k; have := bound k
        rcases shape k (by omega) with h | h | h | h <;> omega
  · rename_i keepCut
    split
    · rename_i before'
      have value : price lo hi i id cut = prices cut := by
        by_cases h : cut + 1 < i
        · exact ahead cut h
        · have := gap (by omega)
          rw [show i - 1 = cut by omega] at this
          omega
      refine ⟨⟨by dsimp only; omega, fun k hk => ?_, fun k hk => ?_⟩, value.symm⟩
      · have := bound k; have := bound (k - 1)
        dsimp only; rcases shape k hk with h | h | h | h <;> omega
      · dsimp only at hk ⊢
        have := cutFirst k hk
        rcases shape k (by omega) with h | h | h | h <;> omega
    · rename_i after'
      have value := behind (cut + 1) (by omega) (by omega)
      rw [Nat.add_sub_cancel] at value
      refine ⟨⟨by dsimp only; omega, fun k hk => ?_, fun k hk => ?_⟩, value.symm⟩
      · have := bound k; have := bound (k - 1)
        dsimp only; rcases shape k hk with h | h | h | h <;> omega
      · dsimp only at hk ⊢
        have := cutFirst k; have := cutFirst (k - 1); have := bound k
        rcases shape k (by omega) with h | h | h | h <;> omega

end Kasumi.LearnedField
