#!/bin/bash
# measure.sh PROFILE DIR FROM TO NAME...: processes FROM..TO of each binary exe/NAME-PROFILE, alternating, one at a time. exe/kasumi-* is the unchanged copy, exe/knew-* has the regenerated request/inline.rs.
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0008; p=$1 d=$2 from=$3 to=$4; shift 4; cd $W/kasumi/crates/kasumi-query || exit 1; mkdir -p $W/runs/$d
for i in $(seq $from $to); do order="$*"; [ $((i % 2)) = 0 ] && { order=; for t in "$@"; do order="$t $order"; done; }
for t in $order; do a=$(uptime); $W/exe/$t-$p bench_makoto_request --ignored --nocapture --test-threads=1 > $W/runs/$d/$t-$i.txt 2>&1
echo "$p $t $i exit $? | $(grep -c ^KERNEL $W/runs/$d/$t-$i.txt) cases | before $a | after $(uptime)" >> $W/runs/$d/load.txt; done; done
