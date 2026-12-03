namespace Kasumi.Native

inductive Service where
  | Data | Admin | Authority | LifecycleControl | RecoveryControl | TargetRecovery
  deriving DecidableEq, Repr

inductive Endpoint where
  | data | admin | authority
  deriving DecidableEq, Repr

structure Signature where
  service : Service
  /-- The Rust spelling generated for the protobuf RPC name. -/
  method : String
  request : String
  response : String
  deriving DecidableEq, Repr

/-- Runtime conditions at the point of successful router construction. -/
structure Placement where
  lifecycleSigner : Bool
  recovery : Bool
  target : Bool

end Kasumi.Native
