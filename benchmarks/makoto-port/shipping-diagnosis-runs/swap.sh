#!/bin/bash
# swap.sh ROUNDS: each round runs the four range binaries one after another, in rotating order
S=/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag; O=(same makoto rust swap)
cd $S/k/kasumi/crates/kasumi-query || exit 1; load() { sysctl -n vm.loadavg | tr -d '{}'; }
for r in $(seq 1 $1); do for k in 0 1 2 3; do n=${O[$(((k+r)%4))]}; t=range-$n; a="$(date '+%F %T') $(load)"
$S/bin-range-$n bench_makoto_range_queries --ignored --nocapture --test-threads=1 >$S/runs/$t-$r.log 2>&1; rc=$?
echo "$t $r | $a | $(date '+%F %T') $(load) | exit $rc | $(grep -c KERNEL $S/runs/$t-$r.log) kernels | bin-range-$n bench_makoto_range_queries" >>$S/runs/load.txt; done; done
