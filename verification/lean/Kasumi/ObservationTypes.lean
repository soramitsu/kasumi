import Kasumi.Client

namespace Kasumi.Observation

inductive Command where | health | ready | metrics | compact
  deriving DecidableEq, Repr

inductive Source where | config | profile
  deriving DecidableEq, Repr

inductive Method where | get | post
  deriving DecidableEq, Repr

inductive Lifecycle where | starting | serving | draining | closed
  deriving DecidableEq, Repr

structure Snapshot where
  lifecycle : Lifecycle
  complete : Bool
  coveredEpoch : Option (Nat × Nat × Nat)
  epoch : Nat × Nat × Nat
  fresh : Bool
  expected : Option Nat
  examined : Nat
  hasToken : Bool
  diskOpen : Bool
  filesystemAdmitted : Bool
  minFree : Nat
  pending : Nat
  available : Option Nat
  usable : Bool
  pressured : Bool
  auditFailed : Bool
  standalone : Bool
  recoveryPending : Option Bool

structure Reply where
  status : Nat
  body : String
  deriving Repr, DecidableEq

structure Output where
  exit : Nat
  stdout : String
  deriving Repr, DecidableEq

structure Config where
  endpoint : String
  identity : String
  ca : String
  pins : List String
  tokenFile : String
  deriving Repr, DecidableEq

structure Profile where
  members : List (String × List String)
  identity : String
  ca : String
  tokenFile : String

structure Request where
  method : Method
  path : String
  url : String
  identity : String
  ca : String
  pins : List String
  bearer : String
  deriving Repr, DecidableEq

end Kasumi.Observation
