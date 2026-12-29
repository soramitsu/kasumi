import Kasumi.GroupConjunctSource
import Kasumi.GroupCard

namespace Kasumi.GroupConjunct
open Source
open GroupCutoff.Source (maxWord)

theorem inline_eq (x y : UInt8) (a i b j : UInt64) :
    inlinePass x y = selectPass x y ∧ predicate x y = (selectPass x y == 1) ∧
    inlinePriority x a i y b j = priority x a.toNat i.toNat y b.toNat j.toNat := by
  refine ⟨rfl, ?_, ?_⟩
  · unfold predicate selectPass
    cases h : x == y <;> rfl
  simp [inlinePriority, priority, gt_iff_lt, UInt64.lt_iff_toNat_lt]

theorem tags_valid (x y : UInt8) (a i b j : Nat) :
    selectPass x y ≤ 1 ∧ priority x a i y b j ≤ 2 := by
  unfold selectPass priority
  constructor <;> repeat' first | decide | split

private theorem scalar_order (x y : Nat) :
    decode (if x < y then 0 else if x > y then 2 else 1) = compare x y := by
  split
  · rename_i h
    rw [Nat.compare_eq_lt.mpr h]
    rfl
  split
  · rename_i h
    rw [Nat.compare_eq_gt.mpr h]
    rfl
  · rw [Nat.compare_eq_eq.mpr (show x = y by omega)]
    rfl

private theorem size_order (x i y j : Nat) :
    decode (if x < y then 0 else if x > y then 2 else
      if i < j then 0 else if i > j then 2 else 1) =
    (compare x y).then (compare i j) := by
  split
  · rename_i h
    rw [Nat.compare_eq_lt.mpr h]
    rfl
  split
  · rename_i h
    rw [Nat.compare_eq_gt.mpr h]
    rfl
  · rw [Nat.compare_eq_eq.mpr (show x = y by omega)]
    exact scalar_order i j

theorem compare_eq (l r : Rank) : makoto.cmp l r = rust.cmp l r := by
  rcases l with ⟨_ | _, x, i⟩ <;> rcases r with ⟨_ | _, y, j⟩ <;> rfl

/-- The native comparator receives two Boolean unknown flags. The byte
interface also admits other values, which retain their full byte ordering. -/
theorem flag_order_eq (l r : Rank) :
    flagOrder l r = decode (priority l.unknown.toUInt8 l.size l.pos
      r.unknown.toUInt8 r.size r.pos) := by
  change makoto.cmp l r = _
  rw [compare_eq]
  symm
  rcases l with ⟨_ | _, x, i⟩ <;> rcases r with ⟨_ | _, y, j⟩ <;>
    first | rfl | exact size_order x i y j

theorem flag_inline_eq (x y : Bool) (a i b j : UInt64) :
    makoto.cmp ⟨x, a.toNat, i.toNat⟩ ⟨y, b.toNat, j.toNat⟩ =
      decode (inlinePriority x.toUInt8 a i y.toUInt8 b j) := by
  rw [(inline_eq _ _ _ _ _ _).2.2]
  exact flag_order_eq _ _

theorem policy_eq : makoto = rust := by
  have same : makoto.pass = rust.pass := by
    funext range pass
    cases range <;> cases pass <;> rfl
  change Policy.mk makoto.pass GroupCard.Source.minimum makoto.cmp = _
  rw [same, funext (fun a => funext (GroupCard.minimum_eq a)), funext (fun l => funext (compare_eq l))]
  rfl

theorem choose_eq (mask : UInt8) : choose mask = rust := by
  simp [choose, policy_eq]

theorem order_eq (mask : UInt8) (sort : Sorter) (u : UInt64) (r : Bool) (xs : List Child) :
    order (choose mask) sort u r xs = order rust sort u r xs := by
  rw [choose_eq]

/-- Both filters preserve the original source indices and order within a pass. -/
theorem passes (xs : List Child) :
    schedule rust xs =
    xs.zipIdx.filter (fun s => !s.1.range) ++ xs.zipIdx.filter (fun s => s.1.range) := by
  simp [schedule, rust]

theorem schedule_perm (xs : List Child) : (schedule rust xs).Perm xs.zipIdx := by
  rw [passes]
  simpa using List.filter_append_perm (fun s : Slot => !s.1.range) xs.zipIdx

/-- A known estimate of usize::MAX precedes every unknown, even an
unknown that occurs earlier in the original list. -/
theorem known_first (n : UInt64) (i j : Nat) :
    rust.cmp (rank i (some n)) (rank j none) = .lt ∧
    rust.cmp (rank j none) (rank i (some n)) = .gt := by
  exact ⟨rfl, rfl⟩

theorem source_ties (k : Option UInt64) (i j : Nat) :
    rust.cmp (rank i k) (rank j k) = compare i j := by
  simp [rank, rust]

theorem increasing_sizes (x y : UInt64) (i j : Nat) (h : x < y) :
    rust.cmp (rank i (some x)) (rank j (some y)) = .lt := by
  change Ordering.eq.then ((compare x.toNat y.toNat).then _) = _
  rw [Nat.compare_eq_lt.mpr (UInt64.lt_iff_toNat_lt.mp h)]
  rfl

theorem update_eq (b : Nat) (k : Option UInt64) :
    update rust b k = match k with | none => b | some n => min b n.toNat := by
  cases k <;> rfl

/-- Unknown children leave the budget alone. On success the budget is the
minimum of the starting budget and all observed known sizes. -/
def tighten (b : Nat) (x : Rank) : Nat := if x.unknown then b else min b x.size

theorem success (u : UInt64) (r : Bool) (xs : List Slot) (b z : Nat)
    (calls : List Call) (rs : List Rank) (h : walk rust u r b xs = ⟨calls, .ok (z, rs)⟩) :
    calls.map Prod.fst = xs.map Prod.snd ∧ rs.map Rank.pos = xs.map Prod.snd ∧
    z = rs.foldl tighten b := by
  induction xs generalizing b calls rs with
  | nil =>
    simp [walk] at h
    obtain ⟨rfl, rfl, rfl⟩ := h
    exact ⟨rfl, rfl, rfl⟩
  | cons head tail ih =>
    rcases head with ⟨child, i⟩
    cases hk : child.estimate u b r with
    | error e => simp [walk, hk] at h
    | ok k =>
      generalize hw : walk rust u r (update rust b k) tail = w
      rcases w with ⟨cs, e | ⟨z', ranks⟩⟩
      · simp [walk, hk, hw, Except.map] at h
      · simp [walk, hk, hw, Except.map] at h
        obtain ⟨rfl, rfl, rfl⟩ := h
        obtain ⟨h₁, h₂, h₃⟩ := ih _ _ _ hw
        have upd : tighten b (rank i k) = update rust b k := by cases k <;> rfl
        simp [h₁, h₂, List.foldl_cons, upd, h₃, show (rank i k).pos = i from rfl]

/-- Concatenation carries the prefix budget into the next estimate.
Even a zero budget cannot suppress the next error. -/
theorem carry (u : UInt64) (r : Bool) (pre rest : List Slot)
    (b z : Nat) (calls : List Call) (rs : List Rank)
    (ok : walk rust u r b pre = ⟨calls, .ok (z, rs)⟩) :
    walk rust u r b (pre ++ rest) =
      let t := walk rust u r z rest
      ⟨calls ++ t.calls, t.outcome.map (fun (n, more) => (n, rs ++ more))⟩ := by
  induction pre generalizing b calls rs with
  | nil =>
    simp [walk] at ok
    obtain ⟨rfl, rfl, rfl⟩ := ok
    simp only [List.nil_append]
    rcases hw : walk rust u r b rest with ⟨cs, e | ⟨n, ranks⟩⟩ <;> rfl
  | cons head tail ih =>
    rcases head with ⟨child, j⟩
    cases hk : child.estimate u b r with
    | error e => simp [walk, hk] at ok
    | ok k =>
      generalize hw : walk rust u r (update rust b k) tail = w
      rcases w with ⟨cs, e | ⟨z', ranks⟩⟩
      · simp [walk, hk, hw, Except.map] at ok
      · simp [walk, hk, hw, Except.map] at ok
        obtain ⟨rfl, rfl, rfl⟩ := ok
        rcases hr : walk rust u r z' rest with ⟨ts, e | ⟨n, more⟩⟩ <;>
          simp [walk, hk, ih _ _ _ hw, hr, Except.map]

theorem first_error (u : UInt64) (r : Bool) (pre rest : List Slot)
    (b z e i : Nat) (c : Child) (calls : List Call) (rs : List Rank)
    (ok : walk rust u r b pre = ⟨calls, .ok (z, rs)⟩)
    (err : c.estimate u z r = .error e) :
    walk rust u r b (pre ++ (c, i) :: rest) = ⟨calls ++ [(i, z)], .error e⟩ := by
  rw [carry _ _ _ _ _ _ _ _ ok]
  simp [walk, err, Except.map]

/-- The first range sees the smallest known bound from the first pass,
including a zero from a late non-range child. -/
theorem second_pass (u : UInt64) (r : Bool) (xs : List Child)
    (z : Nat) (calls : List Call) (rs : List Rank)
    (ok : walk rust u r u.toNat (xs.zipIdx.filter (fun s => !s.1.range)) =
      ⟨calls, .ok (z, rs)⟩) :
    (walk rust u r u.toNat (schedule rust xs)).calls =
      calls ++ (walk rust u r (rs.foldl tighten u.toNat)
        (xs.zipIdx.filter (fun s => s.1.range))).calls := by
  rw [passes, carry _ _ _ _ _ _ _ _ ok, ← (success _ _ _ _ _ _ _ ok).2.2]

def sorted (d : Policy) (input output : List Rank) : Prop :=
  output.Perm input ∧ output.Pairwise (fun a b => d.cmp a b ≠ .gt)

private theorem total (a b : Rank) :
    rust.cmp a b ≠ .gt ∨ rust.cmp b a ≠ .gt := by
  simp [rust, Ordering.then_eq_gt, Nat.compare_eq_gt]
  omega

private theorem transitive (a b c : Rank) (ab : rust.cmp a b ≠ .gt)
    (bc : rust.cmp b c ≠ .gt) : rust.cmp a c ≠ .gt := by
  simp [rust, Ordering.then_eq_gt, Nat.compare_eq_gt] at *
  omega

/-- The ordered permutation contract is satisfiable. The sorting algorithm
in Rust may differ from the witness used here. -/
theorem sorted_exists (input : List Rank) : ∃ output, sorted rust input output := by
  let le := fun a b => decide (rust.cmp a b ≠ .gt)
  refine ⟨input.mergeSort le, List.mergeSort_perm _ _, ?_⟩
  have h : ∀ x y z, le x y = true → le y z = true → le x z = true := by
    simpa [le] using transitive
  have t : ∀ x y, (le x y || le y x) = true := by
    simpa [le] using total
  simpa [le] using List.pairwise_mergeSort h t input

private theorem antisymm (a b : Rank) (fwd : rust.cmp a b ≠ .gt)
    (back : rust.cmp b a ≠ .gt) : a = b := by
  rcases a with ⟨_ | _, x, i⟩ <;> rcases b with ⟨_ | _, y, j⟩ <;>
    simp [rust, Ordering.then_eq_gt, Nat.compare_eq_gt] at * <;> omega

/-- A sort cannot choose a different order across the two implementations,
including when several known or unknown estimates tie. No stability required. -/
theorem unique_sort (mask : UInt8) (input ms rs : List Rank)
    (a : sorted (choose mask) input ms) (b : sorted rust input rs) : ms = rs := by
  rw [choose_eq] at a
  exact (a.1.trans b.1.symm).eq_of_pairwise (fun x y _ _ => antisymm x y) a.2 b.2

theorem order_with_sorts (mask : UInt8) (ms rs : Sorter) (u : UInt64) (r : Bool)
    (xs : List Child)
    (mlaw : ∀ input, sorted (choose mask) input (ms (choose mask).cmp input))
    (rlaw : ∀ input, sorted rust input (rs rust.cmp input)) :
    order (choose mask) ms u r xs = order rust rs u r xs := by
  have sorts := funext fun input => unique_sort mask _ _ _ (mlaw input) (rlaw input)
  rw [choose_eq] at sorts ⊢
  unfold order
  rw [sorts]

theorem positions (u : UInt64) (r : Bool) (xs : List Child) (z : Nat)
    (calls : List Call) (rs ordered : List Rank)
    (ok : walk rust u r u.toNat (schedule rust xs) = ⟨calls, .ok (z, rs)⟩)
    (law : sorted rust rs ordered) :
    (ordered.map Rank.pos).Perm (List.range' 0 xs.length) ∧ (ordered.map Rank.pos).Nodup := by
  have idx := (success _ _ _ _ _ _ _ ok).2.1
  have p := law.1.map Rank.pos
  rw [idx] at p
  have result := p.trans ((schedule_perm xs).map Prod.snd)
  rw [List.zipIdx_map_snd] at result
  exact ⟨result, result.nodup_iff.mpr (List.nodup_range' 1)⟩

end Kasumi.GroupConjunct
