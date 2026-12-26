#!/bin/bash
# load.sh EXE NAME...: one database for each named collection, side by side. Then every label and answer of them on
# all six engines, and the binding's comparisons in every collection that is present. Nothing here is timed.
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay
W=/private/tmp/claude-501/s/755064709818/scratchpad/replay
exe=$1; shift
for c in "$@"; do
  (REPLAY_CORPUS=$c $W/bin/$exe create $W/db/$c > $S/logs/create-$c.log 2>&1; echo "$c exit $?") &
done
wait
$S/check-all.sh "$@"
[ -x $W/bin/ship-count ] && for c in time16 pre9 pre12 pre15 mixed rand12 hex8 standing pre16 hex16; do
  [ -d $W/db/$c ] && $S/count.sh $c
done
