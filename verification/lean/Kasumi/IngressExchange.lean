import Kasumi.TonicDispatch
import Kasumi.GrpcError

/-! Native failures before body admission. The server's refusal branch uses
api::status(error).into_http(). The observation is the SDK classification when
that status is delivered; metadata serialization can fall back to empty details.
No handler behavior, document contents or storage result is assumed. -/
namespace Kasumi.IngressExchange
open Kasumi.ApiEntry (Auth Bytes)
abbrev Code := Get.Code

def rejection (a : Auth) (path : String) (hs : List Bytes) (len : List (Option UInt64)) : Option Code :=
  match ApiEntry.authenticate a (ApiEntry.mode path) hs with
  | .error c => some c
  | .ok () => if (ApiEntry.declared len).any (fun n => n > ApiEntry.wireLimit path) then some .ResourceExhausted else none

theorem server (a : Auth) (path : String) (hs : List Bytes) (len : List (Option UInt64))
    (next : Unit → V) :
    ApiEntry.native a path hs len next =
      match rejection a path hs len with
      | some c => .grpc (ApiEntry.grpcCode c)
      | none => .dispatched (next ()) := by
  cases h : ApiEntry.authenticate a (ApiEntry.mode path) hs with
  | error c => simp [ApiEntry.native,rejection,h]
  | ok u =>
    cases u
    simp only [ApiEntry.native,rejection,h]
    split <;> rfl

def sdk (a : Auth) (path : String) (hs : List Bytes) (len : List (Option UInt64))
    (message : Code → String) (details : Bool) (next : Unit → V) : Except GrpcError.Observation V :=
  match rejection a path hs len with
  | some c => .error (GrpcError.observe (GrpcError.encode c (message c) details))
  | none => .ok (next ())

theorem classified (c : Code) (msg : String) (details : Bool) :
    GrpcError.observe (GrpcError.encode c msg details) =
    ⟨GrpcError.grpcCode c,if details then some c else none,
      if details then GrpcError.dbTransient c else GrpcError.transportTransient (GrpcError.grpcCode c)⟩ := by
  cases details
  · rfl
  · exact (GrpcError.exact_database_status _ _).1

/-- For every mounted RPC, a missing or malformed bearer takes priority over
an oversized declared body. The SDK sees Unauthenticated and classifies it as
nontransient whether or not the structured error detail is available. -/
theorem every_rpc_unauthenticated (cmd : Native.Signature) (known : cmd ∈ Native.protocol)
    (p : Native.Placement) (ep : Native.Endpoint) (mounted : Native.registered p cmd.service = some ep)
    (a : Auth) (hs : List Bytes) (len : List (Option UInt64)) (bad : ApiEntry.token hs = none) :
    ∃ path, TonicDispatch.pathFor cmd = some path ∧ TonicDispatch.methodAt p ep path = some cmd ∧
      ∀ (next : Unit → V) (msg : Code → String) (details : Bool),
        ApiEntry.native a path hs len next = .grpc .Unauthenticated ∧
        sdk a path hs len msg details next =
          .error ⟨.Unauthenticated,if details then some .Unauthorized else none,false⟩ := by
  obtain ⟨path,client,route,_⟩ := TonicDispatch.routes_to_implementation cmd known p ep mounted
  refine ⟨path,client,route,?_⟩
  intro next msg details
  refine ⟨ApiEntry.native_invalid _ _ _ _ _ bad,?_⟩
  rw [sdk,rejection,ApiEntry.invalid_bearer_denied _ _ _ bad]
  simp only [classified]
  cases details <;> rfl

theorem oversize (a : Auth) (path : String) (hs : List Bytes) (n : UInt64)
    (ok : ApiEntry.authenticate a (ApiEntry.mode path) hs = .ok ())
    (large : ApiEntry.wireLimit path < n.toNat)
    (msg : Code → String) (details : Bool) (next : Unit → V) :
    sdk a path hs [some n] msg details next =
      .error ⟨.ResourceExhausted,if details then some .ResourceExhausted else none,true⟩ := by
  simp only [sdk,rejection,ok,ApiEntry.declared,Option.any_some,decide_eq_true large,if_true,classified]
  cases details <;> rfl

end Kasumi.IngressExchange
