import Kasumi.McpTerminal
import Kasumi.Get

/-! From a dispatched modern CallToolResult through the HTTP middleware's
terminal handoff. The SDK supplies a finite HTTP body for the serialized
envelope, with header conversions as in McpTerminal.lean. -/
namespace Kasumi.McpToolExchange
open McpTerminal (Gates Admitted)
open McpTerminal.Source (Code Bytes Headers Frame)
open McpEnvelope (Payload envelope)
open RequestWire (utf8)

inductive Response where
  | bytes (body : Bytes)
  | denied (status : Nat) (error : Code)
  deriving DecidableEq

def reply (sent : Bool) : Except Code Bytes → Response
  | .ok bs => .bytes bs
  | .error err =>
    let code := McpTerminal.Source.releaseError sent err
    .denied (McpTerminal.Source.rejectionStatus code) code

/-- The terminal SDK body need not have one frame per serializer write. -/
structure Body where
  headers : Headers
  frames : List Frame

def send (g : Gates) (transport : Bytes → Body) (sent : Bool) (wire : Bytes) : Response :=
  let body := transport wire
  reply sent (McpTerminal.handoff g body.headers body.frames)

/-- The flag starts clear. Only the mutation arm sets it, immediately before
the database call, after successful argument decoding. -/
def dispatched (name : String) (reachedDatabaseCall : Bool) :=
  name == (Mcp.signature .mutate).1 && reachedDatabaseCall

def call (auth : ApiEntry.Auth) (allowed : List String) (origins : List (Option String))
    (bearer : List Bytes) (metadata : McpProtocol.Meta) (name : String) (id : McpEnvelope.Id)
    (execute : Mcp.Method → Payload) (g : Gates) (transport : Bytes → Body) (sent : Bool) :=
  ApiEntry.mcp auth allowed origins bearer fun _ =>
    (McpEnvelope.call metadata name id execute).map (send g transport (dispatched name sent))

theorem body_exact (g : Gates) (body : Body) (sent : Bool) (out : Bytes) :
    reply sent (McpTerminal.handoff g body.headers body.frames) = .bytes out ↔
      McpTerminal.contents body.frames = some out ∧
        ∃ source fence, Admitted g body.headers out.length source fence := by
  rw [← McpTerminal.handoff_exact]
  cases McpTerminal.handoff g body.headers body.frames <;> simp [reply]

private theorem routed (auth : ApiEntry.Auth) (allowed : List String) (origins : List (Option String))
    (headers : List Bytes) (metadata : McpProtocol.Meta) (tool : Mcp.Method) (id : McpEnvelope.Id)
    (execute : Mcp.Method → Payload) (g : Gates) (transport : Bytes → Body) (sent : Bool)
    (ho : ApiEntry.originAllowed allowed origins = true)
    (ha : ApiEntry.authenticate auth .bearer headers = .ok ())
    (hv : metadata.requested = some McpProtocol.protocol) (hc : metadata.complete = true) :
    call auth allowed origins headers metadata (Mcp.signature tool).1 id execute g transport sent =
      .dispatched (some (send g transport (dispatched (Mcp.signature tool).1 sent) (envelope id (execute tool).isError (execute tool).json))) := by
  have selected := (Mcp.dispatch_exact (Mcp.signature tool).1 (Mcp.signature tool).2 tool).2 rfl
  simp [call,ApiEntry.mcp,ho,ha,McpEnvelope.call,McpProtocol.handle,hv,hc,selected]

/-- An authenticated invocation of any of the five registered tools emits its
exact envelope iff the received terminal frames contain it and the actual
ownership, length and final release checks admit it. -/
theorem every_tool (auth : ApiEntry.Auth) (allowed : List String) (origins : List (Option String))
    (headers : List Bytes) (metadata : McpProtocol.Meta) (tool : Mcp.Method) (id : McpEnvelope.Id)
    (execute : Mcp.Method → Payload) (g : Gates) (transport : Bytes → Body) (sent : Bool)
    (ho : ApiEntry.originAllowed allowed origins = true)
    (ha : ApiEntry.authenticate auth .bearer headers = .ok ())
    (hv : metadata.requested = some McpProtocol.protocol) (hc : metadata.complete = true) :
    let wire := envelope id (execute tool).isError (execute tool).json
    let body := transport wire
    call auth allowed origins headers metadata (Mcp.signature tool).1 id execute g transport sent =
      .dispatched (some (.bytes wire)) ↔
    McpTerminal.contents body.frames = some wire ∧
      ∃ source fence, Admitted g body.headers wire.length source fence := by
  intro wire body
  rw [routed auth allowed origins headers metadata tool id execute g transport sent ho ha hv hc]
  simpa only [ApiEntry.Delivery.dispatched.injEq,Option.some.injEq] using body_exact g body (dispatched (Mcp.signature tool).1 sent) wire

theorem failure_classification (sent : Bool) (e : Code) :
    reply sent (.error e) =
      if sent then .denied 503 .UnknownOutcome else .denied (ApiEntry.challengeStatus e) e := by
  cases sent <;> cases e <;> rfl

/-- A late refusal under the original credential or policy epoch produces the
actual middleware error. For a dispatched mutation this is HTTP 503 with
UnknownOutcome. Reads and pre-dispatch refusals keep their database code. -/
theorem late_refusal (auth : ApiEntry.Auth) (allowed : List String) (origins : List (Option String))
    (headers : List Bytes) (metadata : McpProtocol.Meta) (tool : Mcp.Method) (id : McpEnvelope.Id)
    (execute : Mcp.Method → Payload) (g : Gates) (transport : Bytes → Body) (reached : Bool)
    (ho : ApiEntry.originAllowed allowed origins = true)
    (ha : ApiEntry.authenticate auth .bearer headers = .ok ())
    (hv : metadata.requested = some McpProtocol.protocol) (hc : metadata.complete = true)
    (source fence : Bool) (hs : g.source = .ok source) (hf : g.fence = .ok fence)
    (hw : g.withheld = .ok none) (marker : g.failedTransport = false) (e : Code)
    (refused : g.finalCheck fence = .error e) :
    let wire := envelope id (execute tool).isError (execute tool).json
    let body := transport wire
    McpTerminal.headersFit body.headers wire.length →
    (fence = true → g.reserve wire.length = .ok ()) →
    McpTerminal.contents body.frames = some wire →
    call auth allowed origins headers metadata (Mcp.signature tool).1 id execute g transport reached =
      .dispatched (some (if tool = .mutate ∧ reached then .denied 503 .UnknownOutcome
                        else .denied (ApiEntry.challengeStatus e) e)) := by
  intro wire body fit reserve read
  have failed := McpTerminal.final_refusal g body.headers body.frames wire source fence hs hf hw marker
    fit reserve read e refused
  rw [routed auth allowed origins headers metadata tool id execute g transport reached ho ha hv hc]
  change _ = ApiEntry.Delivery.dispatched (some _)
  unfold send
  change ApiEntry.Delivery.dispatched (some (reply (dispatched (Mcp.signature tool).1 reached)
    (McpTerminal.handoff g body.headers body.frames))) = _
  rw [failed,failure_classification]
  cases tool <;> cases reached <;> rfl

/-- Get's structured null refers to an authoritative absence in this
generation. Other results use their respective admitted serializers. -/
def getValue (doc : Get.Doc A → Bytes) (err : Code → Bytes)
    (result : Except Code (Get.Structured A)) : Payload :=
  match result with
  | .ok .null => ⟨false,utf8 "null"⟩
  | .ok (.document v) => ⟨false,doc v⟩
  | .error e => ⟨true,err e⟩

def executeGet (a : Get.Adapter A) (q : Get.Input)
    (doc : Get.Doc A → Bytes) (err : Code → Bytes) (other : Mcp.Method → Payload) (m : Mcp.Method) :=
  if m = .get then getValue doc err (Get.mcpGet a (.ok q)) else other m

theorem get_missing (a : Get.Adapter A) (db : Get.Engine A) (tenant : String) (q : Get.Input)
    (ok : Get.Gates a db tenant q) (s : Get.Collection A) (present : db.collections q.collection = some s)
    (absent : s.pinned q.id = .ok (some .missing))
    (release : db.release q.collection s.revision (db.strict || s.strict) = .ok ()) (admit : a.finalize none = .ok ())
    (doc : Get.Doc A → Bytes) (err : Code → Bytes) (other : Mcp.Method → Payload)
    (auth : ApiEntry.Auth) (allowed : List String) (origins : List (Option String)) (headers : List Bytes)
    (metadata : McpProtocol.Meta) (id : McpEnvelope.Id) (g : Gates) (transport : Bytes → Body)
    (ho : ApiEntry.originAllowed allowed origins = true) (ha : ApiEntry.authenticate auth .bearer headers = .ok ())
    (hv : metadata.requested = some McpProtocol.protocol) (hc : metadata.complete = true) :
    let wire := envelope id false (utf8 "null")
    call auth allowed origins headers metadata "kasumi_get" id (executeGet a q doc err other) g transport false =
      .dispatched (some (.bytes wire)) ↔
    McpTerminal.contents (transport wire).frames = some wire ∧
      ∃ source fence, Admitted g (transport wire).headers wire.length source fence := by
  intro wire
  have miss := (Get.current_directory_absent a db tenant q ok s present absent release admit (fun _ => ByteArray.empty)).2
  simpa only [Mcp.signature,executeGet,if_pos rfl,miss,getValue,wire] using
    every_tool auth allowed origins headers metadata .get id (executeGet a q doc err other) g transport false ho ha hv hc

end Kasumi.McpToolExchange
