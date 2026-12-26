import Kasumi.GroupBooleanSource

namespace Kasumi.GroupBoolean
open Source
open GroupCandidate.Source (Ids add)
open GroupCandidate (passed)
open scoped Classical

theorem inline_eq (n k : UInt64) :
    GroupCandidate.Source.inlineReplace n k = makoto.swap n.toNat k.toNat ∧
    GroupProbe.Source.inlineNonempty n = makoto.walk n.toNat ∧
    GroupRange.Source.inlineOver n k = makoto.reject n.toNat k.toNat ∧
    (inlineMinus n k).toNat = makoto.subtract n.toNat k.toNat ∧
    (inlineHalf n k == 1) = makoto.remove n.toNat k.toNat ∧
    inlineEmpty n = makoto.stop n.toNat := by
  refine ⟨(GroupCandidate.inline_eq n k n).2.1, (GroupProbe.inline_eq n k).1,
    (GroupRange.inline_eq n k).2, ?_, ?_, ?_⟩
  · simp only [makoto, inlineMinus, minus, UInt64.lt_iff_toNat_lt]
    split
    · rfl
    · exact UInt64.toNat_sub_of_le _ _ (UInt64.le_iff_toNat_le.mpr (by omega))
  · rw [Bool.eq_iff_iff]
    simp [inlineHalf, makoto, half, UInt64.le_iff_toNat_le, UInt64.toNat_div]
  · rw [Bool.eq_iff_iff]
    simp [inlineEmpty, makoto, empty, ← UInt64.toNat_inj]

theorem makoto_eq : makoto = rust := by
  unfold makoto rust
  congr 1
  · exact funext fun n => funext (GroupCandidate.exact_makoto.swap n)
  · rw [GroupProbe.decisions_eq]; rfl
  · exact funext fun n => funext (GroupRange.exact_makoto.over n)
  · funext u e
    unfold minus
    split <;> omega
  · funext e u
    rw [Bool.eq_iff_iff]
    simp [half]
  · funext n
    rw [Bool.eq_iff_iff]
    simp [empty]

theorem choose_eq (s w r m h t : Bool) : choose s w r m h t = rust := by
  simp [choose, makoto_eq]

/-- Given the same child results, sharing observations and poll answers,
all six switches preserve the result including the first failure. -/
theorem candidates_eq (s w r m h t alive : Bool) (cap : Nat) (ids : Ids) (plan : Plan) :
    candidates (choose s w r m h t) alive cap ids plan = candidates rust alive cap ids plan := by
  rw [choose_eq]

theorem cancelled_entry (d : Policy) (cap : Nat) (ids : Ids) (plan : Plan) :
    candidates d false cap ids plan = .error .cancelled := rfl

private theorem passed_cons (poll : Poll) (i n : Nat) :
    passed poll i (n + 1) ↔ poll i ∧ passed poll (i + 1) n := by
  constructor
  · intro h
    exact ⟨h i (by omega) (by omega), fun j lo hi => h j (by omega) (by omega)⟩
  · rintro ⟨h, tail⟩ j lo hi
    by_cases first : j = i
    · exact first ▸ h
    · exact tail j (by omega) (by omega)

private theorem visit_eq (step : Ids → Nat → Ids) (poll : Poll) (i : Nat) (ids input : Ids) :
    visit step poll i ids input =
      if passed poll i input.length then .ok (input.foldl step ids)
      else .error .cancelled := by
  induction input generalizing ids i with
  | nil =>
    have h : passed poll i 0 := fun j lo hi => by omega
    simp [visit, h]
  | cons x xs ih =>
    cases h : poll i <;> simp [visit, ih, passed_cons, h]

theorem ties (a b : Ids) (same : a.length = b.length) : bases makoto a b = (a, b) := by
  simp [makoto_eq, bases, rust, same]

def gathered (a b : Ids) : Ids :=
  b.foldl (fun acc x => add x acc) a

private theorem gathered_eq (a b : Ids) :
    gathered a b = GroupCandidate.gather a (b.map some) := by
  induction b generalizing a <;> simp_all [gathered, GroupCandidate.gather]

def merged (a b : Ids) (shared : Bool) : Ids :=
  let (base, rest) := bases rust a b
  if shared then base else gathered base rest

/-- An unshared union polls while inserting, then checks the size once.
Thus cancellation wins even if the final union would exceed the cap. -/
theorem combine_eq (cap : Nat) (poll : Poll) (shared : Bool) (a b : Ids) :
    combine makoto cap poll shared a b =
      if passed poll 0 (if shared then 0 else min a.length b.length) then
        if (merged a b shared).length > cap then .error .budget else .ok (merged a b shared)
      else .error .cancelled := by
  have size : (bases rust a b).2.length = min a.length b.length := by
    simp [bases, rust]
    split <;> simp <;> omega
  have vac : passed poll 0 0 := fun j lo hi => by omega
  rw [makoto_eq]
  unfold combine merged
  cases h : bases rust a b with
  | mk base rest =>
    simp only [h] at size
    rw [← size]
    cases shared with
    | true => simp [visit_eq, vac, rust]
    | false =>
      cases rest with
      | nil => simp [visit_eq, vac, gathered, rust]
      | cons x xs =>
        by_cases ok : passed poll 0 (xs.length + 1) <;> simp [visit_eq, gathered, rust, ok]

theorem shared_root (cap : Nat) (poll : Poll) (a b : Ids) (same : a.length = b.length) :
    combine makoto cap poll true a b =
      if a.length > cap then .error .budget else .ok a := by
  have vac : passed poll 0 0 := fun j lo hi => by omega
  simp [combine_eq, merged, bases, rust, same, vac]

theorem merged_mem (a b : Ids) (shared : Bool)
    (coherent : shared → ∀ z, z ∈ a ↔ z ∈ b) (x : Nat) :
    x ∈ merged a b shared ↔ x ∈ a ∨ x ∈ b := by
  unfold merged
  cases shared with
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte, gathered_eq, GroupCandidate.gather_mem, bases]
    split <;> simp [or_comm]
  | true =>
    simp only [bases, ↓reduceIte]
    split <;> simp [coherent rfl x]

theorem merged_nodup (a b : Ids) (shared : Bool) (na : a.Nodup) (nb : b.Nodup) :
    (merged a b shared).Nodup := by
  unfold merged bases
  by_cases h : rust.swap a.length b.length <;> cases shared <;>
    simp [gathered_eq, GroupCandidate.gather_nodup, h, na, nb]

/-- The successful fold charges only the distinct ID count. Every root
alias supplied by the host must denote equal sets. -/
theorem disjoin_success (cap : Nat) (bs : List Branch) (a out : Ids)
    (na : a.Nodup) (fits : a.length ≤ cap)
    (valid : ∀ b ∈ bs, ∀ ids, b.child = .ok ids →
      ids.Nodup ∧ ∀ acc, b.shared acc → ∀ x, x ∈ acc ↔ x ∈ ids)
    (ok : disjoin makoto cap a bs = .ok out) :
    out.Nodup ∧ out.length ≤ cap ∧
      ∀ x, x ∈ out ↔ x ∈ a ∨ ∃ b ∈ bs, ∃ ids, b.child = .ok ids ∧ x ∈ ids := by
  induction bs generalizing a with
  | nil =>
    simp only [disjoin, Except.ok.injEq] at ok
    subst out
    simp [na, fits]
  | cons b bs ih =>
    rw [disjoin] at ok
    cases e : b.child with
    | error => rw [e] at ok; contradiction
    | ok ids =>
      obtain ⟨nb, aliases⟩ := valid b (by simp) ids e
      simp only [e, combine_eq] at ok
      by_cases alive : passed b.poll 0 (if b.shared a then 0 else min a.length ids.length)
      · rw [if_pos alive] at ok
        by_cases large : (merged a ids (b.shared a)).length > cap
        · rw [if_pos large] at ok; contradiction
        rw [if_neg large] at ok
        have ⟨n, k, mem⟩ := ih _ (merged_nodup _ _ _ na nb) (Nat.le_of_not_lt large)
          (fun c h => valid c (List.mem_cons_of_mem _ h)) ok
        refine ⟨n, k, fun x => ?_⟩
        rw [mem, merged_mem _ _ _ (aliases a)]
        simp [or_assoc, e]
      · rw [if_neg alive] at ok; contradiction

theorem narrow_empty (ids : Ids) (c : Ids → Result) (rest : List (Ids → Result))
    (h : c ids = .ok []) : narrow makoto ids (c :: rest) = .ok [] := by
  simp [narrow, h, makoto_eq, rust]

theorem narrow_failure (ids : Ids) (c : Ids → Result) (rest : List (Ids → Result))
    (e : Failure) (h : c ids = .error e) : narrow makoto ids (c :: rest) = .error e := by
  simp [narrow, h]

/-- A successful conjunct restricts the previous result by its predicate.
An empty restriction makes the remaining predicates immaterial. -/
theorem narrow_mem (ids out : Ids) (cs : List (Ids → Result)) (test : (Ids → Result) → Nat → Prop)
    (agree : ∀ c ∈ cs, ∀ before after, c before = .ok after →
      ∀ x, x ∈ after ↔ x ∈ before ∧ test c x)
    (ok : narrow makoto ids cs = .ok out) (x : Nat) :
    x ∈ out ↔ x ∈ ids ∧ ∀ c ∈ cs, test c x := by
  induction cs generalizing ids with
  | nil =>
    simp only [narrow, Except.ok.injEq] at ok
    simp [ok]
  | cons c cs ih =>
    cases e : c ids with
    | error code => rw [narrow_failure _ _ _ _ e] at ok; contradiction
    | ok next =>
      have hit := agree c (by simp) _ _ e x
      cases next with
      | nil =>
        rw [narrow_empty _ _ _ e] at ok
        injection ok
        subst out
        simp at hit ⊢
        grind
      | cons y ys =>
        have stop : makoto.stop (y :: ys).length = false := by simp [makoto_eq, rust]
        simp only [narrow, e, stop, Bool.false_eq_true, ↓reduceIte] at ok
        rw [ih _ (fun d h => agree d (List.mem_cons_of_mem _ h)) ok, hit]
        simp [and_assoc]

def difference (domain excluded : Ids) : Ids :=
  domain.filter (fun x => decide (x ∉ excluded))

theorem difference_mem (domain excluded : Ids) (x : Nat) :
    x ∈ difference domain excluded ↔ x ∈ domain ∧ x ∉ excluded := by
  simp [difference]

private theorem remove_eq (domain excluded : Ids) (distinct : domain.Nodup) :
    excluded.foldl List.erase domain = difference domain excluded := by
  induction excluded generalizing domain with
  | nil => simp [difference]; exact (List.filter_eq_self.mpr (by simp)).symm
  | cons x xs ih =>
    rw [List.foldl_cons, ih _ (distinct.erase x), distinct.erase_eq_filter]
    unfold difference
    rw [List.filter_filter]
    congr 1
    funext y
    rw [Bool.eq_iff_iff]
    simp [and_comm]

private theorem retain_eq (domain excluded acc : Ids) :
    domain.foldl (retain excluded) acc = acc ++ difference domain excluded := by
  induction domain generalizing acc with
  | nil => simp [difference]
  | cons x xs ih =>
    rw [List.foldl_cons, ih]
    by_cases h : x ∈ excluded <;> simp [retain, h, difference]

theorem difference_size (domain excluded : Ids) (distinct : domain.Nodup)
    (unique : excluded.Nodup) (within : excluded ⊆ domain) :
    (difference domain excluded).length = domain.length - excluded.length := by
  rw [← remove_eq _ _ distinct]
  induction excluded generalizing domain with
  | nil => simp
  | cons x xs ih =>
    obtain ⟨hx, nx⟩ := List.nodup_cons.mp unique
    have sub : xs ⊆ domain.erase x := by
      intro y hy
      exact distinct.mem_erase_iff.mpr
        ⟨by rintro rfl; contradiction, within (List.mem_cons_of_mem _ hy)⟩
    rw [List.foldl_cons, ih _ (distinct.erase x) nx sub,
      List.length_erase_of_mem (within (by simp : x ∈ x :: xs)), List.length_cons]
    omega

theorem complement_eq (domain excluded : Ids) (distinct : domain.Nodup) (poll : Poll) :
    complement makoto poll domain excluded =
      if passed poll 0
          (if 2 * excluded.length ≤ domain.length then excluded.length else domain.length)
      then .ok (difference domain excluded) else .error .cancelled := by
  have h : makoto.remove excluded.length domain.length = true ↔
      2 * excluded.length ≤ domain.length := by simp [makoto_eq, rust]; omega
  unfold complement
  simp only [h]
  split <;> simp [visit_eq, retain_eq, remove_eq _ _ distinct]

theorem not_all (cap : Nat) (poll : Poll) (domain : Ids) :
    negate makoto cap poll domain none = .ok [] := rfl

theorem child_failure (cap : Nat) (poll : Poll) (domain : Ids) (e : Failure) :
    negate makoto cap poll domain (some (.error e)) = .error e := rfl

/-- The exact complement charge happens before the first poll. At half
the collection size the walk polls only the excluded IDs. -/
theorem negate_eq (cap : Nat) (poll : Poll) (domain excluded : Ids)
    (distinct : domain.Nodup) (unique : excluded.Nodup) (within : excluded ⊆ domain) :
    negate makoto cap poll domain (some (.ok excluded)) =
      if (difference domain excluded).length > cap then .error .budget
      else if passed poll 0
          (if 2 * excluded.length ≤ domain.length then excluded.length else domain.length)
      then .ok (difference domain excluded) else .error .cancelled := by
  rw [negate, complement_eq _ _ distinct, difference_size _ _ distinct unique within, makoto_eq]
  simp [rust]

end Kasumi.GroupBoolean
