/- Projections of the ordered document writer. Versions and epochs use the same
   unsigned 64-bit domain as the Rust implementation. -/
namespace Kasumi.Mutation

inductive Write (Body : Type) where
  | put (body : Body)
  | patch (delta : Body)
  | delete
  deriving DecidableEq, Repr

inductive Expected where
  | any
  | absent
  | version (v : UInt64)
  deriving DecidableEq, Repr

inductive Mode where
  | mutable
  | appendOnly
  deriving DecidableEq, Repr

inductive Rejection where
  | conflict
  | forbidden
  | notFound
  deriving DecidableEq, Repr

structure Document (Body : Type) where
  version : UInt64
  body : Body
  deriving DecidableEq, Repr

structure Effect (Body : Type) where
  slot : Option (Document Body)
  collectionEpoch : UInt64
  receiptEntry : Option UInt64
  deriving DecidableEq, Repr

end Kasumi.Mutation
