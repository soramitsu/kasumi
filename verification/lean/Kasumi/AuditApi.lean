import Kasumi.AuditApiExtracted
import Kasumi.GetTypes

/-! # Protected service and tenant audit observations

These decisions apply after the request has been decoded, authenticated,
authorized and admitted. The state passed to each metadata computation is the
snapshot read under its production lock/generation. For pruning, previously
retired object deletion can progress before any new retirement; the theorem
starts immediately after that cleanup. Object reads, digest/signature checks,
audited authorization, persistent transactions, encoding and final response
release remain fallible.
-/
namespace Kasumi.AuditApi
abbrev Code := Kasumi.Get.Code

structure Position (Extra : Type) where
  stream : String
  nextSequence : Nat
  hot : Nat
  archived : Nat
  segments : Nat
  draining : Bool
  /-- Rest of the captured retention position, including anchor(s) and head. -/
  extra : Extra

structure Budget where
  hot : Nat
  archive : Nat

structure Capacity (Link : Type) where
  hotBudget : Nat
  hot : Nat
  startsAt : Nat
  drainsTo : Nat
  draining : Bool
  archiveBudget : Nat
  archived : Nat
  segments : Nat
  backlogBytes : Nat
  maxSegment : Nat
  reserved : Nat
  pending : Option Link

def capacity (stream : Stream) (p : Position α) (b : Budget) (pending : Option β) : Capacity β :=
  ⟨b.hot,p.hot,starts b.hot,drains b.hot,p.draining,b.archive,p.archived,p.segments,
   backlog b.hot p.hot p.draining,maxSegmentBytes,reservation stream,pending⟩

structure Retirement where
  index : Nat
  sequence : Nat
  digest : String
  deletingFrom : Option Nat
  deriving DecidableEq, Repr

structure SecurityStatus (α : Type) where
  position : Position α
  budget : Budget
  archivedBytes : Nat
  segments : Nat
  draining : Bool
  persistenceFailed : Bool
  failureCount : Nat
  lastFailure : Option String
  hotTail : Option String
  retired : Option Retirement

def securityStatus (p : Position α) (b : Budget) (failed : Bool) (n : Nat)
    (last tail : Option String) (retired : Option Retirement) : SecurityStatus α :=
  ⟨p,b,p.archived,p.segments,p.draining,failed,n,last,tail,retired⟩

structure TenantStatus (α : Type) where
  tenant : String
  incarnation : String
  revision : Nat
  position : Position α
  budget : Budget
  hotTail : Option String

def tenantStatus (tenant incarnation : String) (rev : Nat) (p : Position α) (b : Budget)
    (lastEvent : Option β) (digest : β → Except Code String) : Except Code (TenantStatus α) :=
  match lastEvent with
  | none => .ok ⟨tenant,incarnation,rev,p,b,none⟩
  | some e => (digest e).map fun h => ⟨tenant,incarnation,rev,p,b,some h⟩

structure TenantCapacity (β : Type) where
  tenant : String
  incarnation : String
  revision : Nat
  stream : String
  value : Capacity β

def tenantCapacity (tenant incarnation : String) (rev : Nat) (p : Position α) (b : Budget)
    (pending : Option β) : TenantCapacity β :=
  ⟨tenant,incarnation,rev,p.stream,capacity .tenant p b pending⟩

theorem status_capacity_agree (p : Position α) (b : Budget) (failed : Bool) (n : Nat)
    (last tail : Option String) (retired : Option Retirement) (pending : Option β) :
    let status := securityStatus p b failed n last tail retired
    let cap := capacity .security p b pending
    status.archivedBytes = cap.archived ∧ status.segments = cap.segments ∧
    status.draining = cap.draining ∧ status.position.hot = cap.hot ∧ cap.pending = pending ∧
    cap.reserved = 67108864 ∧ cap.maxSegment = 8388608 := by
  simp [securityStatus, capacity, reservation, maxSegmentBytes]

theorem tenant_identity_tail (t i : String) (rev : Nat) (p : Position α) (b : Budget)
    (e : β) (digest : β → Except Code String) (hash : String) (h : digest e = .ok hash)
    (pending : Option γ) :
    tenantStatus t i rev p b (some e) digest = .ok ⟨t,i,rev,p,b,some hash⟩ ∧
    (tenantCapacity t i rev p b pending).stream = p.stream ∧
    (tenantCapacity t i rev p b pending).value.reserved = 134217728 := by
  simp [tenantStatus, h, Except.map, tenantCapacity, capacity, reservation]

theorem tenant_capacity_exact (t i : String) (rev : Nat) (p : Position α) (b : Budget)
    (pending : Option β) :
    let cap := tenantCapacity t i rev p b pending
    cap.tenant = t ∧ cap.incarnation = i ∧ cap.revision = rev ∧ cap.stream = p.stream ∧
    cap.value.hot = p.hot ∧ cap.value.archived = p.archived ∧ cap.value.pending = pending ∧
    cap.value.reserved = 134217728 := by
  simp [tenantCapacity,capacity,reservation]

theorem backlog_positive_iff (budget hot : Nat) (draining : Bool) :
    0 < backlog budget hot draining ↔
      (draining = true ∨ budget - budget/4 ≤ hot) ∧ budget/2 < hot := by
  simp [backlog, starts, drains]; split <;> simp_all <;> omega

inductive PruneDecision where
  | reject (e : Code)
  | already (retired : Retirement) (segments bytes archiveBytes : Nat)
  | verifyAndRetire (first pastLast : Nat)
  deriving Repr, DecidableEq

/-- `through` is the exclusive upper bound of the retire range. The engine
validates the supplied export, including a nonzero through_index, before
acquiring the prune lock. `already` does not require archive range reads. -/
def decidePrune (p : Position α) (retired : Option Retirement) (reqStream : String)
    (through : Nat) : PruneDecision :=
  if reqStream != p.stream then .reject .InvalidArgument
  else if through ≤ retired.elim 0 Retirement.index then
    match retired with
    | some r => .already r 0 0 p.archived
    | none => .reject .Unavailable
  else if p.segments ≤ through then .reject .InvalidArgument
  else .verifyAndRetire (retired.elim 0 Retirement.index) through

theorem completed_prefix_idempotent (p : Position α) (r : Retirement) (n : Nat)
    (past : n ≤ r.index) :
    decidePrune p (some r) p.stream n = .already r 0 0 p.archived := by
  simp [decidePrune, past]

theorem retirement_strictly_before_newest (p : Position α) (retired : Option Retirement)
    (stream : String) (through first last : Nat)
    (h : decidePrune p retired stream through = .verifyAndRetire first last) :
    stream = p.stream ∧ first = retired.elim 0 Retirement.index ∧ first < last ∧
    last = through ∧ through < p.segments := by
  cases retired <;> unfold decidePrune at h <;>
    repeat first | split at h | simp_all
  all_goals omega

/-- Values the successful retire transaction writes before deletion. The
anchor digest and first retained sequence must come from checked history. -/
def retirementCommit (first through firstSeq : Nat) (anchor : String) : Retirement :=
  ⟨through, firstSeq, anchor, some first⟩

theorem same_prefix_after_commit (p : Position α) (first through seq : Nat) (digest : String) :
    let r := retirementCommit first through seq digest
    decidePrune p (some r) p.stream through = .already r 0 0 p.archived := by
  apply completed_prefix_idempotent
  exact Nat.le_refl _

def verifyIndex (p : Position α) (stream : String) (index : Nat) : Bool :=
  stream == p.stream && index < p.segments

def exportRange (p : Position α) (stream : String) (through archived : Nat) : Bool :=
  stream == p.stream && through ≤ p.nextSequence && archived ≤ p.segments

def archivesCount (next through requested : Nat) := min requested (through-next)

theorem security_verify_index (p : Position α) (stream : String) (n : Nat) :
    verifyIndex p stream n = true ↔ stream = p.stream ∧ n < p.segments := by simp [verifyIndex]

theorem security_export_range (p : Position α) (stream : String) (n a : Nat) :
    exportRange p stream n a = true ↔ stream = p.stream ∧ n ≤ p.nextSequence ∧ a ≤ p.segments := by
  simp [exportRange, and_assoc]

theorem archive_page_stays_in_snapshot (next through requested : Nat) (inside : next ≤ through) :
    archivesCount next through requested ≤ requested ∧ next + archivesCount next through requested ≤ through := by
  simp [archivesCount]; omega

structure CursorScope where
  caller : String
  tenant : String
  incarnation : String
  stream : String
  epoch : Nat
  deriving DecidableEq

def tenantVerifyCursor (expected actual : CursorScope) (now expires through segments : Nat)
    (capturedHead currentHead : Option String) : Bool :=
  decide (expected = actual) && now < expires && through ≤ segments &&
    (through != segments || capturedHead == currentHead)

def tenantExportCursor (now expires : Nat) (ct ci stream : String) (through : Nat)
    (p : Position α) (tenant incarnation : String) : Bool :=
  now < expires && ct == tenant && ci == incarnation && stream == p.stream && through ≤ p.nextSequence

theorem tenant_verify_fence (expected actual : CursorScope) (now expires through segments : Nat)
    (captured current : Option String) :
    tenantVerifyCursor expected actual now expires through segments captured current = true ↔
    expected = actual ∧ now < expires ∧ through ≤ segments ∧ (through = segments → captured = current) := by
  by_cases h : through = segments <;> simp [tenantVerifyCursor, h, and_assoc]

theorem tenant_export_fence (now expires : Nat) (ct ci stream : String) (through : Nat)
    (p : Position α) (tenant incarnation : String) :
    tenantExportCursor now expires ct ci stream through p tenant incarnation = true ↔
      now < expires ∧ ct = tenant ∧ ci = incarnation ∧ stream = p.stream ∧ through ≤ p.nextSequence := by
  simp [tenantExportCursor, and_assoc]

end Kasumi.AuditApi
