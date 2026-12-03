import Kasumi.GetExtracted
namespace Kasumi.SnapshotApi
abbrev Code := Kasumi.Get.Code
structure Header where
  id : String
  revision : UInt64
  incarnation : String
  policy : UInt64
  schema : UInt64
  ttlMs : Nat
  deriving DecidableEq
structure Current where
  revision : UInt64
  incarnation : String
  policy : UInt64
  schema : UInt64
  term : UInt64
  generation : Nat
  strict : Bool
  maxTtlMs : Nat
  maxLeases : Nat
  budget : Nat
structure Lease where
  header : Header
  principal : String
  term : UInt64
  strict : Bool
  generation : Nat
  expired : Bool
  createdNs : Nat
  bytes : Nat
  deriving DecidableEq
end Kasumi.SnapshotApi
