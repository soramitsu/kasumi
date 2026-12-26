#!/bin/bash
# relsvc.sh TREE FILE...: test files of TREE in the release profile (the profile of the CI workflow)
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler T=$1; shift; L=$W/logs/rel-$T; mkdir -p $L; cd $W/$T || exit 1
export CARGO_TARGET_DIR=$W/target-$T-release XDG_CACHE_HOME=$W/xdg/rel-$T TMPDIR=$W/tmp/rel-$T KAMOTSU_EVIDENCE_CACHE=off; mkdir -p $XDG_CACHE_HOME $TMPDIR
for l in norito simdutf8 sha2; do [ -e libraries/$l ] || python3 $W/clone.py /private/tmp/claude-501/s/487294313792/scratchpad/cgen/snap/libs/$l libraries/$l; done
echo "start $(date) $(uptime)" >> $L/summary
for t in "$@"; do s=$(date +%s); cargo test --release --locked --offline --no-fail-fast -p kamotsu --test $t > $L/$t.log 2>&1; e=$?
echo "$t release exit $e $(( $(date +%s) - s ))s | $(grep '^test result' $L/$t.log | cut -c1-90) | $(grep -E '^test .*FAILED$|^error' $L/$t.log | tr '\n' ';')" >> $L/summary; done; echo "finished $(date)" >> $L/summary
