import Kasumi.GroupLeafSource

namespace Kasumi.GroupLeaf
open Source
open GroupCandidate.Source (Ids)
open GroupStored.Source (Batch Failure)
open GroupStored (Valid allowed)

theorem id_tag (a b : Bytes) : idTag a b = GroupRefill.Source.tag (compare a b) := by
  induction a generalizing b with
  | nil => cases b <;> rfl
  | cons x xs ih =>
    cases b with
    | nil => rfl
    | cons y ys =>
      rw [idTag, List.compare_cons_cons]
      change _ = GroupRefill.Source.tag ((compare x.val y.val).then (compare xs ys))
      rcases Nat.lt_trichotomy x.val y.val with lt | eq | gt
      · rw [if_pos (show x < y from lt), Nat.compare_eq_lt.mpr lt]
        rfl
      · rw [Fin.ext eq]
        simp [ih]
      · rw [if_neg (show ¬ x < y from Nat.not_lt.mpr (Nat.le_of_lt gt)),
            if_pos (show x > y from gt), Nat.compare_eq_gt.mpr gt]
        rfl

/-- The indexed loop compares what is left of both IDs. Its result from the
first index is the recursive tag. -/
theorem id_loop (a b : Bytes) (i : Nat) :
    idFrom a b i = idTag (a.drop i) (b.drop i) := by
  fun_induction idFrom a b i with
  | case1 i h lt =>
    rw [List.drop_eq_getElem_cons h.1, List.drop_eq_getElem_cons h.2, idTag, if_pos lt]
  | case2 i h lt gt =>
    rw [List.drop_eq_getElem_cons h.1, List.drop_eq_getElem_cons h.2, idTag, if_neg lt, if_pos gt]
  | case3 i h lt gt ih =>
    rw [List.drop_eq_getElem_cons h.1, List.drop_eq_getElem_cons h.2, idTag, if_neg lt, if_neg gt, ih]
  | case4 i h ha =>
    have hb : b.length ≤ i := by omega
    rw [List.drop_eq_nil_of_le hb, List.drop_eq_getElem_cons ha]
    rfl
  | case5 i h ha hb =>
    rw [List.drop_eq_nil_of_le (Nat.le_of_not_lt ha), List.drop_eq_getElem_cons hb]
    rfl
  | case6 i h ha hb =>
    rw [List.drop_eq_nil_of_le (Nat.le_of_not_lt ha), List.drop_eq_nil_of_le (Nat.le_of_not_lt hb)]
    rfl

/-- The invariant checked by Makoto at every loop entry. Equal bytes before
the index leave the specified order unchanged. -/
theorem loop_invariant (a b : Bytes) (i : Nat) (ha : i ≤ a.length) (hb : i ≤ b.length)
    (same : ∀ j (h : j < i), a[j] = b[j]) :
    order a b 0 a.length = order a b i a.length := by
  induction i with
  | zero => rfl
  | succ i ih =>
    rw [ih (by omega) (by omega) (fun j h => same j (by omega)), order, if_neg (by omega),
      dif_neg (by omega)]
    simp [same i (by omega)]

theorem loop_exact (a b : Bytes) (i : Nat) (ha : i ≤ a.length) (hb : i ≤ b.length) :
    ((idFrom a b i).toNat : Int) = order a b i a.length := by
  fun_induction idFrom a b i with
  | case1 i h lt =>
    rw [order, if_neg (by omega), dif_neg (by omega)]
    simp [lt]
  | case2 i h lt gt =>
    rw [order, if_neg (by omega), dif_neg (by omega)]
    simp [lt, gt]
  | case3 i h lt gt ih =>
    rw [order, if_neg (by omega), dif_neg (by omega)]
    simp only [Int.toNat_natCast, lt, gt, ↓reduceIte]
    exact ih h.1 h.2
  | case4 i h l =>
    rw [order, if_neg (by omega), dif_pos (by omega), shorter, if_neg (by omega), if_neg (by omega)]
    rfl
  | case5 i h l r =>
    rw [order, if_pos (by omega), shorter, if_pos (by omega)]
    rfl
  | case6 i h l r =>
    rw [order, if_pos (by omega), shorter, if_neg (by omega), if_pos (by omega)]
    rfl

/-- The published ID contract holds for all byte strings, including a
proper prefix. The recursive specification is lexicographic byte order. -/
theorem id_spec (a b : Bytes) :
    ((idTag a b).toNat : Int) = order a b 0 a.length ∧
    order a b 0 a.length = (GroupRefill.Source.tag (compare a b)).toNat := by
  have h := loop_exact a b 0 (Nat.zero_le _) (Nat.zero_le _)
  rw [id_loop, List.drop_zero, List.drop_zero] at h
  exact ⟨h, by rw [← id_tag]; exact h.symm⟩

theorem compare_lt (a b : Bytes) : compare a b = .lt ↔ a < b := by
  induction a generalizing b with
  | nil => cases b <;> simp [List.compare_nil_cons]
  | cons x xs ih =>
    cases b with
    | nil => simp [List.compare_cons_nil]
    | cons y ys =>
      rw [List.compare_cons_cons, List.cons_lt_cons_iff]
      change (compare x.val y.val).then _ = _ ↔ _
      rcases Nat.lt_trichotomy x.val y.val with lt | eq | gt
      · simp [Nat.compare_eq_lt.mpr lt, show x < y from lt]
      · simp [Fin.ext eq, ih]
      · simp [Nat.compare_eq_gt.mpr gt, show ¬ x < y from Nat.not_lt.mpr (Nat.le_of_lt gt),
          show x ≠ y from fun h => by simp [h] at gt]

theorem compare_eq (a b : Bytes) : compare a b = .eq ↔ a = b := by
  induction a generalizing b with
  | nil => cases b <;> simp [List.compare_nil_cons]
  | cons x xs ih =>
    cases b with
    | nil => simp [List.compare_cons_nil]
    | cons y ys =>
      rw [List.compare_cons_cons, Ordering.then_eq_eq, ih, List.cons.injEq]
      change compare x.val y.val = _ ∧ _ ↔ _
      rw [Nat.compare_eq_eq, Fin.ext_iff]

/-- Tags 0, 1 and 2 decide every pair of IDs. -/
theorem id_cases (a b : Bytes) :
    (idTag a b = 0 ↔ a < b) ∧ (idTag a b = 1 ↔ a = b) ∧ (idTag a b = 2 ↔ b < a) := by
  rw [← compare_lt, ← compare_eq, ← compare_lt b a, id_tag, Std.OrientedOrd.eq_swap (a := b)]
  cases compare a b <;> decide

/-- Every postcondition published for `rank::id`. -/
theorem id_contract (a b : Bytes) :
    ((idTag a b).toNat : Int) = order a b 0 a.length ∧ idTag a b ≤ 2 ∧
    (idTag a b = 1 → a.length = b.length ∧ ∀ j : Nat, j < a.length → a[j]? = b[j]?) ∧
    (a.length = 0 ∧ b.length > 0 → idTag a b = 0) ∧
    (a.length > 0 ∧ b.length = 0 → idTag a b = 2) ∧
    (a.length = 0 ∧ b.length = 0 → idTag a b = 1) := by
  refine ⟨(id_spec a b).1, ?_, ?_, ?_, ?_, ?_⟩
  · rw [id_tag]; cases compare a b <;> decide
  · intro tie
    rw [(id_cases a b).2.1.mp tie]
    exact ⟨rfl, fun _ _ => rfl⟩
  all_goals cases a <;> cases b <;> simp [idTag]

/-- The inline ID comparison and native strict-order test accept exactly
the Makoto tag for a strictly increasing pair, including prefix ties. -/
theorem id_order (a b : Bytes) :
    GroupRefill.Source.nativeResume (compare a b) =
    (GroupRefill.Source.resume (idTag a b).toNat == 1) := by
  rw [id_tag]
  cases compare a b <;> rfl

theorem policy_eq : makoto = rust := by
  unfold makoto rust
  congr 1
  · funext n k
    rw [GroupRange.exact_makoto.admit]
    rfl
  · funext k
    cases k <;> rfl
  · funext x y
    rw [Bool.eq_iff_iff, GroupRefill.resume_iff, Nat.compare_eq_lt, decide_eq_true_iff]
  · funext a v
    cases a <;> cases v <;> rfl

theorem choose_eq (mask : UInt8) : choose mask = rust := by
  simp [choose, policy_eq]

theorem leaf_eq (mask : UInt8) (s : Stream) (cap : Nat) :
    leaf (choose mask) s cap = leaf rust s cap := by rw [choose_eq]

theorem kept_iff (r : Option Ids) (x : Nat) : kept r x ↔ allowed x r := by
  cases r <;> simp [kept, allowed]

theorem ascending (held : Ids) (x : Nat) :
    invalid makoto false held x = false ↔ ∀ y ∈ held, y < x := by
  cases h : held.max? with
  | none =>
    rw [List.max?_eq_none_iff.mp h]
    simp [invalid]
  | some z =>
    obtain ⟨hz, ub⟩ := List.max?_eq_some_iff.mp h
    simp only [invalid, h, policy_eq, rust, Bool.false_eq_true, ↓reduceIte,
      Option.any_some, Bool.not_eq_false', decide_eq_true_iff]
    exact ⟨fun lt y hy => Nat.lt_of_le_of_lt (ub _ hy) lt, fun all => all _ hz⟩

theorem value_order (held : Ids) (x : Nat) :
    invalid makoto true held x = false ↔ x ∉ held := by simp [invalid]

variable (s : Stream) (v : Bool) (r : Option Ids) (cap base i x : Nat)
    (p : Batch) (xs : Ids)

theorem cancelled (stop : s.poll i = false) :
    walk makoto s v r cap base i p (x :: xs) = .error .cancelled := by simp [walk, stop]

theorem filtered (poll : s.poll i) (skip : kept r x = false) :
    walk makoto s v r cap base i p (x :: xs) = walk makoto s v r cap base (i + 1) p xs := by
  simp [walk, poll, skip]

theorem at_capacity (poll : s.poll i) (keep : kept r x) (full : cap ≤ p.ids.length) :
    walk makoto s v r cap base i p (x :: xs) = .error .budget := by
  simp [walk, poll, keep, policy_eq, rust, Nat.not_lt.mpr full]

theorem reservation_error (poll : s.poll i) (keep : kept r x) (room : p.ids.length < cap)
    (e : Failure) (err : s.reserve i x (base + p.bytes) = .error e) :
    walk makoto s v r cap base i p (x :: xs) = .error e := by
  simp [walk, poll, keep, policy_eq, rust, room, err]

theorem unordered (poll : s.poll i) (keep : kept r x) (room : p.ids.length < cap)
    (n : Nat) (ok : s.reserve i x (base + p.bytes) = .ok n) (bad : invalid makoto v p.ids x) :
    walk makoto s v r cap base i p (x :: xs) = .error .unordered := by
  rw [walk, if_pos poll, if_pos keep, if_pos (show makoto.fits p.ids.length cap from
    (GroupStored.fits_iff _ _).mpr room), ok]
  simp [bad]

theorem inline_eq (k a b : UInt8) (size limit : UInt64) :
    inlineMode k = (byValue k == 1) ∧ inlineIncomplete a b = incomplete a b ∧
    GroupRange.Source.inlineAdmit size limit = makoto.fits size.toNat limit.toNat := by
  refine ⟨?_, ?_, (GroupRange.inline_eq size limit).1⟩
  · by_cases h : k ≥ 2 <;> simp [inlineMode, byValue, h]
  · by_cases h : a = 0 <;> simp [inlineIncomplete, incomplete, h]

def Ordered (v : Bool) (p : Batch) := v = false → p.ids.Pairwise (· > ·)

/-- An accepted traversal keeps precisely the restricted input. The accumulator
stores IDs in reverse callback order and has no duplicates in either mode. -/
theorem walk_success (out : Batch) (valid : Valid cap p) (sorted : Ordered v p)
    (ok : walk makoto s v r cap base i p xs = .ok out) :
    Valid cap out ∧ Ordered v out ∧ out.ids = (xs.filter (kept r)).reverse ++ p.ids := by
  induction xs generalizing p i with
  | nil =>
    simp only [walk, Except.ok.injEq] at ok
    subst out
    simp [valid, sorted]
  | cons x xs ih =>
    cases poll : s.poll i with
    | false => rw [cancelled _ _ _ _ _ _ _ _ _ poll] at ok; contradiction
    | true =>
      cases keep : kept r x with
      | false =>
        rw [filtered _ _ _ _ _ _ _ _ _ poll keep] at ok
        simpa [keep] using ih _ _ valid sorted ok
      | true =>
        by_cases room : p.ids.length < cap
        · have fits : makoto.fits p.ids.length cap := (GroupStored.fits_iff _ _).mpr room
          rw [walk, if_pos poll, if_pos keep, if_pos fits] at ok
          cases er : s.reserve i x (base + p.bytes) with
          | error => rw [er] at ok; contradiction
          | ok n =>
            rw [er] at ok
            cases bad : invalid makoto v p.ids x with
            | true => simp [bad] at ok
            | false =>
              have fresh : x ∉ p.ids := by
                cases v
                · exact fun mem => Nat.lt_irrefl x ((ascending _ _).mp bad x mem)
                · exact (value_order _ _).mp bad
              have v' : Valid cap ⟨x :: p.ids, p.bytes + n⟩ :=
                ⟨List.nodup_cons.mpr ⟨fresh, valid.1⟩, room⟩
              have order : Ordered v ⟨x :: p.ids, p.bytes + n⟩ := by
                intro single
                subst v
                exact List.pairwise_cons.mpr ⟨(ascending _ _).mp bad, sorted rfl⟩
              simp only [bad, Bool.false_eq_true, ↓reduceIte] at ok
              simpa [keep] using ih _ _ v' order ok
        · rw [at_capacity _ _ _ _ _ _ _ _ _ poll keep (Nat.le_of_not_lt room)] at ok
          contradiction

theorem callback_error (e : Failure)
    (failed : walk makoto s (makoto.mode s.kind) r cap base 0 ⟨[], 0⟩ s.rows = .error e) :
    leaf makoto s cap r base = .error e := by simp [leaf, failed]

theorem source_error (e : Failure)
    (done : walk makoto s (makoto.mode s.kind) r cap base 0 ⟨[], 0⟩ s.rows = .ok p)
    (failed : s.finish = .error e) :
    leaf makoto s cap r base = .error e := by simp [leaf, done, failed, finish]

theorem partial_visit (done : walk makoto s (makoto.mode s.kind) r cap base 0 ⟨[], 0⟩ s.rows = .ok p)
    (seen : s.rows ≠ []) (miss : s.finish = .ok false) :
    leaf makoto s cap r base = .error .incomplete := by
  unfold leaf
  rw [done, miss]
  simp [finish, seen, policy_eq, rust]

theorem fallback_iff :
    leaf makoto s cap r base = .ok none ↔ s.rows = [] ∧ s.finish = .ok false := by
  unfold leaf
  cases rows : s.rows with
  | nil =>
    cases s.finish with
    | error => simp [walk, finish]
    | ok b => cases b <;> simp [walk, finish, policy_eq, rust]
  | cons x xs =>
    cases e : walk makoto s (makoto.mode s.kind) r cap base 0 ⟨[], 0⟩ (x :: xs) with
    | error => simp
    | ok p =>
      cases s.finish with
      | error => simp [finish]
      | ok b => cases b <;> simp [finish, policy_eq, rust]

/-- A successful leaf satisfies the child assumptions of both stored
intersection and union when the supplied rows implement the predicate. -/
theorem leaf_success (out : Batch) (ok : leaf makoto s cap r base = .ok (some out)) :
    s.finish = .ok true ∧ Valid cap out ∧ Ordered (makoto.mode s.kind) out ∧
    ∀ y, y ∈ out.ids ↔ allowed y r ∧ y ∈ s.rows := by
  unfold leaf at ok
  cases e : walk makoto s (makoto.mode s.kind) r cap base 0 ⟨[], 0⟩ s.rows with
  | error => rw [e] at ok; contradiction
  | ok held =>
    obtain ⟨valid, sorted, ids⟩ := walk_success _ _ _ _ _ _ _ _ _ (by simp [Valid])
        (by simp [Ordered]) e
    rw [e] at ok
    cases result : s.finish with
    | error => rw [result] at ok; contradiction
    | ok b =>
      rw [result] at ok
      cases b with
      | false =>
        simp only [finish, Bool.false_eq_true, ↓reduceIte] at ok
        split at ok <;> simp at ok
      | true =>
        simp [finish, policy_eq, rust] at ok
        subst out
        exact ⟨rfl, valid, sorted, fun y => by simp [ids, kept_iff, and_comm]⟩

end Kasumi.GroupLeaf
