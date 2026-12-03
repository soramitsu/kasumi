import Kasumi.TextPostingsSource

/-! Global posting work in the resident and directory text planners. Frequencies
are the values returned by successful shard reads. The machine-word budget is
for Kasumi's 64-bit target. -/
namespace Kasumi.TextPostings
open Source

private theorem sat_add (a b : Nat) : sat (sat a + b) = sat (a+b) := by
  unfold sat
  omega

private theorem sat_sum (ns : List Nat) (used : Nat) :
    sat (used + (ns.map sat).sum) = sat (used + ns.sum) := by
  induction ns generalizing used with
  | nil => rfl
  | cons n ns ih =>
    simp only [List.map_cons,List.sum_cons,← Nat.add_assoc]
    rw [ih]
    have commuted : used + sat n + ns.sum = sat n + (used+ns.sum) := by omega
    rw [commuted,sat_add]
    congr 1
    omega

private theorem loaded (shards : List S) (freq : S → Term → UInt64)
    (initial : Term → Nat) (term : Term) (bounded : initial term ≤ maximum) :
    (shards.foldl (fun totals shard t => sat (totals t + (freq shard t).toNat)) initial) term =
      sat (initial term + (shards.map (fun shard => (freq shard term).toNat)).sum) := by
  induction shards generalizing initial with
  | nil => simp [sat, bounded]
  | cons head tail ih =>
    simp only [List.foldl_cons,List.map_cons,List.sum_cons]
    rw [ih _ (Nat.min_le_right ..),sat_add,Nat.add_assoc]

theorem frequency (shards : List S) (freq : S → Term → UInt64) (term : Term) :
    load shards freq term = sat ((shards.map (fun shard => (freq shard term).toNat)).sum) := by
  simpa [load] using loaded shards freq (fun _ => 0) term (Nat.zero_le _)

private theorem visit_exact (bound used : Nat) (ns : List Nat) (start : used ≤ bound)
    (bounded : bound ≤ maximum) :
    visit bound used ns =
      if sat (used + ns.sum) ≤ bound then some (sat (used + ns.sum)) else none := by
  induction ns generalizing used with
  | nil =>
    have h : used ≤ maximum := Nat.le_trans start bounded
    simp [visit,sat,Nat.min_eq_left h,start]
  | cons n ns ih =>
    simp only [visit,List.sum_cons]
    split <;> rename_i h
    · have bigger : ¬ sat (used + (n + ns.sum)) ≤ bound := by
        unfold sat at *; omega
      rw [if_neg bigger]
    · rw [ih _ (by omega), sat_add,Nat.add_assoc]

/-- Count every planned occurrence, including repetitions of the same term and
the same spelling in different fields. Each occurrence contributes all its
shards' document frequencies to the mathematical (unbounded) total. -/
def work (shards : List S) (freq : S → Term → UInt64) (occ : List Term) : Nat :=
  (occ.map (fun term => (shards.map (fun shard => (freq shard term).toNat)).sum)).sum

/-- The checked planner's first-over-limit loop accepts exactly when the
saturated mathematical work fits. It returns the exact saturated charge on
success and refuses above the inclusive limit. -/
theorem exact_budget (cap : Nat) (shards : List S) (freq : S → Term → UInt64)
    (terms : Nat → Nat × List String) (plan : List Alternative) :
    let cost := sat (work shards freq (occurrences terms plan))
    run cap shards freq terms plan = if cost ≤ limit cap then some cost else none := by
  intro cost
  unfold run
  rw [visit_exact (limit cap) 0 _ (Nat.zero_le _) (Nat.min_le_right ..)]
  let occ := occurrences terms plan
  let counts := occ.map (fun term => (shards.map (fun shard => (freq shard term).toNat)).sum)
  have eq : (occ.map (load shards freq)) = counts.map sat := by
    simp [counts,List.map_map,Function.comp_def,frequency]
  change (if sat (0 + (occ.map (load shards freq)).sum) ≤ limit cap then _ else none) = _
  rw [eq,sat_sum,Nat.zero_add]
  rfl

/-- On a 64-bit target a saturated budget admits all representable charges.
For a smaller budget, an arbitrarily large mathematical work total is refused. -/
theorem admits_iff (cap : UInt64) (shards : List S) (freq : S → Term → UInt64)
    (terms : Nat → Nat × List String) (plan : List Alternative) :
    (run cap.toNat shards freq terms plan).isSome = true ↔
      maximum ≤ cap.toNat * 8 ∨ work shards freq (occurrences terms plan) ≤ cap.toNat * 8 := by
  rw [exact_budget]
  simp only [sat,limit,multiple,Option.isSome_ite]
  omega


/-- Prefix mode uses a conjunction per surface field. Earlier tokens each
produce an exact clause and the final token uses the slot for that field. -/
def prefixPlan (fields : Nat) (earlier : List String) : List Alternative :=
  (List.range fields).map fun f =>
    .conjunction ((earlier.map fun w => Clause.exactTerm (f,w)) ++ [.expanded f])

theorem prefix_occurrences (fields : Nat) (earlier : List String) (words : Nat → List String) :
    occurrences (fun f => (f,words f)) (prefixPlan fields earlier) =
      (List.range fields).flatMap (fun f => (earlier ++ words f).map (fun w => (f,w))) := by
  have exactTerms (f : Nat) :
      earlier.flatMap (fun w => [(f,w)]) = earlier.map (fun w => (f,w)) := by
    induction earlier with
    | nil => rfl
    | cons x xs ih => simp [ih]
  simp [occurrences,prefixPlan,List.flatMap_map,List.flatMap_append,List.map_append,exactTerms]

/-- Repeated exact query tokens are charged once per occurrence even though
the frequency map stores only one entry per field and word. -/
theorem repeated_work (shards : List S) (freq : S → Term → UInt64) (term : Term) (n : Nat) :
    work shards freq (List.replicate n term) = n * (shards.map (fun shard => (freq shard term).toNat)).sum := by
  induction n with
  | zero => simp [work]
  | succ n ih =>
    simp only [work,List.replicate_succ,List.map_cons,List.sum_cons,Nat.succ_mul] at *
    omega

end Kasumi.TextPostings
