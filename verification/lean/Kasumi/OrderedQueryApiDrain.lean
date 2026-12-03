import Kasumi.HeapOrder

namespace Kasumi.OrderedQueryApi.Heap

/-- Every row preceding a row in the extracted suffix is at most that row. -/
private def Extracted (le : A → A → Prop) (s : Array A) (boundary : Nat) : Prop :=
  ∀ i j, i < j → boundary ≤ j → j < s.size →
    ∀ x ∈ s[i]?, ∀ y ∈ s[j]?, le x y

private theorem prefix_origin (a b : Array A) (n i : Nat) (x : A) (inside : i < n)
    (perm : b.Perm a) (frame : ∀ j, n ≤ j → b[j]? = a[j]?) (row : x ∈ b[i]?) :
    ∃ j, j < n ∧ x ∈ a[j]? := by
  have suffixEq : b.toList.drop n = a.toList.drop n := by
    apply List.ext_getElem?
    intro k
    simpa only [List.getElem?_drop, Array.getElem?_toList] using frame (n+k) (by omega)
  have before : (b.toList.take n).Perm (a.toList.take n) := by
    apply (List.perm_append_right_iff (a.toList.drop n)).mp
    rw [← suffixEq, List.take_append_drop, suffixEq, List.take_append_drop]
    exact Array.perm_iff_toList_perm.mp perm
  have m : x ∈ b.toList.take n := List.mem_of_getElem? (i := i) (by
    simpa only [List.getElem?_take_of_lt inside, Array.getElem?_toList] using row)
  obtain ⟨j, h⟩ := List.mem_iff_getElem?.mp (before.mem_iff.mp m)
  by_cases bound : j < n
  · exact ⟨j, bound, by simpa only [List.getElem?_take_of_lt bound, Array.getElem?_toList] using h⟩
  · simp [List.getElem?_take, bound] at h

private theorem maximum (le : A → A → Prop) (s : Array A) (stop : Nat) (within : stop ≤ s.size)
    (refl : ∀ a, le a a) (trans : ∀ {a b c}, le a b → le b c → le a c)
    (edges : Edges le s 0 stop) (i : Nat) (inside : i < stop)
    (x y : A) (hx : x ∈ s[i]?) (hy : y ∈ s[0]?) : le x y := by
  induction i using Nat.strongRecOn generalizing x with
  | ind i ih =>
    by_cases iz : i = 0
    · subst i
      rw [Option.mem_def] at hx hy
      have xy : x = y := Option.some.inj (hx.symm.trans hy)
      exact xy ▸ refl _
    · have parentBounds : (i-1)/2 < s.size := by omega
      let p := s[(i-1)/2]
      have hp : p ∈ s[(i-1)/2]? := getElem?_pos s ((i-1)/2) parentBounds
      exact trans (edges i (by omega) inside (by omega) _ hx _ hp)
        (ih _ (by omega) (by omega) p hp)

private abbrev Restore (lt : A → A → Bool) (le : A → A → Prop) : Prop :=
  ∀ root stop (s : Array A), root < stop → stop ≤ s.size → Edges le s (root+1) stop →
    Edges le (sift lt root stop s) root stop

private theorem build_heap (lt : A → A → Bool) (le : A → A → Prop) (restore : Restore lt le)
    (n k : Nat) (s : Array A) (size : s.size = n) (valid : k ≤ n/2) (edges : Edges le s k n) :
    let built := (List.range k).reverse.foldl (fun s r => sift lt r n s) s
    built.size = n ∧ Edges le built 0 n := by
  induction k generalizing s with
  | zero => simpa using And.intro size edges
  | succ k ih =>
    simp only [List.range_succ, List.reverse_append, List.reverse_singleton, List.singleton_append,
      List.foldl_cons]
    apply ih _ (by simpa) (by omega)
    exact restore k n s (by omega) (by omega) edges

private theorem drain_step (lt : A → A → Bool) (le : A → A → Prop) (restore : Restore lt le)
    (refl : ∀ x, le x x) (trans : ∀ {x y z}, le x y → le y z → le x z)
    (s : Array A) (k : Nat) (nonzero : 0 < k) (size : k+1 ≤ s.size)
    (edges : Edges le s 0 (k+1)) (suffix : Extracted le s (k+1)) :
    let t := sift lt 0 k (swap s 0 k)
    Edges le t 0 k ∧ Extracted le t k := by
  let t := sift lt 0 k (swap s 0 k)
  have tSize : t.size = s.size := by simp [t]
  have perm : t.Perm s := (sift_perm ..).trans (swap_perm ..)
  have frame : ∀ j, k < j → t[j]? = s[j]? := by
    intro j hj
    rw [show t[j]? = (swap s 0 k)[j]? from sift_frame _ _ _ _ _ nonzero (by omega)]
    exact swap_frame _ _ _ _ (by omega) (by omega)
  have moved : t[k]? = s[0]? := by
    rw [show t[k]? = (swap s 0 k)[k]? from sift_frame _ _ _ _ _ nonzero (by omega)]
    exact swap_right _ _ _ (by omega) (by omega)
  have childEdges : Edges le (swap s 0 k) 1 k := by
    intro j pos hj parent x hx y hy
    rw [swap_frame s 0 k j (by omega) (by omega)] at hx
    rw [swap_frame s 0 k ((j-1)/2) (by omega) (by omega)] at hy
    exact edges j pos (by omega) (by omega) _ hx _ hy
  refine ⟨restore 0 k _ nonzero (by simp; omega) childEdges, ?_⟩
  change Extracted le t k
  intro i j ij kj js x xi y yj
  rw [tSize] at js
  by_cases eq : j = k
  · subst j
    rw [moved] at yj
    obtain ⟨h, hh, hx⟩ := prefix_origin s t (k+1) i x (by omega) perm (fun j h => frame j (by omega)) xi
    exact maximum le s (k+1) size refl trans edges h hh x y hx yj
  · rw [frame j (by omega)] at yj
    obtain ⟨h, hh, hx⟩ := prefix_origin s t j i x ij perm (fun j' h => frame j' (by omega)) xi
    exact suffix h j hh (by omega) js x hx y yj

private theorem drain_heap (lt : A → A → Bool) (le : A → A → Prop) (restore : Restore lt le)
    (refl : ∀ x, le x x) (trans : ∀ {a b c}, le a b → le b c → le a c)
    (k : Nat) (s : Array A) (size : k+1 ≤ s.size) (edges : Edges le s 0 (k+1))
    (suffix : Extracted le s (k+1)) :
    let result := (List.range k).reverse.foldl (fun s i => sift lt 0 (i+1) (swap s 0 (i+1))) s
    Extracted le result 1 := by
  induction k generalizing s with
  | zero => simpa using suffix
  | succ k ih =>
    simp only [List.range_succ, List.reverse_append, List.reverse_singleton, List.singleton_append,
      List.foldl_cons]
    obtain ⟨enext, snext⟩ := drain_step lt le restore refl trans s (k+1) (by omega) size edges suffix
    exact ih _ (by simp; omega) enext snext

/-- The build loop establishes every parent edge and the drain loop places each
    maximum in the next suffix position. The only local sorting obligation is
    the concrete sift's restoration of the edges at and below its root. -/
theorem sort_from_restore (lt : A → A → Bool) (le : A → A → Prop)
    (restore : ∀ root stop (s : Array A), root < stop → stop ≤ s.size → Edges le s (root+1) stop →
      Edges le (sift lt root stop s) root stop)
    (refl : ∀ x, le x x) (trans : ∀ {a b c}, le a b → le b c → le a c)
    (rows : List A) : (sort lt rows).Pairwise le := by
  cases rows with
  | nil =>
    have eq : sort lt [] = [] := by simp [sort]
    simp [eq]
  | cons x xs =>
    let rows := x :: xs
    let n := rows.length
    have pos : 0 < n := Nat.succ_pos _
    have initEdges : Edges le rows.toArray (n/2) n := by
      intro j posj jn parent
      omega
    let built := (List.range (n/2)).reverse.foldl (fun s r => sift lt r n s) rows.toArray
    have ⟨size, edges⟩ := build_heap lt le restore n (n/2) rows.toArray (by simp [n]) (by omega) initEdges
    change built.size = n at size
    change Edges le built 0 n at edges
    have initSuffix : Extracted le built n := by
      intro i j ij nj js
      omega
    have eq : n-1+1 = n := by omega
    have sorted := drain_heap lt le restore refl trans (n-1) built (by omega) (eq ▸ edges) (eq ▸ initSuffix)
    let result := (List.range (n-1)).reverse.foldl (fun s i => sift lt 0 (i+1) (swap s 0 (i+1))) built
    change result.toList.Pairwise le
    change Extracted le result 1 at sorted
    apply List.pairwise_iff_getElem.mpr
    intro i j hi hj ij
    apply sorted i j ij (by omega) hj
    · exact getElem?_pos result i hi
    · exact getElem?_pos result j hj

/-- Arbitrary input sizes for the normal-return path of the executable heapsort.
    Comparison totality and transitivity are the only ordering hypotheses. -/
theorem sorted (lt : A → A → Bool) (le : A → A → Prop) (rows : List A)
    (yes : ∀ x y, lt x y = true → le x y) (no : ∀ x y, lt x y = false → le y x)
    (trans : ∀ {x y z}, le x y → le y z → le x z) : (sort lt rows).Pairwise le := by
  apply sort_from_restore lt le (fun root stop s active bounded edges =>
    sift_edges lt le yes no trans s root stop bounded active edges) _ trans rows
  intro x
  cases h : lt x x with
  | true => exact yes _ _ h
  | false => exact no _ _ h

end Kasumi.OrderedQueryApi.Heap
