import Kasumi.GetExtracted
namespace Kasumi.AdminWrite
abbrev Code := Kasumi.Get.Code

structure Grant where
  principal : String
  collection : Option String
  admin : Bool
  otherActions : List String

structure Policy where
  grants : List Grant
  strictReadAudit : Bool

structure Definition where
  name : String
  archivable : Bool
  appendOnly : Bool
  /-- Remaining typed schema/index properties. -/
  rest : String

structure Collection where
  definition : Definition
  dataEpoch : UInt64
  /-- Handles for existing live documents and application output. -/
  documents : List Nat
  archived : List Nat
  archiveBytes : Nat

structure Limits where
  targetResolution : Nat
  schemaActivations : Nat
  retirement : Nat
  documentBytes : Nat
  documents : Nat
  logical : Nat
  receipts : Nat
  intents : Nat
  bindings : Nat
  archiveSegments : Nat
  auditHot : Nat
  auditArchive : Nat
  snapshot : Nat
  grants : Nat
  rest : String

structure Usage where
  schemaActivations : Nat
  retirement : Nat
  documents : Nat
  logical : Nat
  receipts : Nat
  intents : Option Nat
  bindings : Nat
  archiveSegments : Nat
  auditHot : Nat
  auditArchive : Nat

structure State where
  policyEpoch : UInt64
  schemaEpoch : UInt64
  policy : Policy
  limits : Limits
  collections : String → Option Collection
  pendingRestore : Bool
  suspended : Bool
  usage : Usage
  /-- A handle for the exact tracked change feed with its retention counters. -/
  feed : Nat

inductive Op where
  | create (d : Definition) | replace (d : Definition)
  | policy (p : Policy) | limits (l : Limits) | suspend (s : Bool)

inductive Wire where
  | create (bytes : ByteArray) | replace (bytes : ByteArray)
  | policy (bytes : ByteArray) | limits (bytes : ByteArray) | suspend (s : Bool)

structure Decode where
  definition : ByteArray → Except Code Definition
  policy : ByteArray → Except Code Policy
  limits : ByteArray → Except Code Limits

end Kasumi.AdminWrite
