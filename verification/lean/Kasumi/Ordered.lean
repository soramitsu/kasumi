import Kasumi.OrderedExtracted

namespace Kasumi.Ordered

/-- Policy for an installed Control incarnation. Classifying all constructors
    explicitly gives each new Rust operation a proof obligation. -/
inductive ControlUse where
  | lifecycleOrAudit
  | activeOnly
  | forbidden
  deriving DecidableEq

def controlUse : Operation → ControlUse
  | .LifecycleControl | .Audit | .AuditBatch | .MaintenanceAudit => .lifecycleOrAudit
  | .BeginStaged | .AppendStaged | .FinalizeStaged | .StopStaged | .Mutate
  | .BeginKeyRetirement | .CompleteKeyRetirement | .AbortKeyRetirement
  | .RegisterTargetJournalWriter | .CompleteTargetJournalRetirement
  | .AbortTargetJournalRetirement => .activeOnly
  | .ActivateSchema | .PublishHistoryArchive | .CreateCollection | .ReplaceCollection
  | .SetPolicy | .SetLimits | .Suspend | .RetireSource | .AbortRetirement => .forbidden

/-- Independent exhaustive specification, including the precedence of failures
    when a pending transition and a retirement are both observed. -/
def lifecyclePolicy (op : Operation) (installed pending retired : Bool) : Admission :=
  if installed then
    match controlUse op with
    | .forbidden => .forbidden
    | .lifecycleOrAudit => .allow
    | .activeOnly => if pending then .conflict else if retired then .sealed else .allow
  else .allow

theorem guard_exact (op : Operation) (installed pending retired : Bool) :
    guard op installed pending retired = lifecyclePolicy op installed pending retired := by
  cases op <;> cases installed <;> cases pending <;> cases retired <;> rfl

theorem frozen_control_admission (op : Operation) (pending retired : Bool)
    (closed : pending = true ∨ retired = true) :
    guard op true pending retired = .allow ↔ controlUse op = .lifecycleOrAudit := by
  rw [guard_exact]
  cases k : controlUse op <;> cases pending <;> cases retired <;>
    simp_all [lifecyclePolicy]

/-- Neither preparation path can run at a stale position, on a retired state,
    or through the wrong path for a mutation. -/
theorem preparation_contract (op : Operation) (old next : UInt64) (retired : Bool) :
    (route op old next retired = .invalidRevision ↔ next ≤ old) ∧
    (route op old next retired = .frozen ↔ old < next ∧ retired = true) ∧
    (route op old next retired = .receiptPath ↔ old < next ∧ retired = false ∧ op = .Mutate) ∧
    (route op old next retired = .ordinaryPath ↔ old < next ∧ retired = false ∧ op ≠ .Mutate) := by
  by_cases h : next ≤ old
  · have k : ¬ old < next := UInt64.not_lt.mpr h
    simp [route, h, k]
  · have k : old < next := UInt64.not_le.mp h
    cases retired <;> by_cases eq : op = .Mutate <;> simp [route, h, k, eq]

end Kasumi.Ordered
