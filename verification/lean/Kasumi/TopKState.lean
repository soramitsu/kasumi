import Kasumi.TopKKernel

/-! The state of the Rust reference and the state of the port side by side,
and what one entry of the dictionary does to both. -/

namespace Kasumi.TopK.State
open Source Heap Kernel

/-- What the port keeps about the words of a page with `n` rows, after the
entries before `tie`: the places are earlier and unique, the slots are a
permutation, and each slot holds the key of its word. -/
structure Rows (n tie : Nat) (h : Nat → Nat) (winners : Nat → Nat) : Prop where
  small : ∀ i < n, h i / 68719476736 < 268435456
  early : ∀ i < n, placeOf (h i) < tie
  unique : ∀ i < n, ∀ j < n, placeOf (h i) = placeOf (h j) → i = j
  seat : ∀ i < n, h i % 65536 < n
  seats : ∀ i < n, ∀ j < n, h i % 65536 = h j % 65536 → i = j
  won : ∀ i < n, winners (h i % 65536) = placeOf (h i)

theorem Rows.shuffle {n tie : Nat} {h t winners : Nat → Nat} (rows : Rows n tie h winners)
    (mix : Shuffle n h t) : Rows n tie t winners := by
  obtain ⟨σ, inside, unique, same⟩ := mix
  constructor
  · intro i hi; rw [same i hi]; exact rows.small _ (inside i hi)
  · intro i hi; rw [same i hi]; exact rows.early _ (inside i hi)
  · intro i hi j hj e
    rw [same i hi, same j hj] at e
    exact unique i hi j hj (rows.unique _ (inside i hi) _ (inside j hj) e)
  · intro i hi; rw [same i hi]; exact rows.seat _ (inside i hi)
  · intro i hi j hj e
    rw [same i hi, same j hj] at e
    exact unique i hi j hj (rows.seats _ (inside i hi) _ (inside j hj) e)
  · intro i hi; rw [same i hi]; exact rows.won _ (inside i hi)

theorem Rows.later {n tie : Nat} {h winners : Nat → Nat} (rows : Rows n tie h winners) :
    Rows n (tie + 1) h winners :=
  { rows with early := fun i hi => Nat.lt_succ_of_lt (rows.early i hi) }

theorem Rows.push {n tie : Nat} {h winners : Nat → Nat} {k : Nat} (rows : Rows n tie h winners)
    (hk : k < 268435456) (ht : tie < 1048576) (hn : n < 65536) :
    Rows (n + 1) (tie + 1) (put h n (word k tie n)) (put winners n tie) := by
  obtain ⟨a, b, c⟩ := word_parts (key := k) ht hn
  have old {i : Nat} (hi : i < n + 1) (ne : i ≠ n) : i < n := by omega
  constructor
  · intro i hi
    by_cases e : i = n
    · subst i; rw [put_at, a]; exact hk
    · rw [put_ne _ _ e]; exact rows.small _ (old hi e)
  · intro i hi
    by_cases e : i = n
    · subst i; rw [put_at, b]; omega
    · rw [put_ne _ _ e]; have := rows.early _ (old hi e); omega
  · intro i hi j hj e
    by_cases x : i = n <;> by_cases y : j = n
    · omega
    · subst i; rw [put_at, b, put_ne _ _ y] at e; have := rows.early _ (old hj y); omega
    · subst j; rw [put_at, b, put_ne _ _ x] at e; have := rows.early _ (old hi x); omega
    · rw [put_ne _ _ x, put_ne _ _ y] at e; exact rows.unique _ (old hi x) _ (old hj y) e
  · intro i hi
    by_cases e : i = n
    · subst i; rw [put_at, c]; omega
    · rw [put_ne _ _ e]; have := rows.seat _ (old hi e); omega
  · intro i hi j hj e
    by_cases x : i = n <;> by_cases y : j = n
    · omega
    · subst i; rw [put_at, c, put_ne _ _ y] at e; have := rows.seat _ (old hj y); omega
    · subst j; rw [put_at, c, put_ne _ _ x] at e; have := rows.seat _ (old hi x); omega
    · rw [put_ne _ _ x, put_ne _ _ y] at e; exact rows.seats _ (old hi x) _ (old hj y) e
  · intro i hi
    by_cases e : i = n
    · subst i; rw [put_at, b, c, put_at]
    · have := rows.seat _ (old hi e)
      rw [put_ne _ _ e, put_ne _ _ (by omega)]; exact rows.won _ (old hi e)

theorem Rows.replace {n tie : Nat} {h winners : Nat → Nat} {k : Nat} (rows : Rows n tie h winners)
    (hk : k < 268435456) (ht : tie < 1048576) (hn : 0 < n) :
    Rows n (tie + 1) (put h 0 (word k tie (h 0 % 65536))) (put winners (h 0 % 65536) tie) := by
  obtain ⟨a, b, c⟩ := word_parts (key := k) ht (Nat.mod_lt (h 0) (by omega : 0 < 65536))
  constructor
  · intro i hi
    by_cases e : i = 0
    · subst i; rw [put_at, a]; exact hk
    · rw [put_ne _ _ e]; exact rows.small _ hi
  · intro i hi
    by_cases e : i = 0
    · subst i; rw [put_at, b]; omega
    · rw [put_ne _ _ e]; have := rows.early _ hi; omega
  · intro i hi j hj e
    by_cases x : i = 0 <;> by_cases y : j = 0
    · omega
    · subst i; rw [put_at, b, put_ne _ _ y] at e; have := rows.early _ hj; omega
    · subst j; rw [put_at, b, put_ne _ _ x] at e; have := rows.early _ hi; omega
    · rw [put_ne _ _ x, put_ne _ _ y] at e; exact rows.unique _ hi _ hj e
  · intro i hi
    by_cases e : i = 0
    · subst i; rw [put_at, c]; exact rows.seat _ hn
    · rw [put_ne _ _ e]; exact rows.seat _ hi
  · intro i hi j hj e
    by_cases x : i = 0 <;> by_cases y : j = 0
    · omega
    · subst i; rw [put_at, c, put_ne _ _ y] at e; exact rows.seats _ hi _ hj e
    · subst j; rw [put_at, c, put_ne _ _ x] at e; exact rows.seats _ hi _ hj e
    · rw [put_ne _ _ x, put_ne _ _ y] at e; exact rows.seats _ hi _ hj e
  · intro i hi
    by_cases e : i = 0
    · subst i; rw [put_at, b, c, put_at]
    · have ne : h i % 65536 ≠ h 0 % 65536 := fun g => e (rows.seats _ hi _ hn g)
      rw [put_ne _ _ e, put_ne _ _ ne]; exact rows.won _ hi

/-- A page and a direction. Only counted pages descend. -/
structure Mode where
  limit : Nat
  descending : Bool
  counted : Bool
  positive : 0 < limit
  small : limit ≤ 65536
  counts : descending = true → counted = true

/-- The two states after the entries before `tie`. -/
structure Same (m : Mode) (tie : Nat) (s : Ref) (h : Host) : Prop where
  len : h.scan.len = s.len
  slots : h.slots = s.slots
  bound : s.len ≤ m.limit
  room : s.len ≤ s.slots
  reserved : m.counted = false → s.slots = m.limit
  left : m.counted = true → h.scan.left = s.left
  ample : m.counted = false → top ≤ h.scan.left + tie * 268435456
  heap : ∀ i < s.len, s.heap i = pairOf m.descending (h.scan.heap i)
  rows : Rows s.len tie h.scan.heap h.winners
  heaped : Heaped wordLe h.scan.heap s.len

/-- No later entry can enter the page: the test of the reference. -/
def decided (m : Mode) (s : Ref) : Prop :=
  (m.counted = true ∧ s.left = 0) ∨
    (s.len = m.limit ∧ if m.descending then s.left ≤ s.cutoff true else s.cutoff false = 1)

theorem root_small {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h) (full : s.len = m.limit) :
    h.scan.heap 0 / 68719476736 < 268435456 :=
  same.rows.small 0 (by have := m.positive; omega)

theorem cutoff_eq {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h) (full : s.len = m.limit) :
    s.cutoff m.descending = documents m.descending (h.scan.heap 0) := by
  have small := root_small same full
  unfold Ref.cutoff
  rw [same.heap 0 (by have := m.positive; omega)]
  unfold pairOf rank documents top
  cases m.descending <;> simp; omega

theorem finished_iff {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h)
    (early : tie < 2 ^ 32) : finished m.limit m.descending h.scan = true ↔ decided m s := by
  have pos := m.positive
  have bound := same.bound
  unfold finished decided
  rw [same.len]
  by_cases full : s.len = m.limit
  · have small := root_small same full
    have cut := cutoff_eq same full
    rw [if_neg (by omega)]
    unfold closed
    cases d : m.descending with
    | true =>
      have c := m.counts d
      rw [d] at cut
      rw [same.left c, cut]
      simp only [documents, ↓reduceIte, decide_eq_true_eq, c, true_and, full]
      omega
    | false =>
      rw [d] at cut
      rw [cut]
      cases c : m.counted with
      | true =>
        rw [same.left c]
        simp [documents, full]
      | false =>
        have ample := same.ample c
        unfold top at ample
        have some_ : ¬ h.scan.left = 0 := by omega
        simp [documents, full, some_]
  · rw [if_pos (by omega)]
    cases c : m.counted with
    | true => simp [same.left c, full]
    | false =>
      have ample := same.ample c
      unfold top at ample
      simp only [beq_iff_eq, full, Bool.false_eq_true, false_and, or_false, iff_false]
      omega

/-! The reference, one entry at a time. -/

theorem frontier_stop : frontier left count cutoff descending = .stop ↔
    if descending then left ≤ cutoff else cutoff = 1 := by
  unfold frontier
  cases descending <;> simp <;> repeat' split <;> simp_all

theorem frontier_skip : frontier left count cutoff descending = .skip ↔
    descending = true ∧ ¬ left ≤ cutoff ∧ count ≤ cutoff := by
  unfold frontier
  cases descending <;> simp <;> repeat' split <;> simp_all <;> omega

theorem ascending {m : Mode} (c : m.counted = false) : m.descending = false := by
  cases d : m.descending with
  | true => have := m.counts d; simp [c] at this
  | false => rfl

theorem not_stop {m : Mode} {s : Ref} (go : ¬ decided m s) (count : Nat) :
    ¬ (s.len = m.limit ∧
      frontier s.left count (s.cutoff m.descending) m.descending = .stop) := by
  rintro ⟨full, e⟩
  refine go (.inr ⟨full, ?_⟩)
  rw [frontier_stop] at e
  cases d : m.descending <;> simpa [d] using e

def refer (m : Mode) (entries : List Nat) (tie : Nat) (s : Ref) : List Event × Ref :=
  if m.counted then counted m.limit m.descending entries tie s else lowest m.limit entries tie s

/-- An entry that the page rejects without any effect. -/
def Rejected (m : Mode) (s : Ref) (count : Nat) : Prop :=
  (m.counted = true ∧ count = 0) ∨
    (s.len = m.limit ∧
      if m.descending then count ≤ s.cutoff true else m.counted = false ∧ s.cutoff false ≤ count)

theorem refer_decided {m : Mode} {s : Ref} (stop : decided m s) (count : Nat) (rest : List Nat)
    (tie : Nat) : refer m (count :: rest) tie s = (if m.counted then [.check] else [], s) := by
  have pos := m.positive
  unfold refer
  unfold decided at stop
  cases c : m.counted with
  | true =>
    simp only [↓reduceIte, counted]
    rcases stop with ⟨_, zero⟩ | ⟨full, stop⟩
    · simp [zero]
    · by_cases zero : s.left = 0
      · simp [zero]
      · rw [if_neg zero, if_pos]
        refine ⟨full, frontier_stop.mpr ?_⟩
        cases d : m.descending <;> simpa [d] using stop
  | false =>
    have d := ascending c
    rw [c, d] at stop
    obtain ⟨full, stop⟩ := stop.resolve_left (by simp)
    have one : (s.heap 0).1 = 1 := by simpa [Ref.cutoff, rank] using stop
    simp [lowest, full, one]

theorem refer_rejected {m : Mode} {s : Ref} (go : ¬ decided m s) {count : Nat}
    (no : Rejected m s count) (rest : List Nat) (tie : Nat) :
    refer m (count :: rest) tie s =
      (.check :: (refer m rest (tie + 1) s).1, (refer m rest (tie + 1) s).2) := by
  unfold refer
  unfold decided at go
  unfold Rejected at no
  cases c : m.counted with
  | true =>
    have stop := not_stop go count
    rw [c] at go no
    simp only [↓reduceIte, counted]
    rw [if_neg (fun e => go (.inl ⟨rfl, e⟩)), if_neg stop]
    by_cases skip : s.len = m.limit ∧
        frontier s.left count (s.cutoff m.descending) m.descending = .skip
    · rw [if_pos skip]
    · rw [if_neg skip]
      have zero : count = 0 := by
        rcases no with ⟨_, zero⟩ | ⟨full, worse⟩
        · exact zero
        · refine absurd ⟨full, frontier_skip.mpr ?_⟩ skip
          have front := fun e => stop ⟨full, frontier_stop.mpr e⟩
          cases d : m.descending with
          | true =>
            rw [d] at worse front
            exact ⟨rfl, by simpa using front, by simpa using worse⟩
          | false => rw [d] at worse; simp at worse
      subst zero
      simp
  | false =>
    have d := ascending c
    rw [c, d] at go no
    obtain ⟨full, worse⟩ := no.resolve_left (by simp)
    have one : ¬ (s.heap 0).1 = 1 := fun e => go (.inr ⟨full, by simpa [Ref.cutoff, rank] using e⟩)
    have less : ¬ count < (s.heap 0).1 := by
      have : (s.heap 0).1 ≤ count := by simpa [Ref.cutoff, rank] using worse
      omega
    simp [lowest, full, one, less]

/-- What the reference does with a count of its own. -/
def taken (m : Mode) (count tie : Nat) (s : Ref) : Ref :=
  let s := { s with left := if m.counted then s.left - count else s.left }
  let entry := (rank m.descending count, tie)
  if s.len < m.limit then { s with heap := rise pairLe s.heap s.len entry, len := s.len + 1 }
  else if entry.1 < (s.heap 0).1 then { s with heap := siftDown pairLe s.heap s.len 0 entry }
  else s

def grown (m : Mode) (s : Ref) : Ref :=
  if m.counted ∧ s.len < m.limit ∧ s.len = s.slots then { s with slots := growth s.slots m.limit }
  else s

theorem not_skip {m : Mode} {s : Ref} {count : Nat} (yes : ¬ Rejected m s count) :
    ¬ (s.len = m.limit ∧
      frontier s.left count (s.cutoff m.descending) m.descending = .skip) := by
  rintro ⟨full, e⟩
  obtain ⟨d, _, less⟩ := frontier_skip.mp e
  exact yes (.inr ⟨full, by simpa [d] using less⟩)

theorem refer_corrupt {m : Mode} {s : Ref} (go : ¬ decided m s) {count : Nat}
    (yes : ¬ Rejected m s count) (c : m.counted = true) (more : s.left < count)
    (rest : List Nat) (tie : Nat) :
    refer m (count :: rest) tie s = ([.check, .corrupt], s) := by
  have stop := not_stop go count
  unfold refer
  unfold decided at go
  rw [c] at go ⊢
  simp only [↓reduceIte, counted]
  rw [if_neg (fun e => go (.inl ⟨rfl, e⟩)), if_neg stop, if_neg (not_skip yes), if_pos more]

theorem refer_taken {m : Mode} {s : Ref} (go : ¬ decided m s) {count : Nat}
    (yes : ¬ Rejected m s count) (enough : m.counted = true → ¬ s.left < count)
    (bound : s.len ≤ m.limit) (rest : List Nat) (tie : Nat) :
    refer m (count :: rest) tie s =
      (.check :: (if m.counted = true ∧ s.len < m.limit ∧ s.len = s.slots
          then [.grow (growth s.slots m.limit)] else []) ++
        (refer m rest (tie + 1) (taken m count tie (grown m s))).1,
        (refer m rest (tie + 1) (taken m count tie (grown m s))).2) := by
  cases c : m.counted with
  | true =>
    have stop := not_stop go count
    have pos : ¬ count = 0 := fun e => yes (.inl ⟨c, e⟩)
    unfold refer
    unfold decided at go
    rw [c] at go ⊢
    simp only [↓reduceIte, counted]
    rw [if_neg (fun e => go (.inl ⟨rfl, e⟩)), if_neg stop, if_neg (not_skip yes),
      if_neg (enough c), if_neg pos]
    by_cases open_ : s.len < m.limit
    · by_cases tight : s.len = s.slots
      · have g : grown m s = { s with slots := growth s.slots m.limit } := by
          simp only [grown, c, open_, true_and, if_pos tight]
        rw [if_pos open_, if_pos tight, if_pos ⟨trivial, open_, tight⟩, g]
        simp only [taken, c, open_, ↓reduceIte, List.cons_append, List.nil_append]
      · have g : grown m s = s := by simp only [grown, c, open_, true_and, if_neg tight]
        rw [if_pos open_, if_neg tight, if_neg (fun e => tight e.2.2), g]
        simp only [taken, c, open_, ↓reduceIte, List.cons_append, List.nil_append]
    · have g : grown m s = s := by simp only [grown, open_, false_and, and_false, ↓reduceIte]
      simp only [g, taken, c, open_, false_and, and_false, ↓reduceIte, List.cons_append,
        List.nil_append]
      split <;> rfl
  | false =>
    have d := ascending c
    unfold refer
    unfold decided at go
    rw [c, d] at go
    rw [c]
    have g : grown m s = s := by simp only [grown, c, Bool.false_eq_true, false_and, ↓reduceIte]
    simp only [g, taken, c, d, lowest, Bool.false_eq_true, false_and, ↓reduceIte, rank,
      List.cons_append, List.nil_append]
    by_cases open_ : s.len < m.limit
    · simp only [open_, ↓reduceIte]
    · have one : ¬ (s.heap 0).1 = 1 :=
        fun e => go (.inr ⟨by omega, by simpa [Ref.cutoff, rank] using e⟩)
      simp only [open_, one, ↓reduceIte]
      split <;> rfl

end Kasumi.TopK.State
