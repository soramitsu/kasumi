#!/bin/bash
# par.sh TAG N BINARY ARGS...: N parallel processes, logs runs/TAG-i.log, load in runs/load.txt
S=/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag; t=$1; n=$2; b=$3; shift 3
load() { sysctl -n vm.loadavg | tr -d '{}'; }
one() { a="$(date '+%F %T') $(load)"; "$b" "$@" >$S/runs/$t-$i.log 2>&1; rc=$?
echo "$t $i | $a | $(date '+%F %T') $(load) | exit $rc | $(grep -c KERNEL $S/runs/$t-$i.log) kernels | $b $* (parallel $n)" >>$S/runs/load.txt; }
for i in $(seq 1 $n); do one "$@" & done; wait
