#!/bin/bash
# Usage: run.sh TAG N BINARY [ARGS...]. N sequential processes; log per process and load.
S=/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag; tag=$1; n=$2; bin=$3; shift 3
load() { sysctl -n vm.loadavg | tr -d '{}'; }
for i in $(seq 1 $n); do
  a="$(date '+%F %T') $(load)"
  "$bin" "$@" >$S/runs/$tag-$i.log 2>&1; rc=$?
  echo "$tag $i | $a | $(date '+%F %T') $(load) | exit $rc | $(grep -c KERNEL $S/runs/$tag-$i.log) kernels | $bin $*" >>$S/runs/load.txt
done
