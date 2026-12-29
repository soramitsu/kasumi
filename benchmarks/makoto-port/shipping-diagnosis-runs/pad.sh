#!/bin/bash
# pad.sh ROUNDS: the unpatched binary with 0..112 extra bytes of environment, which moves the main thread's stack
S=/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag; cd $S/k/kasumi/crates/kasumi-query || exit 1; load() { sysctl -n vm.loadavg | tr -d '{}'; }
for r in $(seq 1 $1); do for p in 0 16 32 48 64 80 96 112; do x=$(printf "%${p}s" | tr ' ' x); t=pad-$p; a="$(date '+%F %T') $(load)"
env -i PATH=/usr/bin:/bin HOME=$HOME PAD=$x $S/bin-range-same bench_makoto_range_queries --ignored --nocapture --test-threads=1 >$S/runs/$t-$r.log 2>&1; rc=$?
echo "$t $r | $a | $(date '+%F %T') $(load) | exit $rc | $(grep -c KERNEL $S/runs/$t-$r.log) kernels | bin-range-same, $p bytes of padding" >>$S/runs/load.txt; done; done
