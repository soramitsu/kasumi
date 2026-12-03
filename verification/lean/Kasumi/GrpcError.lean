import Kasumi.GrpcErrorJson
import Kasumi.GrpcErrorSource
import Kasumi.ApiExchange

/-! Database failures at the native Status boundary. The canonical model
includes serde_json error detail bytes and the public SDK's retry classifier.
It starts at a tonic Status, after a valid transport exchange has delivered
its message, details and admitted metadata. HTTP/2 transport, base64 and
percent encoding, and serde's other accepted JSON spellings are external. -/
namespace Kasumi.GrpcError
open Kasumi.RequestWire (Bytes)

/-- Long public error text is cut only at a UTF-8 character boundary. -/
def prefixBytes : Nat → List Char → String
  | _, [] => ""
  | n, c::rest => if c.utf8Size ≤ n then String.singleton c ++ prefixBytes (n-c.utf8Size) rest else ""

def boundedMessage (s : String) : String :=
  if s.utf8ByteSize > maxMessage then prefixBytes (maxMessage-3) s.toList ++ "..." else s

private theorem prefix_bound (n : Nat) (cs : List Char) : (prefixBytes n cs).utf8ByteSize ≤ n := by
  induction cs generalizing n with
  | nil => simp [prefixBytes]
  | cons c cs ih =>
    unfold prefixBytes
    split
    · rename_i small
      have bound := ih (n-c.utf8Size)
      rw [String.utf8ByteSize_append,String.utf8ByteSize_singleton]
      omega
    · simp

theorem message_bounded (s : String) : (boundedMessage s).utf8ByteSize ≤ maxMessage := by
  unfold boundedMessage
  split
  · have bound := prefix_bound (maxMessage-3) s.toList
    rw [String.utf8ByteSize_append]
    have dots : "...".utf8ByteSize = 3 := rfl
    rw [dots]
    unfold maxMessage at *
    omega
  · omega

theorem message_stable (s : String) : boundedMessage (boundedMessage s) = boundedMessage s := by
  change (if (boundedMessage s).utf8ByteSize > maxMessage then _ else boundedMessage s) = _
  rw [if_neg (Nat.not_lt_of_ge (message_bounded s))]

structure Meta where
  /-- Value of the optional authenticated leader hint. -/
  leader : Option UInt64 := none
  /-- Bytes supplied under the callback header, compared with literal ASCII "1". -/
  callback : Option String := none
  deriving DecidableEq

structure Status where
  grpc : Grpc
  message : String
  details : Bytes
  metadata : Meta := {}
  hasSource : Bool := false

def encode (c : Code) (raw : String) (serialized : Bool) : Status :=
  let msg := boundedMessage raw
  ⟨grpcCode c,msg,if serialized then encodeDetails c msg else [],{},false⟩

/-- This projection specializes serde's fallible decoder to the canonical
details that the server emits, including its empty-details fallback. -/
def canonicalDatabase (s : Status) : Option Code := (readDetails s.details).map Prod.fst

def transient (grpc : Grpc) (database : Option Code) : Bool :=
  match database with | some c => dbTransient c | none => transportTransient grpc

structure Observation where
  grpc : Grpc
  database : Option Code
  canRetry : Bool
  deriving DecidableEq

/-- For arbitrary peer-generated detail bytes the actual serde parse result
is supplied explicitly, including None on absent or invalid JSON. -/
def classify (s : Status) (parsed : Option Code) : Observation :=
  ⟨s.grpc,parsed,transient s.grpc parsed⟩

def observe (s : Status) := classify s (canonicalDatabase s)

theorem exact_database_status (c : Code) (raw : String) :
    observe (encode c raw true) = ⟨grpcCode c,some c,dbTransient c⟩ ∧
    (encode c raw true).message = boundedMessage raw ∧
    readDetails (encode c raw true).details = some (c,boundedMessage raw) := by
  simp [observe,classify,canonicalDatabase,encode,transient,details_exact]

theorem lost_details (c : Code) (msg : String) (metadata : Meta) :
    observe {encode c msg false with metadata := metadata} =
      ⟨grpcCode c,none,transportTransient (grpcCode c)⟩ := by
  rfl

theorem details_take_precedence (s : Status) (parsed : Code) :
    (classify s (some parsed)).canRetry = dbTransient parsed ∧
    (classify s none).canRetry = transportTransient s.grpc := ⟨rfl,rfl⟩

theorem same_grpc_different_retry (msg : String) :
    (observe (encode .QuotaExceeded msg true)).canRetry = false ∧
    (observe (encode .QuotaExceeded msg false)).canRetry = true ∧
    (observe (encode .ResourceExhausted msg true)).canRetry = true ∧
    (observe (encode .AuditUnavailable msg true)).canRetry = false ∧
    (observe (encode .AuditUnavailable msg false)).canRetry = true := by
  simp only [(exact_database_status _ msg).1]
  exact ⟨rfl,rfl,rfl,rfl,rfl⟩

theorem retry_changed_iff (c : Code) (msg : String) :
    (observe (encode c msg true)).canRetry ≠ (observe (encode c msg false)).canRetry ↔
      c = .QuotaExceeded ∨ c = .AuditUnavailable := by
  rw [(exact_database_status c msg).1]
  change dbTransient c ≠ transportTransient (grpcCode c) ↔ _
  cases c <;> decide

def plain (g : Grpc) (msg : String) : Status := ⟨g,msg,[],{},false⟩

theorem unauthenticated_with_and_without_details (msg : String) :
    observe (encode .Unauthorized msg true) = ⟨.Unauthenticated,some .Unauthorized,false⟩ ∧
    observe (plain .Unauthenticated msg) = ⟨.Unauthenticated,none,false⟩ :=
  ⟨(exact_database_status _ _).1,rfl⟩

structure Hint where
  databaseAvailable : Bool
  localGroup : Bool
  generationAvailable : Bool
  principalHasIntersectingGrant : Bool
  leader : Option UInt64
  approved : UInt64 → Bool -- returns false if the approved-node lock failed
  metadataEncodable : Bool

def hint (c : Code) (h : Hint) : Option UInt64 :=
  if (c == .Unavailable || c == .UnknownOutcome) && h.databaseAvailable && !h.localGroup &&
      h.generationAvailable && h.principalHasIntersectingGrant && h.metadataEncodable
  then h.leader.filter h.approved else none

def routed (c : Code) (msg : String) (serialized : Bool) (h : Hint) : Status :=
  {encode c msg serialized with metadata := {leader := hint c h}}

theorem hint_requires_authorized_leader (c : Code) (h : Hint) (leader : UInt64)
    (has : hint c h = some leader) : (c = .Unavailable ∨ c = .UnknownOutcome) ∧
    h.databaseAvailable ∧ h.localGroup = false ∧ h.generationAvailable ∧ h.principalHasIntersectingGrant ∧
    h.metadataEncodable ∧ h.leader = some leader ∧ h.approved leader := by
  unfold hint at has
  split at has <;> simp_all [Option.filter_eq_some_iff]

theorem custom_metadata_does_not_replace_details (c : Code) (msg : String) (m : Meta) (ok : Bool) :
    observe {encode c msg ok with metadata := m} = observe (encode c msg ok) := rfl

def phaseReader (c : Code) (msg : String) (serialized : Bool) : Status :=
  {encode c msg serialized with metadata := {
    callback := if c == .Unavailable && msg == callbackReason then some "1" else none}}

def inactive (s : Status) (database : Option Code) : Bool :=
  s.grpc == .Unavailable && !s.hasSource && s.metadata.callback == some "1" &&
    s.message == callbackReason && database == some .Unavailable

theorem callback_identity (c : Code) (msg : String) (serialized : Bool) :
    let s := phaseReader c msg serialized
    inactive s (canonicalDatabase s) = true ↔ c = .Unavailable ∧ msg = callbackReason ∧ serialized := by
  have empty : readDetails [] = none := rfl
  have bound : callbackReason.utf8ByteSize ≤ maxMessage := by decide
  have unchanged : boundedMessage callbackReason = callbackReason := by
    simp [boundedMessage,Nat.not_lt_of_ge bound]
  cases serialized
  · simp [inactive,phaseReader,canonicalDatabase,encode,empty]
  · simp [inactive,phaseReader,canonicalDatabase,encode,details_exact]
    constructor
    · rintro ⟨⟨⟨_,tag,reason⟩,_⟩,_⟩
      exact ⟨tag,reason⟩
    · rintro ⟨rfl,rfl⟩
      exact ⟨⟨⟨rfl,rfl,rfl⟩,unchanged⟩,rfl⟩

theorem dropped_marker_loses_callback (s : Status) (parsed : Option Code) :
    inactive {s with metadata := {s.metadata with callback := none}} parsed = false := by simp [inactive]

/-- Bounded reads keep the two codes when normalizing an admitted transport
failure. The result contains no peer-provided message, header, or error source. -/
structure Normalized where
  grpc : Grpc
  database : Option Code
  deriving DecidableEq

def normalize (s : Status) (db : Option Code) : Normalized := ⟨s.grpc,db⟩

theorem normalized_classification (s : Status) (parsed : Option Code) :
    let n := normalize s parsed
    ⟨n.grpc,n.database,transient n.grpc n.database⟩ = classify s parsed := rfl

inductive ClientForm where
  | transport (s : Status)
  | decodeRejected (failure : Normalized)

def reportedCallback : ClientForm → Bool
  | .transport s => inactive s (canonicalDatabase s)
  | .decodeRejected _ => false

theorem normalized_callback (s : Status) (parsed : Option Code) :
    reportedCallback (.decodeRejected (normalize s parsed)) = false := rfl

/-- An oversized initial header block is withheld from Tonic by the SDK body
wrapper. It installs a local ResourceExhausted error body instead. The actual
HTTP/2 traversal and subsequent delivery of that body error are external. -/
def metadataSize (lengths : List (Nat × Nat)) : Nat :=
  (lengths.map (fun (k,v) => k+v+64)).sum

def admitInitial (lengths : List (Nat × Nat)) (headers : Status) : Except Grpc Status :=
  if metadataSize lengths > metadataBound then .error .ResourceExhausted else .ok headers

theorem rejected_headers_withhold_status (lens : List (Nat × Nat)) (s : Status)
    (oversized : metadataSize lens > metadataBound) : admitInitial lens s = .error .ResourceExhausted := by
  simp [admitInitial,oversized]

def acknowledge (committed : Bool) (release : Except Code Unit) : Except Code Unit :=
  match release with
  | .ok () => .ok ()
  | .error e => .error (if committed then .UnknownOutcome else e)

/-- The separate mutation_release helper does not reinterpret every error. -/
def mutationRelease (e : Code) : Code := if releaseFenced e then .UnknownOutcome else e

theorem mutation_release_unknown_iff (e : Code) : mutationRelease e = .UnknownOutcome ↔
    e = .UnknownOutcome ∨ e = .Conflict ∨ e = .Unauthorized ∨ e = .Unavailable ∨ e = .Corruption := by
  cases e <;> decide

theorem postcommit_unknown (e : Code) (msg : String) :
    acknowledge true (.error e) = .error .UnknownOutcome ∧
    observe (encode .UnknownOutcome msg true) = ⟨.Unavailable,some .UnknownOutcome,true⟩ ∧
    observe (encode .UnknownOutcome msg false) = ⟨.Unavailable,none,true⟩ :=
  ⟨rfl,(exact_database_status _ _).1,rfl⟩

/-- Both public authority-pool unresolved outcomes construct a typed local
Status. Their static text fits the database message budget. -/
theorem pool_unresolved (msg : String) (origin : msg = commandUnresolved ∨ msg = lifecycleUnresolved) :
    (encode .UnknownOutcome msg true).message = msg ∧
    observe (encode .UnknownOutcome msg true) = ⟨.Unavailable,some .UnknownOutcome,true⟩ := by
  refine ⟨?_,(exact_database_status _ _).1⟩
  rcases origin with rfl | rfl <;> rfl

/-- Compose the error channel of an admitted request with the real native
status classifier. Local framing failures remain separate. -/
def observedExchange (q : RequestWire.Shape) (r : ResponseWire.Response)
    (run : RequestWire.Args q → Except Code (ResponseWire.Args r))
    (i o : Nat) (a : RequestWire.Args q) (text : String) (serialized : Bool) : Option Observation :=
  match ApiExchange.exchange q r run i o a with
  | .error (.handler e) => some (observe (encode e text serialized))
  | _ => none

theorem handler_refusal (q : RequestWire.Shape) (r : ResponseWire.Response)
    (run : RequestWire.Args q → Except Code (ResponseWire.Args r))
    (i o : Nat) (a : RequestWire.Args q) (text : String) (c : Code) (h : run a = .error c)
    (fits : (RequestWire.encode q a).length ≤ i) (bounded : (RequestWire.encode q a).length < 2^32) :
    observedExchange q r run i o a text true = some ⟨grpcCode c,some c,dbTransient c⟩ := by
  have exchanged := ApiExchange.exchange_result q r run i o a bounded fits (fun v hv => by simp [h] at hv)
  rw [observedExchange, exchanged, h]
  exact congrArg some (exact_database_status c text).1

end Kasumi.GrpcError
