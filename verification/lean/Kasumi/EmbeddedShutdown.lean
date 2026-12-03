import Kasumi.EmbeddedShutdownSource

/-! Ordinary Database::shutdown after acquiring its serialized shutdown gate.
Events observe completed stages. A cancelled await is observed through a
finite prefix. Identity tokens represent DrainIssueRef::ptr_eq. The child
drains, atomics, joins, actual I/O and the gate are primitive effects. -/
namespace Kasumi.EmbeddedShutdown

structure Child where
  issues : List Nat
  retained : Bool

structure State where
  issues : List Nat
  retained : Bool
  completed : List Stage
  deriving DecidableEq

inductive Status where | success | completeWithIssues | retained
  deriving DecidableEq

def outcome (s : State) : Status :=
  if s.retained then .retained else if s.issues.isEmpty then .success else .completeWithIssues

def includeIssue (prior : List Nat) (x : Nat) := if x ∈ prior then prior else prior ++ [x]
def merge (prior issues : List Nat) := issues.foldl includeIssue prior

def witnessed : Stage → Bool
  | .sealMonitor | .monitorCheck | .proposals | .backups | .raft | .auditWorker |
    .auditPreparation | .applicationStore | .custodyStore => true
  | _ => false

def child (results : Stage → Child) (stage : Stage) : Child :=
  if witnessed stage then results stage else ⟨[],false⟩

def blocks (s : Stage) (ch : Child) : Bool := returnsEarly s && ch.retained

def step (results : Stage → Child) (s : State) (stage : Stage) : State :=
  let ch := child results stage
  let prevents := returnsEarly stage || stage == .applicationStore || stage == .custodyStore
  ⟨merge s.issues ch.issues,s.retained || (prevents && ch.retained),s.completed ++ [stage]⟩

def walk (results : Stage → Child) (s : State) : List Stage → State
  | [] => s
  | stage :: more =>
    let next := step results s stage
    if blocks stage (child results stage) then next else walk results next more

def schedule (detached : Bool) := stages.filter fun s => !(s == .custodyStore && detached)

def shutdown (results : Stage → Child) (detached : Bool) (previousIssues : List Nat) :=
  walk results ⟨previousIssues,false,[]⟩ (schedule detached)

private theorem merged (prior xs : List Nat) (x : Nat) : x ∈ merge prior xs ↔ x ∈ prior ∨ x ∈ xs := by
  induction xs generalizing prior with
  | nil => simp [merge]
  | cons a rest ih =>
    change x ∈ merge (includeIssue prior a) rest ↔ _
    rw [ih]
    by_cases h : a ∈ prior <;> simp [includeIssue,h] <;> grind

private theorem remember (results : Stage → Child) (s : State) (xs : List Stage) (i : Nat) (h : i ∈ s.issues) :
    i ∈ (walk results s xs).issues := by
  induction xs generalizing s with
  | nil => exact h
  | cons x xs ih =>
    have kept : i ∈ (step results s x).issues := (merged ..).2 (Or.inl h)
    simp only [walk]; split
    · exact kept
    · exact ih _ kept

/-- Each retry starts with the owner's report. Completed child issues survive
all future attempts, even when the new child results differ. -/
theorem retry_preserves (results retry : Stage → Child) (detached nextDetached : Bool) (old : List Nat) :
    ∀ i ∈ (shutdown results detached old).issues,
      i ∈ (shutdown retry nextDetached (shutdown results detached old).issues).issues := by
  intro i prior
  exact remember retry _ _ i prior

/-- The first retained producer or consensus group stops shutdown before
application sources, either store, the engine or cursors can be released. -/
theorem retained_guard (results : Stage → Child) (detached : Bool) (old : List Nat) :
    let p := [.sealAdmission,.wakeBackground,.sealMonitor,.monitorCheck]
    ((results .proposals).retained → (shutdown results detached old).completed = p ++ [.proposals]) ∧
    ((results .proposals).retained = false → (results .backups).retained →
      (shutdown results detached old).completed = p ++ [.proposals,.backups]) ∧
    ((results .proposals).retained = false → (results .backups).retained = false → (results .raft).retained →
      (shutdown results detached old).completed = p ++ [.proposals,.backups,.raft]) := by
  cases detached <;> simp [shutdown,schedule,stages,walk,blocks,child,witnessed,returnsEarly,step] <;> grind

private theorem full_walk (results : Stage → Child) (s : State) (xs : List Stage)
    (joins : ∀ x ∈ xs, blocks x (child results x) = false) :
    (walk results s xs).completed = s.completed ++ xs := by
  induction xs generalizing s with
  | nil => simp [walk]
  | cons t ts ih => simp [walk,joins t (List.mem_cons_self ..),ih _ (fun x hx => joins x (List.mem_cons_of_mem _ hx)),step]

/-- When the early joins complete, even a retained application store permits
the custody-store shutdown attempt and clearing cursors. The report still
distinguishes retained ownership from completed shutdown with errors. -/
theorem full_schedule (results : Stage → Child) (detached : Bool) (old : List Nat)
    (joins : ∀ t, returnsEarly t → (results t).retained = false) :
    (shutdown results detached old).completed = schedule detached := by
  have noStop (t : Stage) : blocks t (child results t) = false := by
    cases t <;> simp_all [blocks,child,witnessed,returnsEarly]
  simpa [shutdown] using full_walk results ⟨old,false,[]⟩ (schedule detached) (fun t _ => noStop t)

theorem retained_application (results : Stage → Child) (detached : Bool) (old : List Nat)
    (proposal : (results .proposals).retained = false) (backup : (results .backups).retained = false)
    (raft : (results .raft).retained = false) (app : (results .applicationStore).retained) :
    outcome (shutdown results detached old) = .retained := by
  cases detached <;> simp [shutdown,schedule,stages,walk,step,child,witnessed,returnsEarly,blocks,
    proposal,backup,raft,app,outcome]

end Kasumi.EmbeddedShutdown
