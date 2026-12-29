#!/bin/bash
# queue.sh: the cross-check executables and the last two test executables, one step for each call of the lock.
# The next call takes its place in the line when the one before it starts.
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay; H=$S/../bin/heavy.sh
L=/private/tmp/claude-501/s/755064709818/scratchpad/locks
step() { # NAME COMMAND...
  local n=$1; shift
  ($H build replay-$n -- "$@" > $S/logs/build-$n.log 2>&1; echo "$(date +%T) $n exit $?") & local p=$!
  sleep 10
  while kill -0 $p 2>/dev/null && ls $L | grep -q "^wait\..*\.$(pgrep -P $p | head -1)$"; do sleep 15; done
}
for f in off old late fourth; do step ship-$f $S/build.sh ship $f; done
for n in fourth third; do step test-$n $S/build-tests.sh ship $n; done
wait
