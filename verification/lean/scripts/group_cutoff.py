#!/usr/bin/env python3
"""Check the arithmetic used for grouped-count budgets and ordered walks."""

from mutation import exactly
from publication import at, sequence
from rust_source import body, read, write_or_check

QUERY = "crates/kasumi-query/"


def check_calls():
    host = read(QUERY + "src/group_counts.rs")
    at(read(QUERY + "src/group_counts/classify.rs"), "const MAX_VALUES: usize = 8;")
    at(read(QUERY + "src/group_counts/intake.rs"), "const MAX_POSTINGS: usize = 8;")
    sequence(body(host, "fn classify_in<"),
             "if !intake::operands(operands.len()) || !ranks_counts(request)",
             "let values = field.entries.len();",
             "if !intake::dictionary(values, filter.kind, structured.ids.len())",
             "!postings[..distinct].iter().flatten().any(|&prev| std::ptr::eq(prev, posting))",
             "postings[distinct] = Some(posting);",
             "(distinct, matched) = tally::record(distinct, matched, posting.len());",
             "let universe = structured.ids.len();",
             "if !cutoff::eligible(distinct, matched, universe) { return Ok(None); }",
             "crate::structured::check_size(matched, cap)?;",
             """let cutoff = cutoff::budget(
                 document_cost(matched, universe), ordered_upper(values, matched, universe),
                 distinct, values,
             );""",
             "if !classify_within(values, matched, universe, cutoff,")
    exactly(body(host, "fn posting_only_counts("),
            "request::posting(request, counts.matched, counts.field.entries.len(), universe,)")
    at(body(read(QUERY + "src/group_counts/request.rs"), "fn ready<const RUST: bool>("), """
        classify::cost(values, n, universe)
            .is_some_and(|cost| within::<RUST>(cost, cutoff::budget(budget, upper, 1, values)))
    """)
    exactly(body(host, "fn ordered_within<"), """
        let values = field.entries.len();
        match decision(ordered_lower(values, n, universe), upper, cutoff) {
            Decision::Fallback => return Ok(false),
            Decision::Ordered => return Ok(true),
            Decision::Inspect => {}
        }
        let iterator = workspace::imbl_iterator_bytes()?;
        memory.reserve(iterator)?;
        let mut cost = values;
        for posting in field.entries.values() {
            cancellation.check()?;
            let (total, stop) = cutoff::step(cost, intersect(posting.len(), n).1, cutoff);
            cost = total;
            if stop { break; }
        }
        memory.release(iterator)?;
        Ok(decision(cost, cost, cutoff) == Decision::Ordered)
    """)
    # With equal estimates the final decision is Ordered iff cost <= cutoff.
    exactly(body(host, "fn rust_decision("), """
        if lower > cutoff { Decision::Fallback }
        else if upper <= cutoff { Decision::Ordered }
        else { Decision::Inspect }
    """)
    exactly(body(read(QUERY + "makoto/cost/src/cost.mkt"), "pub fn decision("), """
        if lower > cutoff { return 0; }
        if upper <= cutoff { 1 } else { 2 }
    """)


def check_bindings():
    bridge = read(QUERY + "src/group_counts/cutoff.rs")
    rust, makoto = body(bridge, "mod rust"), body(bridge, "mod makoto")
    for signature, reference, generated in [
        ("pub fn eligible(distinct: usize, matched: usize, universe: usize) -> bool",
         "distinct >= 2 && matched <= universe / 2",
         "inline::makoto_6kasumi_6cutoff_eligible(distinct as u64, matched as u64, universe as u64) == 1"),
        ("pub fn budget(documents: usize, upper: usize, distinct: usize, values: usize) -> usize",
         "documents.min(upper.saturating_sub(1)).saturating_sub((distinct - 1) * values)",
         """inline::makoto_6kasumi_6cutoff_budget(
             documents as u64, upper as u64, distinct as u64, values as u64,
         ) as usize"""),
        ("pub fn step(cost: usize, next: usize, cutoff: usize) -> (usize, bool)",
         "let total = cost.saturating_add(next); (total, total > cutoff)",
         """let mut total = 0;
         let stop = inline::makoto_6kasumi_6cutoff_step(
             cost as u64, next as u64, cutoff as u64, &mut total,
         );
         (total as usize, stop == 1)"""),
    ]:
        exactly(body(rust, signature), reference)
        exactly(body(makoto, signature), generated)


def generate():
    check_calls()
    check_bindings()
    src = read(QUERY + "makoto/cutoff/src/cutoff.mkt")
    exactly(body(src, "pub fn eligible(distinct: u64, matched: u64, universe: u64) -> u8"),
            "if distinct >= 2 && matched <= universe / 2 { 1 } else { 0 }")
    exactly(body(src, "fn remaining(documents: u64, upper: u64, setup: u64) -> u64"), """
        if upper == 0 { return 0; }
        let limit = if documents < upper { documents } else { upper - 1 };
        if limit > setup { limit - setup } else { 0 }
    """)
    exactly(body(src, "pub fn budget(documents: u64, upper: u64, distinct: u64, values: u64) -> u64"), """
        if distinct == 0 || distinct > 8 || values == 0 || values > 8 { return 0; }
        let setup = (distinct - 1) *% values;
        remaining(documents, upper, setup)
    """)
    exactly(body(src, "fn plus(a: u64, b: u64) -> u64"), """
        if a > u64::MAX - b { return u64::MAX; }
        a + b
    """)
    exactly(body(src, "pub fn step(cost: u64, next: u64, cutoff: u64, total: &mut u64) -> u8"), """
        total = plus(cost, next);
        if total > cutoff { 1 } else { 0 }
    """)

    return """-- Checked against the Makoto and Rust grouped-count cutoffs.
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
"""


if __name__ == "__main__":
    write_or_check("GroupCutoffSource", generate())
