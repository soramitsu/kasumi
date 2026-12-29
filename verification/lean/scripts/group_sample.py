#!/usr/bin/env python3
"""Check sample selection, bounded writes and the switch to ordered IDs."""

from group_intake import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_exports():
    src = read(QUERY + "makoto/sample/src/sample.mkt")
    exactly(body(src, "pub fn start(matched: u64) -> u8"),
            "if matched > 8 { 1 } else { 0 }")
    exactly(body(src, "pub fn record(len: u64, run: u64) -> u64"), """
        if run > 1 || len >= 8 { return 0; }
        len + 1
    """)
    exactly(body(src, "pub fn full(len: u64) -> u8"),
            "if len == 8 { 1 } else { 0 }")

    inline = read(QUERY + "makoto/sample/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_6sample_start(v0: u64) -> bool"),
            "v0 > 8u64")
    exactly(body(inline, "pub fn makoto_6kasumi_6sample_record(v0: u64, v1: u64) -> u64"), """
        let mut v2: bool; let mut v3: bool; let mut v4: bool; let mut v5: u64;
        v2 = v1 > 1u64;
        if v2 { v3 = true; } else { v4 = v0 >= 8u64; v3 = v4; }
        if v3 { return 0u64; }
        v5 = (v0).wrapping_add(1u64);
        return v5;
    """)
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_6sample_full(v0: u64) -> bool"),
            "v0 == 8u64")


def check_binding():
    bridge = read(QUERY + "src/group_counts/runs/sample.rs")
    at(bridge, "pub(super) const CAPACITY: usize = 8;")
    exactly(body(bridge, "mod inline"), 'include!("../../../makoto/sample/inline.rs");')
    exactly(body(bridge, "fn new(matched: usize) -> Self"), """
        #[cfg(all(test, feature = "makoto-counts"))]
        let rust = {
            use crate::paired_bench::{CountSample, Counts, reference};
            matches!(reference(), Some(Counts | CountSample))
        };
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let rust = !cfg!(feature = "makoto-counts");
        Self {
            active: start(matched, rust),
            len: 0,
            #[cfg(all(test, feature = "makoto-counts"))]
            rust,
        }
    """)
    exactly(body(bridge, "fn use_rust(&self) -> bool"), """
        #[cfg(all(test, feature = "makoto-counts"))]
        { self.rust }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        { !cfg!(feature = "makoto-counts") }
    """)
    exactly(body(bridge, "fn record(&mut self, run: u64) -> Option<usize>"), """
        if !self.active { return None; }
        let next = advance(self.len, run, self.use_rust());
        if next == 0 {
            self.active = false;
            return None;
        }
        let slot = self.len;
        self.len = next;
        Some(slot)
    """)
    exactly(body(bridge, "fn full(&self) -> bool"), "filled(self.len, self.use_rust())")
    exactly(body(bridge, "fn start(matched: usize, _rust: bool) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !_rust {
            return inline::predicate_makoto_6kasumi_6sample_start(matched as u64);
        }
        matched > CAPACITY
    """)
    exactly(body(bridge, "fn advance(len: usize, run: u64, _rust: bool) -> usize"), """
        #[cfg(feature = "makoto-counts")]
        if !_rust {
            return inline::makoto_6kasumi_6sample_record(len as u64, run) as usize;
        }
        if run > 1 || len >= CAPACITY { 0 } else { len + 1 }
    """)
    exactly(body(bridge, "fn filled(len: usize, _rust: bool) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !_rust {
            return inline::predicate_makoto_6kasumi_6sample_full(len as u64);
        }
        len == CAPACITY
    """)


def check_caller():
    # group_schedule binds add_seed and the shared benchmark selector.
    caller = body(read(QUERY + "src/group_counts/runs.rs"), "fn collect_runs<")
    at(caller, """
        let mut sampled = [""; sample::CAPACITY];
        let mut sample = sample::Sample::new(matched);
        'postings: for posting in postings {
            cancellation.check()?;
            let mut ids = posting.iter().peekable();
            while let Some(seed) = ids.next() {
                let run = add_seed(seed, Some(&mut ids), memory)?;
                if let Some(slot) = sample.record(run) {
                    sampled[slot] = seed;
                    if sample.full() { break 'postings; }
                }
            }
        }
        if sample.full() {
            sampled.sort_unstable();
            let ordered = candidate_ids(memory)?;
            let candidates = &ordered;
            let remaining = matched - sampled.len();
    """)


def generate():
    check_exports()
    check_binding()
    check_caller()
    return """-- Checked against the sample decisions, state updates and collect_runs.
import Kasumi.GroupSchedule

namespace Kasumi.GroupSample.Source
open ClassifierWords

def start (matched : Nat) : UInt8 := if matched > 8 then 1 else 0
def record (len run : Nat) : Nat := if run > 1 ∨ len ≥ 8 then 0 else len + 1
def full (len : Nat) : UInt8 := if len = 8 then 1 else 0

def inlineStart (matched : UInt64) : Bool := matched > 8
def inlineRecord (len run : UInt64) : UInt64 :=
  if run > 1 || len ≥ 8 then 0 else len + 1
def inlineFull (len : UInt64) : Bool := len == 8

-- Return the updated activity and length, and the slot to write, if any.
def step (active : Bool) (len run : Nat) : Bool × Nat × Option Nat :=
  if !active then (false, len, none) else
    let next := record len run
    if next = 0 then (false, len, none) else (true, next, some len)

-- Ordered (seed ID, verified run length) pairs across posting boundaries.
abbrev Entry := Bytes × Nat

structure Result where
  len : Nat
  written : List Bytes
  unread : List Entry

def walk (active : Bool) (len : Nat) : List Entry → Result
  | [] => ⟨len, [], []⟩
  | (id, run) :: xs =>
    let (on, next, slot) := step active len run
    if slot.isSome then
      if full next != 0 then ⟨next, [id], xs⟩ else
        let rest := walk on next xs
        {rest with written := id :: rest.written}
    else walk on next xs

def sample (matched : Nat) : List Entry → Result :=
  walk (start matched != 0) 0

def fallback (matched : Nat) (xs : List Entry) : Bool :=
  full (sample matched xs).len != 0

end Kasumi.GroupSample.Source
"""


if __name__ == "__main__":
    write_or_check("GroupSampleSource", generate())
