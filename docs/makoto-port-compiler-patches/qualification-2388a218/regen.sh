#!/bin/bash
# regen.sh NAME JOBS [MODULE...]: every Kasumi package with the compilers in NAME (v3 or v3a), JOBS at a time.
export W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler N=$1; J=$2; shift 2
export L=$W/logs/regen-$N; mkdir -p $L $W/adoption/$N
ALL="field primary pages posting model tuple decimal exact rank cost packed words cursor cutoff bounds winner lowest admission remaining direction request intake tally histogram residual offset eligibility tiny schedule sample ordinal sparse"
one() { export XDG_CACHE_HOME=$W/xdg/$N/$1 TMPDIR=$W/tmp/regen-$N-$1; mkdir -p $XDG_CACHE_HOME $TMPDIR
  python3 -B $W/kregen.py $W/kasumi $W/adoption/$N $W/$N $1 > $L/$1.log 2>&1; r=$?; echo "$(grep -c 'Negative control passed' $L/$1.log) controls, exit $r: $(grep '^RESULT' $L/$1.log | tail -1)" >> $L/summary; }
export -f one
{ echo "start $(date) $(uptime)"; shasum -a 256 $W/$N/kamotsu $W/$N/makotoc; } >> $L/summary
printf '%s\n' ${@:-$ALL} | xargs -P $J -I{} bash -c "one {}"
echo "finished $(date) $(uptime)" >> $L/summary; cat $L/summary
