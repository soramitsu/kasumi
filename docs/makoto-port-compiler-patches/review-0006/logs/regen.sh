#!/bin/bash
# regen.sh base|patched JOBS MODULE...
export W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006 N=$1; J=$2; shift 2; export L=$W/logs/regen-$N; mkdir -p $L $W/regen/$N
one() { export XDG_CACHE_HOME=$W/xdg/regen-$N/$1 TMPDIR=$W/tmp/regen-$N-$1; mkdir -p $XDG_CACHE_HOME $TMPDIR
  python3 -B $W/regen.py $W/kasumi $W/regen/$N $W/bin/$N $1 > $L/$1.log 2>&1; r=$?; echo "$(grep -c 'Negative control passed' $L/$1.log) controls, exit $r: $(grep '^RESULT' $L/$1.log | cut -d' ' -f2- | tr '\n' ';')" >> $L/summary; }
export -f one; echo "start $(date) $(uptime)" >> $L/summary
printf '%s\n' "$@" | xargs -P $J -I{} bash -c "one {}"
echo "finished $(date) $(uptime)" >> $L/summary
