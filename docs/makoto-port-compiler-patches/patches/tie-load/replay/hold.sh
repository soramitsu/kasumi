#!/bin/bash
# hold.sh small|pre16|hex16|alone: one hold of a campaign, ungated (other projects load the host). P=est for the
# established profile. `alone` is the cross-check with one executable for each engine.
S=${REPLAY_S:-/Users/mtakemiya/dev/kasumi/target/makoto-port/replay}
W=${REPLAY_W:-/private/tmp/claude-501/s/755064709818/scratchpad/replay}; B=$W/bin; V=/Volumes/replayram; P=${P:-ship}
KIND=joint; NAME=replay-$P-joint-$1
case $1 in
  small) g="pre9 standing time16 pre15 rand12 hex8 mixed pre12";;
  pre16|hex16) g=$1;;
  alone) g="pre9 standing pre16 hex16 hex8"; KIND=alone; NAME=replay-$P-alone;;
  hold) # inside the lock: give the machine back at once if an executable or a check is missing
    shift; sets=all; [ "${3:-joint}" = alone ] && sets="off old late fourth"
    for n in $sets; do for t in 0 1 2 3 4 5 6; do [ -x $B/$P-$n-$t ] || { echo "NOT READY $P-$n-$t, not run"; exit 75; }; done; done
    for c in $GROUPS_; do grep -q '^DONE' $S/logs/check-all-$c.txt 2>/dev/null || { echo "NOT READY $c, not run"; exit 75; }; done
    if [ $sets = all ]; then # the first and the last placement must give every right answer before anything is timed
      export REPLAY_ENGINES="off old late fourth"
      for t in 0 6; do
        o=$S/logs/check-$P-all-$t.txt; [ "$(tail -n 1 $o 2>/dev/null)" = DONE ] && continue
        [ -d $V/db/hex8 ] && D=$V || D=$W; R=$(mktemp -d $D/run.XXXXXX) || exit 70
        for n in $REPLAY_ENGINES control; do cp -cRp $D/db/hex8 $R/$n; done
        REPLAY_CELLS=hex8/ $B/$P-all-$t check $R/off $R/old $R/late $R/fourth $R/control > $o 2>&1; rc=$?
        case $R in $V/run.??????|$W/run.??????) rm -rf "$R";; esac
        n=$(grep -c 'stored=true .*postings_from_storage=true' $o)
        [ $rc = 0 ] && [ $n = 5 ] && grep -q ^VERIFIED $o || { echo "CHECK FAILED $o, not run"; echo "not accepted" >> $o; exit 70; }
        echo "placement $t: $(grep ^VERIFIED $o)"
      done
      unset REPLAY_ENGINES
    fi
    exec "$@";;
  *) echo "small, pre16, hex16 or alone" >&2; exit 64;;
esac
export P; GROUPS_="$g" ${REPLAY_H:-$S/../bin/heavy.sh} measure $NAME -- $S/hold.sh hold $S/campaign.sh $P $KIND >> $S/logs/campaign-$P-$1.log 2>&1
rc=$?; echo "$(date +%T) hold $P $1 exit $rc"; exit $rc
