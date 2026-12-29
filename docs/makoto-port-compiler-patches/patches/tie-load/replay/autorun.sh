#!/bin/bash
# autorun.sh: everything the replay still owes, without an agent. Start it again after an interruption: it keeps
# complete raw files and existing executables. Log: logs/autorun.log. Order: joint shipping campaigns, separate
# executables, the crate's standing cases, joint established campaigns.
S=${REPLAY_S:-/Users/mtakemiya/dev/kasumi/target/makoto-port/replay}
W=${REPLAY_W:-/private/tmp/claude-501/s/755064709818/scratchpad/replay}; B=$W/bin; L=$S/logs; H=${REPLAY_H:-$S/../bin/heavy.sh}; Z=${REPLAY_Z:-60}
say() { echo "$(date '+%F %T') $*" >> $L/autorun.log; }
alive() { pgrep -f "$1" > /dev/null; }
have() { # EXECUTABLES: a name with seven placements, or one crate test executable
  local t; case $1 in *-test-*) [ -x $B/$1 ]; return;; esac
  for t in 0 1 2 3 4 5 6; do [ -x $B/$1-$t ] || return 1; done
}
need() { # EXECUTABLES LABEL COMMAND...: build what is missing, twice at most
  local x=$1 label=$2 try rc; shift 2
  for try in 1 2; do
    while alive "heavy.sh build $label "; do sleep $Z; done
    have $x && return 0
    $H build $label -- "$@" > $L/build-$label-$try.log 2>&1; rc=$?; say "build $label exit $rc"
  done
  have $x || { say "MISSING $x"; return 1; }
}
full() { # DIR PREFIXES GROUPS: seven complete processes of every collection
  local e t g; for e in $2; do for t in 0 1 2 3 4 5 6; do for g in $3; do
    [ "$(tail -n 1 $S/raw/$1/${e#+}p$t-$g.txt 2>/dev/null)" = DONE ] || return 1; done; done; done
}
# The first hold joins the line at once. hold.sh gives an early turn back, and the next one waits for the executables.
campaign() { # PROFILE NAME DIR PREFIXES GROUPS EXECUTABLES...: until complete, four holds at most
  local p=$1 name=$2 dir=$3 e=$4 g=$5 label x try=0 rc; shift 5
  case $name in alone) label=replay-$p-alone;; *) label=replay-$p-joint-$name;; esac
  while :; do
    while alive "heavy.sh measure $label "; do sleep $Z; done
    full $dir "$e" "$g" && break
    [ $try = 4 ] && { say "INCOMPLETE $p $name after four holds"; break; }
    [ $try = 0 ] || for x in "$@"; do until have $x; do [ -e $L/autorun-gave-up ] && { say "GAVE UP $p $name: $x missing"; return 1; }; sleep $Z; done; done
    P=$p $S/hold.sh $name >> $L/autorun.log 2>&1; rc=$?; try=$((try + 1)); say "campaign $p $name hold $try exit $rc"
  done
  $S/finish.sh $dir; say "campaign $p $name finished, tables in results/"
}
J="pre9 standing time16 pre15 rand12 hex8 mixed pre12"
rm -f $L/autorun-gave-up; say "started, pid $$"
( while alive "replay/queue[.]sh"; do sleep $Z; done # it queues most of these itself
  need ship-all replay-ship-all $S/build.sh ship all || touch $L/autorun-gave-up
  for f in off old late fourth; do need ship-$f replay-ship-$f $S/build.sh ship $f || touch $L/autorun-gave-up; done
  for f in fourth third; do need ship-test-$f replay-test-$f $S/build-tests.sh ship $f; done
  need est-all replay-est-all $S/build.sh est all || touch $L/autorun-gave-up
  say "builds finished" ) &
builds=$!
campaign ship small ship-joint + "$J" ship-all & a=$!
campaign ship pre16 ship-joint + pre16 ship-all & b=$!
campaign ship hex16 ship-joint + hex16 ship-all & c=$!
wait $a $b $c
campaign ship alone ship-alone "off- old- late- fourth-" "pre9 standing pre16 hex16 hex8" ship-off ship-old ship-late ship-fourth
wait $builds
if have ship-test-old && have ship-test-late && have ship-test-third && have ship-test-fourth; then
  $H measure replay-ship-standing -- $S/standing.sh ship old late third fourth > $L/campaign-ship-standing.log 2>&1; say "standing exit $?"
  $S/finish.sh ship-standing
else say "standing cases NOT RUN: a test executable is missing"; fi
for n in pre16 hex16; do campaign est $n est-joint + $n est-all; done
campaign est small est-joint + "$J" est-all
say "ALL DONE"
