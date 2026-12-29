#!/bin/bash
# campaign.sh BIN OUTDIR PROCESSES TEST... : runs each ignored benchmark test in its own process, one after the other,
# PROCESSES times over, and keeps every output. The load stands at the start and end of each process.
set -u
# Our own builds that hold the lock at this moment (heavy.sh lets up to BUILDS-WITH-CAMPAIGN run beside a campaign).
beside() { local n=0 f; for f in /private/tmp/claude-501/s/755064709818/scratchpad/locks/build.*; do [ -e $f ] && n="$n $(cat $f)"; done; echo $n; }
bin=$1 out=$2 n=$3; shift 3
mkdir -p $out; cp /dev/null $out/order.txt
shasum -a 256 $bin | tee $out/binary.txt
for i in $(seq 1 $n); do
  for t in "$@"; do
    f=$out/$t-$i.txt
    { echo "date $(date '+%F %T')"; echo "load $(sysctl -n vm.loadavg)"; echo "builds beside: $(beside)"; echo "command $bin $t --ignored --nocapture --test-threads=1"; } > $f
    $bin $t --ignored --nocapture --test-threads=1 >> $f 2>&1; rc=$?
    { echo "exit $rc"; echo "load $(sysctl -n vm.loadavg)"; echo "builds beside: $(beside)"; echo "date $(date '+%F %T')"; } >> $f
    echo "$t $i exit $rc $(date '+%T') $(sysctl -n vm.loadavg) builds: $(beside)" | tee -a $out/order.txt
  done
done
