import Kasumi.ReplayTypes

namespace Kasumi.Atomic

abbrev Changes := List (String × String)
abbrev Capacity := Kasumi.Replay.Capacity
abbrev Audit := Kasumi.Replay.Audit

inductive Permit where
  | granted | quotaExceeded | outerFailure
  deriving DecidableEq

inductive Rejection (Error : Type) where
  | query (error : Error)
  | quotaExceeded
  deriving DecidableEq

/-- A failed attempt may leave *any* prefix or otherwise partially mutated
    scratch document state. Only a complete attempt has a write receipt. -/
inductive Attempt (Docs Receipt Error : Type) where
  | complete (docs : Docs) (receipt : Receipt)
  | query (scratch : Docs) (error : Error)
  | corrupt (scratch : Docs)
  | source (scratch : Docs)

inductive Failure where
  | source | corruption | helper
  deriving DecidableEq

inductive Observation where
  | quotaExceeded | auditUnavailable
  deriving DecidableEq

inductive Selection (Docs Receipt Error : Type) where
  | fault (failure : Failure)
  | observe (docs : Docs) (reason : Observation)
  | candidate (docs : Docs) (changed : Changes) (audit : Audit)
      (outcome : Except (Rejection Error) Receipt)

/-- A missing capacity value means a fallible helper on the path to that
    budget decision returned an outer error. The finish flags model all
    remaining fallible operations before the corresponding candidate returns. -/
structure Gates where
  permit : Permit
  reserve : Option Capacity
  beginAttempt : Bool
  accepted : Option Capacity
  rejected : Option Capacity
  finishAccepted : Bool
  finishRejected : Bool

end Kasumi.Atomic
