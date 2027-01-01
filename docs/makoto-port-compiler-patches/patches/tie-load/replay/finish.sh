#!/bin/bash
# finish.sh ship-joint|ship-alone|est-joint|ship-standing: tables of a raw directory into results/, and its raw files
# joined into the benchmark directory. It decides nothing. It may run after every campaign; it starts from the raw files.
S=${REPLAY_S:-/Users/mtakemiya/dev/kasumi/target/makoto-port/replay}; O=${REPLAY_B:-/Users/mtakemiya/dev/kasumi/benchmarks/makoto-port}
n=$1; d=$S/raw/$n; mkdir -p $S/results; [ -d $d ] || exit 66
out() { cat > $1.$$ && mv -f $1.$$ $1; }
case $n in
  *-joint) for m in cells pools counters order; do nice python3 -B $S/analyze.py $m $d 2>&1 | out $S/results/$n-$m.md; done;;
  *-alone) nice python3 -B $S/analyze.py alone $d 2>&1 | out $S/results/$n.md;;
  *-standing) grep -H "^KERNEL\|^CORE" $d/*.txt | sed "s|$d/||" | out $S/results/$n.txt;;
esac
nice python3 -B $S/overlap.py $d 2>&1 | out $S/results/$n-overlap.txt
{ echo "# $n, joined $(date '+%F %T'). Design and reading rules: word-binding-replay.md. Executables:"
  sed 's/^/# /' $S/bin/SHA256.txt 2>/dev/null
  for f in $d/*.txt; do echo "## $(basename $f)"; cat $f; done; } | out $O/word-binding-replay-$n.txt
