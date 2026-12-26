#!/bin/bash
W=WORK_DIRECTORY
mkdir -p $W/logs/driver
date; uptime; shasum -a 256 $W/driver-o3
$W/driver-o3 100 1 full > $W/logs/driver/o3-full.txt 2>&1; echo "full exit $?"
for s in 1 2 3 4 5 6 7 8; do ( $W/driver-o3 $s 150 > $W/logs/driver/o3-$s.txt 2>&1; echo "seed $s exit $?" ) & done; wait
date; uptime
