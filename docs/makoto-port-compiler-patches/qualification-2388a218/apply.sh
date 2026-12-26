#!/bin/bash
# apply.sh: verify the snapshot, make the two patched trees, start nothing
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler; cd $W || exit 1
P=/Users/mtakemiya/dev/kasumi/docs/makoto-port-compiler-patches/patches/range-order
export GIT_OPTIONAL_LOCKS=0 GIT_CEILING_DIRECTORIES=$W
G() { GIT_INDEX_FILE=$W/tmp/head.index git --git-dir=/Users/mtakemiya/dev/makoto/.git --work-tree=$W/$1 "${@:2}"; }
G src-head read-tree "$(cat REVISION)" || exit 1
(cd src-head && G src-head update-index -q --refresh; echo "src-head changed or missing files: $(G src-head diff-files --name-only | wc -l), extra: $(G src-head ls-files -o | wc -l)")
[ -d src-cand ] || python3 clone.py src-head src-cand || exit 1
ap() { (cd $W/$1 && echo "== $1 $(basename $2)" && git apply --verbose --check "$2" && git apply --verbose "$2"; echo "exit $?"); }
ap src-0004 $P/0004-order-two-byte-ranges-with-memcmp.patch
ap src-cand $P/0004-order-two-byte-ranges-with-memcmp.patch
ap src-cand $P/0005-compare-sixteen-bytes-inline.patch
echo "== src-head to src-0004"; diff -rq src-head src-0004; echo "== src-0004 to src-cand"; diff -rq src-0004 src-cand
