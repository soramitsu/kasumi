-- Checked against the Makoto and Rust grouped-count cutoffs.
import Std
namespace Kasumi.GroupCutoff.Source

def maxWord : Nat := 2^64 - 1

def eligible (distinct matched rows : Nat) : Nat :=
  if distinct ≥ 2 ∧ matched ≤ rows / 2 then 1 else 0

def remaining (documents upper setup : Nat) : Nat :=
  if upper = 0 then 0 else
    let limit := if documents < upper then documents else upper - 1
    if limit > setup then limit - setup else 0

def budget (documents upper distinct values : Nat) : Nat :=
  if distinct = 0 ∨ distinct > 8 ∨ values = 0 ∨ values > 8 then 0 else
    let setup := ((distinct - 1) * values) % (2^64)
    remaining documents upper setup

def plus (a b : Nat) : Nat := if a > maxWord - b then maxWord else a + b
def step (cost charge cutoff : Nat) : Nat × Nat :=
  let total := plus cost charge
  (total, if total > cutoff then 1 else 0)

-- Saturating arithmetic in the Rust reference on 64-bit targets.
def rustEligible (distinct matched rows : Nat) : Prop :=
  distinct ≥ 2 ∧ matched ≤ rows / 2

def rustBudget (documents upper distinct values : Nat) : Nat :=
  min documents (upper - 1) - (distinct - 1) * values

def rustStep (cost charge cutoff : Nat) : Nat × Nat :=
  let total := min maxWord (cost + charge)
  (total, if total > cutoff then 1 else 0)

-- Project the inspected path onto its list of intersection costs.
def walk (cutoff cost : Nat) : List Nat → Prop
  | [] => cost ≤ cutoff
  | charge :: tail =>
      let result := step cost charge cutoff
      if result.2 = 1 then False else walk cutoff result.1 tail

end Kasumi.GroupCutoff.Source
