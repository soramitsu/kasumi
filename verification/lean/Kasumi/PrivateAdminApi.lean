import Kasumi.PrivateAdminApiExtracted
import Kasumi.PrivateAdminApiRetirement
import Kasumi.GetTypes

/-! Private administrative APIs. Each observable release starts after its
preceding fallible prerequisites. Equality-only fields use natural-number
representatives for the Rust equality classes. The lock, generation identity,
quorum, digest, signature, serialization and physical-store operations are
inputs. The retirement transitions describe the replicated logical records
after request validation, including the final validations before publication. -/
namespace Kasumi.PrivateAdminApi
abbrev Code := Kasumi.Get.Code

theorem private_routes :
    route "ReadDataMemberCatalog" = some (.catalog,"DataMemberCatalogRead") ∧
    route "ReadBackupInventory" = some (.control,"BackupInventoryCommand") ∧
    route "ExchangeBackupBinding" = some (.control,"RemoteBackupCommand") ∧
    route "ConfirmBackupSource" = some (.source,"RemoteBackupChallenge") ∧
    route "ReadKeyRetention" = some (.database,"ReadKeyRetentionRequest") ∧
    route "RetireKeyVersions" = some (.database,"RetireKeyVersionsRequest") ∧
    route "AbortKeyRetirement" = some (.database,"RetireKeyVersionsRequest") ∧
    route "KeyRetirementStatus" = some (.database,"KeyRetirementStatusRequest") := by decide

structure Authority where
  field : AuthorityField → Nat
  committed : Nat

def sameAuthority (before after : Authority) : Bool :=
  sameFields before.field after.field && before.committed ≤ after.committed

theorem authority_stable (a b : Authority) :
    sameAuthority a b = true ↔ (∀ f, a.field f = b.field f) ∧ a.committed ≤ b.committed := by
  simp [sameAuthority, sameFields]
  intro _
  constructor
  · intro _ f
    cases f <;> grind
  · intro h
    simp [h]

structure Catalog where
  field : CatalogField → Nat
  applied : Nat

/-- The staged JSON was sized first. Audit, liveness, repeated membership read
and storage-access checks and both grant checks must also have succeeded. -/
def catalogRelease (a b : Catalog) (size : Nat) (sameDatabase : Bool)
    (bytes : α) : Except Code α :=
  if size > maxCatalogBytes then .error .ResourceExhausted
  else if !(sameCatalog a.field b.field) || b.applied < a.applied then .error .Unavailable
  else if !sameDatabase then .error .Unavailable else .ok bytes

theorem catalog_release_iff (a b : Catalog) (n : Nat) (db : Bool) (bytes : α) :
    catalogRelease a b n db bytes = .ok bytes ↔
    n ≤ maxCatalogBytes ∧ (∀ f, a.field f = b.field f) ∧ a.applied ≤ b.applied ∧ db = true := by
  simp [catalogRelease, sameCatalog]
  split <;> rename_i h
  · simp [Nat.not_le_of_lt h]
  · have le := Nat.le_of_not_gt h
    split
    · rename_i bad
      simp [le]
      intro fields index
      simp [fields, Nat.not_lt_of_ge index] at bad
    · rename_i good
      simp only [not_or, Nat.not_lt] at good
      cases db <;> simp [*]
      intro f
      cases f <;> grind

structure Binding where
  tenant : String
  incarnation : String
  payload : Nat
  deriving DecidableEq

/-- Release following query by the original session and second confirmation.
The engine performs a final authorization after these content checks. -/
def bindingRelease (writeAction : Bool) (original fresh : Authority)
    (epoch currentEpoch routeVersion currentVersion : Nat) (tenant incarnation : String)
    (restore : Option String) (entry : Option Binding) : Except Code (Option Binding) :=
  if epoch != currentEpoch || routeVersion != currentVersion || !sameAuthority original fresh ||
      entry.any (fun x => x.tenant != tenant ||
        (x.incarnation != incarnation && restore != some x.incarnation)) then .error .Conflict
  else if writeAction && entry.isNone then .error .Conflict else .ok entry

theorem binding_write_never_returns_missing (original fresh : Authority) (e e' v v' : Nat)
    (tenant incarnation : String) (restore : Option String) :
    bindingRelease true original fresh e e' v v' tenant incarnation restore none = .error .Conflict := by
  unfold bindingRelease
  split <;> rfl

theorem binding_observed_for_owner (original fresh : Authority) (e e' v v' : Nat)
    (tenant incarnation : String) (restore : Option String) (entry : Binding) (writeAction : Bool)
    (ok : bindingRelease writeAction original fresh e e' v v' tenant incarnation restore (some entry) =
      .ok (some entry)) :
    entry.tenant = tenant ∧ (entry.incarnation = incarnation ∨ restore = some entry.incarnation) ∧
    e = e' ∧ v = v' ∧ sameAuthority original fresh := by
  unfold bindingRelease at ok
  split at ok <;> simp_all
  grind

structure InventoryPage (α β : Type) where
  bindingCount : Nat
  nonce : String
  selection : String
  record : Option α
  next : Option β

/-- The selection commits to the requested tenant, Control generation and
binding head, route, quorum and original source observation. -/
def inventoryRelease (expected : Option String) (selection nonce : String) (count : Nat)
    (first last : Authority) (route finalRoute : Nat) (sameGeneration : Bool)
    (record : Option α) (next : Option β) : Except Code (InventoryPage α β) :=
  if expected.any (· != selection) then .error .Conflict
  else if !sameAuthority first last || route != finalRoute || !sameGeneration then .error .Conflict
  else .ok ⟨count,nonce,selection,record,next⟩

theorem inventory_page_pinned (first last : Authority) (route finalRoute count : Nat)
    (sameGeneration : Bool) (expected : Option String) (selection nonce : String)
    (record : Option α) (next : Option β) (p : InventoryPage α β)
    (ok : inventoryRelease expected selection nonce count first last route finalRoute sameGeneration
      record next = .ok p) :
    (∀ s ∈ expected, s = selection) ∧ sameAuthority first last ∧ route = finalRoute ∧
    sameGeneration ∧ p.nonce = nonce ∧ p.selection = selection ∧ p.bindingCount = count ∧
    p.record = record ∧ p.next = next := by
  unfold inventoryRelease at ok
  split at ok <;> simp_all
  split at ok <;> simp_all
  subst p
  cases expected <;> simp_all

/-- After live Control capability validation, the callback requires the exact
principal, singleton read scope, enrolled peer pin and a pending nonce.
After binding the challenge to that source it rechecks authorization and the
returned writer certificate; release additionally checks liveness and quorum. -/
def sourceAccess (tenant control principal callback : String) (scopes : List Nat)
    (readAction : Nat) (peerPins : List String) (peer : String) : Bool :=
  tenant == control && principal == callback && scopes.length == 1 &&
    scopes.contains readAction && peerPins.contains peer

def confirmation (gateBefore gateAfter : Bool) (pending : Option α)
    (confirm : α → Except Code (String × β)) (writerPin : String) (release : Except Code Unit) :
    Except Code β :=
  if !gateBefore then .error .Forbidden else
  match pending with
  | none => .error .Forbidden
  | some capability =>
    match confirm capability with
    | .error e => .error e
    | .ok (pin, observed) =>
      if !gateAfter || pin != writerPin then .error .Forbidden
      else match release with | .error e => .error e | .ok () => .ok observed

theorem callback_observation_issued_by_pending (first last : Bool) (pending : Option α)
    (check : α → Except Code (String × β)) (pin : String) (release : Except Code Unit)
    (out : β) (h : confirmation first last pending check pin release = .ok out) :
    first ∧ last ∧ release = .ok () ∧ ∃ c, pending = some c ∧ check c = .ok (pin,out) := by
  cases first <;> simp [confirmation] at h
  cases pending with
  | none => contradiction
  | some c =>
    cases hc : check c with
    | error e => simp [hc] at h
    | ok entry =>
      obtain ⟨actual,val⟩ := entry
      simp [hc] at h
      split at h <;> simp_all
      cases release <;> simp_all

theorem source_access_requires_single_read (t ct p cp : String) (scopes : List Nat)
    (read : Nat) (pins : List String) (peer : String)
    (h : sourceAccess t ct p cp scopes read pins peer) :
    t = ct ∧ p = cp ∧ scopes = [read] ∧ peer ∈ pins := by
  simp [sourceAccess] at h
  cases scopes with
  | nil => simp at h
  | cons x xs => cases xs <;> simp_all

structure RetentionCursor where
  inventory : String
  membership : Nat
  revision : Nat
  deriving DecidableEq

def coverageRevision (current : RetentionCursor) (cursor : Option RetentionCursor) : Except Code Nat :=
  match cursor with
  | none => .ok current.revision
  | some c =>
    if c.inventory != current.inventory || c.membership != current.membership || c.revision > current.revision
    then .error .CursorExpired else .ok c.revision

theorem continuation_iff_inventory_pinned (current issued : RetentionCursor) :
    coverageRevision current (some issued) = .ok issued.revision ↔
    issued.inventory = current.inventory ∧ issued.membership = current.membership ∧
    issued.revision ≤ current.revision := by
  simp [coverageRevision,and_assoc]

inductive Coverage where
  | complete (rev membership : Nat) (digest : String)
  | incomplete (rev membership : Nat) (missing : List String) (truncated : Bool)
  deriving DecidableEq

/-- Completion is computed from the entire observed dependency set, independently
of the selected entries. Read auditing may advance the application revision. -/
def readCoverage (current : RetentionCursor) (cursor : Option RetentionCursor)
    (digest : String) (missing : List String) (truncated : Bool) : Except Code Coverage :=
  match coverageRevision current cursor with
  | .error e => .error e
  | .ok rev => if missing.isEmpty then .ok (.complete rev current.membership digest)
    else .ok (.incomplete rev current.membership missing truncated)

theorem complete_coverage_exactly_when_dependencies_reported (current : RetentionCursor)
    (cursor : Option RetentionCursor) (digest : String) (missing : List String) (truncated : Bool)
    (rev : Nat) : readCoverage current cursor digest missing truncated =
      .ok (.complete rev current.membership digest) ↔
      coverageRevision current cursor = .ok rev ∧ missing = [] := by
  cases h : coverageRevision current cursor <;> cases missing <;> simp [readCoverage,h]

/-- Paid result size, native group liveness at final release. Authentication,
scope admission, page validation, audit and storage access have succeeded. -/
def releaseRead (encoded : Nat) (leader : Option Nat) (node observedTerm currentTerm
    observedMembership currentMembership : Nat) (page : α) : Except Code α :=
  if encoded > maxRetentionBytes then .error .ResourceExhausted
  else if leader != some node || currentTerm != observedTerm || observedMembership != currentMembership
    then .error .Unavailable else .ok page

theorem released_inventory_bounded_and_current (size : Nat) (leader : Option Nat)
    (node t t' m m' : Nat) (page : α) (h : releaseRead size leader node t t' m m' page = .ok page) :
    size ≤ maxRetentionBytes ∧ leader = some node ∧ t' = t ∧ m = m' := by
  unfold releaseRead at h
  split at h <;> simp_all

end Kasumi.PrivateAdminApi
