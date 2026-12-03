import Kasumi.ManagementSource

namespace Kasumi.Management

/-- Independent admission contract. A Control administrator is required
    before a named provisioning lookup. Membership publication has its own
    further checks inside execute_inner. -/
def requiredChecks : Command → List Check
  | .ApprovePeerPool => [.current, .admin, .control]
  | .ApproveTenant n => [.current, .admin, .control, .proposal n]
  | .PrepareTenant n => [.current, .admin, .control, .proposal n, .deadline]
  | .InitializeTenant n | .ActivateTenant n => [.current, .admin, .control, .resident n]
  | .Backup | .RotateDataKey | .RewrapKeys | .Status | .AddLearner | .ChangeMembership
  | .PublishMembership | .PublishDataMembership _ => [.current, .admin]

theorem prepare_is_exact (c : Command) : prepareCalls c = requiredChecks c := by
  cases c <;> rfl

/-- Checks execute in order and the first error returns immediately. -/
def attempted (passes : Check → Bool) : List Check → List Check
  | [] => []
  | c :: cs => c :: (if passes c then attempted passes cs else [])

theorem admin_denial_prevents_lookup (c : Command) (passes : Check → Bool)
    (currentOK : passes .current = true) (denied : passes .admin = false) :
    attempted passes (prepareCalls c) = [.current, .admin] := by
  rw [prepare_is_exact]
  cases c <;> simp [requiredChecks, attempted, currentOK, denied]

theorem control_denial_prevents_lookup (c : Command) (passes : Check → Bool)
    (requiresControl : .control ∈ requiredChecks c)
    (currentOK : passes .current = true) (adminOK : passes .admin = true)
    (denied : passes .control = false) :
    attempted passes (prepareCalls c) = [.current, .admin, .control] := by
  rw [prepare_is_exact]
  cases c <;> simp_all [requiredChecks, attempted]

theorem only_prepare_uses_enrollment_executor (c : Command) :
    usesEnrollmentExecutor c = true ↔ ∃ tenant, c = .PrepareTenant tenant := by
  cases c <;> simp [usesEnrollmentExecutor]

theorem acknowledgement_exact {ε α : Type} (c : Command) (data : Except ε α)
    (released : Except ε Unit) (v : α) :
    acknowledge c data released = .ok v ↔ data = .ok v ∧ released = .ok () := by
  cases data with
  | error e => cases released <;> simp [acknowledge, Except.mapError, Bind.bind, Except.bind]
  | ok val =>
    cases released with
    | error e => simp [acknowledge, Except.mapError, Bind.bind, Except.bind]
    | ok u => cases u; simp [acknowledge, Except.mapError, Bind.bind, Except.bind, Pure.pure, Except.pure]

theorem post_execution_encoding_failure {ε α : Type} (c : Command) (e : ε)
    (release : Except ε Unit) :
    acknowledge (α := α) c (.error e) release =
      .error (if c = .Status then .original e else .unknownOutcome) := by
  cases c <;> rfl

theorem post_execution_release_failure {ε α : Type} (c : Command) (v : α) (e : ε) :
    acknowledge c (.ok v) (.error e) =
      .error (if c = .Status then .original e else .unknownOutcome) := by
  cases c <;> rfl

end Kasumi.Management
