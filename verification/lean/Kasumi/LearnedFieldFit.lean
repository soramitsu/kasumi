import Kasumi.LearnedFieldMerge

/-! Fitting one pair. Every step equals the Rust implementation, keeps the
leaves ordered within their capacity and never loses a pair. -/

namespace Kasumi.LearnedField
open Source

/-! The state. -/

/-- Leaves are upright, disjoint and ascending. Unused slots are neutral. -/
structure Ordered (f : State) : Prop where
  exceptions : f.exceptions ≤ 16
  order : ∀ k, k < f.leaves → f.valueLo k ≤ f.valueHi k
  apart : ∀ j k, j < k → k < f.leaves → f.valueHi j < f.valueLo k
  upright : ∀ k, k < f.leaves → f.idLo k ≤ f.idHi k
  spare : ∀ k, f.leaves ≤ k →
    f.valueLo k = maxWord ∧ f.valueHi k = maxWord ∧ f.idLo k = maxWord ∧ f.idHi k = 0
  free : ∀ k, f.exceptions ≤ k → f.points k = 0 ∧ f.owners k = 0
  leafWords : ∀ k, f.valueLo k ≤ maxWord ∧ f.valueHi k ≤ maxWord ∧
    f.idLo k ≤ maxWord ∧ f.idHi k ≤ maxWord
  exceptionWords : ∀ k, f.points k ≤ maxWord ∧ f.owners k ≤ maxWord

structure Valid (f : State) : Prop extends Ordered f where
  leaves : f.leaves ≤ 64

def leafOf (f : State) (k : Nat) : Reference.Leaf :=
  ⟨⟨f.valueLo k, f.valueHi k⟩, ⟨f.idLo k, f.idHi k⟩⟩

/-- The leaves and exceptions that a flat state stands for. -/
def view (f : State) : Reference.Field where
  leaves := (List.range f.leaves).map (leafOf f)
  exceptions := (List.range f.exceptions).map fun k => (f.points k, f.owners k)

/-- A leaf holds the pair, or an exception records it. -/
def Held (f : State) (x id : Nat) : Prop :=
  (∃ k, k < f.leaves ∧ f.valueLo k ≤ x ∧ x ≤ f.valueHi k ∧ f.idLo k ≤ id ∧ id ≤ f.idHi k) ∨
    ∃ k, k < f.exceptions ∧ f.points k = x ∧ f.owners k = id

theorem Ordered.rising {f : State} (h : Ordered f) (i j : Nat) (le : i ≤ j) :
    f.valueHi i ≤ f.valueHi j := by
  by_cases eq : i = j
  · subst eq; exact Nat.le_refl _
  · by_cases inside : j < f.leaves
    · have := h.apart i j (by omega) inside
      have := h.order j inside
      omega
    · rw [(h.spare j (by omega)).2.1]; exact (h.leafWords i).2.1

/-! Finding a leaf. -/

theorem locate_spec {f : State} (h : Valid f) {x : Nat} (hx : x ≤ maxWord) :
    locate f.valueHi f.leaves x ≤ f.leaves ∧
      (∀ k, k < locate f.valueHi f.leaves x → f.valueHi k < x) ∧
      ∀ k, locate f.valueHi f.leaves x ≤ k → x ≤ f.valueHi k := by
  have rising := h.rising
  have cap := h.leaves
  have spare (k : Nat) (hk : f.leaves ≤ k) : x ≤ f.valueHi k := by
    rw [(h.spare k hk).2.1]; exact hx
  have wide (n : Nat) (hn : f.leaves ≤ n) :
      below f.valueHi x n ≤ f.leaves ∧ (∀ k, k < below f.valueHi x n → f.valueHi k < x) ∧
        ∀ k, below f.valueHi x n ≤ k → x ≤ f.valueHi k := by
    obtain ⟨_, small, large⟩ := below_spec f.valueHi rising x n
    refine ⟨?_, small, fun k hk => ?_⟩
    · false_or_by_contra
      have := small f.leaves (by omega)
      have := spare f.leaves (Nat.le_refl _)
      omega
    · by_cases inside : k < n
      · exact large k hk inside
      · exact spare k (by omega)
  simp only [locate]
  split
  · rename_i short
    have one := rising 0 1 (by omega)
    have more (k : Nat) (hk : 1 ≤ k) := rising 1 k hk
    have s0 := spare 0
    have s1 := spare 1
    have s2 (k : Nat) (hk : 2 ≤ k) := spare k (by omega)
    simp only [few]
    split
    · refine ⟨by omega, fun k hk => ?_, fun k hk => s2 k hk⟩
      rcases (by omega : k = 0 ∨ k = 1) with rfl | rfl <;> omega
    · split
      · refine ⟨by omega, fun k hk => ?_, fun k hk => ?_⟩
        · obtain rfl : k = 0 := by omega
          omega
        · have := more k hk; omega
      · refine ⟨by omega, by omega, fun k _ => ?_⟩
        have := rising 0 k (by omega); omega
  · split
    · exact wide 8 (by omega)
    · exact wide 64 cap

/-- An ID more than 4,096 and more than four widths outside the interval. -/
def Far (lo hi id : Nat) : Prop :=
  ∃ gap, (id + gap = lo ∨ hi + gap = id) ∧ 4096 < gap ∧ 4 * (hi - lo) < gap

theorem outlier_iff {lo hi : Nat} (h : lo ≤ hi) (id : Nat) :
    outlier id lo hi = true ↔ Far lo hi id := by
  simp only [outlier, if_neg (show ¬lo > hi by omega), Far]
  constructor
  · intro far
    simp only [Bool.and_eq_true, decide_eq_true_eq] at far
    split at far
    · exact ⟨lo - id, by omega, by omega, by omega⟩
    · split at far
      · exact ⟨id - hi, by omega, by omega, by omega⟩
      · omega
  · rintro ⟨gap, side, far, wide⟩
    simp only [Bool.and_eq_true, decide_eq_true_eq]
    split
    · omega
    · split <;> omega

theorem outlier_eq (r : Interval) (id : Nat) :
    Reference.outlier r id = outlier id r.lo r.hi := by
  simp only [Reference.outlier, Reference.distance, Reference.span, outlier]
  by_cases h : r.lo > r.hi
  · simp [h]
  · rw [if_neg h, if_neg h]
    have gap : (if id < (if id < r.lo then r.lo else if id > r.hi then r.hi else id) then
        (if id < r.lo then r.lo else if id > r.hi then r.hi else id) - id
        else id - if id < r.lo then r.lo else if id > r.hi then r.hi else id) =
        if id < r.lo then r.lo - id else if id > r.hi then id - r.hi else 0 := by grind
    simp only [gap]

/-! The four outcomes of a fit. -/

/-- Leaves before `i` end below `x`, and the others start above it. -/
structure Slot (f : State) (x i : Nat) : Prop where
  inside : i ≤ f.leaves
  before : ∀ k, k < i → f.valueHi k < x
  after : ∀ k, i ≤ k → k < f.leaves → x < f.valueLo k

/-- The state with a new leaf at `i`. A merge stores it for no moment. -/
def inserted (f : State) (i x id : Nat) : State :=
  { f with
    valueLo := pick f.valueLo i x
    valueHi := pick f.valueHi i x
    idLo := pick f.idLo i id
    idHi := pick f.idHi i id
    leaves := f.leaves + 1 }

/-- The state with leaves `cut` and `cut + 1` replaced by their hull. -/
def joined (f : State) (cut : Nat) : State :=
  { f with
    valueLo := glue f.valueLo cut (f.valueLo cut)
    valueHi := glue f.valueHi cut (f.valueHi (cut + 1))
    idLo := glue f.idLo cut (min (f.idLo cut) (f.idLo (cut + 1)))
    idHi := glue f.idHi cut (max (f.idHi cut) (f.idHi (cut + 1)))
    leaves := f.leaves - 1 }

/-- The width of the smallest interval around the IDs of two neighbors. -/
def common (f : State) (k : Nat) : Nat :=
  max (f.idHi k) (f.idHi (k + 1)) - min (f.idLo k) (f.idLo (k + 1))

inductive Effect (f : State) (x id : Nat) : State → Step → Prop where
  | exception (i : Nat) (leaf : i < f.leaves) (value : f.valueLo i ≤ x ∧ x ≤ f.valueHi i)
      (before : ∀ k, k < i → f.valueHi k < x)
      (room : f.exceptions < 16) (far : Far (f.idLo i) (f.idHi i) id) :
      Effect f x id (record f x id) (i, 66, 0)
  | widen (i : Nat) (leaf : i < f.leaves) (value : f.valueLo i ≤ x ∧ x ≤ f.valueHi i)
      (before : ∀ k, k < i → f.valueHi k < x)
      (near : ¬(f.exceptions < 16 ∧ Far (f.idLo i) (f.idHi i) id)) :
      Effect f x id (widen f i id) (i, 65, 0)
  | insert (i : Nat) (slot : Slot f x i) (room : f.leaves < 64) :
      Effect f x id (inserted f i x id) (i, 64, 0)
  | merge (i cut : Nat) (slot : Slot f x i) (full : f.leaves = 64)
      (cheapest : First (common (inserted f i x id)) 64 cut) :
      Effect f x id (joined (inserted f i x id) cut)
        (i, cut, common (inserted f i x id) cut)

theorem price_common (f : State) (i x id : Nat) :
    price f.idLo f.idHi i id = common (inserted f i x id) := by
  funext k; exact cost_eq _ _ _ _

theorem merge_eq (f : State) (i x id : Nat) (hi : i ≤ 64) (hid : id ≤ maxWord)
    (full : f.leaves = 64) (words : ∀ k, f.idHi k ≤ maxWord) :
    ∃ cut, First (common (inserted f i x id)) 64 cut ∧
      merge f i x id = (joined (inserted f i x id) cut, cut, common (inserted f i x id) cut) := by
  obtain ⟨first, value⟩ := choose_first f.idLo f.idHi i id hi hid words
  rw [price_common f i x] at first value
  refine ⟨(choose f.idLo f.idHi i id).1, first, ?_⟩
  have pair : choose f.idLo f.idHi i id =
      ((choose f.idLo f.idHi i id).1, common (inserted f i x id) (choose f.idLo f.idHi i id).1) :=
    Prod.ext rfl value
  have small (a : Words) (cut : Nat) :
      smallest a i id cut = min (pick a i id cut) (pick a i id (cut + 1)) := by
    simp only [smallest, lower]; split <;> omega
  have large (a : Words) (cut : Nat) :
      largest a i id cut = max (pick a i id cut) (pick a i id (cut + 1)) := by
    simp only [largest, upper]; split <;> omega
  simp only [merge, join_eq, small, large]
  rw [Prod.mk.injEq]
  refine ⟨?_, pair⟩
  simp only [joined, inserted, full]

/-- The step is one of four, and nothing else happens. -/
theorem fit_effect {f : State} (h : Valid f) {x id : Nat} (hx : x ≤ maxWord) (hid : id ≤ maxWord) :
    Effect f x id (fit f x id).1 (fit f x id).2 := by
  obtain ⟨inside, small, large⟩ := locate_spec h hx
  have cap := h.leaves
  have capE := h.exceptions
  rw [fit, if_neg (by omega)]
  dsimp only
  generalize locate f.valueHi f.leaves x = i at inside small large
  split
  · rename_i hit
    have up := h.upright i hit.1
    split
    · rename_i far
      exact .exception i hit.1 ⟨hit.2, large i (Nat.le_refl _)⟩ small far.1
        ((outlier_iff up id).1 far.2)
    · rename_i near
      refine .widen i hit.1 ⟨hit.2, large i (Nat.le_refl _)⟩ small fun far => near ⟨far.1, ?_⟩
      exact (outlier_iff up id).2 far.2
  · rename_i miss
    rw [if_neg (by omega)]
    have slot : Slot f x i := by
      refine ⟨inside, small, fun k hk leaf => ?_⟩
      have first : x < f.valueLo i := by omega
      by_cases eq : k = i
      · subst eq; exact first
      · have := h.apart i k (by omega) leaf
        have := h.order i (by omega)
        omega
    rw [Source.insert]
    dsimp only
    rw [if_neg (by omega)]
    split
    · rename_i full
      obtain ⟨cut, first, eq⟩ := merge_eq f i x id (by omega) hid full fun k => (h.leafWords k).2.2.2
      rw [eq]
      exact .merge i cut slot full first
    · rename_i room
      have spare := fun k hk => h.spare k hk
      have same := h.spare f.leaves (Nat.le_refl _)
      rw [up_eq _ _ _ _ inside fun k hk => by rw [(spare k hk).1, same.1],
        up_eq _ _ _ _ inside fun k hk => by rw [(spare k hk).2.1, same.2.1],
        up_eq _ _ _ _ inside fun k hk => by rw [(spare k hk).2.2.1, same.2.2.1],
        up_eq _ _ _ _ inside fun k hk => by rw [(spare k hk).2.2.2, same.2.2.2]]
      exact .insert i slot (by omega)

/-! Order, neutral slots and capacities. -/

theorem inserted_ordered {f : State} (h : Ordered f) {i x id : Nat} (hx : x ≤ maxWord)
    (hid : id ≤ maxWord) (slot : Slot f x i) : Ordered (inserted f i x id) where
  exceptions := h.exceptions
  order k hk := by
    simp only [inserted] at hk ⊢
    simp only [pick]
    split
    · exact h.order k (by have := slot.inside; omega)
    · split
      · exact Nat.le_refl _
      · exact h.order (k - 1) (by omega)
  apart j k hjk hk := by
    have inside := slot.inside
    simp only [inserted] at hk ⊢
    simp only [pick]
    by_cases hj : j < i
    · rw [if_pos hj]
      by_cases hk' : k < i
      · rw [if_pos hk']; exact h.apart j k hjk (by omega)
      · rw [if_neg hk']
        by_cases eq : k = i
        · rw [if_pos eq]; exact slot.before j hj
        · rw [if_neg eq]; exact h.apart j (k - 1) (by omega) (by omega)
    · rw [if_neg hj, if_neg (show ¬k < i by omega), if_neg (show ¬k = i by omega)]
      by_cases eq : j = i
      · rw [if_pos eq]; exact slot.after (k - 1) (by omega) (by omega)
      · rw [if_neg eq]; exact h.apart (j - 1) (k - 1) (by omega) (by omega)
  upright k hk := by
    simp only [inserted] at hk ⊢
    simp only [pick]
    split
    · exact h.upright k (by have := slot.inside; omega)
    · split
      · exact Nat.le_refl _
      · exact h.upright (k - 1) (by omega)
  spare k hk := by
    have inside := slot.inside
    simp only [inserted] at hk ⊢
    simp only [pick, if_neg (show ¬k < i by omega), if_neg (show ¬k = i by omega)]
    exact h.spare (k - 1) (by omega)
  free := h.free
  leafWords k := by
    have a := h.leafWords k
    have b := h.leafWords (k - 1)
    simp only [inserted, pick]
    split
    · exact a
    · split
      · exact ⟨hx, hx, hid, hid⟩
      · exact b
  exceptionWords := h.exceptionWords

theorem joined_ordered {f : State} (h : Ordered f) {cut : Nat} (hc : cut + 1 < f.leaves) :
    Ordered (joined f cut) where
  exceptions := h.exceptions
  order k hk := by
    simp only [joined] at hk ⊢
    simp only [glue]
    have a := h.order cut (by omega)
    have b := h.apart cut (cut + 1) (by omega) hc
    have c := h.order (cut + 1) hc
    split
    · omega
    · split
      · exact h.order k (by omega)
      · exact h.order (k + 1) (by omega)
  apart j k hjk hk := by
    simp only [joined] at hk ⊢
    simp only [glue]
    by_cases hj : j < cut
    · rw [if_neg (show ¬j = cut by omega), if_pos hj]
      by_cases hk' : k = cut
      · rw [if_pos hk']; exact h.apart j cut hj (by omega)
      · rw [if_neg hk']
        split
        · exact h.apart j k hjk (by omega)
        · exact h.apart j (k + 1) (by omega) (by omega)
    · rw [if_neg (show ¬k = cut by omega), if_neg (show ¬k < cut by omega)]
      split
      · exact h.apart (cut + 1) (k + 1) (by omega) (by omega)
      · exact h.apart (j + 1) (k + 1) (by omega) (by omega)
  upright k hk := by
    simp only [joined] at hk ⊢
    simp only [glue]
    have a := h.upright cut (by omega)
    split
    · omega
    · split
      · exact h.upright k (by omega)
      · exact h.upright (k + 1) (by omega)
  spare k hk := by
    simp only [joined] at hk ⊢
    simp only [glue, if_neg (show ¬k = cut by omega), if_neg (show ¬k < cut by omega)]
    exact h.spare (k + 1) (by omega)
  free := h.free
  leafWords k := by
    have a := h.leafWords cut
    have b := h.leafWords (cut + 1)
    simp only [joined, glue]
    split
    · omega
    · split
      · exact h.leafWords k
      · exact h.leafWords (k + 1)
  exceptionWords := h.exceptionWords

theorem widen_apply (f : State) (i id : Nat) :
    (widen f i id).idLo = (fun k => if k = i then min (f.idLo i) id else f.idLo k) ∧
      (widen f i id).idHi = fun k => if k = i then max (f.idHi i) id else f.idHi k := by
  constructor <;> funext k <;> simp only [widen, shrink, extend] <;> split <;>
    by_cases h : k = i <;> simp only [write, h, if_true, if_false] <;> omega

theorem widen_ordered {f : State} (h : Ordered f) {i id : Nat} (hi : i < f.leaves)
    (hid : id ≤ maxWord) : Ordered (widen f i id) := by
  obtain ⟨lo, hi'⟩ := widen_apply f i id
  refine { h with upright := fun k hk => ?_, spare := fun k hk => ?_, leafWords := fun k => ?_ }
  · have := h.upright k hk
    rw [lo, hi']; dsimp only; split
    · subst k; omega
    · exact this
  · have hk : f.leaves ≤ k := hk
    have := h.spare k hk
    rw [lo, hi']
    simp only [if_neg (show ¬k = i by omega)]
    exact this
  · have a := h.leafWords k
    have b := h.leafWords i
    rw [lo, hi']; dsimp only; split
    · exact ⟨a.1, a.2.1, by omega, by omega⟩
    · exact a

theorem record_ordered {f : State} (h : Ordered f) {x id : Nat} (room : f.exceptions < 16)
    (hx : x ≤ maxWord) (hid : id ≤ maxWord) : Ordered (record f x id) := by
  refine { h with exceptions := ?_, free := fun k hk => ?_, exceptionWords := fun k => ?_ }
  · exact room
  · have hk : f.exceptions + 1 ≤ k := hk
    simp only [record, write, if_neg (show ¬k = f.exceptions by omega)]
    exact h.free k (by omega)
  · have := h.exceptionWords k
    simp only [record, write]
    split <;> omega

theorem effect_valid {f g : State} {x id : Nat} {s : Step} (h : Valid f) (hx : x ≤ maxWord)
    (hid : id ≤ maxWord) (e : Effect f x id g s) : Valid g := by
  cases e with
  | exception i leaf value before room far =>
    exact { record_ordered h.toOrdered room hx hid with leaves := h.leaves }
  | widen i leaf value before near =>
    exact { widen_ordered h.toOrdered leaf hid with leaves := h.leaves }
  | insert i slot room =>
    exact { inserted_ordered h.toOrdered hx hid slot with leaves := room }
  | merge i cut slot full cheapest =>
    have inside := cheapest.inside
    refine { joined_ordered (inserted_ordered h.toOrdered hx hid slot) ?_ with leaves := ?_ }
    · simp only [inserted]; omega
    · simp only [joined, inserted]; omega

/-! No pair is lost. -/

theorem inserted_held {f : State} {i x id : Nat} {v n : Nat}
    (held : Held f v n) : Held (inserted f i x id) v n := by
  rcases held with ⟨k, hk, held⟩ | held
  · refine .inl ⟨if k < i then k else k + 1, ?_, ?_⟩
    · simp only [inserted]; split <;> omega
    · simp only [inserted, pick]
      split
      · simpa only [if_pos (show k < i by assumption)] using held
      · simpa only [if_neg (show ¬k + 1 < i by omega), if_neg (show ¬k + 1 = i by omega),
          Nat.add_sub_cancel] using held
  · exact .inr held

theorem joined_held {f : State} (h : Ordered f) {cut : Nat} (hc : cut + 1 < f.leaves) {v n : Nat}
    (held : Held f v n) : Held (joined f cut) v n := by
  rcases held with ⟨k, hk, held⟩ | held
  · have a := h.order cut (by omega)
    have b := h.apart cut (cut + 1) (by omega) hc
    have c := h.order (cut + 1) hc
    refine .inl ⟨if k ≤ cut then k else k - 1, ?_, ?_⟩
    · simp only [joined]; split <;> omega
    · simp only [joined, glue]
      by_cases low : k ≤ cut
      · simp only [if_pos low]
        by_cases eq : k = cut
        · subst eq; simp only [if_true]; omega
        · simp only [if_neg eq, if_pos (show k < cut by omega)]; exact held
      · simp only [if_neg low]
        by_cases eq : k = cut + 1
        · subst eq; simp only [Nat.add_sub_cancel, if_true]; omega
        · simp only [if_neg (show ¬k - 1 = cut by omega), if_neg (show ¬k - 1 < cut by omega),
            show k - 1 + 1 = k by omega]
          exact held
  · exact .inr held

theorem effect_keeps {f g : State} {x id : Nat} {s : Step} (h : Valid f) (hx : x ≤ maxWord)
    (hid : id ≤ maxWord) (e : Effect f x id g s) {v n : Nat} (held : Held f v n) : Held g v n := by
  cases e with
  | exception i leaf value before room far =>
    rcases held with held | ⟨k, hk, held⟩
    · exact .inl held
    · refine .inr ⟨k, by simp only [record]; omega, ?_⟩
      simpa only [record, write, if_neg (show ¬k = f.exceptions by omega)] using held
  | widen i leaf value before near =>
    rcases held with ⟨k, hk, held⟩ | held
    · obtain ⟨lo, hi⟩ := widen_apply f i id
      refine .inl ⟨k, hk, held.1, held.2.1, ?_⟩
      rw [lo, hi]; dsimp only; split
      · subst k; omega
      · exact held.2.2
    · exact .inr held
  | insert i slot room => exact inserted_held held
  | merge i cut slot full cheapest =>
    have inside := cheapest.inside
    exact joined_held (inserted_ordered h.toOrdered hx hid slot)
      (by simp only [inserted]; omega) (inserted_held held)

theorem effect_new {f g : State} {x id : Nat} {s : Step} (h : Valid f) (hx : x ≤ maxWord)
    (hid : id ≤ maxWord) (e : Effect f x id g s) : Held g x id := by
  have fresh (i : Nat) (hi : i ≤ f.leaves) : Held (inserted f i x id) x id :=
    .inl ⟨i, by simp only [inserted]; omega, by
      simp only [inserted, pick, Nat.lt_irrefl, if_false, if_true]; omega⟩
  cases e with
  | exception i leaf value before room far =>
    exact .inr ⟨f.exceptions, by simp only [record]; omega, by simp [record, write]⟩
  | widen i leaf value before near =>
    obtain ⟨lo, hi⟩ := widen_apply f i id
    refine .inl ⟨i, leaf, value.1, value.2, ?_⟩
    rw [lo, hi]; simp only [if_true]; omega
  | insert i slot room => exact fresh i slot.inside
  | merge i cut slot full cheapest =>
    have inside := cheapest.inside
    exact joined_held (inserted_ordered h.toOrdered hx hid slot)
      (by simp only [inserted]; omega) (fresh i slot.inside)

/-! The Rust implementation takes the same step. -/

theorem view_leaf (f : State) (k : Nat) :
    (view f).leaves[k]? = if k < f.leaves then some (leafOf f k) else none := by
  simp only [view, List.getElem?_map]
  split <;> simp [*]

theorem view_length (f : State) : (view f).leaves.length = f.leaves := by simp [view]

theorem partition_eq (p : α → Bool) (xs : List α) (i : Nat) (hi : i ≤ xs.length)
    (before : ∀ k y, k < i → xs[k]? = some y → p y = true)
    (here : ∀ y, xs[i]? = some y → p y = false) : Reference.partition p xs = i := by
  induction xs generalizing i with
  | nil => simp only [List.length_nil] at hi; simp [Reference.partition]; omega
  | cons x xs ih =>
    rw [Reference.partition]
    cases i with
    | zero => have := here x rfl; simp [this]
    | succ i =>
      have := before 0 x (by omega) rfl
      rw [List.takeWhile_cons, if_pos this, List.length_cons]
      congr 1
      exact ih i (by simpa using hi) (fun k y hk hy => before (k + 1) y (by omega) hy)
        fun y hy => here y hy

theorem view_partition (f : State) {x i : Nat} (hi : i ≤ f.leaves)
    (before : ∀ k, k < i → f.valueHi k < x) (here : i < f.leaves → x ≤ f.valueHi i) :
    Reference.partition (fun leaf => decide (leaf.values.hi < x)) (view f).leaves = i := by
  refine partition_eq _ _ _ (by rw [view_length]; exact hi) (fun k y hk hy => ?_) fun y hy => ?_
  · rw [view_leaf, if_pos (by omega)] at hy
    obtain rfl := Option.some.inj hy
    exact decide_eq_true (before k hk)
  · rw [view_leaf] at hy
    split at hy
    · obtain rfl := Option.some.inj hy
      have := here (by assumption)
      exact decide_eq_false (by simp only [leafOf]; omega)
    · cases hy

theorem view_inserted (f : State) {i x id : Nat} (hi : i ≤ f.leaves) :
    (view (inserted f i x id)).leaves = (view f).leaves.insertIdx i ⟨point x, point id⟩ := by
  refine List.ext_getElem? fun k => ?_
  rw [List.getElem?_insertIdx, view_leaf, view_leaf, view_leaf, view_length]
  simp only [inserted, leafOf, pick, point]
  by_cases low : k < i
  · simp only [if_pos low, if_pos (show k < f.leaves by omega),
      if_pos (show k < f.leaves + 1 by omega)]
  · by_cases eq : k = i
    · subst eq
      simp only [Nat.lt_irrefl, if_false, if_true, if_pos hi,
        if_pos (show k < f.leaves + 1 by omega)]
    · simp only [if_neg low, if_neg eq]
      by_cases inside : k < f.leaves + 1
      · rw [if_pos inside, if_pos (by omega)]
      · rw [if_neg inside, if_neg (by omega)]

theorem leafAt_view (f : State) {k : Nat} (hk : k < f.leaves) :
    Reference.leafAt (view f).leaves k = leafOf f k := by
  rw [Reference.leafAt, List.getD, view_leaf, if_pos hk]; rfl

theorem view_joined {f : State} (h : Ordered f) {cut : Nat} (hc : cut + 1 < f.leaves) :
    (view (joined f cut)).leaves = Reference.join (view f).leaves cut := by
  have a := h.order cut (by omega)
  have b := h.apart cut (cut + 1) (by omega) hc
  have c := h.order (cut + 1) hc
  refine List.ext_getElem? fun k => ?_
  rw [Reference.join, leafAt_view f hc, view_leaf, List.getElem?_modify, List.getElem?_eraseIdx,
    view_leaf, view_leaf]
  simp only [joined, leafOf, glue]
  by_cases low : k < cut
  · simp [if_pos (show k < cut + 1 by omega), if_pos (show k < f.leaves by omega),
      if_pos (show k < f.leaves - 1 by omega), show ¬cut = k by omega, show ¬k = cut by omega, low]
  · by_cases eq : k = cut
    · subst eq
      simp only [if_pos (show k < k + 1 by omega), if_pos (show k < f.leaves by omega),
        if_pos (show k < f.leaves - 1 by omega), if_true, Reference.union]
      rw [Option.map_eq_map, Option.map_some,
        Nat.min_eq_left (show f.valueLo k ≤ f.valueLo (k + 1) by omega),
        Nat.max_eq_right (show f.valueHi k ≤ f.valueHi (k + 1) by omega)]
    · simp only [if_neg low, if_neg eq, if_neg (show ¬k < cut + 1 by omega),
        if_neg (show ¬cut = k by omega)]
      by_cases inside : k + 1 < f.leaves
      · rw [if_pos inside, if_pos (by omega)]; rfl
      · rw [if_neg inside, if_neg (by omega)]; rfl

theorem First.congr {p q : Nat → Nat} {n c : Nat} (h : First p n c)
    (eq : ∀ k, k < n → q k = p k) : First q n c := by
  have inside := h.inside
  exact ⟨inside, fun k hk => by rw [eq _ inside, eq _ hk]; exact h.least k hk,
    fun k hk => by rw [eq _ inside, eq _ (by omega)]; exact h.first k hk⟩

theorem effect_eq {f g : State} {x id : Nat} {s : Step} (h : Valid f) (hx : x ≤ maxWord)
    (hid : id ≤ maxWord) (e : Effect f x id g s) : view g = Reference.fit (view f) x id := by
  have capE : (view f).exceptions.length = f.exceptions := by simp [view]
  have hit (i : Nat) (leaf : i < f.leaves) (value : f.valueLo i ≤ x ∧ x ≤ f.valueHi i)
      (before : ∀ k, k < i → f.valueHi k < x) :
      Reference.fit (view f) x id =
        if f.exceptions < 16 && outlier id (f.idLo i) (f.idHi i) then
          { view f with exceptions := (view f).exceptions ++ [(x, id)] }
        else
          { view f with
            leaves := (view f).leaves.set i
              ⟨(leafOf f i).values, Reference.union (leafOf f i).ids (point id)⟩ } := by
    rw [Reference.fit, view_partition f (by omega) before fun _ => value.2, view_leaf, if_pos leaf]
    simp only [Option.filter_some, leafOf, value.1, decide_true, if_true, capE, outlier_eq]
  have miss (i : Nat) (slot : Slot f x i) :
      Reference.fit (view f) x id =
        if f.leaves + 1 > 64 then
          match Reference.minByKey (Reference.price (view (inserted f i x id)).leaves)
            (List.range 64) with
          | some cut =>
            { view f with leaves := Reference.join (view (inserted f i x id)).leaves cut }
          | none => { view f with leaves := (view (inserted f i x id)).leaves }
        else { view f with leaves := (view (inserted f i x id)).leaves } := by
    have past : i < f.leaves → x ≤ f.valueHi i := fun leaf => by
      have := slot.after i (Nat.le_refl _) leaf
      have := h.order i leaf
      omega
    have none : ((view f).leaves[i]?.filter fun leaf => decide (leaf.values.lo ≤ x)) = none := by
      rw [view_leaf]
      split
      · rename_i leaf
        have := slot.after i (Nat.le_refl _) leaf
        simp [leafOf]; omega
      · rfl
    rw [Reference.fit, view_partition f slot.inside slot.before past]
    simp only [none, ← view_inserted f slot.inside, view_length]
    rfl
  cases e with
  | exception i leaf value before room far =>
    rw [hit i leaf value before, if_pos (by
      simp [room, (outlier_iff (h.upright i leaf) id).2 far])]
    simp only [view, record, List.range_succ, List.map_append, List.map_cons, List.map_nil, write,
      if_true, Reference.Field.mk.injEq]
    refine ⟨rfl, ?_⟩
    congr 1
    refine List.map_congr_left fun k hk => ?_
    rw [List.mem_range] at hk
    rw [if_neg (by omega), if_neg (by omega)]
  | widen i leaf value before near =>
    rw [hit i leaf value before, if_neg (by
      simp only [Bool.and_eq_true, decide_eq_true_eq, outlier_iff (h.upright i leaf)]
      exact near)]
    obtain ⟨lo, hi⟩ := widen_apply f i id
    suffices eq : (view (widen f i id)).leaves = (view f).leaves.set i
        ⟨(leafOf f i).values, Reference.union (leafOf f i).ids (point id)⟩ by
      rw [← eq]; rfl
    refine List.ext_getElem? fun k => ?_
    rw [List.getElem?_set, view_leaf, view_leaf, view_length]
    simp only [leafOf, lo, hi]
    by_cases eq : k = i
    · subst eq
      simp only [if_true, if_pos leaf, show (widen f k id).leaves = f.leaves from rfl]
      rfl
    · simp only [if_neg eq, if_neg (show ¬i = k by omega)]
      rfl
  | insert i slot room => rw [miss i slot, if_neg (by omega)]; rfl
  | merge i cut slot full cheapest =>
    have inside := cheapest.inside
    have big : (inserted f i x id).leaves = 65 := by simp only [inserted]; omega
    rw [miss i slot, if_pos (by omega)]
    obtain ⟨c, eq, first⟩ := minByKey_first (Reference.price (view (inserted f i x id)).leaves) 63
    have same : c = cut := by
      refine First.unique (first.congr fun k hk => ?_) cheapest
      rw [Reference.price, leafAt_view _ (by omega), leafAt_view _ (by omega)]
      rfl
    subst same
    rw [eq]
    simp only [← view_joined (inserted_ordered h.toOrdered hx hid slot) (by omega : c + 1 < _)]
    rfl

/-- One step of the flat state is one step of the Rust implementation. -/
theorem fit_eq {f : State} (h : Valid f) {x id : Nat} (hx : x ≤ maxWord) (hid : id ≤ maxWord) :
    view (f.fit x id) = Reference.fit (view f) x id :=
  effect_eq h hx hid (fit_effect h hx hid)

theorem fit_valid {f : State} (h : Valid f) {x id : Nat} (hx : x ≤ maxWord) (hid : id ≤ maxWord) :
    Valid (f.fit x id) :=
  effect_valid h hx hid (fit_effect h hx hid)

/-! Any sequence of fits from the initial state. -/

abbrev Pairs := List (Nat × Nat)

def run (pairs : Pairs) : State := pairs.foldl (fun f p => f.fit p.1 p.2) new

def runReference (pairs : Pairs) : Reference.Field :=
  pairs.foldl (fun f p => Reference.fit f p.1 p.2) Reference.new

/-- Values and IDs are unsigned 32-bit words. -/
def Fits (pairs : Pairs) : Prop := ∀ p ∈ pairs, p.1 ≤ maxWord ∧ p.2 ≤ maxWord

theorem new_valid : Valid new where
  leaves := by simp [new]
  exceptions := by simp [new]
  order k hk := by simp [new] at hk
  apart j k _ hk := by simp [new] at hk
  upright k hk := by simp [new] at hk
  spare k _ := ⟨rfl, rfl, rfl, rfl⟩
  free k _ := ⟨rfl, rfl⟩
  leafWords k := by simp [new]
  exceptionWords k := by simp [new]

theorem run_append (pairs : Pairs) (p : Nat × Nat) :
    run (pairs ++ [p]) = (run pairs).fit p.1 p.2 := by simp [run]

/-- Induction over the stream, last pair first. -/
theorem stream {motive : Pairs → Prop} (nil : motive [])
    (snoc : ∀ pairs p, motive pairs → motive (pairs ++ [p])) (pairs : Pairs) : motive pairs := by
  have go (rest : Pairs) : ∀ pairs, motive pairs → motive (pairs ++ rest) := by
    induction rest with
    | nil => intro pairs h; simpa using h
    | cons p rest ih =>
      intro pairs h
      have := ih _ (snoc pairs p h)
      simpa using this
  simpa using go pairs [] nil

/-- Capacities, order and neutral slots hold in every reachable state. -/
theorem run_valid {pairs : Pairs} (h : Fits pairs) : Valid (run pairs) := by
  induction pairs using stream with
  | nil => exact new_valid
  | snoc pairs p ih =>
    rw [run_append]
    obtain ⟨hx, hid⟩ := h p (by simp)
    exact fit_valid (ih fun q hq => h q (by simp [hq])) hx hid

/-- Both implementations hold the same state after every sequence of fits. -/
theorem run_eq {pairs : Pairs} (h : Fits pairs) : view (run pairs) = runReference pairs := by
  induction pairs using stream with
  | nil => rfl
  | snoc pairs p ih =>
    have before : Fits pairs := fun q hq => h q (by simp [hq])
    obtain ⟨hx, hid⟩ := h p (by simp)
    rw [run_append, fit_eq (run_valid before) hx hid, ih before]
    simp [runReference]

/-- Every fitted pair is held by a leaf or recorded as an exception. -/
theorem coverage {pairs : Pairs} (h : Fits pairs) :
    ∀ p ∈ pairs, Held (run pairs) p.1 p.2 := by
  induction pairs using stream with
  | nil => intro p hp; cases hp
  | snoc pairs p ih =>
    have before : Fits pairs := fun q hq => h q (by simp [hq])
    obtain ⟨hx, hid⟩ := h p (by simp)
    have valid := run_valid before
    rw [run_append]
    intro q hq
    rcases List.mem_append.1 hq with hq | hq
    · exact effect_keeps valid hx hid (fit_effect valid hx hid) (ih before q hq)
    · obtain rfl := List.mem_singleton.1 hq
      exact effect_new valid hx hid (fit_effect valid hx hid)

end Kasumi.LearnedField
