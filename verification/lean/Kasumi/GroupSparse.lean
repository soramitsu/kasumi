import Kasumi.GroupSparseSource

namespace Kasumi.GroupSparse
open Source

/-- Mathematical ceiling division. Only the quotient is incremented on
the machine, so the calculation also works at the maximum word. -/
theorem cutoff_eq (size : Nat) : cutoff size = (size + 7) / 8 := by
  unfold cutoff
  split <;> omega

theorem inline_eq (x y : UInt64) :
    (inlineCutoff x).toNat = cutoff x.toNat ∧
    inlineSingle x y = single x.toNat y.toNat ∧
    inlineBelow x y = (below x.toNat y.toNat == 1) ∧
    inlineMultiple x y = multiple x.toNat y.toNat := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · simp [inlineCutoff, cutoff, ← UInt64.toNat_inj, apply_ite UInt64.toNat]
    have := x.toNat_lt
    split <;> omega
  · simp [inlineSingle, single, UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt]
  · rw [Bool.eq_iff_iff]
    simp [inlineBelow, below, UInt64.lt_iff_toNat_lt]
  · simp [inlineMultiple, multiple, ← UInt64.toNat_inj, UInt64.le_iff_toNat_le]

theorem decisions_eq : makoto = rust := by
  unfold makoto rust
  congr 1
  · funext n
    exact cutoff_eq n
  · funext n k
    rw [Bool.eq_iff_iff]
    simp [single]
  · funext n k
    rw [Bool.eq_iff_iff]
    simp [below]
  · funext v n
    rw [Bool.eq_iff_iff]
    simp [multiple]

theorem select_eq (size cap : Nat) (poll : Nat → Bool) (lengths : List Nat) :
    select makoto size cap poll lengths = select rust size cap poll lengths := by
  rw [decisions_eq]

theorem below_iff (rows size : Nat) :
    rows < cutoff size ↔ 8 * rows < size := by
  rw [cutoff_eq]
  omega

theorem single_iff (rows size : Nat) :
    single rows (cutoff size) = 1 ↔ 2 ≤ rows ∧ 8 * rows < size := by
  simp [single, below_iff]

theorem multiple_iff (values rows : Nat) :
    multiple values rows = 1 ↔ 0 < values ∧ 2 * values ≤ rows := by
  simp [multiple]
  omega

def polled (poll : Nat → Bool) (start count : Nat) : Prop :=
  ∀ i, start ≤ i → i < start + count → poll i

private theorem polled_cons (poll : Nat → Bool) (start count : Nat) :
    polled poll start (count + 1) ↔ poll start ∧ polled poll (start + 1) count := by
  constructor
  · intro ok
    exact ⟨ok start (by omega) (by omega), fun i h k => ok i (by omega) (by omega)⟩
  · rintro ⟨first, rest⟩ i lo hi
    by_cases h : i = start
    · exact h ▸ first
    · exact rest i (by omega) (by omega)

private theorem polled_nil (poll : Nat → Bool) (start : Nat) :
    polled poll start 0 := by
  intro i lo hi
  omega

/-- After a nonempty suffix the final totals bound every earlier prefix.
An empty suffix only checks occupancy, since the last posting was already
checked against the candidate cap and the sparse cutoff. -/
theorem walk_iff (limit cap : Nat) (poll : Nat → Bool) (values rows total : Nat)
    (ns : List Nat) :
    walk makoto limit cap poll values rows ns = .accepted total ↔
      total = rows + ns.sum ∧ (ns = [] ∨ total ≤ cap ∧ total < limit) ∧
      0 < values + ns.length ∧ 2 * (values + ns.length) ≤ total ∧
      polled poll values ns.length := by
  induction ns generalizing values rows with
  | nil =>
    simp [walk, makoto, multiple_iff, polled_nil]
    split <;> simp_all <;> omega
  | cons n ns ih =>
    simp only [walk, List.sum_cons, List.length_cons, polled_cons, List.cons_ne_nil, false_or]
    by_cases ok : poll values
    · by_cases budget : rows + n > cap
      · simp [ok, budget]
        omega
      · by_cases fits : rows + n < limit
        · simp only [ok, budget, ↓reduceIte, true_and, show makoto.more (rows + n) limit = true
              from by simp [makoto, below, fits], ih]
          have : values + 1 + ns.length = values + (ns.length + 1) := by omega
          rw [this, Nat.add_assoc]
          by_cases h : ns = []
          · subst ns
            simp
            omega
          · simp [h]
        · simp [ok, budget, makoto, below, fits]
          omega
    · simp [ok]

/-- One posting and many postings implement the same condition. Equality
at two rows per dictionary value is allowed. Equality at one eighth of
the collection is rejected. -/
theorem select_iff (size cap : Nat) (poll : Nat → Bool) (ns : List Nat) (total : Nat) :
    select makoto size cap poll ns = .accepted total ↔
      total = ns.sum ∧ total ≤ cap ∧ 8 * total < size ∧
      0 < ns.length ∧ 2 * ns.length ≤ total ∧ polled poll 0 ns.length := by
  match ns with
  | [] => simp [select]
  | [n] =>
    by_cases ok : poll 0
    · by_cases fits : n > cap
      · simp [select, ok, fits, polled_cons, polled_nil]
        omega
      · simp [select, makoto, ok, fits, polled_cons, polled_nil, single_iff]
        split <;> simp_all <;> omega
    · simp [select, ok, polled_cons]
  | n :: m :: ns =>
    simp only [select, walk_iff, List.cons_ne_nil, false_or, Nat.zero_add]
    simp only [makoto, below_iff, and_assoc]

/-- All postings prior to the first stop have a bounded cumulative
length. This holds across the boundary between the stored page and
the rest of the same iterator. -/
theorem walk_prefix (limit cap : Nat) (poll : Nat → Bool) (values rows : Nat)
    (before after : List Nat) (ok : polled poll values before.length)
    (fits : rows + before.sum ≤ cap) (small : rows + before.sum < limit) :
    walk makoto limit cap poll values rows (before ++ after) =
      walk makoto limit cap poll (values + before.length) (rows + before.sum) after := by
  induction before generalizing values rows with
  | nil => simp
  | cons n ns ih =>
    rw [List.length_cons, polled_cons] at ok
    simp only [List.sum_cons] at fits small
    have within : ¬ rows + n > cap := by omega
    have belowLimit : makoto.more (rows + n) limit = true := by
      simp [makoto, below]; omega
    simp only [List.cons_append, walk, ok.1, within, belowLimit, ↓reduceIte]
    rw [ih _ _ ok.2 (by omega) (by omega), List.length_cons, List.sum_cons,
      Nat.add_assoc, Nat.add_comm 1, Nat.add_assoc]

theorem reached (size cap : Nat) (poll : Nat → Bool) (before after : List Nat)
    (n : Nat) (many : 2 ≤ (before ++ n :: after).length)
    (ok : polled poll 0 before.length) (fits : before.sum ≤ cap) (small : 8 * before.sum < size) :
    select makoto size cap poll (before ++ n :: after) =
      if poll before.length then
        let total := before.sum + n
        if total > cap then .overCap before.length total
        else if 8 * total < size then
          walk makoto (cutoff size) cap poll (before.length + 1) total after
        else .fallback
      else .cancelled before.length := by
  have multi (ns : List Nat) (h : 2 ≤ ns.length) :
      select makoto size cap poll ns = walk makoto (cutoff size) cap poll 0 0 ns := by
    match ns with
    | [] | [_] => simp at h
    | _ :: _ :: _ => rfl
  rw [multi _ many, walk_prefix _ _ _ _ _ before _ ok (by simpa) (by simpa [below_iff]),
      Nat.zero_add, Nat.zero_add, walk]
  simp [makoto, below, below_iff]

/-- Cancellation occurs before the budget check. A candidate cap failure
wins over the decision to decline the range, even on the one-posting path. -/
theorem single_step (size cap : Nat) (poll : Nat → Bool) (n : Nat) :
    select makoto size cap poll [n] =
      if poll 0 then
        if n > cap then .overCap 0 n
        else if 2 ≤ n ∧ 8 * n < size then .accepted n else .fallback
      else .cancelled 0 := by
  simp [select, makoto, single_iff]

/-- Scalar range postings are nonempty and disjoint. Their total length
is bounded by the number of collection IDs. Under these hypotheses every
partial row count and distinct-value counter fits a 64-bit word. -/
theorem prefix_bound (size : UInt64) (before rest : List Nat)
    (positive : ∀ n ∈ before, 0 < n) (bounded : (before ++ rest).sum ≤ size.toNat) :
    before.length ≤ before.sum ∧ before.sum < 2^64 := by
  constructor
  · clear bounded
    induction before with
    | nil => simp
    | cons n ns ih =>
      simp at positive
      have := ih positive.2
      simp
      omega
  · rw [List.sum_append] at bounded
    have := size.toNat_lt
    omega

/-- A subsequent page gather over the same disjoint postings can use
the returned row count as the exact number of borrowed IDs. -/
theorem match_count {α : Type} (size cap : Nat) (poll : Nat → Bool)
    (postings : List (List α)) (total : Nat)
    (ok : select makoto size cap poll (postings.map List.length) = .accepted total) :
    total = postings.flatten.length := by
  rw [List.length_flatten]
  exact ((select_iff _ _ _ _ _).mp ok).1

end Kasumi.GroupSparse
