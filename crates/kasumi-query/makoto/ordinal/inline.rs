// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7ordinal_nonempty(v0: u64) -> bool {
    v0 > 0u64
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7ordinal_nonempty(v0: u64) -> u8 {
    let mut v1: bool;
    let mut v2: u8;
    v1 = v0 > 0u64;
    if v1 {
        v2 = 1u8;
    }
    else {
        v2 = 0u8;
    }
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[allow(dead_code)]
pub mod slot_makoto_6kasumi_7ordinal_advance {
    #[derive(Clone, Copy)]
    #[repr(transparent)]
    pub struct Slot(u64);
    impl Slot {
        #[inline(always)]
        pub fn new(index: u64) -> Option<Self> {
            (index < 64u64).then_some(Self(index))
        }
        #[inline(always)]
        pub fn index(self) -> u64 {
            self.0
        }
        #[inline(always)]
        pub fn advance(self) -> u64 {
            self.0 + 1
        }
    }
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7ordinal_advance(v0: u64) -> u64 {
    let mut v1: bool;
    let mut v2: u64;
    v1 = v0 >= 64u64;
    if v1 {
        return v0;
    }
    v2 = (v0).wrapping_add(1u64);
    return v2;
}

// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(dead_code, unused_variables)]
pub fn predicate_makoto_6kasumi_7ordinal_partition(v0: u64, v1: u64) -> bool {
    v0 < v1
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_7ordinal_partition(v0: u64, v1: u64) -> u8 {
    let mut v2: bool;
    let mut v3: u8;
    v2 = v0 < v1;
    if v2 {
        v3 = 1u8;
    }
    else {
        v3 = 0u8;
    }
    return v3;
}
