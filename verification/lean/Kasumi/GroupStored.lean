import Kasumi.GroupStoredSource

namespace Kasumi.GroupStored
open Source
open GroupCandidate.Source (Ids)

theorem inline_eq (n k : UInt64) :
    GroupBoolean.Source.inlineEmpty n = makoto.stop n.toNat ∧
    GroupBoolean.Source.inlineEmpty n = makoto.adopt n.toNat ∧
    GroupRange.Source.inlineAdmit n k = makoto.fits n.toNat k.toNat := by
  have h := (GroupBoolean.inline_eq n k).2.2.2.2.2
  exact ⟨h, h, (GroupRange.inline_eq n k).1⟩

/-- The mathematical size after a distinct insertion can exceed the machine
word. The test on the old size never has to form that successor. -/
theorem fits_iff (size cap : Nat) : makoto.fits size cap = true ↔ size + 1 ≤ cap := by
  change GroupRange.Source.makoto.allow size cap = true ↔ _
  rw [GroupRange.exact_makoto.admit, decide_eq_true_iff]

theorem policy_eq : makoto = rust := by
  unfold makoto rust
  rw [GroupBoolean.makoto_eq]
  congr 1
  funext n k
  rw [GroupRange.exact_makoto.admit]
  rfl

theorem choose_eq (mask : UInt8) : choose mask = rust := by
  simp [choose, policy_eq]

theorem candidates_eq (mask : UInt8) (alive : Bool) (initial : Option Ids)
    (cap : Nat) (plan : Plan) :
    candidates (choose mask) alive initial cap plan = candidates rust alive initial cap plan := by
  rw [choose_eq]

theorem cancelled_entry (d : Policy) (initial : Option Ids) (cap : Nat) (plan : Plan) :
    candidates d false initial cap plan = .error .cancelled := rfl

theorem no_retention (result : Result)
    (h : ∀ p, result ≠ .ok (some p)) : retained result = 0 := by
  cases result with
  | error => rfl
  | ok p =>
    cases p with
    | none => rfl
    | some p => exact False.elim (h p rfl)

theorem first_posting (cap : Nat) (b : Branch) (p : Batch) :
    combine makoto cap b ⟨[], 0⟩ p = .ok p := by
  simp [combine, policy_eq, rust]

theorem cancelled_poll (d : Policy) (cap : Nat) (b : Branch) (held i x : Nat)
    (a : Batch) (xs : Ids) (cancel : b.poll i = false) :
    merge d cap b held i a (x :: xs) = .error .cancelled := by
  simp [merge, cancel]

theorem duplicate (d : Policy) (cap : Nat) (b : Branch) (held i x : Nat)
    (a : Batch) (xs : Ids) (alive : b.poll i) (known : x ∈ a.ids) :
    merge d cap b held i a (x :: xs) = merge d cap b held (i + 1) a xs := by
  simp [merge, alive, known]

theorem at_capacity (cap : Nat) (b : Branch) (held i x : Nat)
    (a : Batch) (xs : Ids) (alive : b.poll i) (fresh : x ∉ a.ids)
    (full : cap ≤ a.ids.length) :
    merge makoto cap b held i a (x :: xs) = .error .budget := by
  simp [merge, alive, fresh, policy_eq, rust, Nat.not_lt.mpr full]

theorem reservation_error (cap : Nat) (b : Branch) (held i x : Nat)
    (a : Batch) (xs : Ids) (alive : b.poll i) (fresh : x ∉ a.ids)
    (room : a.ids.length < cap) (e : Failure)
    (denied : b.reserve i x (a.bytes + held) = .error e) :
    merge makoto cap b held i a (x :: xs) = .error e := by
  simp [merge, alive, fresh, policy_eq, rust, room, denied]

def Valid (cap : Nat) (p : Batch) := p.ids.Nodup ∧ p.ids.length ≤ cap

/-- Successful merging consumes capacity only for distinct IDs. Retained
bytes include the original accumulator but exclude the temporary posting. -/
theorem merge_success (cap : Nat) (b : Branch) (held i : Nat)
    (a out : Batch) (xs : Ids) (valid : Valid cap a)
    (ok : merge makoto cap b held i a xs = .ok out) :
    Valid cap out ∧ a.bytes ≤ out.bytes ∧ ∀ x, x ∈ out.ids ↔ x ∈ a.ids ∨ x ∈ xs := by
  induction xs generalizing a i with
  | nil =>
    simp only [merge, Except.ok.injEq] at ok
    subst out
    simp [valid]
  | cons x xs ih =>
    cases p : b.poll i with
    | false => rw [cancelled_poll _ _ _ _ _ _ _ _ p] at ok; contradiction
    | true =>
      by_cases hx : x ∈ a.ids
      · rw [duplicate _ _ _ _ _ _ _ _ p hx] at ok
        obtain ⟨v, l, m⟩ := ih _ _ valid ok
        refine ⟨v, l, fun y => ?_⟩
        rw [m, List.mem_cons]
        grind
      by_cases room : a.ids.length < cap
      · rw [merge, if_pos p, if_neg hx, if_pos ((fits_iff _ _).mpr room)] at ok
        cases er : b.reserve i x (a.bytes + held) with
        | error => rw [er] at ok; contradiction
        | ok n =>
          rw [er] at ok
          have v : Valid cap ⟨x :: a.ids, a.bytes + n⟩ :=
            ⟨List.nodup_cons.mpr ⟨hx, valid.1⟩, room⟩
          obtain ⟨v', l, m⟩ := ih _ _ v ok
          refine ⟨v', Nat.le_trans (Nat.le_add_right _ _) l, fun y => ?_⟩
          rw [m]
          simp [or_assoc, or_left_comm]
      · rw [at_capacity _ _ _ _ _ _ _ p hx (Nat.le_of_not_lt room)] at ok
        contradiction

theorem combine_success (cap : Nat) (b : Branch) (a p out : Batch)
    (va : Valid cap a) (vp : Valid cap p) (ok : combine makoto cap b a p = .ok out) :
    Valid cap out ∧ ∀ x, x ∈ out.ids ↔ x ∈ a.ids ∨ x ∈ p.ids := by
  unfold combine at ok
  split at ok
  · rename_i h
    simp [policy_eq, rust] at h
    injection ok
    subst out
    exact ⟨vp, by simp [h]⟩
  · obtain ⟨v, _, m⟩ := merge_success _ _ _ _ _ _ _ va ok
    exact ⟨v, m⟩

theorem or_fallback (d : Policy) (cap : Nat) (r : Option Ids) (a : Batch)
    (b : Branch) (bs : List Branch) (miss : b.child r a.bytes = .ok none) :
    disjoin d cap r a (b :: bs) = .ok none := by
  simp [disjoin, miss]

/-- Each branch runs over the same restriction. Successful children must
return a bounded set satisfying their branch predicate on that restriction. -/
theorem disjoin_success (cap : Nat) (r : Option Ids) (a out : Batch) (bs : List Branch)
    (test : Branch → Nat → Prop) (va : Valid cap a)
    (agree : ∀ b ∈ bs, ∀ n p, b.child r n = .ok (some p) →
      Valid cap p ∧ ∀ x, x ∈ p.ids ↔ test b x)
    (ok : disjoin makoto cap r a bs = .ok (some out)) :
    Valid cap out ∧ ∀ x, x ∈ out.ids ↔ x ∈ a.ids ∨ ∃ b ∈ bs, test b x := by
  induction bs generalizing a with
  | nil =>
    simp only [disjoin, Except.ok.injEq, Option.some.injEq] at ok
    subst out
    simp [va]
  | cons b bs ih =>
    rw [disjoin] at ok
    cases e : b.child r a.bytes with
    | error => rw [e] at ok; contradiction
    | ok p =>
      cases p with
      | none => simp [e] at ok
      | some p =>
        obtain ⟨vp, hit⟩ := agree b (by simp) _ _ e
        rw [e] at ok
        cases j : combine makoto cap b a p with
        | error => simp [j] at ok
        | ok next =>
          obtain ⟨v, m⟩ := combine_success _ _ _ _ _ va vp j
          simp only [j] at ok
          obtain ⟨v', m'⟩ := ih _ v (fun c h => agree c (List.mem_cons_of_mem _ h)) ok
          exact ⟨v', fun x => by simp [m', m, hit, or_assoc]⟩

theorem and_fallback (d : Policy) (r : Option Ids) (prev : Option Batch)
    (c : Child) (cs : List Child) (miss : c (input r prev) (live prev) = .ok none) :
    narrow d r prev (c :: cs) = .ok none := by
  simp [narrow, miss]

theorem stop_empty (r : Option Ids) (prev : Option Batch) (c : Child) (cs : List Child)
    (bytes : Nat) (done : c (input r prev) (live prev) = .ok (some ⟨[], bytes⟩)) :
    narrow makoto r prev (c :: cs) = .ok (some ⟨[], bytes⟩) := by
  simp [narrow, done, policy_eq, rust]

def allowed (x : Nat) : Option Ids → Prop
  | none => True
  | some ids => x ∈ ids

/-- Empty survivors terminate a conjunction with the same membership as
intersecting every remaining predicate, even when those calls could fail. -/
theorem narrow_mem (r : Option Ids) (prev : Option Batch) (cs : List Child)
    (test : Child → Nat → Prop) (out : Batch)
    (agree : ∀ c ∈ cs, ∀ restrict n p, c restrict n = .ok (some p) →
      ∀ x, x ∈ p.ids ↔ allowed x restrict ∧ test c x)
    (ok : narrow makoto r prev cs = .ok (some out)) (x : Nat) :
    x ∈ out.ids ↔ allowed x (input r prev) ∧ ∀ c ∈ cs, test c x := by
  induction cs generalizing prev with
  | nil =>
    simp only [narrow, Except.ok.injEq] at ok
    subst prev
    simp [allowed, input]
  | cons c cs ih =>
    rw [narrow] at ok
    cases e : c (input r prev) (live prev) with
    | error => rw [e] at ok; contradiction
    | ok p =>
      cases p with
      | none => simp [e] at ok
      | some p =>
        have hit := agree c (by simp) _ _ _ e x
        rw [e] at ok
        by_cases endNow : p.ids = []
        · simp [policy_eq, rust, endNow] at ok
          subst out
          simp [endNow] at hit ⊢
          grind
        · have cont : makoto.stop p.ids.length = false := by simp [policy_eq, rust, endNow]
          simp only [cont, Bool.false_eq_true, ↓reduceIte] at ok
          have mem := ih (some p) (fun d h => agree d (List.mem_cons_of_mem _ h)) ok
          change x ∈ out.ids ↔ x ∈ p.ids ∧ _ at mem
          simp [mem, hit, and_assoc]

end Kasumi.GroupStored
