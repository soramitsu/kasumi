// Generated from Makoto Core with --release --library-json --inline-rust.
const _: () = assert!(usize::BITS == 64);
#[inline(always)]
#[allow(unused_mut, unused_variables, unused_assignments)]
#[allow(clippy::needless_return, clippy::too_many_arguments)]
pub fn makoto_6kasumi_3ids_same_bytes(v0: &[u8], v1: &[u8]) -> u64 {
    let mut v2: usize;
    let mut v3: u64;
    let mut v4: usize;
    let mut v5: bool;
    let mut v6: bool;
    let mut v7: usize;
    let mut v8: bool;
    let mut v9: usize;
    let mut v10: u8;
    let mut v11: usize;
    let mut v12: u8;
    let mut v13: bool;
    let mut v14: u64;
    let mut v15: u64;
    let mut v16: usize;
    v2 = 0usize;
    v3 = 0u64;
    loop {
        v4 = v0.len();
        v5 = v2 < v4;
        if v5 {
            v7 = v1.len();
            v8 = v2 < v7;
            v6 = v8;
        }
        else {
            v6 = false;
        }
        if !v6 { break; }
        v9 = v2;
        v10 = v0[v9];
        v11 = v2;
        v12 = v1[v11];
        v13 = v10 == v12;
        if v13 {
            v14 = 1u64;
        }
        else {
            v14 = 0u64;
        }
        v15 = (v3).wrapping_add(v14);
        v3 = v15;
        v16 = (v2).wrapping_add(1usize);
        v2 = v16;
    }
    return v3;
}
