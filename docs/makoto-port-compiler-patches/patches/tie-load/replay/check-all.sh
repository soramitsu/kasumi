#!/bin/bash
# check-all.sh NAME...: every answer and every source label of a collection, on every engine, before anything is timed.
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay; D=/private/tmp/claude-501/s/755064709818/scratchpad/replay/db; R=$D/check # not the directory of campaign.sh, which may be running
for g in "$@"; do
  rm -rf $R; mkdir -m 700 $R; for n in off old late third fourth control; do cp -cRp $D/$g $R/$n; done
  REPLAY_CELLS=$g/ $D/../bin/${EXE:-ship-all} check $R/off $R/old $R/late $R/third $R/fourth $R/control > $S/logs/check-all-$g.txt 2>&1
  echo "$g exit $? | $(grep -c 'stored=true .*postings_from_storage=true' $S/logs/check-all-$g.txt) of 6 stored | $(grep VERIFIED $S/logs/check-all-$g.txt) | $(date +%T)"
done
rm -rf $R
