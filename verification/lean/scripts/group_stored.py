#!/usr/bin/env python3
"""Check stored Boolean candidate selection, recursive calls and workspace order."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_binding():
    # GroupBoolean and GroupRange project the shared Makoto predicates and exports.
    posting = read(QUERY + "src/structured/posting.rs")
    at(posting, "pub(crate) mod stored;")
    exactly(body(posting, "mod inline"), 'include!("../../makoto/posting/inline.rs");')
    bridge = read(QUERY + "src/structured/posting/stored.rs")
    at(bridge, """
        #[cfg(feature = "makoto-counts")]
        use super::inline;

        #[cfg(feature = "makoto-counts")]
        pub(in crate::structured) const STOP: u8 = 1;
        #[cfg(feature = "makoto-counts")]
        pub(in crate::structured) const ADOPT: u8 = 2;
        #[cfg(feature = "makoto-counts")]
        pub(in crate::structured) const LIMIT: u8 = 4;

        #[derive(Clone, Copy, Default)]
        pub(in crate::structured) struct Policy {
            #[cfg(feature = "makoto-counts")]
            pub(super) rust: u8,
        }

        impl Policy {
            #[inline]
            pub(in crate::structured) fn current() -> Self {
                #[cfg(all(test, feature = "makoto-counts"))]
                {
                    use crate::paired_bench::{
                        CountStoredAdopt, CountStoredLimit, CountStoredStop, Counts, reference,
                    };
                    let rust = match reference() {
                        Some(Counts) => u8::MAX,
                        Some(CountStoredStop) => STOP,
                        Some(CountStoredAdopt) => ADOPT,
                        Some(CountStoredLimit) => LIMIT,
                        _ => 0,
                    };
                    Self { rust }
                }
                #[cfg(not(all(test, feature = "makoto-counts")))]
                Self::default()
            }

            #[inline]
            pub(in crate::structured) fn stop(self, survivors: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if self.rust & STOP == 0 {
                    return inline::predicate_makoto_6kasumi_7posting_empty(survivors as u64);
                }
                survivors == 0
            }

            #[inline]
            pub(in crate::structured) fn adopt(self, union: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if self.rust & ADOPT == 0 {
                    return inline::predicate_makoto_6kasumi_7posting_empty(union as u64);
                }
                union == 0
            }

            #[inline]
            pub(in crate::structured) fn fits(self, size: usize, cap: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if self.rust & LIMIT == 0 {
                    return inline::predicate_makoto_6kasumi_7posting_visit(size as u64, cap as u64);
                }
                size < cap
            }
        }
    """)


def check_walk():
    host = read(QUERY + "src/structured.rs")
    at(host, "use posting::stored;")
    exactly(body(host, """
        fn stored_candidates<S: DocumentSource + ?Sized, W: crate::QueryWorkspace>(
            &self,
            source: &S,
            node: &Node<'_>,
            restrict: Option<&IdSet>,
            cap: usize,
            cancellation: &QueryCancellation,
            memory: &mut crate::QueryMemory<W>,
        ) -> ReadResult<Option<IdSet>, S::Failure>
    """), """
        cancellation.check()?;
        memory.scope(|memory| {
            let baseline = memory.live_bytes();
            let result = match node {
                Node::And(children) if !children.is_empty() => {
                    let policy = stored::Policy::current();
                    let mut survivors = None;
                    let mut survivor_bytes = 0;
                    for i in
                        self.conjunct_order(children, restrict.unwrap_or(&self.ids).len(), false)?
                    {
                        let before = memory.live_bytes();
                        let input = survivors.as_ref().or(restrict);
                        let Some(next) = self.stored_candidates(
                            source,
                            &children[i],
                            input,
                            cap,
                            cancellation,
                            memory,
                        )?
                        else {
                            return Ok((None, 0));
                        };
                        let next_bytes = memory.live_bytes() - before;
                        survivors = Some(next);
                        memory.release(survivor_bytes)?;
                        survivor_bytes = next_bytes;
                        #[cfg(all(test, feature = "makoto-counts"))]
                        stored::observe(stored::STOP);
                        if survivors.as_ref().is_some_and(|ids| policy.stop(ids.len())) {
                            break;
                        }
                    }
                    survivors
                }
                Node::Or(children) if !children.is_empty() => {
                    let policy = stored::Policy::current();
                    let mut union = IdSet::new();
                    for child in children {
                        let before = memory.live_bytes();
                        let Some(posting) = self.stored_candidates(
                            source,
                            child,
                            restrict,
                            cap,
                            cancellation,
                            memory,
                        )?
                        else {
                            return Ok((None, 0));
                        };
                        let posting_bytes = memory.live_bytes() - before;
                        #[cfg(all(test, feature = "makoto-counts"))]
                        stored::observe(stored::ADOPT);
                        if policy.adopt(union.len()) {
                            union = posting;
                            continue;
                        }
                        for id in &posting {
                            cancellation.check()?;
                            if !union.contains(id) {
                                #[cfg(all(test, feature = "makoto-counts"))]
                                stored::observe(stored::LIMIT);
                                if !policy.fits(union.len(), cap) {
                                    return Err(exhausted("query candidate budget exceeded").into());
                                }
                                reserve_posting_id(memory, id)?;
                                union.insert(id.clone());
                            }
                        }
                        drop(posting);
                        memory.release(posting_bytes)?;
                    }
                    Some(union)
                }
                Node::Leaf { .. } => {
                    self.stored_leaf(source, node, restrict, cap, cancellation, memory)?
                }
                _ => None,
            };
            let retained = if result.is_some() {
                memory.live_bytes() - baseline
            } else {
                0
            };
            Ok((result, retained))
        })
    """)


def generate():
    check_binding()
    check_walk()
    return """-- Checked against Structured::stored_candidates and its posting policy.
-- GroupBoolean and GroupRange check the empty and visit implementations.
import Kasumi.GroupBoolean

namespace Kasumi.GroupStored.Source
open GroupCandidate.Source (Ids)

structure Policy where
  stop : Nat → Bool
  adopt : Nat → Bool
  fits : Nat → Nat → Bool

def makoto : Policy where
  stop := GroupBoolean.Source.makoto.stop
  adopt := GroupBoolean.Source.makoto.stop
  fits := GroupRange.Source.makoto.allow

def rust : Policy where
  stop n := n == 0
  adopt n := n == 0
  fits n cap := n < cap

def choose (mask : UInt8) : Policy where
  stop := if mask &&& 1 == 0 then makoto.stop else rust.stop
  adopt := if mask &&& 2 == 0 then makoto.adopt else rust.adopt
  fits := if mask &&& 4 == 0 then makoto.fits else rust.fits

structure Batch where
  ids : Ids
  bytes : Nat

inductive Failure where
  | cancelled
  | budget
  | unordered
  | incomplete
  | host (code : Nat)

-- None requests fallback. The callback sees its restriction and the
-- additional live bytes held by its parent when the child starts.
abbrev Result := Except Failure (Option Batch)
abbrev Child := Option Ids → Nat → Result

def input (r : Option Ids) (prev : Option Batch) : Option Ids :=
  (prev.map Batch.ids).or r

def live (prev : Option Batch) : Nat := (prev.map Batch.bytes).getD 0

-- Conjuncts are supplied in the order returned by conjunct_order.
def narrow (d : Policy) (initial : Option Ids) (prev : Option Batch) : List Child → Result
  | [] => .ok prev
  | c :: cs =>
    match c (input initial prev) (live prev) with
    | .error e => .error e
    | .ok none => .ok none
    | .ok (some next) =>
      if d.stop next.ids.length then .ok (some next)
      else narrow d initial (some next) cs

structure Branch where
  child : Child
  poll : Nat → Bool
  -- Position, ID and live bytes above the baseline. On success the
  -- callback supplies the additional bytes charged by reserve_posting_id.
  reserve : Nat → Nat → Nat → Except Failure Nat

def merge (d : Policy) (cap : Nat) (b : Branch) (held i : Nat) (a : Batch) :
    Ids → Except Failure Batch
  | [] => .ok a
  | x :: xs =>
    if b.poll i then
      if x ∈ a.ids then merge d cap b held (i + 1) a xs
      else if d.fits a.ids.length cap then
        match b.reserve i x (a.bytes + held) with
        | .error e => .error e
        | .ok n => merge d cap b held (i + 1) ⟨x :: a.ids, a.bytes + n⟩ xs
      else .error .budget
    else .error .cancelled

-- Moving the posting keeps its charge. Merging holds it for the entire
-- walk and retains only the accumulator and new reservations at exit.
def combine (d : Policy) (cap : Nat) (b : Branch) (a p : Batch) : Except Failure Batch :=
  if d.adopt a.ids.length then .ok ⟨p.ids, a.bytes + p.bytes⟩
  else merge d cap b p.bytes 0 a p.ids

def disjoin (d : Policy) (cap : Nat) (initial : Option Ids) (a : Batch) :
    List Branch → Result
  | [] => .ok (some a)
  | b :: bs =>
    match b.child initial a.bytes with
    | .error e => .error e
    | .ok none => .ok none
    | .ok (some p) =>
      match combine d cap b a p with
      | .error e => .error e
      | .ok next => disjoin d cap initial next bs

inductive Plan where
  | andThen (order : Except Failure (List Child))
  | orElse (branches : List Branch)
  | leaf (child : Child)
  | unsupported

def candidates (d : Policy) (alive : Bool) (initial : Option Ids) (cap : Nat)
    (plan : Plan) : Result :=
  if alive then
    match plan with
    | .andThen (.error e) => .error e
    | .andThen (.ok cs) => narrow d initial none cs
    | .orElse [] => .ok none
    | .orElse bs => disjoin d cap initial ⟨[], 0⟩ bs
    | .leaf child => child initial 0
    | .unsupported => .ok none
  else .error .cancelled

def retained : Result → Nat
  | .ok (some p) => p.bytes
  | _ => 0

end Kasumi.GroupStored.Source
"""


if __name__ == "__main__":
    write_or_check("GroupStoredSource", generate())
