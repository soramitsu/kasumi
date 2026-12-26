#!/bin/bash
# t.sh NAME cargo-test-args...: tests of src (debug profile, own target), log in logs/t-NAME.log
W=/private/tmp/claude-501/s/929253801893/scratchpad/patch0008; n=$1; shift
export CARGO_TARGET_DIR=${T:-$W/target-dev} KAMOTSU_EVIDENCE_CACHE=off XDG_CACHE_HOME=$W/xdg/t TMPDIR=$W/tmp/t; mkdir -p $XDG_CACHE_HOME $TMPDIR; cd ${TREE:-$W/src}
s=$(date +%s); { date; uptime; cargo test --locked --offline --no-fail-fast "$@"; } > $W/logs/t-$n.log 2>&1; e=$?
echo "$n exit $e $(( $(date +%s) - s ))s | $(grep '^test result' $W/logs/t-$n.log | awk '{p+=$4;f+=$6;i+=$8} END {print p " passed; " f " failed; " i " ignored"}') | $(grep -E '^test .*FAILED|^error' $W/logs/t-$n.log | tr '\n' ';') | $(uptime | sed 's/.*averages*: //')" | tee -a $W/logs/t-summary
