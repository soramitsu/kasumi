import Kasumi.McpProtocolSource
import Kasumi.Mcp

namespace Kasumi.McpProtocol
inductive Command where
  | initialize | discover | ping | list (cursor : Option String) | callTool (name : String)
  deriving DecidableEq

structure Meta where
  requested : Option String
  sessionRequiresMeta : Bool
  complete : Bool -- result of rmcp's required-key type and presence checks
  sessionLegacy : Bool -- no negotiated version, or protocol supports initialize

structure Discovery where
  protocols : List String
  name : String
  version : String
  instructions : String
  tools : Bool
  ttlMs : Nat
  privateCache : Bool
  deriving DecidableEq

inductive Result where
  | unsupportedVersion | invalidParams | methodNotFound | credentialError
  | discovery (details : Discovery)
  | listed (names : List String) | dispatch (m : Kasumi.Mcp.Method) | empty
  deriving DecidableEq

def descriptor : Discovery := ⟨[protocol],serverName,serverVersion,instructions,true,0,true⟩

def handle (m : Command) (metadata : Meta) (verified read write : Bool) : Result :=
  let inlineMode := m != .initialize
  let requiredMeta := inlineMode && (m == .discover || metadata.sessionRequiresMeta ||
    metadata.requested.any (fun v => decide (v ≥ protocol)))
  if inlineMode && metadata.requested.any (· != protocol) then .unsupportedVersion
  else if requiredMeta && !metadata.complete then .invalidParams
  else match m with
    | .initialize => .methodNotFound
    | .discover => .discovery descriptor
    | .ping => if !requiredMeta && metadata.sessionLegacy then .empty else .methodNotFound
    | .list cursor =>
      if !verified then .credentialError else if cursor.isSome then .invalidParams
      else .listed (Kasumi.Mcp.discover read write)
    | .callTool name => match Kasumi.Mcp.dispatch name with
      | none => .invalidParams
      | some (_,met) => if verified then .dispatch met else .credentialError

theorem discover_details (metadata : Meta) (ok rd wr : Bool) (d : Discovery) :
    handle .discover metadata ok rd wr = .discovery d ↔
      metadata.requested.all (· == protocol) ∧ metadata.complete ∧ d = descriptor := by
  cases ver : metadata.requested with
  | none => cases h : metadata.complete <;> simp [handle,ver,h] <;> grind
  | some v =>
    by_cases yes : v = protocol <;> cases h : metadata.complete <;> simp [handle,ver,yes,h] <;> grind

theorem list_after_admission (m : Meta) (rd wr : Bool) (cursor : Option String)
    (version : m.requested = some protocol) (complete : m.complete = true) :
    handle (.list cursor) m true rd wr = (if cursor.isSome then .invalidParams else .listed (Kasumi.Mcp.discover rd wr)) := by
  cases cursor <;> simp [handle,version,complete]

theorem initialize_unsupported (metadata : Meta) (ok rd wr : Bool) :
    handle .initialize metadata ok rd wr = .methodNotFound := by simp [handle]

theorem modern_ping (metadata : Meta) (ok rd wr : Bool) (version : metadata.requested = some protocol)
    (complete : metadata.complete = true) : handle .ping metadata ok rd wr = .methodNotFound := by
  simp [handle,version,complete]

end Kasumi.McpProtocol
