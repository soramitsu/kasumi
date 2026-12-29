import Kasumi.GroupCandidateSource

namespace Kasumi.GroupCandidate
open Source
open GroupCutoff.Source (maxWord)

theorem inline_eq (n k u : UInt64) :
    inlineEstimate n k u = makoto.bound n.toNat k.toNat u.toNat ∧
    inlineReplace n k = makoto.swap n.toNat k.toNat ∧
    GroupProbe.Source.inlineSmaller k u = makoto.left k.toNat u.toNat ∧
    GroupRange.Source.inlineOver n k = makoto.reject n.toNat k.toNat := by
  refine ⟨?_, ?_, (GroupProbe.inline_eq u k).2, (GroupRange.inline_eq n k).2⟩
  · simp [inlineEstimate, makoto, estimate, GroupRange.Source.rows, (GroupHistogram.inline_eq n k).1]
  · rw [Bool.eq_iff_iff]
    simp [inlineReplace, makoto, replace, UInt64.lt_iff_toNat_lt]

structure Exact (d : Policy) : Prop where
  bound : ∀ n k u, u ≤ maxWord → d.bound n k u = min (n + k) u
  swap : ∀ n k, d.swap n k = decide (n < k)
  left : ∀ k u, d.left k u = decide (k ≤ u)
  reject : ∀ n cap, d.reject n cap = decide (n > cap)

/-- The min with the collection length masks even an overflowing sum. -/
theorem exact_makoto : Exact makoto where
  bound n k u h := by
    simp only [makoto, estimate, GroupRange.Source.rows, GroupHistogram.Source.merge,
      GroupCutoff.Source.plus]
    split <;> split <;> omega
  swap n k := by rw [Bool.eq_iff_iff]; simp [makoto, replace]
  left k u := by simp [makoto, GroupProbe.decisions_eq, GroupProbe.Source.rust]
  reject := GroupRange.exact_makoto.over

theorem exact_rust : Exact rust where
  bound n k u h := by simp only [rust]; omega
  swap _ _ := rfl
  left _ _ := rfl
  reject _ _ := rfl

theorem exact_choose (a b c e : Bool) : Exact (choose a b c e) where
  bound := by cases a; exact exact_makoto.bound; exact exact_rust.bound
  swap := by cases b; exact exact_makoto.swap; exact exact_rust.swap
  left := by cases c; exact exact_makoto.left; exact exact_rust.left
  reject := by cases e; exact exact_makoto.reject; exact exact_rust.reject

variable {d : Policy} (exactD : Exact d)
include exactD

theorem reject_eq : d.reject = rust.reject := by
  funext n cap
  exact exactD.reject n cap

theorem finish_iff (cap : Nat) (ids out : Ids) :
    finish d cap ids = .ok out ↔ out = ids ∧ ids.length ≤ cap := by
  simp only [finish, exactD.reject, decide_eq_true_eq]
  by_cases h : ids.length > cap
  · rw [if_pos h]
    simp [Nat.not_le_of_lt h]
  · rw [if_neg h]
    simp [Nat.le_of_not_lt h, eq_comm]

theorem singleton_eq (cap : Nat) (whole : Bool) (domain ids : Ids) (id : Nat) :
    one d cap whole domain ids id = one rust cap whole domain ids id := by
  simp only [one, finish, reject_eq exactD]

theorem sources_eq (ids posting : Ids) :
    sources d ids posting =
      if ids.length < posting.length then (posting, ids) else (ids, posting) := by
  simp [sources, exactD.swap]

theorem sides_eq (posting domain : Ids) :
    sides d posting domain =
      if posting.length ≤ domain.length then (posting, domain) else (domain, posting) := by
  simp [sides, exactD.left]

/-- Both ties preserve Rust's choice of the existing base and the posting as
the left cursor. The latter supplies the owner in both intersection paths. -/
theorem ties (a b : Ids) (equal : a.length = b.length) :
    sources d a b = (a, b) ∧ sides d a b = (a, b) := by
  simp [sources_eq exactD, sides_eq exactD, equal]

theorem walk_eq (cap : Option Nat) (poll : Nat → Bool) (i : Nat) (ids : Ids) (es : Events) :
    walk d cap poll i ids es = walk rust cap poll i ids es := by
  induction es generalizing i ids with
  | nil => rfl
  | cons e es ih => cases e <;> simp [walk, reject_eq exactD, ih]

theorem union_eq (cap u : Nat) (fits : u ≤ maxWord) (poll : Nat → Bool) (ids posting : Ids) :
    union d cap u poll ids posting = union rust cap u poll ids posting := by
  simp only [union, exactD.bound _ _ _ fits, exact_rust.bound _ _ _ fits, reject_eq exactD,
    sources_eq exactD, sources_eq exact_rust, walk_eq exactD, finish]

theorem subset_eq (cap : Nat) (poll : Nat → Bool) (cost : Nat → Nat → Bool) (space : Space)
    (ids posting domain : Ids) :
    subset d cap poll cost space ids posting domain =
      subset rust cap poll cost space ids posting domain := by
  simp only [subset, intersect, sides_eq exactD, sides_eq exact_rust, walk_eq exactD]

theorem absent_eq (cap : Nat) (poll : Nat → Bool) (domain present : Ids) :
    absent d cap poll domain present = absent rust cap poll domain present := by
  exact walk_eq exactD ..

omit exactD

private theorem add_mem (ids : Ids) (x y : Nat) :
    y ∈ add x ids ↔ y ∈ ids ∨ y = x := by
  unfold add
  split <;> simp_all [or_comm] <;> grind

theorem singleton_success (cap : Nat) (whole : Bool) (domain ids out : Ids) (id : Nat)
    (h : one d cap whole domain ids id = .ok out) (y : Nat) :
    y ∈ out ↔ y ∈ ids ∨ y = id ∧ (whole ∨ id ∈ domain) := by
  unfold one finish at h
  split at h <;> split at h <;> try contradiction
  all_goals injection h; subst out; simp_all [add_mem]

def gather (ids : Ids) : Events → Ids
  | [] => ids
  | none :: rest => gather ids rest
  | some x :: rest => gather (add x ids) rest

theorem gather_mem (ids : Ids) (es : Events) (y : Nat) :
    y ∈ gather ids es ↔ y ∈ ids ∨ some y ∈ es := by
  induction es generalizing ids with
  | nil => simp [gather]
  | cons e es ih => cases e <;> simp [gather, ih, add_mem, or_assoc]

theorem gather_size (ids : Ids) (es : Events) :
    ids.length ≤ (gather ids es).length ∧ (gather ids es).length ≤ ids.length + es.length := by
  induction es generalizing ids with
  | nil => simp [gather]
  | cons e es ih =>
    cases e with
    | none => simp [gather, (ih ids).1]; have := ih ids; omega
    | some x =>
      simp only [gather, List.length_cons]
      have bound : ids.length ≤ (add x ids).length ∧ (add x ids).length ≤ ids.length + 1 := by
        unfold add
        split <;> simp
      have := ih (add x ids)
      omega

theorem gather_nodup (ids : Ids) (es : Events) (h : ids.Nodup) :
    (gather ids es).Nodup := by
  induction es generalizing ids with
  | nil => exact h
  | cons e es ih =>
    cases e with
    | none => exact ih _ h
    | some x =>
      exact ih (add x ids) (by unfold add; split <;> simp_all)

def Fits (cap : Option Nat) (n : Nat) : Prop := ∀ k, cap = some k → n ≤ k

def passed (poll : Nat → Bool) (i n : Nat) : Prop :=
  ∀ j, i ≤ j → j < i + n → poll j

private theorem passed_cons (poll : Nat → Bool) (i n : Nat) :
    passed poll i (n + 1) ↔ poll i ∧ passed poll (i + 1) n := by
  constructor
  · intro h
    exact ⟨h i (by omega) (by omega), fun j lo hi => h j (by omega) (by omega)⟩
  · rintro ⟨h, tail⟩ j lo hi
    by_cases first : j = i
    · exact first ▸ h
    · exact tail j (by omega) (by omega)

include exactD

theorem walk_iff (cap : Option Nat) (poll : Nat → Bool) (i : Nat) (ids out : Ids)
    (es : Events) (start : Fits cap ids.length) :
    walk d cap poll i ids es = .ok out ↔
      out = gather ids es ∧ Fits cap out.length ∧ passed poll i es.length := by
  induction es generalizing ids i with
  | nil =>
    have ok : passed poll i 0 := fun j lo hi => by omega
    simp [walk, gather, ok]
    exact ⟨fun e => ⟨e.symm, e ▸ start⟩, fun h => h.1.symm⟩
  | cons e es ih =>
    simp only [walk, List.length_cons, passed_cons]
    by_cases ok : poll i
    · simp only [ok, ↓reduceIte, true_and]
      cases e with
      | none => exact ih _ _ start
      | some x =>
        simp only [gather]
        rw [show d.reject (add x ids).length = fun k => decide ((add x ids).length > k)
            from funext (exactD.reject _)]
        by_cases fits : Fits cap (add x ids).length
        · have pass : cap.any (fun k => decide ((add x ids).length > k)) = false := by
            cases cap with
            | none => rfl
            | some k => simpa using fits k rfl
          rw [pass]
          simpa using ih (i + 1) (add x ids) fits
        · have fail : cap.any (fun k => decide ((add x ids).length > k)) = true := by
            cases cap <;> simp [Fits] at fits ⊢
            exact fits
          rw [fail]
          simp only [↓reduceIte, reduceCtorEq, false_iff]
          rintro ⟨rfl, endFit, _⟩
          exact fits fun k h => Nat.le_trans (gather_size _ _).1 (endFit k h)
    · simp [ok]

/-- Errors do not commute: each poll runs before the potential charge,
and the first oversized set stops even if the next poll would fail. -/
theorem first_hit (cap i x : Nat) (poll : Nat → Bool) (ids : Ids) (es : Events)
    (large : cap < (add x ids).length) :
    walk d (some cap) poll i ids (some x :: es) =
      if poll i then .error .budget else .error .cancelled := by
  simp [walk, exactD.reject, large]

def joined (ids posting : Ids) : Ids :=
  gather (sources rust ids posting).1 ((sources rust ids posting).2.map some)

omit exactD

theorem joined_mem (ids posting : Ids) (x : Nat) :
    x ∈ joined ids posting ↔ x ∈ ids ∨ x ∈ posting := by
  unfold joined
  rw [sources_eq exact_rust]
  split <;> simp [gather_mem, or_comm]

theorem joined_bound (ids posting domain : Ids) (a : ids.Nodup) (b : posting.Nodup)
    (ca : ids ⊆ domain) (cb : posting ⊆ domain) :
    (joined ids posting).length ≤ min (ids.length + posting.length) domain.length := by
  have bounded : joined ids posting ⊆ domain := by
    intro x h
    exact ((joined_mem _ _ _).mp h).elim (@ca x) (@cb x)
  have distinct : (joined ids posting).Nodup := by
    unfold joined
    rw [sources_eq exact_rust]
    split
    · exact gather_nodup _ _ b
    · exact gather_nodup _ _ a
  refine Nat.le_min.mpr ⟨?_, GroupRange.subset_length _ _ distinct bounded⟩
  unfold joined
  rw [sources_eq exact_rust]
  split
  · simpa [Nat.add_comm] using (gather_size posting (ids.map some)).2
  · simpa using (gather_size ids (posting.map some)).2

include exactD

theorem precharge (cap u : Nat) (fits : u ≤ maxWord) (poll : Nat → Bool)
    (ids posting : Ids) (over : cap < min (ids.length + posting.length) u) :
    union d cap u poll ids posting = .error .budget := by
  simp [union, exactD.reject, exactD.bound _ _ _ fits, over]

/-- A union can be rejected even if the final set fits: its first charge
uses the capped sum without deducting duplicates. On admission there are
exactly as many polls as entries in the smaller set. -/
theorem union_iff (cap : Nat) (domain : Ids) (fits : domain.length ≤ maxWord) (poll : Nat → Bool)
    (ids posting out : Ids) (a : ids.Nodup) (b : posting.Nodup)
    (ca : ids ⊆ domain) (cb : posting ⊆ domain) :
    union d cap domain.length poll ids posting = .ok out ↔
      min (ids.length + posting.length) domain.length ≤ cap ∧
      passed poll 0 (min ids.length posting.length) ∧ out = joined ids posting := by
  have joined_size := joined_bound ids posting domain a b ca cb
  by_cases over : cap < min (ids.length + posting.length) domain.length
  · rw [precharge exactD _ _ fits _ _ _ over]
    simp [Nat.not_le_of_lt over]
  have safe := Nat.le_of_not_lt over
  have within := Nat.le_trans joined_size safe
  have restSize : (sources rust ids posting).2.length = min ids.length posting.length := by
    rw [sources_eq exact_rust]
    split <;> simp <;> omega
  rw [union, exactD.reject, exactD.bound _ _ _ fits, sources_eq exactD, ← sources_eq exact_rust]
  simp only [decide_eq_true_eq, gt_iff_lt, over, ↓reduceIte, safe, true_and]
  cases eq : sources rust ids posting with
  | mk base rest =>
    simp only [eq, joined] at within restSize ⊢
    have hit (xs : Ids) := walk_iff exactD none poll 0 base xs (rest.map some) (by simp [Fits])
    cases h : walk d none poll 0 base (rest.map some) with
    | error e =>
      simp only [h, reduceCtorEq, Fits, List.length_map, restSize] at hit
      simp at hit
      simp [hit]
    | ok xs =>
      obtain ⟨rfl, _, alive⟩ := (hit xs).mp h
      simp only [List.length_map, restSize] at alive
      simp [finish_iff exactD, within, alive]

omit exactD

theorem probes_mem (left right : Ids) (z : Nat) :
    some z ∈ probes left right ↔ z ∈ left ∧ z ∈ right := by
  simp only [probes, List.mem_map]
  constructor
  · rintro ⟨x, hx, h⟩
    split at h <;> try contradiction
    injection h; subst z
    exact ⟨hx, by assumption⟩
  · rintro ⟨hl, hr⟩
    exact ⟨z, hl, if_pos hr⟩

/-- The host's two-cursor comparison emits exactly the same hits as
individual membership probes on the left. Misses still consume polls. -/
theorem merge_mem (left right : Ids) (z : Nat)
    (a : left.Pairwise (· < ·)) (b : right.Pairwise (· < ·)) :
    some z ∈ merge left right ↔ z ∈ left ∧ z ∈ right := by
  induction left generalizing right with
  | nil => simp [merge]
  | cons x xs ih =>
    have ⟨lo, tail⟩ := List.pairwise_cons.mp a
    induction right with
    | nil => simp [merge]
    | cons y ys step =>
      have ⟨hi, rest⟩ := List.pairwise_cons.mp b
      rw [merge]
      by_cases h : x < y
      · rw [if_pos h]
        have no : x ∉ ys := fun hx => Nat.lt_asymm h (hi _ hx)
        simp only [List.mem_cons, reduceCtorEq, false_or, ih _ tail b]
        grind
      · rw [if_neg h]
        by_cases k : y < x
        · rw [if_pos k]
          have no : y ∉ xs := fun hy => Nat.lt_asymm k (lo _ hy)
          simp only [List.mem_cons, reduceCtorEq, false_or, step rest]
          grind
        · rw [if_neg k]
          have same : x = y := by omega
          subst y
          simp only [List.mem_cons, Option.some.injEq, ih _ tail rest]
          grind

theorem workspace_fallback (cap : Nat) (poll : Nat → Bool) (ids left right : Ids) :
    intersect d cap poll true .exhausted ids left right =
      if poll 0 then walk d (some cap) poll 1 ids (probes left right)
      else .error .cancelled := rfl

theorem workspace_failure (cap code : Nat) (poll : Nat → Bool) (ids left right : Ids) :
    intersect d cap poll true (.failed code) ids left right = .error (.workspace code) := rfl

include exactD

private theorem retained (cap : Nat) (poll : Nat → Bool) (i : Nat)
    (ids out : Ids) (es : Events) (fits : ids.length ≤ cap)
    (ok : walk d (some cap) poll i ids es = .ok out) :
    out.length ≤ cap ∧ ∀ z, z ∈ out ↔ z ∈ ids ∨ some z ∈ es := by
  obtain ⟨rfl, h, _⟩ := (walk_iff exactD _ _ _ _ _ _ (by simpa [Fits] using fits)).mp ok
  exact ⟨h _ rfl, gather_mem _ _⟩

theorem intersect_success (cap : Nat) (poll : Nat → Bool) (wantMerge : Bool)
    (space : Space) (ids left right out : Ids) (fits : ids.length ≤ cap)
    (a : left.Pairwise (· < ·)) (b : right.Pairwise (· < ·))
    (ok : intersect d cap poll wantMerge space ids left right = .ok out) :
    out.length ≤ cap ∧ ∀ z, z ∈ out ↔ z ∈ ids ∨ z ∈ left ∧ z ∈ right := by
  have probe (i : Nat) (ok : walk d (some cap) poll i ids (probes left right) = .ok out) := by
    simpa only [probes_mem] using retained exactD cap poll i ids out _ fits ok
  cases wantMerge with
  | false => exact probe 0 ok
  | true =>
    cases space with
    | failed => contradiction
    | admitted =>
      simpa only [fun z => merge_mem left right z a b] using
        retained exactD cap poll 0 ids out (merge left right) fits ok
    | exhausted =>
      rw [workspace_fallback] at ok
      split at ok
      · exact probe 1 ok
      · contradiction

theorem subset_membership (cap : Nat) (poll : Nat → Bool) (cost : Nat → Nat → Bool)
    (space : Space) (ids posting domain out : Ids) (fits : ids.length ≤ cap)
    (a : posting.Pairwise (· < ·)) (b : domain.Pairwise (· < ·))
    (ok : subset d cap poll cost space ids posting domain = .ok out) :
    out.length ≤ cap ∧ ∀ z, z ∈ out ↔ z ∈ ids ∨ z ∈ posting ∧ z ∈ domain := by
  unfold subset at ok
  rw [sides_eq exactD] at ok
  by_cases h : posting.length ≤ domain.length
  · rw [if_pos h] at ok
    exact intersect_success exactD cap poll _ space ids posting domain out fits a b ok
  · rw [if_neg h] at ok
    simpa only [and_comm] using
      intersect_success exactD cap poll _ space ids domain posting out fits b a ok

theorem absent_membership (cap : Nat) (poll : Nat → Bool) (domain present out : Ids)
    (ok : absent d cap poll domain present = .ok out) :
    out.length ≤ cap ∧ ∀ z, z ∈ out ↔ z ∈ domain ∧ z ∉ present := by
  unfold absent at ok
  obtain ⟨size, members⟩ := retained exactD cap poll 0 [] out _ (Nat.zero_le cap) ok
  refine ⟨size, fun z => ?_⟩
  rw [members]
  simp only [List.not_mem_nil, false_or, List.mem_map]
  constructor
  · rintro ⟨x, hx, h⟩
    split at h <;> try contradiction
    injection h; subst z
    exact ⟨hx, by assumption⟩
  · rintro ⟨hl, hr⟩
    exact ⟨z, hl, if_neg hr⟩

/-- For any selected posting sequence and any benchmark configuration,
the callback fold returns the same set or first failure as all-Rust. -/
theorem collect_eq (cap : Nat) (domain : Ids) (fits : domain.length ≤ maxWord)
    (whole : Bool) (cost : Nat → Nat → Bool) (ps : List Posting) :
    collect d cap domain whole cost ps = collect rust cap domain whole cost ps := by
  have same : applyPosting d cap domain whole cost = applyPosting rust cap domain whole cost := by
    funext ids p
    cases p with
    | single x => exact singleton_eq exactD ..
    | many owners poll space =>
      simp only [applyPosting, union_eq exactD _ _ fits, subset_eq exactD]
  unfold collect
  rw [same]

end Kasumi.GroupCandidate
