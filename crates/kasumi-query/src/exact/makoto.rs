//! Makoto uses unsigned words for signed bit patterns. Keep i128 values
//! high word first and pass each output word through its own pointer.
use super::*;

#[allow(dead_code)] // The standalone scaling export is exercised by tests.
mod inline {
    include!("../../makoto/exact/inline.rs");
}

#[cfg(test)]
unsafe extern "C" {
    fn makoto_6kasumi_5exact_scaled(
        hi: u64,
        lo: u64,
        exponent: u64,
        out_hi: *mut u64,
        out_lo: *mut u64,
    ) -> u32;
    fn makoto_6kasumi_5exact_add(
        a_hi: u64,
        a_lo: u64,
        a_exp: u64,
        b_hi: u64,
        b_lo: u64,
        b_exp: u64,
        out_hi: *mut u64,
        out_lo: *mut u64,
    ) -> u32;
    fn makoto_6kasumi_5exact_compare(
        a_hi: u64,
        a_lo: u64,
        a_exp: u64,
        b_hi: u64,
        b_lo: u64,
        b_exp: u64,
    ) -> u32;
    fn makoto_6kasumi_5exact_average(
        hi: u64,
        lo: u64,
        count: u64,
        shift: u64,
        out_hi: *mut u64,
        out_lo: *mut u64,
        used_shift: *mut u64,
    ) -> u32;
}

fn words(value: i128) -> (u64, u64) {
    ((value >> 64) as u64, value as u64)
}

fn signed((hi, lo): (u64, u64)) -> i128 {
    (i128::from(hi) << 64) | i128::from(lo)
}

// Select a backend at compile time. Only tests need the generated C ABI.
pub(super) struct Kernel<const C: bool>;
pub(super) type Makoto = Kernel<false>;

impl<const C: bool> Kernel<C> {
    // Production add, compare and average perform scaling inside Makoto.
    #[cfg(test)]
    #[inline(always)]
    pub(super) fn write_scaled(value: i128, exponent: i64, out: &mut (u64, u64)) -> u32 {
        let (hi, lo) = words(value);
        if C {
            // SAFETY: both outputs are distinct, aligned and live through this call.
            return unsafe {
                makoto_6kasumi_5exact_scaled(hi, lo, exponent as u64, &mut out.0, &mut out.1)
            };
        }
        inline::makoto_6kasumi_5exact_scaled(hi, lo, exponent as u64, &mut out.0, &mut out.1)
    }

    #[inline(always)]
    pub(super) fn write_add(a: i128, a_exp: i64, b: i128, b_exp: i64, out: &mut (u64, u64)) -> u32 {
        let (ah, al) = words(a);
        let (bh, bl) = words(b);
        let (ae, be) = (a_exp as u64, b_exp as u64);
        #[cfg(test)]
        if C {
            // SAFETY: both outputs are distinct, aligned and live through this call.
            return unsafe {
                makoto_6kasumi_5exact_add(ah, al, ae, bh, bl, be, &mut out.0, &mut out.1)
            };
        }
        inline::makoto_6kasumi_5exact_add(ah, al, ae, bh, bl, be, &mut out.0, &mut out.1)
    }

    #[inline(always)]
    pub(super) fn write_average(
        coefficient: i128,
        count: u64,
        shift: i64,
        out: &mut (u64, u64, u64),
    ) -> u32 {
        let (hi, lo) = words(coefficient);
        let shift = shift as u64;
        #[cfg(test)]
        if C {
            // SAFETY: all three outputs are distinct, aligned and live through this call.
            return unsafe {
                makoto_6kasumi_5exact_average(
                    hi, lo, count, shift, &mut out.0, &mut out.1, &mut out.2,
                )
            };
        }
        inline::makoto_6kasumi_5exact_average(
            hi, lo, count, shift, &mut out.0, &mut out.1, &mut out.2,
        )
    }

    #[inline(always)]
    fn order(a: i128, a_exp: i64, b: i128, b_exp: i64) -> u32 {
        let (ah, al) = words(a);
        let (bh, bl) = words(b);
        #[cfg(test)]
        if C {
            // SAFETY: only scalar words cross the boundary.
            return unsafe {
                makoto_6kasumi_5exact_compare(ah, al, a_exp as u64, bh, bl, b_exp as u64)
            };
        }
        inline::makoto_6kasumi_5exact_compare(ah, al, a_exp as u64, bh, bl, b_exp as u64)
    }

    #[cfg(test)]
    #[inline(always)]
    pub(super) fn scaled(coefficient: i128, exponent: i64) -> Option<i128> {
        let mut out = (0, 0);
        (Self::write_scaled(coefficient, exponent, &mut out) == 1).then_some(signed(out))
    }
}

impl<const C: bool> Arithmetic for Kernel<C> {
    #[inline(always)]
    fn add(a: i128, a_exp: i64, b: i128, b_exp: i64) -> Option<i128> {
        let mut out = (0, 0);
        (Self::write_add(a, a_exp, b, b_exp, &mut out) == 1).then_some(signed(out))
    }

    #[inline(always)]
    fn compare(a: i128, a_exp: i64, b: i128, b_exp: i64) -> Option<Ordering> {
        match Self::order(a, a_exp, b, b_exp) {
            0 => None,
            1 => Some(Ordering::Less),
            2 => Some(Ordering::Equal),
            3 => Some(Ordering::Greater),
            status => unreachable!("unexpected exact comparison status {status}"),
        }
    }

    #[inline(always)]
    fn average(coefficient: i128, from: i64, count: u64, scale: i64) -> Option<(i128, i64)> {
        let mut out = (0, 0, 0);
        if Self::write_average(coefficient, count, scale.checked_sub(from)?, &mut out) != 1 {
            return None;
        }
        // An exact quotient can finish before the requested scale.
        Some((signed((out.0, out.1)), from.checked_add(out.2 as i64)?))
    }
}
