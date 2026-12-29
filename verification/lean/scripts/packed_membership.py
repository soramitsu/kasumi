#!/usr/bin/env python3
"""Check the fixed-width suffix and bitset operations shared by both backends."""

from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check

QUERY = "crates/kasumi-query/"
PACKED = QUERY + "src/group_counts/packed"
MAKOTO = QUERY + "makoto/packed/"
EXPORT = "makoto_6kasumi_6packed_"
HIGH = 0xf0f0_f0f0_f0f0_f0f0
LOW = HIGH ^ (2**64 - 1)
PAIRS = 0x00ff_00ff_00ff_00ff
HALVES = 0x0000_ffff_0000_ffff


def kernels(source, makoto):
    high = f"0x{HIGH:019_x}" if makoto else "HIGH"
    low = f"0x{LOW:019_x}" if makoto else "!HIGH"
    cast = "as%" if makoto else "as"
    pos = "u64" if makoto else "usize"
    exactly(body(source, "fn high(word: u64) -> u64"), f"word & {high}")
    exactly(body(source, "fn compact(word: u64) -> u32"), f"""
        let low = word & {low};
        let pairs = (low | (low >> 4)) & 0x{PAIRS:019_x};
        let halves = (pairs | (pairs >> 8)) & 0x{HALVES:019_x};
        (halves | (halves >> 16)) {cast} u32
    """)
    exactly(body(source, f"fn mask(position: {pos}) -> u64"),
            "1u64 <<% ((position % 64) as u32)" if makoto else "1 << (position % 64)")
    exactly(body(source, f"fn mark(bits: u64, position: {pos}) -> u64"), "bits | mask(position)")
    if makoto:
        exactly(body(source, "fn member(bits: u64, position: u64) -> u8"),
                "if bits & mask(position) != 0 { 1 } else { 0 }")
        exactly(body(source, "fn offset(word: u64, shape: u64, first: u32) -> u64"), """
            if high(word) != shape { return u64::MAX; }
            (compact(word) -% first) as u64
        """)
    else:
        at(source, f"const HIGH: u64 = 0x{HIGH:019_x};")
        exactly(body(source, "fn member(bits: u64, position: usize) -> bool"),
                "bits & mask(position) != 0")
        exactly(body(source, "fn offset(word: u64, shape: u64, first: u32) -> Option<usize>"),
                "(high(word) == shape).then(|| compact(word).wrapping_sub(first) as usize)")


def inline_helpers():
    # Production inlines fresh copies of these functions. Check their bodies
    # via their signatures, independently of the compiler's helper numbering.
    source = read(MAKOTO + "inline.rs")
    compact = "".join(f"let mut v{i}: u64;" for i in range(1, 10)) + "let mut v10: u32;"
    for i, mask, shift in [(0, LOW, 4), (3, PAIRS, 8), (6, HALVES, 16)]:
        compact += f"""v{i+1} = v{i} & {mask}u64;
                       v{i+2} = v{i+1} >> {shift}u32;
                       v{i+3} = v{i+1} | v{i+2};"""
    compact += "v10 = v9 as u32; return v10;"
    high = f"let mut v1: u64; v1 = v0 & {HIGH}u64; return v1;"
    mask = """let mut v1: u64; let mut v2: u32; let mut v3: u64;
              v1 = v0 % 64u64; v2 = v1 as u32; v3 = 1u64 << v2; return v3;"""
    for name, result, expected, callers in [
            ("compact", "u32", compact, ("layout", "offset")),
            ("high", "u64", high, ("layout", "offset")),
            ("mask", "u64", mask, ("mark", "member"))]:
        signature = f"(v0: u64) -> {result}"
        exactly(body(source, "fn " + EXPORT + name + signature), expected)
        for caller in callers:
            exactly(body(body(source, "fn " + EXPORT + caller), signature), expected)


def generate():
    source = read(PACKED + ".rs")
    kernels(body(source, "mod rust"), False)
    kernels(read(MAKOTO + "src/packed.mkt"), True)
    inline_helpers()
    bridge = body(read(PACKED + "/makoto.rs"), "impl Packing for Makoto")
    exactly(body(bridge, "fn offset(word: u64, shape: u64, first: u32) -> Option<usize>"),
            f"""let offset = inline::{EXPORT}offset(word, shape, first);
                (offset != u64::MAX).then_some(offset as usize)""")
    exactly(body(bridge, "fn mark(bits: u64, position: usize) -> u64"),
            f"inline::{EXPORT}mark(bits, position as u64)")
    exactly(body(bridge, "fn member(bits: u64, position: usize) -> bool"),
            f"inline::{EXPORT}member(bits, position as u64) == 1")
    host = body(source, "impl PackedSet")
    exactly(body(host, "fn offset<P: Packing>(&self, id: &str) -> Option<usize>"), """
        if id.len() != self.width { return None; }
        let word = u64::from_be_bytes(*id.as_bytes().last_chunk()?);
        P::offset(word, self.high, self.first)
    """)
    exactly(body(host, "fn contains_with<P: Packing>(&self, id: &str) -> bool"), """
        self.offset::<P>(id).is_some_and(|position| {
            self.bits.get(position / 64).is_some_and(|&word| P::member(word, position))
        })
    """)
    at(host, "bits: vec![0; words],")
    at(host, """let Some(position) = set.offset::<P>(id) else { return Ok((None, 0)); };
                let Some(word) = set.bits.get_mut(position / 64) else { return Ok((None, 0)); };
                *word = P::mark(*word, position);""")
    return f"""-- Checked against the Rust and Makoto packed membership functions.
import Std
namespace Kasumi.PackedMembership.Source

abbrev Word := BitVec 64

def high (x : Word) := x &&& 0x{HIGH:016x}#64

def join (x mask : Word) (shift : Nat) :=
  let low := x &&& mask
  low ||| (low >>> shift)

def compact (x : Word) : BitVec 32 :=
  let pairs := join x 0x{LOW:016x}#64 4
  let halves := join pairs 0x{PAIRS:016x}#64 8
  (join halves 0x{HALVES:016x}#64 16).setWidth 32

def position (x : Word) (first : BitVec 32) : Nat := (compact x - first).toNat

def mask (position : Nat) : Word := 1#64 <<< (position % 64)
def mark (bits : Word) (position : Nat) := bits ||| mask position
def member (bits : Word) (position : Nat) := (bits &&& mask position) != 0

end Kasumi.PackedMembership.Source
"""


if __name__ == "__main__":
    write_or_check("PackedMembershipSource", generate())
