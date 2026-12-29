#!/bin/bash
# regen.sh RUN TOOLS ROOT JOBS [--write] [-- MODULE...]: every Kasumi package's regenerate.py from the copy ROOT with the compilers in TOOLS
export W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5; export N=$1 TOOLS=$2 ROOT=$3; J=$4; shift 4; export WR=; [ "$1" = --write ] && { export WR=--write; shift; }; [ "$1" = -- ] && shift
export L=$W/logs/regen-$N; mkdir -p $L $W/artefacts/$N
ALL="field primary directory pages posting model tuple decimal exact rank cost packed words cursor cutoff bounds winner lowest admission remaining direction request intake tally histogram residual offset eligibility tiny schedule sample ordinal sparse"
one() { export XDG_CACHE_HOME=$W/xdg/$N/$1 TMPDIR=$W/tmp/regen-$N-$1; mkdir -p $XDG_CACHE_HOME $TMPDIR; c=kasumi-query; [ $1 = pages ] && c=kasumi-store; [ $1 = directory ] && c=kasumi-kv
  PYTHONUNBUFFERED=1 python3 -B $W/kregen.py $ROOT $TOOLS $W/artefacts/$N $c $1 $WR > $L/$1.log 2>&1; r=$?; rm -rf $XDG_CACHE_HOME $TMPDIR
  echo "$1 exit $r, $(grep -c 'Negative control passed' $L/$1.log) controls: $(grep '^RESULT' $L/$1.log | grep -E 'SystemExit|WROTE|Error|OTHER|KEEP' | tr '\n' ';') $(grep '^RESULT' $L/$1.log | tail -1)" >> $L/summary; }
export -f one
{ echo "start $(date) $(uptime)"; echo "root $ROOT $WR"; shasum -a 256 $TOOLS/kamotsu $TOOLS/makotoc; } >> $L/summary
printf '%s\n' ${@:-$ALL} | xargs -P $J -I{} bash -c "one {}"
echo "finished $(date) $(uptime)" >> $L/summary
