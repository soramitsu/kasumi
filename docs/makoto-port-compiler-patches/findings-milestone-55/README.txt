Reproducers of milestone 55 (compiler v3, sha256 f3491b6f / 688007d1), release C, clang -O3.
bounds/  the per-byte bounds fallback `i < len ? i : i % len` keeps a compare, a branch and a
         udiv path for every byte of a proven read. A repeated precondition removes them, but
         only where the C compiler can see that the sum does not wrap.
tail/    `let end = page.len()` hides the byte-scan shape: `direct` skips 16/64 bytes at a time,
         `local` tests one byte at a time.
. ../env.sh; makotoc emit-c --library-json --release bounds
