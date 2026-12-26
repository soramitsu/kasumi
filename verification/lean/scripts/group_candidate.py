#!/usr/bin/env python3
"""Check FieldIndex candidate unions, subset intersections and candidate limits."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    # group_range checks rows and over. group_probe checks smaller.
    src = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(src, "pub fn estimate(total: u64, length: u64, universe: u64) -> u64"), """
        let sum = rows(total, length);
        if sum > universe { universe } else { sum }
    """)
    exactly(body(src, "pub fn replace(total: u64, length: u64) -> u8"),
            "if total < length { 1 } else { 0 }")
    inline = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_replace(v0: u64, v1: u64) -> bool"),
            "v0 < v1")
    exactly(body(inline, """pub fn makoto_6kasumi_7posting_estimate(
            v0: u64, v1: u64, v2: u64) -> u64"""), """
        #[inline(always)]
        #[allow(unused_mut, unused_variables, unused_assignments)]
        #[allow(clippy::needless_return, clippy::too_many_arguments)]
        fn helper16(v0: u64, v1: u64) -> u64 {
            v0.saturating_add(v1)
        }
        let mut v3: u64;
        let mut v4: u64;
        let mut v5: bool;
        let mut v6: u64;
        let arg0 = v0;
        let arg1 = v1;
        v3 = helper16(arg0, arg1);
        v4 = v3;
        v5 = v4 > v2;
        if v5 {
            v6 = v2;
        }
        else {
            v6 = v4;
        }
        return v6;
    """)


def check_binding():
    bridge = read(QUERY + "src/structured/posting.rs")
    at(bridge, """
        #[derive(Clone, Copy, Default)]
        pub(super) struct CandidatePolicy {
            #[cfg(feature = "makoto-counts")]
            rust_estimate: bool,
            #[cfg(feature = "makoto-counts")]
            rust_replace: bool,
            #[cfg(feature = "makoto-counts")]
            rust_shorter: bool,
            #[cfg(feature = "makoto-counts")]
            rust_limit: bool,
        }

        impl CandidatePolicy {
            #[inline]
            pub(super) fn current() -> Self {
                #[cfg(all(test, feature = "makoto-counts"))]
                {
                    use crate::paired_bench::{
                        CountCandidateEstimate, CountCandidateLimit, CountCandidateReplace,
                        CountCandidateShorter, Counts, reference,
                    };
                    let component = reference();
                    Self {
                        rust_estimate: matches!(component, Some(Counts | CountCandidateEstimate)),
                        rust_replace: matches!(component, Some(Counts | CountCandidateReplace)),
                        rust_shorter: matches!(component, Some(Counts | CountCandidateShorter)),
                        rust_limit: matches!(component, Some(Counts | CountCandidateLimit)),
                    }
                }
                #[cfg(not(all(test, feature = "makoto-counts")))]
                Self::default()
            }

            #[inline]
            pub(super) fn estimate(self, total: usize, length: usize, universe: usize) -> usize {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_estimate {
                    return inline::makoto_6kasumi_7posting_estimate(
                        total as u64,
                        length as u64,
                        universe as u64,
                    ) as usize;
                }
                total.saturating_add(length).min(universe)
            }

            #[inline]
            pub(super) fn replace(self, total: usize, length: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_replace {
                    return inline::predicate_makoto_6kasumi_7posting_replace(total as u64, length as u64);
                }
                total < length
            }

            #[inline]
            pub(super) fn shorter(self, length: usize, universe: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_shorter {
                    return inline::predicate_makoto_6kasumi_7posting_smaller(
                        length as u64,
                        universe as u64,
                    );
                }
                length <= universe
            }

            #[inline]
            pub(super) fn limit(self, size: usize, cap: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_limit {
                    return inline::predicate_makoto_6kasumi_7posting_over(size as u64, cap as u64);
                }
                size > cap
            }
        }
    """)


def check_walks():
    grouped = read(QUERY + "src/group_counts.rs")
    exactly(body(grouped, """fn visit_intersection(
        left: &IdSet, right: &IdSet, cancellation: &QueryCancellation,
        mut visit: impl FnMut(&std::sync::Arc<str>) -> Result<()>,
    ) -> Result<()>"""), """
        let (mut left, mut right) = (left.iter(), right.iter());
        let (mut a, mut b) = (left.next(), right.next());
        while let (Some(x), Some(y)) = (a, b) {
            cancellation.check()?;
            match x.cmp(y) {
                std::cmp::Ordering::Less => a = left.next(),
                std::cmp::Ordering::Greater => b = right.next(),
                std::cmp::Ordering::Equal => {
                    visit(x)?;
                    a = left.next();
                    b = right.next();
                }
            }
        }
        Ok(())
    """)
    host = read(QUERY + "src/structured.rs")
    exactly(body(host, """fn candidates<W: crate::QueryWorkspace>(
        &self, test: &Test<'_>, universe: &IdSet, whole: bool, resident_universe: bool, cap: usize,
        cancellation: &QueryCancellation, memory: &mut crate::QueryMemory<W>,
    ) -> Result<IdSet>"""), """
        let kind = Some(self.kind);
        let policy = posting::CandidatePolicy::current();
        let charge = |size| {
            #[cfg(all(test, feature = "makoto-counts"))]
            posting::observe_candidate(8);
            if policy.limit(size, cap) {
                return Err(exhausted("query candidate budget exceeded"));
            }
            Ok(())
        };
        let mut candidates = IdSet::new();
        let mut add = |posting: &Posting| -> Result<()> {
            let ids = match posting {
                Posting::Many(ids) => ids,
                Posting::One(id) => {
                    if whole || universe.contains(id) {
                        candidates.insert(Arc::clone(id));
                    }
                    return charge(candidates.len());
                }
            };
            if whole {
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_candidate(1);
                charge(policy.estimate(candidates.len(), ids.len(), universe.len()))?;
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_candidate(2);
                if policy.replace(candidates.len(), ids.len()) {
                    let previous = std::mem::replace(&mut candidates, ids.clone());
                    for id in previous {
                        cancellation.check()?;
                        candidates.insert(id);
                    }
                } else {
                    for id in ids {
                        cancellation.check()?;
                        candidates.insert(id.clone());
                    }
                }
                return charge(candidates.len());
            }
            #[cfg(all(test, feature = "makoto-counts"))]
            posting::observe_candidate(4);
            let (shorter, longer) = if policy.shorter(ids.len(), universe.len()) {
                (ids, universe)
            } else {
                (universe, ids)
            };
            let mut insert = |id: &Arc<str>| {
                candidates.insert(Arc::clone(id));
                charge(candidates.len())
            };
            if crate::group_counts::intersect(shorter.len(), longer.len()).0
                == crate::group_counts::Intersect::Merge
            {
                let merged = memory.scope(|memory| -> Result<_> {
                    if let Err(error) = memory.reserve(crate::workspace::imbl_iterator_bytes()?) {
                        if error.code == ErrorCode::ResourceExhausted {
                            cancellation.check()?;
                            return Ok((false, 0));
                        }
                        return Err(error);
                    }
                    crate::group_counts::visit_intersection(
                        shorter,
                        longer,
                        cancellation,
                        &mut insert,
                    )?;
                    Ok((true, 0))
                })?;
                if merged {
                    return Ok(());
                }
            }
            for id in shorter {
                cancellation.check()?;
                if longer.contains(id) {
                    insert(id)?;
                }
            }
            Ok(())
        };
        match test {
            Test::Exists(true) => add(&Posting::Many(self.present.clone()))?,
            Test::Exists(false) if resident_universe => {
                if let Some(missing) = self.entries.get(&Scalar::Missing) {
                    add(missing)?;
                }
            }
            Test::Exists(false) => {
                for id in universe {
                    cancellation.check()?;
                    if !self.present.contains(id) {
                        candidates.insert(id.clone());
                        charge(candidates.len())?;
                    }
                }
            }
            Test::Eq(value) | Test::Contains(value) => {
                if let Some(ids) = self.entries.get(&scalar(Some(value), kind)?) {
                    add(ids)?;
                }
            }
            Test::In(values) => {
                let mut keys = BTreeSet::new();
                for value in *values {
                    cancellation.check()?;
                    keys.insert(scalar(Some(value), kind)?);
                }
                for key in &keys {
                    cancellation.check()?;
                    if let Some(ids) = self.entries.get(key) {
                        add(ids)?;
                    }
                }
            }
            Test::Range { lower, upper } => {
                ScalarRange::new(self, *lower, *upper)?.visit(
                    whole.then_some(cap),
                    cancellation,
                    add,
                )?;
            }
        }
        Ok(candidates)
    """)


def generate():
    check_decisions()
    check_binding()
    check_walks()
    return """\
-- Checked against FieldIndex::candidates, visit_intersection, the Makoto
-- word operations and the generated native bindings.
import Kasumi.GroupRange

namespace Kasumi.GroupCandidate.Source
open GroupCutoff.Source (maxWord)

def estimate (n k u : Nat) : Nat :=
  let sum := GroupRange.Source.rows n k
  if sum > u then u else sum

def replace (n k : Nat) : UInt8 := if n < k then 1 else 0

def inlineEstimate (n k u : UInt64) : Nat :=
  let sum := GroupHistogram.Source.inlineMerge n k
  if sum > u.toNat then u.toNat else sum

def inlineReplace (n k : UInt64) : Bool := n < k

structure Policy where
  bound : Nat → Nat → Nat → Nat
  swap : Nat → Nat → Bool
  left : Nat → Nat → Bool
  reject : Nat → Nat → Bool

def makoto : Policy where
  bound := estimate
  swap n k := replace n k == 1
  left := GroupProbe.Source.makoto.decline
  reject := GroupRange.Source.makoto.reject

def rust : Policy where
  bound n k u := min (min maxWord (n + k)) u
  swap n k := n < k
  left k u := k ≤ u
  reject n cap := n > cap

-- Each test selector can request just one of the four reference decisions.
def choose (useBound useSwap useLeft useReject : Bool) : Policy where
  bound := if useBound then rust.bound else makoto.bound
  swap := if useSwap then rust.swap else makoto.swap
  left := if useLeft then rust.left else makoto.left
  reject := if useReject then rust.reject else makoto.reject

-- A document is represented by its rank in the ID order. Lists represent
-- finite sets extensionally, with an increasing order for cursor inputs.
abbrev Ids := List Nat

inductive Failure where
  | cancelled
  | budget
  | workspace (code : Nat)

abbrev Result := Except Failure Ids

def add (x : Nat) (ids : Ids) : Ids := if x ∈ ids then ids else x :: ids

def finish (d : Policy) (cap : Nat) (ids : Ids) : Result :=
  if d.reject ids.length cap then .error .budget else .ok ids

def one (d : Policy) (cap : Nat) (whole : Bool) (domain ids : Ids) (id : Nat) : Result :=
  finish d cap (if whole || id ∈ domain then add id ids else ids)

-- Each event takes one cancellation poll. A miss inserts nothing. Only
-- subset and absence walks charge after every hit.
abbrev Events := List (Option Nat)

def walk (d : Policy) (cap : Option Nat) (poll : Nat → Bool) (i : Nat) (ids : Ids) :
    Events → Result
  | [] => .ok ids
  | e :: es =>
    if poll i then
      match e with
      | none => walk d cap poll (i + 1) ids es
      | some x =>
        let next := add x ids
        if cap.any (d.reject next.length) then .error .budget
        else walk d cap poll (i + 1) next es
    else .error .cancelled

def sources (d : Policy) (ids posting : Ids) : Ids × Ids :=
  if d.swap ids.length posting.length then (posting, ids) else (ids, posting)

def union (d : Policy) (cap u : Nat) (poll : Nat → Bool) (ids posting : Ids) : Result :=
  if d.reject (d.bound ids.length posting.length u) cap then .error .budget
  else
    let (base, rest) := sources d ids posting
    match walk d none poll 0 base (rest.map some) with
    | .error e => .error e
    | .ok out => finish d cap out

def sides (d : Policy) (posting domain : Ids) : Ids × Ids :=
  if d.left posting.length domain.length then (posting, domain) else (domain, posting)

def probes (left right : Ids) : Events :=
  left.map (fun x => if x ∈ right then some x else none)

-- One event per comparison of live cursor heads. Equality emits the
-- left owner and advances both cursors.
def merge : Ids → Ids → Events
  | [], _ | _, [] => []
  | x :: xs, y :: ys =>
    if x < y then none :: merge xs (y :: ys)
    else if y < x then none :: merge (x :: xs) ys
    else some x :: merge xs ys
termination_by xs ys => xs.length + ys.length

inductive Space where
  | admitted
  | exhausted
  | failed (code : Nat)

def intersect (d : Policy) (cap : Nat) (poll : Nat → Bool) (wantMerge : Bool) (space : Space)
    (ids left right : Ids) : Result :=
  if wantMerge then
    match space with
    | .admitted => walk d (some cap) poll 0 ids (merge left right)
    | .failed e => .error (.workspace e)
    | .exhausted =>
      if poll 0 then walk d (some cap) poll 1 ids (probes left right)
      else .error .cancelled
  else walk d (some cap) poll 0 ids (probes left right)

def subset (d : Policy) (cap : Nat) (poll : Nat → Bool)
    (cost : Nat → Nat → Bool) (space : Space) (ids posting domain : Ids) : Result :=
  let (left, right) := sides d posting domain
  intersect d cap poll (cost left.length right.length) space ids left right

-- Nonresident universes may contain IDs absent from the entire index.
def absent (d : Policy) (cap : Nat) (poll : Nat → Bool) (domain present : Ids) : Result :=
  walk d (some cap) poll 0 []
    (domain.map (fun x => if x ∈ present then none else some x))

-- Inputs to successive invocations of the add callback. The surrounding
-- traversal supplies posting order, poll results, and workspace decisions.
inductive Posting where
  | single (id : Nat)
  | many (owners : Ids) (poll : Nat → Bool) (space : Space)

def applyPosting (d : Policy) (cap : Nat) (domain : Ids) (whole : Bool)
    (cost : Nat → Nat → Bool) (ids : Ids) : Posting → Result
  | .single x => one d cap whole domain ids x
  | .many owners poll space =>
    if whole then union d cap domain.length poll ids owners
    else subset d cap poll cost space ids owners domain

def collect (d : Policy) (cap : Nat) (domain : Ids) (whole : Bool)
    (cost : Nat → Nat → Bool) (ps : List Posting) : Result :=
  ps.foldlM (applyPosting d cap domain whole cost) []

end Kasumi.GroupCandidate.Source
"""


if __name__ == "__main__":
    write_or_check("GroupCandidateSource", generate())
