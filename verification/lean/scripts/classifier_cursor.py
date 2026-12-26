#!/usr/bin/env python3
"""Check cursor admission and lookahead against the Rust and Makoto bodies."""

from mutation import exactly
from publication import at, sequence
from rust_source import body, read, write_or_check

QUERY = "crates/kasumi-query/"


def generate():
    host = read(QUERY + "src/group_counts/classify.rs")
    sequence(body(host, "fn count_prefix<"),
             "if cursor::eligible(total) && let Some(&start) = ids.peek()",
             "(cursor::posting(group.len(), total) && group.get(start).is_some_and(|owner| Arc::ptr_eq(owner, start)))",
             "shared_prefix(group, start, ids, total, cancellation, memory)?")
    sequence(body(host, "fn shared_prefix<"),
             "let lookahead = cursor::lookahead(group.len(), total);",
             "if !posted.by_ref().take(lookahead).any(|owner| Arc::ptr_eq(owner, candidate))")
    at(body(host, "fn pair_counts<"), "if !cursor::pair(left.len(), right.len()) { return Ok(None); }")

    src = read(QUERY + "makoto/cursor/src/cursor.mkt")
    exactly(body(src, "pub fn eligible(total: u64) -> u8"), "if total >= 64 { 1 } else { 0 }")
    exactly(body(src, "pub fn posting(length: u64, total: u64) -> u8"), """
        if total > 1152921504606846975 { return 1; }
        if length <= 16 * total { 1 } else { 0 }
    """)
    exactly(body(src, "pub fn lookahead(length: u64, total: u64) -> u64"), """
        if total == 0 || length == 0 { return 0; }
        let gap = (length - 1) / total;
        if gap >= 16 { return 0; }
        2 * (1 + gap)
    """)
    exactly(body(src, "pub fn pair(left: u64, right: u64) -> u8"),
            "if left >= 64 && right >= 64 { 1 } else { 0 }")

    bridge = read(QUERY + "src/group_counts/classify/cursor.rs")
    rust, makoto = body(bridge, "mod rust"), body(bridge, "mod makoto")
    for name, params, reference in [
        ("eligible", ["total"], "total >= 64"),
        ("posting", ["length", "total"], "length <= total.saturating_mul(16)"),
        ("lookahead", ["length", "total"], "2 * length.div_ceil(total)"),
        ("pair", ["left", "right"], "left.min(right) >= 64"),
    ]:
        args = ", ".join(f"{x}: usize" for x in params)
        output, decode = ("usize", "as usize") if name == "lookahead" else ("bool", "== 1")
        signature = f"pub fn {name}({args}) -> {output}"
        exactly(body(rust, signature), reference)
        inputs = ", ".join(f"{x} as u64" for x in params)
        exactly(body(makoto, signature), f"inline::makoto_6kasumi_6cursor_{name}({inputs}) {decode}")

    return """-- Checked against the classifier's cursor arithmetic.
import Std
namespace Kasumi.ClassifierCursor.Source

def eligible (total : Nat) : Nat := if total ≥ 64 then 1 else 0
def posting (length total : Nat) : Nat :=
  if total > 1152921504606846975 then 1 else if length ≤ 16 * total then 1 else 0
def lookahead (length total : Nat) : Nat :=
  if total = 0 ∨ length = 0 then 0 else
    let gap := (length - 1) / total
    if gap ≥ 16 then 0 else 2 * (1 + gap)
def pair (left right : Nat) : Nat := if left ≥ 64 ∧ right ≥ 64 then 1 else 0

-- Rust usize arithmetic on the 64-bit target. div_ceil is specified
-- mathematically, with a positive divisor at the call site.
def maxWord : Nat := 2^64 - 1
def rustEligible (total : Nat) : Prop := total ≥ 64
def rustPosting (length total : Nat) : Prop := length ≤ min maxWord (total * 16)
def rustLookahead (length total : Nat) : Nat := 2 * ((length + total - 1) / total)
def rustPair (left right : Nat) : Prop := min left right ≥ 64

end Kasumi.ClassifierCursor.Source
"""


if __name__ == "__main__":
    write_or_check("ClassifierCursorSource", generate())
