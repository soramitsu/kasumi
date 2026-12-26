#!/bin/bash
# wait.sh: return at the next line of heavy.log or of my job logs, or after 170 s.
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay; sig() { cat $S/../heavy.log $S/logs/queue.log $S/logs/campaigns-ship.log $S/logs/campaign-ship-joint-*.log 2>/dev/null | cksum; }
a=$(sig); for i in $(seq 1 34); do [ "$(sig)" != "$a" ] && break; sleep 5; done
date +%T; tail -${1:-2} $S/../heavy.log; cat $S/logs/queue.log $S/logs/campaigns-ship.log 2>/dev/null; tail -qn1 $S/logs/campaign-ship-joint-*.log 2>/dev/null; ls /private/tmp/claude-501/s/755064709818/scratchpad/locks | tr '\n' ' '
