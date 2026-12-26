//! Rust owns the output and all input loans. Generated functions use the
//! slice descriptors from the checked Makoto C header synchronously.
use super::*;

#[allow(dead_code)] // The numeric rank is only needed for ABI tests.
mod inline {
    include!("../../makoto/tuples/inline.rs");
}

#[repr(C)]
struct Bytes {
    data: *mut u8,
    len: u64,
}

impl Bytes {
    fn read(bytes: &[u8]) -> Self {
        Self {
            data: bytes.as_ptr().cast_mut(),
            len: bytes.len() as u64,
        }
    }

    #[cfg(test)]
    fn bound(bound: Bound<&[u8]>) -> (Self, u8) {
        match bound {
            Bound::Unbounded => (Self::read(&[]), 0),
            Bound::Included(bytes) => (Self::read(bytes), 1),
            Bound::Excluded(bytes) => (Self::read(bytes), 2),
        }
    }
}

unsafe extern "C" {
    fn makoto_6kasumi_5tuple_part(tag: u8, input: *const Bytes, out: *mut Bytes) -> u64;
    #[cfg(test)]
    fn makoto_6kasumi_5tuple_inclusive(complete: u8, requested: u8, lower: u8) -> u8;
    #[cfg(test)]
    fn makoto_6kasumi_5tuple_compare(a: *const Bytes, b: *const Bytes) -> u8;
    #[cfg(test)]
    fn makoto_6kasumi_5tuple_valid_step(
        key: *const Bytes,
        previous: *const Bytes,
        descending: u8,
    ) -> u8;
    #[cfg(test)]
    fn makoto_6kasumi_5tuple_valid_row(
        key: *const Bytes,
        lo: *const Bytes,
        low: u8,
        hi: *const Bytes,
        high: u8,
        previous: *const Bytes,
        descending: u8,
    ) -> u8;
}

// One stack buffer per tuple. A partial final field still contributes all
// remaining bytes when this is a bound, including half of a zero escape.
pub(super) struct Makoto {
    output: [u8; MAX_ORDERED_TUPLE_BYTES],
    len: usize,
}

impl Default for Makoto {
    fn default() -> Self {
        Self {
            output: [0; MAX_ORDERED_TUPLE_BYTES],
            len: 0,
        }
    }
}

impl Codec for Makoto {
    fn len(&self) -> usize {
        self.len
    }

    fn part(&mut self, value: FieldValue<'_>) -> bool {
        let remaining = &mut self.output[self.len..];
        let mut out = Bytes {
            data: remaining.as_mut_ptr(),
            len: remaining.len() as u64,
        };
        // SAFETY: The writable slice is disjoint from the immutable payload.
        // Both descriptors live through the call and no pointer escapes it.
        let written =
            unsafe { makoto_6kasumi_5tuple_part(value.tag, &Bytes::read(&value.bytes), &mut out) }
                as usize;
        assert!(written <= remaining.len());
        if written == 0 {
            self.len = MAX_ORDERED_TUPLE_BYTES;
            return false;
        }
        self.len += written;
        true
    }

    fn finish(self) -> Vec<u8> {
        self.output[..self.len].to_vec()
    }

    fn inclusive(complete: bool, requested: bool, lower: bool) -> bool {
        inline::makoto_6kasumi_5tuple_inclusive(complete.into(), requested.into(), lower.into())
            != 0
    }

    #[inline]
    fn compare(a: &[u8], b: &[u8]) -> Ordering {
        inline::ordering_makoto_6kasumi_5tuple_compare(a, b)
    }

    fn valid_row(
        key: &[u8],
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        previous: Option<&[u8]>,
        descending: bool,
    ) -> bool {
        fn parts(bound: Bound<&[u8]>) -> (&[u8], u8) {
            match bound {
                Bound::Unbounded => (&[], 0),
                Bound::Included(bytes) => (bytes, 1),
                Bound::Excluded(bytes) => (bytes, 2),
            }
        }
        // No accepted key is empty. Empty denotes the first row.
        let previous = previous.unwrap_or_default();
        if let (Bound::Unbounded, Bound::Unbounded) = (lower, upper) {
            return inline::makoto_6kasumi_5tuple_valid_step(key, previous, descending.into()) == 1;
        }
        let (lo, low) = parts(lower);
        let (hi, high) = parts(upper);
        inline::makoto_6kasumi_5tuple_valid_row(key, lo, low, hi, high, previous, descending.into())
            == 1
    }
}

#[cfg(test)]
impl Makoto {
    pub(super) fn inclusive_c(complete: bool, requested: bool, lower: bool) -> bool {
        // SAFETY: Each boolean is passed as an independent zero or one.
        unsafe {
            makoto_6kasumi_5tuple_inclusive(complete.into(), requested.into(), lower.into()) != 0
        }
    }

    pub(super) fn valid_row_c(
        key: &[u8],
        lower: Bound<&[u8]>,
        upper: Bound<&[u8]>,
        previous: Option<&[u8]>,
        descending: bool,
    ) -> bool {
        let key = Bytes::read(key);
        let previous = Bytes::read(previous.unwrap_or_default());
        // SAFETY: All inputs are live immutable loans. No previously
        // accepted key can be empty. Empty denotes the first row.
        unsafe {
            if let (Bound::Unbounded, Bound::Unbounded) = (lower, upper) {
                return makoto_6kasumi_5tuple_valid_step(&key, &previous, descending.into()) == 1;
            }
            let (lo, low) = Bytes::bound(lower);
            let (hi, high) = Bytes::bound(upper);
            makoto_6kasumi_5tuple_valid_row(&key, &lo, low, &hi, high, &previous, descending.into())
                == 1
        }
    }

    pub(super) fn compare_rank(a: &[u8], b: &[u8]) -> u8 {
        inline::makoto_6kasumi_5tuple_compare(a, b)
    }

    pub(super) fn compare_c(a: &[u8], b: &[u8]) -> Ordering {
        // SAFETY: Both byte slices are read-only for the duration of this call.
        match unsafe { makoto_6kasumi_5tuple_compare(&Bytes::read(a), &Bytes::read(b)) } {
            0 => Ordering::Less,
            1 => Ordering::Equal,
            2 => Ordering::Greater,
            _ => unreachable!("Makoto comparison returned an invalid order"),
        }
    }

    pub(super) fn prefill_for_test(&mut self, used: usize) {
        self.output[..used].fill(1);
        self.len = used;
    }
}
