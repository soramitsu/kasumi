#!/bin/bash
# link-pads.sh: used as rustc's linker for the driver only. It links as usual, then links the same objects again
# seven times behind a pad of 2,340 t bytes (t = 0..6), into $REPLAY_PADS-t. The machine code is the same; every
# function moves by 36 t bytes modulo 64 and to other places in its page.
set -euo pipefail
cc "$@"
[ -n "${REPLAY_PADS:-}" ] || exit 0
d=$(mktemp -d)
for t in 0 1 2 3 4 5 6; do
  printf '.section __TEXT,__text,regular,pure_instructions\n.globl _replay_pad\n.no_dead_strip _replay_pad\n.p2align 2\n_replay_pad:\n.space %d\nret\n.subsections_via_symbols\n' $((2340 * t)) > $d/pad$t.s
  cc -c -o $d/pad$t.o $d/pad$t.s
  cc $d/pad$t.o "$@" -o $REPLAY_PADS-$t.new # the last -o counts
  mv -f $REPLAY_PADS-$t.new $REPLAY_PADS-$t
done
