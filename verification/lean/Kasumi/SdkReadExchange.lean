import Kasumi.ApiExchange
import Kasumi.SdkReplyReads

/-! The SDK's bounded literal reader consumes the response payload directly.
The outer Option records successful transport and decoding; a returned Get
miss has a separate inner none. Final clock and cancellation checks are
external to the literal reader. -/
namespace Kasumi.SdkReadExchange
open RequestWire (Bytes Shape Args frame unframe)

def literal (q : Shape) (r : ResponseWire.Response)
    (handler : Args q → Except E (ResponseWire.Args r)) (i o : Nat) (arg : Args q)
    (read : Bytes → Option V) : Option V :=
  (ApiExchange.serve q r handler i (frame (RequestWire.encode q arg))).toOption.bind
    (fun message => (unframe o message).bind read)

/-- A successful exchange from this server uniquely determines the actual
bytes delivered to a literal reader. This avoids re-encoding an SDK result. -/
theorem literal_of_response (q : Shape) (r : ResponseWire.Response)
    (handler : Args q → Except E (ResponseWire.Args r)) (i o : Nat) (arg : Args q)
    (v : ResponseWire.Args r) (read : Bytes → Option V)
    (ok : ApiExchange.exchange q r handler i o arg = .ok v) :
    literal q r handler i o arg read = read ((ResponseWire.codec r).enc v) := by
  unfold literal
  unfold ApiExchange.exchange ApiExchange.serve ApiExchange.receive at ok
  unfold ApiExchange.serve
  cases request : (unframe i (frame (RequestWire.encode q arg))).bind (RequestWire.decode q) with
  | none => simp [request] at ok
  | some decoded =>
    cases response : handler decoded with
    | error e => simp [request,response] at ok
    | ok actual =>
      cases received : unframe o (frame ((ResponseWire.codec r).enc actual)) with
      | none => simp [request,response,received] at ok
      | some raw =>
        have same := RequestWire.unframe_payload _ _ _ received
        subst raw
        simp [request,response,received,(ResponseWire.codec r).law] at ok
        subst v
        simp [response,Except.toOption,received]

theorem get_miss (a : Get.Adapter D) (g : Get.Engine D) (tenant : String) (q : Get.Input)
    (h : Get.Gates a g tenant q) (c : Get.Collection D) (selected : g.collections q.collection = some c)
    (miss : c.pinned q.id = .ok (some .missing))
    (release : g.release q.collection c.revision (g.strict || c.strict) = .ok ())
    (out : a.finalize none = .ok ()) (enc : D → ByteArray) (i o : Nat)
    (admitted : (RequestWire.encode .twoTexts (q.collection,q.id)).length ≤ i)
    (bounded : (RequestWire.encode .twoTexts (q.collection,q.id)).length < 2^32)
    (limit : Nat) (parse : String → Bytes → Option V) :
    literal .twoTexts .GetResponse (ApiExchange.get a enc) i o (q.collection,q.id)
      (SdkReply.Reads.getCanonical q.id limit parse) = some none ∧ Get.mcpGet a (.ok q) = .ok .null := by
  obtain ⟨native,mcp⟩ := ApiExchange.get_directory_miss a g tenant q h c selected miss release out enc i o admitted bounded
  exact ⟨(literal_of_response _ _ _ _ _ _ _ _ native).trans (SdkReply.Reads.get_missing ..),mcp⟩

theorem get_document (a : Get.Adapter D) (g : Get.Engine D) (tenant : String) (q : Get.Input)
    (h : Get.Gates a g tenant q) (c : Get.Collection D) (present : g.collections q.collection = some c)
    (point : Get.Point D) (selected : Get.selectPoint c q.id = .ok point) (doc : Get.Doc D)
    (loaded : Get.fetch g q.collection q.id point = .ok (some doc))
    (release : g.release q.collection c.revision (g.strict || c.strict) = .ok ())
    (out : a.finalize (some doc) = .ok ()) (enc : D → ByteArray) (i o : Nat)
    (admitted : (RequestWire.encode .twoTexts (q.collection,q.id)).length ≤ i)
    (bounded : (RequestWire.encode .twoTexts (q.collection,q.id)).length < 2^32)
    (name : doc.id ≠ "") (revision : doc.version ≠ 0) (body : (enc doc.body).data.toList ≠ [])
    (limit : Nat) (parse : String → Bytes → Option V) :
    let bytes := (enc doc.body).data.toList
    let payload : ResponseWire.GetResponse := ⟨some ⟨doc.id,doc.version,bytes⟩⟩
    ((ResponseWire.codec .GetResponse).enc payload).length ≤ o →
    ((ResponseWire.codec .GetResponse).enc payload).length < 2^32 →
    literal .twoTexts .GetResponse (ApiExchange.get a enc) i o (q.collection,q.id)
      (SdkReply.Reads.getCanonical q.id limit parse) =
      (if (RequestWire.utf8 doc.id).length ≤ limit ∧ doc.id = q.id then
        (parse doc.id bytes).map (fun value => some (SdkReply.Reads.Doc.mk doc.id doc.version value)) else none) := by
  dsimp only
  intro fits size
  have native := ApiExchange.get_document a g tenant q h c present point selected doc loaded release out enc i o admitted bounded fits size
  rw [literal_of_response _ _ _ _ _ _ _ _ native]
  exact SdkReply.Reads.get_present _ _ _ _ _ _ name revision body

theorem collections (registry : String → Option (Collections.Reads P)) (c : Collections.Context)
    (codec : Collections.Codec P J) (effects : Bool) (reads : Collections.Reads P)
    (routed : registry c.tenant = some reads) (tenant : c.tenant.startsWith "__kasumi_" = false)
    (gates : Collections.Gates c reads) (external : effects = true) (i o limit : Nat) (budget : B)
    (consume : B → Bytes → Option (B × V)) :
    let values := (Collections.selected c reads.atBarrier reads.defs).map
      (fun d => (codec.bytes (codec.value d)).data.toList)
    let payload : ResponseWire.CollectionsResponse := ⟨values⟩
    ((ResponseWire.codec .CollectionsResponse).enc payload).length ≤ o →
    ((ResponseWire.codec .CollectionsResponse).enc payload).length < 2^32 →
    literal .empty .CollectionsResponse (ApiExchange.catalog registry c codec effects) i o ()
      (fun bytes => (ResponseWire.unpack bytes).bind (SdkReply.Reads.definitions limit consume 0 budget)) =
      SdkReply.Reads.readList limit consume 0 budget values := by
  dsimp only
  intro fits size
  have native := ApiExchange.collections_exchange registry c codec effects reads routed tenant gates external i o fits size
  rw [literal_of_response _ _ _ _ _ _ _ _ native]
  exact SdkReply.Reads.collections_in_order ..

end Kasumi.SdkReadExchange
