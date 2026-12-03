import Kasumi.QuerySource

namespace Kasumi.Query

/-- The laws of the Rust key's Ord comparator used by the proof. The order
    relation is a separate parameter of the specification. -/
structure OrderedKeys (cmp : α → α → Ordering) (lt : α → α → Prop) : Prop where
  equal : ∀ {a b}, cmp a b = .eq → a = b
  less : ∀ {a b}, cmp a b = .lt ↔ lt a b
  greater : ∀ {a b}, cmp a b = .gt → lt b a
  trans : ∀ {a b c}, lt a b → lt b c → lt a c
  irrefl : ∀ a, ¬ lt a a

theorem string_keys : OrderedKeys (compare (α := String)) (· < ·) where
  equal := Std.compare_eq_iff_eq.mp
  less := compareOfLessAndEq_eq_lt
  greater := (compareOfLessAndEq_eq_gt String.le_antisymm String.le_total String.not_le _ _).mp
  trans := String.lt_trans
  irrefl := String.lt_irrefl

variable {cmp : α → α → Ordering} {lt : α → α → Prop}

theorem mem_merge (order : OrderedKeys cmp lt) (k : α) (xs ys : List α) :
    k ∈ merge cmp xs ys ↔ k ∈ xs ∨ k ∈ ys := by
  induction xs, ys using merge.induct cmp with
  | case1 ys => simp [merge]
  | case2 x xs => simp [merge]
  | case3 a as b bs h ih => simp only [merge, h, List.mem_cons, ih]; grind
  | case4 a as b bs h ih => simp only [merge, h, List.mem_cons, ih]; grind
  | case5 a as b bs h ih =>
    obtain rfl := order.equal h
    simp only [merge, h, List.mem_cons, ih]
    grind

private theorem below_rest (order : OrderedKeys cmp lt) {a b : α} {bs : List α}
    (ab : lt a b) (sorted : (b :: bs).Pairwise lt) : ∀ k ∈ b :: bs, lt a k := by
  intro k member
  rcases List.mem_cons.mp member with rfl | mem
  · exact ab
  · exact order.trans ab ((List.pairwise_cons.mp sorted).1 k mem)

theorem merge_strict (order : OrderedKeys cmp lt) (xs ys : List α) :
    xs.Pairwise lt → ys.Pairwise lt → (merge cmp xs ys).Pairwise lt := by
  induction xs, ys using merge.induct cmp with
  | case1 ys => simp [merge]
  | case2 x xs => simp [merge]
  | case3 a as b bs h ih =>
    intro sx sy
    simp only [merge, h, List.pairwise_cons]
    refine ⟨?_, ih sx.tail sy⟩
    intro k hk
    rcases (mem_merge order k _ _).1 hk with hx | hy
    · exact (List.pairwise_cons.mp sx).1 k hx
    · exact below_rest order (order.less.mp h) sy k hy
  | case4 a as b bs h ih =>
    intro sx sy
    simp only [merge, h, List.pairwise_cons]
    refine ⟨?_, ih sx sy.tail⟩
    intro k hk
    rcases (mem_merge order k _ _).1 hk with hx | hy
    · exact below_rest order (order.greater h) sx k hx
    · exact (List.pairwise_cons.mp sy).1 k hy
  | case5 a as b bs h ih =>
    obtain rfl := order.equal h
    intro sx sy
    simp only [merge, h, List.pairwise_cons]
    refine ⟨?_, ih sx.tail sy.tail⟩
    intro k hk
    rcases (mem_merge order k _ _).1 hk with hx | hy
    · exact (List.pairwise_cons.mp sx).1 k hx
    · exact (List.pairwise_cons.mp sy).1 k hy

/-- Rows-backed logical-ID pages contain the first limit distinct IDs in
    increasing order from the live/archive union strictly beyond the cursor. -/
theorem rows_page_correct (order : OrderedKeys cmp lt) (cursor : Option α) (limit : Nat)
    (live archived : List α) (sl : live.Pairwise lt) (sa : archived.Pairwise lt) :
    ∃ eligible : List α, eligible.Pairwise lt ∧ eligible.Nodup ∧
      (∀ k, k ∈ eligible ↔ (k ∈ live ∨ k ∈ archived) ∧ (∀ c, cursor = some c → lt c k)) ∧
      page cmp cursor limit live archived = eligible.take limit := by
  let eligible := merge cmp (live.filter (afterCursor cmp cursor)) (archived.filter (afterCursor cmp cursor))
  have strict : eligible.Pairwise lt := merge_strict order _ _ (sl.filter _) (sa.filter _)
  have distinct : eligible.Nodup := by
    apply List.Pairwise.imp (R := lt) _ strict
    intro a b ab eq
    subst b
    exact order.irrefl a ab
  refine ⟨eligible, strict, distinct, ?_, rfl⟩
  intro k
  simp only [eligible, mem_merge order, List.mem_filter]
  cases cursor with
  | none => simp [afterCursor]
  | some c => simp [afterCursor, order.less]; grind

theorem rows_page_bounded (cursor : Option α) (limit : Nat) (live archived : List α) :
    (page cmp cursor limit live archived).length ≤ limit := by
  simp only [page, List.length_take]
  exact Nat.min_le_left ..

end Kasumi.Query
