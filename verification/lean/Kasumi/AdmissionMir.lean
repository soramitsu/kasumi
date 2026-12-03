import Kasumi.AdmissionMirSource
import Kasumi.Admission

namespace Kasumi.AdmissionMir
open Admission (Identity Resource)

theorem service_accepts (time : UInt64) : compiledAt time .service = .accepted := rfl

/-- All 64-bit leader timestamps, expiry timestamps, and credential resources. -/
theorem credential_accepts (time expiry : UInt64) (r : Resource) :
    compiledAt time (.credential expiry r) = .accepted ↔ time < expiry := by
  by_cases h : time < expiry <;> simp [compiledAt,h]

theorem credential_refusal (time expiry : UInt64) (r : Resource) :
    compiledAt time (.credential expiry r) = .rejected "Unauthorized" ↔ expiry ≤ time := by
  rw [← UInt64.not_lt]
  by_cases h : time < expiry <;> simp only [compiledAt,compiledExpired,compiledNew,h,if_true,if_false] <;> simp

theorem equality_refused (time : UInt64) (r : Resource) :
    compiledAt time (.credential time r) = .rejected "Unauthorized" := by
  exact (credential_refusal _ _ _).mpr (by simp)

/-- Resource check after the deterministic timestamp gate. The input parsed
    is the result of parsing the current state incarnation in Rust. -/
def resourceGate (tenant : String) (parsed : Option (BitVec 128)) : Identity → Admission.Result
  | .service => .allow
  | .credential _ r =>
    if tenant = "__kasumi_control" then match r with
      | .control id => if parsed = some id then .allow else .wrongResource
      | _ => .wrongResource
    else match r with
      | .database id => if parsed = some id then .allow else .wrongResource
      | _ => .wrongResource

def orderedGate (tenant requested : String) (parsed : Option (BitVec 128)) (ts : UInt64) (identity : Identity) :
    Admission.Result :=
  if requested ≠ tenant then .forbidden else match compiledAt ts identity with
    | .rejected _ => .expired
    | .accepted => resourceGate tenant parsed identity

theorem refines_ordered_gate (tenant requested : String) (parsed : Option (BitVec 128))
    (timestamp : UInt64) (identity : Identity) :
    orderedGate tenant requested parsed timestamp identity = Admission.check tenant requested parsed timestamp identity := by
  cases identity with
  | service => simp [orderedGate,resourceGate,compiledAt,Admission.check]
  | credential expiry r =>
    cases r <;> by_cases h : timestamp < expiry <;> simp [orderedGate,resourceGate,compiledAt,Admission.check,h]

/-- The two source-checked ordered Rust preparation paths accept precisely the
    requested tenant and a bound identity, with their timestamp decision
    refined against compiled MIR. Live admission and UUID parsing are external. -/
theorem gate_exact (tenant requested : String) (parsed : Option (BitVec 128)) (time : UInt64) (identity : Identity) :
    orderedGate tenant requested parsed time identity = .allow ↔
      requested = tenant ∧ Admission.Bound tenant parsed time identity := by
  rw [refines_ordered_gate]
  exact Admission.gate_exact ..

end Kasumi.AdmissionMir
