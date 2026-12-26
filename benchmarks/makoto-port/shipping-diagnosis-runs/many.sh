#!/bin/bash
# many.sh TAG N BINARY FILTER [MODE]: N processes, one after another, logs runs/TAG-i.log
S=/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag; t=$1; n=$2; b=$3; f=$4; export DIAG_MODE=${5:-0}
cd $S/k/kasumi/crates/kasumi-query || exit 1; load() { sysctl -n vm.loadavg | tr -d '{}'; }
for i in $(seq 1 $n); do a="$(date '+%F %T') $(load)"; $b $f --ignored --nocapture --test-threads=1 >$S/runs/$t-$i.log 2>&1; rc=$?
echo "$t $i | $a | $(date '+%F %T') $(load) | exit $rc | $(grep -c KERNEL $S/runs/$t-$i.log) kernels | $b $f mode=$DIAG_MODE" >>$S/runs/load.txt; done
