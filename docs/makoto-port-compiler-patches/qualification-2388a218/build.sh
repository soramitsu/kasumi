#!/bin/bash
# build.sh TREE OUT: release build of kamotsu and makotoc from TREE into OUT with a SOURCE.txt
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler; T=$1; O=$W/$2; L=$W/logs/build-$2.log; mkdir -p $O
export CARGO_TARGET_DIR=$W/target-$T-release TMPDIR=$W/tmp; cd $W/$T || exit 1
{ uptime; date; cargo build --release --locked --offline -p kamotsu -p makotoc; r=$?; echo "exit $r"; date; uptime; } > $L 2>&1
grep -q "^exit 0" $L || { echo "BUILD FAILED $2"; tail -20 $L; exit 1; }
cp $CARGO_TARGET_DIR/release/kamotsu $CARGO_TARGET_DIR/release/makotoc $O/ || exit 1
{ echo "CANDIDATE, not the installed toolchain. Release build of the Makoto checkout"; echo "Base     $(cat $W/REVISION) (branch std-uint-and-bigint)"
echo "Patches  in order:"; grep 0004- $W/logs/patch-hashes.txt; [ $T = src-cand ] && grep 0005- $W/logs/patch-hashes.txt
[ $T = src-cand ] && echo "0004 is accepted and held. 0005 was under independent review when this was built."
echo "Tree     $W/$T"; echo "Command  CARGO_TARGET_DIR=$CARGO_TARGET_DIR cargo build --release --locked --offline -p kamotsu -p makotoc"
echo "Tools    $(rustc --version), $(cargo --version), $(cc --version | head -1)"; echo "Built    $(date)"; (cd $O; shasum -a 256 kamotsu makotoc); } > $O/SOURCE.txt
echo "BUILT $2"; cat $O/SOURCE.txt
