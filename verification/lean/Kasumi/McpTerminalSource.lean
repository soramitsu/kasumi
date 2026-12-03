-- Generated from mcp.rs by scripts/mcp_terminal.py.
import Kasumi.GetTypes
import Kasumi.McpProtocolSource

namespace Kasumi.McpTerminal.Source
abbrev Code := Get.Code
abbrev Bytes := List UInt8

def rejectionStatus : Code → Nat
  | .Unavailable | .AuditUnavailable | .UnknownOutcome | .ResourceExhausted | .Sealed => 503
  | .Conflict => 409
  | .Forbidden => 403
  | _ => 401

def releaseError (dispatched : Bool) (e : Code) : Code :=
  if dispatched then .UnknownOutcome else e

inductive Frame where
  | data (bytes : Bytes)
  | trailer
  | fault
  deriving DecidableEq

/-- Data and trailer frames in their HTTP body order. A fault denotes a failed poll. -/
def collect (cap expected : Nat) (acc : Bytes) : List Frame → Except Code Bytes
  | [] => if acc.length != expected then .error .Unavailable else .ok acc
  | .fault :: _ => .error .Unavailable
  | .trailer :: rest => collect cap expected acc rest
  | .data bs :: rest =>
    if bs.length > cap - acc.length then .error .ResourceExhausted
    else if bs.length > expected - acc.length then .error .Unavailable
    else collect cap expected (acc ++ bs) rest

/-- Header inputs are the results of Rust header conversion, media type
normalization and u64 parsing. An opaque media type counts as streaming. -/
structure Headers where
  media : List (Option String)
  hint : Option UInt64
  declared : List (Option UInt64)

def start (h : Headers) : Except Code Nat :=
  if h.media.any (fun m => m.isNone || m == some "text/event-stream") then .error .Unavailable
  else match h.hint with
    | none => .error .Unavailable
    | some length =>
      if length.toNat > McpProtocol.maxResponseBytes then .error .ResourceExhausted
      else if h.declared.isEmpty || h.declared == [some length] then .ok length.toNat
      else .error .Unavailable

end Kasumi.McpTerminal.Source
