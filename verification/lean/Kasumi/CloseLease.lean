import Kasumi.CloseLeaseSource
import Kasumi.IngressExchange

/-! Direct native SDK close on a routed, promptly completed retention worker.
Snapshots are the immutable generations at fence capture, discovery, and final
handoff. The clock, verification of the bearer against the supplied context,
generation reads, worker admission and the physical mutex are external. The
table is observed at the close linearization point with no intervening writer.
The ordinary response fence has no bound lease or read/schema assertions.
An absent deadline or time remaining is represented by `inTime`. -/
namespace Kasumi.CloseLease
open SnapshotApi (Table lookup remove closeRoot)
open RequestWire (Bytes)
open ApiExchange (Failure)

structure Call where
  ctx : Collections.Context
  resource : Option Admission.Resource
  capture : Sample
  worker : Sample
  release : Sample
  /-- The engine rechecks live authority on a successful close. -/
  liveAfter : Result
  /-- Liveness, database access, admission cancellation and generation read
  at the beginning of the final fence check, in execution order. -/
  releaseIO : Result

def pre (c : Call) : Result := do
  tenantCheck c.ctx c.capture c.resource
  discovery c.ctx c.worker c.resource

def after (c : Call) : Result :=
  c.liveAfter.bind fun _ => c.releaseIO.bind fun _ =>
    (tenantCheck c.ctx c.release c.resource).bind fun _ =>
      if c.release.state.epoch != c.capture.state.epoch then .error .Conflict else .ok ()

def handle (c : Call) (t : Table) (id : String) : Table × Result :=
  match pre c with
  | .error e => (t,.error e)
  | .ok () => SnapshotApi.released (closeRoot t c.ctx.principal id) (fun _ => after c)

def allowed (c : Call) : Prop :=
  binding c.capture c.resource ∧ c.ctx.tenant = c.capture.state.tenant ∧
  binding c.worker c.resource ∧ Collections.discovery c.ctx c.worker.state

def handoff (c : Call) : Prop :=
  c.liveAfter = .ok () ∧ c.releaseIO = .ok () ∧ binding c.release c.resource ∧
  c.ctx.tenant = c.release.state.tenant ∧ c.release.state.epoch = c.capture.state.epoch

/-- An absent ID (even an empty string) closes successfully for a caller
authorized for discovery. The ID has no syntactic or expiry guard. -/
def ownsOrAbsent (t : Table) (id principal : String) : Prop :=
  ∀ l, lookup t id = some l → l.principal = principal

private theorem gate_ok (c : Collections.Context) (s : Sample) (r : Option Admission.Resource) :
    tenantCheck c s r = .ok () ↔ binding s r ∧ c.tenant = s.state.tenant := by
  cases b : binding s r <;> by_cases t : c.tenant = s.state.tenant <;> simp [tenantCheck,b,t]

private theorem bind_ok (e : Result) (rest : Result) :
    (e.bind (fun _ => rest) = .ok ()) ↔ e = .ok () ∧ rest = .ok () := by
  cases e with
  | error e => simp [Except.bind]
  | ok u => cases u; simp [Except.bind]

theorem pre_ok (c : Call) : pre c = .ok () ↔ allowed c := by
  have disc (h : Collections.Context) (s : Sample) (r : Option Admission.Resource) :
      discovery h s r = .ok () ↔ binding s r ∧ Collections.discovery h s.state := by
    unfold discovery
    rw [bind_ok,gate_ok]
    cases read : h.read <;>
      cases grants : s.state.grants.any (fun g => g.principal == h.principal && g.read) <;>
      cases susp : s.state.suspended <;> cases ret : s.state.retired <;>
      simp [read,grants,susp,ret,Collections.discovery]
  change ((tenantCheck c.ctx c.capture c.resource).bind (fun _ => discovery c.ctx c.worker c.resource) = .ok ()) ↔ _
  rw [bind_ok,gate_ok,disc]
  simp [allowed,and_assoc]

theorem after_ok (c : Call) : after c = .ok () ↔ handoff c := by
  unfold after
  rw [bind_ok,bind_ok,bind_ok,gate_ok]
  by_cases e : c.release.state.epoch = c.capture.state.epoch <;> simp [handoff,e]

private theorem owned (t : Table) (p id : String) (h : ownsOrAbsent t id p) :
    closeRoot t p id = (remove t id,.ok ()) := by
  cases f : lookup t id with
  | none => simp [closeRoot,f]
  | some l => exact SnapshotApi.close_own _ _ _ _ f (h l f)

theorem accepted (c : Call) (t : Table) (id : String) (a : allowed c) (h : ownsOrAbsent t id c.ctx.principal) :
    handle c t id = (remove t id,after c) := by
  rw [handle,(pre_ok c).2 a,owned _ _ _ h]
  cases h : after c <;> simp [SnapshotApi.released,Except.bind,Except.map]

theorem foreign (c : Call) (t : Table) (id : String) (l : SnapshotApi.Lease)
    (a : allowed c) (f : lookup t id = some l) (other : l.principal ≠ c.ctx.principal) :
    handle c t id = (t,.error .Forbidden) := by
  rw [handle,(pre_ok c).2 a,SnapshotApi.close_foreign _ _ _ _ f other]
  rfl

/-- The supplied state is affected by precisely the lease ID decoded by the server.
Malformed frames leave the table untouched. The successful reply is the actual
empty protobuf response in its gRPC frame. -/
def framed (c : Call) (t : Table) (i o : Nat) (bytes : Bytes) :
    Table × Except (Failure Code) Unit :=
  match (RequestWire.unframe i bytes).bind (RequestWire.decode .text) with
  | none => (t,.error .request)
  | some id =>
    let (t',answer) := handle c t id
    (t',ApiExchange.receive .CloseSnapshotLeaseResponse o
      (match answer with
       | .error e => .error (.handler e)
       | .ok () => .ok (RequestWire.frame ((ResponseWire.codec .CloseSnapshotLeaseResponse).enc ()))))

def payload (id : String) := RequestWire.encode .text id

theorem framed_result (c : Call) (t : Table) (id : String) (i o : Nat)
    (fits : (payload id).length ≤ i) (bound : (payload id).length < 2^32) :
    framed c t i o (RequestWire.frame (payload id)) =
      ((handle c t id).1,(handle c t id).2.mapError Failure.handler) := by
  unfold framed payload
  rw [RequestWire.unary_roundtrip .text id i fits bound]
  simp only
  cases step : handle c t id with
  | mk tab result =>
    cases result with
    | error e => rfl
    | ok u =>
      cases u
      change (tab,ApiExchange.receive .CloseSnapshotLeaseResponse o (.ok (RequestWire.frame []))) = (tab,.ok ())
      unfold ApiExchange.receive
      simp only
      rw [RequestWire.unframe_frame [] o (Nat.zero_le _) (by decide)]
      rfl

def graphic (b : UInt8) : Bool := 32 < b && b < 127
def sdkBearer (b : Bytes) := !b.isEmpty && b.length ≤ sdkCap && b.all graphic

structure Transport where
  placement : Native.Placement
  auth : ApiEntry.Auth
  declared : List (Option UInt64)
  inLimit : Nat
  outLimit : Nat
  inTime : Bool

inductive Reply where
  | localAuthorization | deadline | grpc (code : ApiEntry.GrpcCode)
  | routing | framing | ok | failed (status : GrpcError.Observation)
  deriving DecidableEq

def errorStatus (e : Code) (details : Bool) (msg : Code → String) :=
  GrpcError.observe (GrpcError.encode e (msg e) details)

def decodeReply (r : Except (Failure Code) Unit) (details : Bool) (msg : Code → String) : Reply :=
  match r with
  | .ok () => .ok
  | .error (.handler e) => .failed (errorStatus e details msg)
  | .error _ => .framing

def session (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (details : Bool) (msg : Code → String) : Table × Reply := Id.run do
  if !sdkBearer bearer then return (t,.localAuthorization)
  if !x.inTime then return (t,.deadline)
  let some route := TonicDispatch.pathFor method | return (t,.routing)
  let hs := [ApiEntry.bearerPrefix ++ bearer]
  let dispatch := ApiEntry.native x.auth route hs x.declared (fun _ =>
    TonicDispatch.invoke x.placement .data route (fun command =>
      if command == method then
        let (tab,r) := framed c t x.inLimit x.outLimit (RequestWire.frame (payload id))
        (tab,decodeReply r details msg)
      else (t,.routing)))
  match dispatch with
  | .dispatched (some result) => return result
  | .grpc e => return (t,.grpc e)
  | _ => return (t,.routing)

theorem registered : (method,path) ∈ ApiEntry.paths ∧ TonicDispatch.pathFor method = some path ∧
    (method,.text,["lease_id"]) ∈ RequestWire.descriptors ∧
    (method,.CloseSnapshotLeaseResponse,[]) ∈ ResponseWire.descriptors := by decide

def transportOK (x : Transport) (bearer : Bytes) (id : String) : Prop :=
  sdkBearer bearer ∧ x.inTime ∧
  ApiEntry.authenticate x.auth (ApiEntry.mode path) [ApiEntry.bearerPrefix ++ bearer] = .ok () ∧
  (ApiEntry.declared x.declared).any (fun n => n > ApiEntry.wireLimit path) = false ∧
  (payload id).length ≤ x.inLimit ∧ (payload id).length < 2^32

theorem dispatched (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (ok : transportOK x bearer id) (details : Bool) (msg : Code → String) :
    session x c t id bearer details msg =
      ((handle c t id).1,decodeReply ((handle c t id).2.mapError Failure.handler) details msg) := by
  obtain ⟨localOK,live,admitted,size,fits,bound⟩ := ok
  have route := TonicDispatch.registered_method method path x.placement .data registered.1 rfl
  simp [session,localOK,live,registered.2.1,ApiEntry.native,admitted,size,TonicDispatch.invoke,route,
    framed_result c t id _ _ fits bound]

theorem native_close (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (details : Bool) (msg : Code → String) (ok : transportOK x bearer id) (a : allowed c)
    (owner : ownsOrAbsent t id c.ctx.principal) (fence : handoff c) :
    session x c t id bearer details msg = (remove t id,.ok) := by
  rw [dispatched _ _ _ _ _ ok,accepted _ _ _ a owner,(after_ok c).2 fence]
  rfl

theorem native_foreign (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (details : Bool) (msg : Code → String) (ok : transportOK x bearer id) (a : allowed c)
    (l : SnapshotApi.Lease) (f : lookup t id = some l) (other : l.principal ≠ c.ctx.principal) :
    session x c t id bearer details msg =
      (t,.failed ⟨.PermissionDenied,if details then some .Forbidden else none,false⟩) := by
  rw [dispatched _ _ _ _ _ ok,foreign _ _ _ _ a f other]
  simp only [Except.mapError,decodeReply,errorStatus,IngressExchange.classified]
  cases details <;> rfl

theorem retry (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (details : Bool) (msg : Code → String) (ok : transportOK x bearer id) (a : allowed c) (fence : handoff c) :
    session x c (remove t id) id bearer details msg = (remove t id,.ok) := by
  have owner : ownsOrAbsent (remove t id) id c.ctx.principal := by
    intro l found
    rw [SnapshotApi.removed_missing] at found
    contradiction
  rw [native_close _ _ _ _ _ _ _ ok a owner fence]
  simp [remove,List.filter_filter]

theorem changed_epoch (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (details : Bool) (msg : Code → String) (ok : transportOK x bearer id) (a : allowed c)
    (owner : ownsOrAbsent t id c.ctx.principal) (live : c.liveAfter = .ok ()) (io : c.releaseIO = .ok ())
    (bound : binding c.release c.resource) (tenant : c.ctx.tenant = c.release.state.tenant)
    (changed : c.release.state.epoch ≠ c.capture.state.epoch) :
    session x c t id bearer details msg =
      (remove t id,.failed ⟨.Aborted,if details then some .Conflict else none,false⟩) := by
  have err : after c = .error .Conflict := by simp [after,tenantCheck,live,io,bound,tenant,changed,Except.bind]
  rw [dispatched _ _ _ _ _ ok,accepted _ _ _ a owner,err]
  simp only [Except.mapError,decodeReply,errorStatus,IngressExchange.classified]
  cases details <;> rfl

/-- A resource binding that differs at capture fails before discovery or removal. -/
theorem wrong_binding (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (details : Bool) (msg : Code → String) (ok : transportOK x bearer id)
    (wrong : binding c.capture c.resource = false) :
    session x c t id bearer details msg =
      (t,.failed ⟨.Unauthenticated,if details then some .Unauthorized else none,false⟩) := by
  have denied : pre c = .error .Unauthorized := by simp [pre,tenantCheck,wrong,Bind.bind,Except.bind]
  rw [dispatched _ _ _ _ _ ok]
  simp only [handle,denied,Except.mapError,decodeReply,errorStatus,IngressExchange.classified]
  cases details <;> rfl

/-- A post-close loss of live authority is reported before the server's
epoch check. The selected ID has already been removed. -/
theorem expired_after_close (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (details : Bool) (msg : Code → String) (ok : transportOK x bearer id) (a : allowed c)
    (owner : ownsOrAbsent t id c.ctx.principal) (expired : c.liveAfter = .error .Unauthorized) :
    session x c t id bearer details msg =
      (remove t id,.failed ⟨.Unauthenticated,if details then some .Unauthorized else none,false⟩) := by
  rw [dispatched _ _ _ _ _ ok,accepted _ _ _ a owner]
  simp only [after,expired,Except.bind,Except.mapError,decodeReply,errorStatus,IngressExchange.classified]
  cases details <;> rfl

/-- Every other selected lease, including its retained owner and metadata,
survives an acknowledged close of this ID. -/
theorem other_lease (t : Table) (id : String) (l : SnapshotApi.Lease) (different : l.header.id ≠ id) :
    l ∈ remove t id ↔ l ∈ t := by simp [remove,different]

theorem invalid_bearer (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (details : Bool) (msg : Code → String) (bad : sdkBearer bearer = false) :
    session x c t id bearer details msg = (t,.localAuthorization) := by simp [session,bad]

/-- At this node, a delivered unit acknowledgement is equivalent to the
capture, discovery, ownership and final release conditions. This statement
quantifies over the final table as well as the caller's observed value. -/
theorem native_close_iff (x : Transport) (c : Call) (t finalTable : Table) (id : String)
    (bearer : Bytes) (details : Bool) (msg : Code → String) (ok : transportOK x bearer id) :
    session x c t id bearer details msg = (finalTable,.ok) ↔
      allowed c ∧ ownsOrAbsent t id c.ctx.principal ∧ handoff c ∧ finalTable = remove t id := by
  constructor
  · intro answer
    rw [dispatched _ _ _ _ _ ok] at answer
    cases gate : pre c with
    | error e => simp [handle,gate,Except.mapError,decodeReply] at answer
    | ok u =>
      cases u
      have admitted := (pre_ok c).1 gate
      have owner : ownsOrAbsent t id c.ctx.principal := by
        intro l found
        by_cases same : l.principal = c.ctx.principal
        · exact same
        · rw [foreign _ _ _ _ admitted found same] at answer
          simp [decodeReply,Except.mapError] at answer
      rw [accepted _ _ _ admitted owner] at answer
      cases release : after c with
      | error e => simp [release,Except.mapError,decodeReply] at answer
      | ok u =>
        cases u
        exact ⟨admitted,owner,(after_ok c).1 release,(Prod.mk.inj answer).1.symm⟩
  · rintro ⟨a,owner,release,rfl⟩
    exact native_close _ _ _ _ _ _ _ ok a owner release

/-- The native SDK and ingress impose different size limits. A bearer in
the gap can be sent by the SDK yet is refused before any lease lookup. -/
theorem server_bearer_limit (x : Transport) (c : Call) (t : Table) (id : String) (bearer : Bytes)
    (details : Bool) (msg : Code → String) (acceptedLocally : sdkBearer bearer = true)
    (inTime : x.inTime = true) (tooLong : 16384 < bearer.length) :
    session x c t id bearer details msg = (t,.grpc .Unauthenticated) := by
  have token : ApiEntry.token [ApiEntry.bearerPrefix ++ bearer] = none := by
    by_cases visible : (ApiEntry.bearerPrefix ++ bearer).all ApiEntry.visible = true
    · simp [ApiEntry.token,ApiEntry.singletonText,visible,Nat.not_le_of_gt tooLong,guard]
    · exact ApiEntry.opaque_token _ (Bool.eq_false_iff.mpr visible)
  simp only [session,acceptedLocally,inTime,Bool.not_true,Bool.false_eq_true,↓reduceIte,registered.2.1]
  rw [ApiEntry.native_invalid _ _ _ _ _ token]
  rfl

end Kasumi.CloseLease
