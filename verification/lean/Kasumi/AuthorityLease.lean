import Kasumi.AuthorityLeaseSource
import Std

/-! Independent authority lease discovery and acquisition. Each state sample
describes the rows read under the Rust backend lock for the requested tenant
and incarnation. Digesting, signing, encoding, credential validity, consensus
barriers and the installed key set are external effects. -/
namespace Kasumi.AuthorityLease

abbrev Id := BitVec 128
structure Node where
  nodeId : UInt64
  verifierInstallation : Id
  verifierNode : UInt64
  principal : String
  certificate : String
  deriving DecidableEq, Repr

inductive Purpose where | serving | restore deriving DecidableEq, Repr
structure Discovery where
  tenant : String
  incarnation : Id
  node : Node
  purpose : Purpose
  deriving DecidableEq, Repr

structure Request where
  discovery : Discovery
  epoch : UInt64
  manifestDigest : String
  bootId : Id
  attemptId : Id
  deriving DecidableEq, Repr

structure Material (C : Type) where
  activationDigest : String
  checkpoint : Option C

structure Preparation (C : Type) where
  source : Id
  epoch : UInt64
  nodes : List Node
  receiptDigest : String
  checkpoint : C

inductive PreviousOutcome where
  | enrolled (commandIncarnation accepted : Id) (epoch : UInt64) (nodes : List Node)
  | activated (target : Id) (epoch : UInt64) (nodes : List Node)
  | other

structure Previous where
  tenant : String
  incarnation : Id
  epoch : UInt64
  outcome : PreviousOutcome

inductive Fence where | exact (incarnation : Id) (epoch : UInt64) | other deriving DecidableEq

structure State (C : Type) where
  tenantEnrolled : Bool
  stopped : Bool
  incarnation : Id
  epoch : UInt64
  revision : UInt64
  nodes : List Node
  fence : Option Fence
  material : Material C
  preparation : Option (Preparation C)
  previous : Option Previous

def superseded (s : State C) (q : Discovery) : Bool :=
  s.incarnation != q.incarnation && s.previous.any fun p =>
    p.tenant == q.tenant && p.incarnation == q.incarnation && p.epoch < s.epoch &&
    match p.outcome with
    | .enrolled requested accepted epoch nodes =>
      requested == q.incarnation && accepted == requested && epoch == p.epoch && nodes.contains q.node
    | .activated target epoch nodes => target == q.incarnation && epoch == p.epoch && nodes.contains q.node
    | .other => false

def serving (s : State C) (q : Discovery) : Bool :=
  s.fence.isNone && s.incarnation == q.incarnation && s.nodes.contains q.node

def prepared (s : State C) (p : Preparation C) (q : Discovery) : Bool :=
  s.incarnation == p.source && s.epoch == p.epoch && p.nodes.contains q.node

inductive Observation where | serving (epoch : UInt64) | fenced deriving Repr, DecidableEq

def discover (s : State C) (q : Discovery) : Option Observation := do
  guard (s.tenantEnrolled && !s.stopped)
  match q.purpose with
  | .serving =>
    if (s.incarnation == q.incarnation && s.nodes.contains q.node &&
        s.fence == some (.exact q.incarnation s.epoch)) || superseded s q then return .fenced
    guard (serving s q)
    pure (.serving s.epoch)
  | .restore =>
    let p ← s.preparation
    guard (prepared s p q && p.epoch < (2^64 - 1 : UInt64))
    pure (.serving (p.epoch + 1))

def leaseView (s : State C) (r : Request) : Option (Material C) := do
  guard (s.tenantEnrolled && !s.stopped)
  match r.discovery.purpose with
  | .serving =>
    guard (serving s r.discovery && s.epoch == r.epoch)
    pure s.material
  | .restore =>
    let p ← s.preparation
    guard (prepared s p r.discovery && r.epoch == p.epoch + 1)
    pure ⟨p.receiptDigest, some p.checkpoint⟩

structure Session where
  authenticated : Bool
  requestValid : Bool
  tenantHashPrefix : UInt16
  partitions : UInt16
  partition : UInt16
  authorityId : Id
  credentialBound : Bool
  credentialTenant : String
  installationTenant : String
  readScope : Bool
  principal : String
  certificate : Option String
  manifestDigest : String
  maxLease : UInt64
  now : UInt64
  expires : Option UInt64

def bound (x : Session) (q : Discovery) : Bool :=
  x.authenticated && x.requestValid && (x.tenantHashPrefix &&& (x.partitions - 1)) == x.partition &&
    x.credentialBound && x.credentialTenant == x.installationTenant && x.readScope &&
    x.principal == q.node.principal && x.certificate == some q.node.certificate

structure Execution (C : Type) where
  first : State C
  term : UInt64
  /-- Service barrier and three calls to AuthorityResponseFence.check (one
      before returning from the service and one at each adapter release). -/
  repeatedTerm : UInt64
  fence : Fin 3 → State C
  fenceTerm : Fin 3 → UInt64
  /-- Remaining permit, key, barrier, credential, ready-state and codec operations. -/
  effectsOK : Bool

def acquire (x : Session) (e : Execution C) (r : Request) : Option (Claims Request C) := do
  guard (bound x r.discovery && r.manifestDigest == x.manifestDigest)
  let m ← leaseView e.first r
  let exp ← x.expires
  guard (x.now < exp)
  let claim : Claims Request C :=
    ⟨r, x.authorityId, x.partition, e.term, e.first.revision, x.maxLease,
     min x.maxLease (exp - x.now), m.activationDigest, m.checkpoint⟩
  guard (e.effectsOK && e.term == e.repeatedTerm &&
    (List.finRange 3).all (fun i => e.fenceTerm i == e.term && (leaseView (e.fence i) r).isSome))
  pure claim

/-- The opted-in client can receive an authenticated permanent fence. Only a
serving observation constructs a lease-view request for subsequent rechecks. -/
def discoveryReply (x : Session) (e : Execution C) (q : Discovery) (observeFence : Bool)
    (boot attempt : Id) : Option Observation := do
  guard (bound x q)
  let o ← discover e.first q
  guard (e.effectsOK && e.term == e.repeatedTerm && (List.finRange 3).all (fun i => e.fenceTerm i == e.term))
  match o with
  | .fenced => guard observeFence; pure .fenced
  | .serving epoch =>
    let r : Request := ⟨q, epoch, x.manifestDigest, boot, attempt⟩
    guard ((List.finRange 3).all fun i => (leaseView (e.fence i) r).isSome)
    pure (.serving epoch)

private theorem guard_ok (p : Prop) [Decidable p] (k : Unit → Option α) (a : α) :
    (guard p : Option Unit).bind k = some a ↔ p ∧ k () = some a := by
  by_cases h : p <;> simp [guard, h, failure, Alternative.failure]

theorem issued_exact (x : Session) (e : Execution C) (r : Request) (claims : Claims Request C) :
    acquire x e r = some claims ↔
    bound x r.discovery ∧ r.manifestDigest = x.manifestDigest ∧
    ∃ m exp, leaseView e.first r = some m ∧ x.expires = some exp ∧ x.now < exp ∧
      e.effectsOK ∧ e.term = e.repeatedTerm ∧
      (∀ i, e.fenceTerm i = e.term ∧ (leaseView (e.fence i) r).isSome = true) ∧
      claims = ⟨r, x.authorityId, x.partition, e.term, e.first.revision, x.maxLease,
        min x.maxLease (exp - x.now), m.activationDigest, m.checkpoint⟩ := by
  cases v : leaseView e.first r with
  | none => simp [acquire, v]
  | some m =>
    cases t : x.expires with
    | none => simp [acquire, v, t]
    | some exp => simp [acquire, v, t, guard_ok, and_assoc] <;> grind

theorem issued_lifetime (x : Session) (e : Execution C) (r : Request) (claims : Claims Request C)
    (issued : acquire x e r = some claims) :
    claims.request = r ∧ claims.credential_lifetime_ms ≤ claims.lifetime_ms ∧
    ∃ exp, x.expires = some exp ∧ x.now < exp ∧ claims.credential_lifetime_ms ≤ exp - x.now := by
  obtain ⟨_,_,m,exp,_,he,gt,_,_,_,rfl⟩ := (issued_exact x e r claims).mp issued
  exact ⟨rfl, Std.min_le_left, exp, he, gt, Std.min_le_right⟩

theorem serving_fence_iff (s : State C) (q : Discovery) (purpose : q.purpose = .serving) :
    discover s q = some .fenced ↔ s.tenantEnrolled ∧ s.stopped = false ∧
    ((s.incarnation = q.incarnation ∧ q.node ∈ s.nodes ∧ s.fence = some (.exact q.incarnation s.epoch))
        ∨ superseded s q = true) := by
  simp [discover, purpose, guard_ok, and_assoc]
  grind

theorem discovery_fenced (x : Session) (e : Execution C) (q : Discovery) (opt : Bool) (boot attempt : Id)
    (stored : discover e.first q = some .fenced) :
    discoveryReply x e q opt boot attempt = some .fenced ↔
      bound x q ∧ e.effectsOK ∧ e.term = e.repeatedTerm ∧ (∀ i, e.fenceTerm i = e.term) ∧ opt := by
  simp [discoveryReply, guard_ok, stored, and_assoc]

theorem stopped_target (s : State C) (r : Request) (hs : s.stopped = true) :
    discover s r.discovery = none ∧ leaseView s r = none := by
  simp [discover, leaseView, hs, guard, failure, Alternative.failure]

end Kasumi.AuthorityLease
