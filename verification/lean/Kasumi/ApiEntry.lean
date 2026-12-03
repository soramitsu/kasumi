import Kasumi.ApiEntrySource
import Kasumi.Native
import Kasumi.Mcp
import Std

/-! Request headers as seen by a mounted native gRPC or MCP router.
A rejected request returns before the continuation that reserves decode memory,
polls the body and invokes the command. This observation permits denial audit
writes. Cryptographic checks, audit I/O and origin URL parsing are external. -/
namespace Kasumi.ApiEntry
open Kasumi.Client.Rust (DatabaseCode)
abbrev Bytes := List UInt8

def visible (b : UInt8) : Bool := (32 ≤ b && b < 127) || b == 9

def singletonText : List Bytes → Bytes
  | [v] => if v.all visible then v else []
  | _ => []

def bearerPrefix : Bytes := "Bearer ".toUTF8.data.toList

def token (headers : List Bytes) : Option Bytes := do
  let raw := singletonText headers
  guard (raw.take bearerPrefix.length == bearerPrefix)
  let t := raw.drop bearerPrefix.length
  guard (!t.isEmpty && t.length ≤ 16384 && !t.any (fun b => b == 9 || b == 32))
  pure t

theorem missing_token : token [] = none := by decide

theorem duplicate_token (a b : Bytes) (rest : List Bytes) :
    token (a :: b :: rest) = none := by rfl

theorem opaque_token (v : Bytes) (h : v.all visible = false) : token [v] = none := by
  simp only [token, singletonText, h, Bool.false_eq_true, ↓reduceIte]
  rfl

inductive Mode where | bearer | recovery deriving DecidableEq, Repr

structure Auth where
  clockAvailable : Bool
  localIssuer : Bool
  clientCertificate : Bool
  /-- Remaining verification and success-audit effects, for this connection. -/
  verifySigned : Mode → Bytes → Except DatabaseCode Unit

def checkedClaims (e : Auth) (m : Mode) (headers : List Bytes) : Except DatabaseCode Unit := do
  if !e.clockAvailable then throw .Unauthorized
  let some t := token headers | throw .Unauthorized
  e.verifySigned m t

def authenticate (e : Auth) (m : Mode) (headers : List Bytes) : Except DatabaseCode Unit :=
  if m == .recovery && !(e.clientCertificate && e.localIssuer) then .error .Unauthorized
  else checkedClaims e m headers

theorem invalid_bearer_denied (e : Auth) (m : Mode) (hs : List Bytes) (h : token hs = none) :
    authenticate e m hs = .error .Unauthorized := by
  unfold authenticate
  split
  · rfl
  · cases hc : e.clockAvailable <;> simp [checkedClaims, hc, h] <;> rfl

def mode (path : String) : Mode :=
  if path == "/kasumi.v1.KasumiAdmin/RecoverCredential" then .recovery else .bearer

def wireLimit (path : String) : Nat :=
  (if path == "/kasumi.v1.KasumiAdmin/ReadDataMemberCatalog" then 320 * 1024 + 5
   else 8 * 1024 * 1024 + 64 * 1024) + 5

/-- Exactly one u64 successfully parsed by Rust from the Content-Length headers.
An absent, opaque, overflowing or otherwise invalid number contributes none. -/
def declared : List (Option UInt64) → Option Nat
  | [some n] => some n.toNat
  | _ => none

inductive Delivery (α : Type) where
  | grpc (code : GrpcCode)
  | invalidOrigin
  | challenged (httpStatus : Nat) (code : DatabaseCode)
  | dispatched (result : α)
  deriving Repr, DecidableEq

/-- Native middleware for requests with a gRPC content type. 'next' includes
body admission, decoding, service selection, execution and release. -/
def native (e : Auth) (path : String) (authz : List Bytes)
    (len : List (Option UInt64)) (next : Unit → α) : Delivery α :=
  match authenticate e (mode path) authz with
  | .error c => .grpc (grpcCode c)
  | .ok () =>
    if (declared len).any (fun n => n > wireLimit path) then .grpc (grpcCode .ResourceExhausted)
    else .dispatched (next ())

theorem native_invalid (e : Auth) (path : String) (hs : List Bytes) (len) (next : Unit → α)
    (h : token hs = none) : native e path hs len next = .grpc .Unauthenticated := by
  simp [native, invalid_bearer_denied e _ _ h, grpcCode]

theorem all_routes_have_paths : paths.map Prod.fst = Kasumi.Native.protocol := by rfl

/-- Each declared command has a mounted-service path where malformed HTTP
credentials short-circuit independently of its content or business handler. -/
theorem all_registered_native_invalid (s : Kasumi.Native.Signature) (p : Kasumi.Native.Placement)
    (mounted : (Kasumi.Native.registered p s.service).isSome) (member : s ∈ Kasumi.Native.protocol)
    (e : Auth) (hs : List Bytes) (len) (bad : token hs = none) :
    ∃ path, (s, path) ∈ paths ∧ (Kasumi.Native.registered p s.service).isSome ∧
      ∀ next : Unit → α, native e path hs len next = .grpc .Unauthenticated := by
  rw [← all_routes_have_paths, List.mem_map] at member
  obtain ⟨⟨r, path⟩, hit, rfl⟩ := member
  exact ⟨path, hit, mounted, fun next => native_invalid e path hs len next bad⟩

theorem native_oversize (e : Auth) (path : String) (hs : List Bytes) (n : UInt64)
    (next : Unit → α) (ha : authenticate e (mode path) hs = .ok ()) (h : wireLimit path < n.toNat) :
    native e path hs [some n] next = .grpc .ResourceExhausted := by
  simp [native, ha, declared, h, grpcCode]

theorem native_limit_inclusive (e : Auth) (path : String) (hs : List Bytes) (n : UInt64)
    (next : Unit → α) (ha : authenticate e (mode path) hs = .ok ()) (h : n.toNat ≤ wireLimit path) :
    native e path hs [some n] next = .dispatched (next ()) := by
  simp [native, ha, declared, Nat.not_lt.mpr h]

/-- Origin entries stand for the results of HeaderValue::to_str and normalized_origin. -/
def originAllowed (allowed : List String) : List (Option String) → Bool
  | [] => true
  | [some o] => allowed.contains o
  | _ => false

def challengeStatus : DatabaseCode → Nat
  | .Unavailable | .AuditUnavailable | .UnknownOutcome | .ResourceExhausted | .Sealed => 503
  | .Conflict => 409 | .Forbidden => 403 | _ => 401

/-- 'challenged' includes the configured WWW-Authenticate challenge and no-store.
'invalidOrigin' denotes HTTP 403 with the invalid_origin error body. -/
def mcp (e : Auth) (allowed : List String) (origins : List (Option String))
    (hs : List Bytes) (next : Unit → α) : Delivery α :=
  if !originAllowed allowed origins then .invalidOrigin
  else match authenticate e .bearer hs with
    | .error c => .challenged (challengeStatus c) c
    | .ok () => .dispatched (next ())

theorem mcp_invalid (e : Auth) (a : List String) (origins) (hs) (next : Unit → α)
    (h : token hs = none) :
    mcp e a origins hs next = if originAllowed a origins then .challenged 401 .Unauthorized else .invalidOrigin := by
  cases ho : originAllowed a origins <;> simp [mcp, ho, invalid_bearer_denied e _ _ h, challengeStatus]

theorem all_registered_tools_invalid (method : Kasumi.Mcp.Method) (e : Auth) (allowed origins hs)
    (bad : token hs = none) (origin : originAllowed allowed origins) (next : Unit → α) :
    Kasumi.Mcp.dispatch (Kasumi.Mcp.signature method).1 = some ((Kasumi.Mcp.signature method).2, method) ∧
    mcp e allowed origins hs next = .challenged 401 .Unauthorized := by
  exact ⟨(Kasumi.Mcp.dispatch_exact _ _ _).mpr rfl, by rw [mcp_invalid e _ _ _ _ bad, if_pos origin]⟩

theorem mcp_multiple_origins (e : Auth) (allowed) (a b : Option String) (rest hs) (next : Unit → α) :
    mcp e allowed (a :: b :: rest) hs next = .invalidOrigin := by cases a <;> rfl

theorem recovery_requires_both (e : Auth) (hs len) (next : Unit → α)
    (h : e.clientCertificate = false ∨ e.localIssuer = false) :
    native e "/kasumi.v1.KasumiAdmin/RecoverCredential" hs len next = .grpc .Unauthenticated := by
  rcases h with hc | hl <;> simp [native, authenticate, mode, *, grpcCode]

inductive JValue where | string (s : String) | strings (ss : List String) deriving Repr, DecidableEq
abbrev Metadata := List (String × JValue)

/-- The two public GET routes on a successfully configured MCP router. Result
is the logical JSON object prior to Axum's serialization. -/
def publicGet (externalOAuth : Bool) (url issuer path : String) : Option Metadata :=
  if externalOAuth && metadataPaths.contains path then
    some (metadataKeys.zip [.string url, .strings [issuer], .strings ["kasumi:read", "kasumi:write"],
                            .strings ["header"]])
  else none

theorem discovery_exact (ext : Bool) (url issuer path : String) (document : Metadata) :
    publicGet ext url issuer path = some document ↔
      ext = true ∧
      (path = "/.well-known/oauth-protected-resource/mcp" ∨ path = "/.well-known/oauth-protected-resource") ∧
      document = [("resource", .string url), ("authorization_servers", .strings [issuer]),
              ("scopes_supported", .strings ["kasumi:read", "kasumi:write"]),
              ("bearer_methods_supported", .strings ["header"])] := by
  by_cases h₁ : path = "/.well-known/oauth-protected-resource/mcp" <;>
    by_cases h₂ : path = "/.well-known/oauth-protected-resource" <;>
    cases ext <;> simp_all [publicGet, metadataPaths, metadataKeys] <;> grind

end Kasumi.ApiEntry
