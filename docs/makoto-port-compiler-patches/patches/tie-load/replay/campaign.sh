#!/bin/bash
# campaign.sh ship|est joint|alone [NAME]: seven processes for every collection. `joint`: one executable with every
# engine; `alone`: one executable for each engine, in rotating order. Process t runs code placement t. Every process
# gets fresh clones of its database, on the RAM disk if the database is there.
set -uo pipefail
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay
W=/private/tmp/claude-501/s/755064709818/scratchpad/replay; V=/Volumes/replayram
P=$1; KIND=$2; OUT=$S/raw/$P-$KIND${3:+-$3}; mkdir -p $OUT; E=${ENGINES:-off old late fourth}
have() { [ "$(tail -n 1 "$1" 2>/dev/null)" = DONE ]; } # so an interrupted campaign can be started again
fresh() { # ENGINE...: clones of collection $g in $R
  [ -d $V/db/$g ] && D=$V || D=$W; R=$(mktemp -d $D/run.XXXXXX) || return 1
  for n in "$@"; do cp -cRp $D/db/$g $R/$n || return 1; done
}
gone() { case $R in $V/run.??????|$W/run.??????) rm -rf "$R";; esac; }
for t in ${TURNS:-0 1 2 3 4 5 6}; do
  export REPLAY_TURN=$t
  for g in $GROUPS_; do
    export REPLAY_CELLS=$g/
    # Measured rounds: multiples of 10, after which four engines and the control have all had every place in both
    # directions. A fresh cell has 409 selections of 40 rows, and each round takes ten that were not used before.
    case $g in pre16|hex16|hex8) export REPLAY_ROUNDS=${ROUNDS:-30};; *) export REPLAY_ROUNDS=${ROUNDS:-50};; esac
    if [ $KIND = joint ]; then
      have $OUT/p$t-$g.txt && continue
      export REPLAY_ENGINES="$E"
      fresh $E control && $W/bin/$P-all-$((t % 7)) run $(for n in $E control; do echo $R/$n; done) > $OUT/p$t-$g.txt 2> $OUT/p$t-$g.err || echo "FAILED $P $KIND $t $g"
      gone
    else
      unset REPLAY_ENGINES
      set -- $E; for ((k = 0; k < t % $#; k++)); do first=$1; shift; set -- "$@" $first; done
      for e in "$@"; do
        have $OUT/$e-p$t-$g.txt && continue
        fresh $e && $W/bin/$P-$e-$((t % 7)) run $R/$e > $OUT/$e-p$t-$g.txt 2> $OUT/$e-p$t-$g.err || echo "FAILED $P $e $t $g"
        gone
      done
    fi
  done
  echo "$(date +%T) $P $KIND process $t done, load $(sysctl -n vm.loadavg)"
done
