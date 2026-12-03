import Kasumi.AuthorityExtracted

namespace Kasumi.Authority

/-- Argument contract, given in the opposite direction to the executable parser. -/
def spellings : Command → List (List String)
  | .help => [["help"], ["--help"], ["-h"]]
  | .check p => [["check-config", p]]
  | .provision p => [["provision-node", p]]
  | .serve p => [["serve", p]]

theorem parse_exact (args : List String) (cmd : Command) :
    parse args = some cmd ↔ args ∈ spellings cmd := by
  constructor
  · intro h
    unfold parse at h
    split at h <;> cases h <;> simp [spellings]
  · cases cmd <;> simp [spellings] <;> rintro (rfl | rfl | rfl) <;> rfl

theorem rejects_undeclared (args : List String) :
    parse args = none ↔ ∀ cmd, args ∉ spellings cmd := by
  simp only [← parse_exact]
  cases parse args <;> simp

/-- `ok` supplies the result of each fallible call. After a successful
    interruptible open, `stopped` represents the signal wrapper returning
    `Ok(None)`. Subsequent calls in the plan are then skipped. -/
def execute (ok : Call → Bool) (stopped : Bool) : List Call → List Call × Bool
  | [] => ([], true)
  | call :: more =>
    let (tail, success) :=
      if !ok call then ([], false)
      else if (match call with | .openRuntime _ => stopped | _ => false) then ([], true)
      else execute ok stopped more
    (call :: tail, success)

theorem check_only_loads (p : String) (ok : Call → Bool) (stopped : Bool) :
    execute ok stopped (calls (.check p)) = ([.load p], ok (.load p)) := by
  cases h : ok (.load p) <;> simp [calls, execute, h]

theorem provision_requires_loaded_config (p : String) (ok : Call → Bool) (stopped : Bool) :
    (.provision p ∈ (execute ok stopped (calls (.provision p))).1 ↔ ok (.load p) = true) ∧
    ((execute ok stopped (calls (.provision p))).2 = true ↔
      ok (.load p) = true ∧ ok (.provision p) = true) := by
  cases h : ok (.load p) <;> cases k : ok (.provision p) <;> simp [calls, execute, h, k]

theorem serves_iff_open_completed (p : String) (ok : Call → Bool) (stopped : Bool) :
    .serve p ∈ (execute ok stopped (calls (.serve p))).1 ↔
      ok .signals = true ∧ ok (.load p) = true ∧ ok (.openRuntime p) = true ∧ stopped = false := by
  cases a : ok .signals <;> cases b : ok (.load p) <;> cases c : ok (.openRuntime p) <;>
    cases d : ok (.serve p) <;> cases stopped <;> simp [calls, execute, a, b, c, d]

end Kasumi.Authority
