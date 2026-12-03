import Kasumi.UniqueIndex

/-! Ordinary mutation after choosing the resident unique-index fallback. The
native durable unique owner can resolve a command earlier. The result here is
the private attempt immediately after index validation. Change-feed append,
receipt/audit preparation, later accounting and publication follow it. -/
namespace Kasumi.UniqueOrdinary
open BatchWriteApi UniqueIndex UniqueRelease

/-- The actual fallback is reached after apply_batch on the private candidate.
The conflict carries the name of the selected unique index. -/
def resident [DecidableEq Raw] (index : Index B Raw) (indexName : String) (env : Rules B)
    (rev : UInt64) (old : Store B) (ctx : Context) (req : Request B) :
    Atomic.Attempt (Store B) Receipt String :=
  match ordinary env rev old ctx req with
  | .complete next receipt =>
    let xs := deltas index old next (StagedFinalize.changed req.ops)
    match validate index.prior xs with
    | .ok _ => .complete next receipt
    | .error .Corruption => .corrupt next
    | .error .Conflict => .query next ("unique index " ++ indexName ++ " conflicts")
    | .error e => .query next (reprStr e)
  | .query scratch err => .query scratch err
  | .source scratch => .source scratch
  | .corrupt scratch => .corrupt scratch

/-- Given the accepted ordinary envelope and document guards, evaluate the
resident constraint against independently computed final document values.
An all-key permutation such as a simultaneous swap succeeds. A duplicate
returns the production conflict with the entire candidate still private. -/
theorem ordinary_decision [DecidableEq Raw] (index : Index B Raw) (indexName : String)
    (env : Rules B) (rev : UInt64) (old : Store B) (ctx : Context) (req : Request B)
    (admitted : Admissible env rev old ctx req) :
    let next := req.ops.foldl (applySpec env.merge rev) old
    let touched := StagedFinalize.changed req.ops
    let xs := deltas index old next touched
    Complete index touched → ∀ (unaffected : List String), Owns index.prior xs →
      (unaffected ++ oldKeys xs).Nodup →
      (∀ k, k ∈ unaffected ++ oldKeys xs ↔ (index.prior k).isSome = true) →
      (∀ k, touched k = true ↔ k.1 = index.collection ∧ k.2 ∈ xs.map Delta.id) ∧
      resident index indexName env rev old ctx req =
        if (unaffected ++ xs.filterMap Delta.newKey).Nodup then
          .complete next ⟨rev,(req.ops.map Op.target).reverse⟩
        else .query next ("unique index " ++ indexName ++ " conflicts") := by
  intro next touched xs complete unaffected owners uniquePrior faithful
  refine ⟨journal_coverage index old next touched complete, ?_⟩
  have gate := (Batch.ordinary_read_gate ..).mpr admitted.reads
  have written : ordinary env rev old ctx req =
      .complete next ⟨rev,(req.ops.map Op.target).reverse⟩ := by
    simpa [ordinary,Nat.not_lt.mpr admitted.count,Nat.not_lt.mpr admitted.bytes,gate,next] using
      legal_batch_executes env rev req.ops old admitted.targets admitted.legal admitted.quota
  have verdict := final_unique index.prior xs (unaffected ++ oldKeys xs)
    (List.nodup_append.mp uniquePrior).2.1 owners uniquePrior faithful
  have uniqueFinal : (finalKeys (unaffected ++ oldKeys xs) xs).Nodup ↔
      (unaffected ++ xs.filterMap Delta.newKey).Nodup :=
    (UniqueLogical.final_keys_perm unaffected xs uniquePrior (stable_keys index old next touched)).nodup_iff
  simp only [resident,written]
  change (match validate index.prior xs with
      | .ok _ => _ | .error .Corruption => _ | .error .Conflict => _ | .error e => _) = _
  rw [verdict]
  by_cases yes : (unaffected ++ xs.filterMap Delta.newKey).Nodup
  · simp [yes,uniqueFinal.mpr yes]
  · simp [yes,mt uniqueFinal.mp yes]

end Kasumi.UniqueOrdinary
