namespace Kasumi.Batch

inductive Expected where
  | absent
  | version (v : UInt64)
  deriving DecidableEq

inductive Assertion where
  | before (upper : UInt64)
  | notBefore (lower : UInt64)
  | snapshot (incarnation : String) (policy schema : UInt64)
  | document (collection id : String) (expected : Expected)
  | collection (collection : String) (epoch : UInt64)
  deriving DecidableEq

structure Collection where
  epoch : UInt64
  live : String → Option UInt64
  archived : String → Option UInt64

structure Snapshot where
  incarnation : String
  policy : UInt64
  schema : UInt64
  collection : String → Option Collection

abbrev Identity := Nat × String × String

end Kasumi.Batch
