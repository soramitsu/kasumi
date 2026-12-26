#!/bin/bash
# Both binaries start together, so that load treats them alike. usage: nd_pairs.sh PAIRS
W=WORK_DIRECTORY
cd $W/frozen/crates/kasumi-store
while [ "$(grep -c exit $W/logs/node-disk2.log)" -lt 60 ]; do sleep 3; done
date; uptime
for i in $(seq 1 $1); do
  for s in off on; do
    ( $W/store-tests-$s node_disk > $W/logs/ndp-$s-$i.txt 2>&1; echo "$s $i exit $?" ) &
  done
  wait
done
date; uptime
