// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code)]
pub fn checked_makoto_6kasumi_6offset_reserve(v0: u64) -> Option<u64> {
    v0.checked_sub(8u64)
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6offset_reserve(v0: u64) -> u64 {
    let mut v1: bool;
    let mut v2: u64;
    v1 = v0 < 8u64;
    if v1 {
        return 18446744073709551615u64;
    }
    v2 = (v0).wrapping_sub(8u64);
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6offset_required(v0: u64) -> u64 {
    let mut v1: bool;
    let mut v2: u64;
    v1 = v0 < 8u64;
    if v1 {
        v2 = v0;
    }
    else {
        v2 = 8u64;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6offset_bound(v0: u64, v1: u64) -> u64 {
    v0.min(v1)
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_6offset_enough(v0: u64, v1: u64) -> bool {
    v0 >= v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6offset_enough(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: u8;
    v2 = v0 >= v1;
    if v2 {
        v3 = 1u8;
    }
    else {
        v3 = 0u8;
    }
    return v3;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6offset_common(v0: &[u8], v1: &[u8]) -> usize {
    let n = v0.len().min(v1.len());
    let (a, b) = (&v0[..n], &v1[..n]);
    if n == 0 { return 0; }
    if n >= 17 {
        let diff = u128::from_le_bytes(*a.first_chunk().unwrap()) ^ u128::from_le_bytes(*b.first_chunk().unwrap());
        if diff != 0 { return diff.trailing_zeros() as usize / 8; }
        if n > 48 {
            if a[16..] == b[16..] { return n; }
            #[inline(never)]
            fn mismatch(a: &[u8], b: &[u8]) -> usize {
                let (a, x) = a.as_chunks::<8>();
                let (b, y) = b.as_chunks::<8>();
                for (i, (&l, &r)) in a.iter().zip(b).enumerate() {
                    let diff = u64::from_le_bytes(l) ^ u64::from_le_bytes(r);
                    if diff != 0 { return i * 8 + diff.trailing_zeros() as usize / 8; }
                }
                a.len() * 8 + x.iter().zip(y).take_while(|(l, r)| l == r).count()
            }
            return 16 + mismatch(&a[16..], &b[16..]);
        }
        if n > 32 {
            let diff = u128::from_le_bytes(*a[16..].first_chunk().unwrap()) ^ u128::from_le_bytes(*b[16..].first_chunk().unwrap());
            if diff != 0 { return 16 + diff.trailing_zeros() as usize / 8; }
        }
        let diff = u128::from_le_bytes(*a.last_chunk().unwrap()) ^ u128::from_le_bytes(*b.last_chunk().unwrap());
        if diff == 0 { return n; }
        return n - 16 + diff.trailing_zeros() as usize / 8;
    }
    if n >= 8 {
        let diff = u64::from_le_bytes(*a.first_chunk().unwrap()) ^ u64::from_le_bytes(*b.first_chunk().unwrap());
        if diff != 0 { return diff.trailing_zeros() as usize / 8; }
        let diff = u64::from_le_bytes(*a.last_chunk().unwrap()) ^ u64::from_le_bytes(*b.last_chunk().unwrap());
        return n - 8 + diff.trailing_zeros() as usize / 8;
    }
    if n >= 4 {
        let diff = u32::from_le_bytes(*a.first_chunk().unwrap()) ^ u32::from_le_bytes(*b.first_chunk().unwrap());
        if diff != 0 { return diff.trailing_zeros() as usize / 8; }
        let diff = u32::from_le_bytes(*a.last_chunk().unwrap()) ^ u32::from_le_bytes(*b.last_chunk().unwrap());
        return n - 4 + diff.trailing_zeros() as usize / 8;
    }
    if n >= 2 {
        let diff = u16::from_le_bytes(*a.first_chunk().unwrap()) ^ u16::from_le_bytes(*b.first_chunk().unwrap());
        if diff != 0 { return diff.trailing_zeros() as usize / 8; }
        let diff = u16::from_le_bytes(*a.last_chunk().unwrap()) ^ u16::from_le_bytes(*b.last_chunk().unwrap());
        return n - 2 + diff.trailing_zeros() as usize / 8;
    }
    usize::from(a[0] == b[0])
}
#[inline(always)]
pub fn bounded_makoto_6kasumi_6offset_common(v0: &[u8], v1: &[u8], limit: usize) -> usize {
    let n = limit.min(v0.len()).min(v1.len());
    let (a, b) = (&v0[..n], &v1[..n]);
    if a == b { return n; }
    #[inline(never)]
    fn mismatch(a: &[u8], b: &[u8]) -> usize {
        makoto_6kasumi_6offset_common(a, b)
    }
    mismatch(a, b)
}
