import Kasumi.McpProtocol
import Kasumi.ApiEntry
import Kasumi.GrpcErrorJson

/-! The JSON-RPC envelope counted by bounded_tool_result for modern MCP clients.
The structured value is supplied as its compact Serde JSON bytes. HTTP framing,
audit and the terminal authorization fence are downstream of this observation. -/
namespace Kasumi.McpEnvelope
open RequestWire (Bytes utf8)

inductive Id where
  | number (value : Int64)
  | text (value : String)

def encodeId : Id → Bytes
  | .number n => utf8 (toString n.toInt)
  | .text s => GrpcError.quoted s

def envelope (id : Id) (isError : Bool) (value : Bytes) : Bytes :=
  utf8 "{\"jsonrpc\":\"2.0\",\"id\":" ++ encodeId id ++
  utf8 ",\"result\":{\"resultType\":\"complete\",\"content\":[],\"structuredContent\":" ++ value ++
  utf8 (if isError then ",\"isError\":true}}" else ",\"isError\":false}}")

theorem string_id_preserved (id : String) (tail : Bytes) :
    GrpcError.readString (encodeId (.text id) ++ tail) = some (id,tail) :=
  GrpcError.quoted_exact _ _

inductive Error where | resourceExhausted | corruption deriving DecidableEq, Repr

/-- The sizes of the writes made by the serializer. A failed serializer can
return an error even if all its previous writes fitted. -/
def counter (limit : Nat) (completed : Bool) (used : Nat) : List Nat → Except Error Nat
  | [] => if completed then .ok used else .error .corruption
  | n :: rest =>
    if n > limit - used then .error .resourceExhausted else counter limit completed (used+n) rest

theorem counter_exact (limit used : Nat) (completed : Bool) (writes : List Nat) (ok : used ≤ limit) :
    counter limit completed used writes =
      if used + writes.sum > limit then .error .resourceExhausted
      else if completed then .ok (used+writes.sum) else .error .corruption := by
  induction writes generalizing used with
  | nil => simp [counter,Nat.not_lt.mpr ok]
  | cons n rest ih =>
    by_cases over : n > limit-used
    · have total : used + (n + rest.sum) > limit := by omega
      simp [counter,over,total]
    · have fits : used+n ≤ limit := by omega
      simp [counter,over,ih _ fits,Nat.add_assoc]

/-- Every chunking of the same serialized envelope produces the same decision,
including equality at the 16 MiB ceiling. The ID and the structured value both
consume the limit. A serializer failure before exceeding it is Corruption. -/
theorem bounded_tool_result (id : Id) (isError : Bool) (value : Bytes) (writes : List Nat)
    (partition : writes.sum = (envelope id isError value).length) :
    counter McpProtocol.maxResponseBytes true 0 writes =
      if (envelope id isError value).length ≤ McpProtocol.maxResponseBytes then
        .ok (envelope id isError value).length else .error .resourceExhausted := by
  rw [counter_exact _ _ _ _ (Nat.zero_le _),partition]
  simp only [Nat.zero_add, if_true]
  split <;> split <;> first | rfl | omega

/-- Response produced for the selected tool by its authorized database call.
The error payload includes the structured database error and leader hint. -/
structure Payload where
  isError : Bool
  json : Bytes

def call (metadata : McpProtocol.Meta) (name : String) (id : Id)
    (handler : Mcp.Method → Payload) : Option Bytes :=
  match McpProtocol.handle (.callTool name) metadata true false false with
  | .dispatch selected => let v := handler selected; some (envelope id v.isError v.json)
  | _ => none

theorem every_tool_envelope (tool : Mcp.Method) (metadata : McpProtocol.Meta) (id : Id)
    (auth : ApiEntry.Auth) (allowed : List String) (origins : List (Option String))
    (headers : List ApiEntry.Bytes) (handler : Mcp.Method → Payload)
    (origin : ApiEntry.originAllowed allowed origins = true)
    (authenticated : ApiEntry.authenticate auth .bearer headers = .ok ())
    (version : metadata.requested = some McpProtocol.protocol) (complete : metadata.complete = true) :
    let out := handler tool
    ApiEntry.mcp auth allowed origins headers
      (fun _ => call metadata (Mcp.signature tool).1 id handler) =
      .dispatched (some (envelope id out.isError out.json)) := by
  have selected := (Mcp.dispatch_exact (Mcp.signature tool).1 (Mcp.signature tool).2 tool).2 rfl
  simp [ApiEntry.mcp,origin,authenticated,call,McpProtocol.handle,version,complete,selected]

end Kasumi.McpEnvelope
