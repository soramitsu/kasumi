# `#[clear_registers]` and the inline-Rust emitter

The report is true on the base, without 0006. D-212 says that a marked function "is never inlined". The C back end honors
it (`noinline, disable_tail_calls, zero_call_used_regs("all")`). The inline-Rust emitter did not look at the flag, so
`makotoc emit-c --release --library-json --inline-rust` returned the body as `#[inline(always)]` Rust, with no clearing at all.
Nothing reports it: the C export is still correct, and only a consumer that includes the inline definition loses the clearing.

Reproducer: `reproducer.mkt`, with `driver.rs` (`drv emit reproducer.mkt`). It calls the front end and the emitter of one
source tree and needs no proofs.

How far it reaches (base):

| Case | Inline Rust on the base |
|---|---|
| Marked public function, any form (scalar body, comparison, order, pair, slices, stream prefix, counters, …) | emitted |
| Unmarked public function that calls a marked one, directly or through other helpers | emitted, with the marked body as a local `#[inline(always)]` helper |
| Pair whose comparator is marked | the pair form is refused (`scalar_order::pair` tests the flag), then the general form inlines the comparator anyway |
| `checked_`/`overflowing_` entries for a marked saturating addition | emitted (`saturating::addend` does not test the flag) |
| Entry of 0006 on a marked public pair | emitted, because 0006 follows the existing match. 0006 neither causes nor widens the defect |

Sweep: I dumped every Core program that the `makoto-cgen` tests emit (754 programs at the time of the base run), marked each
function in turn (1,416 markings) and emitted again. All 717 inline definitions that reach the marked function were
kept. The release and checked C never lost a call of a marked function.

Who is affected today: nobody that I can find. No `.mkt` under Kasumi's `crates`, Makoto's `examples`, `libraries` or `std` uses
the attribute. p256 is described in D-212 as its first user but does not carry it yet.

## The fix, `0007-omit-cleared-functions-from-inline-rust.patch`

It leaves the definition out, for the marked function and for every function that would contain it. This needs no new decision:
`05-toolchain.md` already says that an absent key means the lowering does not support the definition, that hosts must check
for each key and keep the C export, and that effectful and recursive functions are omitted. Two tests of the flag:

- in `function`, which every body and helper goes through. A refused helper refuses its caller, as for effects;
- in `definition`, because the form for a whole slice order returns before it calls `function`.

An alternative is to keep the caller inline and let it call the C symbol of the marked function. That would need an exported symbol for private
callees and an `extern` declaration in the inline file, so I did not take it.

Checks on base + 0007: see the end of this file. The patch does not depend on 0006 and applies with it in either tree, and to
`7e00a647` (dry run).

## Results on base + 0007 (all run by me, load average 220 to 340)

- Same sweep, on the 767 programs dumped later: 1,490 markings, 767 of 767 reaching definitions left out, 0 others changed.
- Without any marking the 767 programs, 424 Makoto packages and 93 Kasumi packages give the same bytes as the base (release and checked C,
  headers, inline Rust). The packages that did not load do not load with the base either.
- `clear-each.txt`: the 27 forms of the new test, each function marked in turn (38 markings).
- `makoto-cgen` 299 passed, 0 failed, 1 ignored. `makotoc` 17 / 0 / 1. `kamotsu` `byte_loops` 1 / 0 / 0, `byte_order` 1 / 0 / 0.
  Together with 0006 and 0006a, `makoto-cgen` 305 / 0 / 1.
- The first `makoto-cgen` run had 1 failure: the new test expected a wrong marker text for one form. I corrected the test and ran the suite again.
- The new tests fail without the fix and with either condition alone (`nofix.txt`).

## Not covered

- I did not compile a host that uses the attribute, and I did not inspect machine code. The claim is about the emitted source.
- The attribute's own promise in C is unchanged and I did not test it again.
- If the owner later wants an inline caller around a marked callee, that needs a decision on how the inline file names the C symbol.
