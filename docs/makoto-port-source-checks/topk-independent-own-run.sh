#!/bin/bash
# ownone.sh BIN OUT PROCESS...: one process after another, each with its own seed
W=/private/tmp/claude-501/s/929253801893/scratchpad/m56check
bin=$W/$1; out=$W/raw/$2; shift 2
for p in "$@"; do for m in ranks pages queries; do { echo "PROCESS $p $m $(uptime)"; $bin $m $((5600 + p)); echo "EXIT $? $p $m $(uptime)"; } > $out-$p-$m.txt 2>&1; done; echo "$(date) $out $p" >> $W/logs/ownbench.log; done
