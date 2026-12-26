#!/bin/bash
# cgen.sh TREE: whole makoto-cgen and makotoc suites, and the kamotsu unit tests, of TREE (debug profile). Logs in logs/cgen-TREE
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5 T=$1; L=$W/logs/cgen-$T; mkdir -p $L; cd $W/$T || exit 1
export CARGO_TARGET_DIR=$W/target-$T KAMOTSU_EVIDENCE_CACHE=off XDG_CACHE_HOME=$W/xdg/cgen-$T TMPDIR=$W/tmp/cgen-$T CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0; mkdir -p $XDG_CACHE_HOME $TMPDIR
run() { n=$1; shift; bash $W/gate.sh "debug build $n of $T" >> $L/summary; s=$(date +%s); { echo "$(date) $(uptime)"; cargo test --locked --offline --no-fail-fast "$@"; } > $L/$n.log 2>&1; e=$?
  echo "$n exit $e $(( $(date +%s) - s ))s | $(grep '^test result' $L/$n.log | awk '{p+=$4;f+=$6;i+=$8} END {print p " passed; " f " failed; " i " ignored"}') | $(grep -E '^test .*FAILED|^error' $L/$n.log | tr '\n' ';')" >> $L/summary; }
echo "start $(date) $(uptime)" >> $L/summary
run cgen -p makoto-cgen; run makotoc -p makotoc; run kamotsu-lib -p kamotsu --lib --bins
echo "finished $(date) $(uptime)" >> $L/summary
