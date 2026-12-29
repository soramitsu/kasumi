#!/usr/bin/env python3
"""Check the whole-collection count arithmetic and ranked page caller."""

from mutation import exactly
from publication import at, sequence
from rust_source import body, read, write_or_check

QUERY = "crates/kasumi-query/"


def check_calls():
    host = read(QUERY + "src/structured.rs")
    at(host, "pub(crate) use bounds::pairs as posting_pairs;")
    at(host, "if self.scalar_postings() { self.equal_pairs = posting_pairs(ids.len()); }")
    at(host, """
        let before = posting.len();
        row.change(posting, true);
        let after = posting.len();
        self.max_posting_len = self.max_posting_len.max(after);
        if scalar && after > before { self.equal_pairs += before as u128; }
    """)
    at(host, """
        let before = entry.get().len();
        postings.change(entry.get_mut(), false);
        let after = entry.get().len();
        if scalar && after < before { index.equal_pairs -= after as u128; }
    """)
    exactly(body(host, "fn whole_count_bounds(&self, rows: usize)"), """
        bounds::whole(rows, self.entries.len(), self.max_posting_len, self.equal_pairs,)
    """)
    sequence(body(read(QUERY + "src/group_counts.rs"), "fn whole_prefix("),
             "let bounds = field.whole_count_bounds(matched);",
             """let (probe, best) = match prefix(
                 field.entries.len(), self.limit, *bounds.start(), *bounds.end(), self.descending,
             )""")


def check_bindings():
    src = read(QUERY + "src/structured/bounds.rs")
    rust, makoto = body(src, "mod rust"), body(src, "mod makoto")
    pairs = "pub fn pairs(n: usize) -> u128"
    whole = """pub fn whole(
        rows: usize, values: usize, max: usize, equal_pairs: u128,
    ) -> RangeInclusive<usize>"""
    exactly(body(rust, pairs), "n as u128 * n.saturating_sub(1) as u128 / 2")
    exactly(body(rust, whole), """
        let min = rows.saturating_sub(values.saturating_sub(1).saturating_mul(max));
        if min != max && values != 0 {
            let size = rows / values;
            let extra = rows % values;
            if equal_pairs == values as u128 * pairs(size) + (extra * size) as u128 {
                return size..=size + usize::from(extra != 0);
            }
        }
        min.max(1)..=max
    """)
    exactly(body(makoto, pairs), """
        let mut high = 0;
        let low = inline::makoto_6kasumi_6bounds_pairs(n as u64, &mut high);
        (u128::from(high) << 64) | u128::from(low)
    """)
    exactly(body(makoto, whole), """
        let mut upper = 0;
        let lower = inline::makoto_6kasumi_6bounds_whole(
            rows as u64, values as u64, max as u64, (equal_pairs >> 64) as u64,
            equal_pairs as u64, &mut upper,
        );
        lower as usize..=upper as usize
    """)


def generate():
    check_calls()
    check_bindings()
    src = read(QUERY + "makoto/bounds/src/bounds.mkt")
    exactly(body(src, "fn choose(n: u64) -> u128"), """
        if n == 0 { return 0; }
        ((n as u128) *% ((n - 1) as u128)) >> 1
    """)
    exactly(body(src, "pub fn pairs(n: u64, high: &mut u64) -> u64"), """
        if n <= 1 { high = 0; return 0; }
        let count = choose(n);
        high = (count >> 64) as% u64;
        count as% u64
    """)
    exactly(body(src, "fn times(a: u64, b: u64) -> u64"), """
        let p = (a as u128) *% (b as u128);
        if p > 18446744073709551615 { return u64::MAX; }
        p as u64
    """)
    exactly(body(src, "fn floor_sub(a: u64, b: u64) -> u64"),
            "if a > b { a - b } else { 0 }")
    exactly(body(src, "fn ceiling(size: u64, extra: u64) -> u64"),
            "if extra == 0 || size == u64::MAX { size } else { size + 1 }")
    whole = """pub fn whole(rows: u64, values: u64, maximum: u64, hi: u64, lo: u64,
                            upper: &mut u64) -> u64"""
    exactly(body(src, whole), """
        let other = times(floor_sub(values, 1), maximum);
        let low = floor_sub(rows, other);
        if low != maximum && values != 0 {
            let size = rows / values;
            let extra = rows % values;
            let expected = (values as u128) *% choose(size) +% ((extra *% size) as u128);
            let observed = ((hi as u128) <<% 64) | (lo as u128);
            if observed == expected {
                upper = ceiling(size, extra);
                return size;
            }
        }
        upper = maximum;
        if low == 0 { 1 } else { low }
    """)

    return """-- Checked against the Rust and Makoto count bounds and their bindings.
import Std
namespace Kasumi.GroupBounds.Source

def rustPairs (n : Nat) := n * (n - 1) / 2

def minimumPairs (rows values : Nat) : Nat :=
  values * rustPairs (rows / values) + (rows % values) * (rows / values)

def rustWhole (rows values peak equalPairs : Nat) : Nat × Nat :=
  let low := rows - min (2^64 - 1) ((values - 1) * peak)
  if low ≠ peak ∧ values ≠ 0 ∧ equalPairs = minimumPairs rows values then
    (rows / values, rows / values + (if rows % values = 0 then 0 else 1))
  else (max low 1, peak)

def maxWord : Nat := 2^64 - 1

def choose (n : Nat) : Nat :=
  if n = 0 then 0 else ((n * (n - 1)) % 2^128) >>> 1

def words (n : Nat) : Nat × Nat := ((n >>> 64) % 2^64, n % 2^64)

def pairs (n : Nat) : Nat × Nat := if n ≤ 1 then (0, 0) else words (choose n)

def join (hi lo : Nat) : Nat := ((hi <<< 64) % 2^128) ||| lo

def times (a b : Nat) : Nat :=
  let p := (a * b) % 2^128
  if p > maxWord then maxWord else p

def floorSub (a b : Nat) := if a > b then a - b else 0

def ceiling (size extra : Nat) :=
  if extra = 0 ∨ size = maxWord then size else size + 1

def expected (rows values : Nat) : Nat :=
  let size := rows / values
  let extra := rows % values
  ((values * choose size) % 2^128 + (extra * size) % 2^64) % 2^128

def whole (rows values peak hi lo : Nat) : Nat × Nat :=
  let low := floorSub rows (times (floorSub values 1) peak)
  if low ≠ peak ∧ values ≠ 0 ∧ join hi lo = expected rows values then
    (rows / values, ceiling (rows / values) (rows % values))
  else (if low = 0 then 1 else low, peak)

end Kasumi.GroupBounds.Source
"""


if __name__ == "__main__":
    write_or_check("GroupBoundsSource", generate())
