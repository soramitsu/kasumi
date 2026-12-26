#!/bin/bash
W=/private/tmp/claude-501/s/929253801893/scratchpad/m63check
uptime; date
cd $W/tree && time python3 -B verification/lean/check.py
echo "exit $?"; date; uptime
