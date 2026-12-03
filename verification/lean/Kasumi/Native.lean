import Kasumi.NativeExtracted
import Std

/-! # Native RPC registration

Both signature lists are sorted on extraction. One comes from protobuf, the
other from Rust trait impls, including the concrete request and return types.
Endpoint placement is conditional on a running listener and on successful
construction of its router. Service bodies and the tonic implementation of
gRPC dispatch are outside this projection.
-/
namespace Kasumi.Native

theorem signatures_match : protocol = implementation := by rfl

theorem every_rpc_implemented (rpc : Signature) :
    rpc ∈ protocol ↔ rpc ∈ implementation := by rw [signatures_match]

/-- Each service-qualified RPC name denotes one request/response contract.
Unqualified names such as Execute and Receipt occur in more than one service. -/
theorem unique_signatures :
    (protocol.map (fun s => (s.service, s.method))).Nodup := by
  set_option maxRecDepth 16384 in
  set_option maxHeartbeats 6000000 in decide

theorem data_listener_iff (rpc : Signature) (p : Placement) :
    registered p rpc.service = some .data ↔ rpc.service = .Data := by
  cases rpc with
  | mk service method request response =>
    cases service <;> simp [registered] <;> split <;> decide

theorem authority_listener_iff (rpc : Signature) (p : Placement) :
    registered p rpc.service = some .authority ↔ rpc.service = .Authority := by
  cases rpc with
  | mk service method request response =>
    cases service <;> simp [registered] <;> split <;> decide

/-- The three optional services share the admin listener. Recovery control
requires both the lifecycle signer and the hosted recovery configuration. -/
theorem admin_listener_iff (rpc : Signature) (p : Placement) :
    registered p rpc.service = some .admin ↔
      rpc.service = .Admin ∨
      (rpc.service = .LifecycleControl ∧ p.lifecycleSigner = true) ∨
      (rpc.service = .RecoveryControl ∧ p.lifecycleSigner = true ∧ p.recovery = true) ∨
      (rpc.service = .TargetRecovery ∧ p.target = true) := by
  cases rpc with
  | mk service method request response =>
    cases p with
    | mk signer recovery target =>
      cases service <;> cases signer <;> cases recovery <;> cases target <;> simp [registered]

end Kasumi.Native
