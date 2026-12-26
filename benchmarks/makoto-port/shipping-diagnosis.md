# Shipping-profile shortfalls: causes and fixes

Diagnosis of 2026-12-23. Every ratio is Rust time divided by Makoto time, so
above 1 means that Makoto is faster. "Shipping" is the workspace release
profile (thin LTO, one codegen unit). "Established" has LTO off and 16 codegen
units.

The harness and the binding of `windows` were changed afterwards on the same
day. The [new runs](README.md#shipping-profile) replace the campaign numbers
of the cases below. They also show why lookups took twice as long in
shipping: without LTO the branch predictor learned the repeated probes.

## Answer

The C call boundary explains two of the twelve named cases and about two
thirds of a third. In seven of the other nine, the shortfall is not slower
Makoto code. Inlining the kernels is not a general fix: it repairs small
tables and makes medium ones two to three times slower than Rust.

| Case | Campaign | Package, entry, route | Cause | Call boundary? |
| --- | ---: | --- | --- | --- |
| `learned_predict_1_miss` | 0.859 | `field`, `predict`, C | Rust is inlined into its caller, Makoto is a call | yes |
| `learned_predict_1_range` | 0.869 | `field`, `predict`, C | same | yes |
| `learned_predict_2_point` | 0.927 | `field`, `predict`, C | the call, then the kernel's own two-leaf path | about two thirds |
| `learned_windows_0` | 0.732 | `field`, `windows`, C | the handwritten binding: a zeroed buffer and an iterator struct for an empty list | no |
| `learned_windows_1` | 0.765 | `field`, `windows`, C | the same binding; the kernel alone is 1.60 | mostly not |
| `merge_cost` | 0.970 | `model`, `merge_cost`, inline Rust | the benchmark's Rust closure leaves out a saturation; 1.000 against the real reference | no |
| `word_query_overlap15` | 0.917 | `words`, `pair`, inline Rust | the median mixes core types: 1.05 on performance cores, 0.90 on efficiency cores | no |
| `eligibility_query_mixed` | 0.963 | `posting`, inline Rust | sampling noise: 0.994 in 17 more processes | no |
| `range_query_dense` | 0.965 | `posting`, inline Rust | the benchmark's two timing closures differ by 3% whichever implementation they run | no |
| `range_rows_query_dense` | 0.966 | `posting`, inline Rust | same | no |
| `range_limit_query_dense` | 0.965 | `posting`, inline Rust | same | no |
| `range_values_query_mixed` | 0.964 | `posting`, inline Rust | same | no |

## Method

Apple M2 Ultra, 16 performance and 8 efficiency cores, load average 120–437
throughout. Paired thread CPU time, alternating order, four warm-up and thirty
measured pairs per process. Tables give the median over processes, using pairs
that stayed on performance cores.

Campaign numbers are read from `shipping-profile.txt`, `results.txt`,
`learned-shipping.txt` and `learned-established.txt`. Everything else was
measured for this diagnosis, unless a source is named. These are diagnostic
runs and not a seven-process campaign.

The kernel experiments use a small crate with the unmodified `field.c`, the
unmodified binding and the project's harness, extended to record the core type
of every batch. For the present code it agrees with the campaign:

| Case | Campaign | Small crate |
| --- | ---: | ---: |
| `predict_1_miss` | 0.860 | 0.857 |
| `predict_1_range` | 0.868 | 0.839 |
| `predict_2_point` | 0.927 | 0.873 |
| `windows_0` | 0.732 | 0.734 |
| `windows_1` | 0.765 | 0.765 |

## Milestone 54 kernels

Five parallel processes, load 346–376. All columns are against the Rust
reference as the compiler inlines it.

| Case | C today | The same Rust, never inlined | Inline emission | Best binding tried |
| --- | ---: | ---: | ---: | --- |
| `predict_1_point` | 0.977 | 0.848 | 1.083 | 1.080, up to two leaves inline |
| `predict_1_range` | 0.839 | 0.634 | 1.052 | 1.373, one-leaf answer inline |
| `predict_1_miss` | 0.857 | 0.851 | 1.018 | 1.395, one-leaf answer inline |
| `predict_2_point` | 0.873 | 0.852 | 0.957 | 0.992, up to two leaves inline |
| `windows_0` | 0.734 | 0.342 | 0.739 | 1.056, return before the call when empty |
| `windows_1` | 0.765 | 0.468 | 0.812 | none above Rust |
| `windows_4` | 1.120 | 0.811 | 1.118 | the present one |
| `windows_16` | 3.722 | 0.961 | 3.313 | the present one |

"Inline emission" is what the inline-Rust emitter would write for the checked
source, written by hand. "Never inlined" is the control: what a call costs the
Rust side.

**`predict`.** The timing loop calls the C function, which returns both words in
`x0`, and unpacks the result. Rust's one-leaf path is two compares inside the
loop. A Rust version that is never inlined loses as much as C does, or more.
Inlined, the Makoto code is above Rust with one leaf and 0.957 with two.

**Inlining all of `predict` would be a mistake.** A second run varied the leaf
count (five parallel processes, load 361–437; ranges cover point, range and miss
lookups):

| Leaves | C | Inline emission | Inline up to 8, then C | Inline up to 16, then C |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 0.79–0.98 | 1.02–1.08 | 0.83–1.05 | 0.99–1.06 |
| 2 | 0.90–0.96 | 0.98–1.07 | 0.89–1.00 | 0.89–0.98 |
| 3 | 0.90–1.10 | 1.17–1.51 | 0.49–0.73 | 1.23–1.63 |
| 5 | 1.05–1.63 | 1.45–2.05 | 0.87–0.99 | 1.50–2.23 |
| 8 | 1.35–2.43 | 1.78–3.03 | 1.19–1.42 | 1.85–3.03 |
| 12 | 1.28–1.95 | 0.35–0.53 | 1.25–1.87 | 0.35–0.54 |
| 16 | 1.58–2.56 | 0.44–0.70 | 1.56–2.43 | 0.44–0.70 |
| 20 | 1.92–3.15 | 0.54–0.89 | 1.87–3.04 | 1.88–3.01 |
| 32 | 2.94–4.95 | 0.84–1.46 | 2.87–4.91 | 2.92–4.92 |
| 64 | 5.66–10.37 | 1.68–3.07 | 5.67–10.15 | 5.65–10.13 |

Above eight leaves the source searches all 64 slots. Clang's grouped C does that
in 4 to 5 ns, the inline loops in about 16 ns. The dispatch with a bound of
eight shows a second risk: the same inline code, compiled where the length is
known to be small, became two to three times slower at three leaves.

**`windows`.** Inlining changes little (0.734 to 0.739 and 0.765 to 0.812), and
the kernel without the iterator is 1.6 times as fast as Rust. The time goes to
the binding: it zeroes 16 words, has the kernel fill them, moves them into the
iterator and keeps the iterator in memory. The Rust reference walks the field in
place. Six other bindings were tried. A modified kernel that writes the
complete list of windows, main interval included, gave 0.53, 0.62 and 0.95 with
zero, one and four exceptions. Returning before the call when there are none fixes the
empty case and costs `windows_4` about 5%.

**`merge_cost`.** Already inline Rust. The benchmark compares it with a closure
that omits the saturating step of the checked function and of the Rust
reference. Against the reference it is 1.000 (0.996–1.001 in five processes,
load 122–174).

**Size of the effect.** A query calls `predict` once for each conjunct on a
learned field and `windows` once. The differences are 0.03–0.3 ns and 0.9–1.2 ns
per query. Complete learned queries were 1.001–1.137 in the campaign.

## Range queries

No C is involved. Both sides run the same function, and a thread-local byte
picks the implementation. Every grouped range query is about 3% slow in
shipping whichever decision is switched, while the ungrouped `candidates` query
is 1.000.

The control patches that byte in private copies of the campaign's own binary.
Nine processes each, load 411–417, median over 30 grouped cases:

| First closure runs | Second closure runs | Second / first |
| --- | --- | ---: |
| Makoto (as shipped) | Rust | 0.97 |
| Makoto | Makoto | 0.97 |
| Rust | Rust | 0.97 |
| Rust | Makoto | 0.97 |

The 3% belongs to the closure and not to Makoto. The two closures are the same
instruction sequence apart from register allocation and one spill. Moving the
stack by 0–112 bytes (32 processes) does not change the ratio.

## Word queries

`word_query_overlap15` runs inline Rust. In the campaign four of seven shipping
processes had the timing of an efficiency core and gave 0.902–0.917. The other
three gave 1.051–1.056. None of the established runs looks like an efficiency
core. The median of 0.917 describes the scheduler.
Three more processes of the same binary gave 1.031 and 1.065 at 12 µs and 0.908 at
38 µs. One restricted to background priority, which macOS runs on efficiency
cores, gave 0.920.

There is a real difference below it. The emitted comparison takes the second
word of both IDs as arguments, so the binding loads the candidate's second word
on every probe. The checked source and the Rust code load it only when the
first words tie. A small crate with the same `imbl` set, IDs, comparison type
and generated file reproduces the campaign and confirms the cause. Fifteen
processes, load 392–396:

| Lookup | Campaign | Tail always loaded (as shipped) | Tail loaded on a tie | Rust against itself |
| --- | ---: | ---: | ---: | ---: |
| `overlap9` | 0.908 | 0.926 | 1.001 | 1.000 |
| `overlap15` | 0.890 | 0.916 | 1.017 | 1.000 |
| `pair16` | 0.895 | 0.880 | 1.003 | 1.006 |
| `mixed15` | 0.978 | 0.990 | 1.009 | 1.002 |
| `short8` | 1.000 | 1.030 | 1.001 | 1.003 |

On efficiency cores the shipped form gives 0.90–0.91 for the first three, which
matches the slow processes of the complete query.

## The 678 cases below 0.90

4,150 cases were timed. 678 are below 0.90 in shipping and 715 in the
established profile, so the group as a whole is not a shipping regression.

| Count | Group | Cause |
| ---: | --- | --- |
| 625 | separate `c` rows | the C call: a median of 0.52 ns more than the inline form of the same function. These exports exist only in tests. 596 are below 0.90 in the established profile too. Of the 621 with an inline form, that form has a median of 1.000 and 11 are below 0.90 |
| 24 | `fresh_old_*` | an old source form kept for comparison |
| 5 | `request_keys_*` | four call a helper that the emitter marks `#[inline(never)]`; `none` was not examined |
| 4 | `request_plan_*`, `request_only_plan_*` | about 0.23 ns, consistent with one more taken branch in the run-time selector |
| 4 | `winner_{hit,miss,stop,mixed}` | the entry that accepts every input has an extra guard; production uses the checked counter |
| 4 | `row_net_*` | an extra guard for states that cannot occur |
| 2 | `fresh_new_2_mixed`, `fresh_new_4_mixed` | the batched form does not pay for two or four items |
| 2 | `tally_step_*` | a range check on the slot |
| 2 | `word_lookup_*` | the second word loaded early, as above |
| 1 | `winner_active_miss` (0.722) | benchmark artifact: both loops are the same instructions at two addresses |
| 1 | `range_visit_below` (0.413) | benchmark artifact: equal instruction counts, but the Makoto loop takes 0.39 or 1.04 ns depending on the process |
| 1 | `first_unequal` | a mismatch in the first byte, where comparing whole words does not help |
| 1 | `field_fixed` | compared with a specialised Rust variant, not the reference |
| 1 | `inclusive` | a conditional select against a well-predicted branch |
| 1 | `valid_step_short` (0.849) | not examined; 0.959 in the established profile |

By count, the call boundary explains 625 of 678. None of those 625 runs in
production.

## Where production code calls C

| Function | Signature | Shipping result |
| --- | --- | --- |
| `field::fit` | `&mut Field`, two words, returns `[u32; 3]` | not among the shortfalls |
| `field::predict` | `&Field`, two words, returns `[u32; 2]` | above |
| `field::windows` | `&Field`, four words, `&mut [u32; 16]`, returns `[u32; 2]` | above |
| `decimal::limits` | `&[u8]`, returns `u32` | decimal parsing is 1.04–1.25 |
| `page::header` | `&[u8]`, `&[u8; 16]`, `u8`, returns `u32` | parser 0.581–1.040, decode 0.954–1.007, both read from `pages.md` |
| `page::entries` | `&[u8]`, three scalars, `&mut [u32]`, returns `u32`; has a `requires` | as above |

Every other generated C function is reached only from tests.

## Recommendation

1. **Load the second word only on a tie.** This is the one compiler change with a
   measured gain: 0.88–0.93 becomes 1.00–1.02. In
   `crates/makoto-cgen/src/scalar_order.rs`, let the optional-tail form
   (`emit_optional_tail`) take the right-hand tail as a closure and branch on the
   first comparison. The present form avoids a branch on purpose, for ties that
   are hard to predict, so keep it available and measure the mixed-tie
   kernels before replacing it. The binding could instead call the generated
   word order twice, but the tie rule would then be handwritten.
2. **Fix the benchmark** before chasing complete-query differences under 5%; see
   below.
3. **Leave `field::predict` in C.** If one-leaf fields turn out to matter, answer up to
   two leaves inline and call C otherwise. That gave 1.05, 0.92 and 0.99 for the
   three named cases, at worst 0.847 (`predict_3_range`, 0.893 today). The gain
   is at most 0.3 ns per call.
4. **`field::windows`:** return before the call when the field has no exceptions. One
   condition in the binding, `windows_0` from 0.734 to 1.056.
5. **Do not justify typed slices in inline Rust with these cases.** The case for
   them is the page decoder and loops such as the two-input merge in the compiler
   notes. Measure hand-written inline versions of `page::header` and
   `page::entries` first, at several page sizes, as the leaf counts above show
   that the winner can change with size.

## What the emitter would need

If the page decoder justifies it, the inline emitter
(`crates/makoto-cgen/src/rust_inline.rs`) lacks these items. In order of use:

| Item | Needed by | Obligation |
| --- | --- | --- |
| `&[T]`, `&[T; N]` for integers and `bool` | page decoder, `field` | checked indexing `v[i]`. C reduces an array index modulo `N`; the proof makes both the same, but if it failed, C would read another element and Rust would panic |
| `&mut [T]`, `&mut [T; N]` and element stores | `entries`, `windows`, `fit` | evaluate index and value before the store, in Core's order; no panic may come between two stores that Core completes together |
| a total wrapper for an entry with `requires` | `entries` | the wrapper tests the bounds; the emitter keeps refusing the entry itself |
| labelled `break` and `continue`, early `return` from a loop | page decoder, `field` helpers | same block order as Core |
| calls without a result, ghost and proof statements | `field` helpers | skip only what Core has already erased |
| `[T; N]` results | the three `field` entries | returned by value, fully initialised |
| `&T` and `&mut T` for a `#[repr(C)]` struct of scalars and scalar arrays, with field reads and stores | `field` | declared field order and types; print the struct or a layout assertion |
| reborrows of one array field | `field` | two live `&mut` reborrows must name different fields |
| wrapping arithmetic | `field` costs | `wrapping_*` wherever Core wraps |

A function whose loan separation was proved as an obligation must be refused,
because Rust's borrow checker cannot see that proof. Private helpers with a
`requires` are safe only if every caller comes from the same proved package.
Definitions accepted today must come out byte for byte the same. The choice
between C and inline Rust belongs to each function, by measurement.

Packages that could move: `page` (two functions), `field` (three, of which none
should move as a whole on today's numbers), `decimal::limits` (parameter types
already supported and already above Rust; why it is not emitted inline was not
checked).

## Cross-language LTO

It works under three conditions. Clang and LLD must match rustc's LLVM
(Homebrew 22 here), rustc needs a linker wrapper, and Clang's `ccidx` target
feature must be off, because LLVM otherwise refuses to inline C into Rust. Five
parallel processes, load 365–405, default import limits:

| Case | C | With cross-language LTO | Inline emission |
| --- | ---: | ---: | ---: |
| `predict_1_miss` | 0.857 | 0.859 | 1.018 |
| `predict_1_range` | 0.839 | 0.841 | 1.052 |
| `predict_2_point` | 0.873 | 0.873 | 0.957 |
| `windows_0` | 0.734 | 0.771 | 0.739 |
| `windows_1` | 0.765 | 0.933 | 0.812 |
| `predict_64_point` | 10.66 | 10.24 | 3.14 |

`windows` is inlined and `predict` is not. It adds a toolchain requirement to
every release build and does not repair the cases that the call explains. A
build with raised import limits was made and not measured with these loops.

## Benchmark method

- Record the core type of every batch and report performance and efficiency
  cores separately. On an efficiency core the same code takes 1.9 to 3 times as
  long, and its ratio can differ by 0.15.
- Before attributing a complete-query difference under 5% to an implementation,
  time each implementation against itself in the same binary.
- Compare with `reference.rs`, never with a closure written for the benchmark.

`summarize.py --shipping [REGEX]` prints both profiles side by side. The old
files hold no core type, so it counts runs above 1.6 times the fastest as slow.

## Not explained

- Why one of two almost identical timing closures is 3% slower in the range
  queries, by about 25 ns for each result group.
- Why `word_lookup_*` takes about twice as long in shipping as in the
  established profile, for Makoto and Rust alike.
- `windows_1`: the binding costs the time, but no binding tried beats Rust.
- `valid_step_short` and `request_keys_none`.
- The page decoder in shipping. Its numbers were read, not investigated.

## Not done

- The tail change was measured on lookups, not in a complete query.
- No seven-process campaign was run.
