#!/bin/bash
# measure.sh PROFILE N FILTER NAME...: N processes of each binary, alternating, one at a time
W=/private/tmp/claude-501/s/929253801893/scratchpad/patch0008; P=$1; N=$2; F=$3; shift 3; cd $W/k/crates/kasumi-query || exit 1
for i in $(seq $N); do names=("$@"); [ $((i % 2)) = 0 ] && { r=(); for x in "$@"; do r=("$x" "${r[@]}"); done; names=("${r[@]}"); }
for v in "${names[@]}"; do b="$(date '+%F %T') $(sysctl -n vm.loadavg | tr -d '{}')"; o=$W/runs/$P-$v-$F-$i.txt
$W/bin/$P-$v $F --ignored --nocapture --test-threads=1 > $o 2>&1; e=$?
echo "$P $v $i | $b | $(date '+%F %T') $(sysctl -n vm.loadavg | tr -d '{}') | exit $e | $(grep -c ^KERNEL $o) cases | $P-$v $F --ignored --nocapture --test-threads=1" >> $W/runs/load.txt; done; done
