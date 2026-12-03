import Kasumi.RequestWire
import Kasumi.ResponseWire
import Kasumi.ReceiptApi
import Kasumi.Collections
import Kasumi.Get

/-! From an SDK request through a decoded handler to a protobuf response,
before SDK application-level decoding and validation. The exchange uses
canonical uncompressed unary frames. JSON interpretation belongs to each handler. A handler failure is a typed status here. Encoding gRPC trailers and
transport delivery are outside this model. -/
namespace Kasumi.ApiExchange
open Kasumi.RequestWire (Bytes frame unframe)

inductive Failure (E : Type) where | request | handler (e : E) | reply
  deriving DecidableEq

def serve (q : RequestWire.Shape) (r : ResponseWire.Response)
    (run : RequestWire.Args q → Except E (ResponseWire.Args r)) (maxIn : Nat)
    (request : Bytes) : Except (Failure E) Bytes :=
  match (unframe maxIn request).bind (RequestWire.decode q) with
  | none => .error .request
  | some input => match run input with
    | .error e => .error (.handler e)
    | .ok result => .ok (frame ((ResponseWire.codec r).enc result))

def receive (r : ResponseWire.Response) (maxOut : Nat)
    (wire : Except (Failure E) Bytes) : Except (Failure E) (ResponseWire.Args r) :=
  match wire with
  | .error e => .error e
  | .ok bytes => match (unframe maxOut bytes).bind (ResponseWire.codec r).dec with
    | some result => .ok result
    | none => .error .reply

def exchange (q : RequestWire.Shape) (r : ResponseWire.Response)
    (run : RequestWire.Args q → Except E (ResponseWire.Args r)) (maxIn maxOut : Nat)
    (input : RequestWire.Args q) :=
  receive r maxOut (serve q r run maxIn (frame (RequestWire.encode q input)))

theorem exchange_result (q : RequestWire.Shape) (r : ResponseWire.Response)
    (run : RequestWire.Args q → Except E (ResponseWire.Args r)) (maxIn maxOut : Nat)
    (arg : RequestWire.Args q) (requestBound : (RequestWire.encode q arg).length < 2^32)
    (requestFits : (RequestWire.encode q arg).length ≤ maxIn)
    (replyFits : ∀ v, run arg = .ok v →
      ((ResponseWire.codec r).enc v).length ≤ maxOut ∧ ((ResponseWire.codec r).enc v).length < 2^32) :
    exchange q r run maxIn maxOut arg = (run arg).mapError Failure.handler := by
  unfold exchange serve
  rw [RequestWire.unary_roundtrip _ _ _ requestFits requestBound]
  dsimp only
  cases answer : run arg with
  | error e => rfl
  | ok v =>
    obtain ⟨fits,bounded⟩ := replyFits v answer
    simp [receive,RequestWire.unframe_frame _ _ fits bounded, Except.mapError]

theorem every_rpc_exchange (cmd : Native.Signature) (member : cmd ∈ Native.protocol) :
    ∃ q r qFields rFields, (cmd,q,qFields) ∈ RequestWire.descriptors ∧
    (cmd,r,rFields) ∈ ResponseWire.descriptors ∧
    ∀ (run : RequestWire.Args q → Except E (ResponseWire.Args r)) (i o : Nat) (arg : RequestWire.Args q),
      (RequestWire.encode q arg).length < 2^32 → (RequestWire.encode q arg).length ≤ i →
      (∀ v, run arg = .ok v → ((ResponseWire.codec r).enc v).length ≤ o ∧
        ((ResponseWire.codec r).enc v).length < 2^32) →
      exchange q r run i o arg = (run arg).mapError Failure.handler := by
  obtain ⟨q,fs,row,_⟩ := RequestWire.every_request_roundtrips cmd member
  obtain ⟨r,gs,col,_⟩ := ResponseWire.every_response_roundtrips cmd member
  exact ⟨q,r,fs,gs,row,col,exchange_result q r⟩

/-- The concrete Collections handler uses the verified tenant's registry entry.
It returns the ordered serialized definitions selected under the sampled policy. -/
def catalog (registry : String → Option (Collections.Reads P)) (c : Collections.Context)
    (codec : Collections.Codec P J) (effects : Bool) (_ : RequestWire.Args .empty) :
    Except Unit (ResponseWire.Args .CollectionsResponse) :=
  match Collections.serve registry .native c codec effects with
  | some (.native js) => .ok ⟨js.map (fun b => b.data.toList)⟩
  | _ => .error ()

theorem collections_exchange (registry : String → Option (Collections.Reads P)) (c : Collections.Context)
    (codec : Collections.Codec P J) (effects : Bool) (reads : Collections.Reads P)
    (routed : registry c.tenant = some reads) (tenant : c.tenant.startsWith "__kasumi_" = false)
    (gates : Collections.Gates c reads) (external : effects = true) (i o : Nat) :
    let values := (Collections.selected c reads.atBarrier reads.defs).map
      (fun d => (codec.bytes (codec.value d)).data.toList)
    let output : ResponseWire.Args .CollectionsResponse := ⟨values⟩
    ((ResponseWire.codec .CollectionsResponse).enc output).length ≤ o →
    ((ResponseWire.codec .CollectionsResponse).enc output).length < 2^32 →
    exchange .empty .CollectionsResponse (catalog registry c codec effects) i o () = .ok output := by
  dsimp only
  intro fits bounded
  let serialized := (Collections.selected c reads.atBarrier reads.defs).map (fun d => codec.bytes (codec.value d))
  have engine : Collections.call .native c reads codec effects = some (.native serialized) :=
    (Collections.response_exact ..).2 ⟨external,tenant,gates,rfl⟩
  have served := (Collections.registry_routing registry c .native codec effects (.native serialized)).2
    ⟨tenant,reads,routed,engine⟩
  have answer : catalog registry c codec effects () =
      .ok ⟨(Collections.selected c reads.atBarrier reads.defs).map (fun d => (codec.bytes (codec.value d)).data.toList)⟩ := by
    simp [catalog, served, serialized, List.map_map, Function.comp_def]
  rw [exchange_result _ _ _ _ _ _ (by decide) (Nat.zero_le i) ?_, answer]
  · rfl
  · intro v eq; rw [answer] at eq; cases eq; exact ⟨fits,bounded⟩

theorem get_request_fields :
    (⟨.Data, "get", "GetRequest", "GetResponse"⟩, .twoTexts, ["collection", "id"]) ∈ RequestWire.descriptors := by decide

def getOutput (row : Option Get.NativeDoc) : ResponseWire.Args .GetResponse :=
  ⟨row.map (fun d => ⟨d.id, d.version, d.bodyJSON.data.toList⟩)⟩

def get (a : Get.Adapter D) (enc : D → ByteArray) (input : RequestWire.Args .twoTexts) :
    Except Get.Code (ResponseWire.Args .GetResponse) :=
  (Get.nativeGet a enc ⟨input.1,input.2⟩).map getOutput

/-- A pinned-directory miss determines both wire replies independently of any
stale resident row. The SDK sees a protobuf GetResponse with an absent document,
whereas the successful MCP result carries null. -/
theorem get_directory_miss (a : Get.Adapter D) (g : Get.Engine D) (tenant : String) (q : Get.Input)
    (h : Get.Gates a g tenant q) (c : Get.Collection D) (selected : g.collections q.collection = some c)
    (miss : c.pinned q.id = .ok (some .missing))
    (release : g.release q.collection c.revision (g.strict || c.strict) = .ok ())
    (out : a.finalize none = .ok ()) (enc : D → ByteArray) (i o : Nat)
    (admitted : (RequestWire.encode .twoTexts (q.collection,q.id)).length ≤ i)
    (bounded : (RequestWire.encode .twoTexts (q.collection,q.id)).length < 2^32) :
    exchange .twoTexts .GetResponse (get a enc) i o (q.collection,q.id) = .ok ⟨none⟩ ∧
    Get.mcpGet a (.ok q) = .ok .null := by
  obtain ⟨native,mcp⟩ := Get.current_directory_absent a g tenant q h c selected miss release out enc
  have answer : get a enc (q.collection,q.id) = .ok ⟨none⟩ := by
    change (Get.nativeGet a enc q).map getOutput = _
    rw [native]
    rfl
  refine ⟨?_,mcp⟩
  rw [exchange_result _ _ _ _ _ _ bounded admitted ?_, answer]
  · rfl
  · intro v hv
    rw [answer] at hv
    cases hv
    rw [ResponseWire.present_empty_get_document.1]
    exact ⟨Nat.zero_le _, by decide⟩

theorem get_document (a : Get.Adapter D) (g : Get.Engine D) (tenant : String) (q : Get.Input)
    (h : Get.Gates a g tenant q) (c : Get.Collection D) (present : g.collections q.collection = some c)
    (point : Get.Point D) (selected : Get.selectPoint c q.id = .ok point) (doc : Get.Doc D)
    (loaded : Get.fetch g q.collection q.id point = .ok (some doc))
    (release : g.release q.collection c.revision (g.strict || c.strict) = .ok ())
    (out : a.finalize (some doc) = .ok ()) (enc : D → ByteArray) (i o : Nat)
    (admitted : (RequestWire.encode .twoTexts (q.collection,q.id)).length ≤ i)
    (bounded : (RequestWire.encode .twoTexts (q.collection,q.id)).length < 2^32) :
    let payload : ResponseWire.GetResponse := ⟨some ⟨doc.id,doc.version,(enc doc.body).data.toList⟩⟩
    ((ResponseWire.codec .GetResponse).enc payload).length ≤ o →
    ((ResponseWire.codec .GetResponse).enc payload).length < 2^32 →
    exchange .twoTexts .GetResponse (get a enc) i o (q.collection,q.id) = .ok payload := by
  dsimp only
  intro fits size
  have native := (Get.api_read a g tenant q h c present point selected (some doc) loaded release out enc).1
  have answer : get a enc (q.collection,q.id) =
      .ok ⟨some ⟨doc.id,doc.version,(enc doc.body).data.toList⟩⟩ := by
    change (Get.nativeGet a enc q).map getOutput = _
    rw [native]
    rfl
  rw [exchange_result _ _ _ _ _ _ bounded admitted ?_, answer]
  · rfl
  · intro v hv
    rw [answer] at hv
    cases hv
    exact ⟨fits,size⟩

def receiptOutput (n : ReceiptApi.NativeReply) : ResponseWire.ReceiptResponse :=
  ⟨n.outcome.map (fun
    | .committed contract rev versions => .committed ⟨rev,contract,versions.map (fun (k,v) => ⟨k,v⟩)⟩
    | .rejected code msg => .rejected ⟨code,msg⟩),
   n.requestDigest,n.scope.map (fun s => ⟨s.tenant,s.incarnation,s.principal⟩)⟩

def receipt (rt : ReceiptApi.Runtime) (tenant principal key : String) :
    Except Unit ResponseWire.ReceiptResponse :=
  match ReceiptApi.responses rt ⟨tenant,principal,key⟩ with
  | some (record,_) => .ok (receiptOutput record)
  | none => .error ()

theorem missing_receipt (rt : ReceiptApi.Runtime) (q : ReceiptApi.Request) (i o : Nat)
    (entry : rt.entryOK) (validKey : Get.validName q.key) (validActor : Get.validName q.principal)
    (tenant : q.tenant = rt.tenant) (missing : ReceiptApi.point rt.view (rt.hashPair q.principal q.key) = some none)
    (audited : rt.audit (if rt.strictAll then [none] else [])) (permission : rt.writeRelease none) (finalOK : rt.finalOK)
    (admitted : (RequestWire.encode .text q.key).length ≤ i) (bounded : (RequestWire.encode .text q.key).length < 2^32) :
    exchange .text .ReceiptResponse (receipt rt q.tenant q.principal) i o q.key = .ok ⟨none,"",none⟩ := by
  have result := (ReceiptApi.missing_result rt q).2 ⟨entry,validKey,validActor,tenant,missing,audited,permission,finalOK⟩
  have answer : receipt rt q.tenant q.principal q.key = .ok ⟨none,"",none⟩ := by
    unfold receipt; rw [show (ReceiptApi.Request.mk q.tenant q.principal q.key) = q from rfl,result]; rfl
  rw [exchange_result _ _ _ _ _ _ bounded admitted ?_, answer]
  · rfl
  · intro v hv; rw [answer] at hv; cases hv
    exact ⟨Nat.zero_le _,by decide⟩

theorem recorded_receipt (rt : ReceiptApi.Runtime) (q : ReceiptApi.Request) (r : ReceiptApi.Receipt)
    (retained : ReceiptApi.selected rt q = some (some r)) (i o : Nat)
    (admitted : (RequestWire.encode .text q.key).length ≤ i) (bounded : (RequestWire.encode .text q.key).length < 2^32) :
    let result := receiptOutput (ReceiptApi.native (some r))
    ((ResponseWire.codec .ReceiptResponse).enc result).length ≤ o →
    ((ResponseWire.codec .ReceiptResponse).enc result).length < 2^32 →
    exchange .text .ReceiptResponse (receipt rt q.tenant q.principal) i o q.key = .ok result ∧
      ReceiptApi.responses rt q = some (ReceiptApi.native (some r),.receipt r) := by
  dsimp only
  intro fits size
  have result := ReceiptApi.retained_result rt q r retained
  refine ⟨?_,result⟩
  have answer : receipt rt q.tenant q.principal q.key = .ok (receiptOutput (ReceiptApi.native (some r))) := by
    unfold receipt; rw [show (ReceiptApi.Request.mk q.tenant q.principal q.key) = q from rfl,result]
  rw [exchange_result _ _ _ _ _ _ bounded admitted ?_, answer]
  · rfl
  · intro v hv; rw [answer] at hv; cases hv; exact ⟨fits,size⟩

end Kasumi.ApiExchange
