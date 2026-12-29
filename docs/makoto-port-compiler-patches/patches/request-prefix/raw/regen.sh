#!/bin/bash
# regen.sh patched|base JOBS [MODULE...]
export W=/private/tmp/claude-501/s/929253801893/scratchpad/patch0008 N=$1; J=$2; shift 2; export L=$W/logs/regen-$N; mkdir -p $L $W/regen/$N
ALL="words primary pages posting model tuple decimal exact rank cost packed cursor cutoff bounds winner lowest admission remaining direction request intake tally histogram residual offset eligibility tiny schedule sample ordinal sparse topk directory blocks field"
one() { export XDG_CACHE_HOME=$W/xdg/regen-$N/$1 TMPDIR=$W/tmp/regen-$N-$1; mkdir -p $XDG_CACHE_HOME $TMPDIR
  python3 -B $W/regen.py $W/k $W/regen/$N $W/bin-$N $1 > $L/$1.log 2>&1; r=$?; echo "$1: $(grep -c 'Negative control passed' $L/$1.log) controls, exit $r: $(grep '^RESULT' $L/$1.log | cut -d' ' -f3- | tr '\n' ';')" >> $L/summary; }
export -f one; { echo "start $(date) $(uptime)"; cat $W/bin-$N/SHA256; } >> $L/summary
printf '%s\n' ${@:-$ALL} | xargs -P $J -I{} bash -c "one {}"
echo "finished $(date) $(uptime)" >> $L/summary
