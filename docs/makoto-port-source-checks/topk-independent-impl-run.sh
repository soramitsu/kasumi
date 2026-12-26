#!/bin/bash
# implrun.sh BINARY NAME RUST PROCESS...: the implementer's three timing tests, one process after another
W=/private/tmp/claude-501/s/929253801893/scratchpad/m56check
bin=$W/$1; name=$2; export TOPK_RUST=$3; shift 3
cd $W/frozen/crates/kasumi-query
for p in "$@"; do
  s="start $(date +%H:%M:%S) $(uptime | sed 's/.*\(load averages.*\)/\1/')"
  $bin --ignored bench_makoto_topk --test-threads=1 --nocapture > $W/raw/impl-$name-$p.txt 2>&1; e=$?
  echo "$name run=$p exit $e $s end $(date +%H:%M:%S) $(uptime | sed 's/.*\(load averages.*\)/\1/')" >> $W/raw/impl-load.txt
done
