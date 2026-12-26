# Index guards, second review: what changed since your first answer

You reviewed our value-range analysis for bounds-check elimination in the Makoto compiler, our own compiler for a verified language.
Your answer is `/Users/mtakemiya/dev/kasumi/docs/makoto-port-questions/2026-12-25-index-guards-answer.md`. Your two findings (postponed
copies, callback targets) are fixed, each with a regression test. Please review what changed since then. Please do not edit anything.
As before, the most useful answer is a small Makoto program for our regression tests on which the analysis would draw a wrong conclusion.

- Please read only these three files, which are complete for this question: `linear_bounds.rs` (integer inequalities), `dominated_bounds.rs`
  (the analysis) and `DESIGN.md` in `/Users/mtakemiya/dev/kasumi/target/makoto-port/guards/review2`.
- Core is defined in `/Users/mtakemiya/dev/makoto/crates/makoto-core/src`, if a definition is needed.

What is new
1. `analyze` makes up to five attempts. In each one a private function asks for relations (`wishes`), every caller proves or refuses them,
   and what all callers proved becomes `known`. Later attempts keep `known`, skip `refused`, and look only at functions that still have open
   checks or that call a function with wishes. The proved subscripts of all attempts are united (`bounds.sites`), and so are the loop
   entry tests (`bounds.entries`).
2. `entry_test`: tries the largest limits first, up to six steps, then drops limits that are not needed (`inside`).
3. `result`: paths of a followed callee that return the same value are joined.
4. `divide`: `quotient <= dividend - 1` for a divisor above 1 and a positive dividend, and a fresh remainder when the divisor is too large
   for a coefficient.
5. `follows`: the open goal with the fewest terms first; goals with a negative largest value are dropped; a goal with the same terms and a
   smaller constant than an earlier one is dropped; `false` when the work is used up.
6. `floor` in `linear_bounds.rs` names goals over older atoms by putting the end of the range for each later atom.
7. In `repeat`, relations for the callers are tried only if they do not make the first iteration unreachable.

Questions
A. Is the union over attempts right? In particular: a function that an attempt skips (nothing open, no callee with wishes), a callee whose
   caller gave up (`run` returned `None`), a call that the analysis found unreachable, and a function that is never called.
B. Can any answer "yes" of `follows` be wrong after the changes in 5? We believe that order and pruning can only turn a yes into a no.
C. Are the limits of `entry_test` true at the place where the C tests them (directly before the loop, in the caller's own values), and are all relations that the
   proof of `sites` used either implied by the test, by the facts at the entry of the loop, or preserved by every iteration?
D. Is there any place where `None` from arithmetic beyond the representation (`Option<Linear>`) is taken for "this path cannot occur"?
E. Anything else in the current files that is not a consequence of the facts.

Rank your findings by severity, and say for each whether you verified it against the source or infer it.
