-- Checked against the Rust and Makoto count bounds and their bindings.
import Std
namespace Kasumi.GroupBounds.Source

def rustPairs (n : Nat) := n * (n - 1) / 2

def minimumPairs (rows values : Nat) : Nat :=
  values * rustPairs (rows / values) + (rows % values) * (rows / values)

def rustWhole (rows values peak equalPairs : Nat) : Nat × Nat :=
  let low := rows - min (2^64 - 1) ((values - 1) * peak)
  if low ≠ peak ∧ values ≠ 0 ∧ equalPairs = minimumPairs rows values then
    (rows / values, rows / values + (if rows % values = 0 then 0 else 1))
  else (max low 1, peak)

def maxWord : Nat := 2^64 - 1

def choose (n : Nat) : Nat :=
  if n = 0 then 0 else ((n * (n - 1)) % 2^128) >>> 1

def words (n : Nat) : Nat × Nat := ((n >>> 64) % 2^64, n % 2^64)

def pairs (n : Nat) : Nat × Nat := if n ≤ 1 then (0, 0) else words (choose n)

def join (hi lo : Nat) : Nat := ((hi <<< 64) % 2^128) ||| lo

def times (a b : Nat) : Nat :=
  let p := (a * b) % 2^128
  if p > maxWord then maxWord else p

def floorSub (a b : Nat) := if a > b then a - b else 0

def ceiling (size extra : Nat) :=
  if extra = 0 ∨ size = maxWord then size else size + 1

def expected (rows values : Nat) : Nat :=
  let size := rows / values
  let extra := rows % values
  ((values * choose size) % 2^128 + (extra * size) % 2^64) % 2^128

def whole (rows values peak hi lo : Nat) : Nat × Nat :=
  let low := floorSub rows (times (floorSub values 1) peak)
  if low ≠ peak ∧ values ≠ 0 ∧ join hi lo = expected rows values then
    (rows / values, ceiling (rows / values) (rows % values))
  else (if low = 0 then 1 else low, peak)

end Kasumi.GroupBounds.Source
