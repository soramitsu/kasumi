# Index guards: is this analysis sound?

Please review the correctness of a proposed optimization in the Makoto compiler, our own compiler for a verified language.
It is a value-range analysis for bounds-check elimination, like the ones in LLVM or HotSpot. Please do not edit anything. The
question is whether every inference step is a logical consequence of the facts, so that the optimized program always computes
the same result as the original one. The most useful answer is a small Makoto program for our regression tests on which the
analysis would draw a wrong conclusion.

Background
- Release C reduces every subscript into range: `i < len ? i : i % len` (`crates/makoto-cgen/src/emit.rs`, `BoundsCheck`), and
  clamps the ends of a `RangeCheck` (`emit_02.rs`). The proofs of the package are not allowed to remove these guards. The result
  of the release has to be bit-for-bit the same for every input, also for inputs that violate `requires`, for overlapping
  slices, and for references that alias slice elements.
- The proposal removes a guard only if an analysis of the checked Core program shows `index < length` on every path.
- Design: `/Users/mtakemiya/dev/kasumi/target/makoto-port/guards/DESIGN.md`.
- Code: `/Users/mtakemiya/dev/kasumi/target/makoto-port/guards/review/linear_bounds.rs` (inequalities) and `dominated_bounds.rs`
  (analysis). Complete patch: `/Users/mtakemiya/dev/kasumi/target/makoto-port/guards/wip-06-before-first-run.patch`.
  Core is defined in `/Users/mtakemiya/dev/makoto/crates/makoto-core/src`, the emitter in `crates/makoto-cgen/src`.

Questions
1. Semantics. The analysis models the RELEASE meaning of Core: wrapping `+ - *`, truncating casts, unsigned division and
   remainder by zero giving zero, masked shift counts, signed values in unsigned carriers, `Unreachable` returning zero, the last
   `switch` arm entered without a test. Is any operation in `binary`, `rvalue`, `check`, `statement` modelled differently from
   what `emit.rs`, `emit_02.rs`, `integer.rs` and the loop kernels emit in release mode?
2. Stability. Lengths are assumed stable because each C function copies the descriptor of a `Ref`/`RefMut` slice at entry. Scalars
   and fields behind references are forgotten at every store through a reference, every store through a projection other than a
   field, and every call. Is there a statement or an emitter path (routes, reuse slots, project variants, folds, `Spawn`,
   `WithLock`, `Drop`, vacate/own) that changes a slot, a length or a referent without the analysis noticing?
3. Loops. Relations are kept if they hold at the entry and if `preserved` finds the largest subset that every iteration preserves
   together, starting from the entry facts plus all relations. Is the induction right for `break`, `continue`, nested loops,
   returns inside, and for relations over atoms older than the loop?
4. Private functions. `wishes` become entry facts only if every call site proves them (`analyze`, `call`, `refuse`). Can a private
   function be entered in release C or generated inline Rust in a way that is not one of these call sites? Tests that call
   `mk_fnN` directly from C are known.
5. `join`, `merged`, `tidy` (elimination of atoms that no slot mentions) and `entry_test` (a second loop version behind
   `length <= constant`): is any step not a consequence of the facts?
6. `follows`, `reduced`, `without`, `limit` in `linear_bounds.rs`: any overflow or rounding that turns a false goal into yes?

Rank your findings by severity, and say for each whether you verified it against the source or infer it.
