#!/usr/bin/env python3
"""Bind the probe schedule and seeded run to the grouped posting walk."""

from group_intake import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_exports():
    src = read(QUERY + "makoto/schedule/src/schedule.mkt")
    exactly(body(src, "pub fn probe(opportunity: u64) -> u8"), """
        if (opportunity & (opportunity -% 1)) == 0 && opportunity != 0 { 1 } else { 0 }
    """)
    exactly(body(src, "pub fn seed(tail: u64) -> u64"), "tail +% 1")
    exactly(body(src, "pub fn advance(opportunity: u64, run: u64) -> u64"), """
        if run != 1 { return 1; }
        if opportunity == u64::MAX { opportunity } else { opportunity + 1 }
    """)

    inline = read(QUERY + "makoto/schedule/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_8schedule_probe(v0: u64) -> u8"), """
        let mut v1: u64; let mut v2: u64; let mut v3: bool;
        let mut v4: bool; let mut v5: bool; let mut v6: u8;
        v1 = (v0).wrapping_sub(1u64);
        v2 = v0 & v1;
        v3 = v2 == 0u64;
        if v3 { v5 = v0 != 0u64; v4 = v5; } else { v4 = false; }
        if v4 { v6 = 1u8; } else { v6 = 0u8; }
        return v6;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_8schedule_seed(v0: u64) -> u64"), """
        let mut v1: u64;
        v1 = (v0).wrapping_add(1u64);
        return v1;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_8schedule_advance(v0: u64, v1: u64) -> u64"), """
        let mut v2: bool; let mut v3: bool; let mut v4: u64;
        v2 = v1 != 1u64;
        if v2 { return 1u64; }
        v3 = v0 == 18446744073709551615u64;
        if v3 { v4 = v0; } else { v4 = (v0).wrapping_add(1u64); }
        return v4;
    """)


def check_binding():
    # The schedule, membership and matched-ID benchmark selectors read
    # the same thread-local choice once per dispatch on either path.
    bench = read(QUERY + "src/paired_bench.rs")
    exactly(body(bench, "fn reference() -> Option<Component>"), "RUST.get()")
    exactly(body(bench, "fn with_rust<T>(self, rust: bool, run: impl FnOnce() -> T) -> T"), """
        struct Restore(Option<Component>);
        impl Drop for Restore {
            fn drop(&mut self) { RUST.set(self.0); }
        }
        let _guard = Restore(RUST.replace(rust.then_some(self)));
        run()
    """)
    bridge = read(QUERY + "src/group_counts/runs/schedule.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../../makoto/schedule/inline.rs");')
    exactly(body(bridge, "fn new() -> Self"), """
        #[cfg(all(test, feature = "makoto-counts"))]
        use crate::paired_bench::{CountSchedule, CountSeed, Counts};
        #[cfg(all(test, feature = "makoto-counts"))]
        let reference = crate::paired_bench::reference();
        Self {
            opportunity: 1,
            #[cfg(all(test, feature = "makoto-counts"))]
            rust_schedule: matches!(reference, Some(Counts | CountSchedule)),
            #[cfg(all(test, feature = "makoto-counts"))]
            rust_seed: matches!(reference, Some(Counts | CountSeed)),
        }
    """)
    exactly(body(bridge, "fn probe(&self) -> bool"), """
        #[cfg(all(test, feature = "makoto-counts"))]
        if self.rust_schedule { return self.opportunity.is_power_of_two(); }
        #[cfg(feature = "makoto-counts")]
        { inline::makoto_6kasumi_8schedule_probe(self.opportunity as u64) != 0 }
        #[cfg(not(feature = "makoto-counts"))]
        self.opportunity.is_power_of_two()
    """)
    exactly(body(bridge, "fn advance(&self, run: u64) -> usize"), """
        #[cfg(any(test, not(feature = "makoto-counts")))]
        let rust = || { if run == 1 { self.opportunity.saturating_add(1) } else { 1 } };
        #[cfg(all(test, feature = "makoto-counts"))]
        if self.rust_schedule { return rust(); }
        #[cfg(feature = "makoto-counts")]
        { inline::makoto_6kasumi_8schedule_advance(self.opportunity as u64, run) as usize }
        #[cfg(not(feature = "makoto-counts"))]
        rust()
    """)
    exactly(body(bridge, "fn seed(&self, tail: u64) -> u64"), """
        debug_assert!(tail < u64::MAX);
        #[cfg(all(test, feature = "makoto-counts"))]
        if self.rust_seed { return tail + 1; }
        #[cfg(feature = "makoto-counts")]
        { inline::makoto_6kasumi_8schedule_seed(tail) }
        #[cfg(not(feature = "makoto-counts"))]
        { tail + 1 }
    """)
    exactly(body(bridge, """fn run(
        &mut self, tail: Option<&mut Peekable<PostingIter<'_>>>, field: &FieldIndex,
        value: &Scalar, cancellation: &QueryCancellation,
    ) -> Result<u64>"""), """
        let Some(ids) = tail else { return Ok(1) };
        if ids.peek().is_none() { return Ok(1); }
        let run = if self.probe() && let Some(group) = field.entries.get(value) {
            self.seed(matching_tail(ids, group, cancellation)?)
        } else { 1 };
        self.opportunity = self.advance(run);
        Ok(run)
    """)


def check_caller():
    # classifier_short checks matching_tail and its membership dispatch.
    caller = body(read(QUERY + "src/group_counts/runs.rs"), "fn collect_runs<")
    at(caller, """
        #[cfg(all(test, feature = "makoto-counts"))]
        let rust_run = {
            use crate::paired_bench::{CountRun, Counts, reference};
            matches!(reference(), Some(Counts | CountRun))
        };
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let rust_run = !cfg!(feature = "makoto-counts");
        let mut schedule = schedule::Schedule::new();
        let mut add_seed = |seed: &str, tail: Option<&mut Peekable<PostingIter<'_>>>,
                            memory: &mut QueryMemory<W>|
         -> ReadResult<u64, S::Failure> {
            let value = document_source::with_live(source, seed, None, cancellation, |document| {
                scalar(allocation::pointer(&document.body, path), Some(field.kind))
            })?;
            let run = schedule.run(tail, field, &value, cancellation)?;
            let key = vec![Directed { value, descending }];
            if let Some(values) = admission.admit(&mut groups, key, aggregates, limits, memory)? {
                add_count(values, run, rust_run)?;
            }
            Ok(run)
        };
    """)
    at(caller, """
        'postings: for posting in postings {
            cancellation.check()?;
            let mut ids = posting.iter().peekable();
            while let Some(seed) = ids.next() {
                let run = add_seed(seed, Some(&mut ids), memory)?;
    """)
    at(caller, """
        if seen.next_if_eq(&id).is_none() { add_seed(id, None, memory)?; }
    """)


def generate():
    check_exports()
    check_binding()
    check_caller()
    return """-- Checked against the run schedule and the seed, probe and advance exports.
import Kasumi.ClassifierShort

namespace Kasumi.GroupSchedule.Source
open ClassifierWords ClassifierShort.Source
open GroupCutoff.Source (maxWord)

-- Subtraction precedes the zero check and wraps at zero.
def probe (q : Nat) : UInt8 :=
  let prev := if q = 0 then maxWord else q - 1
  if q &&& prev = 0 ∧ q ≠ 0 then 1 else 0

def seed (n : Nat) : Nat := (n + 1) % 2^64

def advance (q run : Nat) : Nat :=
  if run ≠ 1 then 1 else if q = maxWord then q else q + 1

def inlineProbe (q : UInt64) : UInt8 :=
  if (q &&& (q - 1)) == 0 && q != 0 then 1 else 0

def inlineSeed (n : UInt64) : Nat :=
  (n + 1).toNat

def inlineAdvance (q run : UInt64) : Nat :=
  if run ≠ 1 then 1 else if q = 18446744073709551615 then q.toNat else (q + 1).toNat

-- One seed has already been removed. A missing tail is the ordered
-- fallback. A present but empty tail is the last seed of a posting.
structure Outcome where
  lookup : Bool
  run : Nat
  rest : List Bytes
  next : Nat

def visit (q : Nat) (tail : Option (List Bytes)) (group : Option Posting) : Except Nat Outcome :=
  let xs := tail.getD []
  if xs.isEmpty then .ok ⟨false, 1, xs, q⟩ else
    let lookup := probe q != 0
    match (if lookup then group else none) with
    | none => .ok ⟨lookup, 1, xs, advance q 1⟩
    | some posting =>
      let (hits, rest) := countedTail posting xs
      match hits with
      | .error e => .error e
      | .ok n =>
        let run := seed n
        .ok ⟨lookup, run, rest, advance q run⟩

end Kasumi.GroupSchedule.Source
"""


if __name__ == "__main__":
    write_or_check("GroupScheduleSource", generate())
