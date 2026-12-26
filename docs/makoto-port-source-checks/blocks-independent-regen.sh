#!/bin/bash
W=/private/tmp/claude-501/s/929253801893/scratchpad/m63check
export PATH=/private/tmp/claude-501/s/929253801893/scratchpad/compiler/v3:$PATH
export XDG_CACHE_HOME=$W/cache KAMOTSU_EVIDENCE_CACHE=off
which kamotsu makotoc; uptime; date
cd $W/tree && time python3 -B crates/kasumi-frozen-run/makoto/regenerate.py
echo "exit $?"; date; uptime
