#!/usr/bin/env python3
"""Check the early gates and accumulation of distinct postings in classify_in."""

from group_admission import QUERY
from mutation import exactly
from publication import at
from rust_source import Cursor, body, read, write_or_check


def check_calls():
    exactly(body(read("crates/kasumi-types/src/lib.rs"), "pub enum ScalarType"), """
        String, Number, Boolean, Decimal, StringArray, NumberArray,
    """)
    at(read(QUERY + "src/group_counts/classify.rs"), "const MAX_VALUES: usize = 8;")
    # Match from entry through the post-deduplication decision. Reordering
    # the first test and the later one changes the meaning of the bounds.
    cursor = Cursor(body(read(QUERY + "src/group_counts.rs"), "fn classify_in<"))
    cursor.expect("""
        if !intake::operands(operands.len()) || !ranks_counts(request) {
            return Ok(None);
        }
        let Some(field) = count_field(structured, request) else { return Ok(None); };
        let Some(filter) = structured.fields.get(path) else { return Ok(None); };
        let values = field.entries.len();
        if !intake::dictionary(values, filter.kind, structured.ids.len()) {
            return Ok(None);
        }
        let mut postings: [Option<&Posting>; intake::MAX_POSTINGS] = [None; intake::MAX_POSTINGS];
        let mut distinct = 0;
        let mut matched = 0usize;
        for operand in operands {
            cancellation.check()?;
            let key = scalar(Some(operand), Some(filter.kind))?;
            if let Some(posting) = filter.entries.get(&key)
                && !postings[..distinct].iter().flatten().any(|&prev| std::ptr::eq(prev, posting))
            {
                postings[distinct] = Some(posting);
                (distinct, matched) = tally::record(distinct, matched, posting.len());
            }
        }
        let universe = structured.ids.len();
        if !cutoff::eligible(distinct, matched, universe) { return Ok(None); }
        crate::structured::check_size(matched, cap)?;
        let selected = &postings[..distinct];
    """)
    return cursor


def check_decisions():
    src = read(QUERY + "makoto/intake/src/intake.mkt")
    exactly(body(src, "pub fn operands(n: u64) -> u8"),
            "if n >= 2 && n <= 8 { 1 } else { 0 }")
    exactly(body(src, "pub fn dictionary(values: u64, array: u8, rows: u64) -> u8"),
            "if values >= 1 && values <= 8 && array == 0 && rows != 0 { 1 } else { 0 }")
    inline = read(QUERY + "makoto/intake/inline.rs")
    exactly(body(inline, """pub fn predicate_makoto_6kasumi_6intake_dictionary(
        v0: u64, v1: bool, v2: u64) -> bool"""), """
        !v1 && (1u64..=8u64).contains(&v0) && v2 != 0
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_6intake_operands(v0: u64) -> u8"), """
        let mut v1: bool; let mut v2: bool; let mut v3: bool; let mut v4: u8;
        v1 = v0 >= 2u64;
        if v1 { v3 = v0 <= 8u64; v2 = v3; } else { v2 = false; }
        if v2 { v4 = 1u8; } else { v4 = 0u8; }
        return v4;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_6intake_dictionary(v0: u64, v1: u8, v2: u64) -> u8"), """
        let mut v3: bool; let mut v4: bool; let mut v5: bool; let mut v6: bool;
        let mut v7: bool; let mut v8: bool; let mut v9: bool; let mut v10: u8;
        v3 = v0 >= 1u64;
        if v3 { v5 = v0 <= 8u64; v4 = v5; } else { v4 = false; }
        if v4 { v7 = v1 == 0u8; v6 = v7; } else { v6 = false; }
        if v6 { v9 = v2 != 0u64; v8 = v9; } else { v8 = false; }
        if v8 { v10 = 1u8; } else { v10 = 0u8; }
        return v10;
    """)


def check_selector(bridge, component):
    exactly(body(bridge, "fn rust_reference() -> bool"), f"""
        #[cfg(all(test, feature = "makoto-counts"))] {{
            use crate::paired_bench::{{{component}, Counts}};
            Counts.use_rust() || {component}.use_rust()
        }}
        #[cfg(not(all(test, feature = "makoto-counts")))] {{
            !cfg!(feature = "makoto-counts")
        }}
    """)


def check_binding():
    bridge = read(QUERY + "src/group_counts/intake.rs")
    check_selector(bridge, "CountIntake")
    at(bridge, "pub(super) const MAX_POSTINGS: usize = 8;")
    exactly(body(bridge, "mod inline"), """
        const _: () = assert!(super::MAX_POSTINGS == 8 && super::classify::MAX_VALUES == 8);
        include!("../../makoto/intake/inline.rs");
    """)
    exactly(body(bridge, "fn raw<const RUST: bool>(n: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST { return inline::makoto_6kasumi_6intake_operands(n as u64) == 1; }
        (2..=MAX_POSTINGS).contains(&n)
    """)
    exactly(body(bridge, "fn accepts<const RUST: bool>(values: usize, kind: ScalarType, rows: usize) -> bool"), """
        let array = matches!(kind, ScalarType::StringArray | ScalarType::NumberArray);
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_6intake_dictionary(
                values as u64, array, rows as u64,
            );
        }
        (1..=classify::MAX_VALUES).contains(&values) && !array && rows != 0
    """)
    exactly(body(bridge, "fn operands(n: usize) -> bool"), """
        if rust_reference() { raw::<true>(n) } else { raw::<false>(n) }
    """)
    exactly(body(bridge, "fn dictionary(values: usize, kind: ScalarType, rows: usize) -> bool"), """
        if rust_reference() { accepts::<true>(values, kind, rows) }
        else { accepts::<false>(values, kind, rows) }
    """)


def check_tally():
    src = read(QUERY + "makoto/tally/src/tally.mkt")
    exactly(body(src, "pub fn advance(distinct: u64) -> u64"), """
        if distinct >= 8 { return distinct; }
        distinct + 1
    """)
    exactly(body(src, "pub fn accumulate(matched: u64, length: u64) -> u64"), """
        if matched > u64::MAX - length { return u64::MAX; }
        matched + length
    """)
    inline = read(QUERY + "makoto/tally/inline.rs")
    exactly(body(inline, "pub mod slot_makoto_6kasumi_5tally_advance"), """
        #[derive(Clone, Copy)]
        #[repr(transparent)]
        pub struct Slot(u64);
        impl Slot {
            #[inline(always)]
            pub fn new(index: u64) -> Option<Self> {
                (index < 8u64).then_some(Self(index))
            }
            #[inline(always)]
            pub fn index(self) -> u64 { self.0 }
            #[inline(always)]
            pub fn advance(self) -> u64 { self.0 + 1 }
        }
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_5tally_advance(v0: u64) -> u64"), """
        let mut v1: bool; let mut v2: u64;
        v1 = v0 >= 8u64;
        if v1 { return v0; }
        v2 = (v0).wrapping_add(1u64);
        return v2;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_5tally_accumulate(v0: u64, v1: u64) -> u64"),
            "v0.saturating_add(v1)")
    exactly(body(inline, """pub fn overflowing_makoto_6kasumi_5tally_accumulate(
        v0: u64, v1: u64) -> (u64, bool)"""), "v0.overflowing_add(v1)")
    bridge = read(QUERY + "src/group_counts/tally.rs")
    check_selector(bridge, "CountTally")
    at(bridge, "use inline::slot_makoto_6kasumi_5tally_advance::Slot;")
    exactly(body(bridge, "mod inline"), """
        const _: () = assert!(super::super::intake::MAX_POSTINGS == 8);
        include!("../../makoto/tally/inline.rs");
    """)
    exactly(body(bridge, """fn prepared(
        slot: Slot, matched: usize, length: usize) -> (usize, usize)"""), """
        (
            slot.advance() as usize,
            inline::makoto_6kasumi_5tally_accumulate(matched as u64, length as u64) as usize,
        )
    """)
    exactly(body(bridge, """fn step<const RUST: bool>(
        distinct: usize, matched: usize, length: usize) -> (usize, usize)"""), """
        debug_assert!(distinct < super::intake::MAX_POSTINGS);
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            let slot = Slot::new(distinct as u64).expect("posting slot was just filled");
            return prepared(slot, matched, length);
        }
        (distinct + 1, matched.saturating_add(length))
    """)
    exactly(body(bridge, """fn record(
        distinct: usize, matched: usize, length: usize) -> (usize, usize)"""), """
        if rust_reference() { step::<true>(distinct, matched, length) }
        else { step::<false>(distinct, matched, length) }
    """)


def generate():
    check_decisions()
    check_binding()
    check_tally()
    check_calls()
    return """-- Checked against the early gates and posting selection in classify_in.
import Kasumi.GroupRequest
namespace Kasumi.GroupIntake.Source
open ClassifierWords GroupRequest.Source

def operands (n : Nat) : UInt8 :=
  if 2 ≤ n ∧ n ≤ 8 then 1 else 0

def dictionary (values : Nat) (array : UInt8) (rows : Nat) : UInt8 :=
  if 1 ≤ values ∧ values ≤ 8 ∧ array = 0 ∧ rows ≠ 0 then 1 else 0

def inlineOperands (n : UInt64) : UInt8 :=
  if (if n ≥ 2 then decide (n ≤ 8) else false) then 1 else 0

def inlineDictionary (values : UInt64) (array : UInt8) (rows : UInt64) : UInt8 :=
  let range := if values ≥ 1 then decide (values ≤ 8) else false
  let scalar := if range then array == 0 else false
  if (if scalar then rows != 0 else false) then 1 else 0

def inlineDictionaryBool (values : UInt64) (array : Bool) (rows : UInt64) : Bool :=
  !array && decide (1 ≤ values ∧ values ≤ 8) && rows != 0

-- The six Rust variants collapse to the two cases inspected by the guard.
-- None represents a failed count_field lookup or a missing filter index.
def accepts (n : Nat) (limited : Bool) (field : Option Bytes)
    (values : Option Nat) (array : Option Bool) (rows : Nat) : Bool :=
  if operands n != 1 || !rankCounts limited field then false else
    match values, array with
    | some v, some a => dictionary v (if a then 1 else 0) rows == 1
    | _, _ => false

-- Each operand resolves to an optional posting identity. Append only
-- the first occurrence, retaining the insertion order of the fixed array.
def collect (seen : List Nat) : List (Option Nat) → List Nat
  | [] => seen
  | none :: tail => collect seen tail
  | some p :: tail => collect (if p ∈ seen then seen else seen ++ [p]) tail

def advance (distinct : Nat) : Nat := if distinct ≥ 8 then distinct else distinct + 1

def inlineAdvance (distinct : UInt64) : UInt64 :=
  if distinct ≥ 8 then distinct else distinct + 1

def newSlot (index : UInt64) : Option UInt64 :=
  if index < 8 then some index else none

def slotAdvance (index : UInt64) : UInt64 := index + 1

def accumulate (matched length : Nat) : Nat := GroupCutoff.Source.plus matched length

def inlineAccumulate (matched length : UInt64) : Nat :=
  min GroupCutoff.Source.maxWord (matched.toNat + length.toNat)

-- Inputs name the results of successful operand lookups. Each present
-- identity has a fixed length and contributes only on its first insertion.
def tally (size : Nat → Nat) (seen : List Nat) (distinct matched : Nat) :
    List (Option Nat) → Nat × Nat
  | [] => (distinct, matched)
  | none :: tail => tally size seen distinct matched tail
  | some p :: tail =>
    if p ∈ seen then tally size seen distinct matched tail else
      tally size (seen ++ [p]) (advance distinct) (accumulate matched (size p)) tail

def total (size : Nat → Nat) (seen : List Nat) : Nat :=
  min GroupCutoff.Source.maxWord (seen.map size).sum

end Kasumi.GroupIntake.Source
"""


if __name__ == "__main__":
    write_or_check("GroupIntakeSource", generate())
