#!/usr/bin/env python3
"""Check CountRank's sort eligibility and directions against the resolved sort keys."""

from group_admission import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_guard(host):
    exactly(body(host, "fn rust_rankable(bound: usize, budget: usize, possible: usize, limit: usize) -> bool"),
            "bound <= budget && limit < possible")
    exactly(body(read(QUERY + "src/group_counts/makoto.rs"),
                 "fn rankable(bound: usize, budget: usize, possible: usize, limit: usize) -> bool"), """
        inline::makoto_6kasumi_4cost_rankable(
            bound as u64, budget as u64, possible as u64, limit as u64,
        ) == 1
    """)
    exactly(body(read(QUERY + "makoto/cost/src/cost.mkt"),
                 "pub fn rankable(bound: u64, budget: u64, possible: u64, limit: u64) -> u8"),
            "if bound <= budget && limit < possible { 1 } else { 0 }")
    exactly(body(read(QUERY + "makoto/cost/inline.rs"),
                 "pub fn makoto_6kasumi_4cost_rankable(v0: u64, v1: u64, v2: u64, v3: u64) -> u8"), """
        let mut v4: bool; let mut v5: bool; let mut v6: bool; let mut v7: u8;
        v4 = v0 <= v1;
        if v4 { v6 = v3 < v2; v5 = v6; } else { v5 = false; }
        if v5 { v7 = 1u8; } else { v7 = 0u8; }
        return v7;
    """)


def check_decisions():
    src = read(QUERY + "makoto/direction/src/direction.mkt")
    exactly(body(src, "pub fn lead(kind: u8, descending: u8) -> u8"), """
        if kind != 2 { return 0; }
        if descending == 1 { 2 } else { 1 }
    """)
    exactly(body(src, "pub fn tie(kind: u8, descending: u8) -> u8"), """
        if kind == 2 { return 0; }
        if kind == 1 && descending == 1 { 2 } else { 1 }
    """)
    inline = read(QUERY + "makoto/direction/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_9direction_lead(v0: u8, v1: u8) -> u8"), """
        let mut v2: bool; let mut v3: bool; let mut v4: u8;
        v2 = v0 != 2u8;
        if v2 { return 0u8; }
        v3 = v1 == 1u8;
        if v3 { v4 = 2u8; } else { v4 = 1u8; }
        return v4;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_9direction_tie(v0: u8, v1: u8) -> u8"), """
        match (v0, v1) { (2, _) => 0, (1, 1) => 2, _ => 1, }
    """)


def check_binding(host):
    bridge = read(QUERY + "src/group_counts/direction.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/direction/inline.rs");')
    exactly(body(bridge, "fn encode(key: Option<&(GroupSort, bool)>) -> (u8, u8)"), """
        match key {
            None => (0, 0),
            Some((GroupSort::Group(_), desc)) => (1, u8::from(*desc)),
            Some((GroupSort::Value(_), desc)) => (2, u8::from(*desc)),
        }
    """)
    exactly(body(bridge, "fn decode(tag: u8) -> Option<bool>"), """
        match tag {
            0 => None,
            1 => Some(false),
            2 => Some(true),
            _ => unreachable!("invalid count direction tag"),
        }
    """)
    sig = "(keys: &[(GroupSort, bool)]) -> Option<(bool, bool)>"
    exactly(body(bridge, "fn rust" + sig), """
        let &(GroupSort::Value(_), descending) = keys.first()? else { return None; };
        let reverse_ties = keys.iter()
            .find_map(|(key, descending)| matches!(key, GroupSort::Group(_)).then_some(*descending))
            .unwrap_or(false);
        Some((descending, reverse_ties))
    """)
    exactly(body(bridge, "fn makoto" + sig), """
        let mut keys = keys.iter();
        let (kind, desc) = encode(keys.next());
        let descending = decode(inline::makoto_6kasumi_9direction_lead(kind, desc))?;
        let tie = |key| {
            let (kind, desc) = encode(key);
            decode(inline::makoto_6kasumi_9direction_tie(kind, desc))
        };
        let reverse_ties = keys.find_map(|key| tie(Some(key))).or_else(|| tie(None))?;
        Some((descending, reverse_ties))
    """)
    exactly(body(bridge, "fn resolve" + sig), """
        #[cfg(feature = "makoto-counts")] {
            #[cfg(test)]
            if crate::paired_bench::Counts.use_rust() || crate::paired_bench::CountDirection.use_rust() {
                return rust(keys);
            }
            makoto(keys)
        }
        #[cfg(not(feature = "makoto-counts"))]
        rust(keys)
    """)
    exactly(body(host, """fn from_order(
        order: &GroupOrder, possible: usize, bound: usize, limits: &Limits,
    ) -> Option<Self>"""), """
        let limit = order.limit
            .filter(|&limit| rankable(bound, limits.max_query_groups, possible, limit))?;
        let (descending, reverse_ties) = direction::resolve(&order.keys)?;
        Some(Self { limit, descending, reverse_ties, })
    """)
    exactly(body(host, "fn tie_order<T>("), """
        std::iter::from_fn(move || {
            if self.reverse_ties { entries.next_back() } else { entries.next() }
        })
    """)


def check_sort():
    groups = read(QUERY + "src/groups.rs")
    exactly(body(groups, "enum GroupSort"), "Group(usize), Value(usize),")
    at(body(groups, "impl GroupOrder"), """
        for sort in &request.sort {
            keys.push((resolve(&sort.field, request)?, sort.direction == Direction::Desc,));
        }
    """)
    source = read(QUERY + "src/lib.rs")
    at(body(source, "impl Accumulator"), "(Self::Count(left), Self::Count(right)) => left.cmp(right),")
    at(body(source, "fn rank_groups<"), """
        cancellation::smallest(&mut chosen, returned, cancellation, |&left, &right| {
            for &(key, descending) in &order.keys {
                let ordering = match key {
                    GroupSort::Group(position) => {
                        let slot = order.slot[position];
                        entries[left].0[slot].value.cmp(&entries[right].0[slot].value)
                    }
                    GroupSort::Value(index) => {
                        let (a, b) = (&entries[left].1[index], &entries[right].1[index]);
                        match aggregates[index].function {
                            AggregateFunction::Count | AggregateFunction::Sum
                            | AggregateFunction::Min | AggregateFunction::Max => a.compare(b),
                            AggregateFunction::Avg => {
                                let column = averaged.iter().position(|averaged| *averaged == index)
                                    .expect("every averaged sort key is computed");
                                let at = |group: usize| &averages[group * averaged.len() + column];
                                at(left).cmp(at(right))
                            }
                        }
                    }
                };
                let ordering = if descending { ordering.reverse() } else { ordering };
                if !ordering.is_eq() { return ordering; }
            }
            left.cmp(&right)
        })?;
    """)


def generate():
    host = read(QUERY + "src/group_counts.rs")
    check_guard(host)
    check_decisions()
    check_binding(host)
    check_sort()
    return """-- Checked against CountRank::from_order, the sort decisions and rank_groups.
import Std
namespace Kasumi.GroupDirection.Source

-- The only group column is scalar. Every value sort refers to the same
-- document count, so neither the slot nor the count alias affects a comparison.
inductive Key where
  | group (reverse : Bool)
  | value (reverse : Bool)

def encode : Option Key → UInt8 × UInt8
  | none => (0, 0)
  | some (.group d) => (1, if d then 1 else 0)
  | some (.value d) => (2, if d then 1 else 0)

def lead (kind desc : UInt8) : UInt8 :=
  if kind ≠ 2 then 0 else if desc = 1 then 2 else 1

def tie (kind desc : UInt8) : UInt8 :=
  if kind = 2 then 0 else if kind = 1 ∧ desc = 1 then 2 else 1

def inlineLead (kind desc : UInt8) : UInt8 :=
  if kind != 2 then 0 else if desc == 1 then 2 else 1

def inlineTie (kind desc : UInt8) : UInt8 :=
  match kind, desc with
  | 2, _ => 0
  | 1, 1 => 2
  | _, _ => 1

def decode (code : UInt8) : Option Bool :=
  if code = 0 then none else some (code == 2)

def step (f : UInt8 → UInt8 → UInt8) (key : Option Key) : Option Bool :=
  let (kind, desc) := encode key
  decode (f kind desc)

def ties : List Key → Option Bool
  | [] => step tie none
  | k :: ks => (step tie (some k)).orElse fun _ => ties ks

def resolve (keys : List Key) : Option (Bool × Bool) := do
  let descending ← step lead keys.head?
  let reverse ← ties keys.tail
  return (descending, reverse)

def firstGroup : List Key → Bool
  | [] => false
  | .value _ :: ks => firstGroup ks
  | .group d :: _ => d

def rust : List Key → Option (Bool × Bool)
  | .value d :: ks => some (d, firstGroup ks)
  | _ => none

def rankable (bound budget possible limit : Nat) : UInt8 :=
  if bound ≤ budget ∧ limit < possible then 1 else 0

def inlineRankable (bound budget possible limit : UInt64) : UInt8 :=
  if (if bound ≤ budget then decide (limit < possible) else false) then 1 else 0

def fromOrder (bound budget possible : Nat) (limit : Option Nat) (keys : List Key) :
    Option (Nat × Bool × Bool) := do
  let n ← limit
  if rankable bound budget possible n = 1 then
    return (n, ← resolve keys)
  else none

def directed (reverse : Bool) (ord : Ordering) : Ordering :=
  if reverse then ord.swap else ord

-- count and group are the respective comparisons of the same two rows.
-- Positions break any remaining ties in ascending group order.
def compareKeys (count group : Ordering) : List Key → Ordering
  | [] => group
  | k :: ks =>
    let cmp := match k with
      | .value d => directed d count
      | .group d => directed d group
    if cmp = .eq then compareKeys count group ks else cmp

end Kasumi.GroupDirection.Source
"""


if __name__ == "__main__":
    write_or_check("GroupDirectionSource", generate())
