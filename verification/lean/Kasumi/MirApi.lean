import Kasumi.MirApiSource

namespace Kasumi.MirApi

/-- This is independent of the generated program and its control-flow labels.
    Row queries default to 100 rows. An omitted aggregate limit has no cap at
    this step. Query-shape admission separately validates any supplied size. -/
def resultLimitSpec (q : QueryInput) : Option UInt64 :=
  if q.aggregateCount = 0 then some (q.limit.getD 100) else q.limit

theorem compiled_aggregate (q : QueryInput) :
    start compiled q .isAggregate = some (.boolean (!(q.aggregateCount == 0))) := by
  rfl

theorem compiled_page_size (q : QueryInput) :
    start compiled q .pageSize = some (.word (q.limit.getD 100)) := by
  rfl

theorem compiled_result_limit (q : QueryInput) :
    start compiled q .resultLimit = some (.optional (resultLimitSpec q)) := by
  change (if (!(q.aggregateCount == 0)) = true then some (Value.optional q.limit)
    else some (Value.optional (some (q.limit.getD 100)))) = _
  by_cases h : q.aggregateCount = 0 <;> simp [h, resultLimitSpec]

theorem omitted_limit_unbounded_iff_aggregate (n : UInt64) :
    start compiled ⟨n,none⟩ .resultLimit = some (.optional none) ↔ n ≠ 0 := by
  rw [compiled_result_limit]
  by_cases h : n = 0 <;> simp [resultLimitSpec,h]

theorem explicit_limit_preserved (n l : UInt64) :
    start compiled ⟨n,some l⟩ .resultLimit = some (.optional (some l)) := by
  rw [compiled_result_limit]
  simp [resultLimitSpec]

/-- All three reviewed query callers apply this size guard to the MIR result.
    Other checks in each caller can independently reject the request. -/
def rejectsSize (q : QueryInput) (maximum : UInt64) : Option Bool := do
  let .optional limit ← start compiled q .resultLimit | none
  pure (limit.any fun n => n == 0 || decide (maximum < n))

theorem query_size_guard_rejects_iff (q : QueryInput) (maximum : UInt64) :
    rejectsSize q maximum = some true ↔
      (∃ n, q.limit = some n ∧ (n = 0 ∨ maximum < n)) ∨
      (q.aggregateCount = 0 ∧ q.limit = none ∧ maximum < 100) := by
  cases q with | mk count limit =>
    cases limit <;> by_cases h : count = 0 <;>
      simp [rejectsSize, compiled_result_limit, resultLimitSpec, h]

end Kasumi.MirApi
