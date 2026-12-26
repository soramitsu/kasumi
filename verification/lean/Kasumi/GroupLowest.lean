import Kasumi.GroupLowestSource

namespace Kasumi.GroupLowest
open Source

/-- The native Boolean entries agree with testing the source byte tags. -/
theorem predicate_eq : makoto = tagged := by
  unfold makoto tagged
  congr 1
  · funext c
    by_cases h : c = 1 <;> simp [h]
  · funext n c
    by_cases h : n < c <;> simp [h]

theorem stop_iff (cutoff : Nat) : makoto.stop cutoff = true ↔ cutoff = 1 := by
  simp [makoto]

theorem replace_iff (count cutoff : Nat) :
    makoto.replace count cutoff = true ↔ count < cutoff := by
  simp [makoto]

/-- Both implementations make the same decisions for every input, even
when the supplied counts would not occur in a scalar partition. -/
theorem decisions_eq : makoto = rust := by
  unfold makoto rust
  congr 1

theorem page_eq (heapify : List Entry → List Entry) (limit : Nat) (xs : List Entry) :
    page makoto heapify limit xs = page rust heapify limit xs := by
  rw [decisions_eq]

/-- Smaller counts win, then earlier keys in the requested tie order. -/
def Before (a b : Entry) : Prop := a.1 < b.1 ∨ (a.1 = b.1 ∧ a.2 < b.2)

def Beats (kept lost : List Entry) : Prop := ∀ a ∈ kept, ∀ b ∈ lost, Before a b

/-- Among distinct entries the root ranks last. The Rust binary heap
owns the reordering after the initial pushes and each replacement. -/
def RootLast : List Entry → Prop
  | [] => True
  | w :: ws => ∀ x ∈ ws, Before x w

structure MaxHeap (heapify : List Entry → List Entry) : Prop where
  perm : ∀ xs, (heapify xs).Perm xs
  root : ∀ xs, xs.Nodup → RootLast (heapify xs)

/-- The resulting page has the right size and partitions the complete
input into winners and losers, keeping exactly the best entries. -/
def Selected (xs : List Entry) (limit : Nat) (out : List Entry) : Prop :=
  out.length = limit ∧ ∃ rest, (out ++ rest).Perm xs ∧ Beats out rest

private theorem trans {a b c : Entry} (ab : Before a b) (bc : Before b c) :
    Before a c := by unfold Before at *; omega

private theorem all_before {w x : Entry} {ws : List Entry} (root : RootLast (w :: ws))
    (wx : Before w x) : ∀ a ∈ w :: ws, Before a x := by
  intro a ha
  rcases List.mem_cons.mp ha with rfl | h
  · exact wx
  · exact trans (root a h) wx

/-- A later positive posting, including another singleton, cannot
displace any current winner when the worst count reaches one. -/
theorem stop_safe (w : Entry) (ws xs : List Entry) (root : RootLast (w :: ws))
    (stop : makoto.stop w.1 = true) (positive : ∀ x ∈ xs, 1 ≤ x.1)
    (later : ∀ x ∈ xs, w.2 < x.2) : Beats (w :: ws) xs := by
  intro a ha x hx
  apply all_before root _ a ha
  have := (stop_iff _).mp stop
  have := positive x hx
  have := later x hx
  unfold Before
  omega

/-- For the next posting a strict improvement in count is necessary
and sufficient to rank ahead of the current worst entry. -/
theorem replace_before (x w : Entry) (tie : w.2 < x.2) :
    makoto.replace x.1 w.1 = true ↔ Before x w := by
  rw [replace_iff]
  unfold Before
  omega

private theorem walk_selected {heapify : List Entry → List Entry} (heap : MaxHeap heapify)
    (xs kept lost : List Entry) (positive : ∀ x ∈ xs, 1 ≤ x.1)
    (ordered : xs.Pairwise fun a b => a.2 < b.2)
    (later : ∀ a ∈ kept, ∀ b ∈ xs, a.2 < b.2)
    (nonempty : 0 < kept.length) (unique : kept.Nodup)
    (root : RootLast kept) (ahead : Beats kept lost) :
    Selected (kept ++ xs ++ lost) kept.length (walk makoto heapify xs kept) := by
  induction xs generalizing kept lost with
  | nil =>
    simp only [walk, List.append_nil]
    exact ⟨rfl, lost, .refl _, ahead⟩
  | cons x xs ih =>
    cases kept with
    | nil => simp at nonempty
    | cons w ws =>
      obtain ⟨first, tail⟩ := List.pairwise_cons.mp ordered
      have rest : ∀ a ∈ xs, 1 ≤ a.1 := fun a ha => positive a (by simp [ha])
      have time := later w (by simp) x (by simp)
      simp only [walk]
      split
      next stop =>
        have done_ := stop_safe w ws (x :: xs) root stop positive (later w (by simp))
        refine ⟨rfl, (x :: xs) ++ lost, by simp, ?_⟩
        intro a ha b hb
        exact (List.mem_append.mp hb).elim (done_ a ha b) (ahead a ha b)
      split
      next take =>
        have better := (replace_before x w time).mp take
        have fresh : (x :: ws).Nodup := by
          refine List.nodup_cons.mpr ⟨?_, (List.nodup_cons.mp unique).2⟩
          intro h
          exact Nat.lt_irrefl _ (later x (by simp [h]) x (by simp))
        have p := heap.perm (x :: ws)
        have len : (heapify (x :: ws)).length = (w :: ws).length := p.length_eq
        have step := ih (heapify (x :: ws)) (w :: lost) rest tail
        have next : ∀ a ∈ heapify (x :: ws), ∀ b ∈ xs, a.2 < b.2 := by
          intro a ha b hb
          rcases List.mem_cons.mp (p.mem_iff.mp ha) with rfl | h
          · exact first b hb
          · exact later a (by simp [h]) b (by simp [hb])
        have wins : Beats (heapify (x :: ws)) (w :: lost) := by
          intro a ha b hb
          have aw : Before a w := by
            rcases List.mem_cons.mp (p.mem_iff.mp ha) with rfl | h
            · exact better
            · exact root a h
          rcases List.mem_cons.mp hb with rfl | h
          · exact aw
          · exact trans aw (ahead w (by simp) b h)
        obtain ⟨n, ys, perm, result⟩ :=
          step next (by omega) (p.nodup_iff.mpr fresh) (heap.root _ fresh) wins
        refine ⟨n.trans len, ys, perm.trans ?_, result⟩
        apply List.Perm.trans ((p.append_right xs).append_right (w :: lost))
        apply List.Perm.trans List.perm_middle
        simp only [List.cons_append, List.append_assoc]
        exact List.Perm.cons _ List.perm_middle.symm
      next skip =>
        have after := mt (replace_before x w time).mpr skip
        have wx : Before w x := by unfold Before at *; omega
        have wins : Beats (w :: ws) (x :: lost) := by
          intro a ha b hb
          rcases List.mem_cons.mp hb with rfl | h
          · exact all_before root wx a ha
          · exact ahead a ha b h
        obtain ⟨n, ys, perm, result⟩ := ih (w :: ws) (x :: lost) rest tail
          (fun a ha b hb => later a ha b (by simp [hb])) nonempty unique root wins
        refine ⟨n, ys, perm.trans ?_, result⟩
        rw [List.append_assoc, List.append_assoc]
        exact List.Perm.append_left _ List.perm_middle

/-- Initializing the heap with the first limit entries, then processing
the remaining postings, selects the exact lowest-count page. -/
theorem lowest_page {heapify : List Entry → List Entry} (heap : MaxHeap heapify)
    (xs : List Entry) (limit : Nat) (nonempty : 0 < limit) (fits : limit ≤ xs.length)
    (positive : ∀ x ∈ xs, 1 ≤ x.1) (ordered : xs.Pairwise fun a b => a.2 < b.2) :
    Selected xs limit (page makoto heapify limit xs) := by
  rw [← List.take_append_drop limit xs] at ordered
  obtain ⟨first, tail, later⟩ := List.pairwise_append.mp ordered
  have uniq : (xs.take limit).Nodup := first.imp (by intro a b h eq; subst b; omega)
  have p := heap.perm (xs.take limit)
  have len := p.length_eq.trans (List.length_take_of_le fits)
  obtain ⟨n, ys, perm, result⟩ := walk_selected heap (xs.drop limit) (heapify (xs.take limit)) []
    (fun x hx => positive x (List.mem_of_mem_drop hx)) tail
    (fun a ha => later a (p.mem_iff.mp ha)) (by omega) (p.nodup_iff.mpr uniq)
    (heap.root _ uniq) (by simp [Beats])
  refine ⟨n.trans len, ys, perm.trans ?_, result⟩
  rw [List.append_nil]
  simpa using p.append_right (xs.drop limit)

end Kasumi.GroupLowest
