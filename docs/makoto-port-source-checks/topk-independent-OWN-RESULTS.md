# Milestone 56 (top-K): results of the independent check

STAGE 1. Written before I read `topk.md` or entry 56 of `docs/makoto-port.md`.
Frozen copy of the tree taken 06:17-06:27 on 2026-12-24. The 44 files of
`topk-landed.patch` (SHA-256 `db25c5a2...`) were equal to the live tree then.

## Regeneration and proofs (measured)

- `regenerate.py --topk` with compiler v3, proof cache off: exit 0, 11m24s. 767
  obligations, 767 searches and replays, 0 cache hits, 0 open, all `axioms: none`.
  20 examples agree in the interpreter and native code. 34 mutation controls are
  rejected. `topk/topk.c` is equal byte for byte. The package stage is S0.
- `verification/lean/check.py`, complete, on the copy: exit 0, 7m25s. 122 source
  checks, 1,247 classifier mutations, 320 build jobs, axioms of 15,667 theorem
  declarations, kernel replay.

## What the proofs say (read)

- `offer` proves the meaning of its codes, that heap order is kept, ranges of slots
  and notes, and `decided`. It does not say which groups the page holds.
- `drain` proves progress, its budget, and that words behind the old end stay. It
  does not say that the result is sorted or a permutation. Its step bound is
  `budget + 2 * len`. The real overrun is one sift.
- The Lean theorems `counted_eq`, `lowest_eq`, `port_refer`, `rank_eq` and
  `ranked_eq` say the rest. They are about transcriptions over `Nat` in
  `TopKSource.lean` of both sides, of std's `BinaryHeap` and of the host.
  Only `group_topk.py` ties these to the code. Their hypotheses can hold.

## Behaviour (measured)

- 3,343,486 comparisons of the production build of both sides, 0 differences:
  2,530,108 pages, 420,000 orders, 393,378 queries. 2,654,554 had a cancellation and
  546,932 a refused reservation. 30 more cases at limits near 65,536 and 2^20 places.
- C alone against my own reference: 602,254,041 calls of 6,750,000 selections and as
  many sorts compared, 0 differences. 750,000 of the selections ran under ASan and
  UBSan with buffers of the exact size, and 13,500,000 arbitrary states had no
  effect where the contract says so.
- Crate tests: feature on 231 + 4, off 218 + 4, all features 463 + 4 passed, each
  parallel and with one thread. Six runs, all exit 0.

## Cancellation (read and measured)

The outcomes are preserved: whether a query ends with "query work cancelled" for a
flag that appears between any two effects, and the order of checks against
reservations, insertions and errors. The number of flag reads is not. `observe`
reads the flag once for `n` checks of the Rust code. Only a `cfg(test)` branch
makes the `n` checks one by one, so the tests "at every check" run a path that no
library build has.

| | Rust | port |
| --- | --- | --- |
| scan of the dictionary | before each entry | first 32 entries, then up to 128 entries or 32 offers |
| words of the counted groups | before each position | none for all groups: 6 us at 10,000, 0.6 ms at 2^20 |
| sort | before each comparison | at most 1,047 steps: 3.5 us at 10,000 groups, 7.1 us at 2^20 |
| batch in which all 32 offers enter | | 1.5 us at a page of 65,536 |

## Measurement, shipping profile first (measured)

Paired thread CPU time, Rust / Makoto, 7 processes of 4 + 30 pairs. Machine load
76-140 for my harness and 75-94 for the implementer's, all from other work or from my
own parallel jobs. Pairs that ran on E cores are left out where that can be seen.

| own harness, shipping (thin LTO, one unit) | cases | below 1 | range | mean | Rust/Rust |
| --- | --- | --- | --- | --- | --- |
| pages, up to 200 groups | 80 | 5 | 0.993-1.233 | 1.087 | 0.981 |
| pages, 201 to 1,000 | 48 | 2 | 0.948-1.298 | 1.114 | 0.997 |
| pages, above 1,000 | 128 | 2 | 0.942-1.365 | 1.127 | 0.992 |
| orders, one aggregate, up to 200 | 98 | 28 | 0.957-1.534 | 1.147 | 0.996 |
| orders, one aggregate, 201 to 1,000 | 28 | 0 | 1.163-2.053 | 1.500 | 1.004 |
| orders, one aggregate, above 1,000 | 70 | 0 | 1.162-2.717 | 1.682 | 1.004 |
| orders, two aggregates | 28 | 4 | 0.965-2.273 | 1.137 / 1.513 / 1.723 | 0.996-1.003 |
| complete queries | 39 | 4 | 0.985-1.183 | 1.024 / 1.084 / 1.079 | 1.001-1.006 |
| all | 519 | 45 | 0.942-2.717 | 1.211 | 0.995 |

The implementer's harness, my rerun from the frozen copy, shipping: 268 cases, 3
below 1, mean 1.728 (their file: 2 below 1, 1.722). By group mine / theirs:
pages of the largest 1.195 / 1.193, of the smallest 1.128 / 1.127, orders 2.803 /
2.782, `rank_groups` 1.256 / 1.259, queries 1.109 / 1.109. Lowest 0.951 / 0.921,
`topk_page_low_falling_1000_10`. Established: mean 1.724 (their file 1.712), 1 below
1 (their file 3), lowest 0.988 (0.996). The rerun reproduces their files.

`topk_order_*` times the sort alone. The same sort inside the whole `rank_groups`
gives 1.09 to 1.87, so the mean of 1.72 over all cases mostly states the size of the
sort group (120 of 268 cases).

Causes of the cases below 1.00 in the shipping profile:

- 32 orders of two groups: 1 to 10 ns more on 182 to 208 ns, instructions within
  1.2% either way. The call and the packing cost more than one comparison saves.
- 2 pages where every entry is a new best and the limit is 1: 27% to 31% more
  instructions, because each entry is packed, offered, noted and assigned.
- 7 pages of a dictionary that is barely larger than the page, 0.993 to 0.998, and
  4 queries within the noise of the control.

## Fairness (measured)

Rust in a private copy, time relative to the port (above 1: the port is faster):

| shipping | packed integers, one check per comparison | also fewer checks | std select and sort |
| --- | --- | --- | --- |
| pages, by size | 1.005 / 0.965 / 0.978 | 1.009 / 0.961 / 0.987 | 1.004 / 0.960 / 0.988 |
| orders, by size | 0.983 / 1.027 / 1.025 | 0.984 / 0.900 / 0.881 | 0.880 / 0.787 / 0.731 |
| all 519 cases | 0.994 | 0.966 | 0.908 |

Packing count and place into one integer in Rust, with the reference's check before
each comparison kept, takes the whole gain. So the gain comes from the packed words, not
from the generated code. Fewer flag reads help larger orders by a further 10% to 12%. The standard library's sort is
12% to 27% faster than the port on orders.

The tests' hooks (`cfg(test)`) cost the reference 1.6% and the port 0.7%, so a harness
inside the crate's test build reads about 1% high (1.219 against 1.211).

## Planted defects (measured)

83 defects in the binding and the C. The crate's tests catch 61 and pass 22.

- 13 of the 22 change no result that the host can reach: 3 orders of equal words
  (words are unique), 5 for states that a limit of 1, a full page or a scan that ends
  at ones decides again in the kernel, 3 in the C for states that the host
  never passes, 2 guards that repeat another one. I read this from the code; my drivers find
  no difference either.
- 9 are holes in the crate's tests. No test reaches the limits of the packed word:
  counts from 2^27 to 2^28, places from 2^19 to 2^20, 2^20 + 1 postings, a posting of
  2^28, a page of 65,537 groups, more postings than matches. No test measures the
  delay of a cancellation: a walk or a sort budget of 2^20 between two flag reads
  passes. No test cancels a library build either: a defect that drops the flag read
  of `observe` outside `cfg(test)` only passes all tests, as unit tests cannot see it.
- Of these 9 my driver finds the page of 65,537 groups, the extra postings and the
  missing flag read. Direct calls of the C find the two halved limits. It accepts
  2^28 - 1 and 2^20 - 1 and refuses the next value, so a posting of 2^28 or 2^20 + 1
  postings would end in a wrong corruption error. My runs do not reach those two. No
  run measures the two longer delays. The two "no end" lines in the driver's log are
  time limits, not findings.

## Source check (measured)

130 hostile edits: `group_topk.py --check` with its own mutation tests rejects 95 and
accepts 35. Each accepted edit also went through every other source check.

| accepted | edits |
| --- | --- |
| harmless as written, 12 | two comments, three lint settings, a file `src/build.rs`, `include!` of a Rust file, a changed proof, an instance in a file the theorems do not import, two attributes on fixtures, an unused fixture |
| caught elsewhere, 14 | `cc` in the lock file, `QueryMemory::release`, `max_posting_len`, `vec_bytes`, an accumulator, `PostingCounts.whole`, a crate that stands in for `kasumi_types`: other source checks. `max_query_groups`: 36 crate tests. `std` or `kasumi_types` replaced by a crate without their items, `GroupAdmission` as I edited it: no build. Two C files in `vendor/`: `scripts/check_dependency_patches.py`. `sitecustomize.py`: the inventory in `check.py`. All of them run |
| real gaps, 9 | below |

The gaps:

1. `makoto/regenerate.py`, 6 edits: the tools copied from another place in an `else`
   branch, the C edited after its emission (after the loop and inside it), a parser
   default, the emission from a changed copy, a second option that stands for `topk`.
   The committed `topk.c` stays pinned by its SHA-256, so this matters when somebody
   changes the C and its digest together with the script.
2. `src/paired_bench.rs`, 2 edits: the selector that sends a test to the Rust side can
   be made to answer "Makoto" always. Every differential test of the crate then
   compares the port with itself. All 231 tests pass, and no source check refuses it.
3. The byte limit on returned keys (`GroupAdmission`) off by one: no source check and
   no crate test notices. This is code beside the milestone.

The digest of `crates/kasumi-query/build.rs` in `makoto_package.py` changed because of
`#[allow(clippy::single_element_loop)]` alone: without the attribute the digest is the
old `a328149b14a1692b`. Clippy 1.97.1 does report the loop with `makoto-topk` as the only
C package, so the attribute is needed.

## Measurement, established profile (measured)

`lto=off`, 16 units. Own harness: 519 cases, 7 processes. Mean 1.196, range 0.939-2.740, 55
below 1. Pages 1.083 / 1.076 / 1.092, orders 1.148 / 1.498 / 1.672, queries 1.038 /
1.097 / 1.075. My packed Rust is 1.036 here instead of 0.994.

The implementer's three trials rerun in the shipping profile (mine / their file):
`plain` 1.663 / 1.661, `packed` 0.959 / 0.960, `std` 0.662 / 0.665. Against packed Rust
all 120 sorts are below 1 (0.901), pages are 1.011 and 1.010, queries 1.016.

## Compared with the implementer's documents (read after all of the above)

`benchmarks/makoto-port/topk.md`, entry 56 of `docs/makoto-port.md`, the package README, the
section "Counted pages" of the Lean README and the compiler notes. The figures of
the benchmark agree with my rerun, and the documents say themselves that packed
Rust takes the gain away. These statements do not hold as written:

1. Entry 56 says a cancelled query ends "at most 128 entries or 1,024 comparisons
   and one sift later", and the package README that a walk owes at most 128 checks
   and a sort 1,024. `topk::rank` also packs the words of all n groups before it reads
   the flag once for n + 1 checks. n is bounded only by 2^32. Measured: 6 us for
   10,000 groups, 0.63 ms for 2^20.
2. `topk.md` says that cancellation is the same as before. The outcomes are. The
   number of flag reads and the delay are not.
3. "The query cancelled at each of its checks" holds for the test build only, whose
   `observe` makes each check of the Rust code one by one. The library makes only the
   last one. No test of the crate cancels a library build. My driver does, in 2,654,554
   comparisons without a difference.
4. Entry 56 counts 58 further edits of which the source check accepts two. Of my 130
   it accepts 35, 9 of them gaps that no other check in the tree closes.
5. The smallest sort in `topk.md` has 10 groups. Orders of two groups lose 1% to 4%
   (up to 6% without LTO), and pages of limit 1 where every entry is a new best lose
   5% to 6%. The document does not have these cases.
