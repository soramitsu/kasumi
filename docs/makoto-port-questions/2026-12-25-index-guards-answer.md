**I would not approve the optimization as written.** I found two failures of the analysis assumptions. One involves deferred copies in release C. The other involves private-function entry facts and can produce an incorrect `RangeCheck` elimination in checked Core.

The arithmetic solver and the loop induction look substantially better. I found no independent unsoundness in either.

I reviewed the supplied patch and source without editing anything. I also ran two reduced C experiments entirely in memory. I did not build or execute the patched Makoto compiler.

## Findings ranked by severity

| Severity | Finding | Evidence |
|---|---|---|
| High | A slice load can change an aliased scalar without invalidating its facts | Source verified, reduced C reproduced |
| High | Callback-only callers can escape private-function entry analysis | Source verified, incorrect range result reproduced in reduced C, frontend reachability uncertain |
| High | Existing `restrict` emission conflicts with the requested aliasing guarantee | Source verified, independent of this patch |
| Low | Literal-zero elimination bypasses the proposed proof and differential instrumentation | Source verified, algebraically safe |

### 1. High — A `Load` can invalidate a reference fact

This is the first regression I would add. Extend the existing `CODEC` fixture in [emission_tests/crc.rs](../makoto/crates/makoto-cgen/src/emission_tests/crc.rs#L18), retaining its existing `sum`, `move_suffix` and CRC table.

```rust
fn observe(out: &[u8], k: &u8) -> u64 {
    let before = k;
    let byte = out[3];

    if before != k {
        return byte as u64;
    }

    sum(&out, 0, 0)
}

pub fn probe(out: &mut [u8], src: &[u8], k: &u8) -> u64 {
    if out.len() < 4 || src.len() == 0 {
        return 0;
    }

    move_suffix(&mut out, &src, 1);
    observe(&out, &k)
}
```

Use the 0.1 emission path. Call the public `probe` from C with these arguments.

- `out = [0, 0, 0, 0]`
- `src = [7]`, disjoint from `out`
- `k` pointing to the fourth byte of `out`

Every subscript is valid.

**What the analysis concludes**

[dominated_bounds.rs:538–562](target/makoto-port/guards/review/dominated_bounds.rs#L538) caches the value behind `k`. The indexed `Load` returns an unknown value without invalidating that cache. Consequently, `before` and the second read of `k` have the same linear expression.

At [lines 715–736](target/makoto-port/guards/review/dominated_bounds.rs#L715), their difference is zero, so the comparison becomes `Known(false)`. The true branch is discarded.

**What release C can actually do**

The existing CRC optimization recognizes the copy producer and propagates the checksum consumer through `observe`. Its route selection checks distinct Core roots, which does not exclude the foreign alias in this example.

| Operation | `before` | `*k` |
|---|---:|---:|
| `move_suffix` defers its copy | — | 0 |
| Read `k` | 0 | 0 |
| Load `out[3]` commits the pending copy | 0 | 7 |
| Evaluate `before != k` | 0 | 7 |

The comparison is **true**.

The relevant source is [copy_crc.rs:48–84](../makoto/crates/makoto-cgen/src/copy_crc.rs#L48), [copy_crc.rs:205–256](../makoto/crates/makoto-cgen/src/copy_crc.rs#L205), [emit.rs:1492–1543](../makoto/crates/makoto-cgen/src/emit.rs#L1492), and [copy_crc.c:9–42](../makoto/crates/makoto-cgen/src/copy_crc.c#L9).

In particular, the emitter inserts `mk_observe_byte` immediately before the indexed load. That helper can execute `memcpy`.

I ran a reduced C reproduction using the repository's actual pending-copy helpers at `-O3`. It returned:

```text
deferred = 7, eager = 0
```

The patch computes one set of dominated sites per function and shares it across its emitted variants, including the loan route ([patch:3193–3208](target/makoto-port/guards/wip-06-before-first-run.patch#L3193)).

This is a concrete false inference. The example demonstrates incorrect path elimination inside the analysis. I have not demonstrated a patched-versus-baseline output difference for this particular program, since the patch leaves the comparison itself in the emitted C.

**Recommendation:** Model pending-copy materialization as a memory write wherever it can happen, including in `written` for loops and in followed callees. The conservative alternative is to exclude affected routes and their dependent summaries from the optimization.

Simply making the existing copy eager would change the baseline behavior the user requires preserving.

### 2. High — `relevant` skips callback refusals

There is a discrepancy between the call graph and the analysis traversal.

- [call_order:1876–1897](target/makoto-port/guards/review/dominated_bounds.rs#L1876) includes `Call`, `Spawn` and `WithLock`.
- [relevant:1926–1938](target/makoto-port/guards/review/dominated_bounds.rs#L1926) recognizes checks and ordinary calls with wishes. It ignores `Spawn` and `WithLock`.
- [analyze:2059–2061](target/makoto-port/guards/review/dominated_bounds.rs#L2059) skips irrelevant functions entirely.
- Consequently, neither the normal `refuse` logic nor the bailout scan necessarily sees their callbacks.

Consider this private function.

```rust
fn length(p: &[u8]) -> usize {
    p.len()
}

fn worker(n: usize) -> usize {
    let a: [u8; 3] = [0; 3];
    length(&a[n..1])
}
```

Construct a checked Core test with two different callers of the same `worker` function ID.

1. An ordinary caller invokes `worker(0)`.
2. A separate caller contains a `Spawn` targeting `worker` with argument `2`, with no other checks or calls requiring wishes.

The requested entry relation is `n <= 1`. The ordinary caller establishes it. The callback-only caller can be skipped. `worker` is then eligible to receive the relation as an entry fact.

For `n = 2`, both source endpoints are within the three-element array. The original release clamp makes the range `1..1`. Removing it leaves `2..1`.

[emit_02.rs:42–43](../makoto/crates/makoto-cgen/src/emit_02.rs#L42) constructs the descriptor length using unsigned `hi - lo`.

I reproduced the resulting arithmetic in reduced C.

| Argument | Original clamp | Removed clamp |
|---|---:|---:|
| `0` | 1 | 1 |
| `2` | 0 | 18446744073709551615 |

This example only reads the descriptor length.

**Reachability qualification:** The Core validator checks callback arguments and signatures in [validate.rs:4100–4219](../makoto/crates/makoto-validate/src/validate.rs#L4100). I found no requirement that callback targets have no ordinary callers. However, the current frontend normally creates fresh lifted closure functions in [conc.rs:194–224](../makoto/crates/makoto-front/src/conc.rs#L194). I have not established that ordinary Makoto source can produce this mixed-target graph.

This is therefore a finding against the stated checked-Core guarantee. The regression should initially be constructed at the Core level.

**Recommendation:** Collect every `Spawn` and `WithLock` target structurally during `call_order` and exclude those targets from `private`. That directly implements the design's stated rule.

### 3. High — Existing `restrict` conflicts with the aliasing requirement

This predates the patch, but matters to the requested guarantee.

[emit.rs:242–244](../makoto/crates/makoto-cgen/src/emit.rs#L242) enables `layout.restrict` for the 0.2 profile. [emit.rs:1052–1083](../makoto/crates/makoto-cgen/src/emit.rs#L1052) emits `restrict` for internal mutable references other than slices.

A public wrapper can therefore forward an aliased scalar reference and slice into a restricted internal function.

For example, consider the equivalent C operations when `k` points to the first element of `out`.

```c
*k = 1;
out[0] = 2;
return *k;
```

The restricted parameter permits compiler assumptions incompatible with that alias. This follows from [C11 §6.7.3.1, paragraph 4](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf#page=141).

I checked a reduced version with Clang at `-O3 -fno-strict-aliasing -fwrapv`. The restricted version could return the constant 1, while the unrestricted version reloaded the scalar.

Copying slice descriptors does not resolve this issue. The alias concerns the element storage itself.

### 4. Low — Literal zero bypasses proof instrumentation

[Patch lines 3226–3248](target/makoto-port/guards/wip-06-before-first-run.patch#L3226) introduce an unconditional release shortcut for a literal zero index.

It is algebraically valid because the original release reduction also produces zero, including for length zero. However, `0 < len` is false when `len == 0`.

This shortcut also survives `Emission::Checks`, and `Emission::Traps` does not instrument it.

I would document it as a separate algebraic optimization and test it separately. The proposed differential modes currently overlook that change.

## Remaining correctness questions

These conclusions are based on source inspection, conditional on correct incoming facts and complete modeling of memory effects.

| Area | Assessment |
|---|---|
| **1. Scalar release semantics** | No independent mismatch found |
| **2. Stability** | Descriptor stability looks justified. Deferred copies violate referent stability |
| **3. Loop induction** | Sound under the transfer and write-set assumptions |
| **4. Private functions** | Callback coverage gap described above |
| **5. Joins, elimination, entry tests** | No independent unsound inference found |
| **6. Linear arithmetic** | No false positive from rounding or overflow found |

### Scalar semantics

I compared `binary`, `rvalue`, `check` and `statement` against `integer.rs`, both emitters and the relevant parallel-loop kernels.

The ordinary integer rules look conservative. Exact arithmetic is retained only after establishing the type bounds in the decision pass. Unsupported signed arithmetic, wide values and difficult shift cases generally lose precision safely.

The unsigned remainder and division rules account for zero divisors. The range-check transfer applies the upper clamp before the lower clamp, matching C.

The unconditional final switch arm is modeled correctly. Treating the return from `Unreachable` as unknown is a safe weakening of the emitted zero.

I found no further definite discrepancy involving reuse slots, projected calls, folds, ordinary ownership operations or `Drop`.

### Loop induction

[repeat and preserved](target/makoto-port/guards/review/dominated_bounds.rs#L1559) have the right simultaneous-induction structure.

For the surviving conjunction \(I\), the necessary obligations are

\[
\text{entry} \implies I
\]

and

\[
I \land \text{iteration} \implies I'.
\]

The analysis rechecks surviving candidates after removing failed candidates. That is essential because one relation may have relied on another.

Fallthrough and matching `continue` edges contribute to preservation. Matching breaks and false conditions contribute to exits. Returns terminate their paths. Older atoms remain immutable snapshots, which is the correct interpretation.

Two qualifications apply.

- The twelve-round fallback can discard everything, so the result is not guaranteed to be the *largest* inductive subset.
- The induction relies on `written` identifying every relevant effect. Finding 1 breaks that premise.

### Private functions and inline Rust

Apart from the callback gap and the known direct C calls, I found no additional external entrance into an analyzed private function.

The inline Rust generator has its own helper generation and call traversal in [rust_inline.rs](../makoto/crates/makoto-cgen/src/rust_inline.rs#L111). It does not consume the patch's `Bounds` results. I found no evidence that it creates another entrance into the optimized private C implementation.

### `join`, `merged`, `tidy` and `entry_test`

The joins retain relations established for every predecessor. Fresh merged values can be interpreted separately on each incoming path.

`tidy` uses valid positive combinations when eliminating atoms. It can lose integer information. For example, projecting `a` out of `2a = b` can lose the fact that `b` is even. That is a precision loss.

The entry-test conversion of

\[
C-kx \ge 0,\qquad k>0
\]

to \(x \le \lfloor C/k\rfloor\) looks correct for the accepted constants. The resulting limits are checked together for preservation and emitted conjunctively. Its reliance on unreachable paths remains vulnerable to incorrect path pruning.

### Linear solver

I found no arithmetic counterexample in [linear_bounds.rs](target/makoto-port/guards/review/linear_bounds.rs).

The main proof step is valid. If

\[
mG=H+kF,\qquad m,k>0,
\]

then \(H\ge0\) and \(F\ge0\) establish \(G\ge0\).

`reduced` also uses the correct integer rounding. For integer \(Z\) and positive \(d\),

\[
dZ+c\ge0
\iff
Z+\left\lfloor c/d\right\rfloor\ge0.
\]

`div_euclid` implements that floor even for negative constants. The coefficient limits and checked arithmetic cause unsuccessful deductions on overflow. Saturating arithmetic in search prioritization does not establish goals.

One documentation correction is warranted. Successful proofs can use integer rounding in addition to positive linear combinations.

## Recommendation

Fix the deferred-copy transfer and structurally exclude callback targets before relying on this pass. Add both regressions above, including an assertion that the CRC route was actually selected and a Core-level test that the mixed-entry `worker` retains its range clamp.

The strongest part of the proposal is the integer entailment machinery. The material correctness problems I found are at the boundary between that machinery and the actual execution paths of emitted C.