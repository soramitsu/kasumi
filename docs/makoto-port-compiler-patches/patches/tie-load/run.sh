#!/bin/bash
# run.sh TAG FROM TO BINARY [ARGS...]: one process after another. Log per process, load before and after in runs/load.txt
W=/private/tmp/claude-501/s/929253801893/scratchpad/tieload; tag=$1; a=$2; z=$3; bin=$4; shift 4
load() { sysctl -n vm.loadavg | tr -d '{}'; }
for i in $(seq $a $z); do b="$(date '+%F %T') $(load)"; "$bin" "$@" >$W/runs/$tag-$i.log 2>&1; rc=$?
echo "$tag $i | $b | $(date '+%F %T') $(load) | exit $rc | $(grep -c KERNEL $W/runs/$tag-$i.log) kernels | $bin $*" >>$W/runs/load.txt; done
