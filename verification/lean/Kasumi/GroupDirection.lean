import Kasumi.GroupDirectionSource

namespace Kasumi.GroupDirection
open Source

/-- The emitted predicates agree with the Makoto decisions on all byte inputs. -/
theorem inline_eq (kind desc : UInt8) :
    inlineLead kind desc = lead kind desc ∧ inlineTie kind desc = tie kind desc := by
  by_cases h : kind = 2 <;> by_cases g : kind = 1 <;> by_cases d : desc = 1 <;>
    simp [inlineLead, inlineTie, lead, tie, h, g, d]

/-- The decoder never reaches its invalid-tag arm. -/
theorem tags_valid (kind desc : UInt8) :
    lead kind desc ≤ 2 ∧ tie kind desc ≤ 2 := by
  unfold lead tie
  constructor <;> split <;> first | decide | split <;> decide

theorem lead_eq (k : Option Key) :
    step lead k = match k with | some (.value d) => some d | _ => none := by
  cases k with
  | none => rfl
  | some k => cases k with
    | value d => cases d <;> rfl
    | group d => cases d <;> rfl

/-- The end marker selects the ascending fallback. Only aliases continue. -/
theorem tie_eq (k : Option Key) :
    step tie k = match k with
      | none => some false
      | some (.group d) => some d
      | some (.value _) => none := by
  cases k with
  | none => rfl
  | some k => cases k with
    | value d => cases d <;> rfl
    | group d => cases d <;> rfl

theorem ties_eq (keys : List Key) : ties keys = some (firstGroup keys) := by
  induction keys with
  | nil => rfl
  | cons k ks ih => cases k <;> simp [ties, tie_eq, firstGroup, ih]

theorem resolve_eq (keys : List Key) : resolve keys = rust keys := by
  cases keys with
  | nil => rfl
  | cons k ks => cases k <;> simp [resolve, rust, lead_eq, ties_eq]

/-- Repeated aliases are irrelevant. The first group wins even if every
subsequent group sort has the opposite direction. -/
theorem first_group (aliases : List Bool) (suffix : List Key) (d g : Bool) :
    resolve (.value d :: (aliases.map Key.value ++ .group g :: suffix)) = some (d, g) := by
  rw [resolve_eq, rust]
  induction aliases <;> simp_all [firstGroup]

theorem fallback (aliases : List Bool) (d : Bool) :
    resolve (.value d :: aliases.map Key.value) = some (d, false) := by
  rw [resolve_eq, rust]
  induction aliases <;> simp_all [firstGroup]

theorem rankable_eq (bound budget possible limit : UInt64) :
    inlineRankable bound budget possible limit =
      rankable bound.toNat budget.toNat possible.toNat limit.toNat := by
  simp [inlineRankable, rankable, UInt64.le_iff_toNat_le, UInt64.lt_iff_toNat_lt]

/-- A leading count is necessary in addition to the existing size guards. -/
theorem eligible_iff (bound budget possible n : Nat) (limit : Option Nat) (keys : List Key)
    (d g : Bool) :
    fromOrder bound budget possible limit keys = some (n, d, g) ↔
    limit = some n ∧ bound ≤ budget ∧ n < possible ∧
      ∃ ks, keys = .value d :: ks ∧ firstGroup ks = g := by
  cases limit with
  | none => simp [fromOrder]
  | some m =>
    cases keys with
    | nil => simp [fromOrder, rankable, resolve_eq, rust]
    | cons k ks =>
      cases k <;> by_cases h : bound ≤ budget ∧ m < possible <;>
        simp [fromOrder, rankable, h, resolve_eq, rust] <;> grind

private theorem compare_ties (keys : List Key) (group : Ordering) :
    compareKeys .eq group keys = directed (firstGroup keys) group := by
  induction keys with
  | nil => rfl
  | cons k ks ih =>
    cases k with
    | value d => cases d <;> exact ih
    | group d => cases d <;> cases group <;> cases h : firstGroup ks <;>
        simp [compareKeys, firstGroup, ih, h, directed]

/-- Ranking by the selected pair of directions agrees with the complete
lexicographic sort, for any comparisons of the two counts and group keys. -/
theorem sort_order (bound budget possible n : Nat) (limit : Option Nat) (keys : List Key)
    (d g : Bool) (selected : fromOrder bound budget possible limit keys = some (n, d, g))
    (count group : Ordering) :
    compareKeys count group keys =
      if count = .eq then directed g group else directed d count := by
  obtain ⟨_, _, _, ks, rfl, rfl⟩ := (eligible_iff ..).mp selected
  cases count <;> cases d <;> first | rfl | exact compare_ties ks group

end Kasumi.GroupDirection
