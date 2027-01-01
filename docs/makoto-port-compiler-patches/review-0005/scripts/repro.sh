#!/bin/bash
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0005
for v in cand base; do (cd $W/$v; CARGO_TARGET_DIR=$W/target-$v TMPDIR=$W/tmp-suite-$v cargo build --locked --offline -p makotoc > $W/logs/makotoc-$v.log 2>&1; echo "makotoc $v exit $?"); done
export XDG_CACHE_HOME=$W/cache-repro TMPDIR=$W/tmp-repro; mkdir -p $XDG_CACHE_HOME $TMPDIR; shasum -a 256 $W/target-{cand,base}/debug/makotoc
for r in ear_repro ser_repro; do for v in cand base; do python3 -B $W/tool/$r/run.py $W/target-$v/debug/makotoc; echo "$r $v exit $?"; done; done
