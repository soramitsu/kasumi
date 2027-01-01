#!/usr/bin/env python3
"""Check the winner counter, probe budget and ranked prefix consumer."""

from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check

QUERY = "crates/kasumi-query/"


def check_probe(host):
    exactly(body(host, "fn rust_prefix("), """
        if low == high { return Prefix::Uniform; }
        let probe = (values / 32).min(64);
        if probe < limit {
            Prefix::Scan
        } else {
            Prefix::Inspect { probe, best: if descending { high } else { low }, }
        }
    """)
    exactly(body(read(QUERY + "makoto/cost/src/cost.mkt"), "pub fn prefix("), """
        probe = 0;
        best = 0;
        if low == high { return 1; }
        let sample = values / 32;
        let cap = if sample < 64 { sample } else { 64 };
        if cap < limit { return 0; }
        probe = cap;
        best = if descending == 1 { high } else { low };
        2
    """)
    bridge = read(QUERY + "src/group_counts/makoto.rs")
    exactly(body(bridge, "pub(super) fn prefix("), """
        let (mut probe, mut best) = (0, 0);
        let code = inline::makoto_6kasumi_4cost_prefix(
            values as u64, limit as u64, low as u64, high as u64,
            descending.into(), &mut probe, &mut best,
        );
        decode_prefix(code, probe, best)
    """)
    at(body(bridge, "fn decode_prefix("), """
        2 => Prefix::Inspect { probe: probe as usize, best: best as usize, },
    """)
    exactly(body(host, "fn whole_prefix("), """
        let bounds = field.whole_count_bounds(matched);
        #[cfg(all(test, feature = "makoto-counts"))]
        bounds_queries::observe(*bounds.start(), *bounds.end());
        let (probe, best) = match prefix(
            field.entries.len(), self.limit, *bounds.start(), *bounds.end(), self.descending,
        ) {
            Prefix::Uniform => return Ok(Some(self.limit)),
            Prefix::Scan => return Ok(None),
            Prefix::Inspect { probe, best } => (probe, best),
        };
        #[cfg(feature = "makoto-counts")]
        {
            #[cfg(test)]
            if crate::paired_bench::Counts.use_rust() {
                return self.rust_winners(field, probe, best, cancellation);
            }
            let Some(active) = winner::Counter::new(0, self.limit as u64) else {
                return Ok(None);
            };
            self.whole_winners(field, probe, cancellation, active, |state, length| {
                state.step(length as u64, best as u64).1
            })
        }
        #[cfg(not(feature = "makoto-counts"))]
        self.rust_winners(field, probe, best, cancellation)
    """)


def check_order(host):
    exactly(body(host, "fn tie_order<T>("), """
        std::iter::from_fn(move || {
            if self.reverse_ties { entries.next_back() } else { entries.next() }
        })
    """)
    at(body(host, "fn collect_groups<"), """
        if let Some(prefix) = rank.whole_prefix(self.field, candidates.len(), cancellation)? {
            let entries = self.field.entries.iter().enumerate();
            fill.top_counts(
                rank.tie_order(entries).take(prefix), rank.limit, rank.descending, iterator_bytes,
            )?;
            return Ok(groups);
        }
    """)
    exactly(body(host, """fn rust_winners(
        self, field: &FieldIndex, probe: usize, best: usize, cancellation: &QueryCancellation,
    ) -> Result<Option<usize>>"""), """
        self.whole_winners(field, probe, cancellation, 0, |winners, length| {
            let (next, stop) = winner::rust_step(winners, length, best, self.limit);
            (!stop).then_some(next)
        })
    """)
    exactly(body(host, """fn whole_winners<S>(
        self, field: &FieldIndex, probe: usize, cancellation: &QueryCancellation,
        mut state: S, step: impl Fn(S, usize) -> Option<S>,
    ) -> Result<Option<usize>>"""), """
        for (offset, (_, posting)) in self.tie_order(field.entries.iter()).take(probe).enumerate() {
            cancellation.check()?;
            let Some(next) = step(state, posting.len()) else {
                return Ok(Some(offset + 1));
            };
            state = next;
        }
        Ok(None)
    """)


def check_counter(bridge):
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/winner/inline.rs");')
    at(bridge, """
        #[cfg(feature = "makoto-counts")]
        pub(super) use inline::active_makoto_6kasumi_6winner_step::Counter;
    """)
    generated = read(QUERY + "makoto/winner/inline.rs")
    at(generated, "const _: () = assert!(usize::BITS == 64);")
    exactly(body(generated, "pub mod active_makoto_6kasumi_6winner_step"), """
        #[derive(Clone, Copy)]
        pub struct Counter { count: u64, limit: u64 }
        impl Counter {
            #[inline(always)]
            pub fn new(count: u64, limit: u64) -> Option<Self> {
                (count < limit).then_some(Self { count, limit })
            }
            #[inline(always)]
            pub fn bounds(self) -> (u64, u64) {
                (self.count, self.limit)
            }
            #[inline(always)]
            pub fn step(self, a: u64, b: u64) -> (u64, Option<Self>) {
                let mut next = self;
                if a == b {
                    next.count += 1;
                    if next.count == next.limit {
                        return (next.count, None);
                    }
                }
                (next.count, Some(next))
            }
        }
    """)


def generate():
    host = read(QUERY + "src/group_counts.rs")
    check_probe(host)
    check_order(host)
    bridge = read(QUERY + "src/group_counts/winner.rs")
    check_counter(bridge)
    exactly(body(bridge, """fn rust_step(
        winners: usize, length: usize, best: usize, limit: usize
    ) -> (usize, bool)"""), """
        if length == best {
            let next = winners + 1;
            (next, next == limit)
        } else {
            (winners, false)
        }
    """)
    src = read(QUERY + "makoto/winner/src/winner.mkt")
    exactly(body(src, """pub fn step(winners: u64, length: u64, best: u64, limit: u64,
                                   next: &mut u64) -> u8"""), """
        if length != best || winners >= limit {
            next = winners;
            return 0;
        }
        next = winners + 1;
        if next == limit { 1 } else { 0 }
    """)

    return """-- Checked against CountRank::whole_prefix and the Makoto and Rust winner steps.
import Std
namespace Kasumi.GroupWinner.Source

abbrev Step := Nat → Nat → Nat → Nat → Nat × Nat

def step (winners length best limit : Nat) : Nat × Nat :=
  if length ≠ best ∨ winners ≥ limit then (winners, 0)
  else (winners + 1, if winners + 1 = limit then 1 else 0)

def rustStep (winners length best limit : Nat) : Nat × Nat :=
  if length = best then (winners + 1, if winners + 1 = limit then 1 else 0)
  else (winners, 0)

-- Input lengths are already in the requested tie order. A successful
-- return counts entries from the beginning of the current suffix.
def walk (update : Step) (best limit winners : Nat) : List Nat → Option Nat
  | [] => none
  | x :: xs =>
      let (next, stop) := update winners x best limit
      if stop = 1 then some 1
      else (walk update best limit next xs).map Nat.succ

def cap (values : Nat) := min (values / 32) 64

def probe (best limit : Nat) (xs : List Nat) : Option Nat :=
  walk step best limit 0 (xs.take (cap xs.length))

-- The generated counter retains the original limit until it fills.
abbrev Counter := Nat × Nat

def newCounter (count limit : Nat) : Option Counter :=
  if count < limit then some (count, limit) else none

def activeStep (s : Counter) (a b : Nat) : Nat × Option Counter :=
  if a = b then
    let n := s.1 + 1
    if n = s.2 then (n, none) else (n, some (n, s.2))
  else (s.1, some s)

-- A missing successor terminates the scan at the current posting.
def wholeWinners {S : Type} (advance : S → Nat → Option S) (state : S) :
    List Nat → Option Nat
  | [] => none
  | x :: xs =>
    match advance state x with
    | none => some 1
    | some next => (wholeWinners advance next xs).map Nat.succ

def rustAdvance (best limit w x : Nat) : Option Nat :=
  let (next, stop) := rustStep w x best limit
  if stop = 1 then none else some next

def activeProbe (best limit : Nat) (xs : List Nat) : Option Nat :=
  (newCounter 0 limit).bind fun s =>
    wholeWinners (fun c x => (activeStep c x best).2) s (xs.take (cap xs.length))

end Kasumi.GroupWinner.Source
"""


if __name__ == "__main__":
    write_or_check("GroupWinnerSource", generate())
