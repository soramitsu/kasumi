import Kasumi.AdmissionSource

namespace Kasumi.Admission

/-- Capabilities accepted by the ordered application tenant/resource/time gate. -/
def Bound (tenant : String) (parsed : Option (BitVec 128)) (time : UInt64) : Identity → Prop
  | .service => True
  | .credential expiry resource =>
    time < expiry ∧ ∃ id, parsed = some id ∧
      resource = (if tenant = "__kasumi_control" then Resource.control id else Resource.database id)

theorem gate_exact (tenant requested : String) (parsed : Option (BitVec 128))
    (time : UInt64) (id : Identity) :
    check tenant requested parsed time id = .allow ↔ requested = tenant ∧ Bound tenant parsed time id := by
  by_cases same : requested = tenant
  · subst requested
    cases id with
    | service => simp [check, Bound]
    | credential expires r =>
      cases r <;> by_cases exp : time < expires <;> by_cases t : tenant = "__kasumi_control" <;>
        simp [check, Bound, exp, t]
  · simp [check, same]

theorem expires_at_boundary (tenant : String) (parsed : Option (BitVec 128))
    (expiry : UInt64) (resource : Resource) :
    check tenant tenant parsed expiry (.credential expiry resource) = .expired := by
  simp [check]

end Kasumi.Admission
