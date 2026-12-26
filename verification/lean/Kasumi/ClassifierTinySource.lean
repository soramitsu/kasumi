-- Checked against the classifier lookup, per-key guards and tiny comparators.
import Kasumi.ClassifierEligibility

namespace Kasumi.ClassifierTiny.Source
open ClassifierWords

def lookup (head lo hi total : Nat) : UInt8 :=
  if head ≤ 7 then
    if 4 ≤ head ∧ lo = head ∧ hi = head then 1 else 0
  else if 64 ≤ total then 2 else 3

def inlineLookup (head lo hi total : UInt64) : UInt8 :=
  if head ≤ 7 then
    if head ≥ 4 && lo == head && hi == head then 1 else 0
  else if total ≥ 64 then 2 else 3

def rustLookup (head lo hi total : Nat) : UInt8 :=
  if 4 ≤ head ∧ head ≤ 7 ∧ lo = head ∧ hi = head then 1
  else if head ≤ 7 then 0 else if 64 ≤ total then 2 else 3

def admit (width : Nat) : UInt8 := if width ≤ 7 then 1 else 0
def fixed (width owner expected : Nat) : UInt8 :=
  if width = expected ∧ owner = expected then 1 else 0

def inlineAdmit (width : UInt64) : Bool := width ≤ 7
def inlineFixed (width owner expected : UInt64) : UInt8 :=
  if width == expected && owner == expected then 1 else 0

-- Only admitted keys reach the tiny encoding. The narrow loads are
-- zero-extended. Larger keys join their first and last four bytes.
def pack (x : Bytes) : BitVec 64 :=
  if x.length < 4 then load 8 x else joined x

def ordinary (x y : Bytes) : Nat :=
  if ClassifierEligibility.Source.exactTag x.length y.length = 1 then
    tag (ClassifierWords.Source.nativeWord (pack x) (pack y))
  else tag (compare x y)

def specialized (x y : Bytes) (n : Nat) : Nat :=
  if fixed x.length y.length n = 1 then
    tag (ClassifierWords.Source.nativeWord (pack x) (joined y))
  else ordinary x y

-- None denotes the non-tiny strategies. An unencodable candidate
-- on either tiny strategy takes the ordinary string lookup.
def dispatch (head lo hi total : Nat) (x y : Bytes) : Option Nat :=
  let mode := lookup head lo hi total
  if mode ≤ 1 then
    some (if admit x.length = 1 then
            if mode = 1 then specialized x y head else ordinary x y
          else tag (compare x y))
  else none

end Kasumi.ClassifierTiny.Source
