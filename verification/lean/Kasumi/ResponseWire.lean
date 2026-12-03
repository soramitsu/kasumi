import Kasumi.ResponseWireSource

/-! Canonical uncompressed successful unary replies. The schema determines every
protobuf type, tag, field order and presence rule. Each JSON payload is carried
as bytes. This theorem concerns the typed protobuf value before application
validation. It includes arbitrary byte strings and all IEEE-754 bit patterns.
gRPC error trailers, compression and noncanonical protobuf inputs lie outside
this format. The proof assumes the installed prost/tonic implementations follow
the wire conventions for the dependency versions pinned by the source check. -/
namespace Kasumi.ResponseWire
open Kasumi.RequestWire (Bytes frame unframe)

theorem descriptors_complete : descriptors.map Prod.fst = Kasumi.Native.protocol := by rfl

theorem response_roundtrip (r : Response) (v : Args r) :
    (codec r).dec ((codec r).enc v) = some v := (codec r).law v

theorem encoding_injective (r : Response) {a b : Args r} (h : (codec r).enc a = (codec r).enc b) :
    a = b := by
  have eq := congrArg (codec r).dec h
  simpa using eq

theorem every_response_roundtrips (cmd : Kasumi.Native.Signature) (mem : cmd ∈ Kasumi.Native.protocol) :
    ∃ r fields, (cmd,r,fields) ∈ descriptors ∧
    ∀ (v : Args r) (limit : Nat), ((codec r).enc v).length ≤ limit →
    ((codec r).enc v).length < 2^32 →
    (unframe limit (frame ((codec r).enc v))).bind (codec r).dec = some v := by
  rw [← descriptors_complete,List.mem_map] at mem
  obtain ⟨⟨sig,r,fields⟩,row,rfl⟩ := mem
  refine ⟨r,fields,row,?_⟩
  intro v limit admitted bounded
  rw [Kasumi.RequestWire.unframe_frame _ _ admitted bounded]
  exact (codec r).law v

theorem present_empty_get_document :
    (codec .GetResponse).enc ⟨none⟩ = [] ∧
    (codec .GetResponse).enc ⟨some ⟨"",0,[]⟩⟩ = [10,0] := by
  simp [codec, message, pack, group, encodeAtom, key, implicitDefault, present, submessage, bytes,
    text, unsigned, Kasumi.RequestWire.utf8, Kasumi.RequestWire.varint, codecGetResponse,
    codecDocument]

theorem empty_repeated_entries_preserve_multiplicity :
    (codec .CollectionsResponse).enc ⟨[[],[]]⟩ = [10,0,10,0] ∧
    (codec .WriteReceipt).enc ⟨0,"",[⟨"",0⟩,⟨"",0⟩]⟩ = [26,0,26,0] := by
  simp [codec, message, pack, group, encodeAtom, key, implicitDefault, repeated, submessage, bytes,
    text, unsigned, Kasumi.RequestWire.utf8, Kasumi.RequestWire.varint, codecCollectionsResponse,
    codecVersionEntry, codecWriteReceipt]

theorem query_presence_and_zero_score :
    (codec .QueryResponse).enc ⟨0,[⟨none,none⟩],[[]],some ""⟩ = [18,0,26,0,34,0] ∧
    (codec .QueryResponse).enc ⟨0,[⟨none,some ⟨0,0,0,0⟩⟩],[],none⟩ =
      [18,5,21,0,0,0,0] := by
  simp [codec, message, pack, group, encodeAtom, key, implicitDefault, present, repeated,
    submessage, bytes, text, unsigned, floatBits, Kasumi.RequestWire.utf8,
    Kasumi.RequestWire.varint, codecDocument, codecQueryResponse, codecQueryRow]

theorem receipt_presence_and_oneof :
    (codec .ReceiptResponse).enc ⟨none,"",none⟩ = [] ∧
    (codec .ReceiptResponse).enc ⟨some (.committed ⟨0,"",[]⟩),"",none⟩ = [10,0] ∧
    (codec .ReceiptResponse).enc ⟨some (.rejected ⟨"",""⟩),"",some ⟨"","",""⟩⟩ =
      [18,0,34,0] := by
  simp [codec, message, pack, group, encodeAtom, key, implicitDefault, present, repeated,
    submessage, text, unsigned, Kasumi.RequestWire.utf8, Kasumi.RequestWire.varint,
    codecVersionEntry, codecWriteReceipt, codecReceiptResponse, codecDatabaseError,
    codecMutationReceiptScope, Outcome.commit, Outcome.refusal]

end Kasumi.ResponseWire
