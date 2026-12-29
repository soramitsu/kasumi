#!/usr/bin/env python3
"""Check remaining matches in Fill::top_counts, including the generated subtraction."""

from group_admission import QUERY, check_heap
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_inputs(host):
    # A scalar has one group key per row. Array postings can overlap.
    exactly(body(host, "fn count_field<"), """
        let [path] = request.group_by.as_slice() else { return None; };
        if !request.aggregate.values().all(|aggregate| {
            aggregate.function == AggregateFunction::Count && aggregate.field.is_none()
        }) { return None; }
        let field = structured.fields.get(path)?;
        (!matches!(field.kind, ScalarType::StringArray | ScalarType::NumberArray)).then_some(field)
    """)
    for caller in ("fn plan<", "fn classify_in<"):
        at(body(host, caller), """
            let Some(field) = count_field(structured, request) else { return Ok(None); };
        """)
    at(body(read(QUERY + "src/structured.rs"), "fn count_range("), """
        if self.ids.is_empty() || matches!(field.kind, ScalarType::StringArray | ScalarType::NumberArray) {
            return Ok(None);
        }
    """)
    at(body(read(QUERY + "src/joint_counts.rs"), "fn build(index: &Structured)"), """
        && !matches!(field.kind, ScalarType::StringArray | ScalarType::NumberArray)
    """)
    at(body(host, "fn collect_groups<"), """
        let mut fill = Fill {
            count: |ordinal, posting: &Posting| { self.count(ordinal, posting, candidates, cancellation) },
            matched: candidates.len(),
    """)
    at(body(host, "fn collect_known<"), """
        let mut fill = Fill {
            count: |ordinal, posting: &Posting| Ok(count(ordinal, posting)),
            matched,
    """)


def check_decisions():
    src = read(QUERY + "makoto/remaining/src/remaining.mkt")
    exactly(body(src, "pub fn empty(left: u64) -> u8"), "if left == 0 { 1 } else { 0 }")
    exactly(body(src, "pub fn consume(left: u64, count: u64, next: &mut u64) -> u8"), """
        if count > left { next = left; return 0; }
        next = left - count;
        1
    """)
    inline = read(QUERY + "makoto/remaining/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_9remaining_empty(v0: u64) -> bool"),
            "v0 == 0u64")
    exactly(body(inline, "pub fn makoto_6kasumi_9remaining_consume(v0: u64, v1: u64, v2: &mut u64) -> u8"), """
        let mut v3: bool;
        let mut v4: u64;
        v3 = v1 > v0;
        if v3 { *v2 = v0; return 0u8; }
        v4 = (v0).wrapping_sub(v1);
        *v2 = v4;
        return 1u8;
    """)


def check_binding():
    bridge = read(QUERY + "src/group_counts/remaining.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/remaining/inline.rs");')
    exactly(body(bridge, "fn empty<const RUST: bool>(left: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_9remaining_empty(left as u64);
        }
        left == 0
    """)
    exactly(body(bridge, "fn consume<const RUST: bool>(left: usize, count: usize) -> Option<usize>"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            let mut next = 0;
            let ok = inline::makoto_6kasumi_9remaining_consume(left as u64, count as u64, &mut next);
            return (ok == 1).then_some(next as usize);
        }
        left.checked_sub(count)
    """)


def generate():
    check_decisions()
    check_binding()
    host = read(QUERY + "src/group_counts.rs")
    check_inputs(host)
    check_heap(host)
    return """-- Checked against Fill::top_counts and the remaining-match decisions.
import Std
namespace Kasumi.GroupRemaining.Source

structure Rules where
  empty : Nat → Bool
  consume : Nat → Nat → Option Nat

def emptyTag (left : Nat) : Nat := if left = 0 then 1 else 0

def consumeTag (left count : Nat) : Nat × Nat :=
  if count > left then (0, left) else (1, left - count)

def makoto : Rules where
  empty left := emptyTag left == 1
  consume left count :=
    let (ok, next) := consumeTag left count
    if ok = 1 then some next else none

def inlineEmpty (left : UInt64) : Bool := left == 0

def inlineConsume (left count : UInt64) : Nat × Nat :=
  if count > left then (0, left.toNat) else (1, (left - count).toNat)

def rust : Rules where
  empty left := left == 0
  consume left count := if count ≤ left then some (left - count) else none

inductive Action where
  | stop | skip | count

-- Annotate each posting with its true intersection size. Only a counted
-- posting reads that size. Before the heap fills the action is count.
abbrev Visit := Action × Nat

def walk (d : Rules) (left : Nat) : List Visit → Option Nat
  | [] => some left
  | (action, n) :: xs =>
    if d.empty left then some left
    else match action with
    | .stop => some left
    | .skip => walk d left xs
    | .count => (d.consume left n).bind fun next => walk d next xs

end Kasumi.GroupRemaining.Source
"""


if __name__ == "__main__":
    write_or_check("GroupRemainingSource", generate())
