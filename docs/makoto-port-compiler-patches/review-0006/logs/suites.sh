#!/bin/bash
# suites.sh TREE "KAMOTSU FILES": makoto-cgen, makotoc and the named kamotsu integration tests of TREE (debug). Logs in logs/suite-TREE
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006; T=$1; L=$W/logs/suite-$T; mkdir -p $L; cd $W/$T || exit 1
export CARGO_TARGET_DIR=$W/target-$T-dbg KAMOTSU_EVIDENCE_CACHE=off XDG_CACHE_HOME=$W/xdg/suite-$T TMPDIR=$W/tmp/suite-$T; mkdir -p $XDG_CACHE_HOME $TMPDIR
run() { n=$1; shift; s=$(date +%s); { echo "$(date) $(uptime)"; cargo test --locked --offline --no-fail-fast "$@"; } > $L/$n.log 2>&1; e=$?
  echo "$n exit $e $(( $(date +%s) - s ))s | $(grep '^test result' $L/$n.log | awk '{p+=$4;f+=$6;i+=$8} END {print p " passed; " f " failed; " i " ignored"}') | $(grep -E '^test .*FAILED|^error' $L/$n.log | tr '\n' ';') | load $(uptime | sed 's/.*averages: //')" >> $L/summary; }
echo "start $(date) $(uptime)" >> $L/summary
run cgen -p makoto-cgen
run makotoc -p makotoc
for f in $2; do run $f -p kamotsu --test $f; done
echo "finished $(date) $(uptime)" >> $L/summary
