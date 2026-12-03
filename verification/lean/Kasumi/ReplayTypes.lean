namespace Kasumi.Replay

inductive Failure (OtherError : Type) where
  | conflict | auditUnavailable
  | other (detail : OtherError)
  deriving DecidableEq, Repr

abbrev Outcome (Receipt OtherError : Type) := Except (Failure OtherError) Receipt

structure Row (Receipt OtherError : Type) where
  digest : String
  outcome : Outcome Receipt OtherError

structure Capacity where
  audit : Bool
  snapshot : Bool
  completion : Bool

inductive Audit where
  | committed | rejected
  deriving DecidableEq, Repr

/-- The observable fields changed or retained by an observation preparation.
    The audit field records the audit appended to this particular generation. -/
structure Prepared (Receipt OtherError Documents Rows Indexes : Type) where
  outcome : Outcome Receipt OtherError
  documents : Documents
  rows : Rows
  indexes : Indexes
  revision : UInt64
  newAudit : Option Audit
  changed : List (String × String)
  publishesReceipt : Bool

inductive Route (Receipt OtherError Documents Rows Indexes : Type) where
  | fresh
  | observation (candidate : Prepared Receipt OtherError Documents Rows Indexes)

end Kasumi.Replay
