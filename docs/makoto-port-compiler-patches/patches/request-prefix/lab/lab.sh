#!/bin/bash
# lab.sh TAG PROCESSES [FILTER...]
W=/private/tmp/claude-501/s/929253801893/scratchpad/patch0008; T=$1; N=$2; shift 2
for i in $(seq $N); do b="$(date '+%T') $(sysctl -n vm.loadavg)"; $W/bin/lab "$@" > $W/runs/lab-$T-$i.txt 2>&1; echo "lab-$T-$i exit $? | $b | $(date '+%T') $(sysctl -n vm.loadavg) | $*" >> $W/runs/load.txt; done
