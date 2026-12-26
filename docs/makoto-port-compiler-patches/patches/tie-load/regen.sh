#!/bin/bash
# regen.sh OUT TREE JOBS [MODULE...]: every Kasumi package of the private copy TREE with the compilers in v4. Same method as compiler/regen.sh
export S=/private/tmp/claude-501/s/929253801893/scratchpad W=/private/tmp/claude-501/s/929253801893/scratchpad/tieload N=$1 T=$2; J=$3; shift 3
export L=$W/logs/regen-$N; mkdir -p $L $W/adoption/$N
ALL="words field primary pages posting model tuple decimal exact rank cost packed cursor cutoff bounds winner lowest admission remaining direction request intake tally histogram residual offset eligibility tiny schedule sample ordinal sparse"
one() { export XDG_CACHE_HOME=$W/xdg/$N/$1 TMPDIR=$W/tmp/regen-$N-$1; mkdir -p $XDG_CACHE_HOME $TMPDIR
  python3 -B $S/compiler/kregen.py $W/$T $W/adoption/$N $W/v4 $1 > $L/$1.log 2>&1; r=$?; echo "$(grep -c 'Negative control passed' $L/$1.log) controls, exit $r: $(grep '^RESULT' $L/$1.log | tail -1)" >> $L/summary; }
export -f one
{ echo "start $(date) $(uptime)"; shasum -a 256 $W/v4/kamotsu $W/v4/makotoc; } >> $L/summary
printf '%s\n' ${@:-$ALL} | xargs -P $J -I{} bash -c "one {}"
echo "finished $(date) $(uptime)" >> $L/summary
