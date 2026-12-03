import Kasumi.AdminWriteExtracted

/-! Projections of the ordinary ordered application path for the five native
administrative writes. The revision supplied by ordered publication is already
selected. State contains the affected application fields. Outer admission,
audit/revision records, durable publication and post-commit fences are separate
from this state projection. Arbitrary JSON codecs, policy/schema/source checks,
staging budgets and the storage-backed feed trimmer are explicit parameters. -/
namespace Kasumi.AdminWrite

abbrev Result := Except Code

def need (ok : Bool) (err : Code) : Result Unit :=
  if ok then .ok () else .error err

def next (epoch : UInt64) : Result UInt64 :=
  if epoch == 18446744073709551615 then .error .QuotaExceeded else .ok (epoch+1)

def validPolicy (p : Policy) (l : Limits) : Result Unit := do
  need (p.grants.length ≤ l.grants) .QuotaExceeded
  need (p.grants.any (fun g => g.collection.isNone && g.admin)) .InvalidArgument
  need (p.grants.all (fun g => Kasumi.Get.validName g.principal &&
    g.collection.all Kasumi.Get.validName && (g.admin || !g.otherActions.isEmpty))) .InvalidArgument

def tableAllowed (new old : Nat) := new ≤ 2^50 || new == old

def restorable (new old : Limits) :=
  tableAllowed new.snapshot old.snapshot && tableAllowed new.receipts old.receipts &&
    tableAllowed new.intents old.intents && tableAllowed new.bindings old.bindings

structure Checks where
  /-- Includes tenant/resource, Admin scope/grant and any ordered lifecycle gates. -/
  authorize : Option String → Result Unit
  /-- Validate the real definition, retained documents, index keys and unique indexes. -/
  validateCollection : Collection → Result Unit
  /-- max_collections and checked sum of encoded definitions against max_schema_bytes. -/
  metadataBudget : (String → Option Collection) → Limits → Result Unit
  validateLimits : Limits → Result Unit
  stagedBudget : State → Limits → Result Unit
  /-- Reads every retained live body size and rejects a size above the bound. -/
  documentSizes : State → Nat → Result Unit
  trimFeed : Nat → Limits → Result Nat

def prepare (new : Definition) (existing : Option Collection) (create : Bool) :
    Result Collection := do
  need (Kasumi.Get.validName new.name) .InvalidArgument
  need (!new.archivable || new.appendOnly) .InvalidArgument
  need (existing.all (fun c => c.definition.archivable == new.archivable)) .Forbidden
  need (existing.all (fun c => c.archived.isEmpty)) .Conflict
  need (!(create && existing.isSome)) .AlreadyExists
  need (create || existing.isSome) .NotFound
  need (existing.all (fun c => !c.definition.appendOnly || new.appendOnly)) .Forbidden
  return ⟨new, existing.elim 0 Collection.dataEpoch, existing.elim [] Collection.documents, [], 0⟩

def replaceAt (s : State) (c : Collection) (name : String) :=
  if name == c.definition.name then some c else s.collections name

def collectionChange (k : Checks) (s : State) (create : Bool) (d : Definition) :
    Result (State × Bool) := do
  k.authorize (some d.name)
  let c ← prepare d (s.collections d.name) create
  k.validateCollection c
  let cs := replaceAt s c
  k.metadataBudget cs s.limits
  let policy ← next s.policyEpoch
  let schema ← next s.schemaEpoch
  return ({s with policyEpoch := policy, schemaEpoch := schema, collections := cs}, true)

def limitsGuard (k : Checks) (s : State) (l : Limits) : Result Unit := do
  need (l.targetResolution == s.limits.targetResolution) .Forbidden
  k.validateLimits l
  need (restorable l s.limits) .InvalidArgument
  k.stagedBudget s l
  need (s.usage.schemaActivations ≤ l.schemaActivations && s.usage.retirement ≤ l.retirement) .QuotaExceeded
  validPolicy s.policy l
  k.metadataBudget s.collections l
  if l.documentBytes < s.limits.documentBytes then k.documentSizes s l.documentBytes
  need (!(exceeds s.usage l)) .QuotaExceeded

/-- The Bool records the changed-documents/index rebuilding flag returned by apply_operation. -/
def applyOp (k : Checks) (s : State) : Op → Result (State × Bool)
  | .create d => collectionChange k s true d
  | .replace d => collectionChange k s false d
  | .policy p => do
    k.authorize none
    validPolicy p s.limits
    let epoch ← next s.policyEpoch
    return ({s with policyEpoch := epoch, policy := p}, false)
  | .limits l => do
    k.authorize none
    limitsGuard k s l
    let epoch ← next s.policyEpoch
    let feed ← k.trimFeed s.feed l
    return ({s with policyEpoch := epoch, limits := l, feed := feed}, false)
  | .suspend value => do
    k.authorize none
    need (value || !s.pendingRestore) .AuditUnavailable
    let epoch ← next s.policyEpoch
    return ({s with policyEpoch := epoch, suspended := value}, false)

structure Receipt where
  revision : UInt64
  contract : String
  versions : List (String × UInt64)
  deriving DecidableEq, Repr

inductive Response where
  | ack (receipt : Receipt) | failed (code : Code)
  deriving DecidableEq, Repr

/-- The write already committed when NativeAdmin::apply tries the new response
fence. Both a failed acquisition and a failed release give UNKNOWN_OUTCOME. -/
def afterCommit (s : State) (rev : UInt64) (acquire release : Bool) : State × Response :=
  (s, if acquire && release then .ack ⟨rev,receiptContract,[]⟩ else .failed .UnknownOutcome)

/-- Source-checked request decoding and state-machine branch. Authentication,
routing, ordered submission and successful durable publication are premises of
using this projection. Rejected operations can still record audit/revision
metadata outside the projected application fields. -/
def command (d : Decode) (k : Checks) (s : State) (w : Wire) (rev : UInt64)
    (acquire release : Bool) : State × Response :=
  match (fromWire d w >>= applyOp k s) with
  | .error e => (s,.failed e)
  | .ok (state,_) => afterCommit state rev acquire release

private theorem bindOK {ε α β} (a : α) (k : α → Except ε β) :
    (Except.ok a >>= k) = k a := rfl
private theorem thenOK {ε α} (k : Except ε α) : (Except.ok () *> k) = k := rfl
private theorem mapOK {ε α β} (a : α) (k : α → β) :
    (k <$> (Except.ok a : Except ε α)) = .ok (k a) := rfl
private theorem bindErr {ε α β} (e : ε) (k : α → Except ε β) :
    (Except.error e >>= k) = .error e := rfl
private theorem thenErr {ε α} (e : ε) (k : Except ε α) :
    ((Except.error e : Except ε Unit) *> k) = .error e := rfl
attribute [local simp] bindOK thenOK mapOK bindErr thenErr

theorem blocked_resume (d : Decode) (k : Checks) (s : State) (rev : UInt64) (a r : Bool)
    (auth : k.authorize none = .ok ()) (pending : s.pendingRestore = true) :
    command d k s (.suspend false) rev a r = (s,.failed .AuditUnavailable) := by
  simp [command, fromWire, applyOp, pending, auth, need]

theorem suspend_exact (d : Decode) (k : Checks) (s : State) (rev n : UInt64) (v a r : Bool)
    (auth : k.authorize none = .ok ()) (guard : (v || !s.pendingRestore) = true)
    (epoch : next s.policyEpoch = .ok n) :
    command d k s (.suspend v) rev a r =
      afterCommit {s with suspended := v, policyEpoch := n} rev a r := by
  simp [command, fromWire, applyOp, epoch, guard, auth, need]

theorem policy_exact (d : Decode) (k : Checks) (s : State) (rev n : UInt64)
    (payload : ByteArray) (p : Policy) (a r : Bool) (decoded : d.policy payload = .ok p)
    (auth : k.authorize none = .ok ()) (valid : validPolicy p s.limits = .ok ())
    (epoch : next s.policyEpoch = .ok n) :
    command d k s (.policy payload) rev a r = afterCommit {s with policy := p, policyEpoch := n} rev a r := by
  simp [command, fromWire, decoded, applyOp, epoch, auth, valid, Except.map]

theorem limits_exact (d : Decode) (k : Checks) (s : State) (rev n : UInt64)
    (payload : ByteArray) (l : Limits) (a r : Bool) (decoded : d.limits payload = .ok l)
    (auth : k.authorize none = .ok ()) (valid : limitsGuard k s l = .ok ())
    (epoch : next s.policyEpoch = .ok n) (feed : Nat) (trim : k.trimFeed s.feed l = .ok feed) :
    command d k s (.limits payload) rev a r =
      afterCommit {s with limits := l, policyEpoch := n, feed := feed} rev a r := by
  simp [command, fromWire, decoded, applyOp, epoch, auth, valid, trim, Except.map]

theorem immutable_target_budget (k : Checks) (s : State) (l : Limits)
    (h : l.targetResolution ≠ s.limits.targetResolution) :
    limitsGuard k s l = .error .Forbidden := by simp [limitsGuard, need, h]

theorem metadata_change_exact (d : Decode) (k : Checks) (s : State) (rev np ns : UInt64)
    (payload : ByteArray) (new : Definition) (create a r : Bool) (collection : Collection)
    (dec : d.definition payload = .ok new) (auth : k.authorize (some new.name) = .ok ())
    (prepared : prepare new (s.collections new.name) create = .ok collection)
    (valid : k.validateCollection collection = .ok ())
    (budget : k.metadataBudget (replaceAt s collection) s.limits = .ok ())
    (policy : next s.policyEpoch = .ok np) (schema : next s.schemaEpoch = .ok ns) :
    command d k s (if create then .create payload else .replace payload) rev a r =
      afterCommit {s with collections := replaceAt s collection, policyEpoch := np, schemaEpoch := ns} rev a r := by
  cases create <;> simp_all [command, fromWire, applyOp, collectionChange, Except.map]

theorem prepared_preserves_documents (new : Definition) (old : Option Collection) (create : Bool)
    (c : Collection) (ok : prepare new old create = .ok c) :
    c.definition = new ∧ c.dataEpoch = old.elim 0 Collection.dataEpoch ∧
    c.documents = old.elim [] Collection.documents ∧ c.archived = [] ∧ c.archiveBytes = 0 := by
  unfold prepare need at ok
  repeat first | split at ok | simp_all
  all_goals cases ok <;> simp

/-- Every retained-state bound has an independent witness for quota refusal.
An absent lifecycle head consumes no retained intent budget. -/
theorem within_retained_limits (u : Usage) (l : Limits) :
    exceeds u l = false ↔
      u.documents ≤ l.documents ∧ u.logical ≤ l.logical ∧ u.receipts ≤ l.receipts ∧
      (∀ n ∈ u.intents, n ≤ l.intents) ∧ u.bindings ≤ l.bindings ∧
      u.archiveSegments ≤ l.archiveSegments ∧ u.auditHot ≤ l.auditHot ∧
      u.auditArchive ≤ l.auditArchive := by
  cases h : u.intents <;> simp [exceeds, h, and_assoc]

theorem no_policy_generation_wrap : next 18446744073709551615 = .error .QuotaExceeded := by rfl

theorem prepare_missing_replace (d : Definition) (name : Kasumi.Get.validName d.name = true)
    (eligible : (!d.archivable || d.appendOnly) = true) :
    prepare d none false = .error .NotFound := by simp [prepare, need, name, eligible]

theorem cannot_rebranch_history (d : Definition) (old : Collection) (create : Bool)
    (name : Kasumi.Get.validName d.name = true) (eligible : (!d.archivable || d.appendOnly) = true)
    (retention : old.definition.archivable = d.archivable) (archived : old.archived ≠ []) :
    prepare d (some old) create = .error .Conflict := by simp [prepare, need, name, eligible, retention, archived]

theorem other_collection_unchanged (s : State) (c : Collection) (n : String)
    (h : n ≠ c.definition.name) : replaceAt s c n = s.collections n := by simp [replaceAt, h]

theorem acknowledgement (state : State) (rev : UInt64) (acquire release : Bool) :
    (afterCommit state rev acquire release).1 = state ∧
    ((afterCommit state rev acquire release).2 = .ack ⟨rev,"kasumi.write-receipt.v1",[]⟩ ↔
      acquire = true ∧ release = true) ∧
    ((afterCommit state rev acquire release).2 = .failed .UnknownOutcome ↔
      acquire = false ∨ release = false) := by
  cases acquire <;> cases release <;> simp [afterCommit, receiptContract]

end Kasumi.AdminWrite
