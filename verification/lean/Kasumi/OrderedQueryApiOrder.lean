import Kasumi.OrderedQueryApiHeap

namespace Kasumi.OrderedQueryApi.Heap

/-- Heap order on each edge whose parent number is at least start and whose
    child lies before the exclusive active boundary, in the real array layout. -/
def Edges (le : A → A → Prop) (s : Array A) (start stop : Nat) : Prop :=
  ∀ j, 0 < j → j < stop → start ≤ (j-1)/2 →
    ∀ child ∈ s[j]?, ∀ parent ∈ s[(j-1)/2]?, le child parent

@[simp] theorem swap_size (s : Array A) (i j : Nat) : (swap s i j).size = s.size :=
  (swap_perm s i j).size_eq

theorem sift_perm (lt : A → A → Bool) (root stop : Nat) (s : Array A) :
    (sift lt root stop s).Perm s := rotate_perm ..

@[simp] theorem sift_size (lt : A → A → Bool) (root stop : Nat) (s : Array A) :
    (sift lt root stop s).size = s.size := (sift_perm ..).size_eq

theorem swap_frame (s : Array A) (i j k : Nat) (ik : i ≠ k) (jk : j ≠ k) :
    (swap s i j)[k]? = s[k]? := by
  unfold swap
  split
  · split
    · simp [Array.getElem?_swap, ik, jk]
    · rfl
  · rfl

theorem swap_right (s : Array A) (i j : Nat) (hi : i < s.size) (hj : j < s.size) :
    (swap s i j)[j]? = s[i]? := by
  simp [swap, hi, hj, getElem?_pos]

private theorem down_bound (lt : A → A → Bool) (s : Array A) (stop fuel node : Nat)
    (inside : node < stop) : down lt s stop fuel node < stop := by
  induction fuel generalizing node with
  | zero => exact inside
  | succ fuel ih =>
    simp only [down]
    split
    · apply ih
      split
      · rename_i h
        simp only [Bool.and_eq_true, decide_eq_true_eq] at h
        exact h.1
      · assumption
    · exact inside

private theorem up_bound (lt : A → A → Bool) (s : Array A) (root fuel node : Nat) :
    up lt s root fuel node ≤ node := by
  induction fuel generalizing node with
  | zero => exact Nat.le_refl _
  | succ fuel ih =>
    simp only [up]
    split
    · exact Nat.le_trans (ih _) (by omega)
    · exact Nat.le_refl _

private theorem rotate_frame (s : Array A) (root node fuel i : Nat)
    (hr : root < i) (hn : node < i) : (rotate root fuel node s)[i]? = s[i]? := by
  induction fuel generalizing s node with
  | zero => rfl
  | succ fuel ih =>
    simp only [rotate]
    split
    · rw [ih _ _ (by omega), swap_frame _ _ _ _ (by omega) (by omega)]
    · rfl

theorem sift_frame (lt : A → A → Bool) (root stop i : Nat) (s : Array A)
    (inside : root < stop) (outside : stop ≤ i) : (sift lt root stop s)[i]? = s[i]? := by
  unfold sift
  apply rotate_frame _ _ _ _ _ (by omega)
  have lower := down_bound lt s stop stop root inside
  have upper := up_bound lt s root stop (down lt s stop stop root)
  omega

end Kasumi.OrderedQueryApi.Heap
