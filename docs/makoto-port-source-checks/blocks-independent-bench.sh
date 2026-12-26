#!/bin/bash
W=/private/tmp/claude-501/s/929253801893/scratchpad/m63check
p=$1; n=$2
for i in $(seq 1 $n); do
  { echo "RUN own $p $i $(date +%T) $(uptime)"; $W/bin/own-bench-$p; echo "exit $? $(uptime)"; } >> $W/raw/own-$p.txt 2>&1
  { echo "RUN repo $p $i $(date +%T) $(uptime)"; $W/bin/blocks-$p-on --bench; echo "exit $? $(uptime)"; } >> $W/raw/repo-$p.txt 2>&1
done
#!/bin/bash
W=/private/tmp/claude-501/s/929253801893/scratchpad/m63check
for i in 1 2 3 4 5 6 7; do
  { echo "RUN own ship $i $(date +%T) $(uptime)"; $W/bin/own-bench-ship; echo "exit $? $(uptime)"; } >> $W/raw/own-ship.txt 2>&1
done
for i in 1 2 3; do
  { echo "RUN own ship order=1 $i $(uptime)"; OWN_ORDER=1 $W/bin/own-bench-ship; } >> $W/raw/own-ship-order1.txt 2>&1
  { echo "RUN own ship order=2 $i $(uptime)"; OWN_ORDER=2 $W/bin/own-bench-ship; } >> $W/raw/own-ship-order2.txt 2>&1
  { echo "RUN own ship same inputs $i $(uptime)"; OWN_SPLIT=0 $W/bin/own-bench-ship; } >> $W/raw/own-ship-same.txt 2>&1
  { echo "RUN own ship off $i $(uptime)"; $W/bin/own-bench-ship-off; } >> $W/raw/own-ship-off.txt 2>&1
  { echo "RUN repo ship off $i $(uptime)"; $W/bin/blocks-ship-off --bench; } >> $W/raw/repo-ship-off.txt 2>&1
done
for i in 1 2 3 4 5 6 7; do
  { echo "RUN own est $i $(date +%T) $(uptime)"; $W/bin/own-bench-est; echo "exit $? $(uptime)"; } >> $W/raw/own-est.txt 2>&1
  { echo "RUN repo est $i $(date +%T) $(uptime)"; $W/bin/blocks-est-on --bench; echo "exit $? $(uptime)"; } >> $W/raw/repo-est.txt 2>&1
done
