import Kasumi.AdminWriteExchangeBounds
import Kasumi.AdminExchange
import Kasumi.TonicDispatch

/-! Four native administrative JSON writes after the operator's file has passed
typed JSON validation. We follow the generated client and mounted server on the
ordinary nonretired path. Tenant routing, request-ID and lifecycle checks, quota
reservations, ordered publication and audit/storage operations are external.
The response observation is kasumi-client's write-receipt decoder, as used by
kasumictl before rendering the successful JSON. -/
namespace Kasumi.AdminWriteExchange
open AdminWrite (State Checks Decode Code Policy Collection Definition Limits)
open RequestWire (Bytes)
open AdminExchange (Subject Received)

def wire (b : Bytes) : Method → AdminWrite.Wire
  | .create => .create ⟨b.toArray⟩
  | .replace => .replace ⟨b.toArray⟩
  | .policy => .policy ⟨b.toArray⟩
  | .limits => .limits ⟨b.toArray⟩

def target : AdminWrite.Op → Option String
  | .create d | .replace d => some d.name
  | _ => none

def permits (c : Subject) (p : Policy) (name : Option String) : Bool :=
  c.adminScope && p.grants.any (fun g => g.principal == c.principal && g.admin &&
    (g.collection.isNone || g.collection == name))

def ordered (c : Subject) (s : State) (scope : Option String) : Except Code Unit := do
  match Admission.check c.tenant c.requestedTenant c.incarnation c.commandTime c.identity with
  | .expired | .wrongResource => throw .Unauthorized
  | .forbidden => throw .Forbidden
  | .allow => AdminWrite.need (permits c s.policy scope) .Forbidden

structure Call where
  decode : Decode
  checks : Checks
  subject : Subject
  revision : UInt64
  fenceAcquired : Bool
  fenceReleased : Bool

def attempt (w : Call) (s : State) (m : Method) (b : Bytes) : Except Code (State × Bool) := do
  let op ← AdminWrite.fromWire w.decode (wire b m)
  AdminWrite.need (permits w.subject w.subject.before (target op)) .Forbidden
  AdminWrite.applyOp {w.checks with authorize := ordered w.subject s} s op

def result (w : Call) (s : State) (m : Method) (b : Bytes) :
    State × Except AdminExchange.Issue ResponseWire.WriteReceipt :=
  match attempt w s m b with
  | .error e => (s,.error (.status e))
  | .ok (fresh,_) =>
    let committed := AdminWrite.afterCommit fresh w.revision w.fenceAcquired w.fenceReleased
    (committed.1, AdminExchange.outcome committed.2)

/-- The selected state is paired with the actual framed reply from the same
invocation. A refused request frame cannot reach the state transition. -/
def serve (w : Call) (s : State) (m : Method) (delivered : Bool) (frame : Bytes) :
    State × Received :=
  match (RequestWire.unframe maxRequest frame).bind (RequestWire.decode .bytes) with
  | none => (s, AdminExchange.client delivered (.error .request))
  | some arg =>
    let change := result w s m arg
    let response := match change.2 with
      | .error issue => .error (.handler issue)
      | .ok r => .ok (RequestWire.frame ((ResponseWire.codec .WriteReceipt).enc r))
    (change.1, AdminExchange.client delivered (ApiExchange.receive .WriteReceipt maxResponse response))

def methods := [Method.create,.replace,.policy,.limits]
def selected (sig : Native.Signature) := methods.find? (fun m => (site m).rpc == sig)

def path (m : Method) := (TonicDispatch.pathFor (site m).rpc).getD ""

def exchange (w : Call) (s : State) (m : Method) (delivered : Bool)
    (placement : Native.Placement) (auth : ApiEntry.Auth) (hs : List Bytes)
    (lengths : List (Option UInt64)) (bytes : Bytes) :=
  ApiEntry.native auth (path m) hs lengths (fun _ =>
    (TonicDispatch.methodAt placement .admin (path m)).bind (fun sig =>
      (selected sig).map (fun server =>
        serve w s server delivered (RequestWire.frame (RequestWire.encode .bytes bytes)))))

/-- All four CLI call sites use the declared request field. The pair of
generated Tonic dispatch tables then selects that specific trait method. -/
theorem registered (m : Method) :
    ((site m).rpc,path m) ∈ ApiEntry.paths ∧ selected (site m).rpc = some m ∧
    ((site m).rpc,.bytes,[(site m).jsonField]) ∈ RequestWire.descriptors ∧
    ((site m).rpc,.WriteReceipt,["revision","contract","versions"]) ∈ ResponseWire.descriptors := by
  cases m <;> decide

structure AdmissionOK (m : Method) (b : Bytes) (auth : ApiEntry.Auth) (hs : List Bytes)
    (lengths : List (Option UInt64)) : Prop where
  bearer : ApiEntry.authenticate auth (ApiEntry.mode (path m)) hs = .ok ()
  declared : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (path m)) = false
  payload : (RequestWire.encode .bytes b).length ≤ maxRequest

/-- Consequence for the operator when the ordered transaction has applied.
Either failed release fence conceals the receipt as UNKNOWN_OUTCOME. -/
def observed (w : Call) (delivered : Bool) : Received :=
  if !delivered then .lost else
    if w.fenceAcquired && w.fenceReleased then .receipt ⟨w.revision,[]⟩
    else .exchangeError (.handler (.status .UnknownOutcome))

private theorem dispatch (w : Call) (s : State) (m : Method) (delivered : Bool)
    (placement : Native.Placement) (auth : ApiEntry.Auth) (hs : List Bytes)
    (lengths : List (Option UInt64)) (b : Bytes)
    (bearer : ApiEntry.authenticate auth (ApiEntry.mode (path m)) hs = .ok ())
    (declared : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (path m)) = false) :
    exchange w s m delivered placement auth hs lengths b =
      .dispatched (some (serve w s m delivered (RequestWire.frame (RequestWire.encode .bytes b)))) := by
  have h := TonicDispatch.registered_method (site m).rpc (path m) placement .admin (registered m).1
    (by cases m <;> rfl)
  simp [exchange,ApiEntry.native,bearer,declared,h,(registered m).2.1]

private theorem committed (w : Call) (s fresh : State) (m : Method) (delivered rebuild : Bool)
    (placement : Native.Placement) (auth : ApiEntry.Auth) (hs : List Bytes)
    (lengths : List (Option UInt64)) (b : Bytes) (adm : AdmissionOK m b auth hs lengths)
    (rev : w.revision ≠ 0) (applied : attempt w s m b = .ok (fresh,rebuild)) :
    exchange w s m delivered placement auth hs lengths b = .dispatched (some (fresh,observed w delivered)) := by
  have input := adm.payload
  have bound : (RequestWire.encode .bytes b).length < 2^32 := by
    have cap : maxRequest < 2^32 := by decide
    omega
  rw [dispatch w s m delivered placement auth hs lengths b adm.bearer adm.declared]
  simp only [serve,RequestWire.unary_roundtrip .bytes b maxRequest input bound,result,applied]
  have fits := AdminExchange.receipt_fits w.revision
  have output := ResponseWire.response_roundtrip .WriteReceipt (AdminExchange.receipt w.revision)
  have max : ((ResponseWire.codec .WriteReceipt).enc (AdminExchange.receipt w.revision)).length ≤ maxResponse :=
    Nat.le_trans fits (by decide)
  have replyBound : ((ResponseWire.codec .WriteReceipt).enc (AdminExchange.receipt w.revision)).length < 2^32 :=
    Nat.lt_of_le_of_lt fits (by decide)
  cases flag : w.fenceAcquired && w.fenceReleased
  · cases delivered <;> simp [AdminWrite.afterCommit,flag,AdminExchange.outcome,observed,
      ApiExchange.receive,AdminExchange.client]
  · simp only [AdminWrite.afterCommit,flag,↓reduceIte,AdminExchange.outcome]
    change _ = _
    have packet : AdminExchange.packet ⟨w.revision,AdminWrite.receiptContract,[]⟩ = AdminExchange.receipt w.revision := rfl
    rw [packet]
    simp only [ApiExchange.receive,RequestWire.unframe_frame _ _ max replyBound, Option.bind_some,output]
    cases delivered <;> simp [observed,flag,AdminExchange.client,AdminExchange.receipt,
      SdkReply.decodeWrite,SdkReply.result,SdkReply.entries,AdminWrite.receiptContract,SdkReply.contract,rev]

theorem handler_refused (w : Call) (s : State) (m : Method) (code : Code)
    (placement : Native.Placement) (auth : ApiEntry.Auth) (hs : List Bytes)
    (lengths : List (Option UInt64)) (b : Bytes) (adm : AdmissionOK m b auth hs lengths)
    (failure : attempt w s m b = .error code) :
    exchange w s m true placement auth hs lengths b =
      .dispatched (some (s,.exchangeError (.handler (.status code)))) := by
  have cap : maxRequest < 2^32 := by decide
  rw [dispatch w s m true placement auth hs lengths b adm.bearer adm.declared]
  have bnd := Nat.lt_of_le_of_lt adm.payload cap
  simp [serve,RequestWire.unary_roundtrip _ _ _ adm.payload bnd,result,failure,ApiExchange.receive,AdminExchange.client]

structure Authorized (c : Subject) (s : State) (scope : Option String) : Prop where
  before : permits c c.before scope = true
  tenant : c.requestedTenant = c.tenant
  binding : Admission.Bound c.tenant c.incarnation c.commandTime c.identity
  after : permits c s.policy scope = true

private theorem ordered_ok (c : Subject) (s : State) (scope : Option String) (a : Authorized c s scope) :
    ordered c s scope = .ok () := by
  have gate := (Admission.gate_exact ..).2 ⟨a.tenant,a.binding⟩
  simp [ordered,gate,AdminWrite.need,a.after]

theorem scoped_grant (c : Subject) (p : Policy) (scope : Option String) :
    permits c p scope = true ↔ c.adminScope = true ∧ ∃ g ∈ p.grants,
      g.principal = c.principal ∧ g.admin = true ∧ (g.collection = none ∨ g.collection = scope) := by
  simp [permits,and_assoc]

/-- Fields copied at creation or replacement. -/
def collection (d : Definition) (old : Option Collection) : Collection :=
  ⟨d,old.elim 0 Collection.dataEpoch,old.elim [] Collection.documents,[],0⟩

def catalog (s : State) (d : Definition) (old : Option Collection) : State :=
  {s with
    policyEpoch := s.policyEpoch+1
    schemaEpoch := s.schemaEpoch+1
    collections := AdminWrite.replaceAt s (collection d old)}

structure PolicyOK (policy : Policy) (limits : Limits) : Prop where
  quota : policy.grants.length ≤ limits.grants
  administrator : ∃ g ∈ policy.grants, g.collection = none ∧ g.admin = true
  valid : ∀ g ∈ policy.grants, Get.validName g.principal = true ∧
    (∀ n, g.collection = some n → Get.validName n = true) ∧ (g.admin = true ∨ g.otherActions ≠ [])

private theorem valid_policy (p : Policy) (l : Limits) (ok : PolicyOK p l) :
    AdminWrite.validPolicy p l = .ok () := by
  have a : (p.grants.any fun g => g.collection.isNone && g.admin) = true := by
    simpa using ok.administrator
  have v : (p.grants.all fun g => Get.validName g.principal && g.collection.all Get.validName &&
      (g.admin || !g.otherActions.isEmpty)) = true := by
    apply List.all_eq_true.mpr
    intro g member
    obtain ⟨principal,names,actions⟩ := ok.valid g member
    cases h : g.collection with
    | none => simp [principal,actions]
    | some n => simp [principal,names n h,actions]
  simp [AdminWrite.validPolicy,AdminWrite.need,ok.quota,a,v]
  rfl

/-- The component checks preceding a limits change. Resource and storage
checks retain their actual Rust results. Counts are sampled before trimming. -/
structure LimitsOK (k : Checks) (s : State) (l : Limits) (feed : Nat) : Prop where
  target : l.targetResolution = s.limits.targetResolution
  valid : k.validateLimits l = .ok ()
  tables : AdminWrite.restorable l s.limits = true
  staged : k.stagedBudget s l = .ok ()
  activations : s.usage.schemaActivations ≤ l.schemaActivations
  retirements : s.usage.retirement ≤ l.retirement
  policy : PolicyOK s.policy l
  metadata : k.metadataBudget s.collections l = .ok ()
  bodies : l.documentBytes < s.limits.documentBytes → k.documentSizes s l.documentBytes = .ok ()
  retained : AdminWrite.exceeds s.usage l = false
  trim : k.trimFeed s.feed l = .ok feed

private theorem limits_pass (w : Call) (s : State) (l : Limits) (feed : Nat) (ok : LimitsOK w.checks s l feed) :
    AdminWrite.limitsGuard {w.checks with authorize := ordered w.subject s} s l = .ok () := by
  have policy := valid_policy s.policy l ok.policy
  by_cases shrunk : l.documentBytes < s.limits.documentBytes
  · simp [AdminWrite.limitsGuard,AdminWrite.need,ok.target,ok.valid,ok.tables,ok.staged,
      ok.activations,ok.retirements,policy,ok.metadata,shrunk,ok.bodies shrunk,ok.retained,bind,Except.bind]
  · simp [AdminWrite.limitsGuard,AdminWrite.need,ok.target,ok.valid,ok.tables,ok.staged,
      ok.activations,ok.retirements,policy,ok.metadata,shrunk,ok.retained,bind,Except.bind]
    rfl

/-- A successful operation specified by its original state, decoded input and
external validators. The final state is computed in each constructor. -/
inductive Change (w : Call) (s : State) (b : Bytes) : Method → State → Prop where
  | create (d : Definition) (parsed : w.decode.definition ⟨b.toArray⟩ = .ok d)
      (auth : Authorized w.subject s (some d.name))
      (name : Get.validName d.name = true) (history : (!d.archivable || d.appendOnly) = true)
      (missing : s.collections d.name = none)
      (valid : w.checks.validateCollection (collection d none) = .ok ())
      (room : w.checks.metadataBudget (AdminWrite.replaceAt s (collection d none)) s.limits = .ok ())
      (pe : s.policyEpoch ≠ 18446744073709551615) (se : s.schemaEpoch ≠ 18446744073709551615) :
      Change w s b .create (catalog s d none)
  | replace (d : Definition) (old : Collection) (parsed : w.decode.definition ⟨b.toArray⟩ = .ok d)
      (auth : Authorized w.subject s (some d.name))
      (name : Get.validName d.name = true) (history : (!d.archivable || d.appendOnly) = true)
      (present : s.collections d.name = some old) (retention : old.definition.archivable = d.archivable)
      (hot : old.archived = []) (append : (!old.definition.appendOnly || d.appendOnly) = true)
      (valid : w.checks.validateCollection (collection d (some old)) = .ok ())
      (room : w.checks.metadataBudget (AdminWrite.replaceAt s (collection d (some old))) s.limits = .ok ())
      (pe : s.policyEpoch ≠ 18446744073709551615) (se : s.schemaEpoch ≠ 18446744073709551615) :
      Change w s b .replace (catalog s d (some old))
  | policy (p : Policy) (parsed : w.decode.policy ⟨b.toArray⟩ = .ok p)
      (auth : Authorized w.subject s none) (valid : PolicyOK p s.limits) (pe : s.policyEpoch ≠ 18446744073709551615) :
      Change w s b .policy {s with policy := p, policyEpoch := s.policyEpoch+1}
  | limits (l : Limits) (feed : Nat) (parsed : w.decode.limits ⟨b.toArray⟩ = .ok l)
      (auth : Authorized w.subject s none) (valid : LimitsOK w.checks s l feed) (pe : s.policyEpoch ≠ 18446744073709551615) :
      Change w s b .limits {s with limits := l, feed := feed, policyEpoch := s.policyEpoch+1}

private theorem next_ok (e : UInt64) (room : e ≠ 18446744073709551615) : AdminWrite.next e = .ok (e+1) := by
  simp [AdminWrite.next,room]

private theorem applied_change (w : Call) (s fresh : State) (b : Bytes) (m : Method)
    (ch : Change w s b m fresh) : ∃ rebuild, attempt w s m b = .ok (fresh,rebuild) := by
  cases ch with
  | create d parsed auth name history missing valid room pe se =>
    have prep : AdminWrite.prepare d (s.collections d.name) true = .ok (collection d none) := by
      simp [AdminWrite.prepare,missing,AdminWrite.need,name,history,collection]
      rfl
    refine ⟨true,?_⟩
    simp [attempt,wire,AdminWrite.fromWire,parsed,target,AdminWrite.need,auth.before,AdminWrite.applyOp,
      AdminWrite.collectionChange,ordered_ok _ _ _ auth,prep,valid,room,next_ok _ pe,next_ok _ se,
      catalog,Except.map,bind,Except.bind] <;> rfl
  | replace d old parsed auth name history present retention hot append valid room pe se =>
    have prep : AdminWrite.prepare d (s.collections d.name) false = .ok (collection d (some old)) := by
      simp [AdminWrite.prepare,present,AdminWrite.need,name,history,retention,hot,append,collection]
      rfl
    refine ⟨true,?_⟩
    simp [attempt,wire,AdminWrite.fromWire,parsed,target,AdminWrite.need,auth.before,AdminWrite.applyOp,
      AdminWrite.collectionChange,ordered_ok _ _ _ auth,prep,valid,room,next_ok _ pe,next_ok _ se,
      catalog,Except.map,bind,Except.bind] <;> rfl
  | policy p parsed auth valid pe =>
    refine ⟨false,?_⟩
    simp [attempt,wire,AdminWrite.fromWire,parsed,target,AdminWrite.need,auth.before,AdminWrite.applyOp,
      ordered_ok _ _ _ auth,valid_policy _ _ valid,next_ok _ pe,Except.map,bind,Except.bind] <;> rfl
  | limits l feed parsed auth valid pe =>
    refine ⟨false,?_⟩
    simp [attempt,wire,AdminWrite.fromWire,parsed,target,AdminWrite.need,auth.before,AdminWrite.applyOp,
      ordered_ok _ _ _ auth,limits_pass w s l feed valid,valid.trim,next_ok _ pe,Except.map,bind,Except.bind] <;> rfl

/-- Registered native endpoint, canonical unary frame, both policy samples,
specified ordered effect, and the shared client's receipt observations.
Lost delivery and failed post-commit fences preserve the projected new state. -/
theorem command_exchange (w : Call) (s fresh : State) (m : Method) (delivered : Bool)
    (placement : Native.Placement) (auth : ApiEntry.Auth) (hs : List Bytes)
    (lengths : List (Option UInt64)) (b : Bytes) (adm : AdmissionOK m b auth hs lengths)
    (rev : w.revision ≠ 0) (change : Change w s b m fresh) :
    exchange w s m delivered placement auth hs lengths b = .dispatched (some (fresh,observed w delivered)) := by
  obtain ⟨flag,ok⟩ := applied_change w s fresh b m change
  exact committed w s fresh m delivered flag placement auth hs lengths b adm rev ok

/-- Even a syntactically and semantically valid file may exceed the admin
service's protobuf limit. Once middleware dispatches, the frame is refused
before any of the four operations can reach typed JSON decoding or mutation. -/
theorem oversized_file (w : Call) (s : State) (m : Method)
    (placement : Native.Placement) (auth : ApiEntry.Auth) (hs : List Bytes)
    (lengths : List (Option UInt64)) (b : Bytes)
    (bearer : ApiEntry.authenticate auth (ApiEntry.mode (path m)) hs = .ok ())
    (declared : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (path m)) = false)
    (fileLimit : b.length ≤ maxRequest) (over : 8454139 < b.length) :
    exchange w s m true placement auth hs lengths b = .dispatched (some (s,.exchangeError .request)) := by
  rw [dispatch w s m true placement auth hs lengths b bearer declared]
  have large : maxRequest < (RequestWire.encode .bytes b).length := by
    exact Nat.lt_of_not_le fun within =>
      Nat.not_le_of_gt over ((json_request_fits b fileLimit).mp within)
  simp [serve,too_large _ large,AdminExchange.client]

/-- Selected rejection classes for all four methods. They describe state and
input conditions independently of the result returned by the application. -/
inductive Refusal (w : Call) (s : State) (b : Bytes) : Method → Code → Prop where
  | createExists (d : Definition) (old : Collection) (parsed : w.decode.definition ⟨b.toArray⟩ = .ok d)
      (auth : Authorized w.subject s (some d.name))
      (name : Get.validName d.name = true) (history : (!d.archivable || d.appendOnly) = true)
      (present : s.collections d.name = some old) (retention : old.definition.archivable = d.archivable)
      (hot : old.archived = []) : Refusal w s b .create .AlreadyExists
  | replaceMissing (d : Definition) (parsed : w.decode.definition ⟨b.toArray⟩ = .ok d)
      (auth : Authorized w.subject s (some d.name))
      (name : Get.validName d.name = true) (history : (!d.archivable || d.appendOnly) = true)
      (missing : s.collections d.name = none) : Refusal w s b .replace .NotFound
  | lastAdmin (p : Policy) (parsed : w.decode.policy ⟨b.toArray⟩ = .ok p)
      (auth : Authorized w.subject s none) (quota : p.grants.length ≤ s.limits.grants)
      (absent : ¬ ∃ g ∈ p.grants, g.collection = none ∧ g.admin = true) :
      Refusal w s b .policy .InvalidArgument
  | targetBudget (l : Limits) (parsed : w.decode.limits ⟨b.toArray⟩ = .ok l)
      (auth : Authorized w.subject s none) (changed : l.targetResolution ≠ s.limits.targetResolution) :
      Refusal w s b .limits .Forbidden

theorem refused_exchange (w : Call) (s : State) (m : Method) (code : Code)
    (placement : Native.Placement) (auth : ApiEntry.Auth) (hs : List Bytes)
    (lengths : List (Option UInt64)) (b : Bytes) (adm : AdmissionOK m b auth hs lengths)
    (reject : Refusal w s b m code) :
    exchange w s m true placement auth hs lengths b =
      .dispatched (some (s,.exchangeError (.handler (.status code)))) := by
  apply handler_refused w s m code placement auth hs lengths b adm
  cases reject with
  | createExists d old parsed permit name history present retention hot =>
    have prep : AdminWrite.prepare d (s.collections d.name) true = .error .AlreadyExists := by
      simp [AdminWrite.prepare,present,AdminWrite.need,name,history,retention,hot,bind,Except.bind]
    simp [attempt,wire,AdminWrite.fromWire,parsed,target,AdminWrite.need,permit.before,AdminWrite.applyOp,
      AdminWrite.collectionChange,ordered_ok _ _ _ permit,prep,Except.map,bind,Except.bind]
  | replaceMissing d parsed permit name history missing =>
    have prep := AdminWrite.prepare_missing_replace d name history
    simp [attempt,wire,AdminWrite.fromWire,parsed,target,AdminWrite.need,permit.before,AdminWrite.applyOp,
      AdminWrite.collectionChange,ordered_ok _ _ _ permit,missing,prep,Except.map,bind,Except.bind]
  | lastAdmin p parsed permit quota absent =>
    have no : (p.grants.any fun g => g.collection.isNone && g.admin) = false := by
      apply Bool.eq_false_iff.mpr
      simpa using absent
    simp [attempt,wire,AdminWrite.fromWire,parsed,target,AdminWrite.need,permit.before,AdminWrite.applyOp,
      ordered_ok _ _ _ permit,AdminWrite.validPolicy,quota,no,Except.map,bind,Except.bind]
  | targetBudget l parsed permit changed =>
    have invalid := AdminWrite.immutable_target_budget {w.checks with authorize := ordered w.subject s} s l changed
    simp [attempt,wire,AdminWrite.fromWire,parsed,target,AdminWrite.need,permit.before,AdminWrite.applyOp,
      ordered_ok _ _ _ permit,invalid,Except.map,bind,Except.bind]

end Kasumi.AdminWriteExchange
