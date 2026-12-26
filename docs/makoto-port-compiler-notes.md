# Makoto port: compiler findings and proposals

This file keeps the compiler evidence gathered on 2026-12-23 for the
[Makoto port](makoto-port.md). The figures come from the compiler agent
and the independent reviewer. They were measured on a shared machine at
load averages of 210–340 and are diagnostic unless a section says
otherwise. Ratios divide Rust time by Makoto time, so above 1 favors
Makoto. Each is the median of seven processes.

## State of the compiler changes

- The Makoto branch `std-uint-and-bigint` carries three release
  optimizations for byte loops from this project: a common-prefix skip,
  a per-loop release decision in 0.2 packages and a cursor-bounds entry
  test. They were committed in `bcaa7ddc` with three defects.
- Four patches that fix the defects and add tests are applied to the
  Makoto working tree, uncommitted. See the
  [handoff](makoto-port-handoff.md#compiler-changes-in-the-live-makoto-tree).
- A further patch that ran one loop iteration before the skip was
  unsound and is shelved in both versions.

## Compiler v6

2026-12-24. Kasumi's generated files now come from
[frozen compiler v6](makoto-port-compiler-patches/frozen-compiler-v6.txt).
It replaces v3 as the compiler of record. We regenerated all 36
packages with both. The C, the headers, the obligations, the examples and
the negative controls are identical. Two inline Rust files changed:

- `request/inline.rs`, one line. The prefix helper is `#[inline]` and no
  longer `#[inline(never)]` (patch `0008`).
- `words/inline.rs`. A further entry takes the last words as a closure
  (patch `0006`). The classifier binding now uses it, so it reads the
  last words of an ID of 9–16 bytes only when the first words tie. The
  Lean proof covers the new form.

Rust time over Makoto time, before (v3) and after (v6). Lowest and highest
case of each group, medians of seven processes on performance cores at load
averages of 158–227. Makoto time is after over before.

| Cases | Shipping, v3 | Shipping, v6 | Makoto time | Established, v3 | Established, v6 | Makoto time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Request keys, no limit | 1.52 | 1.00 | 1.53× | 1.00 | 0.66 | 1.52× |
| Request keys, other five | 0.54–0.77 | 1.00 | 0.56–0.78× | 1.00–2.20 | 1.30–3.83 | 0.54–0.77× |
| Request plan, empty or whole | 0.97 | 0.88 | 1.00–1.01× | 0.74–0.94 | 0.74–0.94 | 1.00× |
| Request plan, other | 0.98–1.15 | 1.03–1.19 | 0.88–0.98× | 0.80–1.08 | 0.76–1.12 | 0.96–1.03× |
| Queries of the request benchmark | 1.00–1.06 | 1.00–1.06 | 0.93–1.01× | 1.00–1.08 | 1.00–1.07 | 0.99–1.04× |
| Word lookup, 9–16 bytes | 0.89–0.96 | 1.00 | 0.88–0.95× | 0.89–0.97 | 1.00–1.01 | 0.89–0.97× |
| Word classify, 9–16 bytes | 1.01–1.07 | 0.93–0.95 | 1.01–1.11× | 1.04–1.12 | 0.97–1.02 | 1.11–1.18× |
| Word query, 9–16 bytes | 0.98–1.01 | 0.95–0.96 | 1.01–1.08× | 1.03–1.11 | 0.99–1.01 | 1.09–1.14× |
| Word query, other | 0.98–1.14 | 0.98–1.16 | 1.00× | 0.99–1.14 | 0.99–1.12 | 0.98–1.06× |

The request keys lost to Rust in the shipping profile and are now equal.
Some cases got slower.

- **Word queries over 9–16 bytes.** The standing benchmark repeats one
  selection, and there the late load is slower. We do not know why. With
  many different selections the late load wins. The reviewer's
  [three-way benchmark](makoto-port-compiler-patches/review-0006) in the
  shipping profile:

  | Selections, IDs of 9–16 bytes | Rust / binding before | Rust / late load | Before / late load |
  | --- | ---: | ---: | ---: |
  | The standing benchmark's single one | 1.03–1.07 | 0.93–0.97 | 0.90–0.95 |
  | One, repeated | 0.97–0.98 | 0.99 | 1.01–1.02 |
  | Many different | 0.91–0.94 | 1.00–1.01 | 1.07–1.11 |

  Each selection has 158 documents, consecutive ones in the first row and
  random ones in the others. The last row runs 250 selections once each.
  Which is nearer to production is not known.
- **`request_keys_unlimited`.** 0.42 to 0.65 ns, equal to Rust in the
  shipping profile and 0.66× in the established one, where Rust takes
  0.42 ns.
- **`request_plan_empty` and `request_plan_whole`, shipping.** The ratio
  falls and Makoto's time is unchanged at 2.46 ns. Rust's side of the
  benchmark got faster, 2.38 to 2.16 ns.
- **`request_complete_*`, established.** 0.47 to 0.62 ns with the same
  number of instructions. The benchmark's functions have the same machine
  code in both builds and start at other addresses modulo 64. The review of
  `0008` measured 0.47 ns in its own build of the new form. So this looks
  like placement. An unrelated function that we added as a control did not
  move these loops and settles nothing.
- **Other established cases.** Word classification over 9–16 bytes takes
  1.11–1.18× the time and `request_plan_classify_*` 1.02–1.03×.

Every case is in the [shipping](../benchmarks/makoto-port/compiler-v6-shipping-table.txt)
and [established](../benchmarks/makoto-port/compiler-v6-established-table.txt)
tables, with the slower ones listed at the end of each.

## Range comparison

A loop that orders or tests equality of two byte ranges is what Rust
does with a slice comparison. The compiler recognized only whole-slice
functions for that. Milestone 53 compares keys inside one page and lost
to Rust for this reason.

### Page validator probe, sorted neighbours

| Key bytes, first difference | C before | C landed | C `memcmp` | Inline before | Inline landed | Inline slice comparison | Inline 16 bytes first |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 8, sorted random | 0.72 | 1.00 | 0.78 | 1.01 | 0.88 | 0.87 | 1.09 |
| 8, byte 1 | 1.15 | 0.99 | 0.78 | 1.18 | 0.88 | 0.88 | 1.08 |
| 8, byte 2 | 0.87 | 0.99 | 0.78 | 1.13 | 0.88 | 0.88 | 1.09 |
| 8, byte 3 | 0.70 | 0.99 | 0.78 | 0.87 | 0.88 | 0.88 | 1.09 |
| 8, mixed | 0.46 | 1.00 | 0.78 | 0.70 | 0.88 | 0.88 | 1.10 |
| 16, mixed | 0.23 | 0.75 | 0.78 | 0.43 | 0.71 | 0.87 | 1.17 |
| 36, byte 29 | 0.11 | 0.73 | 0.80 | 0.17 | 0.80 | 0.89 | 0.88 |
| 36, mixed | 0.16 | 0.67 | 0.71 | 0.26 | 0.72 | 0.95 | 1.07 |

"Before" is the compiler without the prefix skip. "Landed" is the skip
with the soundness patches. Inline Rust regressed from 1.01–1.18 to 0.88
on early differences when the skip landed. No Kasumi package gets the
skip in its inline Rust today, so production is not affected.

### Milestone 53's decoder in C, 13 page shapes

| Variant | Range | Geometric mean |
| --- | --- | --- |
| Shipped hand-written word comparison | 0.62–1.09 | 0.87 |
| Hand edit to `memcmp` | 0.94–1.07 | 0.98–0.99 |
| Plain byte loop, landed skip | 0.83–1.03 | 0.93–0.94 |
| Plain byte loop, skip helper replaced by `memcmp` | 0.94–1.05 | 0.98–0.99 |

The probe and the decoder disagree on 8-byte keys: `memcmp` costs 0.22
in the probe and nothing in the decoder. The call is not the cause. In
cycles per key the probe measured 7.1 for Rust, 9.1 for the emitted C and
7.2 for the same C with the range check assumed, or with only the result
test marked as likely to accept. A hand-written C validator that calls
`memcmp` took 7.15. Clang lays the emitted guard, fallback loop and
two-step result test out so that an accepted key takes three branches
instead of one. The decoder has its own range check in the source, which
lets Clang drop the fallback loop, and does more work per key. A general
remedy is to emit the proven `requires` of a private function as an
assumption at its entry in a proved release. Exported functions must not
get one. The figures are two exploratory runs at load 350.

### Decision

Approved on 2026-12-23: order and equality loops that the existing
analysis recognizes emit `memcmp` in C inside the existing guard. In
inline Rust they compare the first 16 bytes inline and leave the rest to
the library, in safe Rust. No new recognizer is added. Position loops
keep the skip. When the guard fails the source loop runs, so results and
faults outside the guard do not change. The work is delivered as patches
and reviewed independently before it lands.

### First part delivered: order loops in release C

`/private/tmp/claude-501/s/487294313792/scratchpad/cgen/patches/range-order/0004-order-two-byte-ranges-with-memcmp.patch`
(sha256 `93b7a70d…`), based on Makoto `ae6d4a35` plus the four landed
patches. It is accepted and held; it is not applied to the Makoto
checkout. The compiler change is one helper body: `mk_order_bytes` now
calls `memcmp` for every length, where it already did above 32 bytes,
under the same guard. Equality loops keep the word helper, because
`memcmp` made most equality cases slower (8 or 16 bytes with an early
difference: 0.75 against 0.82–0.88).

The author reports the whole `makoto-cgen` suite (295 passed), a new
interpreter comparison `crates/kamotsu/tests/byte_order.rs`, `byte_loops`,
both reproducers and all eight parts of the reviewer's acceptance script
passing, and 10 of 11 mutants failing (the survivor changes nothing).
The coordinator read the code change; no separate agent reviewed it.

Milestone 53's decoder with the plain byte loop, parser only, medians of
seven processes at load about 220:

| Case | Landed skip | With the patch |
| --- | ---: | ---: |
| `leaf1` | 0.97 | 0.97 |
| `leaf8` | 0.89 | 0.94 |
| `leaf128_p0` | 0.96 | 0.96 |
| `leaf128_p12` | 0.83 | 0.98 |
| `leaf128_p28` | 0.95 | 0.98 |
| `leaf128_p60` | 0.95 | 0.97 |
| `leaf64_p200` | 0.94 | 0.94 |
| `leaf24_p1016` | 0.96 | 0.94 |
| `leaf128_mixed` | 1.02 | 1.03 |
| `branch128_p12` | 0.87 | 0.99 |
| `branch128_p28` | 0.95 | 0.99 |
| `branch128_p120` | 0.96 | 0.99 |
| `branch128_mixed` | 0.93 | 1.05 |

The small validator probe drops from 0.99 to 0.78 on 8 and 16-byte
keys in C with the patch. The decoder does not show it. The cause is
[above](#milestone-53s-decoder-in-c-13-page-shapes).

Next from the author: the inline Rust form, then a release compiler
candidate from all six patches, a regeneration check of every Kasumi
package in a scratch copy, and the page package with the plain byte
loop.

The cause of the inline Rust cost is mostly the form of the range
checks. Writing them as `v0.get(start..).and_then(|s| s.get(..shared))`
brought 8 and 16-byte keys to 0.99–1.00.

## Cost of the prefix skip as landed

- A first-byte difference in 16 bytes costs C 2 more cycles for order
  loops, 3–4 for equality and 5–7 for position loops than before the
  skip. Inline Rust costs a median of 2 more.
- It breaks even after 2 or 3 equal bytes. At 130 equal bytes of 136 the
  median falls from 172 cycles to 14 in C and 19 in inline Rust.
- Outside probe packages, the repository and Kasumi's `offset` package
  have 42 C uses in 14 functions and no inline use. Ten of the 14 are
  equality tests on names, spans or literals.
- Recommendation from the author: keep it on in C, and in inline Rust
  until the 16-byte form replaces it. Counting range lengths and first
  difference positions in those 14 functions would settle it.

## Typed and mutable slices in inline Rust

The inline emitter accepts scalars, `&[u8]` and `&mut` scalars. Of 663
public functions in 191 packages, 198 have an inline form. The extension
below would admit 41 more, 33 of them with a loop. Nothing is
implemented.

Hand-written inline versions of three loops over `u32` slices:

| Loop | Inline Rust | C |
| --- | --- | --- |
| Filter into a buffer | 0.99–1.00 | 1.50–1.90 |
| Merge of two sorted inputs | 1.00–1.15 | 0.44–0.75 |
| Intersection | 0.42–0.80 | 0.42–0.64 |

The merge is the case for the extension. The intersection loses in both
forms. Its Makoto source tests each pair three times where Rust matches
once. That is the suspected cause and has not been tested.

The page decoder of milestone 53 is not a case for it. A private trial
gave its parser the inline form that the extension would emit, with a
`&mut [u32]` output. Over 12 page shapes in the release profile the parser
measured 0.968× Rust with the frozen compiler's key comparison and 0.952×
with the earlier one, against 0.995× for the C. Rust against Rust and C
against C stayed within 0.996–1.002. Zeroing the output costs 1% and the
inline key comparison most of the rest. See the
[page report](../benchmarks/makoto-port/pages.md#the-parser-as-inline-rust).

**Emitted form.** Parameters `&[T]`, `&mut [T]`, `&[T; N]` and
`&mut [T; N]` for integer and `bool` elements. Element stores, `break`
and `continue` as labelled loops, calls without a result, unit results.
Ghost statements are skipped. Safe Rust only. Definitions accepted today
must come out byte for byte the same.

**Guarantees.**

- No access is out of range: an entry has no `requires` and its package
  was proved. If that failed, Rust would panic with earlier writes
  visible.
- Rust's borrow rules enforce separation for callers. Makoto refuses
  overlapping loans (E0660). It also accepts two loans whose separation
  was proved as an obligation. Rust cannot see that proof, so the
  emitter must refuse such a function.
- Core saves every index and loaded value before a store, and the
  emitter keeps that order.

**Stays in C.** Results that own heap memory. Structs, tuples and
payload enums, which are the most frequent refusal and the next step.
Recursion and effects. Entries with `requires`: in the page package
`entries` has one, which a public wrapper that tests the bounds would
remove. The grouped C kernels, so regeneration should choose C or inline
per function by measurement.

**Order of work.** First shared typed slices and arrays, unit results,
ghost statements, `break` and `continue`. Then mutable slices and stores
with the refusal for proved separation. The estimate is two to four
hours.

## Optional borrowed slices

`Option<&[u8]>` parameters are refused by the parser (E0214). Milestone
52's `primary::admit` passes an empty slice instead, which costs three
instructions. A stand-alone optional entry compiled to the same 26
instructions as Rust and ran at 0.995–1.008, against 0.923–0.979.

- **A, no compiler change.** The caller matches on the option and calls
  the inline function in both arms. Not measured.
- **B, code generation only.** An extra entry that takes
  `Option<&[u8]>`, emitted only if every read of the slice sits behind
  one test of a scalar parameter.
- **C, language support.** Touches the parser, type rules and proof
  translation and needs its own qualification.

Try A first.

## Findings of milestone 55

Both were found with the port's frozen compiler v3 while writing the
[directory page package](../crates/kasumi-kv/makoto/README.md). They cost
speed only. The package works around both in its source.

**A bounds fallback for every byte of a proven read.** A read that only a
contract bounds keeps `i < len ? i : i % len`. For a word that a function
puts together from bytes, clang keeps a compare, a branch and a division
path per byte and cannot merge the loads:

```text
pub fn plain(page: &[u8], at: u32) -> u64
    requires page.len() <= 16384 && at as int + 2 <= page.len()
    ensures result == page@[at as int] as int + 256 * page@[at as int + 1] as int
{
    let i = at as usize;
    let low = page[i] as u64;
    let high = page[i + 1] as u64;
    low | (high << 8)
}
```

| Form, two bytes, `clang -O3` on ARM64 | Instructions | `udiv` | Loads |
| --- | ---: | ---: | --- |
| As above | 27 | 2 | Two bytes |
| `if at + 2 > page.len() { return 0; }` first, `at: usize` | 32 | 2 | Two bytes |
| `if i + 2 > page.len() { return 0; }` first, `at: u32` widened to `i` | 10 | 0 | One halfword |

The added test repeats the precondition, so it never fails. In the second
form the sum could wrap as far as clang knows, and the test tells it
nothing. The third form, together with reading the two lengths of a key as one
word, took the instructions for validating a page of small keys from 135,173
to 83,651, where Rust needs 116,569. On performance cores the paired ratio
went from 0.996 to 1.677, in one trial process each. A release compiler could
drop the fallback, or emit the proven precondition as an assumption, and the
source would not need the test.

The test alone does not always help. The rank functions read the eight-byte
count that ends an entry. With `end` known to be on the page, `end - 8` brought
all eight fallbacks back, since clang turns `end - 8 + 8 > len` into a test of
`end` and no longer knows that the subtraction does not wrap. Reading the same
place forward, as the start of the entry plus the two lengths plus 53, gives one
load. The selection of a child by rank went from 130 instructions to 69 and the sum of
counts from 113 to 59.

**A named slice length hides a byte scan.** Release C tests 16 and 64 bytes
at a time in a loop that stops at the first byte with some property. It
recognizes `while i < page.len()` and an end that is a `usize` parameter. With
`let end = page.len();` before the same loop and `while i < end` it tests one
byte at a time. The recognizer in `byte_scan.rs` also declines a loop with a ghost
statement in its body, as milestones 53 and 54 found for counting loops.

## Findings of milestone 56

Found with the frozen compiler v3 while writing the [ranking
package](../crates/kasumi-query/makoto/topk/README.md). Both cost speed only.

**A bounds fallback in a proven sift.** The loop that moves an entry down a
heap reads and writes `heap[at]`, where `at` is the child that the last round
chose. The invariant proves `at < heap.len()`, but the emitted code keeps `at <
len ? at : at % len` for each access:

```text
while child < heap.len()
    invariant at < heap.len() && child == 2 * at + 1 && heap.len() <= 65536
    decreases heap.len() - at
{
    let next = greater(&heap, child);
    let best = heap[next];
    if x >= best { heap[at] = x; return 0; }
    heap[at] = best;
    at = next;
    child = 2 * at + 1;
}
heap[at] = x;
```

| Form, `clang -O3` on ARM64 | Instructions | `udiv` |
| --- | ---: | ---: |
| As above | 49 | 3 |
| `while child < heap.len() && at < heap.len()`, and `if at < heap.len()` before the last write | 40 | 1 |

The added tests never fail. The package has them, and 12 divisions remain in
its compiled C. As with the byte reads of milestone 55, emitting a proven
invariant as an assumption would make the tests unnecessary.

**Unwritten buffers have no contract.** A Makoto slice stands for initialized
memory. The Rust side of this package lends `offer` stack buffers that it has
not written, because clearing 1,152 bytes took 11.7 ns of pages that take 230
ns. The generated C is safe for any content, but only reading it shows that it
does not use the words behind `scan.len`. A form such as `&mut
[MaybeUninit<u64>]` with a contract about the written prefix would state that.

## Findings of milestone 63

Found with the frozen compiler v3 while writing the [row block
package](../crates/kasumi-frozen-run/makoto/README.md). All cost speed or proof
text only. The first three have [reproducers](makoto-port-compiler-patches/findings-milestone-63/README.md).

**A copy within one slice works.** The inventory listed copying from an earlier part
of the same output slice as something this milestone needs. The plain loop
`s[p + i] = s[q + i]` with `q + n <= p` is proved like a copy between two slices, and
v3 emits `memcpy` or `memmove` for it after a test of the ranges. No extension is
needed. Two costs remain. The test and the call also run for a shared prefix of ten
bytes, and the fallback loop keeps two `udiv`. The package therefore moves up to 64
bytes in blocks of 16 if both ranges have room for 64. It then may write bytes
behind the row that a later row replaces, and the contract says nothing about them.

**Many stores in one function reach a proof limit.** A block of 16 bytes is sixteen
loads and sixteen stores, which clang turns into one vector move. A contract that
fixes each byte is proved for ten stores in one function and not for twelve ("number
of branches"). The package uses four calls of a function with four stores, a ghost
copy of the slice between them and a lemma that joins the parts. A slice operation
for a short copy of fixed length would replace about 100 lines.

**The same 64-bit place for a test and a copy splits both.** The encoder tests the
value length of a row and then copies its four bytes. When both read at the
same `usize`, clang reuses the bytes of the test and stores them one by one. When the copy
computes its place as a `u32` sum, clang cannot tell that it is the same and makes
one load and one store. That was worth about 20% of the encoder on small rows, in
single trial processes. Emitting a load of four bytes for `a | b << 8 | c << 16 | d
<< 24` over adjacent reads would remove the difference.

**A special first round costs registers.** The loop over plain rows compared the first
key with a boundary and each later one with the key before. Clang kept the length
and address of the boundary in the loop and reloaded four other values for every row.
With the first row before the loop, the geometric mean of the plain index went from
0.885× to 0.952× Rust, in seven processes each. This holds for any compiler, but
here the loop then also needs its own function, because the facts about the first row
kept the prover from closing the loop.

## Finding of milestone 57

Found with the frozen compiler v3 while writing the [filter
programs](../crates/kasumi-query/makoto/predicate/README.md). It costs speed only and
has a [reproducer](makoto-port-compiler-patches/findings-milestone-57/README.md).

**A bound that follows from a division keeps every fallback.** An instruction has seven
words, and the kernel admits `at < count` with `count <= program.len() / 7`. That proves
`7 * at + 6 < program.len()`, but each of the seven reads keeps `i < len ? i : i % len`.
The test of milestone 55, `if base + 7 > program.len() { return 0; }`, does not help: clang
does not know that `7 * at` cannot wrap. It takes both the test and `7 * (at as u32) as
usize`:

| Form, `clang -O3` on ARM64 | Instructions | `udiv` |
| --- | ---: | ---: |
| As proved | 98 | 7 |
| With the test | 103 | 7 |
| With the test and the product of a `u32` | 38 | 0 |

In the kernel itself the last form removes all seven divisions and 8 of about 630
instructions for each test. The rows of its benchmark went from 1.256 to 1.264 in the
geometric mean of three processes. The package does not have it, since its measurements
were complete. Emitting a proven bound as an assumption would give the same without the
two changes.

## Findings of milestone 61

Found while writing the [joint count table](../crates/kasumi-query/makoto/joint/README.md), with
v3, and the same with v6. They have [reproducers](makoto-port-compiler-patches/findings-milestone-61/README.md).

**A slice of arrays can be read but not specified after a write.** A contract about one word of
an element stays open after the element is written, while the same contract about a single array is
proved. The functions that change the table therefore take one slice of words, and the function that adds
a class takes a slice of rows.

**The type of the table decides whether clang adds in pairs.** The sum over one class has 32
vector additions and no division when the table is a slice of rows. Over one slice of words it adds
one count at a time, with or without a test of the position.

**Limits joined by "or" hide the length of a loop.** They are emitted in variables of eight bits. With two such
limits clang no longer sees how long the table can be and gives up the additions in pairs. The same limits in one
C condition keep them. In the kernel itself the slice of rows is enough.

**A `ghost let` in a counting loop keeps the loop.** Without it the compiler replaces the loop that
halves a word by a count of leading zeros.

## Other requests from milestones 53 and 54

- Drop guards and `% len` fallbacks that a proved contract covers. A
  `[u32; 17]` index bounded by its loop still emits `% 17`.
- Emit recognized big-endian loads as `memcpy` plus a byte swap.
- Let the recognizers skip ghost statements. A ghost statement inside a
  counting loop defeats the grouped count.
- The per-loop release decision already covers a `continue` elsewhere in
  the package for byte searches. Counted calls, accumulators, guarded
  maps and the CRC, UTF-8 and SHA-256 recognizers are still decided per
  package.
- A plain `if` that updates an array loses the "rest unchanged" fact
  after the join (K0207). An early `return` works around it.
- An admitted example can pass `check` and then fail `test` with K0504.
  True concrete examples can be refused with K0207.
- `rustc` 1.95.0 aborts in LLVM at opt-level 3 on one generated inline
  Rust file with an offset of 2^63. Five other versions compile it.
