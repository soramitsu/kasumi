import Kasumi.McpExtracted

namespace Kasumi.Mcp

/-- Public names and argument types from the MCP interface contract. -/
def signature : Method → String × Args
  | .collections => ("kasumi_collections", .EmptyArguments)
  | .get => ("kasumi_get", .GetArguments)
  | .query => ("kasumi_query", .QueryRequest)
  | .mutate => ("kasumi_mutate", .MutationBatch)
  | .operation_receipt => ("kasumi_receipt", .ReceiptArguments)

theorem dispatch_exact (name : String) (args : Args) (method : Method) :
    dispatch name = some (args, method) ↔ signature method = (name, args) := by
  constructor
  · intro h
    unfold dispatch at h
    split at h <;> cases h <;> rfl
  · cases method <;> simp only [signature, Prod.mk.injEq] <;> rintro ⟨rfl, rfl⟩ <;> rfl

/-- Every method has one registration with the specified hint.
    Resolving a receipt reads state and requires write scope for discovery. -/
theorem catalog_exact (name : String) (hint : Bool) :
    (name, hint) ∈ registered ↔
    ∃ m, name = (signature m).1 ∧ hint = decide (m ≠ .mutate) := by
  constructor
  · simp only [registered, List.mem_cons, List.not_mem_nil, or_false]
    rintro (h|h|h|h|h) <;> cases h
    · exact ⟨.collections, rfl, rfl⟩
    · exact ⟨.get, rfl, rfl⟩
    · exact ⟨.query, rfl, rfl⟩
    · exact ⟨.mutate, rfl, rfl⟩
    · exact ⟨.operation_receipt, rfl, rfl⟩
  · rintro ⟨m, rfl, rfl⟩
    cases m <;> decide

theorem catalog_unique : (registered.map Prod.fst).Nodup := by decide

theorem scope_exact (m : Method) (read write : Bool) :
    (signature m).1 ∈ discover read write ↔
      (match m with | .mutate | .operation_receipt => write | _ => read) = true := by
  cases m <;> cases read <;> cases write <;> decide

end Kasumi.Mcp
