//! `makotoc emit-c --library-json --release .` (compiler of record v6). The proof knows
//! `words.len() == 2 * count` and `a < count`, so `2 * a < words.len()` holds. `ids.c`
//! still reads `words[2 * a]` with a remainder as its guard:
//!     v13 = ((v12) < (*v0).len ? (v12) : (v12) % ((*v0).len + ((*v0).len == 0)));
//! and `cc -O3 -S` keeps a `udiv` and an `msub` in the loop. With an array of pairs,
//! `&[[u64; 2]]`, the index is `a` and the guard goes, which is why the kernel of
//! milestone 58 takes pairs. Wanted, with the bound from the invariant:
pub fn firsts(words: &[u64], n: u64) -> u64 {
    if n > 65536 || words.len() as u64 != 2 * n {
        return 0;
    }
    words.chunks_exact(2).fold(0, |sum, pair| sum ^ pair[0])
}
