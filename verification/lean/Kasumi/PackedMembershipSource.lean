-- Checked against the Rust and Makoto packed membership functions.
import Std
namespace Kasumi.PackedMembership.Source

abbrev Word := BitVec 64

def high (x : Word) := x &&& 0xf0f0f0f0f0f0f0f0#64

def join (x mask : Word) (shift : Nat) :=
  let low := x &&& mask
  low ||| (low >>> shift)

def compact (x : Word) : BitVec 32 :=
  let pairs := join x 0x0f0f0f0f0f0f0f0f#64 4
  let halves := join pairs 0x00ff00ff00ff00ff#64 8
  (join halves 0x0000ffff0000ffff#64 16).setWidth 32

def position (x : Word) (first : BitVec 32) : Nat := (compact x - first).toNat

def mask (position : Nat) : Word := 1#64 <<< (position % 64)
def mark (bits : Word) (position : Nat) := bits ||| mask position
def member (bits : Word) (position : Nat) := (bits &&& mask position) != 0

end Kasumi.PackedMembership.Source
