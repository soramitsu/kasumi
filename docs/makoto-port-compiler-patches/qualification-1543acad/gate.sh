#!/bin/bash
# gate.sh: return once 30 GiB are free; otherwise wait ten minutes and look again (noted in STATUS.md)
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5
while :; do f=$(df -g /private/tmp | awk 'NR==2{print $4}'); [ "$f" -ge 30 ] && { echo "$(date '+%T') gate: $f GiB free"; exit 0; }
echo "- $(date '+%F %T') disk gate: only $f GiB free, waiting ten minutes before: $*" | tee -a $W/STATUS.md; sleep 600; done
