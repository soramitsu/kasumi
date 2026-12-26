import Kasumi.GroupCardSource
import Kasumi.GroupBoolean
import Kasumi.GroupEstimate

namespace Kasumi.GroupCard
open Source
open GroupCutoff.Source (maxWord)
open GroupEstimate (rows rows_cons)

theorem inline_eq (n k : UInt64) (w r : UInt8) :
    inlineMinimum n k = minimum n.toNat k.toNat ∧
    inlineExistence w r = existence w r ∧
    GroupEstimate.Source.inlineAdd n k = makoto.sum n.toNat k ∧
    (GroupBoolean.Source.inlineMinus n k).toNat = makoto.absent n.toNat k.toNat := by
  refine ⟨?_, ?_, (GroupEstimate.inline_eq n k n).2.1,
    (GroupBoolean.inline_eq n k).2.2.2.1⟩
  · change (if n ≤ k then n else k).toNat = _
    simp only [UInt64.le_iff_toNat_le]
    unfold minimum
    split <;> split <;> omega
  · unfold inlineExistence existence
    cases h : r != 0 <;> cases k : w != 0 <;> rfl

/-- Unlike the rank comparator, the existence export depends only on
nonzero tests. Its Boolean entry point covers every pair of bytes. -/
theorem flags_eq (w r : UInt8) :
    flags (w != 0) (r != 0) = existence w r ∧
    flags (w != 0) (r != 0) = inlineExistence w r := by
  rw [(inline_eq 0 0 w r).2.1]
  unfold existence flags
  cases h : w != 0 <;> cases k : r != 0 <;> exact ⟨rfl, rfl⟩

theorem flags_route (w r : Bool) :
    makoto.route w r = inlineExistence w.toUInt8 r.toUInt8 := by
  cases w <;> cases r <;> rfl

theorem minimum_eq (a b : Nat) : minimum a b = min a b := by
  unfold minimum
  split <;> omega

theorem route_eq (w r : Bool) : makoto.route w r = rust.route w r := by
  cases w <;> cases r <;> rfl

theorem policy_eq : makoto = rust := by
  have add : GroupEstimate.Source.makoto.add = GroupEstimate.Source.rust.add :=
    congrArg GroupEstimate.Source.Policy.add GroupEstimate.policy_eq
  have sub : GroupBoolean.Source.minus = GroupBoolean.Source.rust.subtract :=
    congrArg GroupBoolean.Source.Policy.subtract GroupBoolean.makoto_eq
  have route := funext fun w => funext (route_eq w)
  change Policy.mk minimum _ minimum _ makoto.route minimum _ = _
  rw [funext (fun a => funext (minimum_eq a)), add, sub, route]
  rfl

theorem choose_eq (mask : UInt8) : choose mask = rust := by
  simp [choose, policy_eq]

/-- The order of inputs and the prefix consumed are observable. The caller
supplies the same child results, scalar lookups and field metadata. -/
theorem estimate_eq (mask : UInt8) (u : UInt64) (r : Bool) (plan : Plan) :
    estimate (choose mask) u r plan = estimate rust u r plan := by
  rw [choose_eq]

theorem shortcuts (d : Policy) (u : UInt64) (r : Bool) (t : Test) :
    estimate d u r .all = ⟨0, .ok (some u.toNat)⟩ ∧
    estimate d u r (.negated true) = ⟨0, .ok (some 0)⟩ ∧
    estimate d u r (.negated false) = ⟨0, .ok none⟩ ∧
    estimate d u r (.leaf false t) = ⟨0, .ok none⟩ := by
  exact ⟨rfl, rfl, rfl, rfl⟩

private theorem merge_min (b : Option Nat) (k : Option UInt64) (ks : List (Option UInt64)) :
    Option.merge min (keep rust b k) (ks.filterMap (Option.map UInt64.toNat)).min? =
      Option.merge min b ((k :: ks).filterMap (Option.map UInt64.toNat)).min? := by
  cases k with
  | none => rfl
  | some k =>
    simp only [List.filterMap_cons, Option.map_some, List.min?_cons]
    cases b <;> cases (ks.filterMap (Option.map UInt64.toNat)).min? <;>
      simp [keep, rust, Option.merge, Nat.min_assoc]

private theorem and_prefix (pre : List (Option UInt64)) (i : Nat) (b : Option Nat)
    (rest : List Input) :
    conjunction rust i b (pre.map Except.ok ++ rest) =
      conjunction rust (i + pre.length)
        (Option.merge min b (pre.filterMap (Option.map UInt64.toNat)).min?) rest := by
  induction pre generalizing i b with
  | nil => cases b <;> rfl
  | cons k ks ih =>
    rw [List.map_cons, List.cons_append, conjunction, ih, merge_min, List.length_cons,
      Nat.add_right_comm i 1, Nat.add_assoc]

/-- Ignore unknown children. An empty conjunction and all-unknown
conjunctions both lack estimates. A zero estimate remains a known value. -/
theorem conjunction_min (ks : List (Option UInt64)) :
    conjunction rust 0 none (ks.map Except.ok) =
      ⟨ks.length, .ok (ks.filterMap (Option.map UInt64.toNat)).min?⟩ := by
  have h := and_prefix ks 0 none []
  rw [List.append_nil, Nat.zero_add, conjunction] at h
  rw [h]
  cases (ks.filterMap (Option.map UInt64.toNat)).min? <;> rfl

theorem conjunction_error (pre : List (Option UInt64)) (e : Nat) (rest : List Input) :
    conjunction rust 0 none (pre.map Except.ok ++ .error e :: rest) =
      ⟨pre.length + 1, .error e⟩ := by
  rw [and_prefix, Nat.zero_add, conjunction]

def known (k : UInt64) : Input := .ok (some k)

private theorem or_prefix (pre : List UInt64) (u i n : Nat) (bound : n ≤ maxWord)
    (rest : List Input) :
    disjunction rust u i n (pre.map known ++ rest) =
      disjunction rust u (i + pre.length) (min maxWord (n + rows pre)) rest := by
  induction pre generalizing i n with
  | nil => simp [rows, Nat.min_eq_right bound]
  | cons k ks ih =>
    rw [List.map_cons, List.cons_append, known, disjunction,
      ih (i + 1) (rust.sum n k) (Nat.min_le_left _ _), List.length_cons, rows_cons]
    simp only [rust]
    congr 1 <;> omega

/-- Apply the universe cap only on success. Since u itself fits a word,
it absorbs any earlier saturation at the machine limit. -/
theorem disjunction_sum (u : UInt64) (ks : List UInt64) :
    disjunction rust u.toNat 0 0 (ks.map known) =
      ⟨ks.length, .ok (some (min (rows ks) u.toNat))⟩ := by
  have h := or_prefix ks u.toNat 0 0 (Nat.zero_le _) []
  have small : u.toNat ≤ maxWord := Nat.le_pred_of_lt u.toNat_lt
  rw [List.append_nil, Nat.zero_add, Nat.zero_add, disjunction] at h
  rw [h]
  have cap : min (min maxWord (rows ks)) u.toNat = min (rows ks) u.toNat := by omega
  simp only [rust, cap]

theorem disjunction_stops (u : Nat) (pre : List UInt64) (e : Nat) (rest : List Input) :
    disjunction rust u 0 0 (pre.map known ++ .ok none :: rest) =
      ⟨pre.length + 1, .ok none⟩ ∧
    disjunction rust u 0 0 (pre.map known ++ .error e :: rest) =
      ⟨pre.length + 1, .error e⟩ := by
  constructor <;> rw [or_prefix _ _ _ _ (Nat.zero_le _), Nat.zero_add, disjunction]

def postings (ks : List (Option UInt64)) : Nat := rows (ks.map (·.getD 0))

private theorem list_prefix (pre : List (Option UInt64)) (i n : Nat) (bound : n ≤ maxWord)
    (rest : List Input) :
    inList rust i n (pre.map Except.ok ++ rest) =
      inList rust (i + pre.length) (min maxWord (n + postings pre)) rest := by
  induction pre generalizing i n with
  | nil => simp [postings, rows, Nat.min_eq_right bound]
  | cons k ks ih =>
    rw [List.map_cons, List.cons_append, inList,
      ih (i + 1) (rust.list n (k.getD 0)) (Nat.min_le_left _ _), List.length_cons]
    simp only [postings, List.map_cons, rows_cons, rust]
    congr 1 <;> omega

/-- Every occurrence contributes, including duplicates. Missing postings
contribute zero and the universe does not cap the sum. -/
theorem list_sum (ks : List (Option UInt64)) :
    inList rust 0 0 (ks.map Except.ok) =
      ⟨ks.length, .ok (some (min maxWord (postings ks)))⟩ := by
  have h := list_prefix ks 0 0 (Nat.zero_le _) []
  rw [List.append_nil, Nat.zero_add, Nat.zero_add, inList] at h
  exact h

theorem list_error (pre : List (Option UInt64)) (e : Nat) (rest : List Input) :
    inList rust 0 0 (pre.map Except.ok ++ .error e :: rest) =
      ⟨pre.length + 1, .error e⟩ := by
  rw [list_prefix _ _ _ (Nat.zero_le _), Nat.zero_add, inList]

/-- Only a request for absence in the resident universe reads the missing
posting. The other routes depend exclusively on the present count. -/
theorem existence_routes (u : Nat) (r : Bool) (p : UInt64) (m : Option UInt64) :
    existsTest rust u true r p m = ⟨0, .ok (some p.toNat)⟩ ∧
    existsTest rust u false true p m = ⟨1, .ok (some (min (m.getD 0).toNat u))⟩ ∧
    existsTest rust u false false p m = ⟨0, .ok (some (u - p.toNat))⟩ := by
  exact ⟨rfl, rfl, rfl⟩

end Kasumi.GroupCard
