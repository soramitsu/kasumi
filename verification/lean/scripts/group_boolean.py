#!/usr/bin/env python3
"""Check Boolean candidate unions, complements and conjunct stopping."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    # group_candidate, group_probe and group_range cover replace, nonempty and over.
    src = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(src, "pub fn minus(universe: u64, excluded: u64) -> u64"), """
        if excluded > universe {
            return 0;
        }
        universe - excluded
    """)
    exactly(body(src, "pub fn half(excluded: u64, total: u64) -> u8"),
            "if excluded <= total / 2 { 1 } else { 0 }")
    exactly(body(src, "pub fn empty(next: u64) -> u8"),
            "if next == 0 { 1 } else { 0 }")
    inline = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_7posting_minus(v0: u64, v1: u64) -> u64"), """
        let mut v2: bool;
        let mut v3: u64;
        v2 = v1 > v0;
        if v2 { return 0u64; }
        v3 = (v0).wrapping_sub(v1);
        return v3;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_7posting_half(v0: u64, v1: u64) -> u8"), """
        let mut v2: u64;
        let mut v3: bool;
        let mut v4: u8;
        v2 = v1 / 2u64;
        v3 = v0 <= v2;
        if v3 { v4 = 1u8; } else { v4 = 0u8; }
        return v4;
    """)
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_empty(v0: u64) -> bool"),
            "v0 == 0u64")


def check_binding():
    bridge = read(QUERY + "src/structured/posting.rs")
    at(bridge, """
        #[derive(Clone, Copy, Default)]
        pub(super) struct BooleanPolicy {
            #[cfg(feature = "makoto-counts")]
            rust_swap: bool,
            #[cfg(feature = "makoto-counts")]
            rust_walk: bool,
            #[cfg(feature = "makoto-counts")]
            rust_limit: bool,
            #[cfg(feature = "makoto-counts")]
            rust_minus: bool,
            #[cfg(feature = "makoto-counts")]
            rust_half: bool,
            #[cfg(feature = "makoto-counts")]
            rust_stop: bool,
        }

        impl BooleanPolicy {
            #[inline]
            pub(super) fn current() -> Self {
                #[cfg(all(test, feature = "makoto-counts"))]
                {
                    use crate::paired_bench::{
                        CountBooleanHalf, CountBooleanLimit, CountBooleanMinus, CountBooleanStop,
                        CountBooleanSwap, CountBooleanWalk, Counts, reference,
                    };
                    let component = reference();
                    Self {
                        rust_swap: matches!(component, Some(Counts | CountBooleanSwap)),
                        rust_walk: matches!(component, Some(Counts | CountBooleanWalk)),
                        rust_limit: matches!(component, Some(Counts | CountBooleanLimit)),
                        rust_minus: matches!(component, Some(Counts | CountBooleanMinus)),
                        rust_half: matches!(component, Some(Counts | CountBooleanHalf)),
                        rust_stop: matches!(component, Some(Counts | CountBooleanStop)),
                    }
                }
                #[cfg(not(all(test, feature = "makoto-counts")))]
                Self::default()
            }

            #[cfg(all(test, feature = "makoto-counts"))]
            pub(super) fn rust() -> Self {
                Self {
                    rust_swap: true,
                    rust_walk: true,
                    rust_limit: true,
                    rust_minus: true,
                    rust_half: true,
                    rust_stop: true,
                }
            }

            #[inline]
            pub(super) fn swap(self, total: usize, length: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_swap {
                    return inline::predicate_makoto_6kasumi_7posting_replace(total as u64, length as u64);
                }
                total < length
            }

            #[inline]
            pub(super) fn walk(self, other: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_walk {
                    return inline::predicate_makoto_6kasumi_7posting_nonempty(other as u64);
                }
                other != 0
            }

            #[inline]
            pub(super) fn limit(self, size: usize, cap: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_limit {
                    return inline::predicate_makoto_6kasumi_7posting_over(size as u64, cap as u64);
                }
                size > cap
            }

            #[inline]
            pub(super) fn minus(self, universe: usize, excluded: usize) -> usize {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_minus {
                    return inline::makoto_6kasumi_7posting_minus(universe as u64, excluded as u64)
                        as usize;
                }
                universe.saturating_sub(excluded)
            }

            #[inline]
            pub(super) fn half(self, excluded: usize, total: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_half {
                    return inline::makoto_6kasumi_7posting_half(excluded as u64, total as u64) == 1;
                }
                excluded <= total / 2
            }

            #[inline]
            pub(super) fn stop(self, next: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_stop {
                    return inline::predicate_makoto_6kasumi_7posting_empty(next as u64);
                }
                next == 0
            }
        }
    """)


def check_walks():
    host = read(QUERY + "src/structured.rs")
    walk = body(host, """fn candidates<S: DocumentSource + ?Sized, W: crate::QueryWorkspace>(
        &self, source: &S, node: &Node<'_>, universe: &IdSet, resident_universe: bool,
        allow_scan: bool, allow_index_reads: bool, cap: usize, cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> ReadResult<IdSet, S::Failure>""")
    # Require the complete prefix up to the separate leaf handler. The
    # returned IDs from leaves, scans and range intersections are inputs.
    exactly(walk[:at(walk, "Node::Leaf { path, test } => {")], """
        cancellation.check()?;
        if allow_scan
            && matches!(node, Node::And(_) | Node::Or(_) | Node::Not(_))
            && let Some(scan) = Scan::prepare(node, &self.fields)?
            && scan.has_leaf()
        {
            check_size(universe.len(), cap)?;
            #[cfg(feature = "makoto-predicate")]
            let scan = predicate::Filter::new(&scan, universe.len());
            let mut selected = IdSet::new();
            for id in universe {
                let matched =
                    document_source::with_live(source, id, None, cancellation, |document| {
                        scan.evaluate(&document.body, cancellation)
                    })?;
                if matched {
                    selected.insert(id.clone());
                }
            }
            return Ok(selected);
        }
        let policy = posting::BooleanPolicy::current();
        let charge = |size| {
            #[cfg(all(test, feature = "makoto-counts"))]
            posting::observe_boolean(4);
            if policy.limit(size, cap) {
                return Err(exhausted("query candidate budget exceeded"));
            }
            Ok(())
        };
        match node {
            Node::All => {
                check_size(universe.len(), cap)?;
                Ok(universe.clone())
            }
            Node::And(children) => {
                let order = self.conjunct_order(children, universe.len(), resident_universe)?;
                if let [first, second] = order.as_slice()
                    && resident_universe
                    && universe.ptr_eq(&self.ids)
                    && let Some(ids) = self.intersect_range_posting(
                        &children[*first],
                        &children[*second],
                        cap,
                        cancellation,
                    )?
                {
                    return Ok(ids);
                }
                let mut survivors: Option<IdSet> = None;
                for position in order {
                    let input = survivors.as_ref().unwrap_or(universe);
                    let next = self.candidates(
                        source,
                        &children[position],
                        input,
                        resident_universe,
                        allow_scan,
                        allow_index_reads,
                        cap,
                        cancellation,
                        memory,
                    )?;
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_boolean(32);
                    let empty = policy.stop(next.len());
                    survivors = Some(next);
                    if empty {
                        break;
                    }
                }
                Ok(survivors.unwrap_or_else(|| universe.clone()))
            }
            Node::Or(children) => {
                let mut candidates = IdSet::new();
                for child in children {
                    let mut other = self.candidates(
                        source,
                        child,
                        universe,
                        resident_universe,
                        allow_scan,
                        allow_index_reads,
                        cap,
                        cancellation,
                        memory,
                    )?;
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_boolean(1);
                    if policy.swap(candidates.len(), other.len()) {
                        std::mem::swap(&mut candidates, &mut other);
                    }
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_boolean(2);
                    if policy.walk(other.len()) && !candidates.ptr_eq(&other) {
                        for id in &other {
                            cancellation.check()?;
                            candidates.insert(Arc::clone(id));
                        }
                    }
                    charge(candidates.len())?;
                }
                Ok(candidates)
            }
            Node::Not(child) => {
                if matches!(**child, Node::All) {
                    return Ok(IdSet::new());
                }
                let excluded = self.candidates(
                    source,
                    child,
                    universe,
                    resident_universe,
                    allow_scan,
                    allow_index_reads,
                    cap,
                    cancellation,
                    memory,
                )?;
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_boolean(8);
                charge(policy.minus(universe.len(), excluded.len()))?;
                Ok(complement(universe, &excluded, cancellation, policy)?)
            }
    """)
    exactly(body(host, """fn complement(
        universe: &IdSet, excluded: &IdSet, cancellation: &QueryCancellation,
        policy: posting::BooleanPolicy,
    ) -> Result<IdSet>"""), """
        #[cfg(all(test, feature = "makoto-counts"))]
        posting::observe_boolean(16);
        if policy.half(excluded.len(), universe.len()) {
            let mut candidates = universe.clone();
            for id in excluded {
                cancellation.check()?;
                candidates.remove(id);
            }
            return Ok(candidates);
        }
        let mut candidates = IdSet::new();
        for id in universe {
            cancellation.check()?;
            if !excluded.contains(id) {
                candidates.insert(id.clone());
            }
        }
        Ok(candidates)
    """)


def generate():
    check_decisions()
    check_binding()
    check_walks()
    return """\
-- Checked against Structured::candidates, complement, the Makoto posting
-- decisions, generated arithmetic and native feature bindings.
import Kasumi.GroupCandidate

namespace Kasumi.GroupBoolean.Source
open GroupCandidate.Source (Ids add)

def minus (domain excluded : Nat) : Nat :=
  if excluded > domain then 0 else domain - excluded

def half (excluded domain : Nat) : UInt8 := if excluded ≤ domain / 2 then 1 else 0

def empty (n : Nat) : UInt8 := if n = 0 then 1 else 0

def inlineMinus (u e : UInt64) : UInt64 := if e > u then 0 else u - e

def inlineHalf (e u : UInt64) : UInt8 := if e ≤ u / 2 then 1 else 0

def inlineEmpty (n : UInt64) : Bool := n == 0

structure Policy where
  swap : Nat → Nat → Bool
  walk : Nat → Bool
  reject : Nat → Nat → Bool
  subtract : Nat → Nat → Nat
  remove : Nat → Nat → Bool
  stop : Nat → Bool

def makoto : Policy where
  swap := GroupCandidate.Source.makoto.swap
  walk := GroupProbe.Source.makoto.lookup
  reject := GroupRange.Source.makoto.reject
  subtract := minus
  remove e u := half e u == 1
  stop n := empty n == 1

def rust : Policy where
  swap n k := n < k
  walk n := n != 0
  reject n cap := n > cap
  subtract u e := u - e
  remove e u := e ≤ u / 2
  stop n := n == 0

def choose (s w r m h t : Bool) : Policy where
  swap := if s then rust.swap else makoto.swap
  walk := if w then rust.walk else makoto.walk
  reject := if r then rust.reject else makoto.reject
  subtract := if m then rust.subtract else makoto.subtract
  remove := if h then rust.remove else makoto.remove
  stop := if t then rust.stop else makoto.stop

inductive Failure where
  | cancelled
  | budget
  | host (code : Nat)

abbrev Result := Except Failure Ids
abbrev Poll := Nat → Bool

-- The poll precedes each insertion, removal or membership test.
def visit (step : Ids → Nat → Ids) (poll : Poll) (i : Nat) (ids : Ids) : Ids → Result
  | [] => .ok ids
  | x :: xs =>
    if poll i then visit step poll (i + 1) (step ids x) xs
    else .error .cancelled

def bases (d : Policy) (ids other : Ids) : Ids × Ids :=
  if d.swap ids.length other.length then (other, ids) else (ids, other)

def combine (d : Policy) (cap : Nat) (poll : Poll) (shared : Bool) (ids other : Ids) : Result :=
  let (base, rest) := bases d ids other
  let work := if d.walk rest.length && !shared then rest else []
  match visit (fun acc x => add x acc) poll 0 base work with
  | .error e => .error e
  | .ok out => if d.reject out.length cap then .error .budget else .ok out

-- Every disjunct sees the original domain. Its result and cancellation
-- outcomes are supplied by the host. Root sharing depends on the accumulator.
structure Branch where
  child : Result
  shared : Ids → Bool
  poll : Poll

def disjoin (d : Policy) (cap : Nat) (ids : Ids) : List Branch → Result
  | [] => .ok ids
  | b :: bs =>
    match b.child with
    | .error e => .error e
    | .ok other =>
      match combine d cap b.poll (b.shared ids) ids other with
      | .error e => .error e
      | .ok out => disjoin d cap out bs

-- These child calls are already in the order selected by conjunct_order.
def narrow (d : Policy) (ids : Ids) : List (Ids → Result) → Result
  | [] => .ok ids
  | child :: rest =>
    match child ids with
    | .error e => .error e
    | .ok next => if d.stop next.length then .ok next else narrow d next rest

def retain (excluded acc : Ids) (x : Nat) : Ids :=
  if x ∈ excluded then acc else acc ++ [x]

def complement (d : Policy) (poll : Poll) (domain excluded : Ids) : Result :=
  if d.remove excluded.length domain.length then visit List.erase poll 0 domain excluded
  else visit (retain excluded) poll 0 [] domain

-- A missing child denotes the canonical Not(All), which never recurses.
def negate (d : Policy) (cap : Nat) (poll : Poll) (domain : Ids) : Option Result → Result
  | none => .ok []
  | some (.error e) => .error e
  | some (.ok excluded) =>
    if d.reject (d.subtract domain.length excluded.length) cap then .error .budget
    else complement d poll domain excluded

-- Earlier scan and two-index shortcuts, including their failures, are
-- supplied at the branch boundary. No Boolean decision runs before entry.
inductive Plan where
  | shortcut (value : Result)
  | andThen (order : List (Ids → Result))
  | orElse (children : List Branch)
  | neg (child : Option Result) (poll : Poll)

def candidates (d : Policy) (alive : Bool) (cap : Nat) (domain : Ids) (plan : Plan) : Result :=
  if alive then
    match plan with
    | .shortcut value => value
    | .andThen order => narrow d domain order
    | .orElse children => disjoin d cap [] children
    | .neg child poll => negate d cap poll domain child
  else .error .cancelled

end Kasumi.GroupBoolean.Source
"""


if __name__ == "__main__":
    write_or_check("GroupBooleanSource", generate())
