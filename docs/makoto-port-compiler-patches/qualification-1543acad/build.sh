#!/bin/bash
# build.sh TREE OUT: release build of kamotsu and makotoc from TREE into OUT with a SOURCE.txt
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5; T=$1; O=$W/$2; L=$W/logs/build-$2.log; mkdir -p $O
bash $W/gate.sh "release build of $T" || exit 1
export CARGO_TARGET_DIR=$W/target-$T-release TMPDIR=$W/tmp; cd $W/$T || exit 1
{ uptime; date; df -g /private/tmp; cargo build --release --locked --offline -p kamotsu -p makotoc; r=$?; echo "exit $r"; date; uptime; du -sh $CARGO_TARGET_DIR; } > $L 2>&1
grep -q "^exit 0" $L || { echo "BUILD FAILED $2"; tail -20 $L; exit 1; }
cp $CARGO_TARGET_DIR/release/kamotsu $CARGO_TARGET_DIR/release/makotoc $O/ || exit 1
{ echo "CANDIDATE, not the installed toolchain. Release build of the Makoto checkout"; echo "Base     $(cat $W/REVISION) (branch std-uint-and-bigint)"
echo "Patches  in order:"; cat $W/patches.sha256
echo "0006, 0006a and 0007 are reviewed and applied, uncommitted, in the Makoto working tree (landing-1543acad.txt). The tree was made with git archive, not from the working tree."
echo "Tree     $W/$T"; echo "Command  CARGO_TARGET_DIR=$CARGO_TARGET_DIR cargo build --release --locked --offline -p kamotsu -p makotoc"
echo "Tools    $(rustc --version), $(cargo --version), $(cc --version | head -1)"; echo "Built    $(date)"; (cd $O; shasum -a 256 kamotsu makotoc); } > $O/SOURCE.txt
echo "BUILT $2"; cat $O/SOURCE.txt
