#!/bin/bash
# measure.sh BINARY OUTDIR PROCESSES FILTER: run the benchmark in that many processes, one after another
B=$1; O=$2; N=$3; F=$4; mkdir -p $O; { shasum -a 256 $B; echo "filter $F shape ${REVIEW_SHAPE:-all} mode ${REVIEW_MODE:-all}"; } >> $O/README.txt
for i in $(seq ${FROM:-1} $N); do l=$O/$F-$i.log; echo "start $(date) $(uptime)" > $l
 $B $F --ignored --nocapture --test-threads=1 >> $l 2>&1; echo "exit $? $(date) $(uptime)" >> $l; done
