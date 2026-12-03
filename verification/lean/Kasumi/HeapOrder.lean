import Kasumi.OrderedQueryApiOrder

namespace Kasumi.OrderedQueryApi.Heap

private def parent (n : Nat) := (n-1)/2
private theorem parent_lt (h : 0 < n) : parent n < n := by unfold parent; omega

private def row (d : A) (s : Array A) (i : Nat) := s[i]?.getD d
private def childrenBelow (d : A) (le : A → A → Prop) (s : Array A) (stop p : Nat) (v : A) :=
  ∀ j, 0 < j → j < stop → parent j = p → le (row d s j) v

/-- Each edge in the traversed path points to a greatest child in the input. -/
private inductive Path (d : A) (le : A → A → Prop) (s : Array A) (root stop : Nat) : Nat → Prop
  | start : Path d le s root stop root
  | step {p j} : Path d le s root stop p → 0 < j → j < stop → parent j = p →
      childrenBelow d le s stop p (row d s j) → Path d le s root stop j

private theorem path_le (h : Path d le s root stop j) : root ≤ j := by
  induction h with
  | start => exact Nat.le_refl _
  | step _ hj _ hp _ ih => have := parent_lt hj; omega

private theorem path_change (h : Path d le s root stop j)
    (same : ∀ k, 0 < k → k < stop → root ≤ parent k → parent k < j → row d t k = row d s k) :
    Path d le t root stop j := by
  induction h with
  | start => exact .start
  | @step p j prior hj hb hp best ih =>
    have pp := parent_lt hj
    have rp := path_le prior
    apply Path.step (ih (fun k hk hstop hr hlow => same k hk hstop hr (by omega))) hj hb hp
    intro k hk hstop hpk
    rw [same k hk hstop (by omega) (by omega), same j hj hb (by omega) (by omega)]
    exact best k hk hstop hpk

private theorem smaller_eq (d : A) (s : Array A) (lt : A → A → Bool)
    (hi : i < s.size) (hj : j < s.size) :
    smaller lt s i j = lt (row d s i) (row d s j) := by
  simp [smaller, row, getElem?_pos, hi, hj]

private theorem le_refl_of_compare (lt : A → A → Bool) (le : A → A → Prop)
    (yes : ∀ x y, lt x y = true → le x y) (no : ∀ x y, lt x y = false → le y x) (x : A) : le x x := by
  cases h : lt x x with
  | false => exact no _ _ h
  | true => exact yes _ _ h

private theorem child_choices (positive : 0 < j) (hp : parent j = p) :
    j = 2*p+1 ∨ j = 2*p+1+1 := by unfold parent at hp; omega

private theorem select_child (d : A) (s : Array A) (lt : A → A → Bool) (le : A → A → Prop)
    (yes : ∀ x y, lt x y = true → le x y) (no : ∀ x y, lt x y = false → le y x)
    (bounded : stop ≤ s.size) (left : 2*p+1 < stop) :
    let l := 2*p+1
    let r := l+1
    let k := if r < stop && smaller lt s l r then r else l
    0 < k ∧ k < stop ∧ parent k = p ∧ childrenBelow d le s stop p (row d s k) := by
  dsimp only
  split
  next choose =>
    obtain ⟨hr,c⟩ : 2*p+1+1 < stop ∧ smaller lt s (2*p+1) (2*p+1+1) = true := by simpa using choose
    rw [smaller_eq d s lt (by omega) (by omega)] at c
    refine ⟨by omega, hr, by unfold parent; omega, ?_⟩
    intro j hj _ hp
    rcases child_choices hj hp with hl|hr'
    · rw [hl]; exact yes _ _ c
    · rw [hr']; exact le_refl_of_compare lt le yes no _
  next skip =>
    refine ⟨by omega, left, by unfold parent; omega, ?_⟩
    intro j hj hb hp
    rcases child_choices hj hp with hl|hr'
    · rw [hl]; exact le_refl_of_compare lt le yes no _
    · subst j
      have c : smaller lt s (2*p+1) (2*p+1+1) = false := by simpa [hb] using skip
      rw [smaller_eq d s lt (by omega) (by omega)] at c
      exact no _ _ c

private theorem down_path (d : A) (s : Array A) (lt : A → A → Bool) (le : A → A → Prop)
    (yes : ∀ x y, lt x y = true → le x y) (no : ∀ x y, lt x y = false → le y x)
    (bounded : stop ≤ s.size) (fuel node : Nat) (walk : Path d le s root stop node)
    (inside : node < stop) (enough : stop ≤ node + fuel + 1) :
    let leaf := down lt s stop fuel node
    Path d le s root stop leaf ∧ leaf < stop ∧ stop ≤ 2*leaf+1 := by
  induction fuel generalizing node with
  | zero => exact ⟨walk,inside,by simp only [down]; omega⟩
  | succ n ih =>
    simp only [down]
    split
    next h =>
      obtain ⟨positive, hb, hp, best⟩ := select_child d s lt le yes no bounded h
      exact ih _ (.step walk positive hb hp best) hb (by have := parent_lt positive; omega)
    next h => exact ⟨walk,inside,by omega⟩


private theorem path_before (walk : Path d le s root stop node) (above : root < node) :
    Path d le s root stop (parent node) ∧ childrenBelow d le s stop (parent node) (row d s node) := by
  cases walk with
  | start => omega
  | step w _ _ hp best => rw [hp]; exact ⟨w,best⟩

private theorem up_endpoint (d : A) (s : Array A) (lt : A → A → Bool) (le : A → A → Prop)
    (yes : ∀ x y, lt x y = true → le x y) (no : ∀ x y, lt x y = false → le y x)
    (trans : ∀ {x y z}, le x y → le y z → le x z) (bounded : stop ≤ s.size)
    (fuel node : Nat) (walk : Path d le s root stop node) (inside : node < stop)
    (enough : node-root ≤ fuel) (terminal : childrenBelow d le s stop node (row d s root)) :
    let target := up lt s root fuel node
    Path d le s root stop target ∧ target < stop ∧ childrenBelow d le s stop target (row d s root) ∧
      (target = root ∨ le (row d s root) (row d s target)) := by
  have hr := path_le walk
  induction fuel generalizing node with
  | zero => exact ⟨walk,inside,terminal,Or.inl (by simp [up]; omega)⟩
  | succ n ih =>
    by_cases same : node = root
    · subst node; simp [up]; exact ⟨walk,inside,terminal⟩
    have gt : node > root := by omega
    obtain ⟨before,best⟩ := path_before walk gt
    have smallerParent := parent_lt (by omega : 0 < node)
    cases cmp : smaller lt s root node with
    | false =>
      simp only [up, gt, decide_true, cmp, Bool.not_false, Bool.and_self, ↓reduceIte]
      have relation := cmp
      rw [smaller_eq d s lt (by omega) (by omega)] at relation
      apply ih (parent node) before (by omega) (by omega)
      · intro j hj hb hp
        exact trans (best j hj hb hp) (no _ _ relation)
      · exact path_le before
    | true =>
      simp only [up, gt, decide_true, cmp, Bool.not_true, Bool.and_false, Bool.false_eq_true, ↓reduceIte]
      rw [smaller_eq d s lt (by omega) (by omega)] at cmp
      exact ⟨walk,inside,terminal,Or.inr (yes _ _ cmp)⟩

private def orderedFrom (d : A) (le : A → A → Prop) (s : Array A) (start stop : Nat) :=
  ∀ j, 0 < j → j < stop → start ≤ parent j → le (row d s j) (row d s (parent j))

private theorem row_swap (d : A) (s : Array A) (ha : a < s.size) (hb : b < s.size) (k : Nat) :
    row d (swap s a b) k = if k=b then row d s a else if k=a then row d s b else row d s k := by
  simp only [swap,ha,hb,↓reduceDIte,row,Array.getElem?_swap]
  by_cases h : k = b
  · subst k; simp [getElem?_pos, ha]
  · by_cases g : k = a
    · subst k; simp [h, Ne.symm h, getElem?_pos, hb]
    · simp [h,g,Ne.symm h,Ne.symm g]

private theorem size_swap (s : Array A) (i j : Nat) : (swap s i j).size = s.size := by
  unfold swap
  split <;> try rfl
  split <;> simp


private theorem ordered_root (subtrees : orderedFrom d le s (root+1) stop)
    (terminal : childrenBelow d le s stop root (row d s root)) : orderedFrom d le s root stop := by
  intro j hj hb hr
  by_cases eq : parent j = root
  · rw [eq]; exact terminal j hj hb eq
  · exact subtrees j hj hb (by omega)

private theorem rotate_order (d : A) (le : A → A → Prop)
    (trans : ∀ {x y z}, le x y → le y z → le x z)
    (fuel node : Nat) (s : Array A) (bounded : stop ≤ s.size)
    (walk : Path d le s root stop node) (inside : node < stop) (enough : node-root ≤ fuel)
    (subtrees : orderedFrom d le s (root+1) stop)
    (terminal : childrenBelow d le s stop node (row d s root))
    (aboveValue : node = root ∨ le (row d s root) (row d s node)) :
    orderedFrom d le (rotate root fuel node s) root stop := by
  induction fuel generalizing node s with
  | zero =>
    have hr := path_le walk
    have eq : node = root := by omega
    subst node; exact ordered_root subtrees terminal
  | succ fuel ih =>
    by_cases same : node = root
    · subst node; simpa [rotate] using ordered_root subtrees terminal
    have gt : root < node := Nat.lt_of_le_of_ne (path_le walk) (Ne.symm same)
    have hp := parent_lt (by omega : 0 < node)
    have hroot : root < s.size := by omega
    have hnode : node < s.size := by omega
    have big := aboveValue.resolve_left same
    obtain ⟨prior,best⟩ := path_before walk gt
    have proot := path_le prior
    let t := swap s root node
    have top : row d t root = row d s node := by simpa [t,same,Ne.symm same] using row_swap d s hroot hnode root
    have bottom : row d t node = row d s root := by simpa [t,same] using row_swap d s hroot hnode node
    have unchanged {k} (hn : k ≠ node) (hr : k ≠ root) : row d t k = row d s k := by
      simpa [t,hn,hr] using row_swap d s hroot hnode k
    have repaired : orderedFrom d le t (root+1) stop := by
      intro j hj hb h
      have less := parent_lt hj
      by_cases here : j = node
      · subst j
        rw [bottom, unchanged (by omega) (by omega)]
        exact trans big (subtrees node (by omega) inside h)
      by_cases child : parent j = node
      · rw [unchanged here (by omega), child, bottom]
        exact terminal j hj hb child
      · rw [unchanged here (by omega), unchanged child (by omega)]
        exact subtrees j hj hb h
    have terminal' : childrenBelow d le t stop (parent node) (row d t root) := by
      intro j hj hb ph
      rw [top]
      by_cases here : j = node
      · subst j; rw [bottom]; exact big
      · have less := parent_lt hj
        rw [unchanged here (by omega)]
        exact best j hj hb ph
    have prior' : Path d le t root stop (parent node) := by
      apply path_change prior
      intro k hk _ low high
      have less := parent_lt hk
      exact unchanged (by intro eq; subst k; omega) (by omega)
    have above' : parent node = root ∨ le (row d t root) (row d t (parent node)) := by
      by_cases eq : parent node = root
      · exact Or.inl eq
      · apply Or.inr
        rw [top, unchanged (by omega) eq]
        exact subtrees node (by omega) inside (by omega)
    simp only [rotate,gt,↓reduceIte]
    exact ih (parent node) t (by simpa [t,size_swap] using bounded) prior' (by omega)
      (by omega) repaired terminal' above'


/-- If all edges below an arbitrary root already satisfy the heap order, the
    production descent, rewind and rotation restore every edge from that root.
    The exclusive active boundary can be anywhere in the array. -/
theorem sift_edges (lt : A → A → Bool) (le : A → A → Prop)
    (yes : ∀ x y, lt x y = true → le x y) (no : ∀ x y, lt x y = false → le y x)
    (trans : ∀ {x y z}, le x y → le y z → le x z)
    (s : Array A) (root stop : Nat) (bounded : stop ≤ s.size) (active : root < stop)
    (edges : Edges le s (root+1) stop) : Edges le (sift lt root stop s) root stop := by
  let d := s[root]'(by omega)
  have below : orderedFrom d le s (root+1) stop := by
    intro j hj hb hp
    have less := parent_lt hj
    have c : j < s.size := by omega
    have p : parent j < s.size := by omega
    have rel := edges j hj hb hp (s[j]'c) (by simp [getElem?_pos, c])
      (s[parent j]'p) (by change s[parent j] ∈ s[parent j]?; simp [getElem?_pos,p])
    simpa [row,getElem?_pos,c,p] using rel
  let leaf := down lt s stop stop root
  obtain ⟨walk,bound,isLeaf⟩ := down_path d s lt le yes no bounded stop root
    (Path.start (root:=root)) active (by omega)
  have terminal : childrenBelow d le s stop leaf (row d s root) := by
    intro j hj hb hp
    change stop ≤ 2*leaf+1 at isLeaf
    rcases child_choices hj hp with eq | eq <;> omega
  obtain ⟨chosen,within,children,greater⟩ := up_endpoint d s lt le yes no trans bounded stop leaf
    walk bound (by change leaf < stop at bound; omega) terminal
  have done_ := rotate_order d le trans stop _ s bounded chosen within (by omega) below children greater
  intro j hj hb hp child hc ancestor ha
  have result := done_ j hj hb hp
  change le (row d (sift lt root stop s) j) (row d (sift lt root stop s) ((j-1)/2)) at result
  simpa [row, Option.mem_def.mp hc, Option.mem_def.mp ha] using result

end Kasumi.OrderedQueryApi.Heap
