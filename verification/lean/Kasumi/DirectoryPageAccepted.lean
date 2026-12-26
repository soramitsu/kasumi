import Kasumi.DirectoryPage

namespace Kasumi.DirectoryPage
open Source

/-! What an accepted page holds. -/

abbrev isLeaf (s : Bytes) : Bool := byte s 44 = 0
abbrev count (s : Bytes) : Nat := half s 46
abbrev used (s : Bytes) : Nat := quad s 48

/-- Where entry `index` starts, and its key. -/
abbrev start (s : Bytes) (index : Nat) : Nat := entryAt s (isLeaf s) index
abbrev keyNo (s : Bytes) (index : Nat) : Key := keyAt s (start s index)

/-- The entries below the first `n` children, or `n` on a leaf. -/
def below' (s : Bytes) : Nat → Nat
  | 0 => 0
  | n + 1 => below' s n + counted s (isLeaf s) (start s n)

/-- An accepted page is a header, `count` complete entries without a gap, whose
keys increase strictly, and zeros. The entry counts add up to the header's. -/
structure Accepted (s : Bytes) (ceiling : Nat) : Prop where
  size : 64 ≤ used s ∧ used s ≤ s.length ∧ s.length ≤ 16384
  some : 0 < count s
  level : byte s 44 < 48
  generation : 0 < word s 36 ∧ word s 36 ≤ ceiling
  clear : clear s (used s)
  key : ∀ i < count s, KeyOk s (used s) (start s i)
  fits : ∀ i < count s, start s (i + 1) ≤ used s
  value : ∀ i < count s, if isLeaf s
    then valueStatus s (keyEnd s (start s i)) (byte s (start s i + 4)) (word s 36) = 0
    else childStatus s (keyEnd s (start s i)) (below' s i) = 0
  stop : start s (count s) = used s
  total : below' s (count s) = word s 52
  rising : ∀ i, i + 1 < count s → (keyNo s i).compare (keyNo s (i + 1)) = .lt

theorem start_low (s : Bytes) (i : Nat) : 64 + 37 * i ≤ start s i := by
  induction i with
  | zero => simp [start, entryAt]
  | succ i ih => have := next_after s (isLeaf s) (start s i); simp only [start, entryAt] at *; omega

theorem start_mono (s : Bytes) {i j : Nat} (h : i ≤ j) : start s i ≤ start s j := by
  induction h with
  | refl => exact Nat.le_refl _
  | step _ ih =>
    rename_i j _
    have := next_after s (isLeaf s) (start s j); simp only [start, entryAt] at *; omega

theorem body_zero {s : Bytes} {used generation pos prior total : Nat} {leaf : Bool}
    (h : bodyStatus s used leaf generation pos prior total = 0) :
    next s leaf pos ≤ used ∧ (prior ≠ 0 → rises s prior pos) ∧
      (if leaf then valueStatus s (keyEnd s pos) (byte s (pos + 4)) generation = 0
        else childStatus s (keyEnd s pos) total = 0) := by
  simp only [bodyStatus] at h
  split at h; · omega
  split at h; · omega
  rename_i order
  refine ⟨by omega, fun some => Decidable.byContradiction fun no => order ⟨some, no⟩, ?_⟩
  split at h <;> rename_i kind <;> simp [kind, h]

theorem walk_zero (s : Bytes) (hu : used s ≤ s.length) (generation total left index prior : Nat)
    (first : prior = 0 ∧ index = 0 ∨ 0 < index ∧ prior = start s (index - 1) ∧ KeyOk s (used s) prior)
    (h : walk s (used s) (isLeaf s) generation total (start s index) left prior (below' s index) = 0) :
    (∀ i, index ≤ i → i < index + left → KeyOk s (used s) (start s i) ∧ start s (i + 1) ≤ used s ∧
      (0 < i → (keyNo s (i - 1)).compare (keyNo s i) = .lt) ∧
      (if isLeaf s then valueStatus s (keyEnd s (start s i)) (byte s (start s i + 4)) generation = 0
        else childStatus s (keyEnd s (start s i)) (below' s i) = 0)) ∧
      start s (index + left) = used s ∧ below' s (index + left) = total := by
  induction left generalizing index prior with
  | zero =>
    simp only [walk] at h
    split at h; · omega
    exact ⟨fun i _ _ => by omega, by simp only [Nat.add_zero]; omega, by simp only [Nat.add_zero]; omega⟩
  | succ left ih =>
    simp only [walk] at h
    split at h; · exact absurd h (by assumption)
    split at h; · exact absurd h (by assumption)
    rename_i key body
    have ok := keyStatus_zero.mp (Decidable.not_not.mp key)
    obtain ⟨fits, order, value⟩ := body_zero (Decidable.not_not.mp body)
    obtain ⟨rest, stop, sum⟩ := ih (index + 1) (start s index) (.inr ⟨by omega, by simp, ok⟩) h
    refine ⟨fun i low high => ?_, by rw [show index + (left + 1) = index + 1 + left by omega]; exact stop,
      by rw [show index + (left + 1) = index + 1 + left by omega]; exact sum⟩
    by_cases same : i = index
    · subst same
      refine ⟨ok, fits, fun some => ?_, value⟩
      rcases first with ⟨_, zero⟩ | ⟨_, prev, good⟩
      · omega
      · have low := start_low s (i - 1)
        show (keyAt s (start s (i - 1))).compare (keyAt s (start s i)) = .lt
        rw [← prev]
        exact (rises_iff hu good ok).mp (order (by omega))
    · exact rest i (by omega) (by omega)

theorem accepted_of {s : Bytes} {ceiling : Nat} (small : s.length ≤ 16384) (bound : bounded s ceiling)
    (h : entriesStatus s = 0) : Accepted s ceiling := by
  obtain ⟨some, top, level, count, low, high, clear⟩ := bound
  obtain ⟨all, stop, total⟩ := walk_zero s high (word s 36) (word s 52) (half s 46) 0 0 (.inl ⟨rfl, rfl⟩) h
  simp only [Nat.zero_add] at all stop total
  exact ⟨⟨low, high, small⟩, Nat.pos_of_ne_zero count, level, ⟨some, top⟩, clear, fun i h => (all i (by omega) h).1,
    fun i h => (all i (by omega) h).2.1, fun i h => (all i (by omega) h).2.2.2, stop, total,
    fun i h => (all (i + 1) (by omega) h).2.2.1 (by omega)⟩

theorem status_small (s group : Bytes) (ceiling : Nat) : pageStatus s group ceiling ≤ 15 := by
  have key (used pos : Nat) : keyStatus s used pos ≤ 15 := by
    simp only [keyStatus]; repeat' split
    all_goals omega
  have value (v kind generation : Nat) : valueStatus s v kind generation ≤ 15 := by
    simp only [valueStatus]; repeat' split
    all_goals omega
  have child (v total : Nat) : childStatus s v total ≤ 15 := by
    simp only [childStatus]; repeat' split
    all_goals omega
  have body (used : Nat) (leaf : Bool) (generation pos prior total : Nat) :
      bodyStatus s used leaf generation pos prior total ≤ 15 := by
    simp only [bodyStatus]
    split; · omega
    split; · omega
    split
    · exact value _ _ _
    · exact child _ _
  have walks (used : Nat) (leaf : Bool) (generation entries pos left prior total : Nat) :
      walk s used leaf generation entries pos left prior total ≤ 15 := by
    induction left generalizing pos prior total with
    | zero => simp only [walk]; split <;> omega
    | succ left ih =>
      simp only [walk]
      split; · exact key _ _
      split; · exact body _ _ _ _ _ _
      exact ih _ _ _
  simp only [pageStatus]
  split; · omega
  split; · omega
  exact walks _ _ _ _ _ _ _ _

/-- A result of at least 64 stands for an accepted page and is never confused
with a status. The page then is what `Accepted` says. -/
theorem accepted (s group : Bytes) (ceiling : Nat) (small : s.length ≤ 16384)
    (ok : 64 ≤ validate s group ceiling) :
    headed s group ∧ Accepted s ceiling ∧ validate s group ceiling = samples s (isLeaf s) (count s) := by
  have low := status_small s group ceiling
  have zero : pageStatus s group ceiling = 0 := by
    refine Decidable.byContradiction fun h => ?_
    simp only [validate] at ok
    rw [if_pos h] at ok; omega
  have result : validate s group ceiling = samples s (isLeaf s) (count s) := by
    simp only [validate]; rw [if_neg (by omega)]
  simp only [pageStatus] at zero
  split at zero; · omega
  rename_i head
  split at zero; · omega
  rename_i bound
  exact ⟨Classical.not_not.mp head, accepted_of small (Classical.not_not.mp bound) zero, result⟩

/-- The keys of an accepted page increase strictly from any entry to any later one. -/
theorem Accepted.increasing {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) {i j : Nat} (h : i < j)
    (last : j < count s) : (keyNo s i).compare (keyNo s j) = .lt := by
  induction j with
  | zero => omega
  | succ j ih =>
    have step := page.rising j last
    by_cases same : i = j
    · exact same ▸ step
    · exact Key.trans (ih (by omega) (by omega)) step

end Kasumi.DirectoryPage
