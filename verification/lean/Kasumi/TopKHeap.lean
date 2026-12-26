import Kasumi.TopKSource

/-! The heap of a selection: its order, its rows and its words. -/

namespace Kasumi.TopK.Heap
open Source

variable {α : Type} {β : Type}

theorem put_at (h : Nat → α) (i : Nat) (x : α) : put h i x i = x := by simp [put]

theorem put_ne (h : Nat → α) {i j : Nat} (x : α) (ne : j ≠ i) : put h i x j = h j := by
  simp [put, ne]

/-- The first `n` rows of `t` are those of `s` in some order. -/
def Shuffle (n : Nat) (s t : Nat → α) : Prop :=
  ∃ σ : Nat → Nat, (∀ j < n, σ j < n) ∧ (∀ i < n, ∀ j < n, σ i = σ j → i = j) ∧
    ∀ j < n, t j = s (σ j)

theorem Shuffle.refl (s : Nat → α) : Shuffle n s s := ⟨id, by simp, by simp, by simp⟩

theorem Shuffle.of_eq {s t : Nat → α} (h : ∀ j < n, t j = s j) : Shuffle n s t :=
  ⟨id, by simp, by simp, by simpa using h⟩

theorem Shuffle.trans {s t u : Nat → α} (a : Shuffle n s t) (b : Shuffle n t u) :
    Shuffle n s u := by
  obtain ⟨σ, inside, unique, same⟩ := a
  obtain ⟨τ, inside', unique', same'⟩ := b
  refine ⟨fun j => σ (τ j), fun j hj => inside _ (inside' j hj), ?_, ?_⟩
  · intro i hi j hj h
    exact unique' i hi j hj (unique _ (inside' i hi) _ (inside' j hj) h)
  · intro j hj
    rw [same' j hj, same _ (inside' j hj)]

/-- A row moves into the hole at `i`, and the held row waits for the place it left. -/
theorem shuffle_move (h : Nat → α) {n i k : Nat} (x : α) (hi : i < n) (hk : k < n) (ne : i ≠ k) :
    Shuffle n (put h i x) (put (put h i (h k)) k x) := by
  refine ⟨fun j => if j = i then k else if j = k then i else j, ?_, ?_, ?_⟩
  · intro j hj; dsimp only; split <;> (try split) <;> omega
  · intro a _ b _ e; dsimp only at e; split at e <;> split at e <;> (try split at e) <;>
      (try split at e) <;> omega
  · intro j _
    simp only [put]
    by_cases a : j = i
    · subst j; simp [ne, Ne.symm ne]
    · by_cases b : j = k <;> simp [a, b]

theorem rise_shuffle (le : α → α → Bool) (h : Nat → α) (n i : Nat) (x : α) (hi : i < n) :
    Shuffle n (put h i x) (rise le h i x) := by
  induction i using Nat.strongRecOn generalizing h with
  | ind i ih =>
    rw [rise]
    split
    · exact .refl _
    · split
      · exact .refl _
      · exact (shuffle_move h x hi (by omega) (by omega)).trans (ih _ (by omega) _ (by omega))

theorem next_bounds {le : α → α → Bool} {h : Nat → α} {n i : Nat} (inside : 2 * i + 1 < n) :
    i < next le h n i ∧ next le h n i < n ∧ (next le h n i - 1) / 2 = i ∧
      (next le h n i = 2 * i + 1 ∨ next le h n i = 2 * i + 2) := by
  unfold next; split <;> omega

theorem settle_shuffle (le : α → α → Bool) (h : Nat → α) (n i : Nat) (x : α) (hi : i < n) :
    Shuffle n (put h i x) (settle le h n i x) := by
  induction k : n - i using Nat.strongRecOn generalizing h i with
  | ind k ih =>
    rw [settle]
    split
    case isTrue inside =>
      obtain ⟨up, bound, _, _⟩ := next_bounds (le := le) (h := h) inside
      split
      · exact .refl _
      · exact (shuffle_move h x hi bound (by omega)).trans (ih _ (by omega) _ _ bound rfl)
    · exact .refl _

/-- The first `n` rows are a heap: none exceeds its parent. -/
def Heaped (le : α → α → Bool) (h : Nat → α) (n : Nat) : Prop :=
  ∀ j, 0 < j → j < n → le (h j) (h ((j - 1) / 2))

structure Total (le : α → α → Bool) : Prop where
  total : ∀ a b, le a b ∨ le b a
  trans : ∀ {a b c}, le a b → le b c → le a c

theorem Total.refl {le : α → α → Bool} (order : Total le) (a : α) : le a a := by
  simpa using order.total a a

theorem Total.of_not {le : α → α → Bool} (order : Total le) {a b : α} (h : ¬ le a b) : le b a :=
  (order.total a b).resolve_left h

theorem Heaped.top {le : α → α → Bool} (order : Total le) {h : Nat → α} {n : Nat}
    (heap : Heaped le h n) : ∀ j < n, le (h j) (h 0) := by
  intro j
  induction j using Nat.strongRecOn with
  | ind j ih =>
    intro hj
    by_cases zero : j = 0
    · subst j; exact order.refl _
    · exact order.trans (heap j (by omega) hj) (ih _ (by omega) (by omega))

/-- A smaller row at `i` keeps the order if it is not below a child. -/
theorem lowered {le : α → α → Bool} (order : Total le) {h : Nat → α} {n i : Nat} {x : α}
    (heap : Heaped le h n) (less : le x (h i))
    (children : ∀ j, 0 < j → j < n → (j - 1) / 2 = i → le (h j) x) : Heaped le (put h i x) n := by
  intro j pos hj
  by_cases a : j = i
  · subst j
    rw [put_at, put_ne _ _ (by omega)]
    exact order.trans less (heap i pos hj)
  · rw [put_ne _ _ a]
    by_cases b : (j - 1) / 2 = i
    · rw [b, put_at]; exact children j pos hj b
    · rw [put_ne _ _ b]; exact heap j pos hj

theorem next_greatest {le : α → α → Bool} (order : Total le) {h : Nat → α} {n i : Nat} :
    ∀ j, 0 < j → j < n → (j - 1) / 2 = i → le (h j) (h (next le h n i)) := by
  intro j pos hj parent
  have two : j = 2 * i + 1 ∨ j = 2 * i + 2 := by omega
  unfold next
  split
  case isTrue c =>
    rcases two with rfl | rfl
    · exact c.2
    · exact order.refl _
  case isFalse c =>
    rcases two with rfl | rfl
    · exact order.refl _
    · exact order.of_not fun g => c ⟨hj, g⟩

theorem settle_heaped {le : α → α → Bool} (order : Total le) (h : Nat → α) (n i : Nat) (x : α)
    (heap : Heaped le h n) (less : le x (h i)) : Heaped le (settle le h n i x) n := by
  induction k : n - i using Nat.strongRecOn generalizing h i with
  | ind k ih =>
    rw [settle]
    split
    case isTrue inside =>
      obtain ⟨up, bound, parent, _⟩ := next_bounds (le := le) (h := h) inside
      split
      case isTrue stop =>
        exact lowered order heap less fun j pos hj e =>
          order.trans (next_greatest order j pos hj e) stop
      case isFalse go =>
        refine ih _ (by omega) _ _ ?_ ?_ rfl
        · refine lowered order heap ?_ (next_greatest order)
          simpa [parent] using heap _ (by omega) bound
        · rw [put_ne _ _ (by omega)]; exact order.of_not go
    case isFalse leaf =>
      exact lowered order heap less fun j pos hj e => by omega

theorem rise_heaped {le : α → α → Bool} (order : Total le) (h : Nat → α) (n i : Nat) (x : α)
    (hi : i ≤ n) (heap : Heaped le h n) (more : i < n → Heaped le h (n + 1) ∧ le (h i) x) :
    Heaped le (rise le h i x) (n + 1) := by
  induction i using Nat.strongRecOn generalizing h with
  | ind i ih =>
    have place (y : α) (up : 0 < i → le y (h ((i - 1) / 2))) (least : i < n → le (h i) y) :
        Heaped le (put h i y) (n + 1) := by
      intro j pos hj
      by_cases a : j = i
      · subst j; rw [put_at, put_ne _ _ (by omega)]; exact up pos
      · rw [put_ne _ _ a]
        have old : le (h j) (h ((j - 1) / 2)) := by
          by_cases e : j < n
          · exact heap j pos e
          · exact (more (by omega)).1 j pos hj
        by_cases b : (j - 1) / 2 = i
        · rw [b, put_at]; rw [b] at old; exact order.trans old (least (by omega))
        · rw [put_ne _ _ b]; exact old
    rw [rise]
    split
    case isTrue zero => exact place x (by omega) fun e => (more e).2
    case isFalse pos =>
      split
      case isTrue stop => exact place x (fun _ => stop) fun e => (more e).2
      case isFalse go =>
        have greater : le (h ((i - 1) / 2)) x := order.of_not go
        have whole := place (h ((i - 1) / 2)) (fun _ => order.refl _) fun e =>
          heap i (by omega) e
        refine ih _ (by omega) _ (by omega) (fun j pos hj => whole j pos (by omega)) fun _ => ⟨whole, ?_⟩
        rw [put_ne _ _ (by omega)]; exact greater

/-- `BinaryHeap` sifts down with the bounds arranged for one comparison less. -/
theorem siftDown_eq (le : α → α → Bool) (h : Nat → α) (n i : Nat) (x : α)
    (hi : i < n) : ∀ j < n, siftDown le h n i x j = settle le h n i x j := by
  induction k : n - i using Nat.strongRecOn generalizing h i with
  | ind k ih =>
    intro j hj
    rw [siftDown, settle]
    by_cases two : 2 * i + 1 ≤ n - 2
    · have one : 2 * i + 1 < n := by omega
      have same : next le h n i = if le (h (2 * i + 1)) (h (2 * i + 2)) then 2 * i + 2 else 2 * i + 1 := by
        simp [next, show 2 * i + 2 < n by omega]
      simp only [two, one, ↓reduceIte, ← same]
      split
      · rfl
      · exact ih _ (by have := next_bounds (le := le) (h := h) one; omega) _ _
          (next_bounds one).2.1 rfl j hj
    · simp only [two, ↓reduceIte]
      by_cases last : 2 * i + 1 = n - 1
      · have one : 2 * i + 1 < n := by omega
        have only : next le h n i = n - 1 := by simp [next, show ¬ 2 * i + 2 < n by omega, last]
        rw [if_pos one, only]
        by_cases stop : le (h (n - 1)) x = true
        · rw [if_pos stop, if_neg (by simp [stop])]
        · rw [if_neg stop, if_pos ⟨last, by simp [stop]⟩, settle, if_neg (by omega)]
      · rw [if_neg (by omega), if_neg (by omega)]

/-! Two orders that agree on the rows move them in the same way. -/

variable {le : α → α → Bool} {le' : β → β → Bool} {f : α → β} {P : α → Prop}

theorem rise_map (agree : ∀ a b, P a → P b → le' (f a) (f b) = le a b) (n i : Nat) (h : Nat → α)
    (h' : Nat → β) (x : α) (hi : i ≤ n) (rows : ∀ j < i, P (h j)) (new : P x)
    (same : ∀ j ≤ n, j ≠ i → h' j = f (h j)) :
    ∀ j ≤ n, rise le' h' i (f x) j = f (rise le h i x j) := by
  induction i using Nat.strongRecOn generalizing h h' with
  | ind i ih =>
    intro j hj
    have final : put h' i (f x) j = f (put h i x j) := by
      by_cases a : j = i
      · subst j; simp [put_at]
      · rw [put_ne _ _ a, put_ne _ _ a, same j hj a]
    rw [rise, rise.eq_def le]
    by_cases zero : i = 0
    · simpa [zero] using zero ▸ final
    · have above := same ((i - 1) / 2) (by omega) (by omega)
      have parent : P (h ((i - 1) / 2)) := rows _ (by omega)
      simp only [zero, ↓reduceIte, above, agree _ _ new parent]
      split
      · exact final
      · refine ih ((i - 1) / 2) (by omega) _ _ (by omega) ?_ ?_ j hj
        · intro k hk; rw [put_ne _ _ (by omega)]; exact rows k (by omega)
        · intro k hk _
          by_cases a : k = i
          · subst k; simp [put_at]
          · rw [put_ne _ _ a, put_ne _ _ a]; exact same k hk a

theorem settle_map (agree : ∀ a b, P a → P b → le' (f a) (f b) = le a b) (n i : Nat) (h : Nat → α)
    (h' : Nat → β) (x : α) (rows : ∀ j < n, i < j → P (h j)) (new : P x)
    (same : ∀ j < n, j ≠ i → h' j = f (h j)) :
    ∀ j < n, settle le' h' n i (f x) j = f (settle le h n i x j) := by
  induction k : n - i using Nat.strongRecOn generalizing h h' i with
  | ind k ih =>
    intro j hj
    have final : put h' i (f x) j = f (put h i x j) := by
      by_cases a : j = i
      · subst j; simp [put_at]
      · rw [put_ne _ _ a, put_ne _ _ a, same j hj a]
    rw [settle, settle.eq_def le]
    split
    case isTrue inside =>
      have choice : next le' h' n i = next le h n i := by
        unfold next
        by_cases two : 2 * i + 2 < n
        · rw [same _ inside (by omega), same _ two (by omega),
            agree _ _ (rows _ inside (by omega)) (rows _ two (by omega))]
        · simp [two]
      obtain ⟨up, bound, _, _⟩ := next_bounds (le := le) (h := h) inside
      rw [choice, same _ bound (by omega), agree _ _ (rows _ bound (by omega)) new]
      split
      · exact final
      · refine ih _ (by omega) _ _ _ ?_ ?_ rfl j hj
        · intro m hm _; rw [put_ne _ _ (by omega)]; exact rows m hm (by omega)
        · intro m hm _
          by_cases a : m = i
          · subst m; simp [put_at]
          · rw [put_ne _ _ a, put_ne _ _ a]; exact same m hm a
    · exact final

end Kasumi.TopK.Heap
