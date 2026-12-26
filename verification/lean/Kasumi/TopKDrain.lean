import Kasumi.TopKSource
import Kasumi.OrderedQueryApiDrain

/-! The resumable heapsort of the port sorts the positions of `rank_groups`
with the comparisons, and so the checks, of the reference. -/

namespace Kasumi.TopK.Drain
open Source.Order OrderedQueryApi.Heap

variable {α : Type}

/-! The sift. -/

theorem descend_eq (w : Words) (stop fuel : Nat) : ∀ (node steps : Nat), node < stop →
    stop ≤ node + fuel + 1 →
    descend w stop fuel node steps = (down less w stop fuel node, steps + downChecks less w stop fuel node) := by
  induction fuel with
  | zero => intro node steps _ _; simp [descend, down, downChecks]
  | succ fuel ih =>
    intro node steps inside enough
    simp only [descend, down, downChecks]
    by_cases two : 2 * node + 1 + 1 < stop
    · have one : 2 * node + 1 < stop := by omega
      simp only [two, one, ↓reduceIte, decide_true, Bool.true_and]
      rw [ih _ _ (by split <;> omega) (by split <;> omega), Nat.add_assoc steps 1]
    · by_cases one : 2 * node + 1 < stop
      · simp only [two, one, ↓reduceIte, decide_false, Bool.false_and, Bool.false_eq_true]
        have leaf : ∀ fuel, down less w stop fuel (2 * node + 1) = 2 * node + 1 ∧
            downChecks less w stop fuel (2 * node + 1) = 0 := by
          intro fuel
          cases fuel with
          | zero => exact ⟨rfl, rfl⟩
          | succ fuel =>
            have no : ¬ 2 * (2 * node + 1) + 1 < stop := by omega
            simp [down, downChecks, no]
        rw [(leaf fuel).1, (leaf fuel).2]; rfl
      · simp [two, one]

theorem climb_eq (w : Words) (root fuel : Nat) : ∀ (node steps : Nat),
    climb w root fuel node steps = (up less w root fuel node, steps + upChecks less w root fuel node) := by
  induction fuel with
  | zero => intro node steps; simp [climb, up, upChecks]
  | succ fuel ih =>
    intro node steps
    simp only [climb, up, upChecks]
    by_cases above : node > root
    · by_cases below : smaller less w root node = true
      · simp [above, below]
      · simp only [above, below, ↓reduceIte, decide_true, Bool.not_false, Bool.and_self,
          Bool.false_eq_true]
        rw [ih, Nat.add_assoc]
    · simp [above]

theorem hold_eq (root fuel : Nat) : ∀ (node held : Nat) (w : Words), root < w.size → node < w.size →
    node - root ≤ fuel →
    hold root fuel node held w = rotate root fuel node (w.setIfInBounds root held) := by
  induction fuel with
  | zero => intro node held w _ _ _; simp [hold, rotate]
  | succ fuel ih =>
    intro node held w hr hn enough
    simp only [hold, rotate]
    split
    next above =>
      rw [ih _ _ _ (by simpa using hr) (by simp; omega) (by omega)]
      congr 1
      apply Array.ext_getElem?
      intro i
      simp only [swap, Array.size_setIfInBounds, hr, hn, ↓reduceDIte, Array.getElem?_swap,
        Array.getElem?_setIfInBounds, Array.getElem_setIfInBounds]
      by_cases a : i = root
      · subst i; simp [show ¬ node = root by omega, show ¬ root = node by omega]
      · by_cases b : i = node
        · subst i; simp [Ne.symm a]
        · simp [Ne.symm a, Ne.symm b]
    next => rfl

theorem down_bound (lt : α → α → Bool) (s : Array α) (stop fuel : Nat) : ∀ node, node < stop →
    down lt s stop fuel node < stop := by
  induction fuel with
  | zero => intro node h; exact h
  | succ fuel ih =>
    intro node h
    simp only [down]
    split
    · apply ih
      split
      next c => simp only [Bool.and_eq_true, decide_eq_true_eq] at c; exact c.1
      next => assumption
    · exact h

theorem up_bound (lt : α → α → Bool) (s : Array α) (root fuel : Nat) : ∀ node,
    up lt s root fuel node ≤ node := by
  induction fuel with
  | zero => intro node; exact Nat.le_refl _
  | succ fuel ih =>
    intro node
    simp only [up]
    split
    · exact Nat.le_trans (ih _) (by omega)
    · exact Nat.le_refl _

/-- The held word saves the swaps, and the steps are the checks. -/
theorem sift_eq (w : Words) (root stop : Nat) (inside : root < stop) (bound : stop ≤ w.size) :
    siftWords root stop w = (sift less root stop w, siftChecks less root stop w) := by
  have low := down_bound less w stop stop root inside
  have high := up_bound less w root stop (down less w stop stop root)
  unfold siftWords sift siftChecks
  dsimp only
  rw [descend_eq _ _ _ _ _ inside (by omega), climb_eq, Nat.zero_add]
  dsimp only
  rw [hold_eq _ _ _ _ _ (by omega) (by omega) (by omega)]
  congr 2
  apply Array.ext_getElem?
  intro i
  rw [Array.getElem?_setIfInBounds]
  split
  next e => subst i; simp [show root < w.size by omega, getElem?_pos]
  next => rfl

/-- A node with two children, or with one, costs a comparison. -/
theorem some_check (lt : α → α → Bool) (s : Array α) (root stop : Nat) (child : 2 * root + 1 < stop) :
    0 < siftChecks lt root stop s := by
  obtain ⟨fuel, rfl⟩ : ∃ fuel, stop = fuel + 1 := ⟨stop - 1, by omega⟩
  unfold siftChecks
  by_cases two : 2 * root + 1 + 1 < fuel + 1
  · simp only [downChecks, child, two, ↓reduceIte]; omega
  · have leaf : down lt s (fuel + 1) (fuel + 1) root = 2 * root + 1 := by
      simp only [down, child, two, ↓reduceIte, decide_false, Bool.false_and, Bool.false_eq_true]
      cases fuel with
      | zero => rfl
      | succ fuel => simp [down, show ¬ 2 * (2 * root + 1) + 1 < fuel + 1 + 1 by omega]
    rw [leaf]
    simp only [upChecks, show 2 * root + 1 > root by omega, ↓reduceIte]; omega

/-! Any budgets. -/

theorem gathering_build (budget stop c : Nat) : ∀ (n steps : Nat) (w : Words), 2 * n ≤ stop →
    stop ≤ w.size →
    let r := gathering budget stop n steps w
    build less stop n (w, c + steps) = build less stop r.2.1 (r.1, c + r.2.2) ∧ r.2.1 ≤ n ∧
      r.1.size = w.size ∧ steps ≤ r.2.2 ∧ (0 < n → steps < budget → r.2.1 < n ∧ steps < r.2.2) := by
  intro n
  induction n with
  | zero => intro steps w _ _; simp [gathering]
  | succ n ih =>
    intro steps w inside bound
    simp only [gathering]
    by_cases go : steps < budget
    · rw [if_pos go, sift_eq w n stop (by omega) bound]
      dsimp only
      have paid := some_check less w n stop (by omega)
      obtain ⟨a, b, size, more, _⟩ := ih (steps + siftChecks less n stop w) (sift less n stop w)
        (by omega) (by rw [sift_size]; exact bound)
      refine ⟨?_, by omega, by rw [size, sift_size], by omega, fun _ _ => ⟨by omega, by omega⟩⟩
      rw [← a]
      simp only [build, Nat.add_assoc]
    · rw [if_neg go]
      exact ⟨rfl, Nat.le_refl _, rfl, Nat.le_refl _, fun _ k => absurd k go⟩

theorem emptying_extract (budget rest c : Nat) (some_ : 0 < rest) : ∀ (n steps : Nat) (w : Words),
    n ≤ w.size →
    let r := emptying budget rest n steps w
    extract less rest n (w, c + steps) = extract less rest r.2.1 (r.1, c + r.2.2) ∧ r.2.1 ≤ n ∧
      r.1.size = w.size ∧ steps ≤ r.2.2 ∧
      (rest < n → steps < budget → r.2.1 < n ∧ steps < r.2.2) := by
  intro n
  induction n with
  | zero => intro steps w _; simp [emptying]
  | succ n ih =>
    intro steps w bound
    simp only [emptying]
    by_cases go : n + 1 > rest ∧ n + 1 > 1 ∧ steps < budget
    · have size : (swap w 0 n).size = w.size := (swap_perm w 0 n).size_eq
      rw [if_pos go, sift_eq (swap w 0 n) 0 n (by omega) (by omega)]
      dsimp only
      obtain ⟨a, b, same, more, _⟩ := ih (steps + 1 + siftChecks less 0 n (swap w 0 n))
        (sift less 0 n (swap w 0 n)) (by rw [sift_size]; omega)
      refine ⟨?_, by omega, by rw [same, sift_size, size], by omega, fun _ _ => ⟨by omega, by omega⟩⟩
      rw [← a]
      simp only [extract, if_pos (show rest ≤ n by omega), Nat.add_assoc]
    · rw [if_neg go]
      exact ⟨rfl, Nat.le_refl _, rfl, Nat.le_refl _, fun h k => absurd ⟨h, by omega, k⟩ go⟩

theorem extract_done (lt : α → α → Bool) (rest n : Nat) (r : Array α × Nat) (h : n ≤ rest) :
    extract lt rest n r = r := by
  cases n with
  | zero => rfl
  | succ n => simp only [extract, if_neg (show ¬ rest ≤ n by omega)]

/-- Whatever each call may spend, the calls together end with the words and the
checks of one uninterrupted heapsort. -/
theorem drained_eq (budgets : Nat → Nat) (live : ∀ i, 0 < budgets i) (fuel : Nat) :
    ∀ (w : Words) (s : Source.Order.Drain) (c : Nat), 2 * s.build ≤ s.stop → s.stop ≤ w.size →
      0 < s.rest → s.build + s.stop < fuel →
      drained budgets fuel w s c =
        extract less s.rest s.stop (build less s.stop s.build (w, c)) := by
  induction fuel with
  | zero => intro w s c _ _ _ h; omega
  | succ fuel ih =>
    intro w s c half bound some_ enough
    simp only [drained, Source.Order.drain]
    by_cases building : s.build > 0
    · obtain ⟨a, _, size, _, go⟩ := gathering_build (budgets fuel) s.stop c s.build 0 w half bound
      have go := go building (live fuel)
      simp only [if_pos building]
      have next := ih (gathering (budgets fuel) s.stop s.build 0 w).1
        { s with build := (gathering (budgets fuel) s.stop s.build 0 w).2.1 }
        (c + (gathering (budgets fuel) s.stop s.build 0 w).2.2)
        (by dsimp only; omega) (by dsimp only; omega) some_ (by dsimp only; omega)
      rw [if_neg (by omega), next]
      dsimp only
      rw [← a]; rfl
    · have zero : s.build = 0 := by omega
      simp only [if_neg building]
      by_cases done : s.stop ≤ s.rest ∨ s.stop ≤ 1
      · rw [if_pos done, if_pos rfl, zero, extract_done _ _ _ _ (by omega)]; rfl
      · obtain ⟨a, _, size, _, go⟩ := emptying_extract (budgets fuel) s.rest c some_ s.stop 0 w bound
        have go := go (by omega) (live fuel)
        simp only [if_neg done]
        have next := ih (emptying (budgets fuel) s.rest s.stop 0 w).1
          { s with stop := (emptying (budgets fuel) s.rest s.stop 0 w).2.1 }
          (c + (emptying (budgets fuel) s.rest s.stop 0 w).2.2)
          (by dsimp only; omega) (by dsimp only; omega) some_ (by dsimp only; omega)
        rw [if_neg (by omega), next]
        dsimp only
        rw [zero]
        simp only [build]
        rw [← a]; rfl

/-! Words in place of positions. -/

variable {β : Type}

/-- `f` carries the order of the rows in `s` to `lt`. -/
def Agrees (lt : β → β → Bool) (lt' : α → α → Bool) (f : α → β) (s : Array α) : Prop :=
  ∀ a ∈ s, ∀ b ∈ s, lt (f a) (f b) = lt' a b

theorem Agrees.perm {lt : β → β → Bool} {lt' : α → α → Bool} {f : α → β} {s t : Array α}
    (h : Agrees lt lt' f s) (p : t.Perm s) : Agrees lt lt' f t :=
  fun a ha b hb => h a (p.mem_iff.mp ha) b (p.mem_iff.mp hb)

variable {lt : β → β → Bool} {lt' : α → α → Bool} {f : α → β}

theorem smaller_map {s : Array α} (h : Agrees lt lt' f s) (i j : Nat) :
    smaller lt (s.map f) i j = smaller lt' s i j := by
  unfold smaller
  rw [Array.getElem?_map, Array.getElem?_map]
  cases hi : s[i]? with
  | none => rfl
  | some a =>
    cases hj : s[j]? with
    | none => rfl
    | some b => exact h a (Array.mem_of_getElem? hi) b (Array.mem_of_getElem? hj)

theorem swap_map (s : Array α) (i j : Nat) : swap (s.map f) i j = (swap s i j).map f := by
  unfold swap
  simp only [Array.size_map]
  split
  · split
    · apply Array.ext_getElem?
      intro k
      simp only [Array.getElem?_swap, Array.getElem?_map, Array.getElem_map]
      split
      · rfl
      · split <;> rfl
    · rfl
  · rfl

theorem rotate_map (root fuel : Nat) : ∀ (node : Nat) (s : Array α),
    rotate root fuel node (s.map f) = (rotate root fuel node s).map f := by
  induction fuel with
  | zero => intro _ _; rfl
  | succ fuel ih =>
    intro node s
    simp only [rotate]
    split
    · rw [swap_map, ih]
    · rfl

theorem down_map {s : Array α} (h : Agrees lt lt' f s) (stop fuel : Nat) : ∀ node,
    down lt (s.map f) stop fuel node = down lt' s stop fuel node ∧
      downChecks lt (s.map f) stop fuel node = downChecks lt' s stop fuel node := by
  induction fuel with
  | zero => intro _; exact ⟨rfl, rfl⟩
  | succ fuel ih =>
    intro node
    simp only [down, downChecks, smaller_map h, ih, and_self]

theorem up_map {s : Array α} (h : Agrees lt lt' f s) (root fuel : Nat) : ∀ node,
    up lt (s.map f) root fuel node = up lt' s root fuel node ∧
      upChecks lt (s.map f) root fuel node = upChecks lt' s root fuel node := by
  induction fuel with
  | zero => intro _; exact ⟨rfl, rfl⟩
  | succ fuel ih =>
    intro node
    simp only [up, upChecks, smaller_map h, ih, and_self]

theorem sift_map {s : Array α} (h : Agrees lt lt' f s) (root stop : Nat) :
    sift lt root stop (s.map f) = (sift lt' root stop s).map f ∧
      siftChecks lt root stop (s.map f) = siftChecks lt' root stop s := by
  unfold sift siftChecks
  rw [(down_map h stop stop root).1, (down_map h stop stop root).2, (up_map h root stop _).1,
    (up_map h root stop _).2, rotate_map]
  exact ⟨rfl, rfl⟩

theorem build_map (stop : Nat) : ∀ (n : Nat) (s : Array α) (c : Nat), Agrees lt lt' f s →
    build lt stop n (s.map f, c) =
      ((build lt' stop n (s, c)).1.map f, (build lt' stop n (s, c)).2) := by
  intro n
  induction n with
  | zero => intro s c _; rfl
  | succ n ih =>
    intro s c h
    simp only [build]
    rw [(sift_map h n stop).1, (sift_map h n stop).2, ih _ _ (h.perm (sift_perm ..))]

theorem extract_map (rest : Nat) : ∀ (n : Nat) (s : Array α) (c : Nat), Agrees lt lt' f s →
    extract lt rest n (s.map f, c) =
      ((extract lt' rest n (s, c)).1.map f, (extract lt' rest n (s, c)).2) := by
  intro n
  induction n with
  | zero => intro s c _; rfl
  | succ n ih =>
    intro s c h
    simp only [extract]
    split
    · have h' := h.perm (swap_perm s 0 n)
      rw [swap_map, (sift_map h' 0 n).1, (sift_map h' 0 n).2, ih _ _ (h'.perm (sift_perm ..))]
    · rfl

theorem build_perm (lt : α → α → Bool) (stop : Nat) : ∀ (n : Nat) (r : Array α × Nat),
    (build lt stop n r).1.Perm r.1 := by
  intro n
  induction n with
  | zero => intro r; exact .refl _
  | succ n ih => intro r; exact (ih _).trans (sift_perm ..)

theorem extract_perm (lt : α → α → Bool) (rest : Nat) : ∀ (n : Nat) (r : Array α × Nat),
    (extract lt rest n r).1.Perm r.1 := by
  intro n
  induction n with
  | zero => intro r; exact .refl _
  | succ n ih =>
    intro r
    simp only [extract]
    split
    · exact (ih _).trans ((sift_perm ..).trans (swap_perm ..))
    · exact .refl _

/-! The comparison of `rank_groups`. -/

/-- The comparison that `byCount` reads from the sort keys: counts, then places. -/
def direct (counts : Nat → Nat) (descending reverse : Bool) (left right : Nat) : Ordering :=
  let first := Ord.compare (counts left) (counts right)
  let first := if descending then first.swap else first
  let second := Ord.compare left right
  if first = .eq then if reverse then second.swap else second else first

theorem compare_self (n : Nat) : Ord.compare n n = .eq := Nat.compare_eq_eq.mpr rfl

theorem tied_compare (values : Nat → Nat → Nat) (group : Nat → Nat → Nat → Ordering) (index : Nat)
    (single : Bool) (left right : Nat) (same : values index left = values index right)
    (key : single = true → ∀ position, group position left right = Ord.compare left right) :
    ∀ (ties : List (Key × Bool)) (reverse : Bool), tied index single ties = some reverse →
      compareGroups values group ties left right =
        if reverse then (Ord.compare left right).swap else Ord.compare left right := by
  intro ties
  induction ties with
  | nil => intro reverse h; simp only [tied, Option.some.injEq] at h; subst h; rfl
  | cons tie ties ih =>
    intro reverse h
    obtain ⟨k, down⟩ := tie
    cases k with
    | value other =>
      simp only [tied] at h
      split at h
      next e =>
        subst e
        simp only [compareGroups, same, compare_self]
        cases down <;> simp [ih _ h]
      next => simp at h
    | group position =>
      simp only [tied] at h
      split at h
      next one =>
        simp only [Option.some.injEq] at h
        subst h
        simp only [compareGroups, key one position]
        by_cases e : Ord.compare left right = .eq
        · have : left = right := Nat.compare_eq_eq.mp e
          subst this
          have last : ∀ rest, compareGroups values group rest left left = .eq := by
            intro rest
            induction rest with
            | nil => exact compare_self left
            | cons x rest ih =>
              obtain ⟨x, d⟩ := x
              cases x with
              | value index => simp only [compareGroups, compare_self, ih]; cases d <;> rfl
              | group position => simp only [compareGroups, key one position, e, ih]; cases d <;> rfl
          simp only [e, last]
          cases down <;> rfl
        · cases down with
          | true =>
            have : (Ord.compare left right).swap ≠ .eq := by
              intro h; exact e (by simpa using h)
            simp [this]
          | false => simp [e]
      next => simp at h

/-- Sort keys that `by_count` accepts compare two groups by one count and then
by their places, in ascending order of the group keys or, where one field makes
the key, in either order. -/
theorem byCount_compare (isCount : Nat → Bool) (values : Nat → Nat → Nat)
    (group : Nat → Nat → Nat → Ordering) (single : Bool) (keys : List (Key × Bool))
    (index : Nat) (descending reverse : Bool) (left right : Nat)
    (key : single = true → ∀ position, group position left right = Ord.compare left right)
    (accepted : byCount isCount single keys = some (index, descending, reverse)) :
    compareGroups values group keys left right = direct (values index) descending reverse left right := by
  match keys, accepted with
  | (.value first, down) :: ties, accepted =>
    simp only [byCount] at accepted
    split at accepted
    next =>
      simp only [Option.map_eq_some_iff, Prod.mk.injEq] at accepted
      obtain ⟨reverse', h, rfl, rfl, rfl⟩ := accepted
      simp only [compareGroups, direct]
      by_cases e : Ord.compare (values first left) (values first right) = .eq
      · have same := Nat.compare_eq_eq.mp e
        rw [tied_compare values group first single left right same key ties _ h]
      · have e' : (Ord.compare (values first left) (values first right)).swap ≠ .eq := by
          intro h; exact e (by simpa using h)
        cases down <;> simp [e, e']
    next => simp at accepted

theorem direct_lt (counts : Nat → Nat) (descending reverse : Bool) (left right : Nat) :
    (direct counts descending reverse left right == .lt) = decide
      ((if descending then counts right < counts left else counts left < counts right) ∨
        counts left = counts right ∧ if reverse then right < left else left < right) := by
  rw [Bool.eq_iff_iff, beq_iff_eq, decide_eq_true_eq]
  unfold direct
  dsimp only
  rcases Nat.lt_trichotomy (counts left) (counts right) with h | h | h
  · have e : Ord.compare (counts left) (counts right) = .lt := Nat.compare_eq_lt.mpr h
    rw [e]; cases descending <;> simp <;> omega
  · have e : Ord.compare (counts left) (counts right) = .eq := Nat.compare_eq_eq.mpr h
    rw [e]
    rcases Nat.lt_trichotomy left right with g | g | g
    · rw [Nat.compare_eq_lt.mpr g]; cases descending <;> cases reverse <;> simp <;> omega
    · subst g; rw [compare_self]; cases descending <;> cases reverse <;> simp
    · rw [Nat.compare_eq_gt.mpr g]; cases descending <;> cases reverse <;> simp <;> omega
  · have e : Ord.compare (counts left) (counts right) = .gt := Nat.compare_eq_gt.mpr h
    rw [e]; cases descending <;> simp <;> omega

theorem pack_less (counts : Nat → Nat) (n : Nat) (descending reverse partial_ : Bool) (left right : Nat)
    (hl : left < n) (hr : right < n) (hn : n ≤ 4294967295) (cl : counts left ≤ 4294967295)
    (cr : counts right ≤ 4294967295) :
    less (pack (n - 1) descending reverse partial_ (counts left) left)
        (pack (n - 1) descending reverse partial_ (counts right) right) =
      if partial_ then direct counts descending reverse right left == .lt
      else direct counts descending reverse left right == .lt := by
  rw [direct_lt, direct_lt]
  unfold less pack
  cases partial_ <;> cases descending <;> cases reverse <;>
    simp only [Bool.false_eq_true, ↓reduceIte] <;>
    (rw [Bool.eq_iff_iff, decide_eq_true_eq, decide_eq_true_eq]; omega)

theorem unpack_pack (n count place : Nat) (descending reverse partial_ : Bool) (h : place < n)
    (hn : n ≤ 4294967295) (hc : count ≤ 4294967295) :
    unpack (n - 1) reverse partial_ (pack (n - 1) descending reverse partial_ count place) = place := by
  unfold unpack pack
  cases partial_ <;> cases descending <;> cases reverse <;>
    simp only [Bool.false_eq_true, ↓reduceIte] <;> omega

theorem build_shift (lt : α → α → Bool) (stop d : Nat) : ∀ (n : Nat) (s : Array α) (c : Nat),
    build lt stop n (s, c + d) = ((build lt stop n (s, c)).1, (build lt stop n (s, c)).2 + d) := by
  intro n
  induction n with
  | zero => intro s c; rfl
  | succ n ih => intro s c; simp only [build]; rw [Nat.add_right_comm, ih]

theorem extract_shift (lt : α → α → Bool) (rest d : Nat) : ∀ (n : Nat) (s : Array α) (c : Nat),
    extract lt rest n (s, c + d) = ((extract lt rest n (s, c)).1, (extract lt rest n (s, c)).2 + d) := by
  intro n
  induction n with
  | zero => intro s c; rfl
  | succ n ih =>
    intro s c
    simp only [extract]
    split
    · rw [show c + d + 1 + siftChecks lt 0 n (swap s 0 n) = c + 1 + siftChecks lt 0 n (swap s 0 n) + d
        by omega, ih]
    · rfl

/-- `rank` returns the groups of the reference in its order, after as many
checks, for every sequence of budgets. -/
theorem rank_eq (counts : Nat → Nat) (descending reverse : Bool) (n returned : Nat)
    (budgets : Nat → Nat) (live : ∀ i, 0 < budgets i) (hn : n ≤ 4294967295)
    (small : ∀ i < n, counts i ≤ 4294967295) :
    Source.Order.rank counts descending reverse n returned budgets =
      reference (direct counts descending reverse) n returned := by
  let part := decide (returned < n)
  let f := fun i => pack (n - 1) descending reverse part (counts i) i
  let order := direct counts descending reverse
  let lt' : Nat → Nat → Bool :=
    fun a b => if part then order b a == .lt else order a b == .lt
  have rows : ((List.range n).map f).toArray = (List.range n).toArray.map f := (List.map_toArray ..).symm
  have agrees : Agrees less lt' f (List.range n).toArray := by
    intro a ha b hb
    simp only [List.mem_toArray, List.mem_range] at ha hb
    exact pack_less counts n descending reverse part a b ha hb hn (small a ha) (small b hb)
  have size : ((List.range n).toArray.map f).size = n := by simp
  have rest : 0 < if part then n - returned else 1 := by
    split
    next h => have := of_decide_eq_true h; omega
    next => omega
  let rust := extract lt' (if part then n - returned else 1) n
    (build lt' n (n / 2) ((List.range n).toArray, n + 1))
  have run : drained budgets (2 * n + 1) ((List.range n).map f).toArray
      ⟨n / 2, n, if part then n - returned else 1⟩ (n + 1) = (rust.1.map f, rust.2) := by
    rw [rows, drained_eq budgets live _ _ _ _ (by dsimp only; omega) (by dsimp only; omega) rest
      (by dsimp only; omega)]
    dsimp only
    rw [build_map _ _ _ _ agrees, extract_map _ _ _ _ (agrees.perm (build_perm ..))]
  have members : ∀ i ∈ rust.1.toList, i < n := by
    intro i hi
    have p : rust.1.Perm (List.range n).toArray := (extract_perm ..).trans (build_perm ..)
    simpa using p.mem_iff.mp (Array.mem_toList_iff.mp hi)
  have back (xs : List Nat) (h : ∀ i ∈ xs, i < n) :
      (xs.map f).map (unpack (n - 1) reverse part) = xs := by
    rw [List.map_map]
    refine (List.map_congr_left fun i hi => ?_).trans (List.map_id xs)
    exact unpack_pack n (counts i) i descending reverse part (h i hi) hn (small i (h i hi))
  have plus (a b : Nat) : a + b + 1 = b + (a + 1) := by omega
  unfold Source.Order.rank reference smallest
  dsimp only
  rw [run]
  by_cases h : returned < n
  · have p : part = true := decide_eq_true h
    have q : decide (returned < n) = true := decide_eq_true h
    simp only [List.length_range, if_neg (show ¬ returned ≥ n by omega), q, ↓reduceIte]
    simp only [rust, lt', p, ↓reduceIte] at members back ⊢
    rw [Nat.add_comm n 1, build_shift, extract_shift] at members ⊢
    rw [Array.toList_map, ← List.map_drop, ← List.map_reverse,
      back _ fun i hi => members i (List.mem_of_mem_drop (List.mem_reverse.mp hi))]
    exact Prod.ext rfl (plus _ n)
  · have p : part = false := decide_eq_false h
    have q : decide (returned < n) = false := decide_eq_false h
    simp only [List.length_range, if_pos (show returned ≥ n by omega), q, Bool.false_eq_true, ↓reduceIte]
    simp only [rust, lt', p, Bool.false_eq_true, ↓reduceIte] at members back ⊢
    rw [Nat.add_comm n 1, build_shift, extract_shift] at members ⊢
    rw [Array.toList_map, back _ members]
    exact Prod.ext rfl (plus _ n)

theorem reference_congr (order other : Nat → Nat → Ordering) (n returned : Nat)
    (same : ∀ a < n, ∀ b < n, order a b = other a b) :
    reference order n returned = reference other n returned := by
  have agrees (lt lt' : Nat → Nat → Bool) (h : ∀ a < n, ∀ b < n, lt a b = lt' a b) (rest : Nat) :
      extract lt rest n (build lt n (n / 2) ((List.range n).toArray, 1)) =
        extract lt' rest n (build lt' n (n / 2) ((List.range n).toArray, 1)) := by
    have all : Agrees lt lt' id (List.range n).toArray := by
      intro a ha b hb
      simp only [List.mem_toArray, List.mem_range] at ha hb
      exact h a ha b hb
    have := extract_map rest n _ (build lt' n (n / 2) ((List.range n).toArray, 1)).2
      (all.perm (build_perm lt' n (n / 2) ((List.range n).toArray, 1)))
    rw [← build_map _ _ _ _ all] at this
    simpa only [Array.map_id] using this
  unfold reference smallest
  simp only [List.length_range]
  split
  · rw [agrees _ (fun a b => other a b == .lt) fun a ha b hb => by rw [same a ha b hb]]
  · rw [agrees _ (fun a b => other b a == .lt) fun a ha b hb => by rw [same b hb a ha]]

/-- For the orders that `by_count` accepts, `rank` returns the groups that
`rank_groups` would, in the same order and after as many checks. -/
theorem ranked_eq (isCount : Nat → Bool) (values : Nat → Nat → Nat)
    (group : Nat → Nat → Nat → Ordering) (single : Bool) (keys : List (Key × Bool))
    (index : Nat) (descending reverse : Bool) (n returned : Nat) (budgets : Nat → Nat)
    (key : single = true → ∀ position, ∀ a < n, ∀ b < n, group position a b = Ord.compare a b)
    (accepted : byCount isCount single keys = some (index, descending, reverse))
    (live : ∀ i, 0 < budgets i) (hn : n ≤ 4294967295) (small : ∀ i < n, values index i ≤ 4294967295) :
    Source.Order.rank (values index) descending reverse n returned budgets =
      reference (compareGroups values group keys) n returned := by
  rw [rank_eq _ _ _ _ _ _ live hn small]
  exact (reference_congr _ _ n returned fun a ha b hb =>
    byCount_compare isCount values group single keys index descending reverse a b
      (fun one position => key one position a ha b hb) accepted).symm

end Kasumi.TopK.Drain
