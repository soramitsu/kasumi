//! `makotoc emit-c --library-json --release --inline-rust .` (compiler of record v6) writes
//! an inline Rust form for `same_bytes` (`inline.rs`) and none for `same`, whose
//! only difference is that its slices hold `u64`. `ids.c` has both. A kernel over
//! pages of packed IDs is then only reachable through a C call.
//! The form that is missing:
pub fn makoto_6kasumi_3ids_same(v0: &[u64], v1: &[u64]) -> u64 {
    let (mut v2, mut v3) = (0usize, 0u64);
    while v2 < v0.len() && v2 < v1.len() {
        v3 = v3.wrapping_add(u64::from(v0[v2] == v1[v2]));
        v2 += 1;
    }
    v3
}
