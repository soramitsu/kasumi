import Kasumi.Get

/-! Ownership projection of the embedded Database::get_shared operation. Tokens
identify concrete owners, admission reservations and history caches. Arc clone
and drop obey their standard-library ownership contract. -/
namespace Kasumi.SharedGet
open Kasumi.Get

inductive Source (O H C : Type) where
  | stored (existingOwner : O)
  | other (history : H) (charge : C)
  deriving DecidableEq

structure Handle (D O H C : Type) where
  document : Doc D
  owner : Source O H C

structure Materialize (D O H C : Type) where
  source : Doc D → Source O H C
  retainStored : Doc D → Except Code Unit
  retainOther : Doc D → Except Code Unit

def shared (m : Materialize D O H C) (doc : Doc D) : Except Code (Handle D O H C) :=
  match m.source doc with
  | .stored owner => (m.retainStored doc).map fun _ => ⟨doc,.stored owner⟩
  | .other history charge => (m.retainOther doc).map fun _ => ⟨doc,.other history charge⟩

/-- The engine rechecks credential liveness on a successful point read.
Recording a denial may set an audit flag but preserves the error code. -/
def audit (live : Except Code Unit) : Except Code V → Except Code V
  | .error e => .error e
  | .ok v => live.map fun _ => v

/-- The producer owns the registered point until the release check. Failed
materialization or release prevents handoff. Registry access is unnecessary
for an already acquired embedded Database. -/
def get (engine : Engine D) (q : Input) (m : Materialize D O H C)
    (live : Except Code Unit) : Except Code (Option (Handle D O H C)) :=
  audit live (do
    engine.access
    engine.authorizeBefore q.collection
    engine.admittedBarrier
    engine.authorizeAfter q.collection
    let some c := engine.collections q.collection | throw .NotFound
    let selection ← Get.selectPoint c q.id
    let doc ← Get.fetch engine q.collection q.id selection
    let owned ← match doc with
      | none => pure none
      | some d => (shared m d).map some
    engine.release q.collection c.revision (engine.strict || c.strict)
    return owned)

structure Gates (e : Engine D) (q : Input) : Prop where
  access : e.access = .ok ()
  before : e.authorizeBefore q.collection = .ok ()
  barrier : e.admittedBarrier = .ok ()
  after : e.authorizeAfter q.collection = .ok ()

theorem materialized (e : Engine D) (q : Input) (m : Materialize D O H C) (gates : Gates e q)
    (c : Collection D) (found : e.collections q.collection = some c) (p : Point D)
    (point : Get.selectPoint c q.id = .ok p) (d : Doc D) (read : Get.fetch e q.collection q.id p = .ok (some d))
    (grant : match m.source d with | .stored _ => m.retainStored d = .ok () | .other .. => m.retainOther d = .ok ())
    (release : e.release q.collection c.revision (e.strict || c.strict) = .ok ())
    (live : Except Code Unit) :
    get e q m live = live.map (fun _ => some ⟨d,m.source d⟩) := by
  have result : shared m d = .ok ⟨d,m.source d⟩ := by
    cases h : m.source d <;> simp [h] at grant <;> simp [shared,h,grant,Except.map]
  simp [get,audit,gates.access,gates.before,gates.barrier,gates.after,found,point,read,result,release,
    Bind.bind,Except.bind,Pure.pure,Except.pure,Except.map]

theorem directory_miss (e : Engine D) (q : Input) (m : Materialize D O H C) (gates : Gates e q)
    (c : Collection D) (found : e.collections q.collection = some c)
    (missing : c.pinned q.id = .ok (some .missing))
    (live : Except Code Unit) :
    get e q m live = audit live ((e.release q.collection c.revision (e.strict || c.strict)).map (fun _ => none)) := by
  cases h : e.release q.collection c.revision (e.strict || c.strict) <;>
    simp [get,audit,gates.access,gates.before,gates.barrier,gates.after,found,Get.selectPoint,missing,Get.fetch,h,
      Bind.bind,Except.bind,Pure.pure,Except.pure,Except.map]

/-- Projection of Arc ownership for one public handle lineage. The number of
live copies includes the original. The last drop relinquishes its owner. -/
inductive Action where | clone | drop
def handles (a : Action) : Nat → Nat
  | 0 => 0
  | n+1 => match a with | .clone => n+2 | .drop => n

def custody (owner : O) (n : Nat) : Option O := if n = 0 then none else some owner

theorem last_drop (h : Handle D O H C) (n : Nat) :
    custody h.owner (handles .drop (n+1)) = if n = 0 then none else some h.owner := rfl

theorem any_clone (h : Handle D O H C) (n : Nat) :
    custody h.owner (handles .clone (n+1)) = some h.owner := by rfl

end Kasumi.SharedGet
