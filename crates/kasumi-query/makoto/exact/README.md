# Exact aggregation

Enable `makoto-exact` on `kasumi-query`, `kasumi-engine` or `kasumi-server`.
The feature is independent of `makoto-decimal`. The default implementation
is Rust. [Kasumi](../../src/exact.rs) keeps the aggregate state and manages
null inputs, resource accounting and arbitrary precision.

The [Makoto 0.2 source](src/exact.mkt) operates on signed 128-bit
coefficients. The [binding](../../src/exact/makoto.rs) supplies the two
unsigned words of each two's-complement value, high word first. Scales
and shifts use the bits of signed 64-bit values. A zero status leaves all
outputs unchanged and asks Rust to take the existing fallback path.

| Operation | Behavior |
| --- | --- |
| `scaled` | Multiply by 10 raised to an exponent from 0 to 38. Reject an out-of-range exponent or a product outside signed 128-bit range. |
| `add` | Align both coefficients to the larger scale, then add with a signed overflow check. A failed alignment triggers promotion even if the operands have opposite signs. After promotion the sum stays in `BigDecimal`. |
| `compare` | Compare the aligned coefficients for minimum, maximum and ordering. Return 1, 2 or 3 for less, equal or greater. Rust compares arbitrary-precision values when alignment fails. |
| `average` | Divide by the nonzero count. A negative shift scales the divisor. A positive shift grows the quotient one place at a time until exact or at the requested scale. Round half to even and return the actual shift. The host returns no average for an empty group. |

The [source](src/exact.mkt) checks both signed limits at each step of
`scale`. The release compiler generates 39 rows of powers and admissible
coefficient ranges for both C and inline Rust. Multiplying by a positive
power of ten preserves sign and never decreases magnitude. One range
check therefore catches exactly the failures of the repeated steps.
At exponent 38 the only valid inputs are −1, 0 and 1. An exponent of
zero copies the input words directly. The source has no hand-written
table or special case for narrow coefficients.

Makoto recognizes the full signed-limit checks in `checked_sum`. The
release Rust emitter uses `i128::checked_add`, and C uses an unsigned sum
and a sign-bit test. This removes the branch on the sign of the addend.
Alignment still runs first, and overflow leaves the output unchanged.
The same helper also checks the last addition when appending a digit.

For extrema the inline emitter recognizes `order` as an integer comparison
with result tags 1, 2 and 3. It emits `i128::cmp` with the original tag
offset. Kasumi inlines the shared `compare_with` wrapper for both backends,
so each minimum or maximum can test the ordering directly. Status 0 still
selects the arbitrary-precision comparison after failed alignment.

## Reproduce

Use the [Makoto tools](../README.md#reproduce) on the path. Run from the
Kasumi root with a 64-bit C11 compiler supporting `__int128`.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --exact
cargo test --release --locked -p kasumi-query --features makoto-exact --lib exact::
```

The script rejects a mutation that drops the second addend, compares
native examples with the interpreter, verifies an unreviewed local release
and repeats the build under its lock. It checks the signatures and bytes
of [inline Rust](inline.rs) and [C](exact.c). Use `--exact --write` for an
intentional update. The query path uses inline Rust. Tests and benchmarks
exercise both generated forms.

The [contracts](src/exact.spec.mkt) passed 181 obligations under
`makoto-linear/4` and 29 examples. They cover the checked sum, signed
ordering, a decimal digit step, rounding distance, selected exponent
conditions, status ranges and unchanged outputs on failure. The full
numeric results, table values, ties, scale and promotion behavior are
checked against Rust in [differential tests](../../src/exact/parity.rs).
The source proofs do not establish end-to-end numerical equivalence or
certify either host binary. See the [paired measurements](../../../../benchmarks/makoto-port/README.md)
for the four operations, separate sum and extrema updates, 64-row groups
and complete resident queries over 2,048 documents.
