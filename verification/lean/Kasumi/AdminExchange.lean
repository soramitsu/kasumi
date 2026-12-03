import Kasumi.ApiExchange
import Kasumi.ApiEntry
import Kasumi.Admission
import Kasumi.AdminWrite
import Kasumi.Publication
import Kasumi.SdkReplyReceipt

/-! Native SetSuspended, on the ordinary nonretired database path. Context and
    the two policy samples are supplied by verified routing and ordered apply.
    Unmodeled request-id, live credential, capacity, lifecycle, audit, and
    consensus steps have completed when their corresponding stage is observed.
    State denotes the selected application fields in AdminWrite.State. -/
namespace Kasumi.AdminExchange
open AdminWrite (State Checks Decode Code)

def method : Native.Signature := ⟨.Admin,"set_suspended","SetSuspendedRequest","WriteReceipt"⟩
def path := "/kasumi.v1.KasumiAdmin/SetSuspended"

theorem registered_fields :
    (method,path) ∈ ApiEntry.paths ∧ (method,.flag,["suspended"]) ∈ RequestWire.descriptors ∧
    (method,.WriteReceipt,["revision","contract","versions"]) ∈ ResponseWire.descriptors := by decide

structure Subject where
  tenant : String
  requestedTenant : String
  incarnation : Option (BitVec 128)
  identity : Admission.Identity
  commandTime : UInt64
  previousRevision : UInt64
  principal : String
  adminScope : Bool
  /-- Grant sample used by engine.authorize before submission. -/
  before : AdminWrite.Policy

def allows (c : Subject) (p : AdminWrite.Policy) : Bool :=
  c.adminScope && p.grants.any (fun g => g.principal == c.principal && g.admin && g.collection.isNone)

/-- Tenant/resource/live checks at preflight and proposal admission precede the
    ordered timestamp. Those external checks are assumed successful. The ordered
    credential check, plus both actual tenant-wide policy checks, are concrete. -/
def authorization (c : Subject) (s : State) : Except Code Unit := do
  match Admission.check c.tenant c.requestedTenant c.incarnation c.commandTime c.identity with
  | .forbidden => throw .Forbidden
  | .expired | .wrongResource => throw .Unauthorized
  | .allow => pure ()
  if !allows c s.policy then throw .Forbidden

def admitted (c : Subject) (s : State) :=
  allows c c.before = true ∧ c.requestedTenant = c.tenant ∧
  Admission.Bound c.tenant c.incarnation c.commandTime c.identity ∧ allows c s.policy = true

theorem authorized (c : Subject) (s : State) (ok : admitted c s) : authorization c s = .ok () := by
  obtain ⟨live,tenant,resource,policy⟩ := ok
  have bound := (Admission.gate_exact ..).2 ⟨tenant,resource⟩
  simp [authorization,bound,policy]
  rfl

structure Publish where
  /-- Ordinary receipt-bearing single installed application publication. -/
  ready : Bool
  callback : Bool
  gates : Publication.Gate → Bool

def trace (p : Publish) := (Publication.Source.run .singleInstalled p.ready p.callback p.gates).2

def installed (p : Publish) := Publication.Event.visible ∈ trace p

theorem install_exact (p : Publish) :
    installed p ↔ p.ready = true ∧ p.callback = true ∧ p.gates .receipt ∧
      p.gates .capture ∧ p.gates .resolver ∧ p.gates .selection := by
  exact Publication.visibility_iff .singleInstalled p.ready p.callback p.gates

inductive Issue where
  | status (c : Code)
  /-- No locally installed candidate observed. The external RPC/durable outcome is unspecified. -/
  | publicationUnobserved
  deriving DecidableEq

def packet (r : AdminWrite.Receipt) : ResponseWire.WriteReceipt :=
  ⟨r.revision,r.contract,r.versions.map fun (p,v) => ⟨p,v⟩⟩

def outcome (reply : AdminWrite.Response) : Except Issue ResponseWire.WriteReceipt :=
  match reply with | .ack r => .ok (packet r) | .failed c => .error (.status c)

def handle (d : Decode) (k : Checks) (s : State) (c : Subject) (p : Publish)
    (rev : UInt64) (acquire release value : Bool) : State × Except Issue ResponseWire.WriteReceipt :=
  if !allows c c.before then (s,.error (.status .Forbidden)) else
  if Publication.Event.visible ∈ trace p then
    let checks := { k with authorize := fun _ => authorization c s }
    let (state,response) := AdminWrite.command d checks s (.suspend value) rev acquire release
    (state,outcome response)
  else (s,.error .publicationUnobserved)

inductive Received where
  | receipt (write : SdkReply.Write)
  | exchangeError (e : ApiExchange.Failure Issue)
  | invalidReceipt (e : SdkReply.Error)
  | undeterminedPublication
  | lost
  deriving DecidableEq

/-- Delivery loss can conceal a response after middleware and application work.
    An unobserved publication tag records the proof boundary, not a gRPC status. -/
def client (delivered : Bool) (result : Except (ApiExchange.Failure Issue) ResponseWire.WriteReceipt) : Received :=
  if !delivered then .lost else
  match result with
  | .error (.handler .publicationUnobserved) => .undeterminedPublication
  | .error e => .exchangeError e
  | .ok reply => match SdkReply.decodeWrite reply with
    | .ok w => .receipt w
    | .error e => .invalidReceipt e

/-- Observe the framed request, the resulting selected application state and
    the client response together. Callers here send the canonical boolean
    body with a sufficient request budget (two bytes suffice for either value).
    The native header middleware below runs before this body continuation. -/
def session (d : Decode) (k : Checks) (s : State) (c : Subject) (p : Publish)
    (rev : UInt64) (acquire release delivered value : Bool) (maxOut : Nat) : State × Received :=
  let run := handle d k s c p rev acquire release
  let raw := ApiExchange.exchange .flag .WriteReceipt (fun v => (run v).2) 2 maxOut value
  ((run value).1, client delivered raw)

def enter (auth : ApiEntry.Auth) (headers : List ApiEntry.Bytes) (next : Unit → State × Received) :=
  ApiEntry.native auth path headers [] next

theorem bad_bearer (auth : ApiEntry.Auth) (headers : List ApiEntry.Bytes)
    (bad : ApiEntry.token headers = none) (next : Unit → State × Received) :
    enter auth headers next = .grpc .Unauthenticated := ApiEntry.native_invalid auth path _ [] next bad

private theorem enter_ok (auth : ApiEntry.Auth) (headers : List ApiEntry.Bytes)
    (verified : ApiEntry.authenticate auth .bearer headers = .ok ()) (next : Unit → State × Received) :
    enter auth headers next = .dispatched (next ()) := by
  simp [enter,ApiEntry.native,show ApiEntry.mode path = .bearer by decide,verified,ApiEntry.declared]

private theorem session_result (d : Decode) (k : Checks) (s : State) (c : Subject) (p : Publish)
    (rev : UInt64) (a r delivered v : Bool) (limit : Nat)
    (fits : ∀ out, (handle d k s c p rev a r v).2 = .ok out →
      ((ResponseWire.codec .WriteReceipt).enc out).length ≤ limit ∧
      ((ResponseWire.codec .WriteReceipt).enc out).length < 2^32) :
    session d k s c p rev a r delivered v limit =
      ((handle d k s c p rev a r v).1,
        client delivered ((handle d k s c p rev a r v).2.mapError ApiExchange.Failure.handler)) := by
  dsimp only [session]
  rw [ApiExchange.exchange_result .flag .WriteReceipt (fun x => (handle d k s c p rev a r x).2) 2 limit v
    (by cases v <;> decide) (by cases v <;> decide) fits]
  rfl

def receipt (rev : UInt64) : ResponseWire.WriteReceipt := ⟨rev,AdminWrite.receiptContract,[]⟩

private theorem handled (d : Decode) (k : Checks) (s : State) (c : Subject) (p : Publish)
    (rev n : UInt64) (v a r : Bool) (ok : admitted c s) (pub : installed p)
    (guard : (v || !s.pendingRestore) = true) (epoch : AdminWrite.next s.policyEpoch = .ok n) :
    handle d k s c p rev a r v = ({s with suspended := v, policyEpoch := n},
      if a && r then .ok (receipt rev) else .error (.status .UnknownOutcome)) := by
  have auth := authorized c s ok
  simp only [handle, ok.1, Bool.not_true, Bool.false_eq_true, show Publication.Event.visible ∈ trace p from pub, ↓reduceIte]
  rw [AdminWrite.suspend_exact _ _ _ _ _ _ _ _ auth guard epoch]
  cases a <;> cases r <;> rfl

private theorem varint_length (k n : Nat) (positive : 0 < k) (bound : n < 128^k) :
    (RequestWire.varint n).length ≤ k := by
  induction k generalizing n with
  | zero => omega
  | succ k ih =>
    rw [RequestWire.varint]
    split
    · simp
    · rename_i large
      have kp : 0 < k := by
        cases k with
        | zero => simp at bound; omega
        | succ j => omega
      have hb : n/128 < 128^k := (Nat.div_lt_iff_lt_mul (by decide)).2 (by simpa [Nat.pow_succ] using bound)
      simpa using ih (n/128) kp hb

/-- Two protobuf tags, a varint applying revision, and the 23-byte contract.
    Versions are absent from the encoded receipt for an administrative write. -/
theorem receipt_fits (rev : UInt64) :
    ((ResponseWire.codec .WriteReceipt).enc (receipt rev)).length ≤ 36 := by
  have vlen := varint_length 10 rev.toNat (by decide) (by
    have h := rev.toNat_lt
    change rev.toNat < 1180591620717411303424
    omega)
  have fixed : ((ResponseWire.codec .WriteReceipt).enc (receipt 0)).length = 25 := by
    have name : AdminWrite.receiptContract ≠ "" := by decide
    have bytes : (RequestWire.utf8 AdminWrite.receiptContract).length = 23 := by rfl
    have var : (RequestWire.varint 23).length = 1 := by rw [RequestWire.varint]; decide
    simp [ResponseWire.codec,ResponseWire.message,ResponseWire.pack,receipt,ResponseWire.codecWriteReceipt,
      ResponseWire.implicitDefault,ResponseWire.group,ResponseWire.repeated,ResponseWire.encodeAtom,
      ResponseWire.text,name,bytes,var]
  cases eq : rev == 0 with
  | true =>
    have z : rev = 0 := by simpa using eq
    subst rev; omega
  | false =>
    have nz : rev ≠ 0 := by simpa using eq
    have bytes : (ResponseWire.codec .WriteReceipt).enc (receipt rev) =
        8 :: (RequestWire.varint rev.toNat ++
          (ResponseWire.codec .WriteReceipt).enc (receipt 0)) := by
      simp [ResponseWire.codec,ResponseWire.message,ResponseWire.pack,receipt,
        ResponseWire.codecWriteReceipt,ResponseWire.implicitDefault,nz,ResponseWire.group,
        ResponseWire.repeated,ResponseWire.encodeAtom,ResponseWire.unsigned,ResponseWire.key]
    rw [bytes,List.length_cons,List.length_append]
    omega

theorem success (d : Decode) (k : Checks) (s : State) (c : Subject) (p : Publish)
    (rev : UInt64) (v : Bool) (limit : Nat) (auth : ApiEntry.Auth) (hs : List ApiEntry.Bytes)
    (verified : ApiEntry.authenticate auth .bearer hs = .ok ())
    (ok : admitted c s) (pub : installed p)
    (guard : (v || !s.pendingRestore) = true) (epochRoom : s.policyEpoch ≠ 18446744073709551615)
    (applied : c.previousRevision < rev)
    (fits : 36 ≤ limit) :
    enter auth hs (fun _ => session d k s c p rev true true true v limit) =
      .dispatched ({s with suspended := v, policyEpoch := s.policyEpoch+1},
        .receipt ⟨rev,[]⟩) := by
  have h := handled d k s c p rev (s.policyEpoch+1) v true true ok pub guard
    (by simp [AdminWrite.next,epochRoom])
  rw [enter_ok auth hs verified, session_result _ _ _ _ _ _ _ _ _ _ _ ?_,h]
  · have nonzero : rev ≠ 0 := by intro h0; subst rev; simp at applied
    simp [client,receipt,SdkReply.decodeWrite,SdkReply.result,SdkReply.entries,
      AdminWrite.receiptContract,SdkReply.contract,nonzero,Except.mapError]
  · intro out eq; rw [h] at eq; cases eq
    have size := receipt_fits rev
    exact ⟨by omega,by omega⟩


private theorem delivers_error (d : Decode) (k : Checks) (s s' : State) (c : Subject)
    (p : Publish) (rev : UInt64) (a r v : Bool) (limit : Nat) (code : Code)
    (h : handle d k s c p rev a r v = (s',.error (.status code))) :
    session d k s c p rev a r true v limit = (s',.exchangeError (.handler (.status code))) := by
  rw [session_result _ _ _ _ _ _ _ _ _ _ _ ?_,h]
  · rfl
  · intro out eq; rw [h] at eq; contradiction

/-- An admitted, installed attempt cannot resume while a restore is pending.
    Rejection may still have an ordered audit or revision record. -/
theorem pending_restore (d : Decode) (k : Checks) (s : State) (c : Subject)
    (p : Publish) (rev : UInt64) (a r : Bool) (limit : Nat) (ok : admitted c s)
    (pub : installed p) (pending : s.pendingRestore = true) :
    session d k s c p rev a r true false limit =
      (s,.exchangeError (.handler (.status .AuditUnavailable))) := by
  apply delivers_error
  simp only [handle,ok.1,Bool.not_true,Bool.false_eq_true,
    show Publication.Event.visible ∈ trace p from pub,↓reduceIte]
  rw [AdminWrite.blocked_resume _ _ _ _ _ _ (authorized c s ok) pending]
  rfl

/-- Dropping an admin grant between preflight and the ordered policy check
    prevents the state change under the applicable release of the rejection. -/
theorem revoked_grant (d : Decode) (k : Checks) (s : State) (c : Subject)
    (p : Publish) (rev : UInt64) (a r v : Bool) (limit : Nat)
    (pre : allows c c.before = true) (gate : Admission.check c.tenant c.requestedTenant
      c.incarnation c.commandTime c.identity = .allow) (revoked : allows c s.policy = false)
    (pub : installed p) :
    session d k s c p rev a r true v limit = (s,.exchangeError (.handler (.status .Forbidden))) := by
  have denied : authorization c s = .error .Forbidden := by simp [authorization,gate,revoked]; rfl
  apply delivers_error
  simp [handle,pre,show Publication.Event.visible ∈ trace p from pub,AdminWrite.command,
    AdminWrite.fromWire,AdminWrite.applyOp,denied,bind,Except.bind,outcome]

theorem preflight_denied (d : Decode) (k : Checks) (s : State) (c : Subject)
    (p : Publish) (rev : UInt64) (a r v : Bool) (limit : Nat) (denied : allows c c.before = false) :
    session d k s c p rev a r true v limit = (s,.exchangeError (.handler (.status .Forbidden))) := by
  apply delivers_error
  simp [handle,denied]

theorem failed_response_fence (d : Decode) (k : Checks) (s : State) (c : Subject)
    (p : Publish) (rev n : UInt64) (a r v : Bool) (limit : Nat) (ok : admitted c s)
    (pub : installed p) (guard : (v || !s.pendingRestore) = true)
    (epoch : AdminWrite.next s.policyEpoch = .ok n) (failed : (a && r) = false) :
    session d k s c p rev a r true v limit =
      ({s with suspended := v, policyEpoch := n}, .exchangeError (.handler (.status .UnknownOutcome))) := by
  apply delivers_error
  simpa [failed] using handled d k s c p rev n v a r ok pub guard epoch

theorem lost_after_apply (d : Decode) (k : Checks) (s : State) (c : Subject)
    (p : Publish) (rev n : UInt64) (a r v : Bool) (limit : Nat) (ok : admitted c s)
    (pub : installed p) (guard : (v || !s.pendingRestore) = true)
    (epoch : AdminWrite.next s.policyEpoch = .ok n) :
    session d k s c p rev a r false v limit = ({s with suspended := v, policyEpoch := n}, .lost) := by
  unfold session
  simp only [client,Bool.not_false,↓reduceIte,handled d k s c p rev n v a r ok pub guard epoch]

/-- The local reader selection retains its prior fields when the installed
    publication path fails. A durable write may already have happened. -/
theorem no_local_install (d : Decode) (k : Checks) (s : State) (c : Subject)
    (p : Publish) (rev : UInt64) (a r v : Bool) (pre : allows c c.before = true)
    (noSwap : ¬ installed p) :
    handle d k s c p rev a r v = (s,.error .publicationUnobserved) := by
  have absent : Publication.Event.visible ∉ trace p := noSwap
  simp [handle,pre,absent]

theorem incomplete_publication (d : Decode) (k : Checks) (s : State) (c : Subject)
    (p : Publish) (rev : UInt64) (a r v : Bool) (limit : Nat) (pre : allows c c.before = true)
    (noSwap : ¬ installed p) :
    session d k s c p rev a r true v limit = (s,.undeterminedPublication) := by
  have h := no_local_install d k s c p rev a r v pre noSwap
  rw [session_result _ _ _ _ _ _ _ _ _ _ _ ?_,h]
  · rfl
  · intro out eq; rw [h] at eq; contradiction

end Kasumi.AdminExchange
