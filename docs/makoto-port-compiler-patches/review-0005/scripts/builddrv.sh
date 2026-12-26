#!/bin/bash
# builddrv.sh NAME TREE
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0005; V=$1; T=$2; mkdir -p $W/tmp-$V $W/tool/drv-$V; cp -R $W/tool/drv/src $W/tool/drv/Cargo.lock $W/tool/drv-$V/; sed "s#\.\./src-ear#$T#g" $W/tool/drv/Cargo.toml.in > $W/tool/drv-$V/Cargo.toml
cd $W/tool/drv-$V && TMPDIR=$W/tmp-$V CARGO_TARGET_DIR=$W/target-drv-$V cargo build --offline > $W/logs/drv-$V.log 2>&1; echo "drv $V exit $?" | tee -a $W/logs/drv.log
