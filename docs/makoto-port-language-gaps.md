# What Makoto can express and compile today, and what to extend

This is a reference for agents porting whole Kasumi algorithms to Makoto.
It lists what the language, native prover and code generator support, gives
a verdict for each Kasumi-shaped workload, and ranks the general-purpose
extensions that would unlock more. The [porting plan](makoto-port.md)
remains the authority on what has been ported.

Surveyed on 2026-12-22 against the Makoto working tree at `f477f622` plus
its uncommitted changes. Paths starting with `makoto/` are in the sibling
checkout. That tree was being edited during the survey, so line numbers
can drift. Search for the quoted function name if a line does not match.

## How far to trust each claim

| Mark | Meaning |
| --- | --- |
| no mark | Read in the cited specification, source or test |
| **[ran]** | Checked by compiling or timing C or Rust outside both checkouts |
| **[inferred]** | Follows from the sources, but nothing was run to confirm it |

**No Makoto compiler was run for this survey.** The frozen compiler that
this work was allowed to use never finished building, because the live
Makoto tree did not compile at the time. Every statement about what
Makoto accepts, proves or emits therefore comes from its specification,
source, tests and checked-in packages. Confirm a marked claim with a
ten-line package before designing around it.

Notes that begin with **Milestone 53** were added on 2026-12-23. They
record what the [ordered page decoder](../crates/kasumi-store/makoto/README.md)
showed when it was compiled, proved and measured. Its compiler is a
frozen build of a later Makoto tree than the one surveyed.

The timings marked **[ran]** use small hand-written C kernels in the shape
the release emitter produces. They were compiled with Apple clang 21 at
`-O3 -fwrapv -fno-strict-aliasing` on an ARM64 Mac. Each figure is the
minimum of 41 samples of thread CPU time, on a machine with a load average
near 119. Three runs agreed closely. Use them to compare forms of a loop.
They are not Kasumi benchmark results.

## Short answers

- Whole loops over integers and byte buffers can be ported now, through
  one C call per batch. Per-element calls should stay in inline Rust.
- The host must hand Makoto flat memory. A sorted list of string IDs goes
  in as one byte buffer plus an array of end offsets.
- Inline Rust covers scalar functions and functions over `&[u8]` only. It
  has no typed slices, output buffers, structs or `Option` results.
- One `i128`, tuple, payload enum, `break` or subslice anywhere in a package
  turns off most release loop optimizations for the entire package.
- An output cursor or offset that is safe only because of a loop invariant
  keeps a defined fallback in release C. In the kernels measured here that
  cost between 1.2 and 24 times the unguarded loop.

## 1. Export boundary

Specification: `makoto/kotowari/05-toolchain.md` §3.1 (inline Rust, from
line 850) and §11.9 (C and Rust export, lines 2815–2857). Implementation:
`makoto/crates/makoto-cgen/src/emit.rs` (`refuse_export` at 872,
`public_signature` at 967, `parameters` at 1010–1050), `layout.rs` 90–290
and `rust_inline.rs`.

| Type | C, 0.1 | C, 0.2 | Inline Rust |
| --- | --- | --- | --- |
| `u8`–`u64`, `usize`, `i8`–`i64`, `bool` | by value, `&`, `&mut`, result | same | by value, `&mut`, result |
| `u128`, `i128` | no | `unsigned __int128` carrier | by value, `&mut`, result |
| `isize`, `char`, floats | not in the language | not in the language | no |
| `&[u8]`, `&str` | pointer to `{data, len}` (`&str` is 0.2) | same | `&[u8]` |
| `&[T]` for other scalars | yes | yes | **no** |
| `&mut [T]` output buffers | yes | yes | **no**, including `&mut [u8]` |
| `&[Struct]`, `&[[u32; 4]]` | no, elements must be scalars | yes | no |
| `[T; N]` | struct wrapping `data[N]` | same | locals only |
| structs | by value, by loan, result | same | no |
| tuples | no | struct | no |
| fieldless enums | `{ uint32_t tag }` | same | no |
| payload enums, `Result` | no | tag and union | no |
| `Option<T>` | `{ uint8_t tag; T value }` | same | no |
| multiple results | struct or `&mut` scalars | also tuples | `&mut` scalars |
| `Vec`, `Box`, `String` result | no | **specified, refused by the emitter** | no |
| heap-typed parameter | no | refused by design | no |
| `&[&[u8]]` | no | no | no |
| returned reference or slice | no | no | no |
| function pointer or callback from the host | no | no | no |

Loans and lengths:

- `&T` is a const pointer and `&mut T` is a pointer. A slice is a pointer to
  a `{data, len}` descriptor, which the function copies on entry.
- The host establishes separation between exclusive arguments. The emitted
  C uses `restrict` only for internal functions in 0.2 packages, and never
  on slices.
- The host also establishes every `requires`. C exports a function with
  preconditions and checks nothing. Inline Rust omits it.

What inline Rust does differently:

- It is emitted only by `emit-c --release --library-json --inline-rust`.
  An unsupported function has no entry in `rust_inline`, without an error.
- An entry must have no `requires` (`rust_inline.rs` 68), effects,
  recursion or `partial` (190). Its helpers may have preconditions.
- Supported statements are `let`, whole-local assignment, bounds checks,
  calls with a result, `if`, `while` and `return value` (452–525). A
  `match`, `break`, `continue`, element store, ghost `assert`, subslice or
  unit result makes the whole function unavailable.
- Loads use Rust's checked indexing. C uses the clamp described in §4.
- Some whole-body shapes gain extra entry points, such as `ordering_`,
  `checked_`, `overflowing_`, `predicate_` and `prefix_`.
- C and inline Rust can use different algorithms for one source function.
  `offset::common` becomes a word comparison in inline Rust. Its C is a
  byte loop **[ran]**.

Gaps between the specification and the implementation:

1. §11.9 lets a result own a `Vec`, `String` or `Box` and declares drop
   functions. `refuse_export` rejects any result that needs a drop. The
   test `libraries_refuse_partial_effectful_and_heap_typed_exports`
   (`emission_tests/core02.rs` 1440) pins the refusal.
2. §11.3 and §11.9 specify `makotoc emit-rust`. The compiler accepts only
   `emit-core`, `emit-metal` and `emit-c` (`makotoc/src/main.rs` 6–8).
   Bindings are written by hand.
3. `drop_glue::owns_heap` returns false for every slice (line 21), so
   `refuse_export` may accept `&[Vec<u8>]` and `&mut [Vec<u8>]` parameters
   that §11.9 forbids **[inferred]**. Do not export such a function.

## 2. Control flow and data

Specification: `makoto/kotowari/01-language.md` §4.3, §5.3 and §8.

| Construct | Status | Notes |
| --- | --- | --- |
| `while` with invariants and `decreases` | 0.1 | The form the emitter optimizes |
| `for`, `loop`, labels, `break`, `continue` | 0.2 (§8.7) | `for` over a range lowers to `while` |
| Direct self recursion | 0.1 with `decreases` (§5.3) | Mutual recursion is not allowed in total functions |
| Deep recursion over a borrowed tree | 0.2 | `fold_stack.rs` lowers one recognized family to an explicit stack |
| Slice iteration | index loops, or `for x in &v` | No iterator adapters |
| Slice of slices | **not expressible** | `makoto-front/src/types.rs` 725–728 and 747, `items.rs` 107–111 |
| Mutable locals, arrays of scalars | 0.1 | Array length up to 65,535 |
| Struct state across calls | 0.1 for scalar and array fields | Pass `&mut State`. A field cannot hold a reference |
| State containing `Vec` | inside Makoto only | It cannot cross the C boundary |
| `Vec`, `Box`, `Shared`, `String` | 0.2 (§8.9) | Allocation is fallible, through the host `malloc` |
| Collections in `std` | very small | `HashMap<String, Vec<u8>>` with four fixed buckets. No other instance |
| Generics and traits with laws | 0.2 (§8.5) | Verified once per instance |
| Closures and function values | 0.2 (§8.8) | Within Makoto only |
| Host callbacks or iterators | **not expressible** | Use a step function over `&mut` state |
| `Result` and `?` with `From` | 0.2 (§8.4) | A payload enum at the C boundary |
| Subslice loans `&a[lo..hi]` | 0.2 (§8.10) | Two exclusive loans owe a `disjoint` obligation |

### Lists of strings

A reference may only be the outermost type of a parameter (§3), so
`&[&[u8]]` has no spelling. Two shapes work:

```text
bytes: &[u8]      all IDs, end to end
ends:  &[u32]     ends[i] is the exclusive end of ID i
```

or, when entries carry headers, the page bytes and an array of entry
offsets. Kasumi's [ordered pages](../crates/kasumi-store/src/ordered_pages.rs)
already store exactly the second shape.

### What the standard library lacks

`makoto/std` has no byte-string comparison, equality, prefix test, copy,
search, sort, integer load or checksum. Contracts for several of these are
drafted in `makoto/std/drafts/l12/slice.spec.mkt` (lines 36–76). Drafts are
not embedded in the toolchain or checked. Every existing package writes its
own byte loop.

## 3. Proof coverage

The native profiles are `makoto-linear/3` for 0.1 and `makoto-linear/4` for
0.2. They are specified in `makoto/kotowari/A3-native-linear.md`. An
obligation that neither closes stays open, and the release fails. A package
can select a Saniwa profile and supply a Lean proof script instead.

| Property | Native prover |
| --- | --- |
| Index bounds, overflow, casts, shifts, division | Yes, when the facts are linear |
| Loop invariants over cursors and lengths | Yes |
| `forall \|k in lo..hi\| a[k] == b[k]` as an invariant or frame | Yes, one quantifier |
| Byte equality and first mismatch | Yes |
| Sums, counts and simple countdown recursion | Yes, for the recognized schemas in `ukehi/src/sum.rs` and `countdown.rs` |
| Enum tags, struct fields, record updates | Yes in `/4` (A3 §5) |
| Products of two variables | Only with constant bounds, below 2^129 |
| Nested quantifiers, such as "all pairs are ordered" | No. State adjacent order and prove a lemma |
| Quantified facts about a projected field | Usually open |
| Map and set extensionality | No |
| Long closed computations in tests | No in `/4`. `/5` has opt-in receipts |

Per-goal limits (A3 §3, table near line 670): 128 hypotheses, 128 branches,
128 rows per branch, 64 integer columns, 4,096 term visits. A function with
many branches and invariants reaches these. Split it into helpers.

### Lexicographic order

No Kasumi package states a complete order contract. Their comparisons
promise a result range, equality or a first mismatch. A recursive
specification does work in the native profile. `makoto/libraries/rsa`
defines `be_less_from` (`rsa.spec.mkt` 62–74) and proves that an
early-return byte loop computes it (`rsa.mkt` 100–115), in a package of
1,193 obligations. It compares equal lengths only. Transitivity, which any
proof about a merge or sort needs, is not proved anywhere that this survey
found.

**Milestone 53** qualifies the first sentence. The page decoder has a
complete order contract for two ranges of one buffer with different
lengths, stated with a recursive `less` and proved through lemmas. It
relates adjacent keys only. The Lean proof derives the order of all pairs.

**Milestone 55** states the order of two ranges in different buffers in the
same way, and a contract for a whole page: validation with 15 statuses in a
fixed order, and searches defined by recursion over the entries. It has 955
obligations, 48 specification functions and 38 lemmas, and no Lean proof
script. What kept its goals within the limits:

- Specification functions are total. `byte(s, i)` is zero outside the
  sequence, so no contract has to carry the bounds of a read.
- Each recursion has a lemma for one step, with an empty body. The loop calls
  it instead of unfolding the definition.
- Helpers promise a call of an opaque specification function. A goal that
  reaches the limit on branches or on unfolding usually has such a definition
  open.
- Equal ranges are stated with the recursive order, not with a quantifier.

Its [Lean proof](../verification/lean/Kasumi/DirectoryPageEntry.lean) shows
that the order of keys is transitive.

**Milestone 56** changes a heap in place. Its contracts say with bounded
quantifiers that no word exceeds its parent, that slots stay in range and that
a call leaves the finished end of the array alone. It has 767 obligations, 9
specification functions and 10 lemmas. That a sift keeps the same words, that
the page holds the best ones and that `drain` sorts is left to the [Lean
proof](../verification/lean/README.md#counted-pages).

**Milestone 57** follows jumps that a program holds as data. The contract of a step says
that a result leads to a later instruction, which bounds the run in the host. A contract
that says which value a list contains was not proved natively: `result ==> exists |i| ...`
after a binary search gave no witness. That the search finds every member, that words
order as numbers and that the program evaluates the tree is left to the [Lean
proof](../verification/lean/README.md#filter-programs).

### A byte-slice loop contract

From [`offset.mkt`](../crates/kasumi-query/makoto/offset/src/offset.mkt),
a package of 81 obligations under `/4`:

```text
while i < a.len() && i < b.len()
    invariant i <= a.len() && i <= b.len()
    invariant forall |j in 0..i| a[j] == b[j]
    decreases a.len() - i

ensures result <= a.len() && result <= b.len()
ensures forall |j in 0..result| a[j] == b[j]
ensures result < a.len() && result < b.len() ==> a[result] != b[result]
```

Loops that write need a frame as well, such as
`forall |k in pos..out.len()| out[k] == old(out)[k]`. `tuples::part` uses
seven invariants and one lemma.

| Package | Obligations | Shape |
| --- | ---: | --- |
| Kasumi `offset` | 81 | One byte loop, four scalar rules |
| Kasumi `packed` | 121 | Searches over packed words |
| Kasumi `exact` | 181 | `i128` arithmetic |
| Kasumi `tuples` | 271 | Byte encoder, comparison, row checks |
| Kasumi `decimal` | 285 | Parser |
| Kasumi `cost` | 390 | Bounded products |
| Kasumi `posting` | 432 | Scalar rules, 178 examples |
| Makoto `examples/0.2/split` | 394 | In-place merge with a permutation |
| Makoto `examples/0.2/sorted` | 907 | Generic insertion sort and binary search |
| Makoto `examples/0.2/kvstore` | 2,031 | Store with heap state |
| Makoto `libraries/h2` | 2,375 | Protocol state machine and codecs |
| Makoto `examples/norito` | 2,804–2,920 | Durable codec |

Counts come from each package's README, notes or definition of done.

## 4. Generated code

### Release C

- Overflow and variant checks are erased. Arithmetic wraps by definition.
- An index check is erased only where the emitter can re-establish the
  bound itself. Elsewhere the subscript stays defined
  (`emit.rs` 1522–1545):

  ```c
  i < len ? i : i % (len + (len == 0))
  ```

  This is deliberate. `05-toolchain.md` §7.1 requires that proofs remove
  checks but never definedness, and `makoto-cgen/NOTES.md` (line 20)
  explains the fallback.
- `range_checks.rs` hoists index checks to one guard before the loop. It
  covers loops headed by a single `i < end` or `i > start`, a `usize` local
  cursor and no inner `while`. An offset index `base + i` qualifies only if
  `base` is a literal or a by-value parameter. A local `base` does not.
- Reductions, equality, first-difference, byte search, copies and fills
  have grouped forms (§7.1, "Widening sums" to "Integer searches").
- C uses `memcmp` for order only when the complete function compares two
  whole slices, in a 0.1 library (`lexicographic.rs`, `emit.rs` 420).

| Kernel in the emitter's shape **[ran]** | With fallback | Without | Ratio |
| --- | ---: | ---: | ---: |
| Multiply two `u32` slices into a `u64` slice, 1,024 elements | 1,069 ns | 107 ns | 9.9 |
| Copy 256 bytes between offsets | 124 ns | 5.2 ns | 24 |
| Copy 16 bytes between offsets | 8.3 ns | 2.4 ns | 3.4 |
| Binary search, 128 `u32` | 6.9 ns | 5.8 ns | 1.2 |
| Order two 36-byte IDs, 28 shared bytes | 29–31 ns | 20 ns | 1.5 |

The first two lose vectorization, which explains most of the difference.
The emitter's hoisting would remove the fallback from the multiplication
when it is written in 0.1 form, and from a copy helper that takes its
offsets as parameters **[inferred]**. It does not apply to the other two.

Milestone 63 confirmed the inference for copies. The port's compiler tests the ranges
once and calls `memcpy` or `memmove`, also when both lie in one slice
([findings](makoto-port-compiler-notes.md#findings-of-milestone-63)). For short runs the
call costs more than 16-byte moves written out in the source.

For the same 36-byte comparison a `memcmp` call took 3.2 ns. Assembling
eight-byte big-endian words from shifts took 10 ns, because clang did not
fold the byte loads into one load **[ran]**. Neither form of a hand-written
loop reaches `memcmp` on keys with long shared prefixes.

**Milestone 53** refutes the general form of the claim about loads. In the
C generated for the page decoder, clang folds the shifts into single loads
with a byte swap. The assembly has 61 `rev` instructions on 64-bit
registers and no `udiv`. The milestone confirms the last sentence. With a
200-byte shared prefix the parser measures 0.581× Rust, and a hand edit
that calls `memcmp` measures 0.956×.

**Milestone 55** needed more for the loads. Clang folds them only after a test
that bounds the whole word, with an offset widened from 32 bits. For a word at
`end - 8` it did not fold them at all. See the
[compiler notes](makoto-port-compiler-notes.md#findings-of-milestone-55).

Two results from the C already in Kasumi **[ran]**:

- `offset.c` keeps no division. The loop head dominates both reads.
- `tuple.c` keeps four `udiv` instructions in `part`. Its output cursor is
  guarded with `pos == out.len()`. Changing those tests to
  `pos >= out.len()` in a scratch copy removed all four.

### The 0.2 switch

`emit.rs` 230 computes one flag for the whole program. If any type,
constant or function uses a 0.2 construct, these are disabled for
**every** function: shared constant tables, predicate reuse, CRC and
SHA-256 recognition, counted calls, accumulators, projections, `memcmp`
order, UTF-8 words, grouped loops and `#[unroll]` (lines 238, 295–324, 420,
432–469, 1609, 1618). Loops use the plain `loop_02` form. Index hoisting
survives for functions that are themselves in 0.1 form (530).

A manifest that says `0.2.0` does not trigger this. A 0.2 construct does.
`u128`, `i128`, tuples, payload enums, `break`, subslices and `Vec` all
count (`profile.rs` 7–75).

### Inline Rust

A function that matches no recognizer is translated statement by
statement. `rustc` then does well with simple loops. In hand-written Rust
of the same shape, a `u64` sum and a length-checked multiplication compiled
to vector code with no panic path. A copy with two offsets kept two panic
paths. A common-prefix loop stayed scalar **[ran]**.

### Cost of the boundary

Release LTO is off, so a C call never inlines. (**Milestone 53** corrects
the reason. The workspace release profile uses thin LTO and one codegen
unit. Only the benchmark commands turn LTO off. The C object holds no LLVM
bitcode, so its calls are not inlined in either profile **[inferred]**. The
benchmark profile also slows some Rust code, so compare in the release
profile.) From the
[benchmark report](../benchmarks/makoto-port/README.md), where above 1
favors Makoto:

| Operation | C export | Inline Rust |
| --- | ---: | ---: |
| `exact_scaled` | 0.619 | 1.302 |
| `exact_add` | 1.908 | 3.100 |
| `exact_group_fixed`, 64 rows | 0.982 | 1.405 |
| `exact_group_mixed`, 64 rows | 1.181 | 1.625 |

Tiny C exports in other packages measured 0.26–0.82. A C call is worth it
when it covers a page, posting or batch. It is not worth it per element.

## 5. Feasibility of Kasumi workloads

| | Workload | Verdict today |
| --- | --- | --- |
| a | Strict order and cap, one ID per callback | **Expressible**, inline |
| b | The same over a slice of ID slices | **Blocked** as spelled. Expressible over bytes and offsets, in C |
| c | Merge, intersect, subtract sorted IDs | **Expressible but slow** for strings. Good for integers |
| d | Top-k heap or bounded sort | **Expressible** for integer keys. Slow for string keys. Costly to specify fully |
| e | Predicate over a decoded document | **Blocked** on a host tree. Expressible over encoded bytes |
| f | Grouped fold over `i128` rows | **Expressible but likely slow** as one C loop |
| g | Fit and evaluate a learned model | **Expressible**, with working examples |
| h | Durable format with lengths and checksums | **Expressible**, except a fast CRC32C |
| i | Replication or transaction state machine | **Expressible** as a pure step function |

**(a) Ordered IDs from a callback.** A step function takes `&mut u64` for
the count, the prior ID, the new ID and the cap, and returns a status byte.
Every type is supported by inline Rust. Rust must keep the prior ID, because
Makoto cannot store a reference. Leave out ghost statements and `requires`
or the inline form disappears. The comparison helper keeps native slice
order only if its whole body matches the lexicographic recognizer.

**(b) Materialized IDs.** `&[&[u8]]` is refused by the type rules above.
With bytes and end offsets the loop is ordinary Makoto. It must be a C
export, since inline Rust has no `&[u32]`.

**(c) Set operations.** A two-cursor merge writing `u32` indices is
expressible. Two things make it slow for string IDs. Comparing ranges
inside a buffer misses the `memcmp` recognizer, and `IdSet` is a persistent
ordered set of `Arc<str>` in
[`structured.rs`](../crates/kasumi-query/src/structured.rs), so Rust must
first copy it into a buffer. Merges over ordinals or packed integers have
neither problem. The two-cursor loop itself is not hoisted, because each
cursor advances conditionally **[inferred]**.

**(d) Top k.** `whole_lowest_with` in
[`group_counts.rs`](../crates/kasumi-query/src/group_counts.rs) orders by
`(count, tie, key)`. The first two are integers and `tie` is unique. A heap
over `&mut [u64]` can hold them while Rust maps `tie` back to the key. The
host cannot supply a comparator. The [stop and replacement tests](../crates/kasumi-query/makoto/lowest/README.md)
are already Makoto. The heap itself is Rust. Proving the heap returns the k smallest needs a
permutation argument on the scale of `sorted` or `split`.

**(e) Predicates over documents.** A `serde_json::Value` cannot cross the
boundary. Compile the predicate to a flat program and evaluate it over the
encoded document. `makoto/libraries/serde_json` reads JSON as byte spans
without allocating (`json_read.spec.mkt` 49–183), including key lookup and
string order. Changing the stored form Kasumi scans is a design decision.

**(f) Grouped `i128` fold.** Taking `&[u32]` group numbers, `&[i128]`
coefficients and `&mut [i128]` sums is expressible in C. The `i128` puts the
package on the 0.2 paths, and `sums[group]` keeps its fallback because the
index comes from data **[inferred]**. The 64-row C groups measured 0.982 and
1.181, against 1.405 and 1.625 inline. Wait for extension 1 or 2. The
arbitrary-precision fallback stays in Rust. Executable `BigInt` exists only
as uncommitted Makoto work and is refused in the public ABI (`emit.rs`
1006).

**(g) Learned models.** The experiment directories already hold complete
algorithms over caller-owned arrays: `partition/src/regions.mkt` fits a
partition, `slices/online/src/online.mkt` maintains state online, and
`joint_cost/src/joint.mkt` fits costs. They are not wired into the planner.
[`learned.rs`](../crates/kasumi-query/src/learned.rs) fits at most 64
leaves over `u32`, within what they demonstrate.

**(h) Durable formats.** Norito encodes and decodes length-prefixed frames
with CRC64. Big-endian headers, length checks, strict key order and offset
tables all fit 0.1. The emitter recognizes CRC64 and CRC16 loops and
SHA-256, in 0.1 packages only. It has **no CRC32C recognizer**, and
[`kasumi-kv`](../crates/kasumi-kv/src/segment.rs) uses hardware CRC32C.
Keep that checksum in Rust for now.

**(i) State machines.** `conn::step` in `makoto/libraries/h2` (`conn.spec.mkt` 388) takes
`&mut Conn`, input bytes and an output buffer, and returns an event. That is
the shape to copy: messages in, state updated, effects returned as data for
Rust to perform. Payload enums need hand-written `#[repr(C)]` types. Flat
structs with a kind byte are simpler to bind and stay in 0.1. The Tokio,
Tonic and OpenRaft integration remains in Rust.

## 6. Ranked extensions

The order weighs how many workloads each unlocks against its cost and risk.
Sizes are rough: small is under 500 changed lines, medium up to 2,000,
large beyond that. Every recognizer must match the complete Core shape and
never a function, package or benchmark name.

| Rank | Extension | Kind | Trusted base | Size |
| ---: | --- | --- | --- | --- |
| 1 | Typed and mutable slices in inline Rust | Code generation | Certificates unchanged | Medium |
| 2 | Release loops: per-function 0.2, wider hoisting, range order | Code generation | Certificates unchanged | Medium |
| 3 | A byte-string module in `std` | Library | None if existing rules suffice | Medium |
| 4 | Borrowed slices of slices | Language | **Changes it** | Large |
| 5 | `emit-rust` and owned results | Export | Certificates unchanged | Medium |
| 6 | CRC32C recognition | Code generation | Certificates unchanged | Small |
| 7 | Host callbacks with contracts | Language and boundary | **Changes it** | Large |

Extensions 1, 2, 5 and 6 leave the goals and their proofs alone. They do
change the trusted translation from Core to machine code, and the toolchain
identity recorded in each Ofuda. Regenerate and compare every checked-in
package after each one.

### 1. Typed and mutable slices in inline Rust

**Unlocks** f, and removes the call cost from b, c, d and g.

- *Design.* Extend the parameters accepted by `function` to `&[T]`, `&mut [T]`, `&[T; N]` and
  `&mut [T; N]` for scalar `T`. Add element stores, unit results, `Option`
  and tuple results as native Rust types, `match` on scalars, `break` and
  `continue`. Erase ghost statements instead of refusing them. Leave structs
  for a second step, since they need shared type definitions.
- *Bounds.* Use safe indexing. A violated bound then panics, where C uses
  its fallback. Keep omitting functions with `requires`.
- *Files.* `makoto-cgen/src/rust_inline.rs`, then §3.1 of the toolchain
  chapter.
- *Tests.* Extend `emission_tests/rust_inline.rs`, whose first test requires
  `&[u32]` to be omitted today. Add negative cases for what remains
  unsupported. Compile the output and compare it with the interpreter and C,
  including empty slices and aliasing that Rust should reject.
- *Risk.* Low. Unsupported input still yields no entry. Check evaluation
  order when an index and a stored value read the same slice.

### 2. Release loop optimization

**Unlocks** speed for c, f and h, and for every loop that writes.

- *Per-function 0.2.* Replace the program-wide `profile_02` tests with
  `func_02(func)` where an analysis reads one function. Analyses that follow
  calls must also check the callees. Honor `#[unroll]` in `loop_02`.
- *Hoisting.* Accept immutable locals as affine offsets in `range_checks.rs`,
  `&&` heads, output cursors that advance with the input, and halving
  intervals such as `lo <= mid < hi`. Keep the current scheme: test once at
  loop entry, and run the original loop if the test fails. This stays inside
  the rule that proofs never remove definedness. Emitting an assumption from
  a proof would be simpler and faster, but it changes that rule and needs a
  decision from the owner.
- *Order of ranges.* Recognize order between `a[alo..ahi]` and
  `b[blo..bhi]`, with one range guard and then `memcmp`. This is the 20 ns
  against 3.2 ns case above.
- *Files.* `makoto-cgen/src/emit.rs`, `emit_02.rs`, `profile.rs`,
  `range_checks.rs`, `lexicographic.rs`.
- *Tests.* `emission_tests/loops.rs` and `core02.rs`, near misses for each
  recognizer, overlapping buffers, wrapping offsets, and differential runs
  against checked C and the interpreter. Generated C for 0.1 packages should
  not change unless a new form applies.
- *Risk.* Medium. The comment at `emit.rs` 227 says these analyses were
  qualified for 0.1 shapes only. Enable them one at a time.

### 3. A byte-string module in `std`

**Unlocks** contracts worth having for a, b, c, d and h.

- *Design.* A specification of lexicographic order over `Seq<u8>` with
  lemmas for irreflexivity, transitivity and totality. Checked functions for
  compare, equality, prefix, copy, big- and little-endian loads, and binary
  search over bytes and offsets. Write them in 0.1 form so callers keep the
  loop optimizations, and shape compare for extension 2.
- *Files.* `makoto/std`, its inventory and the embedded library build. Start
  from `std/drafts/l12`.
- *Trusted base.* Checked source adds no trust. If transitivity needs a new
  proof rule, that rule needs its own profile identity and the full
  procedure below. Try the recursive lemma first.
- *Tests.* Positive and negative examples per function, a build with Lean
  hidden, and differential tests against Rust slice order.
- *Risk.* Medium, mostly in the transitivity proof.

### 4. Borrowed slices of slices

**Unlocks** b directly, and c and d without copying every ID.

- *Design.* Allow `&[&[u8]]` as an outermost parameter type, read-only at
  first. Permit `ids[i].len()`, `ids[i][j]` and lending `&ids[i]` for one
  call. Model it as `Seq<Seq<u8>>`. Nothing can be stored or returned, so
  lifetimes stay out of the language. In inline Rust it is the native type.
  In C it is an array of descriptors, which Rust must build because the
  layout of `&[u8]` is not guaranteed.
- *Files.* `makoto-syntax`, `makoto-front` (`types.rs`, `items.rs`,
  `loans.rs`), `makoto-core/src/ty.rs`, `makoto-validate`, Shimenawa,
  `ukehi` (`symex.rs`, `render.rs`), `makoto-interp`, `makoto-cgen`.
- *Trusted base.* **Yes.** It changes goal translation and the
  interpreter, and probably the lowering of nested reads.
- *Tests.* All of the procedure below, borrow-check rejections, and
  layout tests with empty inner and outer slices.
- *Risk.* High. "All IDs are ordered" quantifies over nested sequences,
  which is where the prover is weakest. Prefer bytes and offsets until
  copying them is measured as the bottleneck.

### 5. `emit-rust` and owned results

**Unlocks** safer bindings for every C export, and i in particular.

- *Design.* Implement §11.9 as written: `#[repr(C)]` mirrors, safe wrappers
  over slices, conversion of result enums, and a drop function for each
  owned result. Fix the possible `&[Vec<u8>]` hole first.
- *Files.* `makotoc/src/main.rs`, a new emitter beside `rust_inline.rs`,
  `emit.rs` (`refuse_export`, `library_header`), `drop_glue.rs`.
- *Tests.* Extend `makotoc/tests/services_export.rs`, with sanitizer runs
  over allocation and release.
- *Risk.* Low for bindings, medium for ownership.

### 6. CRC32C recognition

**Unlocks** the rest of h.

- *Design.* `crc_loop.rs` recognizes one loop, a reflected CRC64/XZ reduction
  with a 16-entry table, and checks every table entry. Add the same symbolic
  check for the reflected Castagnoli polynomial at 32 bits, with ARMv8 and
  SSE4.2 instructions behind target tests and the source loop otherwise.
- *Tests.* Published vectors, every length through 64, unaligned starts, and
  altered tables that must not match.
- *Risk.* Low.

### 7. Host callbacks with contracts

A host function used as an `extern` parameter would let Makoto drive a
storage iterator. Its contract could not be checked, so it adds an
assumption to every caller, and unwinding or re-entry through C needs
rules. Step functions over `&mut` state already cover the known cases.
Leave this until one is found that they cannot.

### Qualifying a change to the trusted base

From `makoto/AGENTS.md`. Run the parts that match the change:

- **Goal translation or proof rules.** The seven acceptance fixtures,
  `libraries/norito` at its pinned revisions, and
  `cargo test --release --locked --offline -p kamotsu --test native_proofs signed_norito -- --ignored`.
  Compare coverage by obligation ID, because a higher total can hide one
  that reopened.
- **Lowering.** `cargo test --locked --offline -p kamotsu --lib native_proof::lower::tests`
  and `bash formal/lean/audit/NativeProof/check.sh`.
- **Loops.** `python3 -B formal/lean/audit/NativeProof/loop_execution.py`.
- **Embedded checker.** `python3 formal/lean/audit/NativeProof/core_witness.py --candidate-core`,
  a review of its mutations, then a new `AUDITED_CORE_DIGEST`.
- **Statement printer.** `statement_syntax.py --controls` and
  `statement_carriers.py --mutations`.
- **A new interpretation.** Its own profile identity, a supported goal, a
  false goal, malformed evidence, and a build and verify round trip with
  Lean hidden.

## 7. Before writing a loop in Makoto

Code generation:

1. Keep a package in 0.1 form if its loops matter. Put `i128`, tuples,
   payload enums, `break` and subslices in a separate package.
2. Guard an output cursor with `>=`, not `==`.
3. Prefer `while i < n` with a single comparison and one `usize` cursor.
   Compute `n` as the smaller length first.
4. Move an inner copy or scan into a helper that takes its offsets by value,
   so that index hoisting applies. A loop that contains another `while` is
   never hoisted itself.
5. Check capacity once before a batch of writes, not at each byte.
6. Do not expect `memcmp` for ranges inside a buffer. Pass whole slices to
   the comparison, or measure. **Milestone 53** confirmed this for the
   compiler that it used.
7. Run `kamotsu build --explain-performance` on ARM64 macOS. It reports
   copies, vectorization and stack use. Look for `udiv` in the assembly of
   any loop that should not divide.

Boundary:

8. Make exported functions total. Check inputs and return a status instead
   of using `requires`, since nothing checks it at the boundary.
9. For inline Rust, leave out ghost statements and non-byte slices, then
   confirm the symbol appears in `rust_inline`.
10. Make a C call cover a whole page or batch.

Proof and language (`makoto/libraries/AGENTS.md`, "What the checker accepts"):

11. A call that takes `&mut` must be a statement or a complete right-hand
    side (`E0655`). It cannot be the scrutinee of a `match`.
12. Prefer free functions over slices to methods on `&mut self`. Facts about
    a `Vec` field after a call often stay open.
13. Avoid products of two variables and nested quantifiers.
14. Give each public function a contract with one positive and one negative
    example.
15. Set `KAMOTSU_EVIDENCE_CACHE=off` when qualifying, and use one immutable
    compiler for the whole sequence.

## 8. Which whole algorithm to port first

**Milestone 53** ported this unit. The parser is expressible in 0.1 form and
passes the native prover, first with 1,535 obligations and now with 1,002.
Status codes keep the order of the checks. Hashing does cost more than the
walk, as inferred below. The parser is 1–22% of a complete decode. The key
comparison was the cost that was expected here. It is now a byte loop that
the compiler turns into `memcmp`, and the parser is slower than Rust in 18
of 23 cases, by at most 8% in the implementer's campaign and 11% in the
independent check (`leaf1`, whose ratio varies with the executable).
`kasumi-store` now has the build step and feature gate. The
text below is the original recommendation.

**Page validation in `kasumi-store`.** The part of
[`Page::decode`](../crates/kasumi-store/src/ordered_pages.rs) after the hash
check reads the header, walks up to 128 entries, checks lengths and tags,
enforces strict key order, sums the aggregates with overflow checks, and
fills an array of offsets.

- It is a complete parser on a production path. Every page that is not in the
  page cache goes through it, and so does every page an edit loads.
- The input is one byte slice. The output is a `u32` array and two `u64`
  sums. Nothing has to be copied or converted for the boundary.
- One C call covers up to 32 KiB, so the call cost is negligible.
- Everything fits 0.1, so all loop optimizations stay on.
- Its contract is useful to state: accepted offsets are increasing, in
  bounds and leave no trailing bytes.

Keep SHA-256, allocation and error text in Rust. Return a status code that
Rust maps to the existing messages, and preserve the order of the checks.

The known risk is key comparison. Adjacent keys in a page often share long
prefixes, and §4 shows a byte loop losing to `memcmp` there. Hashing the
page probably costs more than the whole walk **[inferred]**, which would
hide the difference. Measure validation both alone and with the hash.
`lower_bound` and `child_index` in the same file are dominated by that
comparison. Port them after the range-order part of extension 2.

`kasumi-store` has no Makoto build step today. The first port there must add
the C build and feature gate that
[`kasumi-query`](../crates/kasumi-query/build.rs) already has.

Next candidates, also without compiler work:

1. [`learned.rs`](../crates/kasumi-query/src/learned.rs): fit, predict and
   window merging. Integer arrays only, in a crate already set up.
2. [`prefix.rs`](../crates/kasumi-frozen-run/src/prefix.rs): the
   prefix-compressed block codec. Self-contained, but used only by
   `kasumi-live-node`. Ported in
   [milestone 63](makoto-port-inventory.md#milestone-63-frozen-run-blocks) with the block
   search and without compiler work.
3. The top-k selection in `group_counts.rs`, over integer keys.
