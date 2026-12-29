import Kasumi.DirectoryPageSearch

namespace Kasumi.DirectoryPage
open Source

/-! Ranks in an accepted branch. -/

theorem below_step {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (branch : isLeaf s = false)
    {i : Nat} (h : i < count s) :
    below' s (i + 1) = below' s i + counted s false (start s i) ∧ 0 < counted s false (start s i) ∧
      below' s (i + 1) < 2 ^ 64 := by
  have value := page.value i h
  rw [if_neg (by simp [branch])] at value
  simp only [childStatus] at value
  split at value; · omega
  split at value; · omega
  split at value; · omega
  have sum : below' s (i + 1) = below' s i + counted s (isLeaf s) (start s i) := rfl
  rw [branch] at sum
  have : counted s false (start s i) = word s (keyEnd s (start s i) + 48) := rfl
  omega

theorem below_mono {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (branch : isLeaf s = false)
    {i j : Nat} (h : i < j) (last : j ≤ count s) : below' s i < below' s j := by
  induction j with
  | zero => omega
  | succ j ih =>
    have := below_step page branch (i := j) (by omega)
    by_cases same : i = j
    · subst same; omega
    · have := ih (by omega) (by omega); omega

theorem Accepted.branch_fit {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling)
    (branch : isLeaf s = false) {i : Nat} (h : i < count s) : Source.fits s (used s) false (start s i) :=
  branch ▸ page.fit h

theorem branch_next (s : Bytes) (branch : isLeaf s = false) (i : Nat) :
    next s false (start s i) = start s (i + 1) := by
  simp only [start, entryAt, branch]

theorem choose_eq {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (branch : isLeaf s = false)
    (left i ordinal : Nat) (size : left = count s - i) (h : i ≤ count s) (low : below' s i ≤ ordinal) :
    (below' s (count s) ≤ ordinal ∧
      choose s (used s) (start s i) i (count s) (ordinal - below' s i) = 0 ∧
      inner s (used s) (start s i) i (count s) (ordinal - below' s i) = ordinal - below' s (count s)) ∨
    ∃ j < count s, below' s j ≤ ordinal ∧ ordinal < below' s (j + 1) ∧
      choose s (used s) (start s i) i (count s) (ordinal - below' s i) = place (start s j) j ∧
      inner s (used s) (start s i) i (count s) (ordinal - below' s i) = ordinal - below' s j := by
  induction left generalizing i with
  | zero =>
    have : i = count s := by omega
    subst this
    refine .inl ⟨low, ?_, ?_⟩
    · rw [choose, if_pos (by omega)]
    · rw [inner, if_pos (by omega)]
  | succ left ih =>
    have here : i < count s := by omega
    obtain ⟨sum, some, _⟩ := below_step page branch here
    have fine := Decidable.not_not.mpr (page.branch_fit branch here)
    have more : ¬i ≥ count s := by omega
    rw [choose, inner, if_neg more, if_neg more, if_neg fine, if_neg fine, branch_next s branch]
    by_cases inside : ordinal - below' s i < counted s false (start s i)
    · rw [if_pos inside, if_pos inside]
      exact .inr ⟨i, here, low, by omega, rfl, rfl⟩
    · rw [if_neg inside, if_neg inside, show ordinal - below' s i - counted s false (start s i) =
        ordinal - below' s (i + 1) by omega]
      exact ih (i + 1) (by omega) (by omega) (by omega)

/-- `pick` returns the child that holds the entry with this rank and the rank
below that child, or zero when the page has no such entry. -/
theorem pick_finds {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (branch : isLeaf s = false)
    (ordinal : Nat) :
    (word s 52 ≤ ordinal ∧ pick s ordinal = (0, ordinal - word s 52)) ∨
    ∃ i < count s, below' s i ≤ ordinal ∧ ordinal < below' s (i + 1) ∧
      pick s ordinal = (place (start s i) i, ordinal - below' s i) := by
  have all := choose_eq page branch (count s) 0 ordinal rfl (by omega) (by simp [below'])
  simp only [below', Nat.sub_zero, start, entryAt] at all
  rcases all with ⟨past, zero, rest⟩ | ⟨i, h, low, high, found, rest⟩
  · exact .inl ⟨page.total ▸ past, by simp only [pick, ← page.total]; exact Prod.ext zero rest⟩
  · exact .inr ⟨i, h, low, high, Prod.ext found rest⟩

/-- `preceding` adds up the children before child `index`. -/
theorem preceding_sums {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (branch : isLeaf s = false)
    (index : Nat) (h : index ≤ count s) : preceding s index = below' s index := by
  have all (left i : Nat) (h : i + left ≤ count s) :
      tally s (used s) (start s i) left (below' s i) = below' s (i + left) := by
    induction left generalizing i with
    | zero => rfl
    | succ left ih =>
      have here : i < count s := by omega
      obtain ⟨sum, some, top⟩ := below_step page branch here
      rw [tally, if_neg (Decidable.not_not.mpr (page.branch_fit branch here)), branch_next s branch, ← sum]
      split
      · have full : left = 0 := by
          refine Decidable.byContradiction fun more => ?_
          have grows := below_mono page branch (i := i + 1) (j := count s) (by omega) (Nat.le_refl _)
          have := page.total
          have := word_lt s 52
          omega
        subst full
        show _ = below' s (i + 1)
        omega
      · rw [ih (i + 1) (by omega)]; congr 1; omega
  have := all index 0 (by omega)
  simpa [start, entryAt, below'] using this

/-! Whole directories. -/

/-- A directory in memory: every branch page with the page of each child. -/
inductive Tree where
  | leaf (page : Bytes)
  | branch (page : Bytes) (child : Nat → Tree)

/-- The keys of a directory from left to right. -/
def Tree.keys : Tree → List Key
  | .leaf s => (List.range (count s)).map (keyNo s)
  | .branch s child => (List.range (count s)).flatMap fun i => (child i).keys

/-- Accepted pages, whose parents count the entries of each child. `Bounds::check`
compares that count with the header of the child. -/
def Tree.Sound (ceiling : Nat) : Tree → Prop
  | .leaf s => Accepted s ceiling ∧ isLeaf s = true
  | .branch s child => Accepted s ceiling ∧ isLeaf s = false ∧
      ∀ i < count s, (child i).Sound ceiling ∧ (child i).keys.length = counted s false (start s i)

/-- `at_ordinal`: `pick` at every branch, then entry `ordinal` of the leaf. -/
def Tree.atOrdinal : Tree → Nat → Option Key
  | .leaf s, ordinal =>
    let pos := nth s (samples s (isLeaf s) (count s)) ordinal
    if pos < 64 then none else some (keyAt s pos)
  | .branch s child, ordinal =>
    let (place, rest) := pick s ordinal
    if place < 64 then none else (child (place / 65536)).atOrdinal rest

theorem flatten_at (f : Nat → List Key) (size : Nat → Nat) (n i rest : Nat) (h : i < n)
    (sizes : ∀ i < n, (f i).length = size i) (inside : rest < size i) :
    ((List.range n).flatMap f)[((List.range i).map size).sum + rest]? = (f i)[rest]? := by
  induction n generalizing i rest with
  | zero => omega
  | succ n ih =>
    have total (m : Nat) (hm : m ≤ n) :
        ((List.range m).flatMap f).length = ((List.range m).map size).sum := by
      induction m with
      | zero => rfl
      | succ m ihm =>
        rw [List.range_succ, List.flatMap_append, List.map_append, List.length_append, List.sum_append,
          ihm (by omega)]
        simp [sizes m (by omega)]
    rw [List.range_succ, List.flatMap_append]
    by_cases last : i = n
    · subst last
      rw [List.getElem?_append_right (by rw [total i (Nat.le_refl _)]; omega), total i (Nat.le_refl _)]
      simp
    · rw [List.getElem?_append_left, ih i rest (by omega) (fun i h => sizes i (by omega)) inside]
      rw [total n (Nat.le_refl _)]
      have split : ((List.range n).map size).sum ≥ ((List.range i).map size).sum + size i := by
        have mono (m : Nat) (h : i < m) :
            ((List.range m).map size).sum ≥ ((List.range i).map size).sum + size i := by
          induction m with
          | zero => omega
          | succ m ihm =>
            rw [List.range_succ, List.map_append, List.sum_append]
            by_cases same : i = m
            · subst same; simp
            · have := ihm (by omega); omega
        exact mono n (by omega)
      omega

theorem below_sum (s : Bytes) (branch : isLeaf s = false) (n : Nat) :
    below' s n = ((List.range n).map fun i => counted s false (start s i)).sum := by
  induction n with
  | zero => rfl
  | succ n ih => rw [List.range_succ, List.map_append, List.sum_append, ← ih]; simp [below', branch]

/-- The ordinal walk returns the entry with that rank in the whole directory. -/
theorem ordinal_walk (ceiling : Nat) (tree : Tree) (sound : tree.Sound ceiling) (ordinal : Nat) :
    tree.atOrdinal ordinal = tree.keys[ordinal]? := by
  induction tree generalizing ordinal with
  | leaf s =>
    obtain ⟨page, leaf⟩ := sound
    simp only [Tree.atOrdinal, Tree.keys, nth_finds page]
    by_cases h : ordinal < count s
    · have := start_low s ordinal
      rw [if_pos h, if_neg (by omega)]
      simp [h]
    · rw [if_neg h, if_pos (by omega)]
      simp only [List.getElem?_map]
      rw [List.getElem?_eq_none (by simp; omega)]; rfl
  | branch s child ih =>
    obtain ⟨page, branch, children⟩ := sound
    simp only [Tree.atOrdinal, Tree.keys]
    rcases pick_finds page branch ordinal with ⟨past, eq⟩ | ⟨i, h, low, high, eq⟩
    · rw [eq]
      simp only
      rw [if_pos (by omega), List.getElem?_eq_none]
      have all : ∀ n ≤ count s, ((List.range n).flatMap fun i => (child i).keys).length = below' s n := by
        intro n hn
        induction n with
        | zero => rfl
        | succ n ihn =>
          rw [List.range_succ, List.flatMap_append, List.length_append, ihn (by omega)]
          simp [below', branch, (children n (by omega)).2]
      rw [all _ (Nat.le_refl _), page.total]; exact past
    · have low' := start_small page h
      rw [eq]
      simp only [place]
      rw [if_neg (by omega), show (start s i + 65536 * i) / 65536 = i by omega,
        ih i (children i h).1]
      have := flatten_at (fun i => (child i).keys) (fun i => counted s false (start s i)) (count s) i
        (ordinal - below' s i) h (fun i h => (children i h).2)
        (by have := below_step page branch h; show _ < counted s false (start s i); omega)
      rw [← below_sum s branch, show below' s i + (ordinal - below' s i) = ordinal by omega] at this
      exact this.symm

/-! The Rust code on an accepted page. -/

/-- The samples that `validate_entries` leaves in `PageInfo`. -/
def info (s : Bytes) : Samples :=
  ⟨start s (count s - 1), start s (count s / 4), start s (count s / 2), start s (3 * count s / 4)⟩

/-- `page_entry` reads every entry of an accepted page. -/
theorem read_entry {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) {i : Nat} (h : i < count s) :
    pageEntry s (start s i) (used s) =
      .ok (⟨keyNo s i, slice s (keyEnd s (start s i)) (width (isLeaf s))⟩, start s (i + 1)) := by
  have := page.size
  have ok := page.key i h
  have := ok.header
  rcases pageEntry_cases s (used s) (start s i) (isLeaf s) (by omega) (by omega) (by omega) rfl with
    ⟨_, _, eq⟩ | ⟨e, _, nonzero, bad⟩
  · exact eq
  · have zero := keyStatus_zero.mpr ok
    rcases bad with bad | ⟨_, over, _⟩
    · omega
    · have := page.fits i h
      have same : start s (i + 1) = next s (isLeaf s) (start s i) := rfl
      omega

/-- A found entry by its number, as the binding unpacks it. -/
def packFound : Option (Nat × Nat × Bool) → Nat
  | none => 0
  | some (index, pos, equal) => place pos index + if equal then 4294967296 else 0

def hitRust (s : Bytes) (k : Key) (m : Nat) : Option (Nat × Nat × Bool) :=
  if m = 0 then none else some (m - 1, start s (m - 1), keyNo s (m - 1) = k)

theorem search_eq {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (k : Key) (exclusive : Bool)
    (m : Nat) (cut : ∀ i < count s, (Before (keyNo s i) k exclusive ↔ i < m)) (left i : Nat)
    (best : Option (Nat × Nat × Bool)) (inside : i + left ≤ count s) :
    search s (used s) k exclusive left i (start s i) best =
      .ok (if m ≤ i ∨ left = 0 then best else hitRust s k (min m (i + left))) := by
  induction left generalizing i best with
  | zero => simp [search]
  | succ left ih =>
    have here : i < count s := by omega
    simp only [search, bind, read_entry page here, Except.bind]
    have before := cut i here
    cases order : (keyNo s i).compare k with
    | gt =>
      have : ¬i < m := fun h => by have := before.mpr h; simp [Before, order] at this
      simp only
      rw [if_pos (by omega)]
    | eq =>
      have equal := Key.compare_eq.mp order
      cases exclusive with
      | true =>
        have : ¬i < m := fun h => by have := before.mpr h; simp [Before, order] at this
        simp only [if_true]
        rw [if_pos (by omega)]
      | false =>
        have : i < m := before.mp (.inr ⟨order, rfl⟩)
        have last : min m (i + (left + 1)) = i + 1 := by
          refine Nat.le_antisymm (Nat.le_of_not_lt fun more => ?_) (by omega)
          have := before_down page k false (Nat.lt_succ_self i) (by omega)
            ((cut (i + 1) (by omega)).mpr (by omega))
          rw [order] at this; cases this
        simp only [Bool.false_eq_true, if_false]
        rw [if_neg (by omega), last, hitRust, if_neg (by omega), Nat.add_sub_cancel]
        simp [equal]
    | lt =>
      have : i < m := before.mp (.inl order)
      have differ : keyNo s i ≠ k := fun equal => by
        rw [Key.compare_eq.mpr equal] at order; cases order
      simp only
      rw [ih (i + 1) _ (by omega), if_neg (show ¬(m ≤ i ∨ left + 1 = 0) by omega)]
      congr 1
      split
      · rw [show min m (i + (left + 1)) = i + 1 by omega, hitRust, if_neg (by omega), Nat.add_sub_cancel]
        simp [differ]
      · congr 2; omega

theorem before_bound {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (k : Key) (exclusive : Bool)
    (m : Nat) (cut : ∀ i < count s, (Before (keyNo s i) k exclusive ↔ i < m)) {i : Nat} (h : i < count s) :
    beforeBound s (used s) k exclusive (start s i) = .ok (decide (i < m)) := by
  simp only [beforeBound, bind, read_entry page h, Except.bind]
  congr 1
  rw [Bool.eq_iff_iff, decide_eq_true_iff, ← cut i h]
  cases order : (keyNo s i).compare k <;> cases exclusive <;> simp [Before, order]

/-- `floor_window` and the loop after it find what `floor` finds. -/
theorem floors_agree {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (size : s.length = 16384)
    (t r : Bytes) (kind : Nat) (kk : kind ≤ 1) (empty : kind = 0 → r = []) (exclusive : Bool) :
    ∃ found, rustFloor s (info s) (keyOf t r kind) exclusive = .ok found ∧
      packFound found = floor s (samples s (isLeaf s) (count s)) t r kind exclusive := by
  obtain ⟨m, hm, cut⟩ := cut_of page (keyOf t r kind) exclusive
  have some := page.some
  refine ⟨hitRust s (keyOf t r kind) m, ?_, ?_⟩
  case refine_2 =>
    have eq := seek_eq page t r kind kk empty exclusive m hm cut
    change floor s (samples s (isLeaf s) (count s)) t r kind exclusive = _ at eq
    rw [eq, hitRust, hit]
    split
    · rfl
    · simp [packFound]
  have all (i stop : Nat) (low : i < stop) (reach : i < m ∨ m = 0) (h : stop ≤ count s) (h' : m ≤ stop) :
      search s (used s) (keyOf t r kind) exclusive (stop - i) i (start s i) none =
        .ok (hitRust s (keyOf t r kind) m) := by
    rw [search_eq page _ exclusive m cut _ _ _ (by omega)]
    congr 1
    split
    · rw [show m = 0 by omega, hitRust, if_pos rfl]
    · congr 1; omega
  have bound (i : Nat) (h : i < count s) := before_bound page _ exclusive m cut h
  simp only [rustFloor, bind]
  rw [number_half _ _ (by omega), number_quad _ _ (by omega)]
  change (window s (count s) (used s) (info s) (keyOf t r kind) exclusive).bind _ = _
  have row : (keyOf t r kind).row = none ↔ kind = 0 := by
    simp only [keyOf]
    by_cases h : kind = 1 <;> simp [h]
    omega
  simp only [window]
  by_cases plain : kind = 0 ∨ count s < 16
  · rw [if_pos (by rwa [row])]
    exact all 0 (count s) some (by omega) (Nat.le_refl _) hm
  rw [if_neg (by rwa [row])]
  simp only [bind, info]
  rw [bound _ (by omega)]
  simp only [Except.bind]
  by_cases upper : count s / 2 < m
  · simp only [upper, decide_true, if_true]
    rw [bound _ (by omega)]
    by_cases last : 3 * count s / 4 < m
    · simp only [last, decide_true, if_true]
      exact all _ _ (by omega) (.inl last) (Nat.le_refl _) hm
    · simp only [last, decide_false, Bool.false_eq_true, if_false]
      exact all _ _ (by omega) (.inl upper) (by omega) (by omega)
  · simp only [upper, decide_false, Bool.false_eq_true, if_false]
    rw [bound _ (by omega)]
    by_cases last : count s / 4 < m
    · simp only [last, decide_true, if_true]
      exact all _ _ (by omega) (.inl last) (by omega) (by omega)
    · simp only [last, decide_false, Bool.false_eq_true, if_false]
      exact all 0 _ (by omega) (by omega) (by omega) (by omega)

/-- The loop of `at_ordinal` finds what `pick` finds. -/
theorem picks_agree {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (branch : isLeaf s = false)
    (ordinal : Nat) :
    (rustPick s (used s) (count s) 0 64 ordinal = .ok none ∧ (pick s ordinal).1 = 0) ∨
    ∃ i pos rest, rustPick s (used s) (count s) 0 64 ordinal = .ok (some (i, pos, rest)) ∧
      pick s ordinal = (place pos i, rest) := by
  have all (left i ordinal : Nat) (size : i + left = count s) :
      rustPick s (used s) left i (start s i) ordinal =
        .ok (if choose s (used s) (start s i) i (count s) ordinal = 0 then none
          else some (choose s (used s) (start s i) i (count s) ordinal / 65536,
            choose s (used s) (start s i) i (count s) ordinal % 65536,
            inner s (used s) (start s i) i (count s) ordinal)) := by
    induction left generalizing i ordinal with
    | zero => rw [rustPick, choose, if_pos (show i ≥ count s by omega), if_pos rfl]
    | succ left ih =>
      have here : i < count s := by omega
      have low := start_small page here
      have fits := page.fits i here
      have size := page.size
      have fine := Decidable.not_not.mpr (page.branch_fit branch here)
      have more : ¬i ≥ count s := by omega
      have value : number (slice (slice s (keyEnd s (start s i)) (width (isLeaf s))) 48 8) =
          counted s false (start s i) := by
        have wide : start s (i + 1) = keyEnd s (start s i) + width (isLeaf s) := rfl
        rw [branch] at wide ⊢
        simp only [width, Bool.false_eq_true, if_false] at wide ⊢
        rw [slice_slice _ _ _ _ _ (by omega), number_word _ _ (by omega)]
        rfl
      simp only [rustPick, bind, read_entry page here, Except.bind, value]
      rw [choose, inner, if_neg more, if_neg more, if_neg fine, if_neg fine, branch_next s branch]
      by_cases inside : ordinal < counted s false (start s i)
      · simp only [inside, if_true, place]
        rw [if_neg (by omega)]
        congr 3
        · omega
        · congr 1; omega
      · simp only [inside, if_false]
        exact ih (i + 1) _ (by omega)
  have eq := all (count s) 0 ordinal (by omega)
  simp only [start, entryAt] at eq
  rw [eq]
  change (_ ∧ choose s (used s) 64 0 (count s) ordinal = 0) ∨ _
  by_cases zero : choose s (used s) 64 0 (count s) ordinal = 0
  · exact .inl ⟨by rw [if_pos zero], zero⟩
  · refine .inr ⟨_, _, _, by rw [if_neg zero], ?_⟩
    show (choose s (used s) 64 0 (count s) ordinal, inner s (used s) 64 0 (count s) ordinal) = _
    congr 1
    simp only [place]; omega

end Kasumi.DirectoryPage
