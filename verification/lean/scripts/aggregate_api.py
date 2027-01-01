"""Check the query count paths and translate BigInt quotient and remainder rounding."""
from mutation import exactly
from publication import at, sequence
from rust_source import body, read, reviewed_body, write_or_check


def indexed_aggregates(query):
    # The fast path requires the same complete, already admitted set as the
    # document loop. The count proof assumes faithful presence and null postings.
    at(body(query, 'fn collect_groups<'), '''
        if request.group_by.is_empty()
            && matches!(resident_filter, Some(structured::Node::All))
            && source.definition().retention_class == CollectionRetentionClass::Operational
            && !candidates.is_empty()
            && candidates.ptr_eq(&structured.ids)
            && resident_aggregates::collect(structured, aggregates, &mut groups, cancellation)?
        { memory.release(iterator_bytes)?; return Ok(groups); }
        for id in candidates {
    ''')
    src = read('crates/kasumi-query/src/resident_aggregates.rs')
    reviewed_body(src, 'fn collect(', '58292e29f8c69692c1cee6a276762bf63381d9f2059eac375d253f886d6dd1b0')
    sequence(body(src, 'fn collect('), 'let rows = structured.ids.len()',
             'let Some(field) = structured.fields.get(path) else { return Ok(false); }',
             'if field.present.len().checked_add(missing) != Some(rows) { return Ok(false); }',
             'values[index] = Accumulator::Count(count(rows)?)',
             '''Count => {
                let nulls = field.entries.get(&Scalar::Null).map_or(0, Posting::len);
                Accumulator::Count(count(field.present.len() - nulls)?)
             }''', 'field.entries.keys().find_map(number)',
             'field.entries.get_max().and_then(|(key, _)| number(key))',
             'total(field, cancellation)?')
    exactly(body(src, 'fn count('), 'u64::try_from(rows).map_err(|_| exhausted("count overflow"))')
    # The unrounded sum and its divisor still enter the ordinary finish path.
    exactly(body(src, 'fn total('), '''
        let mut sum = BigDecimal::zero();
        let mut inputs = 0;
        for (key, posting) in &field.entries {
            cancellation.check()?;
            if let Scalar::Number(value) = key {
                let weight = count(posting.len())?;
                inputs += weight;
                sum += value * weight;
            }
        }
        Ok(Accumulator::Sum { count: inputs, sum: Exact::Big(sum), })
    ''')


def average_routes(src):
    # Both arithmetic implementations supply (coefficient, places) to the
    # same decimal constructor. Failure must retain the original inputs.
    at(src, '#[cfg(feature = "makoto-exact")] mod makoto;')
    at(src, '''
        #[cfg(feature = "makoto-exact")] use makoto::Makoto as Selected;
        #[cfg(not(feature = "makoto-exact"))] type Selected = Rust;
    ''')
    exactly(body(src, 'pub(crate) fn average(&self, count: u64, scale: i64)'), '''
        #[cfg(all(test, feature = "makoto-exact"))]
        if crate::paired_bench::Arithmetic.use_rust() {
            return self.average_with::<Rust>(count, scale);
        }
        self.average_with::<Selected>(count, scale)
    ''')
    exactly(body(src, 'fn average_with<A: Arithmetic>(&self, count: u64, scale: i64)'), '''
        if count == 0 { return None; }
        if let Self::Small { coefficient, scale: from, } = *self
            && let Some((quotient, places)) = A::average(coefficient, from, count, scale)
        { return Some(BigDecimal::new(BigInt::from(quotient), places)); }
        Some(crate::exact_average(&self.decimal(), count, scale))
    ''')
    average = 'fn average(coefficient: i128, from: i64, count: u64, scale: i64)'
    exactly(body(body(src, 'impl Arithmetic for Rust'), average),
            'small_average(coefficient, from, count, scale)')
    exactly(body(body(src, 'impl Rust'), 'fn scaled('), '''
        let power = POWERS.get(usize::try_from(exponent).ok()?)?;
        coefficient.checked_mul(*power)
    ''')
    bridge = read('crates/kasumi-query/src/exact/makoto.rs')
    at(bridge, 'pub(super) type Makoto = Kernel<false>;')
    exactly(body(bridge, 'mod inline'), 'include!("../../makoto/exact/inline.rs");')
    exactly(body(bridge, 'fn words('), '((value >> 64) as u64, value as u64)')
    exactly(body(bridge, 'fn signed((hi, lo): (u64, u64))'),
            '(i128::from(hi) << 64) | i128::from(lo)')
    kernel = body(bridge, 'impl<const C: bool> Arithmetic for Kernel<C>')
    exactly(body(kernel, average), '''
        let mut out = (0, 0, 0);
        if Self::write_average(coefficient, count, scale.checked_sub(from)?, &mut out) != 1 {
            return None;
        }
        Some((signed((out.0, out.1)), from.checked_add(out.2 as i64)?))
    ''')
    exactly(body(bridge, 'fn write_average(coefficient: i128, count: u64, shift: i64,'), '''
        let (hi, lo) = words(coefficient);
        let shift = shift as u64;
        #[cfg(test)]
        if C {
            return unsafe {
                makoto_6kasumi_5exact_average(
                    hi, lo, count, shift, &mut out.0, &mut out.1, &mut out.2,
                )
            };
        }
        inline::makoto_6kasumi_5exact_average(
            hi, lo, count, shift, &mut out.0, &mut out.1, &mut out.2,
        )
    ''')


def makoto_average():
    # Fence the source recurrence and half-even decision behind the inline
    # export. The Lean model works on magnitudes with a positive divisor.
    # Compiler output and host ABI checks are separate in regenerate.py.
    src = read('crates/kasumi-query/makoto/exact/src/exact.mkt')
    exactly(body(src, 'fn join(hi: u64, lo: u64)'), '((hi as% i128) <<% 64) | (lo as% i128)')
    exactly(body(src, 'fn checked_sum(a: i128, b: i128,'), '''
        if b > 0 && a > i128::MAX - b { return 0; }
        if b < 0 && a < i128::MIN - b { return 0; }
        out = a + b; 1
    ''')
    exactly(body(src, 'fn append(q: i128, digit: i128,'), '''
        if q < -17014118346046923173168730371588410572 ||
           q > 17014118346046923173168730371588410572 { return 0; }
        let base = q * 10;
        let ok = checked_sum(base, digit, &mut out);
        ok
    ''')
    exactly(body(src, 'fn rounded(q: i128, remainder: i128, divisor: i128,'), '''
        if remainder == i128::MIN { return 0; }
        let magnitude = if remainder < 0 { -remainder } else { remainder };
        let twice = (magnitude as u128) * 2;
        let denominator = divisor as u128;
        if twice > denominator || (twice == denominator && q % 2 != 0) {
            if remainder < 0 {
                if q == i128::MIN { return 0; }
                out = q - 1;
            } else {
                if q == i128::MAX { return 0; }
                out = q + 1;
            }
        } else { out = q; }
        1
    ''')
    exactly(body(src, '''pub fn average(hi: u64, lo: u64, count: u64, shift_bits: u64,
                         out_hi: &mut u64, out_lo: &mut u64, used_shift: &mut u64,)'''), '''
        if count == 0 { return 0; }
        let shift = shift_bits as% i64;
        let mut divisor = count as i128;
        if shift < 0 {
            let mut dh: u64 = 0; let mut dl: u64 = 0;
            let exponent: u64 = 0 -% shift_bits;
            let status = scaled(0, count, exponent, &mut dh, &mut dl);
            if status == 0 { return 0; }
            divisor = join(dh, dl);
        }
        if divisor <= 0 { return 0; }
        let n = join(hi, lo);
        let mut q = n / divisor; let mut r = n % divisor;
        let mut places: i64 = if shift < 0 { shift } else { 0 };
        while places < shift && r != 0
            invariant places <= shift invariant divisor > 0 decreases shift - places
        {
            if r < -18446744073709551615 || r > 18446744073709551615 { return 0; }
            let widened = r * 10;
            let digit = widened / divisor;
            let prev = q;
            let ok = append(prev, digit, &mut q);
            if ok == 0 { return 0; }
            r = widened % divisor;
            places += 1;
        }
        let mut value: i128 = 0;
        let success = rounded(q, r, divisor, &mut value);
        if success == 0 { return 0; }
        out_hi = (value >> 64) as% u64;
        out_lo = value as% u64;
        used_shift = places as% u64;
        1
    ''')


def generate():
    query = read('crates/kasumi-query/src/lib.rs')
    indexed_aggregates(query)
    acc = body(query, 'impl Accumulator')
    at(body(acc, 'fn add('), """
        if let Self::Count(count) = self {
            if aggregate.field.is_none() || value.is_some_and(|value| !value.is_null()) {
                *count += 1;
            }
            return Ok(());
        }
    """)
    at(body(acc, 'fn finish('), 'Self::Count(count) => Value::from(count),')
    at(body(acc, 'fn group('), 'AggregateFunction::Count => Self::Count(0),')
    sequence(query, 'let counts_rows = aggregates.iter().all(|aggregate| { aggregate.function == AggregateFunction::Count && aggregate.field.is_none() });',
             'if counts_rows && (request.group_by.is_empty() || fixed_group.is_some())',
             'let count = match range { Some(range) => range.row_count(limits.max_query_candidates, cancellation)?, None => candidate_ids(memory)?.len(), };',
             'let matched = u64::try_from(count).map_err(|_| exhausted("count overflow"))?;',
             'for accumulator in groups.values_mut().flatten() { *accumulator = Accumulator::Count(matched); }')
    exactly(body(query, 'fn exact_average('), """
        let (mut numerator, input_scale) = sum.as_bigint_and_exponent();
        let mut denominator = BigInt::from(count);
        let shift = scale - input_scale;
        if shift >= 0 { numerator *= BigInt::from(10).pow(shift as u32); }
        else { denominator *= BigInt::from(10).pow((-shift) as u32); }
        let mut quotient = &numerator / &denominator;
        let remainder = &numerator % &denominator;
        let doubled = remainder.abs() * 2;
        if doubled > denominator || (doubled == denominator && !(&quotient % 2u8).is_zero()) {
            quotient += if numerator.is_negative() { -1 } else { 1 };
        }
        BigDecimal::new(quotient, scale)
    """)
    exactly(body(acc, 'fn average('), '''
        match self { Self::Sum { count, sum } => sum.average(*count, scale), _ => None, }
    ''')
    at(body(acc, 'fn finish('), '''
        Self::Sum { .. } if aggregate.function == AggregateFunction::Avg => {
            match self.average(aggregate.scale.expect("validated average scale")) {
                Some(average) => numeric_value(&average, kind)?,
                None => Value::Null,
            }
        }
    ''')
    src = read('crates/kasumi-query/src/exact.rs')
    average_routes(src)
    makoto_average()
    fast = body(src, 'fn small_average(coefficient: i128, from: i64, count: u64, scale: i64)')
    exactly(fast, """
        let count = i128::from(count); let shift = scale.checked_sub(from)?;
        let (quotient, remainder, divisor) = if shift <= 0 {
            let divisor = Rust::scaled(count, shift.checked_neg()?)?;
            (coefficient / divisor, coefficient % divisor, divisor)
        } else {
            let mut quotient = coefficient / count; let mut remainder = coefficient % count;
            let mut places = 0; while places < shift {
                if remainder == 0 { return Some((quotient, from + places)); }
                let widened = remainder * 10;
                quotient = quotient.checked_mul(10)?.checked_add(widened / count)?;
                remainder = widened % count; places += 1;
            }
            (quotient, remainder, count)
        };
        let doubled = remainder.unsigned_abs() * 2; let divisor = divisor.unsigned_abs();
        let quotient = if doubled > divisor || (doubled == divisor && quotient % 2 != 0) {
            quotient.checked_add(coefficient.signum())?
        } else { quotient };
        Some((quotient, scale))
    """)
    return """-- Generated by scripts/aggregate_api.py.
namespace Kasumi.AggregateApi
inductive Field where | missing | null | present deriving DecidableEq

def countStep (field : Bool) (n : Nat) (v : Field) : Nat :=
  if !field || v == .present then n+1 else n

/-- Absolute quotient and remainder of truncating signed BigInt division
by a positive count. Rounding increases magnitude if required. -/
def magnitude (n d : Nat) : Nat :=
  let q := n / d
  let r := n % d
  if 2*r > d || (2*r == d && q%2 != 0) then q+1 else q

/-- Normalized coefficient of the short positive-shift path. Early exact
returns are rescaled to the requested scale for the mathematical comparison.
Fits represents signed checked arithmetic at the original sign. -/
def fast (fits : Nat → Bool) (d q r : Nat) : Nat → Option Nat
  | 0 => if 2*r > d || (2*r == d && q%2 != 0) then
           if fits (q+1) then some (q+1) else none
         else some q
  | p+1 => if r = 0 then some (q * 10^(p+1))
           else if fits (q*10) && fits (q*10 + (r*10)/d) then
             fast fits d (q*10 + (r*10)/d) ((r*10)%d) p
           else none

def rounded (negative : Bool) (n d : Nat) : Int :=
  if negative then -Int.ofNat (magnitude n d) else Int.ofNat (magnitude n d)
end Kasumi.AggregateApi
"""


if __name__ == '__main__':
    write_or_check('AggregateApiSource', generate())
