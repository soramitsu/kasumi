#!/bin/bash
# setup.sh: git archive of REVISION, then 0006, 0006a, 0007; compare with the live working tree and landing2/src
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5; cd $W || exit 1
D=/Users/mtakemiya/dev/kasumi/docs/makoto-port-compiler-patches; M=/Users/mtakemiya/dev/makoto
export GIT_OPTIONAL_LOCKS=0 GIT_CEILING_DIRECTORIES=$W
grep -E '^[0-9a-f]{64}  /' $D/landing-1543acad.txt | tee patches.sha256; shasum -a 256 -c patches.sha256 || exit 1
[ -d src ] || { mkdir src && git -C $M archive $(cat REVISION) | tar -x -C src || exit 1; }
echo "files in archive: $(find src -type f | wc -l)"
awk '{print $2}' patches.sha256 | while read p; do (cd src && git apply --verbose --check "$p" && git apply --verbose "$p"; echo "exit $? $(basename $p)"); done
echo "== src against landing2/src"; diff -rq src ../landing2/src
echo "== seven paths against the live tree"
for f in crates/makoto-cgen/src/emission_tests.rs crates/makoto-cgen/src/emission_tests/scalar_order.rs crates/makoto-cgen/src/rust_inline.rs crates/makoto-cgen/src/scalar_order.rs kotowari/05-toolchain.md crates/kamotsu/tests/word_order.rs crates/makoto-cgen/src/emission_tests/cleared_inline.rs; do cmp src/$f $M/$f && echo "same $f"; done
echo "== tracked files that differ between the live tree and HEAD"; git -C $M status --short
