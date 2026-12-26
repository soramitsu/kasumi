#!/bin/bash
# count.sh NAME...: comparisons through the word binding and tied first words for each query, with the counting executable. Not timed.
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay; D=/private/tmp/claude-501/s/755064709818/scratchpad/replay/db
mkdir -p $S/raw/ship-count
for g in "$@"; do
  R=$(mktemp -d $D/count.XXXXXX); cp -cRp $D/$g $R/count
  REPLAY_CELLS=$g/ $D/../bin/ship-count check $R/count > $S/raw/ship-count/$g.txt 2> $S/raw/ship-count/$g.err
  echo "$g exit $? | $(grep -c '^W ' $S/raw/ship-count/$g.txt) cells counted | $(date +%T)"
done
