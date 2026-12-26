#!/bin/bash
# accept.sh: both reviewers' acceptance scripts against src with default seeds, and the clear-registers reproducer
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5; D=/Users/mtakemiya/dev/kasumi/docs/makoto-port-compiler-patches; cd $W; mkdir -p logs/accept; L=logs/accept
bash gate.sh "acceptance drivers"; echo "start $(date) $(uptime)" > $L/summary
{ uptime; time bash $D/review-0006/accept.sh $W/src $W/acc0006; echo "exit $?"; uptime; } > $L/0006.log 2>&1; echo "review-0006 accept.sh: $(grep '^exit' $L/0006.log) | $(grep 'failed' $L/0006.log | tail -1)" >> $L/summary
{ uptime; time bash tool0005/accept.sh $W/src v5; echo "exit $?"; uptime; } > $L/0005.log 2>&1; echo "review-0005 accept.sh: $(grep '^exit' $L/0005.log), $(grep -c '^PASS' $L/0005.log) PASS, $(grep -c '^FAIL' $L/0005.log) FAIL" >> $L/summary
P=$D/patches/clear-registers; mkdir -p clear/drv/src; cp $P/driver.rs clear/drv/src/main.rs; sed "s#@TREE@#$W/src#" $P/driver-Cargo.toml.in > clear/drv/Cargo.toml; cp src/Cargo.lock clear/drv/Cargo.lock
(cd clear/drv && CARGO_TARGET_DIR=$W/target-clear TMPDIR=$W/tmp cargo build --release --offline) > $L/clear-build.log 2>&1; echo "clear driver build exit $?" >> $L/summary
$W/target-clear/release/drv emit $P/reproducer.mkt > clear/emit.json 2> $L/clear-emit.err; echo "clear emit exit $?" >> $L/summary
python3 -B clear.py $P/reproducer.mkt clear/emit.json > $L/clear.txt 2>&1; echo "clear.py exit $?: $(tail -1 $L/clear.txt)" >> $L/summary
# control: the same driver on the v3 tree, which lacks 0007
mkdir -p clear/drv3/src; cp $P/driver.rs clear/drv3/src/main.rs; sed "s#@TREE@#${W}/../compiler/src-cand#" $P/driver-Cargo.toml.in > clear/drv3/Cargo.toml; cp ../compiler/src-cand/Cargo.lock clear/drv3/Cargo.lock
(cd clear/drv3 && CARGO_TARGET_DIR=$W/target-clear3 TMPDIR=$W/tmp cargo build --release --offline) > $L/clear-build3.log 2>&1 && target-clear3/release/drv emit $P/reproducer.mkt > clear/emit3.json; python3 -B clear.py $P/reproducer.mkt clear/emit3.json > $L/clear-control.txt 2>&1; echo "control without 0007, clear.py exit $? (1 expected): $(tail -1 $L/clear-control.txt)" >> $L/summary
rm -rf target-clear target-clear3 acc0006/target-new tool0005/target-drv-v5; echo "finished $(date) $(uptime)" >> $L/summary
