// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[allow(dead_code)]
pub mod active_makoto_6kasumi_6winner_step {
    #[derive(Clone, Copy)]
    pub struct Counter { count: u64, limit: u64 }
    impl Counter {
        #[inline(always)]
        pub fn new(count: u64, limit: u64) -> Option<Self> {
            (count < limit).then_some(Self { count, limit })
        }
        #[inline(always)]
        pub fn bounds(self) -> (u64, u64) {
            (self.count, self.limit)
        }
        #[inline(always)]
        pub fn step(self, a: u64, b: u64) -> (u64, Option<Self>) {
            let mut next = self;
            if a == b {
                next.count += 1;
                if next.count == next.limit {
                    return (next.count, None);
                }
            }
            (next.count, Some(next))
        }
    }
}
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_6winner_step(v0: u64, v1: u64, v2: u64, v3: u64, v4: &mut u64) -> u8 {
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: bool;
    let mut v8: u64;
    let mut v9: bool;
    let mut v10: u8;
    v5 = v1 != v2;
    if v5 {
        v6 = true;
    }
    else {
        v7 = v0 >= v3;
        v6 = v7;
    }
    if v6 {
        *v4 = v0;
        return 0u8;
    }
    v8 = (v0).wrapping_add(1u64);
    *v4 = v8;
    v9 = *v4 == v3;
    if v9 {
        v10 = 1u8;
    }
    else {
        v10 = 0u8;
    }
    return v10;
}
